//! `lower-lit` over hand-built bodies keeping their slots, which MIR's
//! verifier accepts: each exports to the text MIR's op and type phases
//! (`mojito_mir::mir::lower_lit_ops`, `mojito_mir::mir::lower_lit_types`)
//! make of it, keeping no slot, a place's steps lowered to the address
//! MIR's `place_address` computes, its references, reference bindings,
//! and error slots to the addresses MIR's phase gives them; and a body
//! MIR's phase cannot address is refused with MIR's words.

use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;

use std::collections::{BTreeMap, HashMap};

use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::StructConformance;
use mojito_checked::declaration::StructDeclaration;
use mojito_mir::mir::{
    Const, FuncRef, MirCaptureAccess, MirFunction, MirInstr, MirPlace, MirProgram, Proj, Reg,
    UseMode, lower_lit_ops, lower_lit_types, retire_unnamed_registers, trim_registers,
};
use mojito_types::origin::{CaptureAccess, Mutability, Origin, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext as Params, ParamId};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, GenericConstraint, IndexAttr, Ty, TyKind, storage_ty,
};

use crate::export::export_program;
use crate::kgen::call::tests::{declaration, value_param};
use crate::lit::var::VarDeclOp;
use crate::lit::var::tests::{
    catching_into_a_slot, int, module, nominal, place, raising_into_its_slot, slotted, use_var,
};
use crate::mojito::slot::ATTR_KEY_MOJITO_SLOTS;
use crate::rewriter::nested_ops;
use crate::transforms::lower_lit::lower_lit;
use crate::types::ExportContext;
use mojito_types::param_expr::ParamContext;

/// Run `lower-lit` over `program` imported keeping its slots, check that
/// it verifies, keeps no slot, and exports to what MIR's two phases make
/// of `program`, and return the context and module.
fn lowers_like_mir(program: &MirProgram) -> (Context, ModuleOp) {
    assert_eq!(
        mojito_mir::mir::verify::verify(program),
        Vec::<String>::new()
    );
    let (mut ctx, module) = module(program);
    lower_lit(&mut ctx, module, &program.declarations)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    module
        .verify(&ctx)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    let exported = export_program(
        &ctx,
        &ExportContext::from(ParamContext::new()),
        module,
        &|_| None,
    )
    .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    let mut expected = program.clone();
    for (_, function) in &mut expected.functions {
        if lower_lit_ops(function, &program.declarations) {
            retire_unnamed_registers(function);
        }
    }
    lower_lit_types(&mut expected.functions, &program.declarations);
    for (_, function) in &mut expected.functions {
        trim_registers(function);
    }
    let canonical = |program: &MirProgram| -> Vec<String> {
        program
            .functions
            .iter()
            .map(|(name, function)| canonical(name, function))
            .collect()
    };
    assert_eq!(canonical(&exported), canonical(&expected));
    let root = module.get_operation();
    assert!(!nested_ops(&ctx, root).into_iter().any(|op| {
        Operation::is_op::<VarDeclOp>(op, &ctx)
            || op
                .deref(&ctx)
                .attributes
                .0
                .contains_key(&ATTR_KEY_MOJITO_SLOTS)
    }));
    (ctx, module)
}

/// `function`, named `name`, as text that orders its tables: its
/// instructions, entry registers, slots, register count, register types,
/// and spans.
fn canonical(name: &str, function: &MirFunction) -> String {
    let types: BTreeMap<_, _> = function.reg_types.iter().collect();
    let spans: BTreeMap<_, _> = function.spans.0.iter().collect();
    format!(
        "{name} {} {:?} {} {:?}\n{:#?}\n{types:?}\n{spans:?}",
        function.n_regs, function.entry_regs, function.n_vars, function.error_slot, function.body
    )
}

fn store(var: u32, src: u32) -> MirInstr {
    MirInstr::DefVar {
        var,
        src: Reg(src),
        binding_ty: Some(Ty::int()),
        in_place: false,
    }
}

fn borrowed_int() -> Ty {
    Ty::new(TyKind::Ref(RefTy {
        referent: Ty::int(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    }))
}

/// `f(p: Int, mut q: Int)` with a declared local, one the entry allocates,
/// a temporary it drops, and a slot it names nowhere: a by-value and a
/// by-address parameter, each use mode, stores, and a drop that runs no
/// code.
fn every_slot() -> MirProgram {
    let slots = [
        ("p", Ty::int()),
        ("q", Ty::int()),
        ("x", Ty::int()),
        ("y", Ty::int()),
        ("$t", Ty::int()),
        ("dead", Ty::int()),
    ];
    let mut program = slotted(
        2,
        &slots,
        &[
            (0, Ty::int()),
            (1, Ty::int()),
            (2, Ty::int()),
            (3, borrowed_int()),
            (4, Ty::int()),
        ],
        vec![
            use_var(1, 0, UseMode::Copy),
            MirInstr::DeclareVar { var: 2 },
            store(2, 1),
            use_var(2, 1, UseMode::Copy),
            store(3, 2),
            use_var(3, 2, UseMode::BorrowShared),
            use_var(4, 3, UseMode::Move),
            store(1, 4),
            store(4, 2),
            MirInstr::DropVar {
                var: 4,
                destructor: None,
            },
            use_var(0, 2, UseMode::Forward),
        ],
    );
    let mut f = declaration("f", &[Ty::int(), Ty::int()], Ty::int());
    f.param_conventions[1] = Some(ArgConvention::Var);
    program.declarations.functions = vec![f];
    program
}

#[test]
fn slots_lower_like_mir() {
    lowers_like_mir(&every_slot());
}

/// A call's captured-owner accesses go with its slots.
#[test]
fn capture_accesses_are_cleared_like_mir() {
    let slots = [("p", nominal()), ("x", Ty::int())];
    let mut program = slotted(
        1,
        &slots,
        &[(0, Ty::int()), (1, Ty::int()), (2, Ty::int())],
        vec![
            int(1, 1),
            store(1, 1),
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
                        path: Vec::new(),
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
    lowers_like_mir(&program);
}

/// The refusal `lower-lit` makes of `program`, which must hold `expected`.
fn refused(program: &MirProgram, expected: &str) {
    let (mut ctx, module) = module(program);
    let error = lower_lit(&mut ctx, module, &program.declarations).unwrap_err();
    let message = error.disp(&ctx).to_string();
    assert!(message.contains(expected), "`{expected}` not in {message}");
}

/// An element of a heterogeneous tuple at a run-time index is refused
/// with MIR's words.
#[test]
fn heterogeneous_elements_at_a_run_time_index_are_refused() {
    let mixed = Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::bool()]));
    let element = place(0, &mixed, vec![(Proj::Index(Reg(1)), Ty::int())]);
    let indexed = slotted(
        0,
        &[("t", mixed), ("i", Ty::int())],
        &[(0, Ty::int()), (1, Ty::int())],
        vec![
            use_var(1, 1, UseMode::Copy),
            MirInstr::LoadPlace {
                dest: Reg(0),
                place: element,
            },
        ],
    );
    refused(
        &indexed,
        "lower-memory: place.load of a heterogeneous pack's element by a run-time index",
    );
}

/// A mutable reference to `referent`.
fn mutable_reference(referent: Ty) -> Ty {
    Ty::new(TyKind::Ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::GENERIC,
    }))
}

/// A reference made of a whole slot and of a field, each its place's
/// address retyped, read and written through.
#[test]
fn references_lower_like_mir() {
    let p = named("P");
    let program = slotted(
        1,
        &[("p", p.clone()), ("x", Ty::int())],
        &[
            (0, Ty::int()),
            (1, Ty::int()),
            (2, mutable_reference(Ty::int())),
            (3, mutable_reference(Ty::int())),
        ],
        vec![
            int(1, 1),
            store(1, 1),
            MirInstr::MakeRef {
                dest: Reg(2),
                place: MirPlace::root(1, Some(Ty::int())),
            },
            MirInstr::ReadRef {
                dest: Reg(0),
                reference: Reg(2),
            },
            MirInstr::MakeRef {
                dest: Reg(3),
                place: place(0, &p, vec![(Proj::Field("a".into()), Ty::int())]),
            },
            MirInstr::WriteRef {
                reference: Reg(3),
                value: Reg(1),
            },
        ],
    );
    let mut program = declaring(program, vec![structure("P", &[("a", Ty::int())], true)]);
    program.declarations.functions = vec![declaration("f", &[p], Ty::int())];
    lowers_like_mir(&program);
}

/// A reference binding bound to a reference made of a struct, a field
/// read through it past the prefix it records, a binding bound to a
/// reference held by value, read through its handle, and a place rooted
/// at that binding.
#[test]
fn reference_bindings_lower_like_mir() {
    let p = named("P");
    let held = mutable_reference(Ty::int());
    let mut program = slotted(
        2,
        &[
            ("q", held.clone()),
            ("p", p.clone()),
            ("r", mutable_reference(p.clone())),
            ("s", held.clone()),
        ],
        &[
            (0, Ty::int()),
            (1, mutable_reference(p.clone())),
            (2, held.clone()),
            (3, Ty::int()),
        ],
        vec![
            MirInstr::MakeRef {
                dest: Reg(1),
                place: MirPlace::root(1, Some(p.clone())),
            },
            MirInstr::DefVar {
                var: 2,
                src: Reg(1),
                binding_ty: None,
                in_place: false,
            },
            MirInstr::LoadPlace {
                dest: Reg(0),
                place: MirPlace {
                    through: Some(2),
                    ..place(1, &p, vec![(Proj::Field("a".into()), Ty::int())])
                },
            },
            use_var(2, 0, UseMode::Copy),
            MirInstr::DefVar {
                var: 3,
                src: Reg(2),
                binding_ty: None,
                in_place: false,
            },
            MirInstr::LoadPlace {
                dest: Reg(3),
                place: MirPlace::root(3, Some(held.clone())),
            },
        ],
    );
    program.functions[0].1.ref_bindings.extend([2, 3]);
    let mut program = declaring(program, vec![structure("P", &[("a", Ty::int())], true)]);
    program.declarations.functions = vec![declaration("f", &[held, p], Ty::int())];
    lowers_like_mir(&program);
}

/// A parameter bound by address typed as a reference to its value:
/// its storage is the value's, a whole read of it into a value reads
/// through the address it holds, a reference made of it re-borrows that
/// address, and a use of it as an address is that address retyped.
#[test]
fn parameters_holding_an_address_lower_like_mir() {
    let held = mutable_reference(Ty::int());
    let mut program = slotted(
        2,
        &[("a", held.clone()), ("m", held.clone())],
        &[
            (0, Ty::int()),
            (1, mutable_reference(held.clone())),
            (2, held.clone()),
        ],
        vec![
            MirInstr::LoadPlace {
                dest: Reg(0),
                place: MirPlace {
                    ty: Some(held.clone()),
                    ..MirPlace::root(0, Some(held.clone()))
                },
            },
            MirInstr::MakeRef {
                dest: Reg(1),
                place: MirPlace {
                    ty: Some(held.clone()),
                    ..MirPlace::root(0, Some(held.clone()))
                },
            },
            use_var(2, 1, UseMode::BorrowMut),
        ],
    );
    program.functions[0].1.n_params = 2;
    let mut f = declaration("f", &[Ty::int(), Ty::int()], Ty::int());
    f.param_conventions[1] = Some(ArgConvention::Var);
    program.declarations.functions = vec![f];
    lowers_like_mir(&program);
}

/// A body's error slot that is a variable, written by a raise edge: the
/// body and the edge name its allocation's address, which starts the
/// slot's lifetime nowhere, the slot being upstream's `ByRefError`
/// argument.
#[test]
fn a_function_error_slot_lowers_like_mir() {
    lowers_like_mir(&raising_into_its_slot(Ty::error()));
}

/// A `try` handler's error slot that is a variable, written by the raise
/// edge in its region: the edge starts the slot's lifetime and writes its
/// address, which the handler names.
#[test]
fn a_handler_error_slot_lowers_like_mir() {
    lowers_like_mir(&catching_into_a_slot());
}

/// A call consuming a whole slot as its `deinit` receiver ends the
/// slot's lifetime after it, and a by-address parameter's, the caller's
/// storage, nowhere.
#[test]
fn a_deinit_receiver_ends_its_slot_like_mir() {
    let s = nominal();
    let reference = mutable_reference(s.clone());
    let call = |dest: u32, receiver: u32| MirInstr::Call {
        dest: Reg(dest),
        func: FuncRef::named("g"),
        raises: None,
        args: vec![Reg(receiver)],
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: Vec::new(),
        spread: None,
        result: None,
    };
    let make = |dest: u32, var: u32| MirInstr::MakeRef {
        dest: Reg(dest),
        place: MirPlace::root(var, Some(s.clone())),
    };
    let mut program = slotted(
        2,
        &[("x", s.clone()), ("y", s.clone())],
        &[
            (0, Ty::int()),
            (1, reference.clone()),
            (2, Ty::none()),
            (3, reference),
            (4, Ty::none()),
        ],
        vec![make(1, 0), call(2, 1), make(3, 1), call(4, 3), int(0, 1)],
    );
    let mut f = declaration("f", &[s.clone(), s.clone()], Ty::int());
    f.param_conventions[1] = Some(ArgConvention::Var);
    let mut g = declaration("g", &[], Ty::none());
    g.has_receiver = true;
    g.receiver_convention = Some(ArgConvention::Deinit);
    program.declarations.functions = vec![f, g];
    lowers_like_mir(&program);
}

/// A `pop.load` and a `pop.store` already in the body read through the
/// address a `Pointer` holds as a `!kgen.pointer` to its element.
#[test]
fn accesses_through_a_pointer_lower_like_mir() {
    let pointer = Ty::pointer(
        Ty::int(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        AddressSpaceSlot::GENERIC,
    );
    let program = slotted(
        1,
        &[("p", pointer.clone())],
        &[(0, Ty::int()), (1, pointer)],
        vec![
            use_var(1, 0, UseMode::Copy),
            MirInstr::PopLoad {
                dest: Reg(0),
                pointer: Reg(1),
            },
            MirInstr::PopStore {
                value: Reg(0),
                pointer: Reg(1),
            },
        ],
    );
    lowers_like_mir(&program);
}

/// The declaration of the struct `name` holding `fields`,
/// `TrivialRegisterPassable` when `trivial`.
fn structure(name: &str, fields: &[(&str, Ty)], trivial: bool) -> StructDeclaration {
    StructDeclaration {
        name: name.to_string(),
        module: "probe".to_string(),
        fields: fields
            .iter()
            .map(|(field, ty)| ((*field).to_string(), ty.clone()))
            .collect(),
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: trivial
            .then(|| StructConformance {
                trait_name: LangItem::TrivialRegisterPassable.name().to_string(),
                conditions: vec![GenericConstraint::Bool(true)],
            })
            .into_iter()
            .collect(),
        register_passable: trivial,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        members: Vec::new(),
        witness_tables: Vec::new(),
    }
}

fn named(name: &str) -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new(name), Vec::new()))
}

/// `program` with the structs `structs` declared.
fn declaring(mut program: MirProgram, structs: Vec<StructDeclaration>) -> MirProgram {
    program.declarations.structs = structs;
    program
}

/// A field's load, move, store, and drop, of a struct `P` holding a
/// trivial `Int`, a memory-only `M` whose destroy runs no code, and an
/// undeclared `D` destroyed through its storage: the move ends no
/// lifetime, and each step is a `kgen.struct_gep` from the slot's
/// address.
#[test]
fn field_steps_lower_like_mir() {
    let p = named("P");
    let field = |name: &str, ty: Ty| place(0, &p, vec![(Proj::Field(name.into()), ty)]);
    let program = slotted(
        1,
        &[("p", p.clone())],
        &[(0, Ty::int()), (1, Ty::int()), (2, Ty::int())],
        vec![
            MirInstr::LoadPlace {
                dest: Reg(2),
                place: field("a", Ty::int()),
            },
            MirInstr::MovePlace {
                dest: Reg(0),
                place: field("a", Ty::int()),
            },
            int(1, 5),
            MirInstr::Store {
                place: field("a", Ty::int()),
                src: Reg(1),
            },
            MirInstr::DropPlace {
                place: field("a", Ty::int()),
                destructor: None,
            },
            MirInstr::DropPlace {
                place: field("m", named("M")),
                destructor: None,
            },
            MirInstr::DropPlace {
                place: field("d", named("D")),
                destructor: None,
            },
        ],
    );
    let fields = [("a", Ty::int()), ("m", named("M")), ("d", named("D"))];
    lowers_like_mir(&declaring(
        program,
        vec![
            structure("P", &fields, false),
            structure("M", &[("x", Ty::int())], false),
        ],
    ));
}

/// A SIMD's `_mlir_value` is field 0 of its storage, and a whole slot's
/// move and drop through its place end its lifetime.
#[test]
fn simd_storage_and_whole_places_lower_like_mir() {
    let field = place(
        2,
        &Ty::int(),
        vec![(Proj::Field("_mlir_value".into()), storage_ty(&Ty::int()))],
    );
    let program = slotted(
        2,
        &[("m", named("M")), ("n", named("M")), ("x", Ty::int())],
        &[(0, Ty::int()), (1, storage_ty(&Ty::int())), (2, named("M"))],
        vec![
            int(0, 3),
            store(2, 0),
            MirInstr::LoadPlace {
                dest: Reg(1),
                place: field,
            },
            MirInstr::MovePlace {
                dest: Reg(2),
                place: MirPlace::root(0, Some(named("M"))),
            },
            MirInstr::DropPlace {
                place: MirPlace::root(1, Some(named("M"))),
                destructor: None,
            },
        ],
    );
    lowers_like_mir(&declaring(
        program,
        vec![structure("M", &[("x", Ty::int())], false)],
    ));
}

/// A tuple's and a `!pop.array`'s element at a constant, and a subscript
/// at a known constant, each a GEP, and a homogeneous tuple's element at
/// a run-time `Int`, a `pop.offset` by its storage.
#[test]
fn element_steps_lower_like_mir() {
    let pair = Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::int()]));
    let array = Ty::new(TyKind::PopArray {
        size: ArraySize::Known(2),
        element: Ty::int(),
    });
    let at = |root: u32, ty: &Ty, step: Proj| place(root, ty, vec![(step, Ty::int())]);
    let load = |dest: u32, place: MirPlace| MirInstr::LoadPlace {
        dest: Reg(dest),
        place,
    };
    let program = slotted(
        0,
        &[("t", pair.clone()), ("a", array.clone()), ("i", Ty::int())],
        &[
            (0, Ty::int()),
            (1, Ty::int()),
            (2, Ty::int()),
            (3, Ty::int()),
            (4, Ty::int()),
            (5, Ty::int()),
        ],
        vec![
            load(0, at(0, &pair, Proj::ConstIndex(1))),
            load(1, at(1, &array, Proj::ConstIndex(1))),
            int(2, 1),
            load(3, at(0, &pair, Proj::Index(Reg(2)))),
            use_var(4, 2, UseMode::Copy),
            load(5, at(0, &pair, Proj::Index(Reg(4)))),
        ],
    );
    lowers_like_mir(&program);
}

/// A subscript of a `Pointer` slot and of a `Pointer` field reads the
/// stored pointer and offsets it, and a store through it is typed as its
/// value.
#[test]
fn pointer_subscripts_lower_like_mir() {
    let pointer = Ty::pointer(
        Ty::int(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        AddressSpaceSlot::GENERIC,
    );
    let holder = named("H");
    let program = slotted(
        0,
        &[("p", pointer.clone()), ("h", holder.clone())],
        &[(0, Ty::int()), (1, Ty::int()), (2, Ty::int())],
        vec![
            int(1, 2),
            MirInstr::Store {
                place: place(0, &pointer, vec![(Proj::Index(Reg(1)), Ty::int())]),
                src: Reg(1),
            },
            MirInstr::LoadPlace {
                dest: Reg(2),
                place: place(
                    1,
                    &holder,
                    vec![
                        (Proj::Field("p".into()), pointer.clone()),
                        (Proj::Index(Reg(1)), Ty::int()),
                    ],
                ),
            },
            MirInstr::LoadPlace {
                dest: Reg(0),
                place: place(0, &pointer, vec![(Proj::Index(Reg(1)), Ty::int())]),
            },
        ],
    );
    lowers_like_mir(&declaring(
        program,
        vec![structure("H", &[("p", pointer)], true)],
    ));
}

/// A `Variant`'s payload, a rebind to another type and to the same one,
/// and a subscript and a field at a parameter index, which the elaborator
/// closes.
#[test]
fn variant_rebind_and_parameter_steps_lower_like_mir() {
    let variant = Ty::new(TyKind::Variant(vec![Ty::int(), Ty::bool()]));
    let pair = Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::int()]));
    let p = named("P");
    let n = Params::detached().decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
    let load = |dest: u32, place: MirPlace| MirInstr::LoadPlace {
        dest: Reg(dest),
        place,
    };
    let mut program = slotted(
        0,
        &[
            ("v", variant.clone()),
            ("x", Ty::int()),
            ("t", pair.clone()),
            ("p", p.clone()),
        ],
        &[
            (0, Ty::int()),
            (1, Ty::bool()),
            (2, Ty::int()),
            (3, Ty::int()),
            (4, Ty::int()),
            (5, Ty::int()),
        ],
        vec![
            load(
                0,
                place(
                    0,
                    &variant,
                    vec![(Proj::Variant(IndexAttr::Known(0)), Ty::int())],
                ),
            ),
            load(1, place(1, &Ty::int(), vec![(Proj::Rebind, Ty::bool())])),
            load(2, place(1, &Ty::int(), vec![(Proj::Rebind, Ty::int())])),
            MirInstr::Const {
                dest: Reg(3),
                k: Const::Param(n.clone()),
            },
            load(4, place(2, &pair, vec![(Proj::Index(Reg(3)), Ty::int())])),
            load(5, place(3, &p, vec![(Proj::FieldAt(n), Ty::int())])),
        ],
    );
    program.declarations.functions[0].param_decls = vec![value_param("f")];
    lowers_like_mir(&declaring(
        program,
        vec![structure("P", &[("a", Ty::int()), ("b", Ty::int())], true)],
    ));
}
