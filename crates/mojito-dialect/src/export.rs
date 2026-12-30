//! The queries of an op a pass or a backend reads: the register a value
//! stands for, the source operator an op applies, the place an access
//! reaches, and a body's ops and values in source order.
//!
//! A value stands for the register its given name `r<N>` names
//! ([`value_register`]), and the ops and values of a body are listed in source
//! order ([`ordered_ops`], [`defined_values`]).

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneResultInterface;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};

use crate::hlcf::ops::{IfOp, MatchOp};
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    FloorDivSOp as IndexFloorDivSOp, MulOp as IndexMulOp, ShrSOp as IndexShrSOp,
    SubOp as IndexSubOp,
};
use crate::kgen::call::RaiseEdgeInterface;
use crate::kgen::memory::{GepIndex, gep_index};
use crate::kgen::param::binder::ParamId;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::ops::{ELSE_REGION, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp};
use crate::lit::var::{GerElement, RefStructGerOp, VarDeclOp};
use crate::mlir::{CmpPredicate, PopOp};
use crate::mojito::scalar::{NotOp, OperatorCallOp};
use crate::mojito::slot::{
    PayloadProject, PayloadVar, PlaceAttr, RefProjectOp, SlotsAttr, referent,
};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, PayloadParamId};
use crate::place::{Place, Proj};
use crate::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, OffsetOp, PointerToIndexOp,
    RemOp, RoundOp, SelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp, StringAddressOp,
    StringSizeOp, SubOp, TruncOp,
};
use crate::value::Reg;

/// The register a value's given name `r<N>` names.
pub fn value_register(ctx: &Context, value: Value) -> Result<u32> {
    let name = value.given_name(ctx);
    let reg = name
        .as_ref()
        .and_then(|name| name.as_ref().strip_prefix('r')?.parse().ok());
    reg.map_or_else(
        || input_err_noloc!("a value is named after its register, `r<N>`"),
        Ok,
    )
}

/// The arguments, by slot, and the compile-time parameters
/// `remove-unused-params` recorded it removed from the function op
/// `function`, which its `mojito.body` names; none when it carries no
/// record.
pub fn body_removals(ctx: &Context, function: Ptr<Operation>) -> (Vec<u32>, Vec<ParamId>) {
    function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map_or_else(Default::default, |body| {
            (
                body.removed_args.clone(),
                body.removed_params.iter().map(param_id).collect(),
            )
        })
}

/// The named values the ops of `block` define, at any depth, in source order.
///
/// Each op gives its results, a raising op's flag last; then the entry
/// arguments of its regions; then the ops those regions hold, regions in
/// source order ([`ordered_regions`]). A value named after no register, such
/// as an argument of the `else` a `lit.try` does not have, is left out.
pub fn defined_values(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Value> {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    ops_defined_values(ctx, &ops)
}

/// [`defined_values`] of the ops `ops`, a run of a block's.
pub fn ops_defined_values(ctx: &Context, ops: &[Ptr<Operation>]) -> Vec<Value> {
    let mut values = Vec::new();
    push_defined_values(ctx, ops, &mut values);
    values.retain(|value| value_register(ctx, *value).is_ok());
    values
}

/// The ops `op` holds, below it, in source order.
///
/// Each comes before the ops its regions hold, regions in source order
/// ([`ordered_regions`]).
pub fn ordered_ops(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    push_ordered_ops(ctx, op, &mut ops);
    ops
}

/// The binary operator the scalar op `op` applies: a `pop` or `index`
/// arithmetic, bitwise, or compare op, or a `mojito.operator_call`; `None` for
/// any other op.
pub fn binary_operator(ctx: &Context, op: Ptr<Operation>) -> Option<InfixOp> {
    match scalar_form(ctx, op)? {
        ScalarForm::Binary(operator) => Some(operator),
        ScalarForm::Operator => {
            let gap = Operation::get_op::<OperatorCallOp>(op, ctx)?.gap(ctx)?;
            InfixOp::ALL
                .into_iter()
                .find(|operator| operator.symbol() == gap.operator)
        }
        _ => None,
    }
}

/// The prefix operator the scalar op `op` applies; `None` for any other op.
pub fn prefix_operator(ctx: &Context, op: Ptr<Operation>) -> Option<PrefixOp> {
    match scalar_form(ctx, op)? {
        ScalarForm::Unary(operator) => Some(operator),
        _ => None,
    }
}

/// The op a scalar op stands for.
#[derive(Debug, Clone, Copy)]
pub enum ScalarForm {
    Binary(InfixOp),
    Operator,
    Unary(PrefixOp),
    Pop(PopOp),
    BuiltinCast,
    Select,
}

/// The form of the scalar op `op`; `None` when `op` is none, or a compare
/// without its predicate.
pub fn scalar_form(ctx: &Context, op: Ptr<Operation>) -> Option<ScalarForm> {
    macro_rules! first_of {
        ($($ty:ty => $form:expr),* $(,)?) => {
            $(if Operation::is_op::<$ty>(op, ctx) {
                return Some($form);
            })*
        };
    }
    first_of!(
        AddOp => ScalarForm::Binary(InfixOp::Add),
        SubOp => ScalarForm::Binary(InfixOp::Sub),
        MulOp => ScalarForm::Binary(InfixOp::Mul),
        DivOp => ScalarForm::Binary(InfixOp::Div),
        FloorDivOp => ScalarForm::Binary(InfixOp::FloorDiv),
        ShlOp => ScalarForm::Binary(InfixOp::Shl),
        ShrOp => ScalarForm::Binary(InfixOp::Shr),
        SimdAndOp => ScalarForm::Binary(InfixOp::BitAnd),
        SimdOrOp => ScalarForm::Binary(InfixOp::BitOr),
        SimdXorOp => ScalarForm::Binary(InfixOp::BitXor),
        IndexAddOp => ScalarForm::Binary(InfixOp::Add),
        IndexSubOp => ScalarForm::Binary(InfixOp::Sub),
        IndexMulOp => ScalarForm::Binary(InfixOp::Mul),
        IndexDivSOp => ScalarForm::Binary(InfixOp::Div),
        IndexFloorDivSOp => ScalarForm::Binary(InfixOp::FloorDiv),
        IndexAndOp => ScalarForm::Binary(InfixOp::BitAnd),
        IndexShrSOp => ScalarForm::Binary(InfixOp::Shr),
        OperatorCallOp => ScalarForm::Operator,
        NegOp => ScalarForm::Unary(PrefixOp::Neg),
        NotOp => ScalarForm::Unary(PrefixOp::Not),
        RemOp => ScalarForm::Pop(PopOp::Rem),
        AbsOp => ScalarForm::Pop(PopOp::Abs),
        RoundOp => ScalarForm::Pop(PopOp::Round),
        FloorOp => ScalarForm::Pop(PopOp::Floor),
        CeilOp => ScalarForm::Pop(PopOp::Ceil),
        TruncOp => ScalarForm::Pop(PopOp::Trunc),
        FmaOp => ScalarForm::Pop(PopOp::Fma),
        MaxOp => ScalarForm::Pop(PopOp::Max),
        MinOp => ScalarForm::Pop(PopOp::Min),
        StringSizeOp => ScalarForm::Pop(PopOp::StringSize),
        StringAddressOp => ScalarForm::Pop(PopOp::StringAddress),
        DTypeToUi8Op => ScalarForm::Pop(PopOp::DtypeToUi8),
        DTypeFromUi8Op => ScalarForm::Pop(PopOp::DtypeFromUi8),
        PointerToIndexOp => ScalarForm::Pop(PopOp::PointerToIndex),
        OffsetOp => ScalarForm::Pop(PopOp::Offset),
        CastToBuiltinOp => ScalarForm::BuiltinCast,
        CastFromBuiltinOp => ScalarForm::BuiltinCast,
        SelectOp => ScalarForm::Select,
    );
    if let Some(compare) = Operation::get_op::<CmpOp>(op, ctx) {
        let predicate = compare.predicate(ctx)?.export();
        return Some(compare_form(predicate));
    }
    let compare = Operation::get_op::<IndexCmpOp>(op, ctx)?;
    Some(compare_form(compare.predicate(ctx)?.export()))
}

/// The place an access op of the body `name` reaches through
/// `reference`, carrying `place`: its root slot, which `slot_of` finds by
/// its reference, and the steps from it.
///
/// # Errors
///
/// A reference no chain of steps leads to from a slot.
pub(crate) fn chain_place(
    ctx: &Context,
    slot_of: impl Fn(Value) -> Option<u32>,
    name: &str,
    reference: Value,
    place: &PlaceAttr,
) -> Result<Place> {
    let mut steps = Vec::new();
    let mut at = reference;
    let root = loop {
        if let Some(slot) = slot_of(at) {
            break slot;
        }
        let shape = || {
            pliron::input_error_noloc!("a place of `{name}` is reached from a slot by its steps")
        };
        let op = at.defining_op().ok_or_else(shape)?;
        let ty = referent(ctx, at.get_type(ctx)).ok_or_else(shape)?;
        let step = if let Some(ger) = Operation::get_op::<RefStructGerOp>(op, ctx) {
            match ger.element(ctx).ok_or_else(shape)? {
                GerElement::Field(name) => Proj::Field(name),
                GerElement::Index(GepIndex::Known(index)) => Proj::ConstIndex(index as usize),
                GerElement::Index(GepIndex::Expr(index)) => Proj::FieldAt(index),
            }
        } else if let Some(project) = Operation::get_op::<RefProjectOp>(op, ctx) {
            match project.step(ctx).ok_or_else(shape)? {
                PayloadProject::Index => {
                    let index = op.deref(ctx).get_operand(1);
                    Proj::Index(Reg(value_register(ctx, index)?))
                }
                PayloadProject::Variant => {
                    let alternative = gep_index(ctx, op).ok_or_else(shape)?;
                    Proj::Variant(alternative)
                }
                PayloadProject::Rebind => Proj::Rebind,
            }
        } else {
            return Err(shape());
        };
        steps.push((step, ty));
        at = op.deref(ctx).get_operand(0);
    };
    let optional = |ty: &OptionalType| match ty {
        OptionalType::Some(ty) => Some(*ty),
        OptionalType::Absent => None,
    };
    let (proj, projection_tys) = steps.into_iter().rev().unzip();
    Ok(Place {
        root,
        root_ty: optional(&place.root_ty),
        proj,
        projection_tys,
        ty: optional(&place.ty),
        through: match place.through {
            OptionalNumber::Some(slot) => Some(slot),
            OptionalNumber::Absent => None,
        },
    })
}

/// The slots of the body `name` keeping them, whose entry block is `block`, in
/// slot order, each with what its `mojito.slots` entry or its `mojito.var`
/// keeps: its parameters' (`params`), its entry arguments, then each
/// `lit.var.decl` at the block's head.
///
/// # Errors
///
/// A body binding a parameter slot to no entry argument, or a
/// `lit.var.decl` without its `mojito.var`.
pub(crate) fn slot_values(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    params: &SlotsAttr,
    name: &str,
) -> Result<Vec<(Value, PayloadVar)>> {
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    if arguments.len() != params.0.len() {
        return input_err_noloc!(
            "`{name}` binds {} parameter slots to {} entry arguments",
            params.0.len(),
            arguments.len()
        );
    }
    let declared = block
        .deref(ctx)
        .iter(ctx)
        .map_while(|op| Operation::get_op::<VarDeclOp>(op, ctx))
        .map(|decl| {
            let var = decl.var(ctx).map(|var| var.0);
            var.map(|var| (decl.get_result(ctx), var)).ok_or_else(|| {
                pliron::input_error_noloc!("a `lit.var_decl` carries its `mojito.var`")
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(arguments
        .into_iter()
        .zip(params.0.iter().cloned())
        .chain(declared)
        .collect())
}

/// The regions of `op` in source order: an `hlcf.if`'s `then`, its elifs'
/// condition and `then` regions, then its `else`; an `hlcf.match`'s cases,
/// then its `else`; a `lit.try`'s body, its handlers, then its `else`. Every
/// other op's regions keep their order.
pub(crate) fn ordered_regions(
    ctx: &Context,
    op: Ptr<Operation>,
) -> Vec<Ptr<pliron::region::Region>> {
    let regions: Vec<_> = op.deref(ctx).regions().collect();
    if regions.is_empty() {
        return regions;
    }
    if Operation::is_op::<IfOp>(op, ctx) {
        let mut ordered = vec![regions[0]];
        ordered.extend(regions.iter().skip(2).copied());
        ordered.push(regions[1]);
        ordered
    } else if Operation::is_op::<MatchOp>(op, ctx) {
        let mut ordered = regions[1..].to_vec();
        ordered.push(regions[0]);
        ordered
    } else if Operation::is_op::<TryOp>(op, ctx) && regions.len() > FIRST_HANDLER_REGION {
        let mut ordered = vec![regions[TRY_REGION]];
        ordered.extend(regions[FIRST_HANDLER_REGION..].iter().copied());
        ordered.push(regions[ELSE_REGION]);
        if Operation::get_op::<TryOp>(op, ctx).is_some_and(|op| op.has_finally(ctx)) {
            ordered.push(regions[FINALLY_REGION]);
        }
        ordered
    } else {
        regions
    }
}

/// The compile-time parameter a `mojito.body` names by `id`.
pub(crate) fn param_id(id: &PayloadParamId) -> ParamId {
    ParamId {
        owner: id.owner.as_str().into(),
        slot: id.slot as usize,
    }
}

/// Push the values [`ops_defined_values`] lists of `ops` onto `out`, named
/// or not.
fn push_defined_values(ctx: &Context, ops: &[Ptr<Operation>], out: &mut Vec<Value>) {
    for &op in ops {
        let results: Vec<Value> = op.deref(ctx).results().collect();
        let dynamic = Operation::get_op_dyn(op, ctx);
        let raises = pliron::op::op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())
            .is_some_and(|edge| edge.raises(ctx));
        match results.split_first() {
            Some((flag, values)) if raises => {
                out.extend_from_slice(values);
                out.push(*flag);
            }
            _ => out.extend(results),
        }
        let regions = ordered_regions(ctx, op);
        for &region in &regions {
            if let Some(entry) = region.deref(ctx).get_head() {
                out.extend(entry.deref(ctx).arguments());
            }
        }
        for region in regions {
            let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
            for inner in blocks {
                let ops: Vec<Ptr<Operation>> = inner.deref(ctx).iter(ctx).collect();
                push_defined_values(ctx, &ops, out);
            }
        }
    }
}

/// Push the ops of [`ordered_ops`] onto `out`.
fn push_ordered_ops(ctx: &Context, op: Ptr<Operation>, out: &mut Vec<Ptr<Operation>>) {
    for region in ordered_regions(ctx, op) {
        let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
        for block in blocks {
            let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
            for inner in ops {
                out.push(inner);
                push_ordered_ops(ctx, inner, out);
            }
        }
    }
}

/// The instruction computing a compare under `predicate`: the infix
/// compare, or the `pop` unsigned compare.
const fn compare_form(predicate: CmpPredicate) -> ScalarForm {
    match predicate {
        CmpPredicate::Eq => ScalarForm::Binary(InfixOp::Eq),
        CmpPredicate::Ne => ScalarForm::Binary(InfixOp::Ne),
        CmpPredicate::Lt => ScalarForm::Binary(InfixOp::Lt),
        CmpPredicate::Le => ScalarForm::Binary(InfixOp::Le),
        CmpPredicate::Gt => ScalarForm::Binary(InfixOp::Gt),
        CmpPredicate::Ge => ScalarForm::Binary(InfixOp::Ge),
        CmpPredicate::Ult => ScalarForm::Pop(PopOp::Ult),
        CmpPredicate::Ule => ScalarForm::Pop(PopOp::Ule),
        CmpPredicate::Ugt => ScalarForm::Pop(PopOp::Ugt),
        CmpPredicate::Uge => ScalarForm::Pop(PopOp::Uge),
    }
}

#[cfg(test)]
mod tests {
    use pliron::builtin::op_interfaces::SingleBlockRegionInterface;

    use super::*;
    use crate::kgen::ops::GeneratorOp;
    use crate::print::tests::verifier_case;

    /// An op's results come before its regions' entry arguments, an `if`'s
    /// elifs before its `else`, a `match`'s cases before its `else`, a
    /// `try`'s handlers before its `else`, and a raising call's flag after
    /// its value.
    #[test]
    fn defined_values_come_in_source_order() {
        for (case, registers) in [
            ("hlcf/if_elif", vec![3, 4, 5]),
            ("hlcf/match", vec![3, 1, 2]),
            ("lit/try", vec![9, 2, 1, 3, 4, 5]),
            ("kgen/call_raising", vec![1, 3]),
        ] {
            let (ctx, module) = verifier_case(case);
            let function = module
                .get_body(&ctx, 0)
                .deref(&ctx)
                .iter(&ctx)
                .find(|op| Operation::is_op::<GeneratorOp>(*op, &ctx))
                .unwrap();
            let body = function.deref(&ctx).get_region(0).deref(&ctx).get_head();
            let found: Vec<u32> = defined_values(&ctx, body.unwrap())
                .into_iter()
                .map(|value| value_register(&ctx, value).unwrap())
                .collect();
            assert_eq!(found, registers, "{case}");
        }
    }
}
