//! The atomic ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every atomic form, each op declares MIR's `atomic`
//! row's effects, a template's ordering crosses as its expression, each
//! malformed op is refused with its diagnostic, and the forms no lowering
//! spells are refused on import.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ir::effects::Effects;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::mlir::{AtomicBinOp, AtomicOp, AtomicOrdering};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, kgen_simd_ty, storage_ty};

use super::{
    ATTR_KEY_BIN_OP, ATTR_KEY_FAILURE_ORDERING, ATTR_KEY_ORDERING, AtomicCmpxchgOp,
    AtomicOrderingAttr, AtomicRmwOp, FenceOp, Ordering, PayloadOrdering, import_syncscope,
    set_syncscope,
};
use crate::effects::MemoryEffectsInterface;
use crate::kgen::call::tests::{
    body, crosses, effects_cross, first, invalid, module, program, refused,
};
use crate::pop::memory::{LoadOp, StoreOp};
use crate::transforms::translation_check::atomic_ordering;
use crate::types::{ExportContext, import_type};

fn element() -> Ty {
    storage_ty(&Ty::int())
}

fn reference(referent: Ty) -> Ty {
    Ty::lit_ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::Known(0),
    })
}

fn flag() -> Ty {
    kgen_simd_ty(Dtype::Bool, 1)
}

fn exchanged() -> Ty {
    Ty::new(TyKind::Tuple(vec![element(), flag()]))
}

fn order(ordering: AtomicOrdering) -> Const {
    Const::Value(CtValue::MlirAttr(format!(
        "#pop.atomic_ordering<{}>",
        ordering.mnemonic()
    )))
}

fn scope() -> Const {
    Const::Value(CtValue::KgenString("singlethread".into()))
}

/// The atomic `op` into `dest`, which a store and a fence, yielding
/// nothing, do not define.
fn atomic(
    dest: u32,
    op: AtomicOp,
    reference: Option<u32>,
    operands: &[u32],
    ordering: AtomicOrdering,
) -> MirInstr {
    MirInstr::Atomic {
        dest: (!matches!(op, AtomicOp::Store | AtomicOp::Fence)).then_some(Reg(dest)),
        op,
        reference: reference.map(Reg),
        operands: operands.iter().map(|reg| Reg(*reg)).collect(),
        ordering: order(ordering),
        failure_ordering: matches!(op, AtomicOp::Cmpxchg { .. })
            .then(|| order(AtomicOrdering::Monotonic)),
        syncscope: None,
    }
}

/// `instruction`, an atomic, at the scope `scope`.
fn with_scope(mut instruction: MirInstr, scope: Const) -> MirInstr {
    if let MirInstr::Atomic { syncscope, .. } = &mut instruction {
        *syncscope = Some(scope);
    }
    instruction
}

/// `instruction`, an atomic, with the failure ordering `failure`.
fn with_failure(mut instruction: MirInstr, failure: Option<Const>) -> MirInstr {
    if let MirInstr::Atomic {
        failure_ordering, ..
    } = &mut instruction
    {
        *failure_ordering = failure;
    }
    instruction
}

/// `k`'s debug text, which compares constants: `Const` has no equality.
fn spelled(k: &Const) -> String {
    format!("{k:?}")
}

/// `f(%r0: Int, %r1: !lit.ref<scalar<index>>, %r2: scalar<index>) -> Int`
/// over `defined`, holding `instrs`, returning `%r0`.
fn accesses(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, reference(element())), (2, element())],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// `f` holding one strong cmpxchg through `%r1: address` of `%r2:
/// expected` for `%r3: desired`, into `%r4: result`.
fn exchange(address: Ty, expected: Ty, desired: Ty, result: Ty) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, address), (2, expected), (3, desired)],
            &[(4, result)],
            vec![atomic(
                4,
                AtomicOp::Cmpxchg { weak: false },
                Some(1),
                &[2, 3],
                AtomicOrdering::SeqCst,
            )],
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// Every atomic form: a load, a store, each rmw, a strong and a weak
/// cmpxchg, and a fence, one with a scope.
fn every_form() -> MirProgram {
    let mut instrs = vec![
        atomic(3, AtomicOp::Load, Some(1), &[], AtomicOrdering::Acquire),
        atomic(4, AtomicOp::Store, Some(1), &[2], AtomicOrdering::Release),
    ];
    let mut defined = vec![(3, element()), (10, exchanged()), (11, exchanged())];
    for (index, bin_op) in AtomicBinOp::ALL.into_iter().enumerate() {
        let dest = 5 + u32::try_from(index).unwrap();
        instrs.push(atomic(
            dest,
            AtomicOp::Rmw(bin_op),
            Some(1),
            &[2],
            AtomicOrdering::SeqCst,
        ));
        defined.push((dest, element()));
    }
    instrs.extend([
        atomic(
            10,
            AtomicOp::Cmpxchg { weak: false },
            Some(1),
            &[2, 2],
            AtomicOrdering::AcqRel,
        ),
        atomic(
            11,
            AtomicOp::Cmpxchg { weak: true },
            Some(1),
            &[2, 2],
            AtomicOrdering::SeqCst,
        ),
        with_scope(
            atomic(12, AtomicOp::Fence, None, &[], AtomicOrdering::SeqCst),
            scope(),
        ),
    ]);
    accesses(&defined, instrs)
}

/// The first op of `T` in `program` imported, with `edit` applied to it.
fn edited<T: Op>(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, module) = module(program);
    let op = first::<T>(&ctx, module.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, module)
}

fn set_known(ctx: &Context, op: Ptr<Operation>, ordering: AtomicOrdering) {
    op.deref_mut(ctx).attributes.set(
        ATTR_KEY_ORDERING.clone(),
        AtomicOrderingAttr(PayloadOrdering::import(ordering)),
    );
}

fn handle(ctx: &Context, ty: &Ty) -> TypeHandle {
    import_type(ctx, ty).unwrap()
}

#[test]
fn every_atomic_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// A store and a fence yield nothing, as upstream's ops have no result.
#[test]
fn a_store_and_a_fence_have_no_result() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let store = first::<StoreOp>(&ctx, root).unwrap();
    let fence = first::<FenceOp>(&ctx, root).unwrap();
    for op in [store, fence] {
        assert_eq!(op.deref(&ctx).get_num_results(), 0);
    }
}

/// A store MIR spells with a destination, which its op does not yield.
#[test]
fn a_store_defining_a_value_is_refused() {
    let mut store = atomic(4, AtomicOp::Store, Some(1), &[2], AtomicOrdering::Release);
    if let MirInstr::Atomic { dest, .. } = &mut store {
        *dest = Some(Reg(4));
    }
    refused(
        &accesses(&[(4, Ty::none_type())], vec![store]),
        "`atomic store` does not hold the address, values, and result its op names",
    );
}

/// A load MIR spells without a destination.
#[test]
fn a_load_yielding_nothing_is_refused() {
    let mut load = atomic(3, AtomicOp::Load, Some(1), &[], AtomicOrdering::Acquire);
    if let MirInstr::Atomic { dest, .. } = &mut load {
        *dest = None;
    }
    refused(
        &accesses(&[], vec![load]),
        "`atomic load` does not hold the address, values, and result its op names",
    );
}

/// Each atomic op declares MIR's `atomic` row's effects, which an atomic
/// load and store share, so none is dead when nothing reads it.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let atomic = Effects::READS.with(Effects::WRITES);
    for op in [
        first::<AtomicRmwOp>(&ctx, root),
        first::<AtomicCmpxchgOp>(&ctx, root),
        first::<FenceOp>(&ctx, root),
    ] {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let declared = pliron::op::op_cast::<dyn MemoryEffectsInterface>(op.as_ref())
            .expect("an op with a core row")
            .effects();
        assert_eq!(declared, atomic);
    }
    for op in [
        first::<AtomicRmwOp>(&ctx, root),
        first::<AtomicCmpxchgOp>(&ctx, root),
        first::<FenceOp>(&ctx, root),
        first::<LoadOp>(&ctx, root),
        first::<StoreOp>(&ctx, root),
    ] {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        assert!(side);
    }
}

/// A closed ordering is upstream's attribute, and a template's its own
/// expression; each crosses back.
#[test]
fn orderings_cross() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    let closed = order(AtomicOrdering::AcqRel);
    let ordering = Ordering::import(&ctx, &closed).unwrap();
    assert_eq!(ordering, Ordering::Known(AtomicOrdering::AcqRel));
    assert_eq!(
        spelled(
            &ordering
                .export(&ctx, &ExportContext::from(params.clone()))
                .unwrap()
        ),
        spelled(&closed)
    );
    let deferred = MetaTy::value(Ty::new(TyKind::KgenDeferred));
    let template = Const::Param(params.decl_ref(ParamId::new("f", 0), "ordering", deferred));
    let ordering = Ordering::import(&ctx, &template).unwrap();
    assert!(ordering.known().is_none());
    assert_eq!(
        spelled(
            &ordering
                .export(&ctx, &ExportContext::from(params.clone()))
                .unwrap()
        ),
        spelled(&template)
    );
}

/// A cmpxchg MIR spells without a failure ordering, which no lowering
/// does.
#[test]
fn a_cmpxchg_without_a_failure_ordering_is_refused() {
    let program = accesses(
        &[(3, exchanged())],
        vec![with_failure(
            atomic(
                3,
                AtomicOp::Cmpxchg { weak: false },
                Some(1),
                &[2, 2],
                AtomicOrdering::SeqCst,
            ),
            None,
        )],
    );
    refused(&program, "has no failure ordering");
}

/// A failure ordering on an op that is no cmpxchg.
#[test]
fn a_failure_ordering_beside_no_cmpxchg_is_refused() {
    let program = accesses(
        &[(3, element())],
        vec![with_failure(
            atomic(3, AtomicOp::Load, Some(1), &[], AtomicOrdering::Acquire),
            Some(order(AtomicOrdering::Monotonic)),
        )],
    );
    refused(&program, "only a cmpxchg takes");
}

/// AL1: upstream's `pop.load` verifier.
#[test]
fn a_load_at_a_release_ordering_is_refused() {
    let (ctx, module) = edited::<LoadOp>(&every_form(), |ctx, op| {
        set_known(ctx, op, AtomicOrdering::Release);
    });
    invalid(
        &ctx,
        module,
        "invalid atomic ordering 'release' for load operation",
    );
}

/// AS1: upstream's `pop.store` verifier, of a scope beside no atomic
/// ordering.
#[test]
fn a_store_scoped_at_no_atomic_ordering_is_refused() {
    let (ctx, module) = edited::<StoreOp>(&every_form(), |ctx, op| {
        set_known(ctx, op, AtomicOrdering::NotAtomic);
        set_syncscope(ctx, op, import_syncscope(ctx, &scope()).unwrap());
    });
    invalid(
        &ctx,
        module,
        "cannot specify syncscope without an atomic store",
    );
}

/// SC1: upstream's `AttrOfType<KGEN_StringType>` scope.
#[test]
fn a_scope_of_no_string_is_refused() {
    let (ctx, module) = edited::<FenceOp>(&every_form(), |ctx, op| {
        let scope =
            crate::kgen::constant::import_constant(ctx, &Const::Int(1), handle(ctx, &Ty::int()))
                .unwrap();
        set_syncscope(ctx, op, scope);
    });
    invalid(
        &ctx,
        module,
        "`pop.fence`'s `syncscope` is a `!kgen.string`",
    );
}

/// RM1.
#[test]
fn an_rmw_without_its_combination_is_refused() {
    let (ctx, module) = edited::<AtomicRmwOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_BIN_OP);
    });
    invalid(
        &ctx,
        module,
        "`pop.atomic_rmw` carries its `bin_op` and `ordering`",
    );
}

/// RM2: upstream's `PointerElementType`.
#[test]
fn an_rmw_of_another_element_is_refused() {
    let float = kgen_simd_ty(Dtype::Float32, 1);
    let program = program(
        body(
            &[
                (0, Ty::int()),
                (1, reference(element())),
                (2, float.clone()),
            ],
            &[(3, float)],
            vec![atomic(
                3,
                AtomicOp::Rmw(AtomicBinOp::Add),
                Some(1),
                &[2],
                AtomicOrdering::SeqCst,
            )],
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.atomic_rmw`'s value is a");
}

/// `f` storing `%r2`, a `Scalar`'s storage, through `%r1`, a reference to
/// the `Scalar`, by `store`.
fn store_of_storage(store: MirInstr) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, reference(Ty::int())), (2, element())],
            &[],
            vec![store],
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// RM2 and AS1's element as MIR's `atomic` reads it: the pin's
/// `Atomic.store` stores a `Scalar`'s `_mlir_value` through a pointer to
/// the `Scalar`.
#[test]
fn an_atomic_store_of_a_scalars_storage_through_the_scalar_round_trips() {
    crosses(&store_of_storage(atomic(
        3,
        AtomicOp::Store,
        Some(1),
        &[2],
        AtomicOrdering::SeqCst,
    )));
}

/// A plain store compares its element as `pop.store` always does.
#[test]
fn a_plain_store_of_a_scalars_storage_through_the_scalar_is_refused() {
    let (ctx, module) = module(&store_of_storage(MirInstr::PopStore {
        value: Reg(2),
        pointer: Reg(1),
    }));
    invalid(&ctx, module, "`pop.store`'s value is a");
}

/// RM3: upstream's `AllTypesMatch`.
#[test]
fn an_rmw_into_another_type_is_refused() {
    let (ctx, module) = edited::<AtomicRmwOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &kgen_simd_ty(Dtype::Int64, 1));
        let result = op.deref(ctx).get_result(0);
        result.set_type(ctx, ty);
    });
    invalid(&ctx, module, "`pop.atomic_rmw` yields its value's type");
}

/// RM4: upstream's `UnboundOrArithmeticScalar`.
#[test]
fn an_rmw_of_bool_lanes_is_refused() {
    let program = program(
        body(
            &[(0, Ty::int()), (1, reference(flag())), (2, flag())],
            &[(3, flag())],
            vec![atomic(
                3,
                AtomicOp::Rmw(AtomicBinOp::Xchg),
                Some(1),
                &[2],
                AtomicOrdering::SeqCst,
            )],
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.atomic_rmw` takes an index, integral, or float `!kgen.scalar`",
    );
}

/// CX1.
#[test]
fn a_cmpxchg_without_its_failure_ordering_is_refused() {
    let (ctx, module) = edited::<AtomicCmpxchgOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_FAILURE_ORDERING);
    });
    invalid(
        &ctx,
        module,
        "carries its `success_ordering` and `failure_ordering`",
    );
}

/// CX2: upstream's `PointerElementType`.
#[test]
fn a_cmpxchg_of_another_element_is_refused() {
    let wide = kgen_simd_ty(Dtype::Int32, 1);
    let program = exchange(reference(wide), element(), element(), exchanged());
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.atomic_cmpxchg`'s compared value is a");
}

/// CX3: upstream's `AllTypesMatch`, of two values `LowerLIT` makes one
/// element.
#[test]
fn a_cmpxchg_of_two_types_is_refused() {
    let pointer = |origin| {
        Ty::pointer(
            Ty::int(),
            origin,
            &Mutability::Mutable,
            AddressSpaceSlot::Known(0),
        )
    };
    let held = pointer(Origin::Untracked { mutable: true });
    let program = exchange(
        reference(held.clone()),
        held.clone(),
        pointer(Origin::Static),
        Ty::new(TyKind::Tuple(vec![held, flag()])),
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "compares and stores one type");
}

/// CX4: upstream's `UnboundOrIndexOrInt`.
#[test]
fn a_cmpxchg_of_float_lanes_is_refused() {
    let float = kgen_simd_ty(Dtype::Float64, 1);
    let program = exchange(
        reference(float.clone()),
        float.clone(),
        float.clone(),
        Ty::new(TyKind::Tuple(vec![float, flag()])),
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.atomic_cmpxchg` takes an index or integral `!kgen.scalar`",
    );
}

/// CX5: upstream's `TypesMatchWith` result.
#[test]
fn a_cmpxchg_into_another_pair_is_refused() {
    let (ctx, module) = edited::<AtomicCmpxchgOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &Ty::new(TyKind::Tuple(vec![element(), element()])));
        let result = op.deref(ctx).get_result(0);
        result.set_type(ctx, ty);
    });
    invalid(&ctx, module, "`pop.atomic_cmpxchg` yields a `!kgen.struct`");
}

/// FE1.
#[test]
fn a_fence_without_its_ordering_is_refused() {
    let (ctx, module) = edited::<FenceOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_ORDERING);
    });
    invalid(&ctx, module, "`pop.fence` carries its `ordering`");
}

/// FE2: upstream's `pop.fence` verifier.
#[test]
fn a_fence_at_a_monotonic_ordering_is_refused() {
    let (ctx, module) = edited::<FenceOp>(&every_form(), |ctx, op| {
        set_known(ctx, op, AtomicOrdering::Monotonic);
    });
    invalid(
        &ctx,
        module,
        "can be given only acquire, release, acq_rel, and seq_cst orderings",
    );
}

/// LLVM's verifier refuses these orderings, not the op's: an rmw that is
/// unordered, and a cmpxchg whose failure ordering releases.
#[test]
fn translation_refuses_an_ordering_llvm_does() {
    let rmw = AtomicOp::Rmw(AtomicBinOp::Add);
    let verdict = |ordering| {
        let access = atomic(3, rmw, Some(1), &[2], ordering);
        let (ctx, module) = module(&accesses(&[(3, element())], vec![access]));
        let op = first::<AtomicRmwOp>(&ctx, module.get_operation()).unwrap();
        atomic_ordering(&ctx, op)
    };
    assert_eq!(verdict(AtomicOrdering::Monotonic), None);
    assert_eq!(
        verdict(AtomicOrdering::Unordered).as_deref(),
        Some("atomicrmw instructions cannot be unordered.")
    );
    let verdict = |failure| {
        let access = atomic(
            3,
            AtomicOp::Cmpxchg { weak: false },
            Some(1),
            &[2, 2],
            AtomicOrdering::SeqCst,
        );
        let access = with_failure(access, Some(order(failure)));
        let (ctx, module) = module(&accesses(&[(3, exchanged())], vec![access]));
        let op = first::<AtomicCmpxchgOp>(&ctx, module.get_operation()).unwrap();
        atomic_ordering(&ctx, op)
    };
    assert_eq!(verdict(AtomicOrdering::Acquire), None);
    assert_eq!(
        verdict(AtomicOrdering::Release).as_deref(),
        Some("cmpxchg failure ordering cannot include release semantics")
    );
}

/// AO1: a closed attribute that is no ordering, which only an instance's
/// closed parameter spells.
#[test]
fn a_closed_attribute_that_is_no_ordering_is_refused() {
    let mut fence = atomic(3, AtomicOp::Fence, None, &[], AtomicOrdering::SeqCst);
    if let MirInstr::Atomic { ordering, .. } = &mut fence {
        *ordering = Const::Value(CtValue::MlirAttr("#pop.fmf<fast>".into()));
    }
    let (ctx, module) = module(&accesses(&[], vec![fence]));
    invalid(&ctx, module, "'pop.fence' op requires attribute 'ordering'");
}
