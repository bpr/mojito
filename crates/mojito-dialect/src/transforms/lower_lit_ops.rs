//! `lower-lit`'s op phase over a module keeping its bodies' slots:
//! upstream's `LITLowerer::lowerLITOps`.
//!
//! Upstream's op phase runs right after the lifetime check and destructor
//! insertion, before the type phase (`lowerLITTypes`) lowers memory. It erases
//! the ownership ops "used internally by the frontend and ownership lowering,
//! but … not needed after that", and lowers each LIT op that needs no type
//! lowering. Over the emitter's module that is, one function per step, each a
//! walk of the function's ops in source order:
//!
//! 1. each lifetime-only marker erased, with the steps of the place it
//!    marked ([`erase_markers`]): `lit.ownership.use`,
//!    `lit.ownership.mark_initialized`, `lit.ownership.mark_destroyed`, and
//!    the `mojito.loans_establish` and `mojito.interiors_invalidate` gaps,
//!    which carry what upstream's `CheckLifetimes` keeps to itself;
//! 2. each `mojito.drop_reg` still naming its destructor called
//!    ([`lower_named_drops`]);
//! 3. each `mojito.pointer_take` and `mojito.pointer_destroy` at index 0,
//!    upstream's `lit.load.consume`, the `lit.ref.load` through an
//!    untracked `!lit.ref` that `LowerLIT` leaves, a destroy then calling
//!    its destructor, `Deinitable.__deinit__`'s witness, or nothing
//!    ([`lower_consumes`]);
//! 4. each `mojito.scalar_truth` the `__bool__` body upstream inlines
//!    ([`lower_truth_tests`]);
//! 5. each `lit.ref.pack.create` a `kgen.struct_create` of its element
//!    references and each `lit.ref.pack.concat` a `kgen.struct_concat`
//!    ([`lower_ref_packs`]).
//!
//! Each value made is named after a fresh register in minting order, from the
//! registers the function named before the markers went. A death of a slot or
//! a place naming its destructor is refused: drop elaboration calls each death
//! it names (`LifetimeCheck::emit_destructor_calls`), so none reaches this
//! phase.

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::{ArgConvention, Dtype, InfixOp};
use mojito_checked::declarations::Declarations;
use mojito_common::timing;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::types::{Ty, TyKind, kgen_simd_ty};

use crate::consumes::{
    ConsumeJudge, DestroyLowering, destroy_lowering, destroy_witness, untracked_reference_ty,
};
use crate::export::ordered_ops;
use crate::fold::FoldAdaptor;
use crate::fold::defined_by;
use crate::import::import_pop_binary;
use crate::kgen::aggregate::{StructConcatOp, StructCreateOp};
use crate::kgen::call::{CallOp, CallParamOp, GetWitnessAttr};
use crate::kgen::constant::ParamConstantOp;
use crate::kgen::func::import_generator;
use crate::kgen::module::KgenModule;
use crate::kgen::ops::{FuncOp, GeneratorOp};
use crate::kgen::param::ParamAttr;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::types::NoneType;
use crate::lit::ownership::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::lit::pack::{RefPackConcatOp, RefPackCreateOp};
use crate::lit::var::RefLoadOp;
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::call::{CallParamAttr, OptionalConvention, PayloadResultAdapter, import_spread};
use crate::mojito::constant::{LiteralMaterializeOp, SourceSitesAttr};
use crate::mojito::lifecycle::{
    DestroyOp, DropRegOp, PointerDestroyOp, PointerTakeOp, ValueCopyOp, destructor,
};
use crate::mojito::loan::{InteriorsInvalidateOp, LoansEstablishOp};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::ScalarTruthOp;
use crate::mojito::slot::is_place_step;
use crate::pop::memory::LoadOp;
use crate::rewriter::{PatternRewriter, nested_ops, operands, results};
use crate::scalar_truth::{TruthLowering, truth_lowering, zero_literal};
use crate::transforms::callees::Callees;
use crate::transforms::lifecycle_calls::{lower_drop, plain_gap};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::import_type;

/// The op phase over each body of `module`, whose declarations are
/// `declarations`. Returns the symbol of each function it changed, in the
/// module's order.
///
/// # Errors
///
/// A marker whose result is read, a death of a slot or a place naming its
/// destructor, a destroy's destructor or witness no declaration declares,
/// or a type that does not import or export.
pub fn lower_lit_ops(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<Vec<String>> {
    let types = TrivialTypes::of_module(ctx, module, declarations.clone())?;
    let callees = Callees::default();
    let functions: Vec<Ptr<Operation>> = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| {
            Operation::is_op::<GeneratorOp>(*op, ctx) || Operation::is_op::<FuncOp>(*op, ctx)
        })
        .collect();
    let mut changed = Vec::new();
    for function in functions {
        if lower_function_ops(ctx, function, (&types, &callees), &mut None)? {
            changed.push(crate::kgen::ops::Signature::of(ctx, function)?.symbol);
        }
    }
    Ok(changed)
}

/// The op phase over the one function op `function`: whether it changed.
///
/// The values it makes are named from `next` on, or past the function's last
/// named value when `next` is `None`, which it reads before any marker goes;
/// it leaves `next` past the last.
///
/// # Errors
///
/// As [`lower_lit_ops`].
pub fn lower_function_ops(
    ctx: &mut Context,
    function: Ptr<Operation>,
    (types, callees): (&TrivialTypes, &Callees),
    next: &mut Option<u32>,
) -> Result<bool> {
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let mut rewriter = match *next {
        None => PatternRewriter::new(ctx, function, adaptor),
        Some(_) => PatternRewriter::numbered_from(adaptor, *next),
    };
    let erased = erase_markers(ctx, function)?;
    timing::count("erased_lifetime_markers", erased as u64);
    let called = lower_named_drops(ctx, &mut rewriter, function)?;
    let consumed = lower_consumes(ctx, &mut rewriter, function, types, false)?;
    let tested = lower_truth_tests(ctx, &mut rewriter, function, types)?;
    let packs = lower_ref_packs(ctx, &rewriter, function);
    *next = rewriter.next_register();
    Ok(erased + called + consumed + tested + packs > 0)
}

/// Put `made`, unlinked, where `site` stands, its one result taking the
/// place of `result`, `site`'s, and erase `site`.
fn replace_site(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    site: Ptr<Operation>,
    result: Value,
    made: Ptr<Operation>,
) {
    rewriter.replace_result(ctx, site, result, made);
    made.insert_before(ctx, site);
    Operation::erase(site, ctx);
}

/// The untracked mutable `!lit.ref` to `element` that `pointer` addresses,
/// made before `site` and named after a fresh register with the span of
/// `result`, `site`'s; a `!lit.ref` operand is its own reference. `None`
/// when `pointer` is no address.
fn untracked_reference(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    (site, result): (Ptr<Operation>, Value),
    pointer: Value,
    (element, types): (&Ty, &TrivialTypes),
) -> Result<Option<Value>> {
    let pointer_ty = types.export(ctx, pointer.get_type(ctx))?;
    if matches!(pointer_ty.kind(), TyKind::Ref(_)) {
        return Ok(Some(pointer));
    }
    let Some(reference) = untracked_reference_ty(&pointer_ty, element) else {
        return Ok(None);
    };
    let reference = import_type(ctx, &reference)?;
    let convert = PointerConvertOp::new(ctx, pointer, reference).get_operation();
    rewriter.define_fresh(ctx, site, convert, result);
    convert.insert_before(ctx, site);
    Ok(Some(convert.deref(ctx).get_result(0)))
}

/// Whether `op` is a lifetime-only marker the op phase erases.
fn is_marker(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<OwnershipUseOp>(op, ctx)
        || Operation::is_op::<MarkInitializedOp>(op, ctx)
        || Operation::is_op::<MarkDestroyedOp>(op, ctx)
        || Operation::is_op::<LoansEstablishOp>(op, ctx)
        || Operation::is_op::<InteriorsInvalidateOp>(op, ctx)
}

/// Erase every lifetime-only marker of `function`, and each place step
/// only a marker read: how many markers went.
fn erase_markers(ctx: &mut Context, function: Ptr<Operation>) -> Result<usize> {
    let markers: Vec<Ptr<Operation>> = nested_ops(ctx, function)
        .into_iter()
        .filter(|op| is_marker(ctx, *op))
        .collect();
    for &marker in &markers {
        if results(ctx, marker)
            .iter()
            .any(|result| result.num_uses(ctx) > 0)
        {
            return input_err!(
                marker.deref(ctx).loc(),
                "a lifetime-only marker's result is read"
            );
        }
        let read = operands(ctx, marker);
        Operation::erase(marker, ctx);
        erase_dead_steps(ctx, read);
    }
    Ok(markers.len())
}

/// Call the destructor each `mojito.drop_reg` of `function` names on the
/// value it drops ([`lower_drop`]), as upstream's destructor call consumes
/// a dying register: how many went.
///
/// A death of a slot or a place naming its destructor is refused.
fn lower_named_drops(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
) -> Result<usize> {
    let mut called = 0;
    for op in ordered_ops(ctx, function) {
        let Some(member) = destructor(ctx, op) else {
            continue;
        };
        if Operation::is_op::<DestroyOp>(op, ctx) {
            return input_err!(
                op.deref(ctx).loc(),
                "a death of a slot or a place names `{}`, which drop elaboration calls",
                member.symbol
            );
        }
        let Some(drop) = Operation::get_op::<DropRegOp>(op, ctx) else {
            continue;
        };
        lower_drop(ctx, rewriter, drop, member)?;
        called += 1;
    }
    Ok(called)
}

/// What a destroy outside an instance of the element `ty`, exported as
/// `element`, naming `destructor` or none lowers to ([`destroy_lowering`]).
pub(crate) fn witnessed_destroy_lowering(
    ctx: &Context,
    types: &TrivialTypes,
    (ty, element): (TypeHandle, &Ty),
    destructor: Option<&str>,
) -> Result<DestroyLowering> {
    let info = types.type_decl_info();
    let register_passable = info.register_passable(ctx, ty)?;
    let runs_no_code = info.drop_runs_no_code(ctx, ty)?;
    let judge = ConsumeJudge {
        register_passable: &|_| register_passable,
        runs_no_code: &|_| runs_no_code,
        instance: false,
    };
    Ok(destroy_lowering(&judge, element, destructor))
}

/// Lower each consuming load through a pointer of `function` at index 0
/// outside an instance, its memory `lowered` or not: how many went.
///
/// A take is the read of its element through the untracked reference its
/// pointer is ([`untracked_reference`]): a `lit.ref.load` before memory is
/// lowered, a `pop.load` after. A destroy is its destructor's call on that
/// reference or on the element read through it, the call of
/// `Deinitable.__deinit__`'s witness on the reference, or `none`, as
/// [`destroy_lowering`] decides. A load at another index, or through no
/// address, stays.
pub(crate) fn lower_consumes(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    lowered: bool,
) -> Result<usize> {
    let read = |ctx: &mut Context, reference: Value, ty: TypeHandle| {
        if lowered {
            LoadOp::new(ctx, reference, ty).get_operation()
        } else {
            RefLoadOp::new(ctx, reference, None, ty).get_operation()
        }
    };
    let mut count = 0;
    for site in ordered_ops(ctx, function) {
        let (element, destroy) = if let Some(take) = Operation::get_op::<PointerTakeOp>(site, ctx) {
            (take.element(ctx), None)
        } else if let Some(destroy) = Operation::get_op::<PointerDestroyOp>(site, ctx) {
            (destroy.element(ctx), Some(destructor(ctx, site)))
        } else {
            continue;
        };
        let Some(element_type) = element else {
            continue;
        };
        let [pointer, index] = operands(ctx, site)[..] else {
            continue;
        };
        if !is_zero_index(ctx, index) {
            continue;
        }
        let element = types.export(ctx, element_type)?;
        let result = site.deref(ctx).get_result(0);
        let Some(member) = destroy else {
            let Some(reference) =
                untracked_reference(ctx, rewriter, (site, result), pointer, (&element, types))?
            else {
                continue;
            };
            let ty = result.get_type(ctx);
            let load = read(ctx, reference, ty);
            replace_site(ctx, rewriter, site, result, load);
            count += 1;
            continue;
        };
        let symbol = member.as_ref().map(|member| member.symbol.as_str());
        let lowering = witnessed_destroy_lowering(ctx, types, (element_type, &element), symbol)?;
        let made = match (lowering, member) {
            (
                DestroyLowering::CallReading | DestroyLowering::CallThroughReference,
                Some(member),
            ) => {
                let Some(reference) =
                    untracked_reference(ctx, rewriter, (site, result), pointer, (&element, types))?
                else {
                    continue;
                };
                let receiver = if lowering == DestroyLowering::CallReading {
                    let load = read(ctx, reference, element_type);
                    rewriter.define_fresh(ctx, site, load, result);
                    load.insert_before(ctx, site);
                    load.deref(ctx).get_result(0)
                } else {
                    reference
                };
                let call = CallOp::new(
                    ctx,
                    member,
                    plain_gap(),
                    vec![receiver],
                    vec![result.get_type(ctx)],
                )
                .get_operation();
                SourceSitesAttr::pass_call_site(ctx, site, call);
                call
            }
            (DestroyLowering::Nothing, _) => {
                let none = ParamAttr::constant(ctx, result.get_type(ctx), PayloadValue::None);
                rewriter.replace_by_constant(ctx, site, none)?;
                count += 1;
                continue;
            }
            (DestroyLowering::WitnessCall, _) => {
                let Some(reference) =
                    untracked_reference(ctx, rewriter, (site, result), pointer, (&element, types))?
                else {
                    continue;
                };
                destroy_witness_call(ctx, types.module(), reference, &element, result)?
            }
            _ => continue,
        };
        replace_site(ctx, rewriter, site, result, made);
        count += 1;
    }
    Ok(count)
}

/// Lower each `mojito.scalar_truth` of `function` to the `__bool__` body it
/// stands for ([`truth_lowering`]): how many went.
///
/// A `Bool`'s test is a `mojito.value_copy` of it, a literal's its folded
/// constant, and a scalar's the `pop.cmp ne` of its storage against
/// `Self(0)` and the `Bool` built from the mask. A test of a literal of a
/// symbolic value stays.
fn lower_truth_tests(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<usize> {
    let mut lowered = 0;
    for site in ordered_ops(ctx, function) {
        let Some(truth) = Operation::get_op::<ScalarTruthOp>(site, ctx) else {
            continue;
        };
        let value = truth.get_operation().deref(ctx).get_operand(0);
        let result = site.deref(ctx).get_result(0);
        let operand = types.export(ctx, value.get_type(ctx))?;
        let Some(lowering) = truth_lowering(&operand) else {
            continue;
        };
        lowered += 1;
        let (storage, in_storage, zero) = match lowering {
            TruthLowering::Itself => {
                let copy = ValueCopyOp::new(ctx, value, result.get_type(ctx)).get_operation();
                replace_site(ctx, rewriter, site, result, copy);
                continue;
            }
            TruthLowering::Constant(truth) => {
                let truth = PayloadValue::Bool(truth);
                let truth = ParamAttr::constant(ctx, result.get_type(ctx), truth);
                rewriter.replace_by_constant(ctx, site, truth)?;
                continue;
            }
            TruthLowering::Compare {
                storage,
                in_storage,
                zero,
            } => (storage, in_storage, zero),
        };
        let storage = import_type(ctx, &storage)?;
        let mask_type = import_type(ctx, &kgen_simd_ty(Dtype::Bool, 1))?;
        // `Self(0)` at a symbolic `dtype` is `#pop.int_literal_convert<0>`
        // at the storage, which each instance folds.
        let (literal, zero) = if let Some(zero) = zero {
            (None, constant(ctx, zero, storage))
        } else {
            let literal = zero_literal();
            let literal_type = import_type(ctx, &Ty::int_literal_of(&literal))?;
            let literal = constant(
                ctx,
                PayloadValue::IntLiteral(literal.to_string()),
                literal_type,
            );
            let value = literal.deref(ctx).get_result(0);
            let zero = LiteralMaterializeOp::new(ctx, value, storage).get_operation();
            (Some(literal), zero)
        };
        let bits = (!in_storage)
            .then(|| FieldGetOp::new(ctx, value, MLIR_VALUE_FIELD, storage).get_operation());
        let compared = bits.map_or(value, |bits| bits.deref(ctx).get_result(0));
        let zero_value = zero.deref(ctx).get_result(0);
        let Some(mask) = import_pop_binary(ctx, InfixOp::Ne, compared, zero_value, mask_type, None)
        else {
            return input_err!(site.deref(ctx).loc(), "a truth test's compare has no op");
        };
        // The zero, the mask, the storage, then the literal are named in turn.
        for made in [Some(zero), Some(mask), bits, literal]
            .into_iter()
            .flatten()
        {
            rewriter.define_fresh(ctx, site, made, result);
        }
        for made in [bits, literal, Some(zero), Some(mask)]
            .into_iter()
            .flatten()
        {
            made.insert_before(ctx, site);
        }
        let mask = mask.deref(ctx).get_result(0);
        let create = StructCreateOp::new(ctx, vec![mask], result.get_type(ctx)).get_operation();
        replace_site(ctx, rewriter, site, result, create);
    }
    Ok(lowered)
}

/// Make each `lit.ref.pack.create` of `function` the `kgen.struct_create` of
/// its element references and each `lit.ref.pack.concat` the
/// `kgen.struct_concat` of its operands, each keeping its result's type: how
/// many went.
fn lower_ref_packs(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    function: Ptr<Operation>,
) -> usize {
    let mut lowered = 0;
    for site in nested_ops(ctx, function) {
        let create = Operation::is_op::<RefPackCreateOp>(site, ctx);
        if !create && !Operation::is_op::<RefPackConcatOp>(site, ctx) {
            continue;
        }
        let (elements, result) = (operands(ctx, site), site.deref(ctx).get_result(0));
        let ty = result.get_type(ctx);
        let made = if create {
            StructCreateOp::new(ctx, elements, ty).get_operation()
        } else {
            StructConcatOp::new(ctx, elements, ty).get_operation()
        };
        replace_site(ctx, rewriter, site, result, made);
        lowered += 1;
    }
    lowered
}

/// Erase each place step among `values`' definitions that nothing reads
/// any longer, and the steps before it that only it read.
pub(crate) fn erase_dead_steps(ctx: &mut Context, mut values: Vec<Value>) {
    while let Some(value) = values.pop() {
        let Some(step) = value.defining_op() else {
            continue;
        };
        if !is_place_step(ctx, step) || value.num_uses(ctx) > 0 {
            continue;
        }
        values.extend(operands(ctx, step));
        Operation::erase(step, ctx);
    }
}

/// Whether `index` is the `Int` 0 a constant defines, the only index a
/// consuming load lowers at.
fn is_zero_index(ctx: &Context, index: Value) -> bool {
    defined_by::<ParamConstantOp>(ctx, index)
        .and_then(|constant| constant.constant(ctx))
        .is_some_and(|constant| matches!(constant.closed(ctx), Some(PayloadValue::Int(0))))
}

/// The `kgen.call_param` of `Deinitable.__deinit__`'s witness at `element` on
/// `reference`, typed as `result`, unlinked: upstream's destructor call
/// through the bound.
fn destroy_witness_call(
    ctx: &mut Context,
    symbols: &KgenModule,
    reference: Value,
    element: &Ty,
    result: Value,
) -> Result<Ptr<Operation>> {
    let witness = destroy_witness(element.clone());
    let Some(signature) = symbols.witness_signature(ctx, &witness)? else {
        return pliron::input_err_noloc!(
            "a destroy calls `{}` through `{}`, which declares no such requirement",
            witness.requirement,
            witness.trait_name
        );
    };
    let callee = GetWitnessAttr {
        type_value: import_type(ctx, element)?,
        trait_symbol: witness.trait_name,
        witness_name: witness.requirement.to_string(),
        signature,
    };
    let gap = CallParamAttr {
        receiver: true,
        refresult: false,
        result_adapter: PayloadResultAdapter::import(None),
        recv_writes: true,
        receiver_convention: OptionalConvention::import(Some(ArgConvention::Deinit)),
        param_decls: import_generator(ctx, &[], NoneType::get(ctx).into())?,
        instantiated_args: Vec::new(),
        spread: import_spread(None)?,
        param_args: Vec::new(),
    };
    Ok(CallParamOp::new(
        ctx,
        callee,
        gap,
        vec![reference],
        vec![result.get_type(ctx)],
    )
    .get_operation())
}

/// The `kgen.param_constant` of `k`, typed `ty`, unlinked.
fn constant(ctx: &mut Context, k: PayloadValue, ty: TypeHandle) -> Ptr<Operation> {
    let constant = ParamAttr::constant(ctx, ty, k);
    ParamConstantOp::new(ctx, constant.into(), ty).get_operation()
}
