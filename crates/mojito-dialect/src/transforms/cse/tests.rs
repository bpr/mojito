//! What the pass tests of `tests/dialect_passes/cse` do not spell: the
//! reads and locations two ops that look alike may not share, and the
//! function no pass rewrites.

use std::collections::HashMap;

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::AnalysisManager;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::StructConformance;
use mojito_checked::declaration::StructDeclaration;
use mojito_common::token::SourceSpan;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_symbol::symbol::MODULE_INITIALIZER;
use mojito_types::ct::CtValue;
use mojito_types::mlir::{AtomicOp, AtomicOrdering};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{
    AddressSpaceSlot, GenericConstraint, Ty, TyKind, nominal_type, storage_ty,
};

use crate::kgen::call::tests::{body, declared_body, module, program};
use crate::kgen::constant::{ParamConstantOp, SourceLocOp};
use crate::pop::memory::LoadOp;
use crate::transforms::pass_named;

/// How many ops of `T` the pass leaves in `program`'s module.
fn left<T: Op>(program: &MirProgram) -> usize {
    let (mut ctx, module) = module(program);
    let module = module.get_operation();
    let mut pass = (pass_named(super::PASS_NAME).unwrap().build)(&[]);
    pass.run(module, &mut ctx, &mut AnalysisManager::default())
        .unwrap();
    verify_operation(module, &ctx).unwrap();
    count::<T>(&ctx, module)
}

/// How many ops of `T` `op` holds at any depth.
fn count<T: Op>(ctx: &Context, op: Ptr<Operation>) -> usize {
    let held: usize = op
        .deref(ctx)
        .regions()
        .flat_map(|region| region.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .flat_map(|block| block.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .map(|inner| count::<T>(ctx, inner))
        .sum();
    held + usize::from(Operation::is_op::<T>(op, ctx))
}

/// `f(%r0: Int, %r1: !lit.ref<scalar<index>>) -> Int`, loading `%r1` twice
/// by `load`.
fn loaded_twice(load: impl Fn(Reg) -> MirInstr) -> MirProgram {
    let element = storage_ty(&Ty::int());
    let reference = Ty::lit_ref(RefTy {
        referent: element.clone(),
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::Known(0),
    });
    program(
        body(
            &[(0, Ty::int()), (1, reference)],
            &[(2, element.clone()), (3, element)],
            vec![load(Reg(2)), load(Reg(3))],
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// `name`, holding `instrs` whose results are `types` in order.
fn holding(name: &str, types: &[Ty], instrs: Vec<MirInstr>) -> MirProgram {
    let defined: Vec<_> = (0..).zip(types.iter().cloned()).collect();
    let function = body(&[], &defined, instrs, MirTerm::Return(None));
    let mut declaration = declared_body(name, &function);
    declaration.ret_ty = Ty::none();
    let mut program = program(function, vec![declaration]);
    program
        .declarations
        .functions
        .retain(|declared| declared.lowered_name == name);
    program.functions[0].0 = name.into();
    program
}

/// The declaration of the struct `name`, `TrivialRegisterPassable` with no
/// field.
fn trivial(name: &str) -> StructDeclaration {
    StructDeclaration {
        name: name.to_string(),
        module: "probe".to_string(),
        fields: Vec::new(),
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: vec![StructConformance {
            trait_name: LangItem::TrivialRegisterPassable.name().to_string(),
            conditions: vec![GenericConstraint::Bool(true)],
        }],
        register_passable: true,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        members: Vec::new(),
        witness_tables: Vec::new(),
    }
}

/// An atomic load is an effect of its own, as MLIR's `CSE` merges no op
/// whose effects it does not know to be reads.
#[test]
fn only_a_plain_load_merges() {
    let plain = loaded_twice(|dest| MirInstr::PopLoad {
        dest,
        pointer: Reg(1),
    });
    let atomic = loaded_twice(|dest| MirInstr::Atomic {
        dest: Some(dest),
        op: AtomicOp::Load,
        reference: Some(Reg(1)),
        operands: Vec::new(),
        ordering: Const::Value(CtValue::MlirAttr(format!(
            "#pop.atomic_ordering<{}>",
            AtomicOrdering::Acquire.mnemonic()
        ))),
        failure_ordering: None,
        syncscope: None,
    });
    assert_eq!(left::<LoadOp>(&plain), 1);
    assert_eq!(left::<LoadOp>(&atomic), 2);
}

/// An op's debug location is no part of it, but a `kgen.source_loc`'s call
/// sites are what it computes.
#[test]
fn a_source_location_merges_with_one_of_its_own_sites() {
    let index = || Ty::new(TyKind::Index);
    let tuple = vec![index(), index(), Ty::new(TyKind::KgenString)];
    let tuple = nominal_type("Tuple", tuple.into_iter().map(Into::into).collect());
    let located = |starts: [usize; 2]| {
        let at = |dest, start| MirInstr::SourceLoc {
            dest: Reg(dest),
            inline_count: Const::Value(CtValue::Index(0)),
            location: vec![SourceSpan::new(
                Some("probe.mojo".into()),
                (start, start + 3),
            )],
        };
        let instrs = vec![at(0, starts[0]), at(1, starts[1])];
        let mut program = holding("f", &[tuple.clone(), tuple.clone()], instrs);
        program.declarations.structs = vec![trivial("Tuple")];
        program
    };
    assert_eq!(left::<SourceLocOp>(&located([10, 10])), 1);
    assert_eq!(left::<SourceLocOp>(&located([10, 40])), 2);
}

/// The VM reads the module initializer's variables once the program ends,
/// so no pass rewrites it.
#[test]
fn the_module_initializer_is_left_as_it_is() {
    let constants = || {
        let seven = |dest| MirInstr::Const {
            dest: Reg(dest),
            k: Const::Int(7),
        };
        vec![seven(0), seven(1)]
    };
    let types = [Ty::int(), Ty::int()];
    let (function, initializer) = (
        holding("f", &types, constants()),
        holding(MODULE_INITIALIZER, &types, constants()),
    );
    assert_eq!(left::<ParamConstantOp>(&function), 1);
    assert_eq!(left::<ParamConstantOp>(&initializer), 2);
}
