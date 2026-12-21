//! The dialects' owned values and drop layout over hand-built bodies the
//! parametric import makes, each answering what MIR's `RegisterEnds` and
//! `ValueSet` answer for the same body: which registers are owned, which
//! operands each instruction and terminator take ownership of, and how a
//! stored part splits its slot.

use mojito_ast::ast::ArgConvention;
use mojito_mir::mir::value_set::DenseSet;
use mojito_mir::mir::{
    FuncRef, MirBlock, MirInstr, MirPlace, MirProgram, MirTerm, OwnedStep, Proj, Reg,
    RegisterEnds as MirEnds, UseMode, instruction_regions,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::printable::Printable;

use super::super::LifetimeCheck;
use super::super::register_ends::{RegisterEnds, terminator};
use super::super::values::DropValues;
use super::{X, Y, define, function, read, returns, take};
use crate::export::{mir_ordered_ops, value_register};
use crate::kgen::call::tests::declaration;
use crate::kgen::ops::GeneratorOp;
use crate::lit::var::tests::{module, nominal, place, slotted, use_var};
use crate::transforms::lower_lit_types::module_functions;

/// What one copy answers for a body: its owned registers in order, then
/// one line per instruction or terminator taking ownership of an operand.
type Answer = (Vec<u32>, Vec<String>);

/// MIR's answer for the body `f` of `program`.
fn mir_answer(program: &MirProgram) -> Answer {
    fn walk(block: &MirBlock, ends: &MirEnds<'_>, out: &mut Vec<String>) {
        for instruction in &block.instrs {
            let (mut consumed, mut forwarded) = (Vec::new(), Vec::new());
            ends.consumed(instruction, &mut consumed);
            ends.forwarded(instruction, &mut forwarded);
            if !consumed.is_empty() || !forwarded.is_empty() {
                out.push(format!(
                    "c{:?} f{:?}",
                    registers(&consumed),
                    registers(&forwarded)
                ));
            }
            for region in instruction_regions(instruction) {
                walk(region, ends, out);
            }
        }
        let ended = ends.consumed_by(&block.term);
        if !ended.is_empty() {
            out.push(format!("t{:?}", registers(&ended)));
        }
    }
    let function = &program.functions[0].1;
    let ends = MirEnds::new(function, &program.declarations);
    let mut lines = Vec::new();
    walk(&function.body, &ends, &mut lines);
    (registers(&ends.owned_registers()), lines)
}

fn registers(regs: &[Reg]) -> Vec<u32> {
    regs.iter().map(|reg| reg.0).collect()
}

/// The dialects' answer for `program`'s imported body, beside its layout.
fn dialect_answer(program: &MirProgram) -> (Answer, DropValues, Context, Ptr<Operation>) {
    let (ctx, module) = module(program);
    let generator = module_functions(&ctx, module)
        .into_iter()
        .find(|function| Operation::is_op::<GeneratorOp>(*function, &ctx))
        .unwrap();
    let check = LifetimeCheck::new(&program.declarations);
    let (ends, values) = check
        .owned_values(&ctx, generator)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    let answer = answer(&ctx, generator, &ends);
    (answer, values, ctx, generator)
}

fn answer(ctx: &Context, generator: Ptr<Operation>, ends: &RegisterEnds) -> Answer {
    let numbers = |values: &[pliron::value::Value]| -> Vec<u32> {
        values
            .iter()
            .map(|value| value_register(ctx, *value).unwrap())
            .collect()
    };
    let mut lines = Vec::new();
    for op in mir_ordered_ops(ctx, generator) {
        if terminator(ctx, op) {
            if !ends.consumed_by(op).is_empty() {
                lines.push(format!("t{:?}", numbers(ends.consumed_by(op))));
            }
        } else if !ends.consumed(op).is_empty() || !ends.forwarded(op).is_empty() {
            lines.push(format!(
                "c{:?} f{:?}",
                numbers(ends.consumed(op)),
                numbers(ends.forwarded(op))
            ));
        }
    }
    (numbers(ends.owned_values()), lines)
}

/// Both copies' answer for `program`, which must agree.
fn agreed(program: &MirProgram) -> (Answer, DropValues, Context, Ptr<Operation>) {
    let ours = mir_answer(program);
    let theirs = dialect_answer(program);
    assert_eq!(ours, theirs.0);
    theirs
}

/// The value standing for register `reg` of `generator`.
fn value_of(ctx: &Context, generator: Ptr<Operation>, reg: u32) -> pliron::value::Value {
    crate::rewriter::named_values(ctx, generator)
        .into_iter()
        .find(|(register, _)| *register == reg)
        .map(|(_, value)| value)
        .unwrap()
}

#[test]
fn a_moving_use_is_owned_and_a_definition_consumes_it() {
    let program = function(vec![take(X, 1), define(Y, 1), read(Y, 2)], returns(), None);
    let ((owned, lines), ..) = agreed(&program);
    assert_eq!(owned, vec![1]);
    assert_eq!(lines, vec!["c[1] f[]".to_string(), "t[0]".to_string()]);
}

#[test]
fn a_copying_use_is_owned_and_a_borrow_is_not() {
    let program = function(
        vec![use_var(1, X, UseMode::Copy), read(X, 2)],
        returns(),
        None,
    );
    let ((owned, _), ..) = agreed(&program);
    assert_eq!(owned, vec![1]);
}

#[test]
fn an_owned_parameter_consumes_its_argument_and_a_read_one_does_not() {
    let call = |dest: u32, callee: &str, args: Vec<Reg>| MirInstr::Call {
        dest: Reg(dest),
        func: FuncRef(SymbolRef::new(callee)),
        raises: None,
        args,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: Vec::new(),
        spread: None,
        result: None,
    };
    let mut program = function(
        vec![
            use_var(1, X, UseMode::Copy),
            use_var(2, X, UseMode::Copy),
            call(3, "take", vec![Reg(1), Reg(2)]),
        ],
        returns(),
        None,
    );
    program.functions[0].1.reg_types.insert(3, Ty::none());
    let mut take = declaration("take", &[nominal(), nominal()], Ty::none());
    take.param_conventions = vec![Some(ArgConvention::Var), Some(ArgConvention::Imm)];
    program.declarations.functions.push(take);
    let ((owned, lines), ..) = agreed(&program);
    assert_eq!(owned, vec![1, 2]);
    assert_eq!(lines[0], "c[1] f[1]");
}

#[test]
fn a_store_into_an_element_splits_its_slot() {
    let pair = Ty::new(TyKind::Tuple(vec![nominal(), nominal()]));
    let element = place(1, &pair, vec![(Proj::ConstIndex(0), nominal())]);
    let program = slotted(
        1,
        &[("x", nominal()), ("y", pair)],
        &[(0, Ty::int()), (2, nominal())],
        vec![
            crate::lit::var::tests::int(0, 0),
            use_var(2, 0, UseMode::Copy),
            MirInstr::Store {
                place: element,
                src: Reg(2),
            },
        ],
    );
    let ((owned, _), values, ..) = agreed(&program);
    assert_eq!(owned, vec![2]);
    let set = values.set();
    assert!(set.is_split(1));
    assert_eq!(set.range(1), 1..4);
    assert_eq!(set.part(1, &[OwnedStep::Element(0)]), Some(1..2));
    assert_eq!(set.part(1, &[OwnedStep::Element(1)]), Some(2..3));
    assert_eq!(set.range(set.register_root(0)), 4..5);
    let mut live = DenseSet::default();
    set.mark_whole_bit(&mut live, 1);
    assert!(live.contains(3));
}

#[test]
fn a_whole_write_through_a_mut_parameters_own_reference_rewrites_it() {
    let through = MirPlace {
        through: Some(X),
        ..MirPlace::root(X, Some(nominal()))
    };
    let program = function(
        vec![
            take(Y, 1),
            MirInstr::MakeRef {
                dest: Reg(2),
                place: through,
            },
            MirInstr::WriteRef {
                reference: Reg(2),
                value: Reg(1),
            },
        ],
        returns(),
        Some(ArgConvention::Mut),
    );
    let mut program = program;
    program.functions[0]
        .1
        .reg_types
        .insert(2, Ty::new(TyKind::Ref(ref_to(nominal()))));
    let (_, values, ctx, generator) = agreed(&program);
    assert!(values.is_rewritten(X));
    let handle = value_of(&ctx, generator, 2);
    assert!(values.is_write_handle(handle));
    let write = mir_ordered_ops(&ctx, generator)
        .into_iter()
        .find(|op| values.rewrite(&ctx, *op).is_some());
    assert!(write.is_some());
}

/// A mutable reference to `ty`.
fn ref_to(ty: Ty) -> mojito_types::origin::RefTy {
    mojito_types::origin::RefTy {
        referent: ty,
        origin: mojito_types::origin::Origin::Untracked { mutable: true },
        mutability: mojito_types::origin::Mutability::Mutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    }
}

#[test]
fn a_terminator_consumes_what_it_carries_out() {
    let program = function(
        vec![take(X, 1), define(Y, 1)],
        MirTerm::Return(Some(Reg(0))),
        None,
    );
    let ((_, lines), ..) = agreed(&program);
    assert_eq!(lines.last().map(String::as_str), Some("t[0]"));
}
