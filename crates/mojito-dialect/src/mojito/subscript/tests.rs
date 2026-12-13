//! The subscript ops: hand-built MIR bodies MIR's verifier accepts
//! round-trip with every subscript and storage-destroy form, each op may do
//! anything, and each malformed op is refused with its diagnostic.

use pliron::builtin::attributes::TypeAttr;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource};
use mojito_mir::mir::{
    ErrorSlot, MirBlock, MirInstr, MirIntrinsicSubscript, MirProgram, MirSubscriptArg,
    MirSubscriptCall, MirTerm, Raises, Reg,
};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use super::{
    ATTR_KEY_ELEMENT, ATTR_KEY_MOJITO_SUBSCRIPT_CALL, ATTR_KEY_MOJITO_SUBSCRIPT_INTRINSIC,
    ATTR_KEY_MOJITO_VALUE_SLOT, IndexGetOp, IndexMultiOp, IndexMultiSetOp, PayloadArgumentSource,
    PointerDestroyOp, SubscriptCallAttr, SubscriptIntrinsicAttr, ValueSlotAttr,
};
use crate::kgen::call::tests::{
    body, crosses, declaration, first, invalid, module, program, refused, three, value_param,
};
use crate::kgen::call::{ATTR_KEY_CALLEE, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::pog::OptionalType;
use crate::types::{PayloadTyArg, import_type};

fn nominal() -> Ty {
    Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))
}

/// The receiver: an immutable reference to an `S`, as a `read self`
/// accessor of a type not proven register-passable receives it.
fn receiver() -> Ty {
    Ty::lit_ref(RefTy {
        referent: nominal(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: space(),
    })
}

fn pack() -> Ty {
    Ty::new(TyKind::VariadicPack(Ty::int()))
}

fn space() -> AddressSpaceSlot {
    AddressSpaceSlot::Known(0)
}

fn pointer(mutability: &Mutability) -> Ty {
    Ty::pointer(
        Ty::int(),
        Origin::Untracked {
            mutable: *mutability == Mutability::Mutable,
        },
        mutability,
        space(),
    )
}

fn reference() -> RefTy {
    RefTy {
        referent: Ty::int(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: space(),
    }
}

fn slot_ty() -> Ty {
    Ty::kgen_pointer(Ty::error(), space())
}

fn argument(position: usize) -> CheckedCallArgument {
    CheckedCallArgument {
        source: CheckedCallArgumentSource::Positional(position),
        parameter_ty: Ty::int(),
        requires_place: false,
        convention: None,
        by_address: false,
    }
}

/// The checked call of `target` over `arguments` Int operands, returning
/// `result_ty`.
fn accessor(target: &str, arguments: usize, result_ty: Ty) -> MirSubscriptCall {
    MirSubscriptCall {
        target: SymbolRef::new(target),
        raises: None,
        result_ty,
        receiver_requires_place: false,
        receiver_convention: None,
        arguments: (0..arguments).map(argument).collect(),
        capture_accesses: Vec::new(),
        reference_result: None,
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        refined_bound: None,
    }
}

fn get(dest: u32, call: MirSubscriptCall) -> MirInstr {
    MirInstr::Index {
        dest: Reg(dest),
        base: Reg(0),
        index: Reg(1),
        call: Some(Box::new(call)),
        intrinsic: None,
    }
}

fn multi(dest: u32, call: MirSubscriptCall) -> MirInstr {
    MirInstr::MultiIndex {
        dest: Reg(dest),
        object: Reg(0),
        args: vec![MirSubscriptArg::Index(Reg(1))],
        call: Some(Box::new(call)),
    }
}

fn set(value_slot: Option<usize>) -> MirInstr {
    MirInstr::MultiSet {
        receiver: Reg(0),
        args: vec![MirSubscriptArg::Index(Reg(1))],
        value: Reg(1),
        call: Box::new(accessor("S.__setitem__", 2, Ty::none())),
        value_slot,
    }
}

fn destroy(dest: u32, destructor: Option<&str>) -> MirInstr {
    MirInstr::PointerStorageDestroy {
        dest: Reg(dest),
        pointer: Reg(3),
        index: Reg(1),
        element: Ty::int(),
        destructor: destructor.map(SymbolRef::new),
    }
}

/// A method declaration of `S`, taking its receiver and `params`.
fn method(name: &str, params: &[Ty], ret: Ty) -> mojito_checked::declaration::FunctionDeclaration {
    let mut declaration = declaration(name, params, ret);
    declaration.has_receiver = true;
    declaration
}

/// `f(%r0: ref S, %r1: Int, %r2: VariadicPack[Int], %r3: Pointer[Int, mut])
/// -> Int` over `defined`, holding `instrs`, returning `%r1`, beside the
/// accessors and destructor its ops name.
fn subscripts(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    let mut reads_reference = method("S.__getitem__$ref", &[Ty::int()], Ty::int());
    reads_reference.returns_reference = true;
    reads_reference.receiver_convention = Some(mojito_ast::ast::ArgConvention::Imm);
    reads_reference.param_decls = vec![value_param("S.__getitem__$ref")];
    program(
        body(
            &[
                (0, receiver()),
                (1, Ty::int()),
                (2, pack()),
                (3, pointer(&Mutability::Mutable)),
            ],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(1))),
        ),
        vec![
            method("S.__getitem__", &[Ty::int()], Ty::int()),
            reads_reference,
            method("S.__setitem__", &[Ty::int(), Ty::int()], Ty::none()),
            declaration("I.__deinit__", &[Ty::int()], Ty::none()),
        ],
    )
}

/// Every subscript and storage-destroy form: reads through an accessor
/// (one with every field of the checked call set) and through an
/// intrinsic, a multi-index read, stores with the value last and before
/// its index, and destroys naming no destructor, as drop elaboration
/// leaves them (it calls a destroy's named destructor).
fn every_form() -> MirProgram {
    let mut by_reference = accessor("S.__getitem__$ref", 1, Ty::new(TyKind::Ref(reference())));
    by_reference.reference_result = Some(reference());
    by_reference.receiver_convention = Some(mojito_ast::ast::ArgConvention::Imm);
    by_reference.param_decls = vec![value_param("S.__getitem__$ref")];
    by_reference.instantiated_args = vec![three()];
    by_reference.refined_bound = Some(vec!["Copyable".into()]);
    subscripts(
        &[
            (4, Ty::int()),
            (5, Ty::new(TyKind::Ref(reference()))),
            (6, Ty::int()),
            (7, Ty::int()),
            (8, Ty::none()),
            (9, Ty::none()),
        ],
        vec![
            get(4, accessor("S.__getitem__", 1, Ty::int())),
            get(5, by_reference),
            MirInstr::Index {
                dest: Reg(6),
                base: Reg(2),
                index: Reg(1),
                call: None,
                intrinsic: Some(MirIntrinsicSubscript::VariadicStorage),
            },
            multi(7, accessor("S.__getitem__", 1, Ty::int())),
            set(None),
            set(Some(0)),
            destroy(8, None),
            destroy(9, None),
        ],
    )
}

/// `f(%r0: ref S, %r1: Int, slot)` reading `%r0[%r1]` through a raising
/// accessor with flag `%r2`, then deciding it.
fn raising(read: fn(u32, MirSubscriptCall) -> MirInstr) -> MirProgram {
    let mut call = accessor("S.__getitem__", 1, Ty::int());
    call.raises = Some(Raises {
        ty: Ty::error(),
        flag: Reg(2),
        error: ErrorSlot::Address(Reg(3)),
    });
    let region = MirInstr::If {
        results: Vec::new(),
        cond: Reg(2),
        then: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::ErrorReturn,
        }),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::Yield(Vec::new()),
        }),
    };
    let mut function = body(
        &[(0, receiver()), (1, Ty::int()), (3, slot_ty())],
        &[(2, Ty::bool()), (4, Ty::int())],
        vec![read(4, call), region],
        MirTerm::Return(Some(Reg(4))),
    );
    function.raises = true;
    function.error_ty = Some(Ty::error());
    function.error_slot = Some(ErrorSlot::Address(Reg(3)));
    let mut accessor = method("S.__getitem__", &[Ty::int()], Ty::int());
    accessor.raises = true;
    accessor.error_ty = Some(Ty::error());
    program(function, vec![accessor])
}

/// `program` imported with `edit` applied to its first `T` op.
fn edited<T: Op>(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, module) = module(program);
    let op = first::<T>(&ctx, module.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, module)
}

/// The checked call `op` carries.
fn gap(ctx: &Context, op: Ptr<Operation>) -> SubscriptCallAttr {
    op.deref(ctx)
        .attributes
        .get::<SubscriptCallAttr>(&ATTR_KEY_MOJITO_SUBSCRIPT_CALL)
        .cloned()
        .unwrap()
}

#[test]
fn every_subscript_form_round_trips() {
    crosses(&every_form());
}

#[test]
fn a_raising_index_get_and_its_error_region_round_trip() {
    crosses(&raising(get));
}

#[test]
fn a_raising_index_multi_and_its_error_region_round_trip() {
    crosses(&raising(multi));
}

/// A raising read returns its flag first and passes its error slot after
/// its index, as a raising call does.
#[test]
fn a_raising_read_splits_its_operands() {
    let (ctx, module) = module(&raising(get));
    let op = first::<IndexGetOp>(&ctx, module.get_operation()).unwrap();
    let read = Operation::get_op::<IndexGetOp>(op, &ctx).unwrap();
    let operands = read.call_operands(&ctx).unwrap();
    assert_eq!(operands.arguments.len(), 1);
    assert!(operands.error_slot.is_some());
    assert_eq!(operands.registers, Vec::new());
    assert_eq!(read.raise_flag(&ctx), Some(op.deref(&ctx).get_result(0)));
}

/// No subscript or storage destroy has a core row, so each may do
/// anything and is kept.
#[test]
fn each_op_has_side_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let get = first::<IndexGetOp>(&ctx, root).unwrap();
    let multi = first::<IndexMultiOp>(&ctx, root).unwrap();
    let set = first::<IndexMultiSetOp>(&ctx, root).unwrap();
    let destroy = first::<PointerDestroyOp>(&ctx, root).unwrap();
    assert!(
        Operation::get_op::<IndexGetOp>(get, &ctx)
            .unwrap()
            .has_side_effects(&ctx)
    );
    assert!(
        Operation::get_op::<IndexMultiOp>(multi, &ctx)
            .unwrap()
            .has_side_effects(&ctx)
    );
    assert!(
        Operation::get_op::<IndexMultiSetOp>(set, &ctx)
            .unwrap()
            .has_side_effects(&ctx)
    );
    assert!(
        Operation::get_op::<PointerDestroyOp>(destroy, &ctx)
            .unwrap()
            .has_side_effects(&ctx)
    );
}

/// IG1: a read carrying neither its checked call nor an intrinsic, which
/// the raise edge reads its compile-time registers off.
#[test]
fn a_read_without_its_dispatch_is_refused() {
    let (ctx, module) = edited::<IndexGetOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_SUBSCRIPT_CALL);
    });
    invalid(&ctx, module, "`mojito.index_get` carries its gap attribute");
}

/// IG1: a read carrying both its checked call and an intrinsic.
#[test]
fn a_read_with_two_dispatches_is_refused() {
    let (ctx, module) = edited::<IndexGetOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_SUBSCRIPT_INTRINSIC.clone(),
            SubscriptIntrinsicAttr::import(MirIntrinsicSubscript::TupleStorage),
        );
    });
    invalid(
        &ctx,
        module,
        "carries exactly one of its `mojito_subscript_call`",
    );
}

/// IG2: a read at two indexes.
#[test]
fn a_read_at_two_indexes_is_refused() {
    let (ctx, module) = edited::<IndexGetOp>(&every_form(), |ctx, op| {
        let index = op.deref(ctx).get_operand(1);
        Operation::push_operand(op, ctx, index);
    });
    invalid(&ctx, module, "reads its base at one index, not 2");
}

/// IG3: an intrinsic read that raises.
#[test]
fn a_raising_intrinsic_read_is_refused() {
    let (ctx, module) = edited::<IndexGetOp>(&raising(get), |ctx, op| {
        let attributes = &mut op.deref_mut(ctx).attributes;
        attributes.0.remove(&ATTR_KEY_MOJITO_SUBSCRIPT_CALL);
        attributes.set(
            ATTR_KEY_MOJITO_SUBSCRIPT_INTRINSIC.clone(),
            SubscriptIntrinsicAttr::import(MirIntrinsicSubscript::VariadicStorage),
        );
    });
    invalid(&ctx, module, "an intrinsic `mojito.index_get` raises");
}

/// SC0: a multi-index read and a store without their checked call, which
/// the raise edge reads its compile-time registers off.
#[test]
fn a_multi_index_op_without_its_call_is_refused() {
    let (ctx, module) = edited::<IndexMultiOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_SUBSCRIPT_CALL);
    });
    invalid(
        &ctx,
        module,
        "`mojito.index_multi` carries its gap attribute",
    );
    let (ctx, module) = edited::<IndexMultiSetOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_SUBSCRIPT_CALL);
    });
    invalid(
        &ctx,
        module,
        "`mojito.index_multi_set` carries its gap attribute",
    );
}

/// SC1: `param_decls` that is no `!kgen.generator`.
#[test]
fn parameter_declarations_of_another_type_are_refused() {
    let (ctx, module) = edited::<IndexMultiOp>(&every_form(), |ctx, op| {
        let mut gap = gap(ctx, op);
        gap.param_decls = import_type(ctx, &Ty::int()).unwrap();
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_SUBSCRIPT_CALL.clone(), gap);
    });
    invalid(
        &ctx,
        module,
        "`mojito.index_multi`'s `param_decls` is a `!kgen.generator`",
    );
}

/// SC2: a `reference_result` that is no `!lit.ref`.
#[test]
fn a_reference_result_of_a_value_type_is_refused() {
    let (ctx, module) = edited::<IndexGetOp>(&every_form(), |ctx, op| {
        let mut gap = gap(ctx, op);
        gap.reference_result = OptionalType::Some(import_type(ctx, &Ty::int()).unwrap());
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_SUBSCRIPT_CALL.clone(), gap);
    });
    invalid(
        &ctx,
        module,
        "`mojito.index_get`'s `reference_result` is a `!lit.ref`",
    );
}

/// SC3: a positional argument past the operands the store passes.
#[test]
fn a_positional_argument_past_the_operands_is_refused() {
    let (ctx, module) = edited::<IndexMultiSetOp>(&every_form(), |ctx, op| {
        let mut gap = gap(ctx, op);
        gap.arguments[1].source = PayloadArgumentSource::Positional(4);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_SUBSCRIPT_CALL.clone(), gap);
    });
    invalid(
        &ctx,
        module,
        "binds positional argument 4 but passes 2 arguments",
    );
}

/// MS1: a value slot no index follows.
#[test]
fn a_value_slot_past_the_indexes_is_refused() {
    let (ctx, module) = edited::<IndexMultiSetOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_VALUE_SLOT.clone(),
            ValueSlotAttr { slot: 1 },
        );
    });
    invalid(
        &ctx,
        module,
        "places its value at 1, which no index of its 1 follows",
    );
}

/// The raise edge: a store returning a flag and a value, and a store
/// that raises without its error region.
#[test]
fn a_store_returning_a_value_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<IndexMultiSetOp>(&ctx, module.get_operation()).unwrap();
    let operands: Vec<_> = op.deref(&ctx).operands().collect();
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let gap = gap(&ctx, op);
    let store = IndexMultiSetOp::new(&mut ctx, gap, None, operands, vec![int, int]);
    store.get_operation().insert_before(&ctx, op);
    invalid(
        &ctx,
        module,
        "`mojito.index_multi_set` returns no value, after its raise flag when it raises, not 2 results",
    );
}

/// PD1: a destroy without its element type.
#[test]
fn a_destroy_without_its_element_is_refused() {
    let (ctx, module) = edited::<PointerDestroyOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_ELEMENT);
    });
    invalid(
        &ctx,
        module,
        "`mojito.pointer_destroy` carries its `element` type",
    );
}

/// PD2: a destroy of another element, and one through an immutable
/// pointer.
#[test]
fn a_destroy_through_other_storage_is_refused() {
    let (ctx, other) = edited::<PointerDestroyOp>(&every_form(), |ctx, op| {
        let bool = import_type(ctx, &Ty::bool()).unwrap();
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_ELEMENT.clone(), TypeAttr::new(bool));
    });
    invalid(
        &ctx,
        other,
        "through a mutable `Pointer` or `!lit.ref` of it",
    );
    let mut program = every_form();
    program.functions[0]
        .1
        .reg_types
        .insert(3, pointer(&Mutability::Immutable));
    program.functions[0].1.param_types[3] = pointer(&Mutability::Immutable);
    let (ctx, immutable) = module(&program);
    invalid(
        &ctx,
        immutable,
        "through a mutable `Pointer` or `!lit.ref` of it",
    );
}

/// PD3: a destroy at a `Bool` index.
#[test]
fn a_destroy_at_another_index_type_is_refused() {
    let mut program = every_form();
    let function = &mut program.functions[0].1;
    function.body.instrs = vec![MirInstr::PointerStorageDestroy {
        dest: Reg(8),
        pointer: Reg(3),
        index: Reg(10),
        element: Ty::int(),
        destructor: None,
    }];
    function.entry_regs.push(Reg(10));
    function.param_types.push(Ty::bool());
    function.owned_params.push(false);
    function.deinit_params.push(false);
    function.ref_params.push(false);
    function.n_params += 1;
    function.n_regs = 11;
    function.reg_types.insert(10, Ty::bool());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "takes an `Int` index and yields `None`");
}

/// PD4: a member binding compile-time arguments, and one the module does
/// not know.
#[test]
fn a_destroy_of_a_bad_member_is_refused() {
    let member = |ctx: &Context, symbol: &str, arguments| FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments,
        signature: import_type(ctx, &Ty::int()).unwrap(),
    };
    let (ctx, module) = edited::<PointerDestroyOp>(&every_form(), |ctx, op| {
        let argument = PayloadTyArg::Ty(import_type(ctx, &Ty::int()).unwrap());
        let member = member(ctx, "I.__deinit__", vec![argument]);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), member);
    });
    invalid(
        &ctx,
        module,
        "`mojito.pointer_destroy`'s member `I.__deinit__` binds compile-time arguments",
    );
    let (ctx, module) = edited::<PointerDestroyOp>(&every_form(), |ctx, op| {
        let member = member(ctx, "T.__deinit__", Vec::new());
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), member);
    });
    invalid(
        &ctx,
        module,
        "`mojito.pointer_destroy` names `T.__deinit__`, which the module neither defines nor links",
    );
}

/// A multi-index read without its checked call, which MIR's verifier
/// rejects, is refused on import, by name.
#[test]
fn a_multi_index_without_its_call_is_refused_on_import() {
    let mut program = every_form();
    program.functions[0].1.body.instrs = vec![MirInstr::MultiIndex {
        dest: Reg(7),
        object: Reg(0),
        args: vec![MirSubscriptArg::Index(Reg(1))],
        call: None,
    }];
    refused(
        &program,
        "`f` holds an `index.multi` without its checked call",
    );
}
