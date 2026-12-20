//! MIR's constants as upstream KGEN's constant ops (`KGENOps.td`), and a
//! compile-time test's MIR constant as a typed `kgen.param_expr`.
//!
//! - `kgen.param_constant` ([`ParamConstantOp`]) is `const`, upstream's
//!   `kgen.param.constant`. Its `value` is a typed attribute whose type is
//!   its result's, as upstream's verifier requires ([`import_constant`]): a
//!   closed constant is a constant node typed by the result, a
//!   `Const::Param` its own expression, and `Const::UninitMem`
//!   `#interp.uninitmem`.
//! - `kgen.is_run_in_comptime_interpreter`
//!   ([`IsRunInComptimeInterpreterOp`]) is the MIR instruction of its name.
//! - `kgen.source_loc` ([`SourceLocOp`]) is MIR's `kgen.source_loc`, its
//!   `inlineCount` a constant as `value` is. It folds once inlining has
//!   added more frames than the count names, as upstream's inliner counts
//!   `inlineCount` down past zero before `SourceLocOp::fold` folds it; one
//!   that never folds reports the outermost site ([`resolve_source_loc`]).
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
use pliron::uniqued_any::Uniqued;
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_mir::mir::{Const, SourcePoint, inline_frames};
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::param_expr::ParamKind;
use mojito_types::types::{Ty, is_nominal_instance};

use super::conformance::ATTR_KEY_VALUE;
use super::param::value::{PayloadValue, export_value, import_value};
use super::param::{ParamAttr, ParamPayload, PayloadNode, export_param, import_param};
use super::pog::OptionalType;
use super::types::{
    GeneratorType, ParamListType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType,
};
use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, materialize_constant};
use crate::hlcf::ops::{is_bool_scalar, is_condition, new_op};
use crate::interp::UninitMemAttr;
use crate::lit::types::StructType;
use crate::mojito::MetaTupleType;
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CONST_FORM, ATTR_KEY_MOJITO_INLINE_COUNT_FORM, ATTR_KEY_MOJITO_INLINED_FRAMES,
    ATTR_KEY_MOJITO_SOURCE_SITES, ConstFormAttr, PayloadConstForm, SourceSitesAttr,
};
use crate::types::{ExportContext, PayloadDtype, PayloadTyArg, export_type, import_type, read};

pliron::dict_key!(
    /// The key of a `kgen.source_loc`'s inline count ([`ConstantAttr`]).
    ATTR_KEY_INLINE_COUNT,
    "inlineCount"
);

/// A constant's typed value attribute, with the MIR form it stands for
/// where the value alone reads as another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Constant {
    pub value: ConstantAttr,
    pub form: Option<ConstFormAttr>,
}

/// The typed attributes a constant op's value is: upstream's
/// `TypedAttrInterface` slot, narrowed to the two MIR spells.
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
    let form = match k {
        Const::Value(value) if closed_form(value) => Some(PayloadConstForm::Value),
        Const::Param(expr) if matches!(expr.kind(), ParamKind::Constant(_)) => {
            Some(PayloadConstForm::Param)
        }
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
    let value = match k {
        Const::Param(expr) => {
            let attr = import_param(ctx, expr)?;
            let meta = attr.get_type(ctx);
            if meta != ty && is_string_list(ctx, meta) && is_array(ctx, ty) {
                return Ok(Constant {
                    value: ConstantAttr::Param(attr.retyped(ctx, ty)),
                    form: Some(ConstFormAttr(PayloadConstForm::NameList(meta))),
                });
            }
            ConstantAttr::Param(attr)
        }
        Const::UninitMem => ConstantAttr::UninitMem(UninitMemAttr { ty }),
        closed => {
            let value = closed_value(closed).map_or_else(
                || input_err_noloc!("a closed constant has a value"),
                |value| import_value(ctx, &value),
            )?;
            ConstantAttr::Param(ParamAttr(Uniqued::new(
                ctx,
                ParamPayload {
                    ty,
                    node: PayloadNode::Constant(value),
                },
            )))
        }
    };
    Ok(Constant {
        value,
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
    fn core_mnemonic(&self) -> &'static str {
        "const"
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
            PayloadValue::KgenString(_) if read::<StringType>(ctx, result).is_none() => {
                "`!kgen.string`"
            }
            PayloadValue::Index(_) if !result.deref(ctx).is::<IndexType>() => "`index`",
            PayloadValue::Generator { .. } if read::<GeneratorType>(ctx, result).is_none() => {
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
    fn core_mnemonic(&self) -> &'static str {
        "is_run_in_comptime_interpreter"
    }
}

/// Upstream's op declares no memory effects, so it has any: its answer
/// depends on who runs it.
#[op_interface_impl]
impl SideEffects for IsRunInComptimeInterpreterOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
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
/// three as results; MIR yields one `Tuple[index, index, !kgen.string]`,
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
        (frames > inline_frames(&count)).then(|| self.reported(ctx))
    }

    /// The point the op reports where nothing inlines its function further:
    /// the site `inlineCount` frames out along the chain, the walk stopping
    /// at the outermost, as upstream's `ConvertKGENSourceLoc` reports a
    /// survivor's.
    pub fn reported(&self, ctx: &Context) -> SourcePoint {
        let frames = self
            .closed_count(ctx)
            .map_or(0, |count| inline_frames(&count));
        self.sites(ctx)
            .and_then(|sites| {
                let site = sites.0.get(frames).or_else(|| sites.0.last())?;
                Some(site.point.reported())
            })
            .unwrap_or_else(SourcePoint::unknown)
    }

    /// The inline count, when it is closed.
    fn closed_count(self, ctx: &Context) -> Option<Const> {
        let count = self.inline_count(ctx)?;
        let count = export_constant(ctx, &ExportContext::default(), &count).ok()?;
        (!matches!(count, Const::Param(_))).then_some(count)
    }
}

/// `SourceLocOp::fold`: the `(line, column, file)` its count names.
#[op_interface_impl]
impl FoldInterface for SourceLocOp {
    fn fold(&self, ctx: &Context, _adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        Some(FoldResult::Constant(Const::Value(
            self.reached(ctx)?.value(),
        )))
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for SourceLocOp {
    fn core_mnemonic(&self) -> &'static str {
        "kgen.source_loc"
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
        if !count.deref(ctx).is::<IndexType>() && count != int {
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
    materialize_constant(ctx, &Const::Value(point.value()), ty, place)
}

/// The attribute standing for the compile-time condition `value`. A
/// `Const::Param` that is itself a `!kgen.scalar<bool>` constant is
/// refused, as export would read it back as a `Const::Bool`.
pub fn import_const(ctx: &Context, value: &Const) -> Result<ParamAttr> {
    match value {
        Const::Bool(value) => Ok(ParamAttr(Uniqued::new(
            ctx,
            ParamPayload {
                ty: bool_scalar(ctx),
                node: PayloadNode::Constant(PayloadValue::Bool(*value)),
            },
        ))),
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

/// The constant `attr` stands for, the inverse of [`import_const`].
pub fn export_const(ctx: &Context, params: &ExportContext, attr: &ParamAttr) -> Result<Const> {
    match constant_bool(ctx, attr) {
        Some(value) => Ok(Const::Bool(value)),
        None => export_param(ctx, params, attr).map(Const::Param),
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
const fn closed_form(value: &CtValue) -> bool {
    matches!(
        value,
        CtValue::Int(_)
            | CtValue::Float(_)
            | CtValue::IntLiteral(_)
            | CtValue::FloatLiteral(_)
            | CtValue::Bool(_)
            | CtValue::Str(_)
            | CtValue::FuncSymbol(_)
            | CtValue::Dtype(_)
            | CtValue::None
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
        read::<StringType>(ctx, *element).is_some()
            || read::<StructType>(ctx, *element)
                .is_some_and(|literal| literal.symbol == LangItem::StringLiteral.linked())
    };
    if let Some(ParamListType(element)) = read(ctx, meta) {
        return read::<StringType>(ctx, element).is_some();
    }
    read::<MetaTupleType>(ctx, meta).is_some_and(|tuple| tuple.0.iter().all(is_string))
}

/// Whether `ty` is an `Array[T, n]` application.
fn is_array(ctx: &Context, ty: TypeHandle) -> bool {
    read::<StructType>(ctx, ty).is_some_and(|array| {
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
    let Some(tuple) = read::<StructType>(ctx, ty) else {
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
        && line.deref(ctx).is::<IndexType>()
        && column.deref(ctx).is::<IndexType>()
        && read::<StringType>(ctx, *file).is_some()
}

#[cfg(test)]
mod tests;
