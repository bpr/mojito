//! A call's captured-owner accesses: a hand-built MIR body keeping its
//! slots, which MIR's verifier accepts, round-trips a call recording a
//! read and a write of captured owners, prints and parses, and each
//! malformed `mojito.captures` is refused with its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::printable::Printable;
use pliron::value::Value;

use mojito_ir::{FuncRef, MirCaptureAccess, Reg, UseMode};
use mojito_mir::mir::{MirInstr, MirProgram};
use mojito_types::origin::{CaptureAccess, OriginSeg, ProjectionOperand};
use mojito_types::types::Ty;

use super::{CapturesAttr, captures, set_captures};
use crate::kgen::call::tests::{declaration, first, invalid};
use crate::kgen::call::{CallOp, RaiseEdgeInterface};
use crate::kgen::constant::ParamConstantOp;
use crate::lit::var::tests::{crosses, int, module, nominal, slotted, use_var};

/// `f` calling `g(x)` through a closure that reads the captured `x` and
/// writes the interior `e` of the captured `p.a`.
fn capturing() -> MirProgram {
    let slots = [("p", nominal()), ("x", Ty::int())];
    let mut program = slotted(
        1,
        &slots,
        &[(0, Ty::int()), (1, Ty::int()), (2, Ty::int())],
        vec![
            int(1, 1),
            MirInstr::DefVar {
                var: 1,
                src: Reg(1),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            MirInstr::Call {
                dest: Reg(2),
                func: FuncRef::named("g"),
                raises: None,
                args: vec![Reg(1)],
                capture_accesses: vec![
                    MirCaptureAccess {
                        root: 1,
                        path: Vec::new(),
                        access: CaptureAccess::Read,
                    },
                    MirCaptureAccess {
                        root: 0,
                        path: vec![
                            OriginSeg::Field("a".into()),
                            OriginSeg::Interior(ProjectionOperand::Known("e".into())),
                        ],
                        access: CaptureAccess::Write,
                    },
                ],
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            },
            use_var(0, 1, UseMode::Copy),
        ],
    );
    program
        .declarations
        .functions
        .push(declaration("g", &[Ty::int()], Ty::int()));
    program
}

/// `capturing` imported, with `edit` applied to its call, given the first
/// constant's value.
fn edited(
    edit: impl FnOnce(&Context, Ptr<Operation>, Value),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (ctx, module) = module(&capturing());
    let root = module.get_operation();
    let op = first::<CallOp>(&ctx, root).expect("the call");
    let constant = first::<ParamConstantOp>(&ctx, root)
        .expect("a constant")
        .deref(&ctx)
        .get_result(0);
    edit(&ctx, op, constant);
    (ctx, module)
}

#[test]
fn a_call_recording_captured_owner_accesses_round_trips() {
    assert!(crosses(&capturing()) > 0);
}

#[test]
fn a_call_s_captured_roots_trail_its_operands() {
    let (ctx, module) = module(&capturing());
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.arguments.len(), 1);
    assert_eq!(operands.captures.len(), 2);
    assert_eq!(captures(&ctx, op).unwrap().accesses.len(), 2);
}

#[test]
fn a_call_recording_captured_owner_accesses_prints_and_parses() {
    use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
    use pliron::irfmt::parsers::spaced;
    use pliron::parsable::parse_from_str;

    let (ctx, module) = module(&capturing());
    verify_operation(module.get_operation(), &ctx).unwrap();
    let printed = module.get_operation().disp(&ctx).to_string();
    assert!(printed.contains("mojito.captures"), "{printed}");
    let mut other = Context::new();
    crate::register(&mut other).unwrap();
    let parsed =
        parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed).unwrap();
    verify_operation(parsed, &other).unwrap();
    assert_eq!(
        operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
        operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
    );
}

/// CA1 and CA2, and a call short of its captured roots.
#[test]
fn a_malformed_captures_is_refused() {
    let (ctx, module) = edited(|ctx, op, _| {
        set_captures(
            ctx,
            op,
            CapturesAttr {
                accesses: Vec::new(),
            },
        );
    });
    invalid(
        &ctx,
        module,
        "`kgen.call` carries `mojito_captures` only when it records a captured-owner access",
    );
    let (ctx, module) = edited(|ctx, op, constant| {
        let last = op.deref(ctx).get_num_operands() - 1;
        Operation::replace_operand(op, ctx, last, constant);
    });
    invalid(
        &ctx,
        module,
        "`kgen.call` names each captured owner's root by a slot",
    );
    let (ctx, module) = edited(|ctx, op, _| {
        let mut attr = captures(ctx, op).unwrap();
        let more = attr.accesses.clone();
        attr.accesses.extend(more);
        set_captures(ctx, op, attr);
    });
    invalid(
        &ctx,
        module,
        "has 3 operands, too few for its 0 leading, 0 compile-time register, 0 error slot, and 4 captured root operands",
    );
}
