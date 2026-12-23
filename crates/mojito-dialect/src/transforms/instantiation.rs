//! A generator's instance at a call binding its compile-time parameters.
//!
//! Upstream's `inlineGeneratorCall` builds one before `inlineRegion`
//! splices it: the generator's region cloned, and the call's parameter
//! application replaced through every value type and attribute of the
//! clone, as MLIR's `AttrTypeReplacer` replaces them
//! ([`crate::attr_type_replacer`]).
//!
//! The policy at each site is [`Instantiation`]'s
//! ([`mojito_ir::instantiation`]), which binds the call's arguments, one
//! over the caller's binders kept symbolic:
//!
//! - **a value type**, each op result and block argument, is settled
//!   (`settle_symbolic_cast_pointers`) and instantiated, as MIR's register
//!   types are;
//! - **a type attribute**, a call's receiver, and a witness's type are
//!   instantiated;
//! - **a parameter expression** is replaced: a constant with its form gap
//!   as MIR's constant is, a `kgen.param_constant`'s value retyped by its
//!   replaced result, a variant op's index as MIR's variant index (an
//!   index into a bound pack keeps the call), a `comptime for`'s binder as
//!   MIR's parameter reference;
//! - **a function symbol's and a call's compile-time arguments** are
//!   replaced as MIR's type arguments and parameter arguments are;
//! - a contract's own declarations, a callee's signature, a selecting
//!   bound, and every attribute holding no type or parameter are left, as
//!   MIR's walk leaves them. An attribute of any other kind fails the
//!   instance by name.
//!
//! The binding's reads then run over the instance's ops in this order,
//! each the shared rule, as upstream's substitution folds what it closes:
//!
//! 1. a selecting bound recorded, before the replacement
//!    ([`record_selecting_bounds`]);
//! 2. each initializer witness call the binding closes made its type's
//!    construction ([`construct_initializers`]);
//! 3. each destroy through `Deinitable`'s witness at a closed type given
//!    its index constant ([`fold_destroy_witness`]): the call itself
//!    stands for the unnamed destroy, which the splice's lifecycle naming
//!    lowers;
//! 4. the closed parameter constants folded and a decided `comptime if`'s
//!    dead arm purged;
//! 5. each witness lookup the binding closes folded ([`fold_witnesses`]):
//!    a witness call through a bound becomes the member's method call, an
//!    operator its dunder call, a call on an inflated function type its
//!    callee's call;
//! 6. the bounds the substituted receivers spell forgotten and a generic
//!    callee's binders adopted ([`settle_contracts`]).
//!
//! Steps 2 and 3 name what they make after the registers MIR counts past
//! the generator's, constructions first, and the instance's count grows
//! by them ([`Instanced::Bound`]).

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::VecAttr;
use pliron::context::{Context, Ptr};
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::Const;
use mojito_ir::instantiation::{
    Instantiation, closed_comptime_condition, fold_closed_value, parameter_constant,
};
use mojito_types::types::is_symbolic;

use crate::attr_type_replacer::replace_regions;
use crate::attr_type_walker::constant_keys;
use crate::export::mir_ordered_ops;
use crate::fold::FoldAdaptor;
use crate::hlcf::ops::{ATTR_KEY_CONDS, ComptimeIfOp, UnreachableOp, new_op};
use crate::import::repick_pointer_conversion;
use crate::kgen::comptime::ATTR_KEY_MESSAGE;
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{
    ATTR_KEY_INLINE_COUNT, Constant, ParamConstantOp, constant_of, export_const, export_constant,
    import_const, import_constant, replace_constant,
};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::mojito::memory::PointerConvertOp;
use crate::rewriter::{PatternRewriter, nested_ops, region_blocks};
use crate::transforms::callees::Callees;
use crate::transforms::initializers::construct_initializers;
use crate::transforms::lifecycle_calls::{destroy_witness, fold_destroy_witness};
use crate::transforms::trivial_types::TrivialTypes;
use crate::transforms::witness_folds::{fold_witnesses, record_selecting_bounds, settle_contracts};
use crate::types::{ExportContext, export_type};

/// What [`instance`] made of a generator at a call.
pub enum Instanced {
    /// The instance, a detached clone of the generator the caller erases
    /// once spliced, beside its declaration, the clone's mapping of the
    /// generator's values to the instance's, and MIR's count of its
    /// registers, past those its folds name.
    Bound {
        op: Ptr<Operation>,
        declaration: Box<FunctionDeclaration>,
        mapping: IrMapping,
        registers: u32,
    },
    /// The binding keeps the call: a site the substitution cannot close,
    /// or a closed type no construction builds.
    Kept,
}

/// The instance of the generator `callee` at `instantiation`
/// ([the module docs](self)).
///
/// MIR counts `registers` registers of `callee`, which is declared
/// `declaration`.
///
/// # Errors
///
/// A type, expression, or body that does not export or import, and an
/// attribute of a kind the replacer does not list.
pub fn instance(
    ctx: &mut Context,
    (callee, registers): (Ptr<Operation>, u32),
    (instantiation, declaration): (&Instantiation<'_>, &FunctionDeclaration),
    declarations: &Declarations,
) -> Result<Instanced> {
    let Some(instance_declaration) = instantiation.declaration(declaration) else {
        return Ok(Instanced::Kept);
    };
    let mut mapping = IrMapping::new();
    let op = clone_operation(
        callee,
        ctx,
        &mut IRRewriter::<DummyListener>::default(),
        &mut mapping,
    );
    match bind(ctx, (op, registers), instantiation, declarations) {
        Ok(Some(registers)) => Ok(Instanced::Bound {
            op,
            declaration: Box::new(instance_declaration),
            mapping,
            registers,
        }),
        Ok(None) => {
            Operation::erase(op, ctx);
            Ok(Instanced::Kept)
        }
        Err(error) => {
            Operation::erase(op, ctx);
            Err(error)
        }
    }
}

/// Bind the clone `op`, whose registers MIR counts `registers`, in the
/// order [the module docs](self) list; the count past the registers its
/// folds name, or `None` when the binding keeps the call.
fn bind(
    ctx: &mut Context,
    (op, registers): (Ptr<Operation>, u32),
    instantiation: &Instantiation<'_>,
    declarations: &Declarations,
) -> Result<Option<u32>> {
    let params = ExportContext::default();
    record_selecting_bounds(ctx, op, &params, declarations)?;
    if replace_regions(ctx, op, &params, instantiation)?.is_some() {
        return Ok(None);
    }
    // A conversion whose types closed to a reference and its own pointer
    // is the op the import picks for them.
    let conversions: Vec<Ptr<Operation>> = nested_ops(ctx, op)
        .into_iter()
        .filter(|inner| Operation::is_op::<PointerConvertOp>(*inner, ctx))
        .collect();
    for conversion in conversions {
        repick_pointer_conversion(ctx, conversion);
    }
    let mut next = registers;
    if !construct_initializers(ctx, op, &params, declarations, &mut next)? {
        return Ok(None);
    }
    fold_destroy_witnesses(ctx, op, &params, &mut next)?;
    for block in region_blocks(ctx, op) {
        fold_parameter_constants(ctx, block, &params)?;
    }
    fold_witnesses(ctx, op, &params, declarations)?;
    settle_contracts(ctx, op, &params, declarations)?;
    Ok(Some(next))
}

/// Fold the parameter constants the substitution closed in `block` and its
/// ops' regions, each `comptime if` whose one condition closed purged first.
fn fold_parameter_constants(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    params: &ExportContext,
) -> Result<()> {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    for op in ops {
        if let Some(comptime_if) = Operation::get_op::<ComptimeIfOp>(op, ctx) {
            purge_closed_arm(ctx, comptime_if, params)?;
        }
        for region in region_blocks(ctx, op) {
            fold_parameter_constants(ctx, region, params)?;
        }
        if op.deref(ctx).num_regions() == 0 {
            fold_constants(ctx, op, params)?;
        }
    }
    Ok(())
}

/// Fold each closed constant of `op`: a `kgen.param_constant`'s value into
/// the constant its result reads it as, and a closed intrinsic name,
/// side-effect flag, ordering, scope, or fast-math flag into its value.
fn fold_constants(ctx: &Context, op: Ptr<Operation>, params: &ExportContext) -> Result<()> {
    let is_constant = Operation::is_op::<ParamConstantOp>(op, ctx);
    for (value_key, form_key) in constant_keys() {
        // An index, an inline count, and a message stay as the
        // substitution left them, and only a constant op's value folds.
        let unfolded = [&ATTR_KEY_INDEX, &ATTR_KEY_INLINE_COUNT, &ATTR_KEY_MESSAGE];
        if unfolded.contains(&value_key) || (*value_key == ATTR_KEY_VALUE && !is_constant) {
            continue;
        }
        let Some(constant) = constant_of(ctx, op, value_key, form_key) else {
            continue;
        };
        let k = export_constant(ctx, params, &constant)?;
        let mut folded = k.clone();
        let ty = if is_constant {
            let result = op.deref(ctx).get_result(0);
            if let Const::Param(expr) = &folded
                && expr.as_constant().is_some()
            {
                let ty = export_type(ctx, params, result.get_type(ctx))?;
                folded = parameter_constant(expr, Some(&ty));
            }
            result.get_type(ctx)
        } else {
            fold_closed_value(&mut folded);
            constant.value.ty(ctx)
        };
        if folded != k {
            let constant: Constant = import_constant(ctx, &folded, ty)?;
            replace_constant(ctx, op, value_key, form_key, constant);
        }
    }
    Ok(())
}

/// Close the one condition of `comptime_if` the substitution decided, and
/// make its dead arm one block holding `hlcf.unreachable`.
fn purge_closed_arm(
    ctx: &mut Context,
    comptime_if: ComptimeIfOp,
    params: &ExportContext,
) -> Result<()> {
    let Some(conds) = comptime_if.conds(ctx) else {
        return Ok(());
    };
    let mut values = conds
        .iter()
        .map(|cond| export_const(ctx, params, cond))
        .collect::<Result<Vec<Const>>>()?;
    let Some(closed) = closed_comptime_condition(&mut values) else {
        return Ok(());
    };
    let op = comptime_if.get_operation();
    let conds = values
        .iter()
        .map(|value| import_const(ctx, value).map(Into::into))
        .collect::<Result<Vec<pliron::attribute::AttrObj>>>()?;
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_CONDS.clone(), VecAttr::new(conds));
    let dead = usize::from(closed);
    let region = op.deref(ctx).get_region(dead);
    let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
    for block in blocks {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        for inner in ops.into_iter().rev() {
            Operation::erase(inner, ctx);
        }
        if block != region.deref(ctx).iter(ctx).next().unwrap_or(block) {
            BasicBlock::erase(block, ctx);
        }
    }
    let entry = region.deref(ctx).iter(ctx).next();
    if let Some(entry) = entry {
        let unreachable: UnreachableOp = new_op(ctx, Vec::new(), Vec::new(), 0);
        unreachable.get_operation().insert_at_back(entry, ctx);
    }
    Ok(())
}

/// Mint the index constant of each destroy through `Deinitable`'s witness
/// at a closed type the instance `op` holds, in MIR's order, named from
/// `next` on, the call standing for the unnamed destroy of its element
/// ([`fold_destroy_witness`]).
fn fold_destroy_witnesses(
    ctx: &mut Context,
    op: Ptr<Operation>,
    params: &ExportContext,
    next: &mut u32,
) -> Result<()> {
    let mut calls = Vec::new();
    for call in mir_ordered_ops(ctx, op)
        .into_iter()
        .filter_map(|inner| destroy_witness(ctx, inner))
    {
        let Some(witness) = call.callee(ctx) else {
            continue;
        };
        if !is_symbolic(&export_type(ctx, params, witness.type_value)?) {
            calls.push(call);
        }
    }
    if calls.is_empty() {
        return Ok(());
    }
    let types = TrivialTypes::new(Declarations::default());
    let callees = Callees::default();
    let constants = |_: &Context, _: Value| None;
    let mut rewriter =
        PatternRewriter::numbered_from(FoldAdaptor::new(&types, &callees, &constants), Some(*next));
    for call in calls {
        fold_destroy_witness(ctx, &mut rewriter, call)?;
    }
    *next = rewriter.next_register().unwrap_or(*next);
    Ok(())
}
