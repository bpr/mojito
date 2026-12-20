//! `lower-lit`'s type phase over a module keeping its bodies' slots:
//! upstream's `LITLowerer::lowerLITTypes`, MIR's
//! [`mojito_mir::mir::lower_lit_types`], which is its oracle.
//!
//! Upstream's type phase runs after the op phase
//! ([`crate::transforms::lower_lit_ops`]) and lowers memory: each
//! `lit.var.decl` becomes a `pop.stack_allocation` in place, and each
//! access of it a `pop.load` or a `pop.store`. Over a module the parametric
//! import made ([`crate::import::import_parametric_program`]) that is, per
//! function, a walk of its ops in MIR's order, as MIR's
//! `lower_parametric_functions_memory` lowers a body:
//!
//! 1. each slot gets its address ([`bind_slots`]): a parameter slot's is a
//!    new entry argument, the caller's address for a parameter bound by
//!    address and, for one bound by value, a `pop.stack_allocation` the
//!    entry stores the argument into; any other slot's is an allocation,
//!    placed at its `mojito.var_declare` when every use follows it, at the
//!    head of the `comptime for` body or `comptime if` arm holding every
//!    use, else at the entry, where a slot the body names nowhere gets none;
//! 2. each `var.store` is a `pop.store`, after the start of the slot's
//!    lifetime, and each `var.use` a `pop.load`, the address retyped for a
//!    borrow held as a reference or a by-address parameter typed as a
//!    reference to its value, or, for a symbolic type or one naming its
//!    constructor, a `mojito.value_copy` or `mojito.value_move` of the
//!    value loaded, a move then ending the slot's lifetime; each access of
//!    a place a `pop.load` or `pop.store` of its address, its steps from
//!    the slot's address, or from the address a slot it is reached through
//!    holds, a chain of GEPs, offsets, variant bitcasts, and rebinds
//!    (`places`), a move of a whole slot ending its lifetime;
//! 3. each `mojito.ref_make` is its place's address retyped as the
//!    reference, a whole slot holding an address re-borrowing that address,
//!    and each access through a reference or an address a `pop.load` or
//!    `pop.store` of it; a reference binding bound to a made reference
//!    records its place, whose prefix a place reached through the binding
//!    then starts past;
//! 4. each `mojito.destroy` of a slot or a place is nothing, the drop of
//!    the value loaded, or the `mojito.pointer_destroy` of its storage,
//!    naming the destructor it names, then, for a whole slot, the end of
//!    its lifetime;
//! 5. each raise edge writing a slot starts its lifetime and writes its
//!    address, which each `try` handler and the body name as their error
//!    slot, and each call consuming a whole slot as its `deinit` receiver
//!    ends its lifetime after it; each call's captured-owner accesses are
//!    cleared;
//! 6. the generator then takes its new entry arguments, keeps no slots,
//!    its spans name no variable, and each `kgen.call` passes the result
//!    slot its callee takes.
//!
//! After the walk, the storage destroys it wrote are lowered as the op
//! phase lowers a `lit.load.consume`, and every function's copies and
//! moves naming their constructor are its calls, each that runs no code
//! the value itself
//! ([`crate::transforms::spliced_lifecycles::forward_trivial_copies_and_moves`]).
//!
//! Each value made is named after a fresh register in MIR's minting
//! order, each load or store reading through an address typed as its
//! value after everything else its op made, so the module exports to the
//! MIR phase's text. An access MIR's phase cannot address is refused with
//! MIR's words.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{
    IsTerminatorInterface, OneResultInterface, SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::input_err_noloc;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::{Op, op_cast, op_impls};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_mir::mir::{
    Const, MirDeclarations, MirPlace, ParameterBinding, addressed_operand, entry_parameter_ty,
    parameter_bindings_of, passes_receiver, place_holds_reference,
};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, is_symbolic, lit_lowered_type};

use crate::export::{chain_place, mir_ordered_ops, value_register};
use crate::fold::FoldAdaptor;
use crate::hlcf::ops::{ComptimeForOp, ComptimeIfOp};
use crate::import::pointer_conversion;
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface,
};
use crate::kgen::constant::{ParamConstantOp, import_constant};
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature, function_type};
use crate::kgen::pog::OptionalNumber;
use crate::lit::ops::TryOp;
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp, VarDeclOp};
use crate::location::{uniqued, uniqued_copy, without_origin};
use crate::mojito::call::{
    ATTR_KEY_MOJITO_CAPTURES, CallMethodOp, OptionalConvention, captures, name_of,
};
use crate::mojito::lifecycle::{
    DestroyOp, DropRegOp, PointerDestroyOp, ValueCopyOp, ValueMoveOp, destructor, lowered_generator,
};
use crate::mojito::memory::{PointerConvertOp, passes_address_at};
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, PayloadVar, PlaceAttr, RefMakeOp, SlotsAttr, VarDeclareOp, VarUseAttr,
    carried_place, is_place_step,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_TRY_ERROR_SLOTS, BodyAttr, PayloadErrorSlot,
    TryErrorSlotsAttr,
};
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::rewriter::{
    PatternRewriter, arguments, named_register_bound, nested_ops, operands, remove_arguments,
};
use crate::transforms::callees::{Callees, declared_signature};
use crate::transforms::lower_lit_ops::{erase_dead_steps, lower_consumes};
use crate::transforms::spliced_lifecycles::{forward_trivial_copies_and_moves, pass_result_slots};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::import_type;

mod places;

/// How a call binds each parameter of each function, by its symbol.
pub type Bindings = HashMap<String, Vec<ParameterBinding>>;

/// The type phase over each body of `module`, whose declarations are
/// `declarations`. Returns the symbol of each function it changed, in the
/// module's order.
///
/// # Errors
///
/// An access MIR's phase cannot address, or a type that does not import
/// or export.
pub fn lower_lit_types(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &MirDeclarations,
) -> Result<Vec<String>> {
    let types = TrivialTypes::new(declarations.clone());
    let callees = Callees::default();
    let functions = module_functions(ctx, module);
    let bindings = function_bindings(ctx, &functions, &types)?;
    let mut changed = Vec::new();
    for function in functions {
        if lower_function_types(ctx, function, (&types, &callees), &bindings, &mut None)? {
            changed.push(Signature::of(ctx, function)?.symbol);
        }
    }
    Ok(changed)
}

/// The type phase over the one function op `function`, whose callees bind
/// their parameters as `bindings` records: whether it changed.
///
/// The values it makes are named from `next` on, or past the function's
/// last named value when `next` is `None` (from the first register for a
/// slot-keeping body naming none), and it leaves `next` past the last, so
/// the op phase's rewriter hands its numbering on.
///
/// # Errors
///
/// As [`lower_lit_types`].
pub fn lower_function_types(
    ctx: &mut Context,
    function: Ptr<Operation>,
    (types, callees): (&TrivialTypes, &Callees),
    bindings: &Bindings,
    next: &mut Option<u32>,
) -> Result<bool> {
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    // A body keeping its slots names its values, as the parametric import
    // names them, even when it has none yet.
    let first = match *next {
        None if keeps_slots(ctx, function) => {
            Some(named_register_bound(ctx, function).unwrap_or(0))
        }
        first => first,
    };
    let mut rewriter = match first {
        None => PatternRewriter::new(ctx, function, adaptor),
        Some(_) => PatternRewriter::numbered_from(adaptor, first),
    };
    let lowered = if lowers_memory(ctx, function) {
        lower_memory(ctx, &mut rewriter, function, types, bindings)?;
        lower_consumes(ctx, &mut rewriter, function, types, true)?;
        true
    } else {
        false
    };
    let forwarded =
        forward_trivial_copies_and_moves(ctx, &mut rewriter, function, types.declarations())?;
    *next = rewriter.next_register();
    Ok(lowered || forwarded)
}

/// How each of `functions` binds its parameters, by its symbol, read
/// before any is lowered, as MIR's `function_bindings` reads them.
///
/// A slot-keeping generator's parameter slots are typed by the referents
/// of its entry arguments, a lowered one's by what its entry arguments
/// hold ([`entry_parameter_ty`]).
///
/// # Errors
///
/// A function op without its signature, or a type that does not export.
pub fn function_bindings(
    ctx: &Context,
    functions: &[Ptr<Operation>],
    types: &TrivialTypes,
) -> Result<Bindings> {
    let declarations = types.declarations();
    let mut bindings = Bindings::new();
    for &function in functions {
        let symbol = Signature::of(ctx, function)?.symbol;
        let Some(block) = entry_block(ctx, function) else {
            continue;
        };
        let slots = keeps_slots(ctx, function);
        let entry_tys = arguments(ctx, block)
            .into_iter()
            .map(|argument| {
                let ty = types.export(ctx, argument.get_type(ctx))?;
                Ok(match ty.kind() {
                    TyKind::Ref(reference) if slots => Some(reference.referent.clone()),
                    _ => Some(entry_parameter_ty(&ty).clone()),
                })
            })
            .collect::<Result<Vec<Option<Ty>>>>()?;
        let signature = declarations.signature(&symbol);
        let params: Vec<Option<Ty>> = (0..entry_tys.len())
            .map(|slot| signature.param_ty_with(slot, |slot| entry_tys[slot].clone()))
            .collect();
        bindings.insert(
            symbol,
            parameter_bindings_of(signature, &params, declarations),
        );
    }
    Ok(bindings)
}

/// The function ops of `module`, in its order.
pub fn module_functions(ctx: &Context, module: ModuleOp) -> Vec<Ptr<Operation>> {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| {
            Operation::is_op::<GeneratorOp>(*op, ctx) || Operation::is_op::<FuncOp>(*op, ctx)
        })
        .collect()
}

/// Whether the memory walk lowers `function`: a generator keeping its
/// slots, or one in both forms at once, keeping none and binding nothing,
/// which MIR lowers too ([`lowered_generator`]).
fn lowers_memory(ctx: &Context, function: Ptr<Operation>) -> bool {
    Operation::is_op::<GeneratorOp>(function, ctx)
        && (keeps_slots(ctx, function) || !lowered_generator(ctx, function))
}

/// Whether `function` keeps its slots: it carries `mojito.slots`.
fn keeps_slots(ctx: &Context, function: Ptr<Operation>) -> bool {
    function
        .deref(ctx)
        .attributes
        .0
        .contains_key(&ATTR_KEY_MOJITO_SLOTS)
}

/// The entry block of the function op `function`.
fn entry_block(ctx: &Context, function: Ptr<Operation>) -> Option<Ptr<BasicBlock>> {
    Operation::get_op::<GeneratorOp>(function, ctx)
        .map(|generator| generator.body(ctx))
        .or_else(|| Operation::get_op::<FuncOp>(function, ctx).map(|func| func.body(ctx)))
}

/// One slot of a body ([`bind_slots`]).
struct Slot {
    /// The slot's reference: its entry argument or its `lit.var.decl`.
    value: Value,
    /// Its source name, `$…` for a compiler temporary.
    name: String,
    /// The type of the storage it addresses, and its handle.
    storage: (Ty, TypeHandle),
    /// Whether it is a parameter slot.
    param: bool,
    /// The value holding its address; `None` for a slot the body names
    /// nowhere.
    address: Option<Value>,
    /// The allocation defining `address`, unlinked until it is placed;
    /// `None` for a parameter bound by address.
    allocation: Option<Ptr<Operation>>,
    /// Whether its storage is an allocation of the body, which marks the
    /// lifetimes of the values it holds.
    marked: bool,
    /// What it holds: a value, or an address by declaration.
    holds: Holds,
    /// Whether it is a parameter bound by address typed as a reference to
    /// the value it binds, whose storage is that value's (MIR's
    /// `aliases_reference`).
    aliases: bool,
}

impl Slot {
    /// Whether it binds a reference: a `ref` parameter or local (MIR's
    /// `binds_reference`).
    fn binds_reference(&self) -> bool {
        self.holds == Holds::Reference
    }

    /// Whether it holds an address by declaration (MIR's `binds_address`).
    fn binds_address(&self) -> bool {
        self.holds != Holds::Value
    }

    /// The type of the storage its address addresses, and its handle: the
    /// referent of a by-address parameter typed as a reference to it, else
    /// its own (MIR's `storage_ty`).
    fn storage_ty(&self, ctx: &Context) -> Result<(Ty, TypeHandle)> {
        match self.storage.0.kind() {
            TyKind::Ref(reference) if self.aliases => {
                let referent = reference.referent.clone();
                let handle = import_type(ctx, &referent)?;
                Ok((referent, handle))
            }
            _ => Ok(self.storage.clone()),
        }
    }
}

/// What a slot holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// The value it declares.
    Value,
    /// A reference it binds: it is a `ref` parameter or local.
    Reference,
    /// The address of the value it declares: it is a parameter slot typed
    /// as a reference to that value.
    Address,
}

/// A region a slot may be allocated at the start of: a `comptime for`
/// body (region 0) or a `comptime if` arm.
type Scope = (Ptr<Operation>, usize);

/// Where a body's slots are allocated, MIR's `declared_here`.
#[derive(Default)]
struct Placement {
    /// Whether each slot is allocated at its declaration: it is no
    /// parameter, it is declared once, and every other use of it follows
    /// that declaration in its block, in that block's later ops or their
    /// regions.
    declared: Vec<bool>,
    /// The slots the body names.
    named: HashSet<usize>,
    /// The slots allocated at the start of a scope: each undeclared one all
    /// of whose uses that scope holds, by the innermost one.
    looped: HashMap<Scope, Vec<usize>>,
}

/// The memory walk over `function`, a generator, as MIR's `lower_function`
/// lowers a parametric body.
fn lower_memory(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    bindings: &Bindings,
) -> Result<()> {
    let declarations = types.declarations();
    let symbol = Signature::of(ctx, function)?.symbol;
    let Some(block) = entry_block(ctx, function) else {
        return Ok(());
    };
    let own = bindings.get(&symbol).cloned().unwrap_or_default();
    let mut slots = collect_slots(ctx, function, block, types)?;
    let signature = declarations.signature(&symbol);
    for (var, slot) in slots.iter_mut().enumerate().filter(|(_, slot)| slot.param) {
        let storage = slot.storage.0.clone();
        if slot.holds == Holds::Value
            && signature
                .param_ty_with(var, |_| Some(storage.clone()))
                .is_some_and(|value| addressed_operand(&storage, &value).is_some())
        {
            slot.holds = Holds::Address;
        }
        slot.aliases = own.get(var) == Some(&ParameterBinding::Address)
            && matches!(storage.kind(), TyKind::Ref(_));
    }
    let error_slot = body_error_slot(ctx, function);
    let placement = place_slots(ctx, function, &slots, error_slot);
    let old_arguments = arguments(ctx, block);
    bind_slots(
        ctx,
        rewriter,
        block,
        &mut slots,
        (&placement, &own, error_slot),
    )?;
    let mut walk = Walk {
        rewriter,
        types,
        declarations,
        symbol: &symbol,
        slots: &slots,
        by_value: slots
            .iter()
            .enumerate()
            .map(|(var, slot)| (slot.value, var))
            .collect(),
        placement: &placement,
        own: &own,
        made: HashMap::new(),
        bound: HashMap::new(),
        ends: HashMap::new(),
    };
    walk.ends = walk.consumed_receivers(ctx, function)?;
    let ordered: Vec<Ptr<Operation>> = mir_ordered_ops(ctx, function)
        .into_iter()
        .filter(|op| !is_place_step(ctx, *op))
        .collect();
    for op in ordered {
        walk.lower(ctx, op)?;
    }
    if let Some(var) = error_slot {
        let address = walk.address(ctx, function, var)?;
        set_body_error_slot(
            ctx,
            function,
            PayloadErrorSlot::Some(value_register(ctx, address)?),
        );
    }
    place_scope_allocations(ctx, rewriter, function, &slots, &placement);
    place_prologue(ctx, rewriter, function, block, &slots, &placement);
    retire_slots(ctx, function, block, &slots, &old_arguments)?;
    clear_origins(ctx, function);
    pass_result_slots(ctx, rewriter, function)?;
    Ok(())
}

/// The slots of `function`, in slot order: its entry block's arguments
/// when it keeps its slots, then its `lit.var.decl`s.
fn collect_slots(
    ctx: &Context,
    function: Ptr<Operation>,
    block: Ptr<BasicBlock>,
    types: &TrivialTypes,
) -> Result<Vec<Slot>> {
    let storage = |value: Value| -> Result<(Ty, TypeHandle)> {
        let ty = types.export(ctx, value.get_type(ctx))?;
        let TyKind::Ref(reference) = ty.kind() else {
            return input_err_noloc!("a slot is a `!lit.ref`, not `{ty}`");
        };
        let referent = reference.referent.clone();
        Ok((referent.clone(), import_type(ctx, &referent)?))
    };
    let slot = |value: Value, var: PayloadVar, param: bool| -> Result<Slot> {
        Ok(Slot {
            value,
            name: var.name,
            storage: storage(value)?,
            param,
            address: None,
            allocation: None,
            marked: false,
            holds: if var.ref_binding {
                Holds::Reference
            } else {
                Holds::Value
            },
            aliases: false,
        })
    };
    let params = function
        .deref(ctx)
        .attributes
        .get::<SlotsAttr>(&ATTR_KEY_MOJITO_SLOTS)
        .map_or_else(Vec::new, |slots| slots.0.clone());
    let mut slots = Vec::new();
    for (var, argument) in params.into_iter().zip(arguments(ctx, block)) {
        slots.push(slot(argument, var, true)?);
    }
    for op in block.deref(ctx).iter(ctx).collect::<Vec<_>>() {
        let Some(decl) = Operation::get_op::<VarDeclOp>(op, ctx) else {
            continue;
        };
        let Some(var) = decl.var(ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "a `lit.var_decl` carries its `mojito.var`"
            );
        };
        slots.push(slot(decl.get_result(ctx), var.0, false)?);
    }
    Ok(slots)
}

/// Where each slot of `function` is allocated, as MIR's `declared_here`
/// counts its uses ([`slot_uses`]), the body's own error slot,
/// `error_slot`, once more, enclosed by no scope.
fn place_slots(
    ctx: &Context,
    function: Ptr<Operation>,
    slots: &[Slot],
    error_slot: Option<usize>,
) -> Placement {
    let var_of: HashMap<Value, usize> = slots
        .iter()
        .enumerate()
        .map(|(var, slot)| (slot.value, var))
        .collect();
    let uses = |op: Ptr<Operation>| slot_uses(ctx, op, &var_of);
    let mut total: HashMap<usize, usize> = HashMap::new();
    let mut enclosing: HashMap<usize, Vec<Scope>> = HashMap::new();
    let mut declares: HashMap<usize, Vec<Ptr<Operation>>> = HashMap::new();
    for op in mir_ordered_ops(ctx, function) {
        let used = uses(op);
        if used.is_empty() {
            continue;
        }
        let scopes = scopes_of(ctx, function, op);
        for var in used {
            *total.entry(var).or_default() += 1;
            match enclosing.get_mut(&var) {
                Some(common) => {
                    let kept = common
                        .iter()
                        .zip(&scopes)
                        .take_while(|(a, b)| a == b)
                        .count();
                    common.truncate(kept);
                }
                None => {
                    enclosing.insert(var, scopes.clone());
                }
            }
            if Operation::is_op::<VarDeclareOp>(op, ctx) {
                declares.entry(var).or_default().push(op);
            }
        }
    }
    if let Some(var) = error_slot {
        *total.entry(var).or_default() += 1;
        enclosing.insert(var, Vec::new());
    }
    let params = slots.iter().filter(|slot| slot.param).count();
    let mut declared = vec![false; slots.len()];
    for (&var, at) in &declares {
        let [declaration] = at[..] else {
            continue;
        };
        let mut after = 0;
        let mut next = declaration.deref(ctx).get_next();
        while let Some(op) = next {
            after += uses(op).iter().filter(|used| **used == var).count();
            after += nested_ops(ctx, op)
                .into_iter()
                .filter(|inner| *inner != op)
                .map(|inner| uses(inner).iter().filter(|used| **used == var).count())
                .sum::<usize>();
            next = op.deref(ctx).get_next();
        }
        if var >= params && total.get(&var) == Some(&(after + 1)) {
            declared[var] = true;
        }
    }
    let mut looped: HashMap<Scope, Vec<usize>> = HashMap::new();
    for (var, scopes) in &enclosing {
        if let Some(&innermost) = scopes.last()
            && *var >= params
            && !declared[*var]
        {
            looped.entry(innermost).or_default().push(*var);
        }
    }
    for vars in looped.values_mut() {
        vars.sort_unstable();
    }
    Placement {
        declared,
        named: total.into_keys().collect(),
        looped,
    }
}

/// The slots `op` uses, as MIR's census counts an instruction's
/// (`instruction_slots`, then its raise edge's and handlers' error slots
/// again): one per operand naming a slot, the slot a place is reached
/// through, the error slot a raise edge writes once more, and each
/// variable error slot of a `try`'s handlers twice.
fn slot_uses(ctx: &Context, op: Ptr<Operation>, var_of: &HashMap<Value, usize>) -> Vec<usize> {
    let mut used: Vec<usize> = operands(ctx, op)
        .iter()
        .filter_map(|operand| var_of.get(operand).copied())
        .collect();
    if let Some(PlaceAttr {
        through: OptionalNumber::Some(through),
        ..
    }) = carried_place(ctx, op)
    {
        used.push(through as usize);
    }
    if let Some(var) = raised_slot(ctx, op).and_then(|(slot, _)| var_of.get(&slot)) {
        used.push(*var);
    }
    for var in handler_slots(ctx, op) {
        used.extend([var, var]);
    }
    used
}

/// The error slot the raise edge of `op` writes, beside its operand
/// index; `None` for an op that raises nothing.
fn raised_slot(ctx: &Context, op: Ptr<Operation>) -> Option<(Value, usize)> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    let operands = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?.call_operands(ctx)?;
    let index = usize::from(operands.leading.is_some()) + operands.arguments.len();
    operands.error_slot.map(|slot| (slot, index))
}

/// The variable error slots of the handlers of `op`, when it is a `try`.
fn handler_slots(ctx: &Context, op: Ptr<Operation>) -> Vec<usize> {
    try_error_slots(ctx, op)
        .into_iter()
        .filter_map(|slot| match slot {
            PayloadErrorSlot::Var(var) => Some(var as usize),
            _ => None,
        })
        .collect()
}

/// The error slots of the handlers of `op`, when it is a `try`.
fn try_error_slots(ctx: &Context, op: Ptr<Operation>) -> Vec<PayloadErrorSlot> {
    if !Operation::is_op::<TryOp>(op, ctx) {
        return Vec::new();
    }
    op.deref(ctx)
        .attributes
        .get::<TryErrorSlotsAttr>(&ATTR_KEY_MOJITO_TRY_ERROR_SLOTS)
        .map_or_else(Vec::new, |slots| slots.0.clone())
}

/// The body's own error slot, when `function`'s `mojito.body` names a
/// variable one.
fn body_error_slot(ctx: &Context, function: Ptr<Operation>) -> Option<usize> {
    match function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map(|body| body.error_slot)
    {
        Some(PayloadErrorSlot::Var(var)) => Some(var as usize),
        _ => None,
    }
}

/// Make `slot` the error slot `function`'s `mojito.body` names.
fn set_body_error_slot(ctx: &Context, function: Ptr<Operation>, slot: PayloadErrorSlot) {
    let body = function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned();
    if let Some(body) = body {
        function.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_BODY.clone(),
            BodyAttr {
                error_slot: slot,
                ..body
            },
        );
    }
}

/// The scopes enclosing `op` in `function`, outermost first: each
/// `comptime for` body and `comptime if` arm it sits in.
fn scopes_of(ctx: &Context, function: Ptr<Operation>, op: Ptr<Operation>) -> Vec<Scope> {
    let mut scopes = Vec::new();
    let mut at = op;
    loop {
        let Some(region) = at
            .deref(ctx)
            .get_parent_block()
            .and_then(|block| block.deref(ctx).get_parent_region())
        else {
            break;
        };
        let parent = region.deref(ctx).get_parent_op();
        if parent == function {
            break;
        }
        let index = parent
            .deref(ctx)
            .regions()
            .position(|other| other == region)
            .unwrap_or(0);
        let looping = Operation::is_op::<ComptimeForOp>(parent, ctx);
        if (looping && index == 0) || Operation::is_op::<ComptimeIfOp>(parent, ctx) {
            scopes.push((parent, index));
        }
        at = parent;
    }
    scopes.reverse();
    scopes
}

/// Give each slot its address, as MIR's `bind_slots` does, naming what it
/// makes in slot order: a parameter's new entry argument, appended to
/// `block`, then for one bound by value the allocation it is stored into;
/// any other slot's allocation, unless the body names it nowhere. Every
/// allocation but the body's own error slot's, `error_slot`, upstream's
/// `ByRefError` argument, marks the lifetimes of the values it holds.
fn bind_slots(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    block: Ptr<BasicBlock>,
    slots: &mut [Slot],
    (placement, own, error_slot): (&Placement, &[ParameterBinding], Option<usize>),
) -> Result<()> {
    for (var, slot) in slots.iter_mut().enumerate() {
        let pointer = import_type(ctx, &kgen_pointer(slot.storage_ty(ctx)?.0))?;
        if slot.param {
            let binding = own.get(var).copied().unwrap_or(ParameterBinding::Value);
            let addresses = matches!(binding, ParameterBinding::Address | ParameterBinding::Out);
            let entry_ty = if addresses { pointer } else { slot.storage.1 };
            let position = block.deref(ctx).get_num_arguments();
            BasicBlock::insert_argument(block, ctx, position, entry_ty);
            let entry = block.deref(ctx).get_argument(position);
            rewriter.adopt_argument(ctx, entry);
            if addresses {
                slot.address = Some(entry);
                continue;
            }
            slot.marked = true;
        } else if !placement.named.contains(&var) {
            continue;
        } else {
            slot.marked = error_slot != Some(var);
        }
        let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
        let address = allocation.deref(ctx).get_result(0);
        rewriter.name_fresh(ctx, address);
        slot.address = Some(address);
        slot.allocation = Some(allocation);
    }
    Ok(())
}

/// The walk lowering each op of a body's in MIR's order.
struct Walk<'w, 'a> {
    rewriter: &'w mut PatternRewriter<'a>,
    types: &'w TrivialTypes,
    declarations: &'w MirDeclarations,
    /// The body's symbol.
    symbol: &'w str,
    slots: &'w [Slot],
    by_value: HashMap<Value, usize>,
    placement: &'w Placement,
    /// How a call binds each of the body's parameters.
    own: &'w [ParameterBinding],
    /// The place each `mojito.ref_make` made, by the address standing for
    /// its reference, and the type it designates.
    made: HashMap<Value, (MirPlace, Ty)>,
    /// The place each reference binding binds, by its slot, when it binds
    /// a made reference.
    bound: HashMap<usize, (MirPlace, Ty)>,
    /// The slot each call consuming a whole slot as its `deinit` receiver
    /// ends ([`Self::consumed_receivers`]).
    ends: HashMap<Ptr<Operation>, usize>,
}

impl Walk<'_, '_> {
    /// Lower `op`, when it uses a slot or records captured-owner accesses:
    /// an access or a destroy becomes the ops MIR's lowering writes, each
    /// load or store of them reading through an address typed as its value
    /// ([`Self::typed_accesses`]), and the steps of its place go with it.
    fn lower(&mut self, ctx: &mut Context, op: Ptr<Operation>) -> Result<()> {
        if Operation::is_op::<VarDeclareOp>(op, ctx) {
            let var = self.slot_operand(ctx, op, 0)?;
            if self.placement.declared.get(var).copied().unwrap_or(false)
                && let Some(allocation) = self.slots[var].allocation
            {
                let own = self.rewriter.own_location(ctx, op);
                self.locate_allocation(ctx, var, allocation, &own);
                allocation.insert_before(ctx, op);
            }
            Operation::erase(op, ctx);
            return Ok(());
        }
        self.lower_error_slots(ctx, op)?;
        let before = op.deref(ctx).get_prev();
        if !self.lower_access(ctx, op)? {
            clear_captures(ctx, op);
            if let Some(&var) = self.ends.get(&op) {
                self.end_lifetime_after(ctx, op, var)?;
            }
            return Ok(());
        }
        self.typed_accesses(ctx, op, before)?;
        let read = operands(ctx, op);
        Operation::erase(op, ctx);
        erase_dead_steps(ctx, read);
        Ok(())
    }

    /// Put the lowering of `op` before it, when it is an access or a
    /// destroy of a slot or a place, a reference made of a place, or an
    /// access through an address: whether it was one.
    fn lower_access(&mut self, ctx: &mut Context, op: Ptr<Operation>) -> Result<bool> {
        let access = Access::carried(ctx, op);
        if Operation::is_op::<RefMakeOp>(op, ctx) {
            self.lower_ref_make(ctx, op)?;
            return Ok(true);
        }
        if Operation::is_op::<RefStoreOp>(op, ctx)
            && matches!(access[..], [Access::Store(_) | Access::Place(_)])
        {
            let value = op.deref(ctx).get_operand(0);
            let address = if matches!(access[..], [Access::Store(_)]) {
                let var = self.slot_operand(ctx, op, 1)?;
                self.record_binding(var, value);
                let address = self.address(ctx, op, var)?;
                if self.slots[var].marked {
                    let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
                    self.rewriter.locate_at(ctx, op, start);
                    start.insert_before(ctx, op);
                }
                address
            } else {
                let reference = op.deref(ctx).get_operand(1);
                let place = self.mir_place(ctx, op, reference)?;
                self.place_address(ctx, op, reference, &place)?.0
            };
            let store = StoreOp::new(ctx, value, address).get_operation();
            self.rewriter.locate_at(ctx, op, store);
            store.insert_before(ctx, op);
            return Ok(true);
        }
        if let Some(VarUseAttr { mode, constructor }) = var_use(ctx, op) {
            let var = self.slot_operand(ctx, op, 0)?;
            let mode = mode.export();
            let constructor = name_of(&constructor);
            self.lower_use(ctx, op, var, mode, constructor.as_deref())?;
            if mode.moves() {
                self.end_lifetime(ctx, op, var)?;
            }
            return Ok(true);
        }
        if Operation::is_op::<DestroyOp>(op, ctx) {
            let reference = op.deref(ctx).get_operand(0);
            let (address, ty, ended) = match self.by_value.get(&reference).copied() {
                Some(var) if carried_place(ctx, op).is_none() => (
                    self.address(ctx, op, var)?,
                    self.slots[var].storage_ty(ctx)?.0,
                    Some(var),
                ),
                _ => {
                    let place = self.mir_place(ctx, op, reference)?;
                    let (address, ty) = self.place_address(ctx, op, reference, &place)?;
                    (address, ty, whole(&place))
                }
            };
            self.lower_drop(ctx, op, address, &ty, destructor(ctx, op))?;
            if let Some(var) = ended {
                self.end_lifetime(ctx, op, var)?;
            }
            return Ok(true);
        }
        if let [Access::Place(_)] = &access[..] {
            let whole = self.lower_place_load(ctx, op)?;
            if let Some(var) = whole.filter(|_| Operation::is_op::<LoadConsumeOp>(op, ctx)) {
                self.end_lifetime(ctx, op, var)?;
            }
            return Ok(true);
        }
        // An atomic access is MIR's `atomic`, which reads its address as
        // it is.
        let plain = !is_atomic_access(ctx, op);
        let load = Operation::is_op::<RefLoadOp>(op, ctx)
            || (plain && Operation::is_op::<LoadOp>(op, ctx));
        let store = Operation::is_op::<RefStoreOp>(op, ctx)
            || (plain && Operation::is_op::<StoreOp>(op, ctx));
        if access.is_empty() && load {
            let address = op.deref(ctx).get_operand(0);
            let pointer = self.accessible(ctx, op, address)?;
            let result = op.deref(ctx).get_result(0);
            let made = LoadOp::new(ctx, pointer, result.get_type(ctx)).get_operation();
            self.replace(ctx, op, result, made);
            return Ok(true);
        }
        if access.is_empty() && store {
            let value = op.deref(ctx).get_operand(0);
            let address = op.deref(ctx).get_operand(1);
            let pointer = self.accessible(ctx, op, address)?;
            let made = StoreOp::new(ctx, value, pointer).get_operation();
            self.rewriter.locate_at(ctx, op, made);
            made.insert_before(ctx, op);
            return Ok(true);
        }
        Ok(false)
    }

    /// A `mojito.ref_make`, MIR's `ref.make`: its place's address retyped
    /// as the reference, or, for a whole slot holding an address, the
    /// address it holds, which re-borrows. The place made is recorded by
    /// the address standing for the reference.
    fn lower_ref_make(&mut self, ctx: &mut Context, op: Ptr<Operation>) -> Result<()> {
        let reference = op.deref(ctx).get_operand(0);
        let place = self.mir_place(ctx, op, reference)?;
        let (address, ty) = self.place_address(ctx, op, reference, &place)?;
        let (address, designated) = match ty.kind() {
            TyKind::Ref(held) if self.holds_reference(&place) => {
                let referent = held.referent.clone();
                let stored = import_type(ctx, &ty)?;
                let load = LoadOp::new(ctx, address, stored).get_operation();
                (self.define(ctx, op, load), referent)
            }
            _ => (address, ty),
        };
        let result = op.deref(ctx).get_result(0);
        let dest = self.types.export(ctx, result.get_type(ctx))?;
        let made = self.retype(ctx, op, address, result, &dest)?;
        self.made.insert(made, (place, designated));
        Ok(())
    }

    /// Record the place the reference binding `var` binds, when `value`,
    /// stored into it, stands for a made reference (MIR's
    /// `record_binding`).
    fn record_binding(&mut self, var: usize, value: Value) {
        if !self.slots[var].binds_reference() {
            return;
        }
        if let Some(place) = self.made.get(&value).cloned() {
            self.bound.insert(var, place);
        }
    }

    /// Before `op`, a raising call writing an error slot that is a
    /// variable, start the slot's lifetime when it marks one, and have the
    /// call write the slot's address; a `try` names each handler's
    /// variable slot by its address's register.
    fn lower_error_slots(&self, ctx: &mut Context, op: Ptr<Operation>) -> Result<()> {
        let handlers = try_error_slots(ctx, op);
        if handlers
            .iter()
            .any(|slot| matches!(slot, PayloadErrorSlot::Var(_)))
        {
            let slots = handlers
                .into_iter()
                .map(|slot| match slot {
                    PayloadErrorSlot::Var(var) => {
                        let address = self.address(ctx, op, var as usize)?;
                        Ok(PayloadErrorSlot::Some(value_register(ctx, address)?))
                    }
                    other => Ok(other),
                })
                .collect::<Result<Vec<_>>>()?;
            op.deref_mut(ctx).attributes.set(
                ATTR_KEY_MOJITO_TRY_ERROR_SLOTS.clone(),
                TryErrorSlotsAttr(slots),
            );
        }
        let Some((var, index)) = raised_slot(ctx, op)
            .and_then(|(slot, index)| Some((*self.by_value.get(&slot)?, index)))
        else {
            return Ok(());
        };
        let address = self.address(ctx, op, var)?;
        if self.slots[var].marked {
            let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
            self.rewriter.locate_at(ctx, op, start);
            start.insert_before(ctx, op);
        }
        Operation::replace_operand(op, ctx, index, address);
        Ok(())
    }

    /// Each call of `function` that consumes a whole slot as its `deinit`
    /// receiver, MIR's `consumed_receiver`, with that slot: a receiver a
    /// `mojito.ref_make` makes of the slot, passed by address.
    fn consumed_receivers(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
    ) -> Result<HashMap<Ptr<Operation>, usize>> {
        let mut ends = HashMap::new();
        for op in nested_ops(ctx, function) {
            let Some(receiver) = self.deinit_receiver(ctx, op) else {
                continue;
            };
            let Some(make) = receiver
                .defining_op()
                .filter(|make| Operation::is_op::<RefMakeOp>(*make, ctx))
            else {
                continue;
            };
            if !self.passed_by_address(ctx, receiver)? {
                continue;
            }
            let place = self.mir_place(ctx, make, make.deref(ctx).get_operand(0))?;
            if let Some(var) = whole(&place) {
                ends.insert(op, var);
            }
        }
        Ok(ends)
    }

    /// The `deinit` receiver `op` passes, upstream's `DeinitMem` operand:
    /// a `mojito.call_method`'s or `kgen.call_param`'s receiver when its
    /// callee's receiver convention is `deinit`, or the first argument of
    /// a `kgen.call` of a function its declaration says takes a `deinit`
    /// receiver.
    fn deinit_receiver(&self, ctx: &Context, op: Ptr<Operation>) -> Option<Value> {
        let deinit = |convention: &OptionalConvention| {
            matches!(convention.export(), Ok(Some(ArgConvention::Deinit)))
        };
        let receiver = || op.deref(ctx).operands().next();
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            return call
                .gap(ctx)
                .filter(|gap| deinit(&gap.receiver_convention))
                .and_then(|_| receiver());
        }
        if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            return call
                .gap(ctx)
                .filter(|gap| gap.receiver && deinit(&gap.receiver_convention))
                .and_then(|_| receiver());
        }
        let call = Operation::get_op::<CallOp>(op, ctx)?;
        let declaration = self.declarations.function(&call.callee(ctx)?.symbol)?;
        (passes_receiver(declaration)
            && declaration.receiver_convention == Some(ArgConvention::Deinit))
        .then(|| call.arguments(ctx).first().copied())
        .flatten()
    }

    /// Whether the calls reading `value` pass it by address, as MIR's
    /// `addressed_registers_in` reads its register: some call reads it,
    /// and each passes the address of the value its parameter takes.
    fn passed_by_address(&self, ctx: &Context, value: Value) -> Result<bool> {
        let ty = self.types.export(ctx, value.get_type(ctx))?;
        let mut called = false;
        for using in value.uses(ctx) {
            let op = using.user_op();
            let dynamic = Operation::get_op_dyn(op, ctx);
            if op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_none() {
                continue;
            }
            called = true;
            let index = using.find_index(ctx);
            if !passes_address_at(ctx, op, index, &ty, &self.rewriter.adaptor) {
                return Ok(false);
            }
        }
        Ok(called)
    }

    /// Bitcast the address of each `pop.load` and `pop.store` made for
    /// `op`, the ops after `before`, whose value is not of its address's
    /// element type to a pointer to the value's type, which has the same
    /// layout, as MIR's `typed_accesses` reads them: after everything the
    /// lowering of `op` named, each just before its access.
    fn typed_accesses(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        before: Option<Ptr<Operation>>,
    ) -> Result<()> {
        let mut made = Vec::new();
        let mut next = match before {
            Some(before) => before.deref(ctx).get_next(),
            None => op
                .deref(ctx)
                .get_parent_block()
                .and_then(|block| block.deref(ctx).iter(ctx).next()),
        };
        while let Some(at) = next.filter(|at| *at != op) {
            made.push(at);
            next = at.deref(ctx).get_next();
        }
        for access in made {
            let (value, pointer_at) = if Operation::is_op::<LoadOp>(access, ctx) {
                (access.deref(ctx).get_result(0), 0)
            } else if Operation::is_op::<StoreOp>(access, ctx) {
                (access.deref(ctx).get_operand(0), 1)
            } else {
                continue;
            };
            let pointer = access.deref(ctx).get_operand(pointer_at);
            let pointer_ty = self.types.export(ctx, pointer.get_type(ctx))?;
            let ty = self.types.export(ctx, value.get_type(ctx))?;
            if let Some((element, _)) = pointer_ty.kind().address_parts()
                && *element != ty
            {
                let typed = self.pointer_before(ctx, op, access, pointer, &ty, None)?;
                Operation::replace_operand(access, ctx, pointer_at, typed);
            }
        }
        Ok(())
    }

    /// `var.use` in a parametric body, MIR's `lower_parametric_use`: a move
    /// of a symbolic type, or of one naming its constructor, is a
    /// `mojito.value_move` of the value loaded; such a copy a
    /// `mojito.value_copy` of the value loaded through an untracked
    /// reference; any other use a load, or the address for a borrow held as
    /// a reference or for a by-address parameter typed as a reference to
    /// its value, read as an address (MIR's `lower_use_var`).
    fn lower_use(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        var: usize,
        mode: mojito_mir::mir::UseMode,
        constructor: Option<&str>,
    ) -> Result<()> {
        use mojito_mir::mir::UseMode;
        let address = self.address(ctx, op, var)?;
        let (storage, storage_type) = self.slots[var].storage_ty(ctx)?;
        let result = op.deref(ctx).get_result(0);
        let symbolic = is_symbolic(&storage);
        let member = constructor
            .map(|symbol| self.member(ctx, symbol))
            .transpose()?;
        match mode {
            UseMode::Move if symbolic || member.is_some() => {
                let load = LoadOp::new(ctx, address, storage_type).get_operation();
                let value = self.rewriter.define_unspanned(ctx, op, load);
                load.insert_before(ctx, op);
                let made = ValueMoveOp::named(ctx, value, result.get_type(ctx), member);
                self.replace(ctx, op, result, made.get_operation());
            }
            UseMode::Copy if symbolic || member.is_some() => {
                let reference = self.untracked_reference(ctx, op, address, &storage, false)?;
                let load = LoadOp::new(ctx, reference, storage_type).get_operation();
                let value = self.rewriter.define_unspanned(ctx, op, load);
                load.insert_before(ctx, op);
                let made = ValueCopyOp::named(ctx, value, result.get_type(ctx), member);
                self.replace(ctx, op, result, made.get_operation());
            }
            _ => {
                let dest = self.types.export(ctx, result.get_type(ctx))?;
                let borrow = matches!(mode, UseMode::BorrowShared | UseMode::BorrowMut)
                    && matches!(dest.kind(), TyKind::Ref(_));
                let aliased = self.slots[var].aliases && dest.kind().address_parts().is_some();
                if borrow || aliased {
                    return self.retype(ctx, op, address, result, &dest).map(drop);
                }
                let load = LoadOp::new(ctx, address, result.get_type(ctx)).get_operation();
                self.replace(ctx, op, result, load);
            }
        }
        Ok(())
    }

    /// A `place.load` or `place.move`, MIR's: a `pop.load` of the place's
    /// address ([`Self::place_address`]); the slot, when the place is a
    /// whole one. A load of a whole slot holding an address into a
    /// register that is no reference reads through it.
    fn lower_place_load(&mut self, ctx: &mut Context, op: Ptr<Operation>) -> Result<Option<usize>> {
        let reference = op.deref(ctx).get_operand(0);
        let place = self.mir_place(ctx, op, reference)?;
        let result = op.deref(ctx).get_result(0);
        let (mut address, ty) = self.place_address(ctx, op, reference, &place)?;
        if Operation::is_op::<RefLoadOp>(op, ctx)
            && let TyKind::Ref(held) = ty.kind()
            && self.holds_reference(&place)
            && !matches!(
                self.types.export(ctx, result.get_type(ctx))?.kind(),
                TyKind::Ref(_)
            )
        {
            let referent = held.referent.clone();
            let stored = import_type(ctx, &ty)?;
            let load = LoadOp::new(ctx, address, stored).get_operation();
            let handle = self.define(ctx, op, load);
            address = self.pointer_in(ctx, op, handle, &referent, None)?;
        }
        let load = LoadOp::new(ctx, address, result.get_type(ctx)).get_operation();
        self.replace(ctx, op, result, load);
        Ok(whole(&place))
    }

    /// The destroy of the value of type `ty` at `address`, naming
    /// `member`, MIR's `lower_drop`: nothing for a type whose destroy runs
    /// no code and names no member, the drop of the value loaded for a
    /// register-passable one, else the `mojito.pointer_destroy` of its
    /// storage through an untracked mutable reference, at the index `Int`
    /// 0.
    fn lower_drop(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
        ty: &Ty,
        member: Option<FuncSymbolAttr>,
    ) -> Result<()> {
        if member.is_none() && self.declarations.drop_runs_no_code(ty) {
            return Ok(());
        }
        let storage_type = import_type(ctx, ty)?;
        if self.declarations.register_passable(ty) {
            let load = LoadOp::new(ctx, address, storage_type).get_operation();
            let value = self.rewriter.define_unspanned(ctx, op, load);
            load.insert_before(ctx, op);
            let drop = DropRegOp::named(ctx, value, member).get_operation();
            self.rewriter.locate_at(ctx, op, drop);
            drop.insert_before(ctx, op);
            return Ok(());
        }
        let reference = self.untracked_reference(ctx, op, address, ty, true)?;
        let int = import_type(ctx, &Ty::int())?;
        let constant = import_constant(ctx, &Const::Int(0), int)?;
        let index = ParamConstantOp::new(ctx, constant, int).get_operation();
        let index_value = self.rewriter.define_unspanned(ctx, op, index);
        index.insert_before(ctx, op);
        let none = import_type(ctx, &Ty::none())?;
        let destroy =
            PointerDestroyOp::new(ctx, reference, index_value, storage_type, none, member)
                .get_operation();
        self.rewriter.define_unspanned(ctx, op, destroy);
        destroy.insert_before(ctx, op);
        Ok(())
    }

    /// End the lifetime of `var`'s value just after `op`, an op the walk
    /// keeps, when its storage is an allocation of the body.
    fn end_lifetime_after(&self, ctx: &mut Context, op: Ptr<Operation>, var: usize) -> Result<()> {
        if !self.slots[var].marked {
            return Ok(());
        }
        let address = self.address(ctx, op, var)?;
        let end = StackAllocLifetimeEndOp::new(ctx, vec![address]).get_operation();
        self.rewriter.locate_at(ctx, op, end);
        end.insert_after(ctx, op);
        Ok(())
    }

    /// End the lifetime of `var`'s value after `op`, when its storage is an
    /// allocation of the body.
    fn end_lifetime(&self, ctx: &mut Context, op: Ptr<Operation>, var: usize) -> Result<()> {
        if !self.slots[var].marked {
            return Ok(());
        }
        let address = self.address(ctx, op, var)?;
        let end = StackAllocLifetimeEndOp::new(ctx, vec![address]).get_operation();
        self.rewriter.locate_at(ctx, op, end);
        end.insert_before(ctx, op);
        Ok(())
    }

    /// Define `result`, an address, as `address` retyped to its type
    /// `dest`, MIR's `retype`: a `pop.pointer_bitcast` to a
    /// `!kgen.pointer`, else a `mojito.pointer_convert`. Returns the value
    /// standing for `result`.
    fn retype(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
        result: Value,
        dest: &Ty,
    ) -> Result<Value> {
        let Some((element, space)) = dest.kind().address_parts() else {
            return input_err!(
                op.deref(ctx).loc(),
                "lower-memory: var.use into `{dest}`, which is no address"
            );
        };
        let element = element.clone();
        let source = self.pointer_in(ctx, op, address, &element, Some(space))?;
        let ty = result.get_type(ctx);
        let made = if matches!(dest.kind(), TyKind::KgenPointer { .. }) {
            PointerBitcastOp::new(ctx, source, ty).get_operation()
        } else {
            PointerConvertOp::new(ctx, source, ty).get_operation()
        };
        self.replace(ctx, op, result, made);
        Ok(made.deref(ctx).get_result(0))
    }

    /// The address operand of a `pop.load` or a `pop.store` reading
    /// through `address`, MIR's `accessible`: a `!kgen.pointer` or a
    /// `!lit.ref` as it is, any other address a `!kgen.pointer` to its
    /// element.
    fn accessible(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
    ) -> Result<Value> {
        let ty = self.types.export(ctx, address.get_type(ctx))?;
        match ty.kind() {
            TyKind::KgenPointer { .. } | TyKind::Ref(_) => Ok(address),
            kind => {
                let Some((element, _)) = kind.address_parts() else {
                    return Err(places::refusal(
                        ctx,
                        op,
                        &format!(" through `{ty}`, which is no address"),
                    ));
                };
                let element = element.clone();
                self.pointer_in(ctx, op, address, &element, None)
            }
        }
    }

    /// The place `op`, an access, a destroy, or a reference, reaches
    /// through `reference`, as MIR's instruction names it.
    fn mir_place(&self, ctx: &Context, op: Ptr<Operation>, reference: Value) -> Result<MirPlace> {
        let Some(place) = carried_place(ctx, op) else {
            return input_err!(
                op.deref(ctx).loc(),
                "a place's access carries its `mojito.place`"
            );
        };
        let slot_of = |value: Value| {
            self.by_value
                .get(&value)
                .and_then(|var| u32::try_from(*var).ok())
        };
        chain_place(
            ctx,
            self.types.params(),
            slot_of,
            self.symbol,
            reference,
            &place,
        )
    }

    /// Whether `place` is a whole slot holding an address by declaration
    /// (MIR's `holds_reference`).
    fn holds_reference(&self, place: &MirPlace) -> bool {
        let binds = self
            .slots
            .get(place.root as usize)
            .is_some_and(Slot::binds_address);
        place_holds_reference(place, binds)
    }

    /// Whether `var` is a parameter bound to its caller's storage.
    fn binds_caller_storage(&self, var: usize) -> bool {
        self.own.get(var) == Some(&ParameterBinding::Address)
    }

    /// `address` as a `!kgen.pointer` to `element` in the address space
    /// `space`, or its own, MIR's `pointer_in`: retyped from a `!lit.ref` or
    /// a `Pointer`, then bitcast when it addresses another type than
    /// `LowerLIT` makes of `element`, or lies in another space.
    fn pointer_in(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
        element: &Ty,
        space: Option<AddressSpaceSlot>,
    ) -> Result<Value> {
        self.pointer_before(ctx, op, op, address, element, space)
    }

    /// [`Self::pointer_in`], the ops it makes located at `op` and put
    /// before `at`.
    fn pointer_before(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        at: Ptr<Operation>,
        address: Value,
        element: &Ty,
        space: Option<AddressSpaceSlot>,
    ) -> Result<Value> {
        let ty = self.types.export(ctx, address.get_type(ctx))?;
        let Some((found, space_of)) = ty
            .kind()
            .address_parts()
            .map(|(found, space)| (found.clone(), space))
        else {
            return input_err!(
                op.deref(ctx).loc(),
                "lower-memory: an access through `{ty}`, which is no address"
            );
        };
        let pointer = if matches!(ty.kind(), TyKind::KgenPointer { .. }) {
            address
        } else {
            let to = import_type(ctx, &Ty::kgen_pointer(found.clone(), space_of.clone()))?;
            let convert = pointer_conversion(ctx, address, to);
            let value = self.rewriter.define_unspanned(ctx, op, convert);
            convert.insert_before(ctx, at);
            value
        };
        let target = space.unwrap_or_else(|| space_of.clone());
        if target == space_of
            && (found == *element || lit_lowered_type(&found) == lit_lowered_type(element))
        {
            return Ok(pointer);
        }
        let to = import_type(ctx, &Ty::kgen_pointer(element.clone(), target))?;
        let bitcast = PointerBitcastOp::new(ctx, pointer, to).get_operation();
        let value = self.rewriter.define_unspanned(ctx, op, bitcast);
        bitcast.insert_before(ctx, at);
        Ok(value)
    }

    /// An untracked reference, `mutable` or not, to the `referent` at
    /// `address`: a `mojito.pointer_convert` of it.
    fn untracked_reference(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        address: Value,
        referent: &Ty,
        mutable: bool,
    ) -> Result<Value> {
        let reference = import_type(
            ctx,
            &Ty::from(TyKind::Ref(RefTy {
                referent: referent.clone(),
                origin: Origin::Untracked { mutable },
                mutability: if mutable {
                    Mutability::Mutable
                } else {
                    Mutability::Immutable
                },
                address_space: AddressSpaceSlot::GENERIC,
            })),
        )?;
        let convert = PointerConvertOp::new(ctx, address, reference).get_operation();
        let value = self.rewriter.define_unspanned(ctx, op, convert);
        convert.insert_before(ctx, op);
        Ok(value)
    }

    /// Put `made`, unlinked, before `op`, its one result standing for
    /// `result`, `op`'s.
    fn replace(&self, ctx: &Context, op: Ptr<Operation>, result: Value, made: Ptr<Operation>) {
        self.rewriter.replace_result(ctx, op, result, made);
        made.insert_before(ctx, op);
    }

    /// The constructor `symbol` a use names, typed by its declaration.
    fn member(&self, ctx: &Context, symbol: &str) -> Result<FuncSymbolAttr> {
        let Some(signature) = declared_signature(ctx, self.declarations, symbol)? else {
            return input_err_noloc!("a use names `{symbol}`, which no declaration declares");
        };
        Ok(FuncSymbolAttr {
            symbol: symbol.to_string(),
            arguments: Vec::new(),
            signature,
        })
    }

    /// Locate `allocation`, `var`'s, at `own`, a named variable's at a
    /// `NameLoc` of its name around it.
    fn locate_allocation(
        &self,
        ctx: &Context,
        var: usize,
        allocation: Ptr<Operation>,
        own: &Location,
    ) {
        locate_allocation(ctx, self.rewriter, &self.slots[var], allocation, own);
    }

    /// The slot `op`'s operand `at` is.
    fn slot_operand(&self, ctx: &Context, op: Ptr<Operation>, at: usize) -> Result<usize> {
        let operand = op.deref(ctx).get_operand(at);
        self.by_value.get(&operand).copied().map_or_else(
            || input_err!(op.deref(ctx).loc(), "a slot access names no slot"),
            Ok,
        )
    }

    /// The address of `var`, which `op` uses.
    fn address(&self, ctx: &Context, op: Ptr<Operation>, var: usize) -> Result<Value> {
        self.slots[var].address.map_or_else(
            || {
                input_err!(
                    op.deref(ctx).loc(),
                    "lower-memory: a use of the untyped slot ${var}"
                )
            },
            Ok,
        )
    }
}

/// The `mojito.var_use` `op` carries, when it is a `lit.ref_load` or a
/// `lit.load_consume` standing for a `var.use`.
fn var_use(ctx: &Context, op: Ptr<Operation>) -> Option<VarUseAttr> {
    if !Operation::is_op::<RefLoadOp>(op, ctx) && !Operation::is_op::<LoadConsumeOp>(op, ctx) {
        return None;
    }
    Access::carried(ctx, op)
        .into_iter()
        .find_map(|access| match access {
            Access::Use(attr) => Some(attr),
            _ => None,
        })
}

/// The slot `place` names whole, not reached through a reference, whose
/// value an access of it ends (MIR's `slot_ended`).
fn whole(place: &MirPlace) -> Option<usize> {
    (place.is_whole_root() && place.through.is_none()).then_some(place.root as usize)
}

/// Clear the captured-owner accesses a call `op` records, and the root
/// slots trailing its operands, which execution never reads.
fn clear_captures(ctx: &Context, op: Ptr<Operation>) {
    let is_call = Operation::is_op::<CallOp>(op, ctx)
        || Operation::is_op::<CallIndirectOp>(op, ctx)
        || Operation::is_op::<CallMethodOp>(op, ctx)
        || Operation::is_op::<CallParamOp>(op, ctx);
    let Some(captured) = captures(ctx, op).filter(|_| is_call) else {
        return;
    };
    let count = op.deref(ctx).get_num_operands();
    for index in (count - captured.accesses.len()..count).rev() {
        Operation::remove_operand(op, ctx, index);
    }
    op.deref_mut(ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_MOJITO_CAPTURES);
}

/// Locate `allocation`, `slot`'s, at `own` with no span, a named
/// variable's at a `NameLoc` of its name around that.
fn locate_allocation(
    ctx: &Context,
    rewriter: &PatternRewriter<'_>,
    slot: &Slot,
    allocation: Ptr<Operation>,
    own: &Location,
) {
    rewriter.locate_own_unspanned(ctx, own, allocation);
    if let Some(name) = source_name(slot) {
        let child_loc = Box::new(allocation.deref(ctx).loc().clone());
        allocation.deref_mut(ctx).set_loc(Location::Named {
            name: name.to_string(),
            child_loc,
        });
    }
}

/// The source name an allocation of `slot` carries: none for a compiler
/// temporary.
fn source_name(slot: &Slot) -> Option<&str> {
    (!slot.name.starts_with('$')).then_some(slot.name.as_str())
}

/// Open each `comptime for` body and `comptime if` arm with the
/// allocations of the slots it holds every use of, as MIR places them: a
/// `comptime for`'s open the iteration arm of its body's `has_next` test.
/// Each sits at the first use, in its region, of its value.
fn place_scope_allocations(
    ctx: &Context,
    rewriter: &PatternRewriter<'_>,
    function: Ptr<Operation>,
    slots: &[Slot],
    placement: &Placement,
) {
    let scoped: Vec<Ptr<Operation>> = mir_ordered_ops(ctx, function)
        .into_iter()
        .filter(|op| {
            Operation::is_op::<ComptimeForOp>(*op, ctx)
                || Operation::is_op::<ComptimeIfOp>(*op, ctx)
        })
        .collect();
    for op in scoped.into_iter().rev() {
        let looping = Operation::is_op::<ComptimeForOp>(op, ctx);
        let regions = op.deref(ctx).num_regions();
        for index in 0..if looping { regions.min(1) } else { regions } {
            let region = op.deref(ctx).get_region(index);
            let Some(vars) = placement.looped.get(&(op, index)) else {
                continue;
            };
            let Some(mut block) = region.deref(ctx).iter(ctx).next() else {
                continue;
            };
            if looping
                && let Some(head) = block.deref(ctx).iter(ctx).next()
                && Operation::is_op::<ComptimeIfOp>(head, ctx)
                && head.deref(ctx).num_regions() > 1
                && let Some(arm) = head
                    .deref(ctx)
                    .regions()
                    .next()
                    .and_then(|arm| arm.deref(ctx).iter(ctx).next())
            {
                block = arm;
            }
            let ordered = block_ordered_ops(ctx, block);
            let allocations: Vec<(usize, Ptr<Operation>)> = vars
                .iter()
                .filter_map(|&var| slots[var].allocation.map(|allocation| (var, allocation)))
                .collect();
            for &(var, allocation) in &allocations {
                let address = allocation.deref(ctx).get_result(0);
                let own = first_use_location(ctx, rewriter, &ordered, &[address]);
                locate_allocation(ctx, rewriter, &slots[var], allocation, &own);
            }
            for &(_, allocation) in allocations.iter().rev() {
                allocation.insert_at_front(block, ctx);
            }
        }
    }
}

/// Open `block`, the entry, with the prologue MIR's `bind_slots` writes: a
/// parameter bound by value's allocation, the start of its lifetime, and
/// the store of its argument, and the allocation of each slot placed
/// neither at its declaration nor in a scope. Each sits at the first use
/// in the body of the value it defines, else of one it reads.
fn place_prologue(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    function: Ptr<Operation>,
    block: Ptr<BasicBlock>,
    slots: &[Slot],
    placement: &Placement,
) {
    let in_scope: HashSet<usize> = placement.looped.values().flatten().copied().collect();
    let ordered: Vec<Ptr<Operation>> = mir_ordered_ops(ctx, function);
    let mut prologue = Vec::new();
    let mut entries = arguments(ctx, block)
        .into_iter()
        .skip(slots.iter().filter(|slot| slot.param).count());
    for (var, slot) in slots.iter().enumerate() {
        let entry = if slot.param { entries.next() } else { None };
        let Some(allocation) = slot.allocation else {
            continue;
        };
        let address = allocation.deref(ctx).get_result(0);
        if let Some(entry) = entry {
            let own = first_use_location(ctx, rewriter, &ordered, &[address]);
            locate_allocation(ctx, rewriter, slot, allocation, &own);
            let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
            rewriter.locate_own(ctx, &own, start);
            let store = StoreOp::new(ctx, entry, address).get_operation();
            let own = first_use_location(ctx, rewriter, &ordered, &[entry, address]);
            rewriter.locate_own(ctx, &own, store);
            prologue.extend([allocation, start, store]);
            continue;
        }
        if placement.declared.get(var).copied().unwrap_or(false) || in_scope.contains(&var) {
            continue;
        }
        let own = first_use_location(ctx, rewriter, &ordered, &[address]);
        locate_allocation(ctx, rewriter, slot, allocation, &own);
        prologue.push(allocation);
    }
    for op in prologue.into_iter().rev() {
        op.insert_at_front(block, ctx);
    }
}

/// Erase each `lit.var.decl` and old parameter slot of `function`, which
/// nothing reads once the walk has lowered every access, give its
/// generator its new entry arguments' types, and drop its
/// `mojito.slots`. A slot something still reads breaks the walk's
/// invariant, an error naming the op.
fn retire_slots(
    ctx: &mut Context,
    function: Ptr<Operation>,
    block: Ptr<BasicBlock>,
    slots: &[Slot],
    old_arguments: &[Value],
) -> Result<()> {
    for slot in slots {
        if slot.value.num_uses(ctx) == 0 {
            continue;
        }
        let reader = nested_ops(ctx, function)
            .into_iter()
            .find(|op| operands(ctx, *op).contains(&slot.value));
        return match reader {
            Some(op) => input_err!(
                op.deref(ctx).loc(),
                "`lower-lit`'s memory phase left a `{}` reading a slot",
                Operation::get_opid(op, ctx)
            ),
            None => input_err_noloc!("a slot is read outside its body"),
        };
    }
    for slot in slots {
        if let Some(op) = slot.value.defining_op() {
            Operation::erase(op, ctx);
        }
    }
    let positions: Vec<usize> = (0..old_arguments.len()).collect();
    remove_arguments(ctx, block, &positions);
    let inputs: Vec<TypeHandle> = arguments(ctx, block)
        .iter()
        .map(|argument| argument.get_type(ctx))
        .collect();
    let results = function_type(ctx, function)
        .and_then(|ty| {
            ty.deref(ctx)
                .downcast_ref::<FunctionType>()
                .map(FunctionType::res_types)
        })
        .unwrap_or_default();
    let function_type = FunctionType::get(ctx, inputs, results).into();
    Signature::of(ctx, function)?.set(ctx, function, function_type);
    function
        .deref_mut(ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_MOJITO_SLOTS);
    Ok(())
}

/// Clear the variable each span of `function`'s values originates in, as
/// MIR's `lower_function` clears a lowered body's: in each op's location,
/// the spans fused after its own, and in each block's, its arguments'.
fn clear_origins(ctx: &Context, function: Ptr<Operation>) {
    let mut ops = nested_ops(ctx, function);
    ops.push(function);
    for op in ops {
        let location = op.deref(ctx).loc().clone();
        op.deref_mut(ctx).set_loc(op_without_origins(ctx, location));
        let blocks: Vec<Ptr<BasicBlock>> = op
            .deref(ctx)
            .regions()
            .flat_map(|region| region.deref(ctx).iter(ctx).collect::<Vec<_>>())
            .collect();
        for block in blocks {
            let location = block.deref(ctx).loc().clone();
            let location = match location {
                Location::Fused {
                    metadata: None,
                    locations,
                } => Location::Fused {
                    metadata: None,
                    locations: locations
                        .into_iter()
                        .map(|span| span_without_origin(ctx, span))
                        .collect(),
                },
                location => location,
            };
            block.deref_mut(ctx).set_loc(location);
        }
    }
}

/// An op's `location` with no span after its own naming a variable.
fn op_without_origins(ctx: &Context, location: Location) -> Location {
    match location {
        Location::Named { name, child_loc } => Location::Named {
            name,
            child_loc: Box::new(op_without_origins(ctx, *child_loc)),
        },
        Location::Fused {
            metadata: None,
            locations,
        } => Location::Fused {
            metadata: None,
            locations: locations
                .into_iter()
                .enumerate()
                .map(|(at, location)| {
                    if at == 0 {
                        location
                    } else {
                        span_without_origin(ctx, location)
                    }
                })
                .collect(),
        },
        location => location,
    }
}

/// A value's span `location` naming no variable, the copy the context
/// holds re-held when it named one.
fn span_without_origin(ctx: &Context, location: Location) -> Location {
    match uniqued_copy(&location) {
        Some(copy) => {
            let inner = copy.get(ctx).clone();
            let cleared = without_origin(inner.clone());
            if cleared == inner {
                location
            } else {
                uniqued(ctx, cleared)
            }
        }
        None => without_origin(location),
    }
}

/// The ops of `block` in MIR's order: each op, then its regions' ops.
fn block_ordered_ops(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Ptr<Operation>> {
    let mut ordered = Vec::new();
    for op in block.deref(ctx).iter(ctx).collect::<Vec<_>>() {
        ordered.push(op);
        ordered.extend(mir_ordered_ops(ctx, op));
    }
    ordered
}

/// The own location of the first of `ordered` that has one and reads the
/// first of `values` any of them reads, as MIR's `allocation_ops` locates
/// an op it places; unknown when none does. A terminator reads nothing,
/// and a `try` reads its handlers' error slots.
fn first_use_location(
    ctx: &Context,
    rewriter: &PatternRewriter<'_>,
    ordered: &[Ptr<Operation>],
    values: &[Value],
) -> Location {
    let reads = |op: Ptr<Operation>, value: Value| {
        operands(ctx, op).contains(&value)
            || value_register(ctx, value)
                .is_ok_and(|reg| try_error_slots(ctx, op).contains(&PayloadErrorSlot::Some(reg)))
    };
    values
        .iter()
        .find_map(|value| {
            ordered
                .iter()
                .filter(|op| {
                    !op_impls::<dyn IsTerminatorInterface>(&*Operation::get_op_dyn(**op, ctx))
                        && reads(**op, *value)
                })
                .map(|op| rewriter.own_location(ctx, *op))
                .find(|own| *own != Location::Unknown)
        })
        .unwrap_or(Location::Unknown)
}

/// A `!kgen.pointer` to `element` in the generic address space.
fn kgen_pointer(element: Ty) -> Ty {
    Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
}

#[cfg(test)]
mod tests;
