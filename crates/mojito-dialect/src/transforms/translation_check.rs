//! `check-llvm-translation`: the refusal of what LLVM translation rejects
//! in a folded function.
//!
//! Upstream has no such pass: its conversion to LLVM and the LLVM verifier
//! report these, and `mojo build` prints each as a failed function
//! instantiation. The driver refuses them in the final concrete program
//! before either backend runs it, once its dead functions are gone: a dead
//! function's finding refuses nothing.
//!
//! An unresolved `kgen.source_loc` has no check: `lower-kgen-to-llvm`
//! converts each one.

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::input_error;
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::HMap;
use pliron::value::Value;

use mojito_ir::type_facts::{integer_constant, is_untranslatable, llvm_index_finding};
use mojito_types::mlir::AtomicOp;

use crate::kgen::call::{CallIndirectOp, CallOp, CallOpInterface};
use crate::kgen::constant::{ParamConstantOp, export_constant};
use crate::kgen::ops::{FuncOp, Signature, body_function_type};
use crate::pop::atomic::{AtomicCmpxchgOp, AtomicRmwOp, Ordering, ordering};
use crate::pop::call::CallLlvmIntrinsicOp;
use crate::types::{ExportContext, export_type};

/// The pass's name.
pub const PASS_NAME: &str = "check-llvm-translation";

/// The refusal of a function LLVM translation rejects.
///
/// The pass carries it at the function's location: a failed function
/// instantiation of `function` for `construct`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the instance `{function}` does not translate to LLVM: {construct}")]
pub struct Untranslatable {
    pub function: String,
    pub construct: String,
}

/// `check-llvm-translation` over a `builtin.module` of `kgen.func` ops,
/// changing nothing.
///
/// It refuses the first function, in the module's order, that LLVM
/// translation rejects, by its first finding: a signature, a call's
/// result, or another op's value whose type LLVM has none for, then an
/// intrinsic's index its call cannot take or an atomic read-modify-write's or
/// compare-exchange's ordering LLVM's verifier refuses.
#[derive(Debug, Default, Clone, Copy)]
pub struct TranslationCheckPass;

impl Pass for TranslationCheckPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let mut check = Check {
            ctx,
            params: ExportContext::default(),
            untranslatable: HMap::default(),
        };
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if !Operation::is_op::<FuncOp>(op, ctx) {
                continue;
            }
            if let Some(construct) = check.function(op)? {
                let error = Untranslatable {
                    function: Signature::of(ctx, op)?.symbol,
                    construct,
                };
                return Err(input_error!(op.deref(ctx).loc().clone(), error));
            }
        }
        Ok(PassResult::default())
    }
}

/// Why LLVM's verifier refuses the ordering of `op`, a `pop.atomic_rmw` or a
/// `pop.atomic_cmpxchg`. The other atomic ops verify their own, as upstream's
/// do.
pub(crate) fn atomic_ordering(ctx: &Context, op: Ptr<Operation>) -> Option<String> {
    let known = |ordering: Option<Ordering>| ordering.and_then(|ordering| ordering.known());
    if let Some(rmw) = Operation::get_op::<AtomicRmwOp>(op, ctx) {
        let ordering = known(ordering(ctx, op))?;
        return AtomicOp::Rmw(rmw.bin_op(ctx)?).ordering_error(ordering, None, false);
    }
    let exchange = Operation::get_op::<AtomicCmpxchgOp>(op, ctx)?;
    let weak = exchange.weak(ctx);
    AtomicOp::Cmpxchg { weak }.ordering_error(
        known(exchange.success_ordering(ctx))?,
        known(exchange.failure_ordering(ctx)),
        false,
    )
}

struct Check<'c> {
    ctx: &'c Context,
    params: ExportContext,
    /// Whether each type asked about mentions one LLVM has none for.
    untranslatable: HMap<TypeHandle, bool>,
}

impl Check<'_> {
    /// What LLVM translation rejects first in the `kgen.func` `func`.
    fn function(&mut self, func: Ptr<Operation>) -> Result<Option<String>> {
        let ctx = self.ctx;
        let signature: Vec<TypeHandle> = body_function_type(ctx, func)
            .iter()
            .flat_map(|ty| {
                let ty = ty.deref(ctx);
                let ty = ty.downcast_ref::<FunctionType>();
                ty.map_or_else(Vec::new, |ty| {
                    ty.arg_types().into_iter().chain(ty.res_types()).collect()
                })
            })
            .collect();
        for ty in signature {
            if self.is_untranslatable(ty)? {
                return Ok(Some("failed to convert func signature".to_string()));
            }
        }
        let mut operand = None;
        Ok(self.regions(func, true, &mut operand)?.or(operand))
    }

    /// The first value the ops `op`'s regions nest define that LLVM has no
    /// type for, the first index or atomic ordering one of them cannot take
    /// left in `operand`. An `entry` block's arguments are its function's
    /// signature.
    fn regions(
        &mut self,
        op: Ptr<Operation>,
        entry: bool,
        operand: &mut Option<String>,
    ) -> Result<Option<String>> {
        let ctx = self.ctx;
        for region in op.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                if !entry {
                    for argument in block.deref(ctx).arguments() {
                        if self.is_untranslatable(argument.get_type(ctx))? {
                            return Ok(Some(defined_by(ctx, op)));
                        }
                    }
                }
                for inner in block.deref(ctx).iter(ctx) {
                    for result in inner.deref(ctx).results() {
                        if self.is_untranslatable(result.get_type(ctx))? {
                            return Ok(Some(defined_by(ctx, inner)));
                        }
                    }
                    if operand.is_none() {
                        *operand = self
                            .intrinsic_index(inner)?
                            .or_else(|| atomic_ordering(ctx, inner));
                    }
                    if let Some(value) = self.regions(inner, false, operand)? {
                        return Ok(Some(value));
                    }
                }
            }
        }
        Ok(None)
    }

    fn is_untranslatable(&mut self, ty: TypeHandle) -> Result<bool> {
        if let Some(&known) = self.untranslatable.get(&ty) {
            return Ok(known);
        }
        let verdict = is_untranslatable(&export_type(self.ctx, &self.params, ty)?);
        self.untranslatable.insert(ty, verdict);
        Ok(verdict)
    }

    /// What LLVM translation rejects in the index operand of `op`, a
    /// `pop.call_llvm_intrinsic`.
    fn intrinsic_index(&self, op: Ptr<Operation>) -> Result<Option<String>> {
        let ctx = self.ctx;
        let Some(intrinsic) =
            Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx).and_then(|call| call.intrinsic(ctx))
        else {
            return Ok(None);
        };
        let intrinsic = export_constant(ctx, &self.params, &intrinsic)?;
        let ty = |value: Value| export_type(ctx, &self.params, value.get_type(ctx));
        let result = op.deref(ctx).results().next().map(ty).transpose()?;
        let operands = op
            .deref(ctx)
            .operands()
            .map(|operand| Ok((Some(ty(operand)?), self.integer(operand)?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(llvm_index_finding(&intrinsic, result.as_ref(), &operands))
    }

    /// The integer the constant defining `value` holds.
    fn integer(&self, value: Value) -> Result<Option<i128>> {
        let ctx = self.ctx;
        let constant = value
            .defining_op()
            .and_then(|op| Operation::get_op::<ParamConstantOp>(op, ctx))
            .and_then(|constant| constant.constant(ctx))
            .map(|constant| export_constant(ctx, &self.params, &constant))
            .transpose()?;
        Ok(constant.as_ref().and_then(integer_constant))
    }
}

/// The finding of a value of no LLVM type that `op` defines: a call's
/// result, or what upstream's conversion cannot legalize.
fn defined_by(ctx: &Context, op: Ptr<Operation>) -> String {
    if Operation::is_op::<CallIndirectOp>(op, ctx) {
        return "indirect call: failed to convert call result type".to_string();
    }
    Operation::get_op::<CallOp>(op, ctx)
        .and_then(|call| call.callee(ctx))
        .map_or_else(
            || {
                format!(
                    "failed to legalize operation '{}'",
                    Operation::get_opid(op, ctx)
                )
            },
            |callee| format!("'{}': failed to convert call result type", callee.symbol),
        )
}
