//! Constructor naming and the copies and moves at drop elaboration's end,
//! which MIR's `analysis::finish_after_destructor_calls` is the oracle of,
//! over the body the destructor calls left.
//!
//! Two steps, as MIR's `name_constructors` and `lower_copies_and_moves`
//! take them:
//!
//! - every copy and move site names the `__copyinit__` or `__moveinit__`
//!   its type records, or none ([`name`]): a slot's `var.use` copy or move
//!   (a `lit.ref_load` or `lit.load_consume` carrying its use), a
//!   `mojito.value_copy` or `mojito.value_move` by its result's type, and a
//!   `kgen.variant_create`'s payload and a `mojito.call_method`'s result
//!   adapter, as a splice names them;
//! - every site naming a constructor that takes the one value it copies or
//!   moves becomes that constructor's `kgen.call` ([`plan`], [`apply`]). A
//!   slot's copy passes a `mojito.ref_make` of the slot, and its move
//!   forwards the slot. A copied value read through a reference passes the
//!   reference, one read from a `!kgen.pointer` an untracked reference to
//!   its storage, and one loaded from a place with nothing written since a
//!   reference to the place (the handle a `ref` binding holds, for a value
//!   read through one), the place's root slot ending after the call when
//!   its end sat between. Any other copy passes its register. The read of
//!   a variadic collector a call spreads stays a use.
//!
//! Every site is decided against the body as the naming left it, before
//! the first edit, as MIR judges each instruction it was given: a block's
//! ops other than a place's steps, a slot's `lit.var_decl`, and its
//! terminator, regions first, each read or load forgotten after an op that
//! may write ([`crate::effects::op_effects`]). Each value made is named
//! after a fresh register in MIR's order, a slot's reference or forward
//! with the use's span originating in the slot, any other with the copy's
//! span. The module initializer gets the lowering alone.
//!
//! Upstream emits a copy as its `__copyinit__` call where it lowers the
//! copy to `lit`, and copy elision retargets that call to the
//! `__moveinit__`; this names and lowers them at drop elaboration's end,
//! as MIR's does.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::{
    MirPlace, Reg, UseMode, addressed_operand, constructor_call_arguments, mir_place_handle_ty,
    place_holds_reference, place_value_ty, use_constructor_member,
};
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind, lit_lowered_type};

use super::MODULE_INITIALIZER;
use super::facts::{Slots, VarId, place_step};
use crate::effects::op_effects;
use crate::export::{chain_place, mir_ordered_ops};
use crate::import::place_reference;
use crate::kgen::call::{CallOp, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::pog::OptionalNumber;
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, VarDeclOp};
use crate::location::set_result_origin;
use crate::mojito::call::{CallMethodOp, name_of, optional_name, spread_position};
use crate::mojito::constant::SourceSitesAttr;
use crate::mojito::lifecycle::{DestroyOp, ValueCopyOp, ValueMoveOp, destructor};
use crate::mojito::slot::{PayloadUseMode, RefMakeOp, VarUseAttr, referent};
use crate::mojito::variant::{clear_constructor, constructor, set_constructor};
use crate::pop::memory::LoadOp;
use crate::rewriter::{PatternRewriter, named_values, region_blocks};
use crate::transforms::lifecycle_calls::{
    CopySource, lifecycle_member, lower_copy, lower_move, plain_gap,
};
use crate::transforms::spliced_lifecycles::name_constructors;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::import_type;

/// Name the constructors of the generator `function`'s copies and moves,
/// and lower each naming one to its call, its types read by `types`, each
/// value made named by `rewriter`. The module initializer gets the
/// lowering alone.
///
/// # Errors
///
/// A body whose slots, places, or types the readers do not read, or a
/// constructor no declaration declares.
pub(super) fn lower(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    rewriter: &mut PatternRewriter<'_>,
) -> Result<()> {
    let slots = Slots::of(ctx, function)?;
    if slots.symbol != MODULE_INITIALIZER {
        name(ctx, function, types, &slots, rewriter)?;
    }
    let sites = plan(ctx, types, &slots)?;
    apply(ctx, function, &slots, rewriter, sites)
}

/// The type of the value the slot `slot` holds.
fn slot_ty(ctx: &Context, types: &TrivialTypes, slot: Value) -> Result<Ty> {
    let Some(ty) = referent(ctx, slot.get_type(ctx)) else {
        return input_err_noloc!("a slot that is no reference");
    };
    types.export(ctx, ty)
}

/// The slot the op `op`, a slot's use, reads, with the use it carries:
/// `None` for an op that is no slot's use.
fn slot_use(
    ctx: &Context,
    slots: &Slots,
    op: Ptr<Operation>,
) -> Option<(Value, VarId, VarUseAttr)> {
    if !Operation::is_op::<RefLoadOp>(op, ctx) && !Operation::is_op::<LoadConsumeOp>(op, ctx) {
        return None;
    }
    let [Access::Use(attr)] = &Access::carried(ctx, op)[..] else {
        return None;
    };
    let slot = op.deref(ctx).get_operand(0);
    let var = slots.values.get(&slot).copied()?;
    Some((slot, var, attr.clone()))
}

/// Name the constructor of every copy and move of `function`, regions
/// included, as MIR's `name_constructors` does: a slot's copy or move by
/// its slot's type, a value's copy or move by its result's, a variant's
/// payload and a method call's copied result as a splice names them. A
/// site whose type names none names none.
fn name(
    ctx: &Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    slots: &Slots,
    rewriter: &PatternRewriter<'_>,
) -> Result<()> {
    let declarations = types.declarations();
    for op in mir_ordered_ops(ctx, function) {
        if let Some((slot, _, mut attr)) = slot_use(ctx, slots, op) {
            let member = use_constructor_member(attr.mode.export());
            let named = match member {
                Some(member) => declarations
                    .struct_member(&slot_ty(ctx, types, slot)?, member)
                    .map(str::to_string),
                None => None,
            };
            attr.constructor = optional_name(named.as_deref());
            Access::Use(attr).set(ctx, op);
            continue;
        }
        let member = if Operation::is_op::<ValueCopyOp>(op, ctx) {
            "__copyinit__"
        } else if Operation::is_op::<ValueMoveOp>(op, ctx) {
            "__moveinit__"
        } else {
            continue;
        };
        let result = op.deref(ctx).get_result(0);
        let named = rewriter
            .adaptor
            .ty(ctx, result)
            .and_then(|ty| declarations.struct_member(&ty, member).map(str::to_string));
        match named {
            Some(symbol) => {
                let member = lifecycle_member(ctx, declarations, &symbol, &[])?;
                set_constructor(ctx, op, Some(member));
            }
            None => clear_constructor(ctx, op),
        }
    }
    name_constructors(ctx, rewriter, function, declarations)
}

/// A copy or move lowered to its constructor's call ([`apply`]), with the
/// callee and how the call reads its source.
enum Site {
    /// A slot's copy, passing a reference to the slot, typed `handle`.
    UseCopy {
        op: Ptr<Operation>,
        var: VarId,
        ty: Ty,
        handle: Ty,
        callee: FuncSymbolAttr,
    },
    /// A slot's move, forwarding the slot.
    UseMove {
        op: Ptr<Operation>,
        var: VarId,
        callee: FuncSymbolAttr,
    },
    /// A value's move, passing the moved value.
    Move {
        op: ValueMoveOp,
        callee: FuncSymbolAttr,
    },
    /// A value's copy, passing its register or what it was read through.
    Copy {
        op: ValueCopyOp,
        callee: FuncSymbolAttr,
        source: Source,
    },
    /// A copy of the value `load` loaded from `place`, passing a reference
    /// to the place typed `handle`, or, `stored`, the handle a `ref`
    /// binding holds there, typed as its storage.
    Loaded {
        op: ValueCopyOp,
        callee: FuncSymbolAttr,
        load: Ptr<Operation>,
        place: MirPlace,
        handle: Ty,
        stored: bool,
    },
}

/// What a copied register was read through: the read `op`'s operand, a
/// reference, or a `!kgen.pointer` lent through an untracked reference.
#[derive(Clone, Copy)]
enum Source {
    Register,
    Reference(Ptr<Operation>),
    Pointer(Ptr<Operation>),
}

/// A place a value was loaded from with nothing written since, and its
/// load.
struct Loaded {
    load: Ptr<Operation>,
    place: MirPlace,
}

/// The sites of the body `slots` describes, in MIR's order.
///
/// # Errors
///
/// A place, slot, or type the readers do not read, or a constructor no
/// declaration declares.
fn plan(ctx: &Context, types: &TrivialTypes, slots: &Slots) -> Result<Vec<Site>> {
    let mut planner = Planner {
        ctx,
        types,
        slots,
        sites: Vec::new(),
    };
    planner.block(slots.entry)?;
    Ok(planner.sites)
}

/// Lower each of `sites`, in order, to its constructor's call.
///
/// # Errors
///
/// A type that does not import, or an indexed place whose index no value
/// names.
fn apply(
    ctx: &mut Context,
    function: Ptr<Operation>,
    slots: &Slots,
    rewriter: &mut PatternRewriter<'_>,
    sites: Vec<Site>,
) -> Result<()> {
    let by_slot: HashMap<VarId, Value> = slots
        .values
        .iter()
        .map(|(value, slot)| (*slot, *value))
        .collect();
    let slot = |var: VarId| {
        by_slot.get(&var).copied().map_or_else(
            || input_err_noloc!("`{}` names its slot ${var}, which it lacks", slots.symbol),
            Ok,
        )
    };
    for site in sites {
        match site {
            Site::UseCopy {
                op,
                var,
                ty,
                handle,
                callee,
            } => {
                let place = MirPlace::root(var, Some(ty));
                let mut steps = Vec::new();
                let unindexed = |_: Reg| input_err_noloc!("a slot's root place indexes nothing");
                let (reference, attr) = place_reference(
                    ctx,
                    &slots.symbol,
                    (slot(var)?, &place),
                    &unindexed,
                    &mut steps,
                )?;
                let handle = import_type(ctx, &handle)?;
                let made = RefMakeOp::new(ctx, reference, attr, handle).get_operation();
                call_constructor(ctx, rewriter, op, (made, Some(var)), callee);
            }
            Site::UseMove { op, var, callee } => {
                let reference = slot(var)?;
                let Some(ty) = referent(ctx, reference.get_type(ctx)) else {
                    return input_err_noloc!("a slot that is no reference");
                };
                let access = Access::Use(VarUseAttr {
                    mode: PayloadUseMode::import(UseMode::Forward),
                    constructor: optional_name(None),
                });
                let made = LoadConsumeOp::new(ctx, reference, access, ty).get_operation();
                call_constructor(ctx, rewriter, op, (made, Some(var)), callee);
            }
            Site::Move { op, callee } => {
                lower_move(ctx, rewriter, op, callee);
            }
            Site::Copy { op, callee, source } => {
                let source = match source {
                    Source::Register => CopySource::Register,
                    Source::Reference(read) => {
                        CopySource::Reference(read.deref(ctx).get_operand(0))
                    }
                    Source::Pointer(read) => CopySource::Pointer(read.deref(ctx).get_operand(0)),
                };
                lower_copy(ctx, rewriter, op, callee, source)?;
            }
            Site::Loaded {
                op,
                callee,
                load,
                place,
                handle,
                stored,
            } => {
                let site = op.get_operation();
                let registers: HashMap<u32, Value> =
                    named_values(ctx, function).into_iter().collect();
                let operand = |register: Reg| {
                    registers.get(&register.0).copied().map_or_else(
                        || {
                            input_err_noloc!(
                                "`{}` indexes a place by %r{}, which it lacks",
                                slots.symbol,
                                register.0
                            )
                        },
                        Ok,
                    )
                };
                let root = slot(place.root)?;
                let mut steps = Vec::new();
                let (reference, attr) =
                    place_reference(ctx, &slots.symbol, (root, &place), &operand, &mut steps)?;
                let own = rewriter.own_location(ctx, site);
                for step in steps {
                    rewriter.locate_own_unspanned(ctx, &own, step);
                    step.insert_before(ctx, site);
                }
                let handle = import_type(ctx, &handle)?;
                let made = if stored {
                    RefLoadOp::new(ctx, reference, Some(Access::Place(attr)), handle)
                        .get_operation()
                } else {
                    RefMakeOp::new(ctx, reference, attr, handle).get_operation()
                };
                let ended = ends_between(ctx, load, site, root);
                let mut after = call_constructor(ctx, rewriter, site, (made, None), callee);
                for end in ended {
                    end.unlink(ctx);
                    end.insert_after(ctx, after);
                    after = end;
                }
            }
        }
    }
    Ok(())
}

/// The call of `callee` initializing the result of the copy or move `site`
/// from the value `source` makes, in place of `site`, as MIR's
/// `constructor_call` takes the use's register: `source`, linked before
/// the call, is named after a fresh register with the site's span,
/// originating in the slot `origin` it reads, if any.
fn call_constructor(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    site: Ptr<Operation>,
    (source, origin): (Ptr<Operation>, Option<VarId>),
    callee: FuncSymbolAttr,
) -> Ptr<Operation> {
    let result = site.deref(ctx).get_result(0);
    rewriter.define_fresh(ctx, site, source, result);
    if let Some(var) = origin {
        set_result_origin(ctx, source, 0, OptionalNumber::Some(var));
    }
    source.insert_before(ctx, site);
    let passed = source.deref(ctx).get_result(0);
    let call = CallOp::new(
        ctx,
        callee,
        plain_gap(),
        vec![passed],
        vec![result.get_type(ctx)],
    )
    .get_operation();
    rewriter.replace_result(ctx, site, result, call);
    SourceSitesAttr::pass_call_site(ctx, site, call);
    call.insert_before(ctx, site);
    Operation::erase(site, ctx);
    call
}

/// The ends of the slot `root` between the load `load` and the copy `site`
/// of what it loaded, in order: MIR's `end_after_call`, whose slot the
/// copy's reference now uses last, so it ends after the call instead.
fn ends_between(
    ctx: &Context,
    load: Ptr<Operation>,
    site: Ptr<Operation>,
    root: Value,
) -> Vec<Ptr<Operation>> {
    let mut ended = Vec::new();
    let mut between = load.deref(ctx).get_next();
    while let Some(op) = between
        && op != site
    {
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx)
            && destroy.place(ctx).is_none()
            && destroy.get_operand(ctx) == root
        {
            ended.push(op);
        }
        between = op.deref(ctx).get_next();
    }
    ended
}

/// What the planner reads through.
struct Planner<'a> {
    ctx: &'a Context,
    types: &'a TrivialTypes,
    slots: &'a Slots,
    sites: Vec<Site>,
}

impl Planner<'_> {
    /// Decide the sites of `block` and of its ops' regions, in MIR's order,
    /// as MIR's `lower_blocks` walks a block.
    fn block(&mut self, block: Ptr<BasicBlock>) -> Result<()> {
        let ctx = self.ctx;
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((_, instructions)) = ops.split_last() else {
            return input_err_noloc!("`{}` has a block with no terminator", self.slots.symbol);
        };
        let instructions: Vec<Ptr<Operation>> = instructions
            .iter()
            .copied()
            .filter(|op| !place_step(ctx, *op) && !Operation::is_op::<VarDeclOp>(*op, ctx))
            .collect();
        let spread: HashSet<Value> = instructions
            .iter()
            .filter_map(|op| spread_operand(ctx, *op))
            .collect();
        let mut read_through: HashMap<Value, Ptr<Operation>> = HashMap::new();
        let mut loaded: HashMap<Value, Loaded> = HashMap::new();
        for op in instructions {
            for region in region_blocks(ctx, op) {
                self.block(region)?;
            }
            self.site(op, &spread, &read_through, &loaded)?;
            self.read(op, &mut read_through, &mut loaded)?;
        }
        Ok(())
    }

    /// Record what `op` reads or loads, or forget what it may overwrite, as
    /// MIR's walk keeps its two maps.
    fn read(
        &self,
        op: Ptr<Operation>,
        read_through: &mut HashMap<Value, Ptr<Operation>>,
        loaded: &mut HashMap<Value, Loaded>,
    ) -> Result<()> {
        let ctx = self.ctx;
        let carried = Access::carried(ctx, op);
        let reads = (Operation::is_op::<RefLoadOp>(op, ctx) && carried.is_empty())
            || Operation::is_op::<LoadOp>(op, ctx);
        if reads {
            let (reference, value) = {
                let operation = op.deref(ctx);
                (operation.get_operand(0), operation.get_result(0))
            };
            let reference_ty = self.types.export(ctx, reference.get_type(ctx))?;
            let value_ty = self.types.export(ctx, value.get_type(ctx))?;
            let lent = addressed_operand(&reference_ty, &value_ty).is_some()
                || (Operation::is_op::<LoadOp>(op, ctx)
                    && kgen_pointee(&reference_ty).is_some_and(|element| {
                        lit_lowered_type(element) == lit_lowered_type(&value_ty)
                    }));
            if lent {
                read_through.insert(value, op);
                return Ok(());
            }
        }
        if Operation::is_op::<RefLoadOp>(op, ctx)
            && let [Access::Place(place)] = &carried[..]
        {
            let reference = op.deref(ctx).get_operand(0);
            let place = chain_place(
                ctx,
                self.types.params(),
                |value| self.slots.values.get(&value).copied(),
                &self.slots.symbol,
                reference,
                place,
            )?;
            loaded.insert(op.deref(ctx).get_result(0), Loaded { load: op, place });
            return Ok(());
        }
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx)
            && destroy.place(ctx).is_none()
            && destructor(ctx, op).is_none()
            && let Some(var) = self.slots.values.get(&destroy.get_operand(ctx)).copied()
        {
            // The end of a slot that runs no destructor keeps the places
            // loaded from it, which a copy ends after its call instead; a
            // `ref` binding's end writes nothing.
            if !self.binds_reference(var) {
                read_through.clear();
                loaded.retain(|_, loaded| loaded.place.root == var);
            }
            return Ok(());
        }
        if !op_effects(ctx, op).writes_nothing() {
            read_through.clear();
            loaded.clear();
        }
        Ok(())
    }

    /// Decide the site `op` is, if any, against what was read and loaded
    /// before it, as MIR's `call_of` does; a read `spread` passes whole
    /// stays a use.
    fn site(
        &mut self,
        op: Ptr<Operation>,
        spread: &HashSet<Value>,
        read_through: &HashMap<Value, Ptr<Operation>>,
        loaded: &HashMap<Value, Loaded>,
    ) -> Result<()> {
        let ctx = self.ctx;
        let declarations = self.types.declarations();
        let functions = |symbol: &str| declarations.function(symbol);
        if let Some((slot, var, attr)) = slot_use(ctx, self.slots, op) {
            let mode = attr.mode.export();
            let Some(constructor) = name_of(&attr.constructor) else {
                return Ok(());
            };
            if !matches!(mode, UseMode::Copy | UseMode::Move)
                || spread.contains(&op.deref(ctx).get_result(0))
            {
                return Ok(());
            }
            let ty = slot_ty(ctx, self.types, slot)?;
            let Some(arguments) = constructor_call_arguments(&constructor, &functions, &ty, true)
            else {
                return Ok(());
            };
            let callee = lifecycle_member(ctx, declarations, &constructor, &arguments)?;
            if mode == UseMode::Move {
                self.sites.push(Site::UseMove { op, var, callee });
                return Ok(());
            }
            let Some(handle) = mir_place_handle_ty(
                &MirPlace::root(var, Some(ty.clone())),
                self.binds_reference(var),
                Some(Mutability::Immutable),
            ) else {
                return Ok(());
            };
            self.sites.push(Site::UseCopy {
                op,
                var,
                ty,
                handle,
                callee,
            });
            return Ok(());
        }
        let copy = Operation::get_op::<ValueCopyOp>(op, ctx);
        let moved = Operation::get_op::<ValueMoveOp>(op, ctx);
        if copy.is_none() && moved.is_none() {
            return Ok(());
        }
        let Some(constructor) = constructor(ctx, op) else {
            return Ok(());
        };
        let value = op.deref(ctx).get_operand(0);
        let ty = self.types.export(ctx, value.get_type(ctx))?;
        let Some(arguments) =
            constructor_call_arguments(&constructor.symbol, &functions, &ty, true)
        else {
            return Ok(());
        };
        let callee = lifecycle_member(ctx, declarations, &constructor.symbol, &arguments)?;
        let Some(copy) = copy else {
            if let Some(op) = moved {
                self.sites.push(Site::Move { op, callee });
            }
            return Ok(());
        };
        if let Some(Loaded { load, place }) = loaded.get(&value)
            && let Some(storage) = place.ty.clone()
        {
            let binds_root = self.binds_reference(place.root);
            let stored = place_holds_reference(place, binds_root);
            let value_ty = if stored {
                place_value_ty(place, binds_root)
            } else {
                Some(&storage)
            };
            if value_ty == Some(&ty) {
                let handle = if stored {
                    storage
                } else {
                    let Some(handle) =
                        mir_place_handle_ty(place, binds_root, Some(Mutability::Immutable))
                    else {
                        return Ok(());
                    };
                    handle
                };
                self.sites.push(Site::Loaded {
                    op: copy,
                    callee,
                    load: *load,
                    place: place.clone(),
                    handle,
                    stored,
                });
                return Ok(());
            }
        }
        let source = match read_through.get(&value) {
            None => Source::Register,
            Some(&read) => {
                let through = read.deref(ctx).get_operand(0);
                let through_ty = self.types.export(ctx, through.get_type(ctx))?;
                if kgen_pointee(&through_ty).is_some() {
                    Source::Pointer(read)
                } else {
                    Source::Reference(read)
                }
            }
        };
        self.sites.push(Site::Copy {
            op: copy,
            callee,
            source,
        });
        Ok(())
    }

    /// Whether the slot `var` is a `ref` binding.
    fn binds_reference(&self, var: VarId) -> bool {
        self.slots.ref_bindings.iter().any(|(_, slot)| *slot == var)
    }
}

/// The argument a call `op` passes whole to its callee's positional
/// collector (`show(*args)`), as MIR's walk reads a direct, method, or
/// witness call's `spread`; `None` for any other op.
fn spread_operand(ctx: &Context, op: Ptr<Operation>) -> Option<Value> {
    let spread = if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
        call.gap(ctx)?.spread
    } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        call.gap(ctx)?.spread
    } else {
        Operation::get_op::<CallParamOp>(op, ctx)?.gap(ctx)?.spread
    };
    let position = spread_position(&spread)?;
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?
        .call_operands(ctx)?
        .arguments
        .get(position)
        .copied()
}

/// The element a `!kgen.pointer` of type `ty` addresses.
fn kgen_pointee(ty: &Ty) -> Option<&Ty> {
    match ty.kind() {
        TyKind::KgenPointer { element, .. } => Some(element),
        _ => None,
    }
}
