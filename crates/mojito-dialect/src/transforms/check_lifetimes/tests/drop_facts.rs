//! The dialects' register-loan facts over hand-built bodies the parametric
//! import makes, each the answer MIR's `DropFacts` gives the same body: a
//! scalar read loaded at a call's setup or retained by an addressed
//! parameter, a handle's root retained through a read of it, and a region
//! op's owned result carrying its own root.

use mojito_ast::ast::ArgConvention;
use mojito_mir::mir::{FuncRef, MirInstr, MirPlace, MirProgram, MirTerm, Proj, Reg};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::printable::Printable;

use super::super::LifetimeCheck;
use super::super::register_loans::DropFacts;
use super::super::values::DropValues;
use super::{COND, X, Y, block, define, function, take};
use crate::export::mir_ordered_ops;
use crate::hlcf::ops::IfOp;
use crate::kgen::call::CallOp;
use crate::kgen::call::tests::declaration;
use crate::kgen::ops::GeneratorOp;
use crate::lit::var::RefStoreOp;
use crate::lit::var::tests::{int, module, nominal, place, slotted};
use crate::transforms::lower_lit_types::module_functions;
use mojito_mir::mir::loan_lattice::CalleeRefParams;

/// The facts of `program`'s one body, with its layout, its context, and
/// its generator.
fn facts(program: &MirProgram) -> (DropFacts, DropValues, Context, Ptr<Operation>) {
    let (ctx, module) = module(program);
    let generator = module_functions(&ctx, module)
        .into_iter()
        .find(|function| Operation::is_op::<GeneratorOp>(*function, &ctx))
        .unwrap();
    let check = LifetimeCheck::new(&program.declarations);
    let callees = CalleeRefParams::of(&program.declarations, &[]);
    let (_, values, facts) = check
        .drop_facts(&ctx, generator, &callees)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    (facts, values, ctx, generator)
}

/// The first op of `generator` that is a `T`.
fn first<T: pliron::op::Op>(ctx: &Context, generator: Ptr<Operation>) -> Ptr<Operation> {
    mir_ordered_ops(ctx, generator)
        .into_iter()
        .find(|op| Operation::is_op::<T>(*op, ctx))
        .unwrap()
}

/// A call of `callee` with `args`, its result `dest`.
fn call(dest: u32, callee: &str, args: Vec<Reg>) -> MirInstr {
    MirInstr::Call {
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
    }
}

/// `f(x: (Int, S))` reading `x[0]` into `%r1` and calling `show(%r1)`,
/// whose one `Int` parameter takes `convention`.
fn read_then_show(convention: Option<ArgConvention>) -> MirProgram {
    let pair = Ty::new(TyKind::Tuple(vec![Ty::int(), nominal()]));
    let element = place(0, &pair, vec![(Proj::ConstIndex(0), Ty::int())]);
    let mut program = slotted(
        1,
        &[("x", pair)],
        &[(0, Ty::int()), (1, Ty::int()), (2, Ty::none())],
        vec![
            int(0, 0),
            MirInstr::LoadPlace {
                dest: Reg(1),
                place: element,
            },
            call(2, "show", vec![Reg(1)]),
        ],
    );
    let mut show = declaration("show", &[Ty::int()], Ty::none());
    show.param_conventions = vec![convention];
    show.ref_params = show.conventions_mask();
    program.declarations.functions.push(show);
    program
}

#[test]
fn a_scalar_read_is_loaded_at_the_setup_of_a_call_taking_it_by_value() {
    let (facts, values, ctx, generator) = facts(&read_then_show(None));
    let uses = facts.uses(first::<CallOp>(&ctx, generator));
    assert_eq!(uses.loaded, vec![values.set().whole(X)]);
    assert!(uses.retained.is_empty());
}

#[test]
fn a_scalar_read_is_retained_by_a_call_taking_it_by_address() {
    let (facts, values, ctx, generator) = facts(&read_then_show(Some(ArgConvention::Mut)));
    let uses = facts.uses(first::<CallOp>(&ctx, generator));
    assert!(uses.loaded.is_empty());
    assert_eq!(uses.retained, vec![values.set().whole(X)]);
}

#[test]
fn a_handle_keeps_its_root_alive_through_a_read_of_it() {
    let referent = Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent: nominal(),
        origin: mojito_types::origin::Origin::Untracked { mutable: false },
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    }));
    let mut program = slotted(
        1,
        &[("x", nominal())],
        &[
            (0, Ty::int()),
            (1, referent),
            (2, nominal()),
            (3, Ty::none()),
        ],
        vec![
            int(0, 0),
            MirInstr::MakeRef {
                dest: Reg(1),
                place: MirPlace::root(X, Some(nominal())),
            },
            MirInstr::ReadRef {
                dest: Reg(2),
                reference: Reg(1),
            },
            call(3, "keep", vec![Reg(2)]),
        ],
    );
    program
        .declarations
        .functions
        .push(declaration("keep", &[nominal()], Ty::none()));
    let (facts, values, ctx, generator) = facts(&program);
    let uses = facts.uses(first::<CallOp>(&ctx, generator));
    assert_eq!(uses.retained, vec![values.set().whole(X)]);
}

#[test]
fn a_region_ops_owned_result_carries_its_own_root() {
    let if_op = MirInstr::If {
        results: vec![Reg(3)],
        cond: Reg(COND),
        then: Box::new(block(vec![take(X, 1)], MirTerm::Yield(vec![Reg(1)]))),
        else_args: Vec::new(),
        elifs: Vec::new(),
        orelse: Box::new(block(vec![take(Y, 2)], MirTerm::Yield(vec![Reg(2)]))),
    };
    let program = function(
        vec![if_op, define(Y, 3)],
        MirTerm::Return(Some(Reg(0))),
        None,
    );
    let (facts, values, ctx, generator) = facts(&program);
    let result = values
        .register_refs(first::<IfOp>(&ctx, generator).deref(&ctx).results())
        .pop()
        .unwrap();
    assert_eq!(facts.op_defined(first::<IfOp>(&ctx, generator)), &[result]);
    let definition = mir_ordered_ops(&ctx, generator)
        .into_iter()
        .filter(|op| Operation::is_op::<RefStoreOp>(*op, &ctx))
        .last()
        .unwrap();
    let uses = facts.uses(definition);
    assert_eq!(uses.retained, vec![result]);
    assert_eq!(uses.ended, vec![result.root]);
}
