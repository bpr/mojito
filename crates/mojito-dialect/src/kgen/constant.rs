//! Constants as upstream KGEN's constant ops (`KGENOps.td`), and a
//! compile-time test's constant as a typed `kgen.param_expr`.
//!
//! - `kgen.param_constant` ([`ParamConstantOp`]) is upstream's
//!   `kgen.param.constant`. Its `value` is a typed attribute whose type is
//!   its result's, as upstream's verifier requires ([`import_constant`]): a
//!   closed constant is a constant node typed by the result, a
//!   `Const::Param` its own expression, and `Const::UninitMem`
//!   `#interp.uninitmem`.
//! - `kgen.is_run_in_comptime_interpreter` ([`IsRunInComptimeInterpreterOp`])
//!   is the op of its name.
//! - `kgen.source_loc` ([`SourceLocOp`]) is upstream's, its `inlineCount` a
//!   constant as `value` is. It folds once inlining has added more frames than
//!   the count names, as upstream's inliner counts `inlineCount` down past
//!   zero before `SourceLocOp::fold` folds it; one that never folds reports
//!   the outermost site ([`resolve_source_loc`]).
//!
//! An `hlcf.comptime_if` condition is upstream's `!kgen.scalar<bool>`
//! typed attribute ([`import_const`]). A closed [`Const::Bool`] crosses as
//! upstream's `#kgen.simd<b> : !kgen.scalar<bool>`, a constant node of that
//! type; a symbolic [`Const::Param`] crosses as its expression, typed by
//! its meta-type (`Bool`, a gap the note lists).

use crate::mojito::IndexType;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneResultInterface,
};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::param_expr::ParamError;
use mojito_types::types::{Ty, is_nominal_instance};

use super::conformance::ATTR_KEY_VALUE;
use super::param::domain::{LiteralKind, is_function, is_string, literal_slot};
use super::param::value::{PayloadValue, export_value, import_value};
use super::param::{ParamAttr, PayloadNode, export_param, import_param};
use super::pog::OptionalType;
use super::types::{
    GeneratorType, ParamListType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType,
};
use crate::attr_type_replacer::Replacement;
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, materialize_constant};
use crate::hlcf::ops::{is_bool_scalar, is_condition, new_op};
use crate::interp::UninitMemAttr;
use crate::lit::types::StructType;
use crate::location::SourcePoint;
use crate::mojito::MetaTupleType;
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CONST_FORM, ATTR_KEY_MOJITO_INLINE_COUNT_FORM, ATTR_KEY_MOJITO_INLINED_FRAMES,
    ATTR_KEY_MOJITO_SOURCE_SITES, ConstFormAttr, PayloadConstForm, SourceSitesAttr,
};
use crate::pop::memory::holds_reference;
use crate::type_facts::has_no_llvm_type;
use crate::types::{
    ExportContext, PayloadDtype, PayloadTyArg, dyn_cast, export_type, import_type, isa,
};
use crate::value::Const;

pliron::dict_key!(
    /// The key of a `kgen.source_loc`'s inline count ([`ConstantAttr`]).
    ATTR_KEY_INLINE_COUNT,
    "inlineCount"
);

/// A constant's typed value attribute, with the form it stands for where the
/// value alone reads as another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Constant {
    pub value: ConstantAttr,
    pub form: Option<ConstFormAttr>,
}

impl Constant {
    /// `#interp.uninitmem` of the type `ty`.
    pub const fn uninit_mem(ty: TypeHandle) -> Self {
        Self {
            value: ConstantAttr::UninitMem(UninitMemAttr { ty }),
            form: None,
        }
    }

    /// The closed constant `value` of the type `ty`, which reads as that value.
    pub fn of_value(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> Self {
        let form = closed_form(&value).then_some(ConstFormAttr(PayloadConstForm::Value));
        Self {
            value: ConstantAttr::Param(ParamAttr::constant(ctx, ty, value)),
            form,
        }
    }

    /// The value the constant is; `None` for an expression, a closed one
    /// whose form gap still says expression among them, and for
    /// `#interp.uninitmem`.
    pub fn closed<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadValue> {
        (!self.is_expression_form())
            .then(|| self.value.value(ctx))
            .flatten()
    }

    /// The attribute, when a fold may read its value: a constant node, but
    /// for a scalar whose form gap says it is not read as that scalar.
    pub fn folded(&self, ctx: &Context) -> Option<&ParamAttr> {
        let ConstantAttr::Param(attr) = &self.value else {
            return None;
        };
        let value = attr.value(ctx)?;
        (self.form.is_none() || !closed_form(value)).then_some(attr)
    }

    /// The element a closed `index` attribute names (`pop.array_get`'s,
    /// `pop.array_replace`'s); `None` for an expression.
    pub fn index(&self, ctx: &Context) -> Option<i64> {
        match self.closed(ctx)? {
            PayloadValue::Int(index) | PayloadValue::Index(index) => Some(*index),
            _ => None,
        }
    }

    /// The symbol of the function a function constant names, and whether it
    /// names a parametric function's instance.
    pub fn function<'c>(&self, ctx: &'c Context) -> Option<(&'c str, bool)> {
        let instance = match self.form.as_ref().map(|form| &form.0) {
            None => false,
            Some(PayloadConstForm::FunctionInstance(_)) => true,
            Some(_) => return None,
        };
        match self.value.value(ctx)? {
            PayloadValue::FuncSymbol { symbol, arguments } => {
                Some((symbol, instance || !arguments.is_empty()))
            }
            _ => None,
        }
    }

    /// The type a parametric function's instance is read through, a static's
    /// struct.
    pub const fn receiver(&self) -> Option<TypeHandle> {
        match &self.form {
            Some(ConstFormAttr(PayloadConstForm::FunctionInstance(OptionalType::Some(ty)))) => {
                Some(*ty)
            }
            _ => None,
        }
    }

    /// The expression the constant reads as, a closed one included, at the
    /// type it has as one; `None` for a value and for `#interp.uninitmem`.
    pub fn as_expression(&self, ctx: &Context) -> Option<ParamAttr> {
        let ConstantAttr::Param(attr) = &self.value else {
            return None;
        };
        if self.closed(ctx).is_some() {
            return None;
        }
        Some(match &self.form {
            Some(ConstFormAttr(PayloadConstForm::NameList(meta))) => attr.retyped(ctx, *meta),
            _ => attr.clone(),
        })
    }

    /// The constant once its expression closed, as an intrinsic call's name
    /// and side-effect flag, an atomic ordering or scope, and a fast-math
    /// flag read it: its value. `None` where it is an open expression or
    /// reads as its value already.
    pub fn closed_expression(&self, ctx: &Context) -> Option<Self> {
        let value = self.closed_node(ctx)?;
        Some(Self {
            value: self.value.clone(),
            form: closed_form(value).then_some(ConstFormAttr(PayloadConstForm::Value)),
        })
    }

    /// The constant a `kgen.param_constant` of type `ty` holds once its
    /// expression closed, as [`Const::of_parameter_value`] reads the value at
    /// `ty`; `None` where it is an open expression, reads as its value
    /// already, or has a value `ty` reads none of.
    pub fn read_at(&self, ctx: &Context, ty: TypeHandle) -> Option<Self> {
        Self::reading(ctx, self.closed_node(ctx)?, ty)
    }

    /// The constant a `kgen.param_constant` of type `ty` holds for the
    /// parameter value `value`; `None` for one `ty` reads none of.
    pub fn reading(ctx: &Context, value: &PayloadValue, ty: TypeHandle) -> Option<Self> {
        let literal = |kind| literal_slot(ctx, ty).is_some_and(|(held, _)| held == kind);
        let reads = match value {
            PayloadValue::Int(_)
            | PayloadValue::UInt(_)
            | PayloadValue::Index(_)
            | PayloadValue::Float(_)
            | PayloadValue::Bool(_)
            | PayloadValue::None
            | PayloadValue::Dtype(_)
            | PayloadValue::FuncSymbol { .. }
            | PayloadValue::Str(_)
            | PayloadValue::Simd { .. }
            | PayloadValue::Struct { .. }
            | PayloadValue::Tuple(_)
            | PayloadValue::PopArray { .. } => true,
            PayloadValue::MlirAttr(_) | PayloadValue::KgenTarget(_) => has_no_llvm_type(ctx, ty),
            PayloadValue::KgenString(_) => isa::<StringType>(ctx, ty),
            PayloadValue::IntLiteral(_) => literal(LiteralKind::Int),
            PayloadValue::FloatLiteral(_) => literal(LiteralKind::Float),
            PayloadValue::Generator { .. } => {
                isa::<GeneratorType>(ctx, ty) && !is_function(ctx, ty)
            }
            PayloadValue::Pointer { .. } => holds_reference(ctx, ty),
            _ => false,
        };
        let nominal = matches!(value, PayloadValue::Str(_)) && is_string(ctx, ty);
        reads.then(|| Self {
            value: ConstantAttr::Param(ParamAttr::constant(ctx, ty, value.clone())),
            form: nominal.then_some(ConstFormAttr(PayloadConstForm::Value)),
        })
    }

    /// The constant at the type `ty`, which the op's result now has. An
    /// expression keeps its own type, but for a string list read at an
    /// `Array`.
    #[must_use]
    pub fn retyped(&self, ctx: &Context, ty: TypeHandle) -> Self {
        let ConstantAttr::Param(attr) = &self.value else {
            return Self::uninit_mem(ty);
        };
        if self.closed(ctx).is_some() {
            return Self {
                value: ConstantAttr::Param(attr.retyped(ctx, ty)),
                form: self.form.clone(),
            };
        }
        match &self.form {
            Some(ConstFormAttr(PayloadConstForm::NameList(meta))) => {
                Self::expression(ctx, attr.retyped(ctx, *meta), ty)
            }
            _ => Self::expression(ctx, attr.clone(), ty),
        }
    }

    /// The constant with its value and the receiver of its form replaced by
    /// `replacement`, at the type it had: [`Self::retyped`] gives it another.
    pub fn replaced(
        &self,
        ctx: &Context,
        replacement: &impl Replacement,
    ) -> std::result::Result<Self, ParamError> {
        let ConstantAttr::Param(attr) = &self.value else {
            return Ok(self.clone());
        };
        let form = self.form.as_ref().map(|form| &form.0);
        if let Some(value) = self.closed(ctx) {
            let replaced = replacement.value(ctx, value)?;
            let form = match form {
                Some(PayloadConstForm::FunctionInstance(OptionalType::Some(receiver))) => {
                    let receiver = OptionalType::Some(replacement.ty(ctx, *receiver)?);
                    Some(ConstFormAttr(PayloadConstForm::FunctionInstance(receiver)))
                }
                _ => self.form.clone(),
            };
            return Ok(Self {
                value: ConstantAttr::Param(if replaced == *value {
                    attr.clone()
                } else {
                    ParamAttr::constant(ctx, attr.get_type(ctx), replaced)
                }),
                form,
            });
        }
        Ok(if let Some(PayloadConstForm::NameList(meta)) = form {
            let names = replacement.param(ctx, attr.retyped(ctx, *meta).0)?;
            Self::expression(ctx, ParamAttr(names), attr.get_type(ctx))
        } else {
            let replaced = ParamAttr(replacement.param(ctx, attr.0)?);
            let closed = replaced.value(ctx).is_some();
            Self {
                value: ConstantAttr::Param(replaced),
                form: closed.then_some(ConstFormAttr(PayloadConstForm::Param)),
            }
        })
    }

    /// The expression `attr`, of its own type, read at the type `ty`.
    pub fn expression(ctx: &Context, attr: ParamAttr, ty: TypeHandle) -> Self {
        let meta = attr.get_type(ctx);
        if meta != ty && is_string_list(ctx, meta) && is_array(ctx, ty) {
            return Self {
                value: ConstantAttr::Param(attr.retyped(ctx, ty)),
                form: Some(ConstFormAttr(PayloadConstForm::NameList(meta))),
            };
        }
        let closed = attr.value(ctx).is_some();
        Self {
            value: ConstantAttr::Param(attr),
            form: closed.then_some(ConstFormAttr(PayloadConstForm::Param)),
        }
    }

    /// The value of a closed expression that still reads as one.
    fn closed_node<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadValue> {
        self.is_expression_form()
            .then(|| self.value.value(ctx))
            .flatten()
    }

    /// Whether the form gap says the value is an expression's.
    const fn is_expression_form(&self) -> bool {
        matches!(
            self.form,
            Some(ConstFormAttr(
                PayloadConstForm::Param | PayloadConstForm::NameList(_)
            ))
        )
    }
}

/// A constant that reads as its attribute says.
impl From<ParamAttr> for Constant {
    fn from(value: ParamAttr) -> Self {
        Self {
            value: ConstantAttr::Param(value),
            form: None,
        }
    }
}

/// The typed attributes a constant op's value is: upstream's
/// `TypedAttrInterface` slot, narrowed to the two Mojito spells.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstantAttr {
    /// A constant node or a parameter expression.
    Param(ParamAttr),
    /// `#interp.uninitmem`.
    UninitMem(UninitMemAttr),
}

impl ConstantAttr {
    /// The attribute's type.
    pub fn ty(&self, ctx: &Context) -> TypeHandle {
        match self {
            Self::Param(attr) => attr.get_type(ctx),
            Self::UninitMem(attr) => attr.get_type(ctx),
        }
    }

    /// The value of a constant node.
    pub fn value<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadValue> {
        match self {
            Self::Param(attr) => attr.value(ctx),
            Self::UninitMem(_) => None,
        }
    }
}

/// The value attribute standing for `k` at the type `ty`, and the form gap
/// when the attribute alone reads as another form.
///
/// A closed constant is a constant node typed `ty`: `Const::Int`,
/// `Const::Float` (its bits), the literals, `Const::Bool`, `Const::Str`,
/// `Const::Dtype`, and `Const::None` are the [`CtValue`] of their name, a
/// function and a function instance a `#kgen.func.symbol`, and
/// `Const::Value` its value. `Const::Param` is its expression, typed by its
/// meta-type, and `Const::UninitMem` is `#interp.uninitmem : ty`.
///
/// The value alone reads as `Const::Value` unless a closed form spells it,
/// and an expression that is a constant node reads as that form's value.
/// The gap ([`PayloadConstForm`]) records `Const::Value` of a value a
/// closed form spells, `Const::Param` of a constant node, and a function
/// instance with a receiver or no arguments.
///
/// A compile-time string list read at an `Array` (a reflected
/// `field_names()`) is its expression typed `ty`, as upstream's attribute
/// is the `Array` value its `field_names()` built, with the list's own
/// meta-type in the gap ([`PayloadConstForm::NameList`]).
pub fn import_constant(ctx: &Context, k: &Const, ty: TypeHandle) -> Result<Constant> {
    let closed = match k {
        Const::Param(expr) => return Ok(Constant::expression(ctx, import_param(ctx, expr)?, ty)),
        Const::UninitMem => return Ok(Constant::uninit_mem(ty)),
        closed => closed_value(closed),
    };
    let value = closed.map_or_else(
        || input_err_noloc!("a closed constant has a value"),
        |value| import_value(ctx, &value),
    )?;
    let form = match k {
        Const::Value(_) if closed_form(&value) => Some(PayloadConstForm::Value),
        Const::FunctionInstance {
            arguments,
            receiver,
            ..
        } if receiver.is_some() || arguments.is_empty() => {
            Some(PayloadConstForm::FunctionInstance(match receiver {
                Some(receiver) => OptionalType::Some(import_type(ctx, receiver)?),
                None => OptionalType::Absent,
            }))
        }
        _ => None,
    };
    Ok(Constant {
        value: ConstantAttr::Param(ParamAttr::constant(ctx, ty, value)),
        form: form.map(ConstFormAttr),
    })
}

/// The constant `constant` stands for, the inverse of [`import_constant`].
pub fn export_constant(
    ctx: &Context,
    params: &ExportContext,
    constant: &Constant,
) -> Result<Const> {
    let form = constant.form.as_ref().map(|form| &form.0);
    let attr = match &constant.value {
        ConstantAttr::UninitMem(_) => {
            return match form {
                None => Ok(Const::UninitMem),
                Some(_) => {
                    input_err_noloc!("`#interp.uninitmem` stands for no other constant form")
                }
            };
        }
        ConstantAttr::Param(attr) => attr,
    };
    let value = match &attr.payload(ctx).node {
        PayloadNode::Constant(value) => Some(value),
        _ => None,
    };
    match (form, value) {
        (Some(PayloadConstForm::NameList(meta)), _) => {
            export_param(ctx, params, &attr.retyped(ctx, *meta)).map(Const::Param)
        }
        (Some(PayloadConstForm::Param), _) | (None, None) => {
            export_param(ctx, params, attr).map(Const::Param)
        }
        (Some(_), None) => input_err_noloc!("a constant form gap rides on a constant node"),
        (None, Some(value)) => export_value(ctx, params, value).map(read_closed),
        (Some(PayloadConstForm::Value), Some(value)) => {
            export_value(ctx, params, value).map(Const::Value)
        }
        (Some(PayloadConstForm::FunctionInstance(receiver)), Some(value)) => {
            let CtValue::FuncSymbol(FuncSymbolRef { symbol, arguments }) =
                export_value(ctx, params, value)?
            else {
                return input_err_noloc!("a function instance's value is a function symbol");
            };
            Ok(Const::FunctionInstance {
                function: symbol,
                arguments,
                receiver: match receiver {
                    OptionalType::Some(receiver) => Some(export_type(ctx, params, *receiver)?),
                    OptionalType::Absent => None,
                },
            })
        }
    }
}

/// `kgen.param_constant`: upstream's `kgen.param.constant`, materializing
/// its typed `value` attribute as its one result.
#[pliron_op(
    name = "kgen.param_constant",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ParamConstantOp;

impl ParamConstantOp {
    /// The constant `constant` as a value of `result`.
    pub fn new(ctx: &mut Context, constant: Constant, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], Vec::new(), 0);
        set_constant(
            ctx,
            op.get_operation(),
            &ATTR_KEY_VALUE,
            &ATTR_KEY_MOJITO_CONST_FORM,
            constant,
        );
        op
    }

    /// The value and its form gap; `None` without a value.
    pub fn constant(&self, ctx: &Context) -> Option<Constant> {
        constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_VALUE,
            &ATTR_KEY_MOJITO_CONST_FORM,
        )
    }
    /// Replace the value and its form gap with `constant`, keeping the op
    /// and its result, as upstream's elaborator sets a concretized value
    /// on the op it processes.
    pub fn set_constant(&self, ctx: &Context, constant: Constant) {
        replace_constant(
            ctx,
            self.get_operation(),
            &ATTR_KEY_VALUE,
            &ATTR_KEY_MOJITO_CONST_FORM,
            constant,
        );
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ParamConstantOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for ParamConstantOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

impl Verify for ParamConstantOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(constant) = self.constant(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_constant` requires a `kgen.param_expr` or `interp.uninitmem` value"
            );
        };
        let value = constant.value.ty(ctx);
        let result = self.result_type(ctx);
        if value != result {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_constant`'s parameter type {} does not match result type {}",
                value.disp(ctx),
                result.disp(ctx)
            );
        }
        let ConstantAttr::Param(attr) = &constant.value else {
            return Ok(());
        };
        if let Some(ConstFormAttr(PayloadConstForm::NameList(meta))) = &constant.form
            && !(is_string_list(ctx, *meta) && is_array(ctx, result))
        {
            return verify_err!(
                self.loc(ctx),
                "`kgen.param_constant`'s value of meta-type {} is read at {}, not a compile-time string list at an `Array`",
                meta.disp(ctx),
                result.disp(ctx)
            );
        }
        let PayloadNode::Constant(value) = &attr.payload(ctx).node else {
            return Ok(());
        };
        let expected = match value {
            PayloadValue::KgenString(_) if !isa::<StringType>(ctx, result) => "`!kgen.string`",
            PayloadValue::Index(_) if !isa::<IndexType>(ctx, result) => "`index`",
            PayloadValue::Generator { .. } if !isa::<GeneratorType>(ctx, result) => {
                "a `!kgen.generator`"
            }
            _ => return Ok(()),
        };
        verify_err!(
            self.loc(ctx),
            "`kgen.param_constant`'s value is read at {expected}, not {}",
            result.disp(ctx)
        )
    }
}

/// `kgen.is_run_in_comptime_interpreter`: true while the compile-time
/// interpreter runs the function, false in the compiled program.
#[pliron_op(
    name = "kgen.is_run_in_comptime_interpreter",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct IsRunInComptimeInterpreterOp;

impl IsRunInComptimeInterpreterOp {
    /// The test, typed `result`.
    pub fn new(ctx: &mut Context, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], Vec::new(), 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for IsRunInComptimeInterpreterOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::ANY
    }
}

/// Upstream's op declares no memory effects, so it has any: its answer
/// depends on who runs it.
#[op_interface_impl]
impl SideEffects for IsRunInComptimeInterpreterOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

impl Verify for IsRunInComptimeInterpreterOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        if !is_condition(ctx, result) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.is_run_in_comptime_interpreter` yields a `!kgen.scalar<bool>`, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `kgen.source_loc`: the `(line, column, file)` of the call site
/// `inlineCount` frames out along its call-site chain. Upstream yields the
/// three as results; Mojito's yields one `Tuple[index, index, !kgen.string]`,
/// and keeps the chain as a gap ([`SourceSitesAttr`]).
#[pliron_op(
    name = "kgen.source_loc",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct SourceLocOp;

impl SourceLocOp {
    /// The location `inline_count` frames out along `sites`, typed
    /// `result`, once inlining has added `inlined_frames` frames to it.
    pub fn new(
        ctx: &mut Context,
        inline_count: Constant,
        (sites, inlined_frames): (SourceSitesAttr, u64),
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], Vec::new(), 0);
        set_constant(
            ctx,
            op.get_operation(),
            &ATTR_KEY_INLINE_COUNT,
            &ATTR_KEY_MOJITO_INLINE_COUNT_FORM,
            inline_count,
        );
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_SOURCE_SITES.clone(), sites);
        op.set_inlined_frames(ctx, inlined_frames);
        op
    }

    /// How many frames inlining has added to the op, by which upstream's
    /// inliner has counted its `inlineCount` down; `None` in a malformed op.
    pub fn inlined_frames(&self, ctx: &Context) -> Option<u64> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_MOJITO_INLINED_FRAMES)
            .map(|frames| frames.value().to_u64())
    }

    /// Count `frames` frames inlining added to the op.
    pub fn set_inlined_frames(&self, ctx: &Context, frames: u64) {
        let ty = IntegerType::get(ctx, 64, Signedness::Signless);
        let frames = IntegerAttr::new(ty, APInt::from_u64(frames, bw(64)));
        self.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_INLINED_FRAMES.clone(), frames);
    }

    /// The inline count and its form gap.
    pub fn inline_count(&self, ctx: &Context) -> Option<Constant> {
        constant_of(
            ctx,
            self.get_operation(),
            &ATTR_KEY_INLINE_COUNT,
            &ATTR_KEY_MOJITO_INLINE_COUNT_FORM,
        )
    }

    /// Replace the inline count and its form gap with `inline_count`, as an
    /// instance closes a template's.
    pub fn set_inline_count(&self, ctx: &Context, inline_count: Constant) {
        replace_constant(
            ctx,
            self.get_operation(),
            &ATTR_KEY_INLINE_COUNT,
            &ATTR_KEY_MOJITO_INLINE_COUNT_FORM,
            inline_count,
        );
    }

    /// The call-site chain.
    pub fn sites(&self, ctx: &Context) -> Option<SourceSitesAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<SourceSitesAttr>(&ATTR_KEY_MOJITO_SOURCE_SITES)
            .cloned()
    }

    /// The point the op reports, once inlining has added more frames than
    /// its `inlineCount` names; `None` before that, or while the count is
    /// open.
    ///
    /// Upstream's inliner counts `inlineCount` down by each frame it adds,
    /// and the op folds once that is negative: before, a later round of
    /// inlining may still move the site the count names, as a `nodebug`
    /// splice puts its call's site in place of the chain.
    pub fn reached(&self, ctx: &Context) -> Option<SourcePoint> {
        let count = self.closed_count(ctx)?;
        let frames = usize::try_from(self.inlined_frames(ctx)?).ok()?;
        (frames > count).then(|| self.reported(ctx))
    }

    /// The point the op reports where nothing inlines its function further:
    /// the site `inlineCount` frames out along the chain, the walk stopping
    /// at the outermost, as upstream's `ConvertKGENSourceLoc` reports a
    /// survivor's.
    pub fn reported(&self, ctx: &Context) -> SourcePoint {
        let frames = self.closed_count(ctx).unwrap_or(0);
        self.sites(ctx)
            .and_then(|sites| {
                let site = sites.0.get(frames).or_else(|| sites.0.last())?;
                Some(site.point.reported())
            })
            .unwrap_or_else(SourcePoint::unknown)
    }

    /// How many frames out the inline count names, when it is closed: none
    /// for a negative count.
    fn closed_count(self, ctx: &Context) -> Option<usize> {
        Some(match self.inline_count(ctx)?.closed(ctx)? {
            PayloadValue::Index(count) | PayloadValue::Int(count) => {
                usize::try_from(*count).unwrap_or(0)
            }
            PayloadValue::UInt(count) => usize::try_from(*count).unwrap_or(usize::MAX),
            _ => 0,
        })
    }
}

/// `SourceLocOp::fold`: the `(line, column, file)` its count names.
#[op_interface_impl]
impl FoldInterface for SourceLocOp {
    fn fold(&self, ctx: &Context, _adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let point = self.reached(ctx)?.payload();
        Some(FoldResult::constant(ctx, point, self.get_result(ctx)))
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for SourceLocOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::READS
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for SourceLocOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

impl Verify for SourceLocOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(ConstantAttr::Param(count)) = self.inline_count(ctx).map(|count| count.value)
        else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.source_loc` requires a `kgen.param_expr` `inlineCount`"
            );
        };
        let count = count.get_type(ctx);
        let int = import_type(ctx, &Ty::int())?;
        if !isa::<IndexType>(ctx, count) && count != int {
            return verify_err!(
                self.loc(ctx),
                "`kgen.source_loc`'s `inlineCount` is an `index`, not {}",
                count.disp(ctx)
            );
        }
        if self.sites(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`kgen.source_loc` carries its `mojito_source_sites`"
            );
        }
        if self.inlined_frames(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`kgen.source_loc` counts its `mojito_inlined_frames`"
            );
        }
        let result = self.result_type(ctx);
        if !is_location_tuple(ctx, result) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.source_loc` yields a `Tuple[index, index, !kgen.string]`, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// The location `op` reports where nothing inlines its function further, as
/// upstream's `ConvertKGENSourceLoc` gives a survivor its outermost
/// caller's, each op made for it given to `place` in order.
pub fn resolve_source_loc(
    ctx: &mut Context,
    op: SourceLocOp,
    place: &mut dyn FnMut(&Context, Ptr<Operation>),
) -> Result<Value> {
    let (point, ty) = (op.reported(ctx), op.result_type(ctx));
    let point = ParamAttr::constant(ctx, ty, point.payload());
    materialize_constant(ctx, point.into(), place)
}

/// The attribute standing for the compile-time condition `value`. A
/// `Const::Param` that is itself a `!kgen.scalar<bool>` constant is
/// refused: it is spelled `Const::Bool`.
pub fn import_const(ctx: &Context, value: &Const) -> Result<ParamAttr> {
    match value {
        Const::Bool(value) => Ok(bool_condition(ctx, *value)),
        Const::Param(expr) => {
            let attr = import_param(ctx, expr)?;
            if constant_bool(ctx, &attr).is_some() {
                return input_err_noloc!(
                    "a `!kgen.scalar<bool>` constant parameter `{expr}` is spelled `Const::Bool`"
                );
            }
            Ok(attr)
        }
        other => input_err_noloc!("the constant `{other:?}` is no compile-time condition"),
    }
}

/// The value of `attr` when it is a `!kgen.scalar<bool>` constant, as
/// upstream's `SIMDAttr::getAsBool` reads one.
pub fn constant_bool(ctx: &Context, attr: &ParamAttr) -> Option<bool> {
    let payload = attr.payload(ctx);
    match payload.node {
        PayloadNode::Constant(PayloadValue::Bool(value)) if is_bool_scalar(ctx, payload.ty) => {
            Some(value)
        }
        _ => None,
    }
}

/// The compile-time condition `value`, a `!kgen.scalar<bool>` constant.
pub fn bool_condition(ctx: &Context, value: bool) -> ParamAttr {
    ParamAttr::constant(ctx, bool_scalar(ctx), PayloadValue::Bool(value))
}

/// What the compile-time condition `cond` is decided to be; `None` for one
/// that still names a parameter.
pub fn decided_condition(ctx: &Context, cond: &ParamAttr) -> Option<bool> {
    match cond.value(ctx)? {
        PayloadValue::Bool(value) => Some(*value),
        _ => None,
    }
}

/// `!kgen.scalar<bool>`.
pub fn bool_scalar(ctx: &Context) -> TypeHandle {
    SimdType::get(
        ctx,
        SimdWidthSlot::Known(1),
        SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
    )
    .into()
}

/// Set `constant` on `op` under `value_key`, its form gap, if any, under
/// `form_key`.
pub(crate) fn set_constant(
    ctx: &Context,
    op: Ptr<Operation>,
    value_key: &Identifier,
    form_key: &Identifier,
    constant: Constant,
) {
    let attributes = &mut op.deref_mut(ctx).attributes;
    match constant.value {
        ConstantAttr::Param(attr) => attributes.set(value_key.clone(), attr),
        ConstantAttr::UninitMem(attr) => attributes.set(value_key.clone(), attr),
    }
    if let Some(form) = constant.form {
        attributes.set(form_key.clone(), form);
    }
}

/// Replace the constant `op` holds under `value_key`, and its form gap
/// under `form_key`, with `constant`.
pub(crate) fn replace_constant(
    ctx: &Context,
    op: Ptr<Operation>,
    value_key: &Identifier,
    form_key: &Identifier,
    constant: Constant,
) {
    op.deref_mut(ctx).attributes.0.remove(form_key);
    set_constant(ctx, op, value_key, form_key, constant);
}

/// The constant `op` holds under `value_key`, with its form gap under
/// `form_key`.
pub(crate) fn constant_of(
    ctx: &Context,
    op: Ptr<Operation>,
    value_key: &Identifier,
    form_key: &Identifier,
) -> Option<Constant> {
    let op = op.deref(ctx);
    let value = match op.attributes.get::<ParamAttr>(value_key) {
        Some(attr) => ConstantAttr::Param(attr.clone()),
        None => ConstantAttr::UninitMem(op.attributes.get::<UninitMemAttr>(value_key)?.clone()),
    };
    Some(Constant {
        value,
        form: op.attributes.get::<ConstFormAttr>(form_key).cloned(),
    })
}

/// The value a closed constant form holds; `None` for `Const::Param` and
/// `Const::UninitMem`.
fn closed_value(k: &Const) -> Option<CtValue> {
    Some(match k {
        Const::Int(value) => CtValue::Int(*value),
        Const::Float(value) => CtValue::Float(value.to_bits()),
        Const::IntLiteral(value) => CtValue::IntLiteral(value.clone()),
        Const::FloatLiteral(value) => CtValue::FloatLiteral(value.clone()),
        Const::Bool(value) => CtValue::Bool(*value),
        Const::Str(value) => CtValue::Str(value.clone()),
        Const::Function(symbol) => CtValue::FuncSymbol(FuncSymbolRef {
            symbol: symbol.clone(),
            arguments: Vec::new(),
        }),
        Const::FunctionInstance {
            function,
            arguments,
            ..
        } => CtValue::FuncSymbol(FuncSymbolRef {
            symbol: function.clone(),
            arguments: arguments.clone(),
        }),
        Const::Dtype(dtype) => CtValue::Dtype(*dtype),
        Const::None => CtValue::None,
        Const::Value(value) => value.clone(),
        Const::Param(_) | Const::UninitMem => return None,
    })
}

/// Whether a closed form other than `Const::Value` spells `value`.
const fn closed_form(value: &PayloadValue) -> bool {
    matches!(
        value,
        PayloadValue::Int(_)
            | PayloadValue::Float(_)
            | PayloadValue::IntLiteral(_)
            | PayloadValue::FloatLiteral(_)
            | PayloadValue::Bool(_)
            | PayloadValue::Str(_)
            | PayloadValue::FuncSymbol { .. }
            | PayloadValue::Dtype(_)
            | PayloadValue::None
    )
}

/// The closed constant `value` reads as without a form gap: the form that
/// spells it, else `Const::Value`.
fn read_closed(value: CtValue) -> Const {
    match value {
        CtValue::Int(value) => Const::Int(value),
        CtValue::Float(bits) => Const::Float(f64::from_bits(bits)),
        CtValue::IntLiteral(value) => Const::IntLiteral(value),
        CtValue::FloatLiteral(value) => Const::FloatLiteral(value),
        CtValue::Bool(value) => Const::Bool(value),
        CtValue::Str(value) => Const::Str(value),
        CtValue::FuncSymbol(reference) if reference.is_bare() => Const::Function(reference.symbol),
        CtValue::FuncSymbol(FuncSymbolRef { symbol, arguments }) => Const::FunctionInstance {
            function: symbol,
            arguments,
            receiver: None,
        },
        CtValue::Dtype(dtype) => Const::Dtype(dtype),
        CtValue::None => Const::None,
        other => Const::Value(other),
    }
}

/// Whether `meta` is a compile-time string list: a reflected
/// `field_names()`'s `!kgen.param_list<!kgen.string>`, or its closed
/// answer, a tuple of `StringLiteral`s or `!kgen.string`s.
fn is_string_list(ctx: &Context, meta: TypeHandle) -> bool {
    let is_string = |element: &TypeHandle| {
        isa::<StringType>(ctx, *element)
            || dyn_cast::<StructType>(ctx, *element)
                .is_some_and(|literal| literal.symbol == LangItem::StringLiteral.linked())
    };
    if let Some(list) = dyn_cast::<ParamListType>(ctx, meta) {
        return isa::<StringType>(ctx, list.0);
    }
    dyn_cast::<MetaTupleType>(ctx, meta).is_some_and(|tuple| tuple.0.iter().all(is_string))
}

/// Whether `ty` is an `Array[T, n]` application.
fn is_array(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<StructType>(ctx, ty).is_some_and(|array| {
        array.symbol == LangItem::Array.linked()
            && matches!(
                array.args.as_slice(),
                [PayloadTyArg::Ty(_), PayloadTyArg::Val(_)]
            )
    })
}

/// Whether `ty` is `Tuple[index, index, !kgen.string]`, by its template's
/// name or by a concrete instance's.
fn is_location_tuple(ctx: &Context, ty: TypeHandle) -> bool {
    let Some(tuple) = dyn_cast::<StructType>(ctx, ty) else {
        return false;
    };
    let [
        PayloadTyArg::Ty(line),
        PayloadTyArg::Ty(column),
        PayloadTyArg::Ty(file),
    ] = tuple.args.as_slice()
    else {
        return false;
    };
    is_nominal_instance(&tuple.symbol, LangItem::Tuple.linked())
        && isa::<IndexType>(ctx, *line)
        && isa::<IndexType>(ctx, *column)
        && isa::<StringType>(ctx, *file)
}

#[cfg(test)]
mod tests;
