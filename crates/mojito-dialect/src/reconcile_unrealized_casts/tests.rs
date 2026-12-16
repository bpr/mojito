//! The cast and its reconciliation: each chain whose ends agree is
//! removed, a dead cast is erased, a surviving cast is refused by name,
//! and a cast with no result is malformed.

use pliron::builtin::ops::FuncOp;
use pliron::builtin::types::{FunctionType, IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::irbuild::IRStatus;
use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
use pliron::irfmt::parsers::spaced;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::parsable::parse_from_str;
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use super::{PASS_NAME, ReconcileUnrealizedCastsPass, nested_casts, reconcile_unrealized_casts};
use crate::hlcf::ops::{ReturnOp, new_op};
use crate::mojito::cast::UnrealizedConversionCastOp;

/// A `builtin.func` over arguments of `widths`, built op by op.
struct Body {
    ctx: Context,
    func: FuncOp,
}

impl Body {
    fn new(widths: &[u32]) -> Self {
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let arguments = widths.iter().map(|&width| int(&ctx, width)).collect();
        let ty = FunctionType::get(&ctx, arguments, Vec::new());
        let func = FuncOp::new(&mut ctx, Identifier::try_from("f").unwrap(), ty);
        Self { ctx, func }
    }

    fn argument(&self, index: usize) -> Value {
        self.func
            .get_entry_block(&self.ctx)
            .deref(&self.ctx)
            .get_argument(index)
    }

    fn int(&self, width: u32) -> TypeHandle {
        int(&self.ctx, width)
    }

    fn cast(&mut self, inputs: Vec<Value>, widths: &[u32]) -> UnrealizedConversionCastOp {
        let outputs = widths.iter().map(|&width| self.int(width)).collect();
        let cast = UnrealizedConversionCastOp::new(&mut self.ctx, inputs, outputs);
        self.append(cast.get_operation());
        cast
    }

    /// An `hlcf.return` of `values`, the one reader that is not a cast.
    fn ret(&mut self, values: Vec<Value>) -> Ptr<Operation> {
        let ret: ReturnOp = new_op(&mut self.ctx, Vec::new(), values, 0);
        self.append(ret.get_operation());
        ret.get_operation()
    }

    fn append(&self, op: Ptr<Operation>) {
        op.insert_at_back(self.func.get_entry_block(&self.ctx), &self.ctx);
    }

    fn reconcile(&mut self) -> pliron::result::Result<IRStatus> {
        ReconcileUnrealizedCastsPass
            .run(
                self.func.get_operation(),
                &mut self.ctx,
                &mut AnalysisManager::default(),
            )
            .map(|result| result.ir_changed)
    }

    fn casts(&self) -> usize {
        nested_casts(&self.ctx, self.func.get_operation()).len()
    }

    fn operands(&self, op: Ptr<Operation>) -> Vec<Value> {
        op.deref(&self.ctx).operands().collect()
    }
}

fn int(ctx: &Context, width: u32) -> TypeHandle {
    IntegerType::get(ctx, width, Signedness::Signless).into()
}

#[test]
fn a_cast_pair_whose_ends_agree_is_removed() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let narrow = body.cast(vec![a], &[32]);
    let wide = body.cast(narrow.outputs(&body.ctx), &[64]);
    let ret = body.ret(wide.outputs(&body.ctx));
    assert_eq!(body.reconcile().unwrap(), IRStatus::Changed);
    assert_eq!(body.operands(ret), vec![a]);
    assert_eq!(body.casts(), 0);
}

#[test]
fn an_identity_cast_is_removed() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let same = body.cast(vec![a], &[64]);
    let ret = body.ret(same.outputs(&body.ctx));
    body.reconcile().unwrap();
    assert_eq!(body.operands(ret), vec![a]);
    assert_eq!(body.casts(), 0);
}

/// A chain reconciles at the nearest cast up it that takes its output
/// types, past casts whose types differ.
#[test]
fn a_chain_reconciles_at_its_matching_end() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let first = body.cast(vec![a], &[32]);
    let second = body.cast(first.outputs(&body.ctx), &[16]);
    let third = body.cast(second.outputs(&body.ctx), &[64]);
    let ret = body.ret(third.outputs(&body.ctx));
    body.reconcile().unwrap();
    assert_eq!(body.operands(ret), vec![a]);
    assert_eq!(body.casts(), 0);
}

/// A cast of several values reconciles them pairwise, in order.
#[test]
fn a_cast_of_several_values_reconciles_in_order() {
    let mut body = Body::new(&[64, 32]);
    let (a, b) = (body.argument(0), body.argument(1));
    let packed = body.cast(vec![a, b], &[8]);
    let unpacked = body.cast(packed.outputs(&body.ctx), &[64, 32]);
    let ret = body.ret(unpacked.outputs(&body.ctx));
    body.reconcile().unwrap();
    assert_eq!(body.operands(ret), vec![a, b]);
    assert_eq!(body.casts(), 0);
}

/// A cast no value reads is erased, and so is the chain above it.
#[test]
fn a_dead_cast_chain_is_erased() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let first = body.cast(vec![a], &[32]);
    body.cast(first.outputs(&body.ctx), &[16]);
    body.ret(Vec::new());
    assert_eq!(body.reconcile().unwrap(), IRStatus::Changed);
    assert_eq!(body.casts(), 0);
}

#[test]
fn a_body_without_casts_is_unchanged() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    body.ret(vec![a]);
    assert_eq!(body.reconcile().unwrap(), IRStatus::Unchanged);
}

/// A cast read by a value that is not a cast, with no cast up its chain
/// taking its output types, survives, and the pass refuses it by name.
#[test]
fn a_surviving_cast_is_refused_by_name() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let narrow = body.cast(vec![a], &[32]);
    body.ret(narrow.outputs(&body.ctx));
    let message = body.reconcile().unwrap_err().disp(&body.ctx).to_string();
    let named = format!(
        "`mojito.unrealized_conversion_cast` from ({}) to ({})",
        body.int(64).disp(&body.ctx),
        body.int(32).disp(&body.ctx)
    );
    for expected in [named, format!("survives `{PASS_NAME}`")] {
        assert!(message.contains(&expected), "`{expected}` not in {message}");
    }
}

/// A cast whose inputs two casts define is no chain: it survives
/// reconciliation, and the casts it reads stay.
#[test]
fn a_cast_of_two_casts_outputs_is_no_chain() {
    let mut body = Body::new(&[64, 32]);
    let (a, b) = (body.argument(0), body.argument(1));
    let left = body.cast(vec![a], &[16]);
    let right = body.cast(vec![b], &[16]);
    let inputs = [left.outputs(&body.ctx), right.outputs(&body.ctx)].concat();
    let joined = body.cast(inputs, &[64, 32]);
    body.ret(joined.outputs(&body.ctx));
    let casts = nested_casts(&body.ctx, body.func.get_operation());
    let remaining = reconcile_unrealized_casts(&mut body.ctx, casts);
    assert_eq!(remaining.len(), 3);
}

/// Only the survivors of a partly reconciled body are returned.
#[test]
fn only_the_survivors_are_returned() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let narrow = body.cast(vec![a], &[32]);
    let wide = body.cast(narrow.outputs(&body.ctx), &[64]);
    let kept = body.cast(vec![a], &[8]);
    body.ret([wide.outputs(&body.ctx), kept.outputs(&body.ctx)].concat());
    let casts = nested_casts(&body.ctx, body.func.get_operation());
    let remaining = reconcile_unrealized_casts(&mut body.ctx, casts);
    assert_eq!(
        remaining.iter().map(Op::get_operation).collect::<Vec<_>>(),
        vec![kept.get_operation()]
    );
}

/// UC1.
#[test]
fn a_cast_of_no_result_is_refused() {
    let mut body = Body::new(&[64]);
    let a = body.argument(0);
    let cast = body.cast(vec![a], &[]);
    let message = verify_operation(cast.get_operation(), &body.ctx)
        .unwrap_err()
        .disp(&body.ctx)
        .to_string();
    assert!(
        message.contains("expected at least one result for cast operation"),
        "{message}"
    );
}

/// The cast prints and parses back, any number of inputs to any number of
/// outputs.
#[test]
fn a_cast_round_trips_through_text() {
    let mut body = Body::new(&[64, 32]);
    let (a, b) = (body.argument(0), body.argument(1));
    let packed = body.cast(vec![a, b], &[8]);
    let unpacked = body.cast(packed.outputs(&body.ctx), &[64, 32, 16]);
    let fresh = body.cast(Vec::new(), &[1]);
    body.ret([unpacked.outputs(&body.ctx), fresh.outputs(&body.ctx)].concat());
    let text = body.func.get_operation().disp(&body.ctx).to_string();
    let mut other = Context::new();
    crate::register(&mut other).unwrap();
    let parsed = parse_from_str(spaced(Operation::top_level_parser()), &mut other, &text)
        .unwrap_or_else(|error| panic!("{text}\n{}", error.disp(&other)));
    assert_eq!(
        operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
        operation_hash(&body.ctx, body.func.get_operation(), &IGNORE_LOC_NAMES)
    );
}
