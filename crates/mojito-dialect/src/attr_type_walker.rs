//! The types, parameters, and symbols an op's attributes hold, part by
//! part, as MLIR's `AttrTypeWalker` visits them.
//!
//! Pliron has no walker over an attribute's parts, so this module lists
//! what each attribute kind an op of a body carries holds
//! ([`attribute_parts`]), a body keeping its slots included, each part read as
//! the value it stands for
//! ([`AttrPart`]). A part serializes as that value alone, so a structural
//! walk over one ([`mojito_ir::parameter_reads`],
//! [`mojito_ir::symbol_table`]) reads it as it reads the value elsewhere.
//!
//! A value's type is no part: a client reads those off the op's results
//! and operands. The signature a function symbol is typed by is none
//! either, since the callee's declaration spells it.

use pliron::attribute::Attribute;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::{
    BoolAttr, GivenNamesAttr, IdentifierAttr, IntegerAttr, StringAttr, TypeAttr, UnitAttr, VecAttr,
};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ir::{CallParamArg, Const, GetWitness};
use mojito_types::param_expr::{ParamExpr, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ParamDecl, Ty, TyArg};

use crate::hlcf::ops::ATTR_KEY_CONDS;
use crate::index::CmpPredicateAttr;
use crate::kgen::call::{FuncSymbolAttr, GetWitnessAttr};
use crate::kgen::comptime::{ATTR_KEY_COND, ATTR_KEY_MESSAGE, ATTR_KEY_MOJITO_MESSAGE_FORM};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{ATTR_KEY_INLINE_COUNT, constant_of, export_const, export_constant};
use crate::kgen::func::export_generator;
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::kgen::param::{ParamAttr, ParamDeclAttr, export_param};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::GeneratorType;
use crate::lit::structs::TypeConventionAttr;
use crate::mojito::aggregate::ATTR_KEY_MOJITO_INDEX_FORM;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallParamAttr, CapturesAttr, MethodCallAttr, PayloadParamArg,
    PayloadResultAdapter, export_param_args, name_of,
};
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CONST_FORM, ATTR_KEY_MOJITO_INLINE_COUNT_FORM, ConstFormAttr, SourceSitesAttr,
};
use crate::mojito::foreign::{
    ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM, ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
    ATTR_KEY_MOJITO_INTRIN_FORM, ATTR_KEY_MOJITO_ORDERING_FORM, ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
};
use crate::mojito::loan::{InvalidateAttr, LoansAttr};
use crate::mojito::scalar::{ATTR_KEY_MOJITO_FASTMATH_FORM, OperatorCallAttr};
use crate::mojito::slot::{
    IntrinsicAttr, PlaceAttr, ProjectAttr, SlotsAttr, TupleMakeAttr, VarAttr, VarStoreAttr,
    VarUseAttr,
};
use crate::mojito::{BodyAttr, SpanAttr, TryErrorSlotsAttr, UniquedLocAttr};
use crate::pop::atomic::{
    ATTR_KEY_FAILURE_ORDERING, ATTR_KEY_ORDERING, ATTR_KEY_SUCCESS_ORDERING, ATTR_KEY_SYNCSCOPE,
    AtomicBinOpAttr, AtomicOrderingAttr,
};
use crate::pop::call::{ATTR_KEY_HAS_SIDE_EFFECTS, ATTR_KEY_INTRIN, ExternalCallOp};
use crate::pop::scalar::{ATTR_KEY_FASTMATH, CmpPredAttr};
use crate::types::{ExportContext, dyn_cast, export_ty_args, export_type};

/// One part of an op's attributes.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(untagged)]
pub enum AttrPart {
    /// A function or method an op calls, runs, or makes a closure of.
    Symbol(SymbolRef),
    /// A constant with its form gap, or a compile-time condition.
    Constant(Const),
    /// A variant's or a struct field's index.
    Index(ParamExpr),
    /// Any other parameter expression.
    Expression(ParamExpr),
    /// The binder a `comptime for` declares.
    Binder(ParamRef),
    Type(Ty),
    /// The compile-time arguments bound to a function symbol or a contract.
    TypeArgs(Vec<TyArg>),
    /// A call's compile-time arguments by the declaration each binds.
    ParamArgs(Vec<CallParamArg>),
    /// The parameters a call's contract declares.
    ParamDecls(Vec<ParamDecl>),
    Witness(GetWitness),
}

/// The ops whose `index` is a variant's, upstream's `pop.variant` family.
pub const VARIANT_INDEXED: [&str; 6] = [
    "kgen.variant_create",
    "kgen.variant_is",
    "kgen.variant_get",
    "mojito.variant_take",
    "mojito.variant_copy",
    "pop.variant_bitcast",
];

/// The parts of the attributes of `op`, its regions' ops aside.
///
/// A `pop.external_call`'s callee is none, since it names a symbol outside
/// the module.
///
/// # Errors
///
/// A part that does not export, and an attribute of a kind no op of a body
/// carries.
pub fn attribute_parts(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
) -> Result<Vec<AttrPart>> {
    let mut parts = Vec::new();
    if Operation::is_op::<ExternalCallOp>(op, ctx) {
        return Ok(parts);
    }
    let indexed = Operation::is_op::<StructGepOp>(op, ctx)
        || VARIANT_INDEXED.contains(&Operation::get_opid(op, ctx).to_string().as_str());
    let mut constants: Vec<&Identifier> = Vec::new();
    for (value_key, form_key) in constant_keys() {
        if indexed && *value_key == ATTR_KEY_INDEX {
            continue;
        }
        if let Some(constant) = constant_of(ctx, op, value_key, form_key) {
            constants.extend([value_key, form_key]);
            parts.push(AttrPart::Constant(export_constant(ctx, params, &constant)?));
        }
    }
    let operation = op.deref(ctx);
    for (key, attribute) in &operation.attributes.0 {
        if constants.contains(&key) {
            continue;
        }
        if let Some(value) = attribute.downcast_ref::<ParamAttr>() {
            parts.push(if *key == ATTR_KEY_COND {
                AttrPart::Constant(export_const(ctx, params, value)?)
            } else if indexed && *key == ATTR_KEY_INDEX {
                AttrPart::Index(export_param(ctx, params, value)?)
            } else {
                AttrPart::Expression(export_param(ctx, params, value)?)
            });
            continue;
        }
        if *key == ATTR_KEY_CONDS
            && let Some(conds) = attribute.downcast_ref::<VecAttr>()
        {
            for cond in conds
                .0
                .iter()
                .filter_map(|cond| cond.downcast_ref::<ParamAttr>())
            {
                parts.push(AttrPart::Constant(export_const(ctx, params, cond)?));
            }
            continue;
        }
        push_parts(ctx, params, &**attribute, &mut parts)?;
    }
    Ok(parts)
}

/// Each attribute key holding a constant, beside its form gap's.
pub fn constant_keys() -> [(&'static Identifier, &'static Identifier); 11] {
    [
        (&ATTR_KEY_VALUE, &ATTR_KEY_MOJITO_CONST_FORM),
        (&ATTR_KEY_INDEX, &ATTR_KEY_MOJITO_INDEX_FORM),
        (&ATTR_KEY_INLINE_COUNT, &ATTR_KEY_MOJITO_INLINE_COUNT_FORM),
        (&ATTR_KEY_MESSAGE, &ATTR_KEY_MOJITO_MESSAGE_FORM),
        (&ATTR_KEY_INTRIN, &ATTR_KEY_MOJITO_INTRIN_FORM),
        (
            &ATTR_KEY_HAS_SIDE_EFFECTS,
            &ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
        ),
        (&ATTR_KEY_FASTMATH, &ATTR_KEY_MOJITO_FASTMATH_FORM),
        (&ATTR_KEY_ORDERING, &ATTR_KEY_MOJITO_ORDERING_FORM),
        (&ATTR_KEY_SUCCESS_ORDERING, &ATTR_KEY_MOJITO_ORDERING_FORM),
        (
            &ATTR_KEY_FAILURE_ORDERING,
            &ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM,
        ),
        (&ATTR_KEY_SYNCSCOPE, &ATTR_KEY_MOJITO_SYNCSCOPE_FORM),
    ]
}

/// Whether `attribute` holds no type, parameter, or symbol but one read
/// with another attribute: a constant's form gap, with its constant, and an
/// operator call's method, by its op.
///
/// Of what a body keeping its slots carries, those are a slot's name, a
/// use's mode and constructor, a step's or storage's kind, and an origin's
/// path, whose spelling a replacement leaves.
pub fn holds_no_part(attribute: &dyn Attribute) -> bool {
    attribute.is::<OperatorCallAttr>()
        || attribute.is::<ConstFormAttr>()
        || attribute.is::<SourceSitesAttr>()
        || attribute.is::<SpanAttr>()
        || attribute.is::<UniquedLocAttr>()
        || attribute.is::<TryErrorSlotsAttr>()
        || attribute.is::<CmpPredicateAttr>()
        || attribute.is::<CmpPredAttr>()
        || attribute.is::<TypeConventionAttr>()
        || attribute.is::<AtomicOrderingAttr>()
        || attribute.is::<AtomicBinOpAttr>()
        || attribute.is::<BodyAttr>()
        || attribute.is::<StringAttr>()
        || attribute.is::<IdentifierAttr>()
        || attribute.is::<IntegerAttr>()
        || attribute.is::<BoolAttr>()
        || attribute.is::<UnitAttr>()
        || attribute.is::<GivenNamesAttr>()
        || attribute.is::<SlotsAttr>()
        || attribute.is::<VarAttr>()
        || attribute.is::<VarUseAttr>()
        || attribute.is::<ProjectAttr>()
        || attribute.is::<TupleMakeAttr>()
        || attribute.is::<IntrinsicAttr>()
        || attribute.is::<InvalidateAttr>()
        || attribute.is::<CapturesAttr>()
}

/// Add to `parts` those of `attribute`, which is no parameter expression.
fn push_parts(
    ctx: &Context,
    params: &ExportContext,
    attribute: &dyn Attribute,
    parts: &mut Vec<AttrPart>,
) -> Result<()> {
    let symbol = |name: &str| AttrPart::Symbol(SymbolRef::new(name));
    let param_args = |arguments: &[PayloadParamArg]| {
        export_param_args(ctx, params, arguments, &[]).map(AttrPart::ParamArgs)
    };
    if let Some(ty) = attribute.downcast_ref::<TypeAttr>() {
        let ty = TypedAttrInterface::get_type(ty, ctx);
        parts.push(AttrPart::Type(export_type(ctx, params, ty)?));
    } else if let Some(decl) = attribute.downcast_ref::<ParamDeclAttr>() {
        parts.push(AttrPart::Binder(decl.reference()?));
    } else if let Some(function) = attribute.downcast_ref::<FuncSymbolAttr>() {
        parts.push(symbol(&function.symbol));
        parts.push(AttrPart::TypeArgs(export_ty_args(
            ctx,
            params,
            &function.arguments,
        )?));
    } else if let Some(call) = attribute.downcast_ref::<CallAttr>() {
        if let OptionalType::Some(receiver) = call.receiver {
            parts.push(AttrPart::Type(export_type(ctx, params, receiver)?));
        }
        parts.push(param_args(&call.param_args)?);
    } else if let Some(call) = attribute.downcast_ref::<CallIndirectAttr>() {
        parts.extend(name_of(&call.resolved).map(|name| symbol(&name)));
        if let OptionalType::Some(contract) = call.instantiated_contract {
            parts.push(AttrPart::Type(export_type(ctx, params, contract)?));
        }
        parts.push(param_decls(ctx, params, call.param_decls)?);
        parts.push(AttrPart::TypeArgs(export_ty_args(
            ctx,
            params,
            &call.instantiated_args,
        )?));
        parts.push(param_args(&call.param_args)?);
    } else if let Some(call) = attribute.downcast_ref::<CallParamAttr>() {
        parts.extend(adapter_constructor(&call.result_adapter));
        parts.push(param_decls(ctx, params, call.param_decls)?);
        parts.push(AttrPart::TypeArgs(export_ty_args(
            ctx,
            params,
            &call.instantiated_args,
        )?));
        parts.push(param_args(&call.param_args)?);
    } else if let Some(call) = attribute.downcast_ref::<MethodCallAttr>() {
        parts.extend(name_of(&call.resolved).map(|name| symbol(&name)));
        parts.extend(adapter_constructor(&call.result_adapter));
        parts.push(param_decls(ctx, params, call.param_decls)?);
        parts.push(AttrPart::TypeArgs(export_ty_args(
            ctx,
            params,
            &call.instantiated_args,
        )?));
        parts.push(param_args(&call.param_args)?);
    } else if let Some(witness) = attribute.downcast_ref::<GetWitnessAttr>() {
        parts.push(AttrPart::Witness(witness.export(ctx, params)?));
    } else if let Some(call) = attribute.downcast_ref::<OperatorCallAttr>() {
        parts.push(symbol(&call.resolved));
    } else if let Some(store) = attribute.downcast_ref::<VarStoreAttr>() {
        parts.extend(optional_type(ctx, params, &store.binding_ty)?);
    } else if let Some(place) = attribute.downcast_ref::<PlaceAttr>() {
        for ty in [&place.root_ty, &place.ty] {
            parts.extend(optional_type(ctx, params, ty)?);
        }
    } else if let Some(generation) = attribute.downcast_ref::<LoansAttr>() {
        for ty in generation
            .loans
            .iter()
            .flat_map(|loan| [&loan.root_ty, &loan.ty])
        {
            parts.extend(optional_type(ctx, params, ty)?);
        }
    } else if !holds_no_part(attribute) {
        return input_err_noloc!(
            "no op of a body carries a `{}` attribute",
            attribute.get_attr_id()
        );
    }
    Ok(())
}

/// The type `ty` holds, when it holds one.
fn optional_type(
    ctx: &Context,
    params: &ExportContext,
    ty: &OptionalType,
) -> Result<Option<AttrPart>> {
    match ty {
        OptionalType::Some(ty) => export_type(ctx, params, *ty).map(|ty| Some(AttrPart::Type(ty))),
        OptionalType::Absent => Ok(None),
    }
}

/// The constructor a call's `adapter` copies its result by, when it names
/// one.
fn adapter_constructor(adapter: &PayloadResultAdapter) -> Option<AttrPart> {
    adapter.export()?.constructor.map(AttrPart::Symbol)
}

/// The parameters the `!kgen.generator` `handle` declares.
fn param_decls(ctx: &Context, params: &ExportContext, handle: TypeHandle) -> Result<AttrPart> {
    let Some(generator) = dyn_cast::<GeneratorType>(ctx, handle) else {
        return input_err_noloc!("a call's `param_decls` is a `!kgen.generator`");
    };
    export_generator(ctx, params, &generator).map(AttrPart::ParamDecls)
}
