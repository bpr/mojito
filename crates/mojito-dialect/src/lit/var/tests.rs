//! The slot and place ops: a hand-built MIR body keeping its slots, which
//! MIR's verifier accepts, round-trips with every slot, place, and step
//! form and with each error slot that is a variable, a body whose slots
//! are not each typed is refused, and each malformed op is refused with
//! its diagnostic.

use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::{OneResultInterface, SingleBlockRegionInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ir::{
    Const, ErrorSlot, FuncRef, MirIntrinsicSubscript, MirPlace, Proj, Raises, Reg, TryLabel,
    UseMode,
};
use mojito_mir::mir::core::effects;
use mojito_mir::mir::{MirBlock, MirHandler, MirInstr, MirProgram, MirTerm};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, IndexAttr, Ty, TyKind};

use super::{LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp, VarDeclOp};
use crate::effects::op_effects;
use crate::export::export_program;
use crate::import::import_parametric_program;
use crate::kgen::call::CallOp;
use crate::kgen::call::tests::{body, declaration, first, invalid, program, structure, unplaced};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::kgen::ops::GeneratorOp;
use crate::lit::ops::TryOp;
use crate::mojito::aggregate::ATTR_KEY_FIELD;
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_PLACE, ATTR_KEY_MOJITO_VAR, ATTR_KEY_MOJITO_VAR_USE, PayloadUseMode, RefMakeOp,
    VarDeclareOp, VarUseAttr,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_TRY_ERROR_SLOTS, BodyAttr, OptionalName,
    PayloadErrorSlot, TryErrorSlotsAttr,
};
use crate::round_trip::{RoundTripError, round_trip_parametric};
use crate::types::ExportContext;

/// Round-trip `program`, which MIR's verifier accepts, keeping its
/// bodies' slots, and count its ops.
pub fn crosses(program: &MirProgram) -> usize {
    assert_eq!(
        mojito_mir::mir::verify::verify(program),
        Vec::<String>::new()
    );
    round_trip_parametric(program, &unplaced, &|_| None)
        .unwrap_or_else(|error| panic!("{error}"))
        .ops
}

/// `program` imported keeping its bodies' slots, unverified.
pub fn module(program: &MirProgram) -> (Context, ModuleOp) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let module = import_parametric_program(&mut ctx, program, &unplaced).unwrap();
    (ctx, module)
}

/// The import refusal of `program`, which must hold `expected`.
pub fn refused(program: &MirProgram, expected: &str) {
    let error = round_trip_parametric(program, &unplaced, &|_| None).unwrap_err();
    let RoundTripError::Refused(message) = &error else {
        panic!("expected a refusal `{expected}`, got {error}");
    };
    assert!(message.contains(expected), "`{expected}` not in {message}");
}

/// A struct of one field, `a: Int`, which a program naming its field
/// declares ([`declaring_nominal`]).
pub fn nominal() -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
}

/// `program` declaring [`nominal`]'s struct.
pub fn declaring_nominal(mut program: MirProgram) -> MirProgram {
    let nominal = structure("S", &[("a", Ty::int())], false);
    program.declarations.structs.push(nominal);
    program
}

/// `program` declaring [`nominal`]'s struct, which records each lifecycle
/// member of `members`, and that member.
pub fn declaring_members(program: MirProgram, members: &[&str]) -> MirProgram {
    let mut program = declaring_nominal(program);
    let declarations = &mut program.declarations;
    let structure = declarations.structs.last_mut().expect("the struct");
    for member in members {
        let symbol = format!("S.{member}");
        structure.record_member(member, &symbol);
        let result = if *member == "__deinit__" {
            Ty::none()
        } else {
            nominal()
        };
        declarations
            .functions
            .push(declaration(&symbol, &[nominal()], result));
    }
    program
}

/// `f` keeping the slots `slots`, each a name and a type, its first
/// `params` of them parameters, over the registers `defined`, holding
/// `instrs`, returning `%r0`, an `Int`.
pub fn slotted(
    params: usize,
    slots: &[(&str, Ty)],
    defined: &[(u32, Ty)],
    instrs: Vec<MirInstr>,
) -> MirProgram {
    let mut function = body(&[], defined, instrs, MirTerm::Return(Some(Reg(0))));
    function.n_params = params;
    function.n_vars = slots.len();
    function.var_names = slots.iter().map(|(name, _)| (*name).to_string()).collect();
    function.var_tys = (0..).zip(slots.iter().map(|(_, ty)| ty.clone())).collect();
    program(function, Vec::new())
}

pub fn place(root: u32, root_ty: &Ty, steps: Vec<(Proj, Ty)>) -> MirPlace {
    let mut place = MirPlace::root(root, Some(root_ty.clone()));
    for (step, ty) in steps {
        place.project(step, ty);
    }
    place
}

pub fn int(dest: u32, value: i64) -> MirInstr {
    MirInstr::Const {
        dest: Reg(dest),
        k: Const::Int(value),
    }
}

pub fn use_var(dest: u32, var: u32, mode: UseMode) -> MirInstr {
    MirInstr::UseVar {
        dest: Reg(dest),
        var,
        mode,
        constructor: None,
    }
}

/// Every slot and place form: a parameter slot and local ones, a
/// declaration point, definitions, every use mode, a place's read, write,
/// and move through each kind of step, a tuple, and a storage read.
pub fn every_form() -> MirProgram {
    let slots = [
        ("p", nominal()),
        ("x", Ty::int()),
        ("t", pair()),
        ("v", variant()),
        ("$tmp", Ty::int()),
    ];
    let field = || place(0, &nominal(), vec![(Proj::Field("a".into()), Ty::int())]);
    let element = place(2, &pair(), vec![(Proj::ConstIndex(1), Ty::bool())]);
    let payload = place(
        3,
        &variant(),
        vec![(Proj::Variant(IndexAttr::Known(0)), Ty::int())],
    );
    let rebound = place(1, &Ty::int(), vec![(Proj::Rebind, Ty::int())]);
    let indexed = place(2, &pair(), vec![(Proj::Index(Reg(1)), Ty::int())]);
    slotted(
        1,
        &slots,
        &[
            (0, Ty::int()),
            (1, Ty::int()),
            (2, Ty::int()),
            (3, Ty::int()),
            (4, nominal()),
            (5, nominal()),
            (6, Ty::bool()),
            (7, Ty::int()),
            (8, Ty::int()),
            (9, Ty::int()),
            (10, pair()),
            (11, Ty::int()),
            (12, Ty::int()),
            (13, Ty::int()),
        ],
        vec![
            MirInstr::DeclareVar { var: 1 },
            int(1, 0),
            MirInstr::DefVar {
                var: 1,
                src: Reg(1),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            use_var(2, 1, UseMode::Copy),
            use_var(3, 1, UseMode::Copy),
            use_var(4, 0, UseMode::BorrowShared),
            use_var(5, 0, UseMode::BorrowMut),
            MirInstr::LoadPlace {
                dest: Reg(6),
                place: element,
            },
            MirInstr::LoadPlace {
                dest: Reg(7),
                place: field(),
            },
            MirInstr::Store {
                place: field(),
                src: Reg(7),
            },
            MirInstr::LoadPlace {
                dest: Reg(8),
                place: payload,
            },
            MirInstr::LoadPlace {
                dest: Reg(9),
                place: rebound,
            },
            MirInstr::MakeTuple {
                dest: Reg(10),
                elems: vec![Reg(8), Reg(6)],
                element_types: Some(vec![Ty::int(), Ty::bool()]),
            },
            MirInstr::Index {
                dest: Reg(11),
                base: Reg(10),
                index: Reg(1),
                call: None,
                intrinsic: Some(MirIntrinsicSubscript::TupleStorage),
            },
            MirInstr::LoadPlace {
                dest: Reg(12),
                place: indexed,
            },
            MirInstr::MovePlace {
                dest: Reg(13),
                place: field(),
            },
            MirInstr::DefVar {
                var: 4,
                src: Reg(13),
                binding_ty: None,
                in_place: false,
            },
            use_var(0, 4, UseMode::Move),
        ],
    )
}

/// `f() raises`, whose error slot is its slot `$err` (`v0`), of type
/// `slot`, which a raising call writes.
pub fn raising_into_its_slot(slot: Ty) -> MirProgram {
    let instrs = raise_into(0, MirTerm::ErrorReturn);
    let mut program = with_raising_callee(slot, instrs);
    program.functions[0].1.error_slot = Some(ErrorSlot::Var(0));
    let f = &mut program.declarations.functions[0];
    f.raises = true;
    f.error_ty = Some(Ty::error());
    program
}

/// `f()` catching a raising call's error in its `try`'s handler, whose
/// error slot is the slot `$err` (`v0`).
pub fn catching_into_a_slot() -> MirProgram {
    let label = TryLabel(0);
    let mut instrs = raise_into(
        0,
        MirTerm::TryRaise {
            label,
            handler: 0,
            values: Vec::new(),
        },
    );
    let int = instrs.remove(0);
    let try_op = MirInstr::Try {
        label,
        results: Vec::new(),
        body: Box::new(MirBlock {
            instrs: mojito_mir::mir::unlocated(instrs),
            term: MirTerm::TryYield(Vec::new()),
        }),
        handlers: vec![MirHandler {
            error: Some(ErrorSlot::Var(0)),
            args: Vec::new(),
            block: MirBlock {
                instrs: Vec::new(),
                term: MirTerm::TryYield(Vec::new()),
            },
        }],
        else_args: Vec::new(),
        orelse: None,
        finally: None,
    };
    with_raising_callee(Ty::error(), vec![int, try_op])
}

fn reference() -> Ty {
    Ty::new(TyKind::Ref(RefTy {
        referent: Ty::int(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    }))
}

fn pair() -> Ty {
    Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::bool()]))
}

fn variant() -> Ty {
    Ty::new(TyKind::Variant(vec![Ty::int(), Ty::bool()]))
}

/// `%r1 = h(%r0)` raising into the slot `error` with flag `%r2`, then the
/// region on `%r2` ending in `raised`, as a raise edge is followed.
fn raise_into(error: u32, raised: MirTerm) -> Vec<MirInstr> {
    let call = MirInstr::Call {
        dest: Reg(1),
        func: FuncRef::named("h"),
        raises: Some(Raises {
            ty: Ty::error(),
            flag: Reg(2),
            error: ErrorSlot::Var(error),
        }),
        args: vec![Reg(0)],
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: Vec::new(),
        spread: None,
        result: None,
    };
    let region = MirInstr::If {
        results: Vec::new(),
        cond: Reg(2),
        then: Box::new(MirBlock {
            instrs: Vec::new(),
            term: raised,
        }),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::Yield(Vec::new()),
        }),
    };
    vec![int(0, 1), call, region]
}

/// `f`, keeping its one slot `$err` of type `slot`, its `instrs` over
/// `%r0` to `%r2`, beside `h(x: Int) raises -> Int`.
fn with_raising_callee(slot: Ty, instrs: Vec<MirInstr>) -> MirProgram {
    let defined = [(0, Ty::int()), (1, Ty::int()), (2, Ty::bool())];
    let mut program = slotted(0, &[("$err", slot)], &defined, instrs);
    let mut h = declaration("h", &[Ty::int()], Ty::int());
    h.raises = true;
    h.error_ty = Some(Ty::error());
    program.declarations.functions.push(h);
    program
}

/// The export refusal of `module`, which must hold `expected`.
fn unexported(ctx: &Context, module: ModuleOp, expected: &str) {
    let error = export_program(ctx, &ExportContext::default(), module, &|_| None).unwrap_err();
    let message = error.err.to_string();
    assert!(message.contains(expected), "`{expected}` not in {message}");
}

/// `program` imported, with `edit` applied to the first op of `T`.
fn edited<T: Op>(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, ModuleOp) {
    let (mut ctx, module) = module(program);
    let op = first::<T>(&ctx, module.get_operation()).expect("the op");
    edit(&mut ctx, op);
    (ctx, module)
}

#[test]
fn every_slot_and_place_form_round_trips() {
    assert!(crosses(&declaring_nominal(every_form())) > 0);
}

/// Each slot op declares the effects of the MIR instruction it stands
/// for, by its core row: a `var.use` in each mode, `var.store`,
/// `var.declare`, a place's `place.load`, `place.move`, and
/// `place.store`, `ref.make`, `ref.read`, and `ref.write`.
#[test]
fn effects_cross_slotted() {
    let forwarding = slotted(
        0,
        &[("x", Ty::int())],
        &[(0, Ty::int()), (1, Ty::int())],
        vec![
            MirInstr::DeclareVar { var: 0 },
            int(1, 3),
            MirInstr::DefVar {
                var: 0,
                src: Reg(1),
                binding_ty: None,
                in_place: false,
            },
            use_var(0, 0, UseMode::Forward),
        ],
    );
    let programs = [
        every_form(),
        forwarding,
        crate::lit::pack::tests::every_reference_form(),
    ];
    let mut crossed = 0;
    for program in &programs {
        let (ctx, imported) = module(program);
        let (name, function) = &program.functions[0];
        let generator = first::<GeneratorOp>(&ctx, imported.get_operation()).expect("a generator");
        let ops: Vec<_> = crate::export::mir_ordered_ops(&ctx, generator)
            .into_iter()
            .filter(|op| {
                [
                    Operation::is_op::<RefLoadOp>(*op, &ctx),
                    Operation::is_op::<LoadConsumeOp>(*op, &ctx),
                    Operation::is_op::<RefStoreOp>(*op, &ctx),
                    Operation::is_op::<RefMakeOp>(*op, &ctx),
                    Operation::is_op::<VarDeclareOp>(*op, &ctx),
                ]
                .contains(&true)
            })
            .collect();
        let instructions: Vec<_> = function
            .body
            .instrs
            .iter()
            .filter(|instruction| {
                matches!(
                    instruction.instr,
                    MirInstr::UseVar { .. }
                        | MirInstr::DefVar { .. }
                        | MirInstr::DeclareVar { .. }
                        | MirInstr::LoadPlace { .. }
                        | MirInstr::MovePlace { .. }
                        | MirInstr::Store { .. }
                        | MirInstr::MakeRef { .. }
                        | MirInstr::ReadRef { .. }
                        | MirInstr::WriteRef { .. }
                )
            })
            .collect();
        assert_eq!(ops.len(), instructions.len(), "`{name}`");
        for (op, instruction) in ops.into_iter().zip(instructions) {
            assert_eq!(
                op_effects(&ctx, op),
                effects(instruction, &function.reg_types),
                "`{}` for {instruction:?}",
                Operation::get_opid(op, &ctx)
            );
            crossed += 1;
        }
    }
    assert!(crossed > 20);
}

#[test]
fn a_forwarding_use_round_trips() {
    let program = slotted(
        0,
        &[("x", Ty::int())],
        &[(0, Ty::int()), (1, Ty::int())],
        vec![
            int(1, 3),
            MirInstr::DefVar {
                var: 0,
                src: Reg(1),
                binding_ty: None,
                in_place: false,
            },
            use_var(0, 0, UseMode::Forward),
        ],
    );
    crosses(&program);
}

/// A use naming its constructor, the one its struct records, keeps it.
#[test]
fn a_use_naming_its_constructor_round_trips() {
    let program = slotted(
        1,
        &[("p", nominal())],
        &[(0, Ty::int()), (1, nominal())],
        vec![
            MirInstr::UseVar {
                dest: Reg(1),
                var: 0,
                mode: UseMode::Copy,
                constructor: Some(SymbolRef::new("S.__copyinit__")),
            },
            int(0, 1),
        ],
    );
    let program = declaring_members(program, &["__copyinit__"]);
    round_trip_parametric(&program, &unplaced, &|_| None).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_ref_binding_slot_round_trips() {
    let mut program = slotted(
        1,
        &[("p", Ty::int()), ("r", reference())],
        &[(0, Ty::int())],
        vec![use_var(0, 0, UseMode::Copy)],
    );
    program.functions[0].1.ref_bindings.insert(1);
    crosses(&program);
}

/// A body's error slot that is a variable, and the raise edge writing
/// it, name the slot, as upstream's `findNearestErrorSlot` returns a
/// `lit.var.decl`.
#[test]
fn a_function_error_slot_that_is_a_variable_round_trips() {
    crosses(&raising_into_its_slot(Ty::error()));
}

/// A `try` handler's error slot that is a variable, which the raise edge
/// in its `try` region writes.
#[test]
fn a_try_handler_error_slot_that_is_a_variable_round_trips() {
    crosses(&catching_into_a_slot());
}

#[test]
fn an_error_slot_the_body_does_not_keep_is_refused() {
    let mut program = raising_into_its_slot(Ty::error());
    program.functions[0].1.error_slot = Some(ErrorSlot::Var(3));
    refused(&program, "names slot $3, which it does not keep");
    let mut program = catching_into_a_slot();
    if let MirInstr::Try { handlers, .. } = &mut *program.functions[0].1.body.instrs[1] {
        handlers[0].error = Some(ErrorSlot::Var(4));
    }
    refused(&program, "names slot $4, which it does not keep");
}

#[test]
fn a_raise_edge_into_a_slot_of_another_type_is_refused() {
    refused(
        &raising_into_its_slot(Ty::int()),
        "writes slot $0, which holds no value of its error type",
    );
}

/// A raising call's error slot is an address or a slot, and a body's or a
/// handler's names a slot the body keeps.
#[test]
fn a_malformed_variable_error_slot_is_refused() {
    let (ctx, module) = edited::<CallOp>(&raising_into_its_slot(Ty::error()), |ctx, op| {
        let int = op.deref(ctx).get_operand(0);
        Operation::replace_operand(op, ctx, 1, int);
    });
    invalid(
        &ctx,
        module,
        "`kgen.call`'s error slot is a `!kgen.pointer` or a slot, not",
    );
    let (ctx, module) = edited::<GeneratorOp>(&raising_into_its_slot(Ty::error()), |ctx, op| {
        let mut body = op
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .cloned()
            .unwrap();
        body.error_slot = PayloadErrorSlot::Var(5);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_BODY.clone(), body);
    });
    unexported(
        &ctx,
        module,
        "`f` names slot $5 its error slot, which it does not keep",
    );
    let (ctx, module) = edited::<TryOp>(&catching_into_a_slot(), |ctx, op| {
        let slots = TryErrorSlotsAttr(vec![PayloadErrorSlot::Var(6)]);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_TRY_ERROR_SLOTS.clone(), slots);
    });
    unexported(
        &ctx,
        module,
        "`f` names slot $6 its error slot, which it does not keep",
    );
}

#[test]
fn a_body_with_an_untyped_slot_is_refused() {
    let mut program = every_form();
    program.functions[0].1.var_tys.remove(&2);
    refused(&program, "types each of its 5 slots and no other");
}

/// The subscripts the emitter names as their accessors' calls have no
/// op, by name.
#[test]
fn a_subscript_naming_its_accessor_is_refused_by_name() {
    use crate::inventory::{Family, instruction_family, instruction_refusal};
    let multi = MirInstr::MultiIndex {
        dest: Reg(1),
        object: Reg(0),
        args: Vec::new(),
        call: None,
    };
    assert_eq!(instruction_family(&multi), Family::Rewritten);
    assert_eq!(
        instruction_refusal(&multi),
        "`index.multi` names its accessor, whose call it is in every verified body"
    );
}

/// VA1.
#[test]
fn a_slot_without_its_name_is_refused() {
    let (ctx, module) = edited::<VarDeclOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_MOJITO_VAR);
    });
    invalid(&ctx, module, "`lit.var_decl` carries its `mojito.var`");
}

/// VA2.
#[test]
fn a_slot_that_is_no_reference_is_refused() {
    let program = every_form();
    let (mut ctx, module) = module(&program);
    let decl = first::<VarDeclOp>(&ctx, module.get_operation()).unwrap();
    let ty = crate::types::import_type(&ctx, &Ty::int()).unwrap();
    let var = VarDeclOp::from_operation(decl).var(&ctx).unwrap();
    let wrong = VarDeclOp::new(&mut ctx, var, ty);
    wrong.get_operation().insert_before(&ctx, decl);
    invalid(
        &ctx,
        module,
        "`lit.var_decl` is a reference to its slot, not a",
    );
}

/// VA3.
#[test]
fn a_slot_outside_an_entry_block_is_refused() {
    let program = every_form();
    let (mut ctx, module) = module(&program);
    let decl = first::<VarDeclOp>(&ctx, module.get_operation()).unwrap();
    let decl = VarDeclOp::from_operation(decl);
    let ty = decl.result_type(&ctx);
    let var = decl.var(&ctx).unwrap();
    let stray = VarDeclOp::new(&mut ctx, var, ty);
    stray
        .get_operation()
        .insert_at_back(module.get_body(&ctx, 0), &ctx);
    invalid(
        &ctx,
        module,
        "`lit.var_decl` sits in a `kgen.generator`'s entry block",
    );
}

/// RL1 and LC1: an access of a value that is no reference.
#[test]
fn a_load_of_no_reference_is_refused() {
    for (name, find) in [
        ("lit.ref_load", first::<RefLoadOp> as fn(&Context, _) -> _),
        ("lit.load_consume", first::<LoadConsumeOp>),
    ] {
        let program = every_form();
        let (ctx, module) = module(&program);
        let load = find(&ctx, module.get_operation()).unwrap();
        let int = first::<crate::kgen::constant::ParamConstantOp>(&ctx, module.get_operation())
            .unwrap()
            .deref(&ctx)
            .get_result(0);
        Operation::replace_operand(load, &ctx, 0, int);
        invalid(
            &ctx,
            module,
            &format!("`{name}` accesses a reference, not a"),
        );
    }
}

/// RL2: a load carrying no access.
#[test]
fn a_load_without_its_access_is_refused() {
    let (ctx, module) = edited::<RefLoadOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_VAR_USE);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_load` carries one `mojito.var_use` or `mojito.place`",
    );
}

/// RL3 and LC2: a load standing for a use that ends its slot, and a
/// consume standing for one that does not.
#[test]
fn a_use_on_the_wrong_load_is_refused() {
    let use_attr = |mode| VarUseAttr {
        mode,
        constructor: OptionalName::Absent,
    };
    let (ctx, module) = edited::<RefLoadOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_VAR_USE.clone(),
            use_attr(PayloadUseMode::Move),
        );
    });
    invalid(&ctx, module, "`lit.ref_load` stands for no `Move` use");
    let (ctx, module) = edited::<LoadConsumeOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PLACE);
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_VAR_USE.clone(),
            use_attr(PayloadUseMode::Copy),
        );
    });
    invalid(&ctx, module, "`lit.load_consume` stands for no `Copy` use");
}

/// LC3: a slot's use through a place's step, which is no slot.
#[test]
fn a_use_of_no_slot_is_refused() {
    let use_attr = VarUseAttr {
        mode: PayloadUseMode::Move,
        constructor: OptionalName::Absent,
    };
    let (ctx, module) = edited::<LoadConsumeOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PLACE);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_VAR_USE.clone(), use_attr);
    });
    invalid(
        &ctx,
        module,
        "`lit.load_consume` uses or defines a slot, and its operand is none",
    );
}

/// RS1 to RS3: a store through no reference, one carrying no access, and
/// a slot's definition through no slot.
#[test]
fn a_malformed_store_is_refused() {
    let (ctx, module) = edited::<RefStoreOp>(&every_form(), |ctx, op| {
        let value = op.deref(ctx).get_operand(0);
        Operation::replace_operand(op, ctx, 1, value);
    });
    invalid(&ctx, module, "`lit.ref_store` accesses a reference, not a");
    let (ctx, module) = edited::<RefStoreOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes = Default::default();
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_store` carries one `mojito.var_store` or `mojito.place`",
    );
    let (ctx, module) = edited::<RefStoreOp>(&every_form(), |ctx, op| {
        let step = first::<RefStructGerOp>(ctx, op.deref(ctx).get_parent_op(ctx).unwrap())
            .unwrap()
            .deref(ctx)
            .get_result(0);
        Operation::replace_operand(op, ctx, 1, step);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_store` uses or defines a slot, and its operand is none",
    );
}

/// RG1 and RG2: a step selecting no one element, and one from no
/// reference.
#[test]
fn a_malformed_struct_ger_is_refused() {
    let (ctx, module) = edited::<RefStructGerOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_FIELD.clone(), StringAttr::new("a".into()));
        let index = crate::pop::memory::index_attr(ctx, 1);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_INDEX.clone(), index);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_struct_ger` selects one element, by its `field` or its `index`",
    );
    let (ctx, module) = edited::<RefStructGerOp>(&every_form(), |ctx, op| {
        let int = first::<crate::kgen::constant::ParamConstantOp>(
            ctx,
            op.deref(ctx).get_parent_op(ctx).unwrap(),
        )
        .unwrap()
        .deref(ctx)
        .get_result(0);
        Operation::replace_operand(op, ctx, 0, int);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_struct_ger` projects a reference to a reference",
    );
}
