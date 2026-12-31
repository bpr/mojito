//! The types, parameters, and symbols an op's attributes hold, part by
//! part, as MLIR's `AttrTypeWalker` visits them.
//!
//! Pliron has no walker over an attribute's parts, so this module lists
//! what each attribute kind an op of a body carries holds ([`held_parts`]), a
//! body keeping its slots included. A client reads each part as the attribute
//! holds it ([`HeldPart`]), by the handles the attribute holds, or walks them
//! with a visitor of its own ([`HeldPart::walk`]).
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

use crate::hlcf::ops::ATTR_KEY_CONDS;
use crate::index::CmpPredicateAttr;
use crate::kgen::call::ATTR_KEY_CALLEE;
use crate::kgen::comptime::{ATTR_KEY_COND, ATTR_KEY_MESSAGE, ATTR_KEY_MOJITO_MESSAGE_FORM};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{ATTR_KEY_INLINE_COUNT, Constant, ConstantAttr, constant_of};
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::kgen::param::callable::FuncSymbolAttr;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::type_attrs::GetWitnessAttr;
use crate::kgen::param::{ParamDeclAttr, ParamKey, PayloadBinder};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replacing};
use crate::kgen::pog::OptionalType;
use crate::lit::structs::TypeConventionAttr;
use crate::mojito::aggregate::ATTR_KEY_MOJITO_INDEX_FORM;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallParamAttr, CapturesAttr, MethodCallAttr, OptionalParam,
    PayloadParamArg, PayloadResultAdapter, name_of,
};
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CONST_FORM, ATTR_KEY_MOJITO_INLINE_COUNT_FORM, ConstFormAttr, PayloadConstForm,
    SourceSitesAttr,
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
use crate::types::PayloadTyArg;

/// One part of an op's attributes, as the attribute holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldPart {
    /// A function or method an op calls, runs, or makes a closure of.
    Symbol(String),
    /// A constant with its form gap.
    Constant(Constant),
    /// A compile-time condition.
    Condition(ParamKey),
    /// A variant's or a struct field's index.
    Index(ParamKey),
    /// Any other parameter expression.
    Expression(ParamKey),
    /// The binder a `comptime for` declares.
    Binder(PayloadBinder),
    Type(TypeHandle),
    /// The compile-time arguments bound to a function symbol or a contract.
    TypeArgs(Vec<PayloadTyArg>),
    /// A call's compile-time arguments by the declaration each binds.
    ParamArgs(Vec<PayloadParamArg>),
    /// The `!kgen.generator` whose input list is a contract's parameters.
    ParamDecls(TypeHandle),
    /// The requirement a `kgen.call_param` calls.
    Witness(GetWitnessAttr),
}

impl HeldPart {
    /// Walk each type, parameter, and compile-time value the part holds
    /// through `walk`, for the visitor `walk` asks. A symbol, a requirement's
    /// name, and a binder the op declares are none.
    ///
    /// # Errors
    ///
    /// What the visitor refuses, or a type of no kind the walk lists.
    pub fn walk<R: ParameterReplacer + ?Sized>(
        &self,
        walk: &mut Replacing<'_, R>,
    ) -> std::result::Result<(), ParamError> {
        match self {
            Self::Symbol(_) | Self::Binder(_) => {}
            Self::Constant(constant) => walk_constant(constant, walk)?,
            Self::Condition(value) | Self::Index(value) | Self::Expression(value) => {
                walk.param(*value)?;
            }
            Self::Type(ty) | Self::ParamDecls(ty) => {
                walk.ty(*ty)?;
            }
            Self::TypeArgs(arguments) => {
                for argument in arguments {
                    walk.ty_arg(argument)?;
                }
            }
            Self::ParamArgs(arguments) => {
                for argument in arguments {
                    if let OptionalParam::Some(expr) = argument.expr {
                        walk.param(expr)?;
                    }
                }
            }
            Self::Witness(witness) => {
                walk.ty(witness.subject(walk.context()))?;
            }
        }
        Ok(())
    }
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

/// The parts of the attributes of `op`, its regions' ops aside, as they hold
/// them.
///
/// A `pop.external_call`'s callee is none, since it names a symbol outside
/// the module.
///
/// # Errors
///
/// An attribute of a kind no op of a body carries.
pub fn held_parts(ctx: &Context, op: Ptr<Operation>) -> Result<Vec<HeldPart>> {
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
            parts.push(HeldPart::Constant(constant));
        }
    }
    let operation = op.deref(ctx);
    for (key, attribute) in &operation.attributes.0 {
        if constants.contains(&key) {
            continue;
        }
        if *key == ATTR_KEY_CALLEE
            && let Some(witness) = attribute.downcast_ref::<GetWitnessAttr>()
        {
            parts.push(HeldPart::Witness(witness.clone()));
            continue;
        }
        // A function an op names is read by its symbol and its arguments.
        if !attribute.is::<FuncSymbolAttr>()
            && let Some(value) = ParamKey::of(ctx, &**attribute)
        {
            parts.push(if *key == ATTR_KEY_COND {
                HeldPart::Condition(value)
            } else if indexed && *key == ATTR_KEY_INDEX {
                HeldPart::Index(value)
            } else {
                HeldPart::Expression(value)
            });
            continue;
        }
        if *key == ATTR_KEY_CONDS
            && let Some(conds) = attribute.downcast_ref::<VecAttr>()
        {
            let conds = conds.0.iter();
            parts.extend(
                conds
                    .filter_map(|cond| ParamKey::of(ctx, &**cond))
                    .map(HeldPart::Condition),
            );
            continue;
        }
        push_parts(ctx, &**attribute, &mut parts)?;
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

/// Walk the constant `constant` through `walk`: its value, whose type is its
/// op's result's, with the receiver of a function instance, or the expression
/// it stands for with its own type.
fn walk_constant<R: ParameterReplacer + ?Sized>(
    constant: &Constant,
    walk: &mut Replacing<'_, R>,
) -> std::result::Result<(), ParamError> {
    let ctx = walk.context();
    let ConstantAttr::Param(attr) = &constant.value else {
        return Ok(());
    };
    let form = constant.form.as_ref().map(|form| &form.0);
    if let Some(key) = constant.closed(ctx) {
        walk.param(key)?;
        if let Some(PayloadConstForm::FunctionInstance(OptionalType::Some(receiver))) = form {
            walk.ty(*receiver)?;
        }
    } else if let Some(PayloadConstForm::NameList(meta)) = form {
        walk.param(attr.retyped(ctx, *meta))?;
    } else {
        walk.param(*attr)?;
    }
    Ok(())
}

/// Add to `parts` those of `attribute`, which is no parameter expression.
fn push_parts(ctx: &Context, attribute: &dyn Attribute, parts: &mut Vec<HeldPart>) -> Result<()> {
    if let Some(ty) = attribute.downcast_ref::<TypeAttr>() {
        parts.push(HeldPart::Type(TypedAttrInterface::get_type(ty, ctx)));
    } else if let Some(decl) = attribute.downcast_ref::<ParamDeclAttr>() {
        parts.push(HeldPart::Binder(decl.binder.clone()));
    } else if let Some(function) = attribute.downcast_ref::<FuncSymbolAttr>() {
        parts.push(HeldPart::Symbol(function.symbol.clone()));
        parts.push(HeldPart::TypeArgs(function.arguments.clone()));
    } else if let Some(call) = attribute.downcast_ref::<CallAttr>() {
        parts.extend(optional_type(&call.receiver));
        parts.push(HeldPart::ParamArgs(call.param_args.clone()));
    } else if let Some(call) = attribute.downcast_ref::<CallIndirectAttr>() {
        parts.extend(name_of(&call.resolved).map(HeldPart::Symbol));
        parts.extend(optional_type(&call.instantiated_contract));
        parts.push(HeldPart::ParamDecls(call.param_decls));
        parts.push(HeldPart::TypeArgs(call.instantiated_args.clone()));
        parts.push(HeldPart::ParamArgs(call.param_args.clone()));
    } else if let Some(call) = attribute.downcast_ref::<CallParamAttr>() {
        parts.extend(adapter_constructor(&call.result_adapter));
        parts.push(HeldPart::ParamDecls(call.param_decls));
        parts.push(HeldPart::TypeArgs(call.instantiated_args.clone()));
        parts.push(HeldPart::ParamArgs(call.param_args.clone()));
    } else if let Some(call) = attribute.downcast_ref::<MethodCallAttr>() {
        parts.extend(name_of(&call.resolved).map(HeldPart::Symbol));
        parts.extend(adapter_constructor(&call.result_adapter));
        parts.push(HeldPart::ParamDecls(call.param_decls));
        parts.push(HeldPart::TypeArgs(call.instantiated_args.clone()));
        parts.push(HeldPart::ParamArgs(call.param_args.clone()));
    } else if let Some(call) = attribute.downcast_ref::<OperatorCallAttr>() {
        parts.push(HeldPart::Symbol(call.resolved.clone()));
    } else if let Some(store) = attribute.downcast_ref::<VarStoreAttr>() {
        parts.extend(optional_type(&store.binding_ty));
    } else if let Some(place) = attribute.downcast_ref::<PlaceAttr>() {
        parts.extend(
            [&place.root_ty, &place.ty]
                .into_iter()
                .filter_map(optional_type),
        );
    } else if let Some(generation) = attribute.downcast_ref::<LoansAttr>() {
        parts.extend(
            generation
                .loans
                .iter()
                .flat_map(|loan| [&loan.root_ty, &loan.ty])
                .filter_map(optional_type),
        );
    } else if !holds_no_part(attribute) {
        return input_err_noloc!(
            "no op of a body carries a `{}` attribute",
            attribute.get_attr_id()
        );
    }
    Ok(())
}

/// The type `ty` holds, when it holds one.
const fn optional_type(ty: &OptionalType) -> Option<HeldPart> {
    match ty {
        OptionalType::Some(ty) => Some(HeldPart::Type(*ty)),
        OptionalType::Absent => None,
    }
}

/// The constructor a call's `adapter` copies its result by, when it names
/// one.
fn adapter_constructor(adapter: &PayloadResultAdapter) -> Option<HeldPart> {
    match adapter {
        PayloadResultAdapter::CopyIteratorReference(constructor) => {
            name_of(constructor).map(HeldPart::Symbol)
        }
        PayloadResultAdapter::Absent => None,
    }
}
