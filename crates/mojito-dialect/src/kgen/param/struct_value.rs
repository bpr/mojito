//! The canonicalizing constructors of a struct's field and of a struct
//! value, upstream's `StructExtractAttr::get` and the fold of
//! `StructCreateOp`.

use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::attrs::{CastFromBuiltinAttr, CastToBuiltinAttr};
use super::boolean::{domain_type, image};
use super::domain::{
    BoolDomain, IntDomain, bool_domain, int_domain, literal_slot, spelled, vector,
};
use super::error::ParamError;
use super::operator::{closed_value, domain_name, machine_type, map_polynomial, node};
use super::param_op::ParamOp;
use super::polynomial::{Polynomial, ZeroTerms};
use super::value::{
    PayloadValue, PayloadValueField, constant, constant_of, spelled_value, typed_constant,
};
use super::{ParamKey, PayloadField, PayloadNode, order, spelled_param};
use crate::kgen::attr_interfaces::OperationAttr;
use crate::kgen::func::{FnEffects, FnMetadata, PayloadConvention};
use crate::kgen::pog::PogList;
use crate::kgen::types::{FuncType, GeneratorType};
use crate::library_names::{LITERAL_VALUE_MEMBER, MLIR_VALUE_FIELD};
use crate::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use crate::lit::types::StructType;
use crate::mojito::param::ParamNodeAttr;
use crate::pop::attrs::{SIMDNegAttr, SIMDSubAttr};
use crate::types::dyn_cast;

/// The callable symbol spelling a scalar created from a storage atom.
///
/// It is a [`PayloadNode::StructValue`] spelling (`struct.create` of an `Int`
/// over its `!kgen.scalar`) that names no declaration: the value is its
/// field, and a closed one folds to the scalar's constant.
pub const SCALAR_FROM_STORAGE_FUNCTION: &str = "$scalar_from_storage";

/// The field `name` of the struct value `base`, of the declared type `ty`.
///
/// A constant base folds to its field, and a struct value to the field it
/// was built with. A literal's `value` is its type's `value` parameter. The
/// `_mlir_value` of a `Bool`, an `Int`, or a `UInt` maps its operators to
/// the storages.
pub fn field(
    ctx: &Context,
    base: ParamKey,
    name: &str,
    ty: TypeHandle,
) -> Result<ParamKey, ParamError> {
    let storage = name == MLIR_VALUE_FIELD;
    if name == LITERAL_VALUE_MEMBER
        && let Some((_, slot)) = literal_slot(ctx, base.ty(ctx))
    {
        return Ok(slot);
    }
    if storage && bool_domain(ctx, base.ty(ctx)) == Some(BoolDomain::Bool) {
        return image(ctx, BoolDomain::Bool, base, None);
    }
    let missing = |owner: String| ParamError::TypeMismatch {
        operation: format!("field `{name}`"),
        expected: format!("a field of `{owner}`"),
        found: name.to_string(),
    };
    match base.value(ctx) {
        // A constant `SIMD`'s storage is that constant at the storage type,
        // an `Int`'s, a `UInt`'s, and a `Float64`'s among them.
        Some(
            value @ (PayloadValue::Simd { .. }
            | PayloadValue::Int(_)
            | PayloadValue::UInt(_)
            | PayloadValue::Float(_)),
        ) if storage => return typed_constant(ctx, value.clone(), ty),
        Some(PayloadValue::Struct {
            name: owner,
            fields,
        }) => {
            return fields
                .iter()
                .find(|field| field.name == name)
                .ok_or_else(|| missing(owner.clone()))
                .and_then(|field| constant_of(ctx, field.value.clone()));
        }
        Some(value) => {
            return Err(ParamError::TypeMismatch {
                operation: format!("field `{name}`"),
                expected: "a struct value".to_string(),
                found: spelled_value(ctx, value),
            });
        }
        None => {}
    }
    if storage
        && let Some(scalar @ (IntDomain::Int | IntDomain::UInt)) = int_domain(ctx, base.ty(ctx))
    {
        return extract(ctx, scalar, base);
    }
    if let Some(PayloadNode::StructValue { fields, spelling }) = base.node(ctx) {
        return fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| field.value)
            .ok_or_else(|| missing(spelled_param(ctx, *spelling)));
    }
    Ok(read(ctx, ty, base, name))
}

/// The struct value `spelling` folds to, an application of an
/// `@always_inline("builtin")` `__init__`: `fields` in declaration order,
/// typed as the construction is.
///
/// A construction from a value's own fields, in order, is that value. A
/// scalar created from its storage maps the storage's operators back to the
/// scalars. A `SIMD` created from a constant storage is that constant, and
/// one created from a lane-wise operator over storages is the operator over
/// the vectors owning them. Any other construction is kept.
pub fn struct_value(ctx: &Context, fields: &[PayloadField], spelling: ParamKey) -> ParamKey {
    let ty = spelling.ty(ctx);
    one_field(fields)
        .and_then(|storage| created(ctx, storage, spelling))
        .or_else(|| {
            own_fields_base(ctx, fields).filter(|base| order::same_type(ctx, base.ty(ctx), ty))
        })
        .or_else(|| {
            // A field-less value of a literal whose slot is known is that
            // literal: its type carries everything its value holds.
            let (_, slot) = literal_slot(ctx, ty).filter(|_| fields.is_empty())?;
            let literal = match slot.value(ctx)? {
                PayloadValue::KgenString(text) => PayloadValue::Str(text.clone()),
                PayloadValue::PopIntLiteral(digits) => PayloadValue::IntLiteral(digits.clone()),
                PayloadValue::PopFloatLiteral(text) => PayloadValue::FloatLiteral(text.clone()),
                _ => return None,
            };
            constant_of(ctx, literal).ok()
        })
        .unwrap_or_else(|| construction(ctx, fields.to_vec(), spelling))
}

/// The struct value of `fields` spelled `spelling`, kept a construction even
/// over a value's own fields: a builtin body's struct-typed slot, whose field
/// reads resolve before its struct's field types do.
pub fn construction(ctx: &Context, fields: Vec<PayloadField>, spelling: ParamKey) -> ParamKey {
    let ty = spelling.ty(ctx);
    let node = PayloadNode::StructValue { fields, spelling };
    ParamNodeAttr::get(ctx, ty, node)
}

/// The `Int` or `UInt` of the domain `scalar` created from `storage` over
/// its canonical polynomial: each atom that is a scalar's field is that
/// scalar, and any other the struct value of it.
///
/// A created atom is spelled `spelling` when it is the whole storage, and
/// otherwise the application of [`SCALAR_FROM_STORAGE_FUNCTION`] to it.
pub fn create(
    ctx: &Context,
    scalar: IntDomain,
    storage: ParamKey,
    spelling: Option<ParamKey>,
) -> Result<ParamKey, ParamError> {
    let domain = scalar.storage().ok_or_else(|| ParamError::TypeMismatch {
        operation: "struct value".to_string(),
        expected: "an `Int` or a `UInt`".to_string(),
        found: domain_name(ctx, scalar),
    })?;
    let ty = machine_type(ctx, scalar);
    let spelling = spelling.filter(|_| {
        Polynomial::of(ctx, domain, storage, ZeroTerms::Drop)
            .ok()
            .and_then(|polynomial| polynomial.as_atom())
            .is_some_and(|atom| order::same(ctx, atom, storage))
    });
    map_polynomial(ctx, domain, scalar, storage, |atom| match atom.node(ctx) {
        Some(PayloadNode::Field { base, name })
            if name == MLIR_VALUE_FIELD && int_domain(ctx, base.ty(ctx)) == Some(scalar) =>
        {
            *base
        }
        _ if let Some(difference) = difference(ctx, atom, |side| storage_owner(ctx, side)) => {
            difference
        }
        _ => {
            let spelling = spelling
                .unwrap_or_else(|| apply(ctx, SCALAR_FROM_STORAGE_FUNCTION, vec![atom], ty));
            creation(ctx, ty, atom, spelling)
        }
    })
}

/// The `_mlir_value` of `base`, of the scalar domain `scalar`, over its
/// canonical polynomial: each atom's storage is its field, and a scalar
/// created from a storage gives that storage.
pub fn extract(ctx: &Context, scalar: IntDomain, base: ParamKey) -> Result<ParamKey, ParamError> {
    let storage = scalar.storage().ok_or_else(|| ParamError::TypeMismatch {
        operation: format!("field `{MLIR_VALUE_FIELD}`"),
        expected: "an `Int` or a `UInt`".to_string(),
        found: spelled(ctx, base.ty(ctx)),
    })?;
    let ty = machine_type(ctx, storage);
    let field = |value| extract(ctx, scalar, value).ok();
    map_polynomial(ctx, scalar, storage, base, |atom| {
        if let Some(difference) = difference(ctx, atom, field) {
            return difference;
        }
        match atom.node(ctx) {
            Some(PayloadNode::StructValue { fields, .. }) => one_field(fields),
            _ => None,
        }
        .filter(|field| int_domain(ctx, field.ty(ctx)) == Some(storage))
        .unwrap_or_else(|| read(ctx, ty, atom, MLIR_VALUE_FIELD))
    })
}

/// The value whose `_mlir_value` `storage` is: the base of a field read, the
/// value a closed storage holds, or the `Int` or `UInt` created from an
/// integer storage. `None` for any other storage.
pub fn storage_owner(ctx: &Context, storage: ParamKey) -> Option<ParamKey> {
    match storage.node(ctx) {
        Some(PayloadNode::Field { base, name }) if name == MLIR_VALUE_FIELD => Some(*base),
        Some(PayloadNode::Constant(value)) => constant_of(ctx, value.clone()).ok(),
        _ => match int_domain(ctx, storage.ty(ctx))? {
            IntDomain::IntStorage => create(ctx, IntDomain::Int, storage, None).ok(),
            IntDomain::UIntStorage => create(ctx, IntDomain::UInt, storage, None).ok(),
            _ => None,
        },
    }
}

/// The struct constant the construction `key` of a struct that takes no
/// parameter is once every field is constant (`SIMDLength(1)`).
///
/// A field may be such a construction too (`AddressSpace(SIMDLength(3))`).
/// `None` for any other parameter.
pub fn frozen(ctx: &Context, key: ParamKey) -> Option<PayloadValue> {
    let Some(PayloadNode::StructValue { fields, .. }) = key.node(ctx) else {
        return None;
    };
    let held = dyn_cast::<StructType>(ctx, key.ty(ctx)).filter(|held| held.args.is_empty())?;
    let fields = fields
        .iter()
        .map(|field| {
            let value = closed_value(ctx, field.value)
                .and_then(|closed| closed.value(ctx).cloned())
                .or_else(|| frozen(ctx, field.value))?;
            Some(PayloadValueField {
                name: field.name.clone(),
                value,
            })
        })
        .collect::<Option<_>>()?;
    Some(PayloadValue::Struct {
        name: held.symbol.clone(),
        fields,
    })
}

/// The value of a lone `_mlir_value` field.
pub fn one_field(fields: &[PayloadField]) -> Option<ParamKey> {
    match fields {
        [field] if field.name == MLIR_VALUE_FIELD => Some(field.value),
        _ => None,
    }
}

/// The unfolded read of the field `name` of `base`.
pub fn read(ctx: &Context, ty: TypeHandle, base: ParamKey, name: &str) -> ParamKey {
    let node = PayloadNode::Field {
        base,
        name: name.to_string(),
    };
    ParamNodeAttr::get(ctx, ty, node)
}

/// The unfolded value of the type `ty` whose `_mlir_value` is `storage`.
pub fn creation(ctx: &Context, ty: TypeHandle, storage: ParamKey, spelling: ParamKey) -> ParamKey {
    let field = PayloadField {
        name: MLIR_VALUE_FIELD.to_string(),
        value: storage,
    };
    let node = PayloadNode::StructValue {
        fields: vec![field],
        spelling,
    };
    ParamNodeAttr::get(ctx, ty, node)
}

/// The `Int` whose `_mlir_value` is the storage cast from the `index` `operand`.
pub fn int_of_index(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    scalar_from_storage(ctx, CastFromBuiltinAttr::get(ctx, operand)?)
}

/// The `Bool` whose `_mlir_value` is the storage cast from the `i1` `operand`,
/// `Bool.__init__(out self, value: i1)` folded.
pub fn bool_of_i1(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    scalar_from_storage(ctx, CastFromBuiltinAttr::get(ctx, operand)?)
}

/// The `i1` the `Bool` `operand` is, `Bool.__mlir_i1__` folded.
pub fn i1_of_bool(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    let ty = domain_type(ctx, BoolDomain::Storage);
    let storage = field(ctx, operand, MLIR_VALUE_FIELD, ty)?;
    CastToBuiltinAttr::get(ctx, storage)
}

/// The `Int`, `UInt`, or `Bool` created from `storage`, a value of its
/// `!kgen.scalar` storage: a scalar's own `_mlir_value` is that scalar, and a
/// sum of storages the sum of the scalars created from them.
pub fn scalar_from_storage(ctx: &Context, storage: ParamKey) -> Result<ParamKey, ParamError> {
    let ty = storage.ty(ctx);
    if bool_domain(ctx, ty) == Some(BoolDomain::Storage) {
        return image(ctx, BoolDomain::Storage, storage, None);
    }
    let scalar = match int_domain(ctx, ty) {
        Some(IntDomain::IntStorage) => IntDomain::Int,
        Some(IntDomain::UIntStorage) => IntDomain::UInt,
        _ => {
            return Err(ParamError::TypeMismatch {
                operation: "struct value".to_string(),
                expected: "an `Int`'s or a `UInt`'s storage".to_string(),
                found: spelled(ctx, ty),
            });
        }
    };
    create(ctx, scalar, storage, None)
}

/// The compile-time application of `function` to `args`, which nothing
/// folds.
pub fn apply(ctx: &Context, function: &str, args: Vec<ParamKey>, ty: TypeHandle) -> ParamKey {
    let callee = callee(ctx, function, &args, ty);
    let operands = std::iter::once(callee).chain(args).collect();
    node(ctx, ty, ParamOp::Apply, operands)
}

/// The function the constant `key` is a symbol of.
pub fn function_symbol(ctx: &Context, key: ParamKey) -> Option<&str> {
    match key.value(ctx)? {
        PayloadValue::FuncSymbol { symbol, .. } => Some(symbol),
        _ => None,
    }
}

/// The symbol of `function`, typed by the application of it to `args` that
/// gives a value of the type `result`: a generator of no parameter over a
/// function of the types of `args`.
fn callee(ctx: &Context, function: &str, args: &[ParamKey], result: TypeHandle) -> ParamKey {
    let inputs: Vec<_> = args.iter().map(|arg| arg.ty(ctx)).collect();
    let metadata = FnMetadata {
        conventions: vec![PayloadConvention::Unspelled; inputs.len()],
        effects: FnEffects {
            throws: false,
            refresult: false,
        },
        origins: FnOriginMetadata {
            implicit_origins: 0,
            environment: PayloadEnvironment::Default,
        },
    };
    let pogs = || PogList {
        pogs: Vec::new(),
        body_constraints: Vec::new(),
    };
    let values = FunctionType::get(ctx, inputs, vec![result]).into();
    let function_type = FuncType::get(ctx, values, metadata, pogs()).into();
    let generator = GeneratorType::get(ctx, Vec::new(), function_type, pogs(), Vec::new());
    let symbol = PayloadValue::FuncSymbol {
        symbol: function.to_string(),
        arguments: Vec::new(),
    };
    constant(ctx, generator.into(), symbol)
}

/// What a `Bool` or a `SIMD` created from its storage folds to, `None` for
/// any other construction and for one that stays a struct value.
fn created(ctx: &Context, storage: ParamKey, spelling: ParamKey) -> Option<ParamKey> {
    let ty = spelling.ty(ctx);
    if bool_domain(ctx, ty) == Some(BoolDomain::Bool)
        && bool_domain(ctx, storage.ty(ctx)) == Some(BoolDomain::Storage)
    {
        return image(ctx, BoolDomain::Storage, storage, Some(spelling)).ok();
    }
    if let Some(scalar @ (IntDomain::Int | IntDomain::UInt)) = int_domain(ctx, ty)
        && int_domain(ctx, storage.ty(ctx)) == scalar.storage()
        && let Ok(created) = create(ctx, scalar, storage, Some(spelling))
    {
        return Some(created);
    }
    vector(ctx, ty)?;
    if let Some(operation) = storage.operation(ctx) {
        return lane_operation(ctx, storage, operation)
            .filter(|vector| order::same_type(ctx, vector.ty(ctx), ty));
    }
    constant_of(ctx, storage.value(ctx)?.clone()).ok()
}

/// The lane-wise `operation` the storage `stored` is, over the vectors owning
/// the storages it is over.
fn lane_operation(
    ctx: &Context,
    stored: ParamKey,
    operation: &dyn OperationAttr,
) -> Option<ParamKey> {
    let lane_wise = stored.isa::<SIMDNegAttr>(ctx)
        || stored.isa::<SIMDSubAttr>(ctx)
        || (stored.operator(ctx)).is_some_and(|(op, _)| op.is_lane_arithmetic());
    if !lane_wise {
        return None;
    }
    let owners = operation
        .operands(ctx)
        .into_iter()
        .map(|operand| storage_owner(ctx, operand))
        .collect::<Option<Vec<_>>>()?;
    let ty = owners.first()?.ty(ctx);
    operation.fold_over(ctx, &owners, ty).ok()
}

/// The difference of the images of the two sides `key` is the difference of, for
/// an `Int` or a `UInt` whose storage's lane is subtracted as it is.
fn difference(
    ctx: &Context,
    key: ParamKey,
    image: impl Fn(ParamKey) -> Option<ParamKey>,
) -> Option<ParamKey> {
    let difference = key.dyn_cast::<SIMDSubAttr>(ctx)?;
    SIMDSubAttr::get(ctx, image(difference.lhs)?, image(difference.rhs)?).ok()
}

/// The one value every field of a construction reads its own field of, in
/// order: the construction is that value.
fn own_fields_base(ctx: &Context, fields: &[PayloadField]) -> Option<ParamKey> {
    let mut bases = fields.iter().map(|field| match field.value.node(ctx) {
        Some(PayloadNode::Field { base, name }) if *name == field.name => Some(*base),
        _ => None,
    });
    let first = bases.next()??;
    bases
        .all(|base| base.is_some_and(|base| order::same(ctx, base, first)))
        .then_some(first)
}
