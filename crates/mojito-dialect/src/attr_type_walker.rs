//! The types, parameters, and symbols an op's attributes hold, part by
//! part, as MLIR's `AttrTypeWalker` visits them.
//!
//! Pliron has no walker over an attribute's parts, so this module lists
//! what each attribute kind an op of a body carries holds ([`held_parts`]), a
//! body keeping its slots included. A client reads each part as the attribute
//! holds it ([`HeldPart`], as [`crate::parameter_reads`] does) or as the value
//! it stands for ([`attribute_parts`], [`AttrPart`]). An [`AttrPart`]
//! serializes as that value alone, so a structural walk over one
//! ([`crate::symbol_table`]) reads it as it reads the value elsewhere.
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

use mojito_types::param_expr::{ParamError, ParamExpr, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ParamDecl, Ty, TyArg};

use crate::hlcf::ops::ATTR_KEY_CONDS;
use crate::index::CmpPredicateAttr;
use crate::kgen::call::{FuncSymbolAttr, GetWitnessAttr};
use crate::kgen::comptime::{ATTR_KEY_COND, ATTR_KEY_MESSAGE, ATTR_KEY_MOJITO_MESSAGE_FORM};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{
    ATTR_KEY_INLINE_COUNT, Constant, ConstantAttr, constant_of, export_const, export_constant,
};
use crate::kgen::func::export_generator;
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::kgen::param::{ParamAttr, ParamDeclAttr, PayloadBinder, export_param};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replacing};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::GeneratorType;
use crate::lit::structs::TypeConventionAttr;
use crate::mojito::aggregate::ATTR_KEY_MOJITO_INDEX_FORM;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallParamAttr, CapturesAttr, MethodCallAttr, OptionalParam,
    PayloadParamArg, PayloadResultAdapter, export_param_args, name_of,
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
use crate::types::{ExportContext, PayloadTyArg, dyn_cast, export_ty_args, export_type};
use crate::value::{CallParamArg, Const, GetWitness};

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

/// One part of an op's attributes, as the attribute holds it.
///
/// [`AttrPart`] is the value each stands for ([`Self::export`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldPart {
    Symbol(String),
    /// A constant with its form gap.
    Constant(Constant),
    /// A compile-time condition.
    Condition(ParamAttr),
    Index(ParamAttr),
    Expression(ParamAttr),
    Binder(PayloadBinder),
    Type(TypeHandle),
    TypeArgs(Vec<PayloadTyArg>),
    ParamArgs(Vec<PayloadParamArg>),
    /// The `!kgen.generator` whose input list is a contract's parameters.
    ParamDecls(TypeHandle),
    Witness(GetWitnessAttr),
}

impl HeldPart {
    /// The value the part stands for, exported under `params`.
    ///
    /// # Errors
    ///
    /// A part that does not export.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<AttrPart> {
        Ok(match self {
            Self::Symbol(name) => AttrPart::Symbol(SymbolRef::new(name.as_str())),
            Self::Constant(constant) => AttrPart::Constant(export_constant(ctx, params, constant)?),
            Self::Condition(value) => AttrPart::Constant(export_const(ctx, params, value)?),
            Self::Index(value) => AttrPart::Index(export_param(ctx, params, value)?),
            Self::Expression(value) => AttrPart::Expression(export_param(ctx, params, value)?),
            Self::Binder(binder) => AttrPart::Binder(binder.reference()?),
            Self::Type(ty) => AttrPart::Type(export_type(ctx, params, *ty)?),
            Self::TypeArgs(arguments) => {
                AttrPart::TypeArgs(export_ty_args(ctx, params, arguments)?)
            }
            Self::ParamArgs(arguments) => {
                AttrPart::ParamArgs(export_param_args(ctx, params, arguments, &[])?)
            }
            Self::ParamDecls(decls) => {
                let Some(generator) = dyn_cast::<GeneratorType>(ctx, *decls) else {
                    return input_err_noloc!("a call's `param_decls` is a `!kgen.generator`");
                };
                AttrPart::ParamDecls(export_generator(ctx, params, &generator)?)
            }
            Self::Witness(witness) => AttrPart::Witness(witness.export(ctx, params)?),
        })
    }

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
                walk.param(value.0)?;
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
                walk.ty(witness.type_value)?;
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

/// The parts of the attributes of `op`, its regions' ops aside, each as the
/// value it stands for ([`held_parts`]).
///
/// # Errors
///
/// As [`held_parts`], or a part that does not export.
pub fn attribute_parts(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
) -> Result<Vec<AttrPart>> {
    held_parts(ctx, op)?
        .iter()
        .map(|part| part.export(ctx, params))
        .collect()
}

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
        if let Some(value) = attribute.downcast_ref::<ParamAttr>() {
            parts.push(if *key == ATTR_KEY_COND {
                HeldPart::Condition(value.clone())
            } else if indexed && *key == ATTR_KEY_INDEX {
                HeldPart::Index(value.clone())
            } else {
                HeldPart::Expression(value.clone())
            });
            continue;
        }
        if *key == ATTR_KEY_CONDS
            && let Some(conds) = attribute.downcast_ref::<VecAttr>()
        {
            let conds = conds.0.iter();
            parts.extend(
                conds
                    .filter_map(|cond| cond.downcast_ref::<ParamAttr>())
                    .map(|cond| HeldPart::Condition(cond.clone())),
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
    if let Some(value) = constant.closed(ctx) {
        walk.value(value)?;
        if let Some(PayloadConstForm::FunctionInstance(OptionalType::Some(receiver))) = form {
            walk.ty(*receiver)?;
        }
    } else if let Some(PayloadConstForm::NameList(meta)) = form {
        walk.param(attr.retyped(ctx, *meta).0)?;
    } else {
        walk.param(attr.0)?;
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
    } else if let Some(witness) = attribute.downcast_ref::<GetWitnessAttr>() {
        parts.push(HeldPart::Witness(witness.clone()));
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
