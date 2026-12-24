//! The slot, place, reference, and ownership ops declare their effects.
//! What each op accepts and refuses is a case under
//! `tests/dialect_verifier/{lit,mojito}/`.
//!
//! The other helpers build a body keeping its slots as MIR, for the pass
//! tests R3520 names.

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::op::Op;

use mojito_ir::effects::Effects;
use mojito_ir::{
    Const, ErrorSlot, FuncRef, MirInteriorOrigin, MirLoan, MirPlace, Proj, Raises, Reg, TryLabel,
    UseMode,
};
use mojito_mir::mir::{MirBlock, MirHandler, MirInstr, MirProgram, MirTerm};
use mojito_types::origin::{Mutability, Origin, OriginSeg, ProjectionOperand, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use crate::effects::op_effects;
use crate::hlcf::interfaces::op_name;
use crate::import::import_parametric_program;
use crate::kgen::call::tests::{body, declaration, program, unplaced};
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;

/// `program` imported keeping its bodies' slots, unverified.
pub fn module(program: &MirProgram) -> (Context, ModuleOp) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let module = import_parametric_program(&mut ctx, program, &unplaced).unwrap();
    (ctx, module)
}

/// A struct of one field, `a: Int`.
pub fn nominal() -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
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

/// Every destruction and ownership-marker form: a slot's death, a field's,
/// a slot's exit, a field marked initialized and a whole slot marked
/// destroyed, and a take and a destroy through a pointer, none naming a
/// member.
pub fn every_ownership_form() -> MirProgram {
    let field = || place(0, &nominal(), vec![(Proj::Field("a".into()), Ty::int())]);
    slotted(
        2,
        &[
            ("p", nominal()),
            ("q", pointer()),
            ("x", nominal()),
            ("y", Ty::int()),
        ],
        &[
            (0, Ty::int()),
            (1, pointer()),
            (2, Ty::int()),
            (3, nominal()),
            (4, Ty::none()),
        ],
        vec![
            MirInstr::MarkInitialized { place: field() },
            MirInstr::DropPlace {
                place: field(),
                destructor: None,
            },
            use_var(1, 1, UseMode::Copy),
            int(2, 0),
            MirInstr::PointerStorageTake {
                dest: Reg(3),
                pointer: Reg(1),
                index: Reg(2),
                element: nominal(),
            },
            MirInstr::DefVar {
                var: 2,
                src: Reg(3),
                binding_ty: Some(nominal()),
                in_place: false,
            },
            MirInstr::MarkDestroyed {
                place: place(2, &nominal(), Vec::new()),
            },
            MirInstr::PointerStorageDestroy {
                dest: Reg(4),
                pointer: Reg(1),
                index: Reg(2),
                element: nominal(),
                destructor: None,
            },
            int(0, 1),
            MirInstr::DefVar {
                var: 3,
                src: Reg(0),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            MirInstr::DropVar {
                var: 3,
                destructor: None,
            },
            MirInstr::ConsumeVar { var: 0 },
        ],
    )
}

/// Every reference and loan form: a reference made of a whole slot, of a
/// field, and through a reference slot, a read and a write through a
/// reference, two packs and their concatenation, a loan generation with
/// and without interiors, two invalidations, and a keep-alive.
pub fn every_reference_form() -> MirProgram {
    let slots = [
        ("p", nominal()),
        ("x", Ty::int()),
        ("r", reference(Ty::int(), true)),
    ];
    let field = || place(0, &nominal(), vec![(Proj::Field("a".into()), Ty::int())]);
    let whole = || place(1, &Ty::int(), Vec::new());
    let mut through = whole();
    through.through = Some(2);
    let interior = |root, segment| MirInteriorOrigin {
        root,
        path: vec![segment],
    };
    let named = |tag: &str| OriginSeg::Interior(ProjectionOperand::Known(tag.to_string()));
    let pack = |elements: usize| {
        Ty::new(TyKind::LitRefPack {
            elements: vec![Ty::int(); elements],
            origin: Origin::Untracked { mutable: false },
            mutability: Mutability::Immutable,
        })
    };
    let mut program = slotted(
        1,
        &slots,
        &[
            (0, Ty::int()),
            (1, Ty::int()),
            (2, reference(Ty::int(), false)),
            (3, reference(Ty::int(), true)),
            (4, Ty::int()),
            (5, pack(2)),
            (6, pack(1)),
            (7, pack(3)),
            (8, Ty::none()),
            (9, Ty::none()),
            (10, Ty::none()),
            (11, reference(Ty::int(), false)),
        ],
        vec![
            int(1, 1),
            MirInstr::DefVar {
                var: 1,
                src: Reg(1),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            MirInstr::MakeRef {
                dest: Reg(2),
                place: whole(),
            },
            MirInstr::MakeRef {
                dest: Reg(3),
                place: field(),
            },
            MirInstr::ReadRef {
                dest: Reg(4),
                reference: Reg(2),
            },
            MirInstr::WriteRef {
                reference: Reg(3),
                value: Reg(4),
            },
            MirInstr::DefVar {
                var: 2,
                src: Reg(3),
                binding_ty: Some(reference(Ty::int(), true)),
                in_place: false,
            },
            MirInstr::MakeRef {
                dest: Reg(11),
                place: through.clone(),
            },
            MirInstr::MakeRefPack {
                dest: Reg(5),
                elems: vec![Reg(2), Reg(11)],
            },
            MirInstr::MakeRefPack {
                dest: Reg(6),
                elems: vec![Reg(2)],
            },
            MirInstr::ConcatRefPack {
                dest: Reg(7),
                packs: vec![Reg(5), Reg(6)],
            },
            MirInstr::EstablishLoans {
                reference: 2,
                loans: vec![
                    MirLoan {
                        place: field(),
                        mutable: true,
                        interior: None,
                        shared: false,
                        setup: false,
                    },
                    MirLoan {
                        place: whole(),
                        mutable: false,
                        interior: Some(interior(1, named("e"))),
                        shared: true,
                        setup: true,
                    },
                    MirLoan {
                        place: through,
                        mutable: false,
                        interior: None,
                        shared: false,
                        setup: false,
                    },
                ],
                marker: Reg(8),
                dest_interior: Some(interior(2, named("d"))),
            },
            MirInstr::InvalidateInteriors {
                base: interior(1, named("e")),
                except: Some(2),
                include_base_generation: true,
                marker: Reg(9),
            },
            MirInstr::InvalidateInteriors {
                base: interior(0, OriginSeg::Subtree),
                except: None,
                include_base_generation: false,
                marker: Reg(10),
            },
            MirInstr::KeepAlive { var: 1 },
            use_var(0, 1, UseMode::Copy),
        ],
    );
    program.functions[0].1.ref_bindings.insert(2);
    program
}

/// A mutable `Pointer[S]` of the untracked origin.
fn pointer() -> Ty {
    Ty::pointer(
        nominal(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        AddressSpaceSlot::GENERIC,
    )
}

/// A reference to `referent`, mutable or not, of the untracked origin.
fn reference(referent: Ty, mutable: bool) -> Ty {
    Ty::new(TyKind::Ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable },
        mutability: Mutability::of(mutable),
        address_space: AddressSpaceSlot::GENERIC,
    }))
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

/// Each slot op declares the effects of its core row: a `var.use` in each
/// mode, `var.store`, `var.declare`, a place's `place.load`, `place.move`,
/// and `place.store`, `ref.make`, `ref.read`, and `ref.write`.
#[test]
fn each_access_declares_its_effects() {
    let mut accesses = 0;
    for case in ["lit/slots", "lit/load_consume_forward", "lit/references"] {
        let (ctx, module) = verifier_case(case);
        for op in nested_ops(&ctx, module.get_operation()) {
            let name = op_name(&ctx, op);
            let expected = match name.as_str() {
                "lit.ref_load" | "mojito.ref_make" => Effects::READS,
                "lit.load_consume" => Effects::READS.with(Effects::WRITES),
                "lit.ref_store" => Effects::WRITES,
                "mojito.var_declare" => Effects::PURE,
                _ => continue,
            };
            assert_eq!(op_effects(&ctx, op), expected, "`{name}` of {case}");
            accesses += 1;
        }
    }
    assert!(accesses > 20, "{accesses}");
}
