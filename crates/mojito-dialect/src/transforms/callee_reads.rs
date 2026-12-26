//! What the ops of a lowered generator call, run, and name of its
//! module's functions, as a call-graph pass follows them.
//!
//! Upstream's `CallGraph` reads an op's `CallOpInterface` callee and the
//! symbols its attributes hold. Before elaboration a call through a bound
//! names its requirement, and a copy, move, or drop may name no member, so
//! the member its value's type records is read beside them
//! ([`LifecycleRuns`]).

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::InfixOp;
use mojito_checked::declarations::Declarations;
use mojito_types::types::Ty;

use crate::attr_type_walker::attribute_parts;
use crate::export::binary_operator;
use crate::kgen::call::{CallOp, CallOpInterface, CallParamOp, RaiseEdgeInterface};
use crate::kgen::constant::{ParamConstantOp, export_constant};
use crate::kgen::module::KgenModule;
use crate::kgen::variant::VariantCreateOp;
use crate::lifecycle_rules::destroyed_by;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::call::{CallMethodOp, PayloadResultAdapter, name_of};
use crate::mojito::lifecycle::{DropRegOp, PointerDestroyOp, ValueCopyOp, ValueMoveOp, destructor};
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::variant::constructor;
use crate::parameter_reads::LiftedBodies;
use crate::rewriter::{arguments, nested_ops, region_blocks, results};
use crate::struct_reads::StructReads;
use crate::transforms::lifecycle_calls::destroy_witness;
use crate::types::{ExportContext, export_type};
use crate::value::Const;

/// The edges a pre-elaboration call-graph pass walks from the function op
/// `function`, which `name` names: each callee `followed` accepts, once.
///
/// A callee is called directly, by a call, a resolved method call, or a
/// resolved operator, through a closure or a function value the body
/// makes, or as the declared lifecycle member a drop, copy, or move runs
/// ([`LifecycleRuns::callees`]), in its regions too; or is a lifted body it
/// or its signature names.
///
/// # Errors
///
/// A type or an attribute part that does not export, `followed`'s, or
/// [`KgenModule::declaration`]'s.
pub fn followed_callees(
    ctx: &Context,
    params: &ExportContext,
    (name, function): (&str, Ptr<Operation>),
    (symbols, declarations): (&KgenModule, &Declarations),
    followed: impl Fn(&str) -> Result<bool>,
) -> Result<Vec<String>> {
    let ops = nested_ops(ctx, function);
    let mut callees = Vec::new();
    let mut lifted = LiftedBodies::new();
    if let Some(declaration) = symbols.declaration(ctx, name)? {
        lifted.signature(declaration);
    }
    let mut types: HashSet<TypeHandle> = region_blocks(ctx, function)
        .into_iter()
        .flat_map(|block| arguments(ctx, block))
        .map(|argument| argument.get_type(ctx))
        .collect();
    for &op in &ops {
        callees.extend(match Operation::get_op::<OperatorCallOp>(op, ctx) {
            Some(call) => call.gap(ctx).map(|gap| gap.resolved),
            None => direct_callee(ctx, op),
        });
        callees.extend(function_value(ctx, params, op)?);
        for part in attribute_parts(ctx, params, op)? {
            lifted.value(&part);
        }
        types.extend(op_values(ctx, op).map(|value| value.get_type(ctx)));
    }
    for ty in types {
        lifted.ty(&export_type(ctx, params, ty)?);
    }
    callees.extend(LifecycleRuns::of(ctx, params, ops)?.callees(declarations));
    callees.extend(lifted.finish());
    let mut seen = HashSet::new();
    let mut edges = Vec::new();
    for callee in callees {
        if followed(&callee)? && seen.insert(callee.clone()) {
            edges.push(callee);
        }
    }
    Ok(edges)
}

/// The rows of `functions` that call each callee directly
/// ([`direct_callee`]), in their regions too, each row once, ascending.
pub fn direct_callers(
    ctx: &Context,
    functions: impl IntoIterator<Item = Ptr<Operation>>,
) -> HashMap<String, Vec<usize>> {
    let mut callers: HashMap<String, Vec<usize>> = HashMap::new();
    for (row, function) in functions.into_iter().enumerate() {
        for callee in nested_ops(ctx, function)
            .into_iter()
            .filter_map(|op| direct_callee(ctx, op))
        {
            let rows = callers.entry(callee).or_default();
            if rows.last() != Some(&row) {
                rows.push(row);
            }
        }
    }
    callers
}

/// The callee `op` calls directly, whose removed arguments its operands
/// bind: a call's, a resolved method call's, or a resolved operator's
/// dunder.
pub fn direct_callee(ctx: &Context, op: Ptr<Operation>) -> Option<String> {
    if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
        return call.callee(ctx).map(|callee| callee.symbol);
    }
    if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        return call.gap(ctx).and_then(|gap| name_of(&gap.resolved));
    }
    let call = Operation::get_op::<OperatorCallOp>(op, ctx)?;
    binary_operator(ctx, op).and_then(InfixOp::operator_method)?;
    call.gap(ctx).map(|gap| gap.resolved)
}

/// The callee of the call or resolved operator `op`, or the requirement a
/// witness call names.
pub fn call_target(ctx: &Context, op: Ptr<Operation>) -> Option<String> {
    if let Some(call) = Operation::get_op::<OperatorCallOp>(op, ctx) {
        return call.gap(ctx).map(|gap| gap.resolved);
    }
    direct_callee(ctx, op).or_else(|| {
        Operation::get_op::<CallParamOp>(op, ctx)?
            .callee(ctx)
            .map(|witness| witness.witness_name)
    })
}

/// The function whose closure `op` makes, or whose constant it
/// materializes.
///
/// # Errors
///
/// A constant that does not export.
pub fn function_value(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
) -> Result<Option<String>> {
    if let Some(closure) = Operation::get_op::<ClosureMakeOp>(op, ctx) {
        return Ok(closure.callee(ctx).map(|callee| callee.symbol));
    }
    let Some(constant) =
        Operation::get_op::<ParamConstantOp>(op, ctx).and_then(|constant| constant.constant(ctx))
    else {
        return Ok(None);
    };
    Ok(match export_constant(ctx, params, &constant)? {
        Const::Function(function) | Const::FunctionInstance { function, .. } => {
            Some(function.to_string())
        }
        _ => None,
    })
}

/// The values `op` defines: its results and its regions' entry arguments.
pub fn op_values(ctx: &Context, op: Ptr<Operation>) -> impl Iterator<Item = Value> {
    results(ctx, op).into_iter().chain(
        region_blocks(ctx, op)
            .into_iter()
            .flat_map(|block| arguments(ctx, block)),
    )
}

/// What ops of a lowered body tear down, copy, and move.
#[derive(Default)]
pub struct LifecycleRuns {
    /// The type of each value a drop, a storage destroy, or a destroy
    /// witness naming no destructor ends.
    pub destroyed: Vec<Ty>,
    /// The type of each value a copy naming no constructor copies.
    pub copied: Vec<Ty>,
    /// The type of each value a move naming no constructor moves.
    pub moved: Vec<Ty>,
    /// The type of each value copied with no copy op: a variant's payload
    /// and a method or witness result read through its reference, naming
    /// no constructor.
    pub adapted: Vec<Ty>,
    /// The member each drop, copy, and move naming one runs.
    pub named: Vec<String>,
}

impl LifecycleRuns {
    /// Those of `ops`.
    ///
    /// # Errors
    ///
    /// A type that does not export.
    pub fn of(
        ctx: &Context,
        params: &ExportContext,
        ops: impl IntoIterator<Item = Ptr<Operation>>,
    ) -> Result<Self> {
        let mut runs = Self::default();
        for op in ops {
            let operand = || op.deref(ctx).get_operand(0).get_type(ctx);
            let result = || op.deref(ctx).get_result(0).get_type(ctx);
            let export = |ty| export_type(ctx, params, ty);
            if Operation::is_op::<DropRegOp>(op, ctx) {
                match destructor(ctx, op) {
                    Some(member) => runs.named.push(member.symbol),
                    None => runs.destroyed.push(export(operand())?),
                }
            } else if let Some(destroy) = Operation::get_op::<PointerDestroyOp>(op, ctx) {
                match (destructor(ctx, op), destroy.element(ctx)) {
                    (Some(member), _) => runs.named.push(member.symbol),
                    (None, Some(element)) => runs.destroyed.push(export(element)?),
                    (None, None) => {}
                }
            } else if let Some(witness) = destroy_witness(ctx, op).and_then(|call| call.callee(ctx))
            {
                runs.destroyed.push(export(witness.type_value)?);
            } else if Operation::is_op::<ValueCopyOp>(op, ctx) {
                match constructor(ctx, op) {
                    Some(member) => runs.named.push(member.symbol),
                    None => runs.copied.push(export(result())?),
                }
            } else if Operation::is_op::<ValueMoveOp>(op, ctx) {
                match constructor(ctx, op) {
                    Some(member) => runs.named.push(member.symbol),
                    None => runs.moved.push(export(result())?),
                }
            } else if Operation::is_op::<VariantCreateOp>(op, ctx) && constructor(ctx, op).is_none()
            {
                runs.adapted.push(export(operand())?);
            }
            if let Some(copied) = adapted_result(ctx, op) {
                runs.adapted.push(export(copied.get_type(ctx))?);
            }
        }
        Ok(runs)
    }

    /// The declared members a drop, copy, or move op runs: those named, and
    /// those `declarations` record for each unnamed one's type, a struct
    /// without one running its fields'.
    pub fn callees(self, declarations: &Declarations) -> BTreeSet<String> {
        let structs = StructReads::new(declarations);
        let destroyed = destroyed_by(
            self.destroyed.into_iter().map(|ty| (ty, true)).collect(),
            declarations,
        );
        let mut callees: BTreeSet<String> = self.named.into_iter().collect();
        for (member, types) in [
            ("__deinit__", &destroyed.structs),
            ("__copyinit__", &self.copied),
            ("__moveinit__", &self.moved),
        ] {
            for ty in types {
                callees.extend(structs.member_symbols(ty, member));
            }
        }
        callees
    }
}

/// The result of the method or witness call `op` copied out of the
/// reference its callee returns, when no constructor is named for it.
fn adapted_result(ctx: &Context, op: Ptr<Operation>) -> Option<Value> {
    let copies = |adapter: &PayloadResultAdapter| {
        matches!(adapter, PayloadResultAdapter::CopyIteratorReference(name)
            if name_of(name).is_none())
    };
    if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        return copies(&call.gap(ctx)?.result_adapter)
            .then(|| call.value_result(ctx))
            .flatten();
    }
    let call = Operation::get_op::<CallParamOp>(op, ctx)?;
    copies(&call.gap(ctx)?.result_adapter)
        .then(|| call.value_result(ctx))
        .flatten()
}
