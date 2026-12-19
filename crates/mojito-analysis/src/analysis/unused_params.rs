//! `remove-unused-params`: upstream's `RemoveUnusedParams`, which its
//! pre-elaboration pipeline runs over its generators callees first, so that
//! instances differing only in a parameter the generator never reads are
//! one.
//!
//! It first records the runtime arguments the body never uses but to drop
//! a value whose drop runs no code ([`mojito_mir::mir::unused_arguments`],
//! upstream's `identifyUnusedArguments`), and reads the rest of the body
//! with them gone ([`mojito_mir::mir::without_removed_arguments`]), so a
//! parameter only an unused argument's type named is unread too. As
//! upstream does, the pass then adds the generator's clone without them
//! (`_REMOVED_ARG`, [`clone_generator`]) and rewrites every direct call in
//! the program to call it and pass no operand for them, keeping the
//! original, every parameter included, for a function value or any other
//! use. The package seam clones a package body the same way
//! ([`package_clone`]), and each body's calls of a package callee name the
//! callee's clone ([`rewrite_package_calls`]), as upstream's pass treats a
//! generator the module materialized from a package like its own. An
//! argument the body only
//! passes on to a callee's removed argument is unused too, as upstream
//! rewrote that call before reaching the caller: the pass reads the body
//! with those operands gone
//! ([`mojito_mir::mir::without_removed_argument_forwards`]), and records the
//! callees it relied on, which the verifier and the elaborator read the
//! body through.
//!
//! The pass records on the body the function's own compile-time parameters,
//! and a method's struct's, that nothing in its body or signature reads
//! ([`mojito_mir::mir::unread_parameters`]), and the elaborator leaves
//! their arguments out of an instance's identity. Upstream also rewrites the
//! generator's signature and every call of it without those arguments, and
//! a caller it processes later no longer reads a parameter it only passed
//! on to a removed one. Mojito keeps both the signature and the calls, and
//! the instance binds the argument its body never reads; so the pass reads
//! each body as that rewrite leaves it
//! ([`mojito_mir::mir::without_removed_forwards`]), and records the callees
//! whose removals it relied on, which the verifier reads the body through.
//! A call of a member (a method call, a subscript, a resolved operator, an
//! iteration step) passes the member's parameters as values on the pin, so
//! it reads only the receiver's arguments at the struct parameters that
//! member kept; each such member joins the snapshot too, empty removals
//! included, since the verifier reads a call of a member it has none for
//! whole. A drop, copy, or move leaves a call of the lifecycle member it
//! runs on the pin, so it reads the same way, and each declared lifecycle
//! member it runs ([`mojito_mir::mir::lifecycle_callees`]) joins the
//! snapshot as well.
//!
//! A nested body is a generator over the binders of its enclosing scope,
//! those of the `comptime for` regions it is declared in included, beside
//! its own, as upstream lifts a closure to one: the pass removes
//! those it never reads, the elaborator keys its instances on the rest, and
//! the enclosing function reads through a nested body it names only the
//! binders that body kept. Those removals join the snapshot the verifier
//! reads. A nested body loses its unused arguments, captures included, like
//! any other: a call of it by name is a direct call, which names its clone
//! as any direct call does, and only a body a closure or function
//! value names keeps its full generator too, whose every binder the
//! enclosing function then reads; such a body joins the snapshot with no
//! removals.
//!
//! A lifted compile-time function (`$comptime$f$…`, `$default$f$…`) is a
//! generator over every binder it declares, whoever owns it: the
//! elaborator keys its instances, and the evaluations cached by instance
//! name, on the binders it kept. A function that names one reads only
//! those, and its removals join the snapshot, empty or not, since the
//! verifier reads a lifted body it has none for as reading every binder.
//!
//! A method is a generator over its struct's parameters as well: the
//! elaborator keys and names one that removed any of them off the struct
//! template rather than the owner instance, and a static call's spelled
//! receiver `S[n]` forwards `n` to the struct parameter it fills.
//!
//! The pass reads a callee's removed parameters only from a body of the
//! same unit, as its own run of the pass left them, and only off a cycle
//! ([`Callees::unit_removals`]); a package callee's removed arguments
//! reach a program caller as the rewrite to its clone, which passes no
//! operand for them. A self-recursive call is the one cycle it
//! reads through, as upstream's walk does (`isRecursive`): an argument
//! every such call passes back at its own position, and that the body
//! uses nowhere else, is unused, and a parameter every such call passes as
//! itself (spelled, inferred, or through the call's receiver), and that the
//! body reads nowhere else, is removed, each the greatest such set found by
//! assuming the call removed it until the assumption holds; a forward
//! around a longer cycle, or to another position, stays a use. Each run
//! records the body's unread parameters afresh, and the pipeline's last
//! round runs it after every cleanup pass, so a read they removed keeps no
//! parameter.

use super::pre_elaboration::{CallGraphPass, Callees, Cycles};
use mojito_hir::hir::VarId;
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{
    Const, MODULE_INITIALIZER, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration,
    MirInstr, OperandAddresses, OperandSlot, Reg, call_operands, instruction_regions,
    instruction_subscript_call, lifecycle_callees, method_owner_params, named_lifted_bodies,
    operand_addresses, operator_method, removed_argument_clone, removed_argument_operands,
    rewrite_removed_argument_calls, supplied_parameter_arguments, terminator_regs,
    unread_parameters_of, unused_arguments, without_removed_argument_forwards,
    without_removed_arguments, without_removed_forwards,
};
use mojito_types::param_expr::{ParamId, ParamKind};
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const REMOVE_UNUSED_PARAMS: CallGraphPass = CallGraphPass {
    name: "remove-unused-params",
    follows: has_parameters,
    cycles: Cycles::Refused,
    reads_bodies: false,
    clones: true,
    erases_dead: false,
    run: remove_unused_params,
};

/// Record `function`'s unused arguments and unread parameters; returns
/// whether they or its `callee_removed_params` changed.
///
/// The unused arguments are its `removed_args`, and the parameters the
/// body reads none of without them its `removed_params`.
///
/// A forward to a callee's removed argument is no use, and the callees
/// whose removed arguments discounted one become its
/// `callee_removed_args` when it removed anything.
///
/// A forward to a callee's removed parameter is no read, and the callees
/// whose removals discounted one become its `callee_removed_params`, as do
/// the nested bodies it names that removed a parameter and the lifted
/// bodies it names.
pub fn remove_unused_params(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
) -> bool {
    let mut forwarded = BTreeSet::new();
    call_targets(&function.body, &mut forwarded);
    // A call of a callee the program holds the clone of names it unless no
    // rewrite fits it ([`clone_generator`]), so the call passes every
    // argument the callee declares.
    let argument_removals: BTreeMap<&str, &[VarId]> = forwarded
        .iter()
        .filter(|&&target| !callees.cloned(target))
        .filter_map(|&target| {
            callees
                .unit_removals(target)
                .filter(|(args, _)| !args.is_empty())
                .map(|(args, _)| (target, args))
        })
        .collect();
    let ForwardedArguments {
        unused: mut removed_args,
        recursive: recursive_args,
        view: mut arguments_view,
    } = unused_arguments_through_calls(name, function, declarations, &|callee| {
        argument_removals.get(callee).copied()
    });
    // Every direct call names the clone without the arguments the
    // generator's record holds, which a call a pass made since is
    // rewritten to name too ([`clone_generator`]): the record keeps them.
    if callees.cloned(name) && !function.removed_args.is_empty() {
        removed_args.clone_from(&function.removed_args);
    }
    // The rewritten self-recursive call passes none of the removed
    // arguments, as every direct call of the reduced generator does.
    if forwarded.contains(name) && recursive_args != removed_args {
        arguments_view = without_removed_argument_forwards(function, declarations, &|callee| {
            if callee == name {
                Some(removed_args.as_slice())
            } else {
                argument_removals.get(callee).copied()
            }
        });
    }
    let source = arguments_view.as_ref().map_or(&*function, |(view, _)| view);
    let reduced = declarations
        .function(name)
        .filter(|_| !removed_args.is_empty())
        .map(|declaration| without_removed_arguments(source, declaration, &removed_args));
    let declaration = reduced
        .as_ref()
        .map(|(_, declaration)| declaration)
        .or_else(|| declarations.function(name));
    let body = reduced.as_ref().map_or(source, |(view, _)| view);
    let lifecycle = lifecycle_callees(body, declarations);
    let mut targets: BTreeSet<&str> = lifecycle.iter().map(String::as_str).collect();
    call_targets(&body.body, &mut targets);
    let mut called = BTreeSet::new();
    let mut valued = BTreeSet::new();
    nested_bodies(&body.body, declarations, &mut called, &mut valued);
    let lifted_targets = named_lifted_bodies(name, body, declarations);
    // A nested body a closure or function value names keeps its full
    // generator beside the reduced one its direct calls name, which reads
    // every binder.
    let mut full = BTreeSet::new();
    let nested: BTreeMap<&str, &[ParamId]> = called
        .into_iter()
        .chain(valued.iter().copied())
        .chain(lifted_targets.iter().map(String::as_str))
        .filter_map(|target| {
            callees.unit_removals(target).map(|(args, params)| {
                if !args.is_empty() && valued.contains(target) {
                    full.insert(target);
                    (target, &[][..])
                } else {
                    (target, params)
                }
            })
        })
        .collect();
    // Assume each self-recursive call removed the parameters it forwards
    // to themselves, narrowing to those found unread until none drops out.
    let mut recursive = self_forwarded_parameters(name, body, declarations);
    let (removed, mut discounted) = loop {
        let (unread, discounted) = {
            let mut removals: BTreeMap<&str, &[ParamId]> = targets
                .iter()
                .filter_map(|&target| {
                    callees
                        .unit_removals(target)
                        .map(|(_, params)| (target, params))
                })
                .collect();
            if !recursive.is_empty() {
                removals.insert(name, recursive.as_slice());
            }
            let callee_removals = |callee: &str| removals.get(callee).copied();
            let nested_removals = |body: &str| nested.get(body).copied();
            let unread = |body: &MirFunction| {
                declaration.map_or_default(|declaration| {
                    unread_parameters_of(
                        name,
                        body,
                        declaration,
                        declarations,
                        &nested_removals,
                        &callee_removals,
                    )
                })
            };
            let view = without_removed_forwards(name, body, declarations, &callee_removals);
            let (unread, mut discounted): (_, Vec<(String, Vec<ParamId>)>) = match &view {
                Some((view, discounted)) => (
                    unread(view),
                    discounted
                        .iter()
                        .map(|callee| (callee.clone(), removals[callee.as_str()].to_vec()))
                        .collect(),
                ),
                None => (unread(body), Vec::new()),
            };
            for callee in &unread.member_callees {
                if !discounted.iter().any(|(seen, _)| seen == callee) {
                    let ids = removals[callee.as_str()].to_vec();
                    discounted.push((callee.clone(), ids));
                }
            }
            (unread.params, discounted)
        };
        let kept = recursive.len();
        recursive.retain(|id| unread.contains(id));
        if recursive.len() == kept {
            break (unread, discounted);
        }
    };
    let discounted = if removed.is_empty() {
        Vec::new()
    } else {
        for (body, ids) in nested {
            if (!ids.is_empty() || lifted_targets.contains(body) || full.contains(body))
                && !discounted.iter().any(|(callee, _)| callee == body)
            {
                discounted.push((body.to_string(), ids.to_vec()));
            }
        }
        discounted.sort();
        discounted
    };
    let argument_discounted: Vec<(String, Vec<VarId>)> = match &arguments_view {
        Some((_, callees)) if !removed_args.is_empty() || !removed.is_empty() => callees
            .iter()
            .map(|callee| {
                let slots = if callee == name {
                    removed_args.as_slice()
                } else {
                    argument_removals[callee.as_str()]
                };
                (callee.clone(), slots.to_vec())
            })
            .collect(),
        _ => Vec::new(),
    };
    if removed == function.removed_params
        && discounted == function.callee_removed_params
        && removed_args == function.removed_args
        && argument_discounted == function.callee_removed_args
    {
        return false;
    }
    function.removed_params = removed;
    function.callee_removed_params = discounted;
    function.removed_args = removed_args;
    function.callee_removed_args = argument_discounted;
    true
}

/// What [`unused_arguments_through_calls`] finds of a body's arguments.
pub struct ForwardedArguments {
    /// The arguments nothing in the body uses, ascending.
    pub unused: Vec<VarId>,
    /// The arguments every self-recursive call passes back at their own
    /// position, which the body uses nowhere else.
    pub recursive: Vec<VarId>,
    /// The body read with each call's operands for its callee's removed
    /// arguments gone, and the callees that discounted one; `None` when no
    /// call drops one ([`without_removed_argument_forwards`]).
    pub view: Option<(MirFunction, Vec<String>)>,
}

/// The arguments of `name`, the body `function`, nothing uses once its
/// calls pass none for their callees' removed arguments.
///
/// It is upstream's `identifyUnusedArguments` over the body its walk
/// callees first left: each direct call of another callee passes no
/// operand for the arguments `removals(callee)` names.
///
/// A self-recursive call is assumed to remove the arguments it passes back
/// at their own position ([`self_forwarded_arguments`]), and the
/// assumption narrows to those found unused until none drops out, as
/// upstream's walk reads a recursive generator (`isRecursive`).
pub fn unused_arguments_through_calls<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removals: &dyn Fn(&str) -> Option<&'a [VarId]>,
) -> ForwardedArguments {
    let mut recursive = self_forwarded_arguments(name, function, declarations);
    loop {
        let callee_removals = |callee: &str| {
            if callee == name {
                (!recursive.is_empty()).then_some(recursive.as_slice())
            } else {
                removals(callee)
            }
        };
        let view = without_removed_argument_forwards(function, declarations, &callee_removals);
        let source = view.as_ref().map_or(function, |(view, _)| view);
        let unused = unused_arguments(name, source, declarations);
        let kept = recursive.len();
        recursive.retain(|slot| unused.contains(slot));
        if recursive.len() == kept {
            return ForwardedArguments {
                unused,
                recursive,
                view,
            };
        }
    }
}

/// The clone of a function without its unused arguments, and the calls
/// rewritten to name it ([`clone_generator`]).
pub(super) struct ClonedGenerator {
    /// The clone's name.
    pub name: String,
    /// Whether the clone joined the program, as its last function.
    pub added: bool,
    /// The rows of the bodies whose calls now name it.
    pub rewritten: Vec<usize>,
}

/// Add to the program `functions`, so `declarations`, the clone of the
/// function at `row` without the arguments its run removed, upstream's
/// `_REMOVED_ARG` generator, unless `rows`, the program's function rows,
/// already name it, and rewrite every direct call of the function in the
/// body of the function and of each row of `callers` to call the clone and
/// pass no operand for them
/// ([`mojito_mir::mir::rewrite_removed_argument_calls`]), the module
/// initializer's included. `None` when the run removed none.
///
/// A later run of the pass rewrites the calls a pass made since, of a
/// function value it folded, as upstream's pass updates every caller each
/// time it runs; the function's record then keeps the arguments its clone
/// removed ([`remove_unused_params`]).
///
/// The clone takes the record the run made of the generator without those
/// arguments, its removed parameters and the callee removals they relied
/// on, and removes no argument itself until a later run over it does; a
/// call rewritten to name it relies on its removals where it relied on
/// the function's. The function stays the full generator, whose every
/// argument and parameter a function value, a closure, or a call no
/// rewrite fits keeps, until `eliminate-dead-symbols` finds nothing names
/// it.
pub(super) fn clone_generator(
    row: usize,
    rows: &HashMap<String, usize>,
    callers: &[usize],
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
) -> Option<ClonedGenerator> {
    let (name, function) = &functions[row];
    if function.removed_args.is_empty() || name == MODULE_INITIALIZER {
        return None;
    }
    let clone = mojito_symbol::symbol::removed_argument_symbol(name);
    let added = !rows.contains_key(&clone);
    let name = name.clone();
    let slots = function.removed_args.clone();
    let declaration = declarations.function(&name)?.clone();
    if added {
        let (_, cloned) = removed_argument_clone(&clone, function, &declaration, &slots);
        declarations.functions.push(cloned);
    }
    let removed = |callee: &str| (callee == name).then_some(slots.as_slice());
    let mut rewritten = Vec::new();
    for at in callers.iter().copied().chain(std::iter::once(row)) {
        let (caller, body) = &mut functions[at];
        let module_scope = caller == MODULE_INITIALIZER;
        if !rewrite_removed_argument_calls(body, declarations, &removed, module_scope).is_empty()
            && !rewritten.contains(&at)
        {
            retarget_removals(body, &name, &clone);
            rewritten.push(at);
        }
    }
    if added {
        let (mut body, _) = removed_argument_clone(&clone, &functions[row].1, &declaration, &slots);
        retarget_removals(&mut body, &name, &clone);
        functions.push((clone.clone(), body));
    }
    Some(ClonedGenerator {
        name: clone,
        added,
        rewritten,
    })
}

/// The compile-time parameters of `name` that every call of `name` in the
/// body `function`, direct, a resolved method call, a resolved operator, or
/// a subscript read, supplies as the parameter itself, a method's struct's
/// included when the call's receiver, a value's or a static call's spelled
/// one, spells them so (`Self`, `Grid[n]`, `S[Self.n]`); none when `name`
/// never calls itself.
fn self_forwarded_parameters(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<ParamId> {
    let addresses = operand_addresses(function, declarations);
    let mut forwarded = None;
    self_forwards(
        name,
        (function, &addresses),
        &function.body,
        declarations,
        &mut forwarded,
    );
    forwarded.unwrap_or_default()
}

/// The parameters of `name`, the lowered body `function`, by index, that
/// every call of `name` in it ([`SelfCall::of`]) passes back at their own
/// position: the operand bound to the parameter holds it as the body
/// received it ([`parameter_views`]). None when `name` never calls itself,
/// or calls itself through a spread, which binds as many parameters as its
/// pack holds.
fn self_forwarded_arguments(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<VarId> {
    let Some(declaration) = declarations.function(name) else {
        return Vec::new();
    };
    let views = parameter_views(function);
    let mut forwarded = None;
    self_argument_forwards(
        name,
        declaration,
        function.entry_regs.len(),
        &function.body,
        &views,
        &mut forwarded,
    );
    forwarded.unwrap_or_default()
}

/// Whether the function so declared has a parameter a call of it may pass
/// on: a runtime argument, a receiver, or a compile-time parameter of its
/// own or, as a method, its struct's; or is nested in another, whose
/// parameters it may read, or is lifted and declares binders, which its
/// application binds.
fn has_parameters(declaration: &MirFunctionDeclaration, declarations: &MirDeclarations) -> bool {
    declaration.has_receiver
        || !declaration.param_names.is_empty()
        || declaration.enclosing.is_some()
        || (declaration.argument_binders().next().is_some()
            && mojito_symbol::symbol::lifted_owner(&declaration.lowered_name).is_some())
        || declaration.argument_binders().any(|decl| {
            mojito_symbol::symbol::owns_binder(&declaration.lowered_name, &decl.id().owner)
        })
        || !method_owner_params(&declaration.lowered_name, declarations).is_empty()
}

/// Make the clone of the package body `name`, `function` as the pass's run
/// at the package seam left it, without the arguments the run removed:
/// register its declaration with the package, rewrite the body's own
/// self-calls to name it, and return its body, as [`clone_generator`] does
/// at the program seam. `None` when the run removed none.
///
/// Upstream's `RemoveUnusedParams` treats a generator the module
/// materialized from a package like its own: a call of it, from the
/// program or another package body, names its `_REMOVED_ARG` clone
/// ([`rewrite_package_calls`]).
pub(super) fn package_clone(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    package: &PackageBodies,
) -> Option<MirFunction> {
    if function.removed_args.is_empty() || name == MODULE_INITIALIZER {
        return None;
    }
    let clone = mojito_symbol::symbol::removed_argument_symbol(name);
    let slots = function.removed_args.clone();
    let declaration = declarations.function(name)?.clone();
    let (_, cloned) = removed_argument_clone(&clone, function, &declaration, &slots);
    package.register_clone(cloned);
    let removed = |callee: &str| (callee == name).then_some(slots.as_slice());
    if !rewrite_removed_argument_calls(function, declarations, &removed, false).is_empty() {
        retarget_removals(function, name, &clone);
    }
    let (mut body, _) = removed_argument_clone(&clone, function, &declaration, &slots);
    retarget_removals(&mut body, name, &clone);
    Some(body)
}

/// Rewrite every direct call in `function`, the body `caller`, of a
/// package callee whose run removed an argument to call its clone and pass
/// no operand for it ([`Callees::package_clone_removals`]), as upstream's
/// `RemoveUnusedParams` updates every caller; returns whether it rewrote
/// one. The module initializer keeps its slots, which are the module's
/// bindings.
pub(super) fn rewrite_package_calls(
    caller: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
) -> bool {
    let rewritten = rewrite_removed_argument_calls(
        function,
        declarations,
        &|callee| callees.package_clone_removals(callee),
        caller == MODULE_INITIALIZER,
    );
    for callee in &rewritten {
        let clone = mojito_symbol::symbol::removed_argument_symbol(callee);
        retarget_removals(function, callee, &clone);
    }
    !rewritten.is_empty()
}

/// Retarget the removals `body` relied on of the generator `name` to its
/// clone `clone`, whose calls replaced the generator's: its removed
/// parameters join the clone's snapshot entry, and its removed arguments,
/// which no call passes any more, leave.
fn retarget_removals(body: &mut MirFunction, name: &str, clone: &str) {
    body.callee_removed_args
        .retain(|(callee, _)| callee != name);
    let Some(at) = body
        .callee_removed_params
        .iter()
        .position(|(callee, _)| callee == name)
    else {
        return;
    };
    let (_, ids) = body.callee_removed_params.remove(at);
    match body
        .callee_removed_params
        .binary_search_by(|(callee, _)| callee.as_str().cmp(clone))
    {
        Ok(at) => {
            let held = &mut body.callee_removed_params[at].1;
            held.extend(ids);
            held.sort_by_key(|id| id.slot);
            held.dedup();
        }
        Err(at) => body
            .callee_removed_params
            .insert(at, (clone.to_string(), ids)),
    }
}

/// The callee of each call, resolved method call, subscript call,
/// resolved operator, and iteration step in `block` and their regions.
fn call_targets<'a>(block: &'a MirBlock, targets: &mut BTreeSet<&'a str>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::Call { func, .. } => {
                targets.insert(&func.0);
            }
            MirInstr::MethodCall {
                resolved: Some(target),
                ..
            }
            | MirInstr::BinOp {
                resolved: Some(target),
                ..
            } => {
                targets.insert(target);
            }
            MirInstr::CallParam { callee, .. } => {
                targets.insert(&callee.requirement);
            }
            _ => {
                if let Some(call) = instruction_subscript_call(instruction) {
                    targets.insert(&call.target);
                }
            }
        }
        for region in instruction_regions(instruction) {
            call_targets(region, targets);
        }
    }
}

/// Each nested function `block` and their regions name: `called` by a
/// direct call, `valued` by a closure or a function value.
fn nested_bodies<'a>(
    block: &'a MirBlock,
    declarations: &MirDeclarations,
    called: &mut BTreeSet<&'a str>,
    valued: &mut BTreeSet<&'a str>,
) {
    for instruction in &block.instrs {
        let (body, by_call) = match &**instruction {
            MirInstr::Call { func, .. } => (Some(func.0.as_str()), true),
            MirInstr::MakeClosure { function, .. }
            | MirInstr::Const {
                k: Const::Function(function) | Const::FunctionInstance { function, .. },
                ..
            } => (Some(function.as_str()), false),
            _ => (None, false),
        };
        if let Some(body) = body
            && declarations
                .function(body)
                .is_some_and(|declaration| declaration.enclosing.is_some())
        {
            let bodies: &mut BTreeSet<&'a str> = if by_call { called } else { valued };
            bodies.insert(body);
        }
        for region in instruction_regions(instruction) {
            nested_bodies(region, declarations, called, valued);
        }
    }
}

/// Narrow `forwarded` to the parameters each call of `name`, the body
/// `function`, in `block` and their regions supplies as themselves
/// ([`self_forwarded_parameters`]); the first call sets it. A call
/// supplies a parameter by an explicit argument or, inferred, by its
/// `instantiated_args` entry when those align with the callee's binders.
fn self_forwards(
    name: &str,
    (function, addresses): (&MirFunction, &OperandAddresses),
    block: &MirBlock,
    declarations: &MirDeclarations,
    forwarded: &mut Option<Vec<ParamId>>,
) {
    for instruction in &block.instrs {
        let call = match &**instruction {
            MirInstr::Call {
                func,
                args,
                param_arg_regs,
                instantiated_args,
                receiver,
                ..
            } if func.0 == name => declarations.function(name).map(|callee| {
                // A call of a method passes its receiver as operand 0.
                let receiver = receiver.as_ref().or_else(|| {
                    args.first()
                        .filter(|_| mojito_mir::mir::passes_receiver(callee))
                        .and_then(|recv| {
                            addresses
                                .operands(instruction)
                                .positional
                                .first()
                                .copied()
                                .flatten()
                                .and_then(|place| place.storage_ty(&function.var_tys))
                                .or_else(|| function.reg_types.get(&recv.0))
                        })
                });
                (
                    std::borrow::Cow::Borrowed(callee.param_decls.as_slice()),
                    param_arg_regs.as_slice(),
                    instantiated_args.as_slice(),
                    receiver,
                )
            }),
            MirInstr::MethodCall {
                recv,
                resolved: Some(target),
                param_arg_regs,
                param_decls,
                instantiated_args,
                ..
            } if target == name => {
                let receiver = receiver_type(function, addresses, instruction, *recv);
                Some((
                    std::borrow::Cow::Borrowed(param_decls.as_slice()),
                    param_arg_regs.as_slice(),
                    instantiated_args.as_slice(),
                    receiver,
                ))
            }
            MirInstr::BinOp {
                op,
                a,
                resolved: Some(target),
                ..
            } if target == name && operator_method(*op).is_some() => Some((
                std::borrow::Cow::Borrowed(&[][..]),
                &[][..],
                &[][..],
                function.reg_types.get(&a.0),
            )),
            MirInstr::Index {
                base: object,
                call: Some(call),
                ..
            }
            | MirInstr::MultiIndex {
                object,
                call: Some(call),
                ..
            } if call.target == name => {
                let receiver = receiver_type(function, addresses, instruction, *object);
                Some((
                    std::borrow::Cow::Borrowed(call.param_decls.as_slice()),
                    call.param_arg_regs.as_slice(),
                    call.instantiated_args.as_slice(),
                    receiver,
                ))
            }
            _ => None,
        };
        if let Some((decls, arguments, instantiated, receiver)) = call {
            let mut itself: Vec<ParamId> = supplied_parameter_arguments(&decls, arguments)
                .into_iter()
                .filter(|(decl, argument)| {
                    argument.expr.as_ref().is_some_and(|expr| {
                        matches!(expr.kind(), ParamKind::DeclRef(reference) if reference.id == *decl.id())
                    })
                })
                .map(|(decl, _)| decl.id().clone())
                .collect();
            if instantiated.len() == decls.len() {
                itself.extend(
                    decls
                        .iter()
                        .zip(instantiated)
                        .filter(|(decl, argument)| names_parameter(argument, decl))
                        .map(|(decl, _)| decl.id().clone()),
                );
            }
            itself.extend(receiver.map_or_else(Vec::new, |receiver| {
                receiver_forwarded_owner_params(name, receiver, declarations)
            }));
            // A parameter both spelled and inferred is supplied once.
            let mut seen = BTreeSet::new();
            itself.retain(|id| seen.insert(id.clone()));
            match forwarded {
                Some(ids) => ids.retain(|id| itself.contains(id)),
                None => *forwarded = Some(itself),
            }
        }
        for region in instruction_regions(instruction) {
            self_forwards(name, (function, addresses), region, declarations, forwarded);
        }
    }
}

/// The type of the receiver `recv` a method call or subscript read passes:
/// that of the storage its operand addresses, the referent of the
/// `!lit.ref` upstream's call types its receiver with, else the register's.
fn receiver_type<'a>(
    function: &'a MirFunction,
    addresses: &'a OperandAddresses,
    instruction: &'a MirInstr,
    recv: Reg,
) -> Option<&'a Ty> {
    addresses
        .operands(instruction)
        .receiver
        .and_then(|place| place.storage_ty(&function.var_tys))
        .or_else(|| function.reg_types.get(&recv.0))
}

/// The parameters of the struct whose method `name` is that a call of
/// `name` on a `receiver` of that type passes as themselves: each the
/// receiver's argument at it names, every one when the receiver is `Self`.
fn receiver_forwarded_owner_params(
    name: &str,
    receiver: &Ty,
    declarations: &MirDeclarations,
) -> Vec<ParamId> {
    let receiver = match receiver.kind() {
        TyKind::Ref(reference) => &reference.referent,
        _ => receiver,
    };
    let Some((struct_name, arguments)) = receiver.kind().as_non_simd_struct() else {
        return Vec::new();
    };
    if mojito_symbol::symbol::split_method_symbol(name)
        .is_none_or(|(owner, _)| owner != *struct_name)
    {
        return Vec::new();
    }
    let decls = method_owner_params(name, declarations);
    if arguments.len() != decls.len() {
        return Vec::new();
    }
    decls
        .iter()
        .zip(arguments)
        .filter(|(decl, argument)| names_parameter(argument, decl))
        .map(|(decl, _)| decl.id().clone())
        .collect()
}

/// Whether the argument `argument` is the parameter `decl`
/// itself.
fn names_parameter(argument: &TyArg, decl: &ParamDecl) -> bool {
    let id = decl.id();
    match argument {
        TyArg::Ty(ty) => matches!(ty.kind(), TyKind::Param { binder, .. } if binder.id == *id),
        TyArg::Origin(mojito_types::origin::Origin::Param(origin), ..) => {
            matches!(decl, ParamDecl::Origin { origin: declared, .. } if declared == origin)
        }
        TyArg::Origin(..) => false,
        value @ TyArg::Val(_) => match value.as_decl_ref() {
            Some(binder) => binder.id == *id,
            None => decl
                .pack_value()
                .is_some_and(|pack| value.as_value() == Some(&pack)),
        },
    }
}

/// Narrow `forwarded` to the parameters of `name`, declared with
/// `n_params` of them, each call of `name` in `block` and their regions
/// passes back at their own position ([`self_forwarded_arguments`]), by
/// the parameter each register holds as received, `views`; the first call
/// sets it.
fn self_argument_forwards(
    name: &str,
    declaration: &MirFunctionDeclaration,
    n_params: usize,
    block: &MirBlock,
    views: &HashMap<u32, VarId>,
    forwarded: &mut Option<Vec<VarId>>,
) {
    let itself = |parameter: VarId, reg: Reg| views.get(&reg.0) == Some(&parameter);
    for instruction in &block.instrs {
        if let Some(call) = SelfCall::of(name, declaration, instruction) {
            let passed: Vec<VarId> = (0..n_params as VarId)
                .filter(|&parameter| {
                    if call.spread {
                        return false;
                    }
                    if declaration.has_receiver && parameter == 0 {
                        return call.receiver.is_some_and(|recv| itself(parameter, recv));
                    }
                    let positional =
                        removed_argument_operands(declaration, &[parameter], call.args.len());
                    positional.len() == 1
                        && positional
                            .iter()
                            .all(|&index| itself(parameter, call.args[index]))
                })
                .collect();
            match forwarded {
                Some(parameters) => parameters.retain(|parameter| passed.contains(parameter)),
                None => *forwarded = Some(passed),
            }
        }
        for region in instruction_regions(instruction) {
            self_argument_forwards(name, declaration, n_params, region, views, forwarded);
        }
    }
}

/// The runtime operands a call of a function passes it.
struct SelfCall {
    receiver: Option<Reg>,
    args: Vec<Reg>,
    /// Whether the call spreads a pack, which binds as many parameters as
    /// it holds.
    spread: bool,
}

impl SelfCall {
    /// The operands `instruction` passes `name`, so declared, if it calls
    /// it: a direct call, whose operand 0 is the receiver of a method
    /// ([`mojito_mir::mir::passes_receiver`]), a resolved method call, a
    /// resolved operator, whose left operand is the receiver, or a
    /// subscript read of its accessor.
    fn of(
        name: &str,
        declaration: &MirFunctionDeclaration,
        instruction: &MirInstr,
    ) -> Option<Self> {
        let calls = match instruction {
            MirInstr::Call { func, .. } => func.0 == name,
            MirInstr::MethodCall {
                resolved: Some(target),
                ..
            } => target == name,
            MirInstr::BinOp {
                op,
                a,
                b,
                resolved: Some(target),
                ..
            } => {
                return (target == name && operator_method(*op).is_some()).then(|| Self {
                    receiver: Some(*a),
                    args: vec![*b],
                    spread: false,
                });
            }
            MirInstr::Index {
                call: Some(call), ..
            }
            | MirInstr::MultiIndex {
                call: Some(call), ..
            } => call.target == name,
            _ => false,
        };
        if !calls {
            return None;
        }
        let mut call = Self {
            receiver: None,
            args: Vec::new(),
            spread: matches!(
                instruction,
                MirInstr::Call {
                    spread: Some(_),
                    ..
                } | MirInstr::MethodCall {
                    spread: Some(_),
                    ..
                } | MirInstr::CallParam {
                    spread: Some(_),
                    ..
                }
            ),
        };
        for operand in call_operands(instruction) {
            match operand.slot {
                OperandSlot::Receiver => call.receiver = Some(operand.reg),
                OperandSlot::Positional(_) | OperandSlot::Index => call.args.push(operand.reg),
                OperandSlot::Keyword(_) | OperandSlot::Callee | OperandSlot::Value => {}
            }
        }
        if matches!(instruction, MirInstr::Call { .. })
            && mojito_mir::mir::passes_receiver(declaration)
            && !call.args.is_empty()
        {
            call.receiver = Some(call.args.remove(0));
        }
        Some(call)
    }
}

/// The parameter, by index, each register of the lowered body `function`
/// holds as the body received it: its entry register, a pointer conversion
/// or bitcast of one, or a load of the allocation it spills into
/// ([`parameter_spills`]).
///
/// These are the forwards of a parameter upstream's `RemoveUnusedParams`
/// sees a self-recursive call pass back (`isRecursive`), and the chain
/// each leaves goes with the operand once the rewritten call passes none.
fn parameter_views(function: &MirFunction) -> HashMap<u32, VarId> {
    let mut views: HashMap<u32, VarId> = function
        .entry_regs
        .iter()
        .enumerate()
        .map(|(parameter, reg)| (reg.0, parameter as VarId))
        .collect();
    let spills = parameter_spills(function, &views);
    view_chains(&function.body, &spills, &mut views);
    views
}

/// Each allocation of the lowered body `function` that holds an entry
/// register's parameter, of those `entries` maps, throughout: the entry's
/// store is its one store, and every other read of it a load.
fn parameter_spills(function: &MirFunction, entries: &HashMap<u32, VarId>) -> HashMap<u32, VarId> {
    #[derive(Default)]
    struct Uses {
        allocations: HashSet<u32>,
        stores: HashMap<u32, Vec<Reg>>,
        loads: HashMap<u32, u32>,
        reads: HashMap<u32, u32>,
    }
    fn walk(block: &MirBlock, uses: &mut Uses) {
        let mut operands = Vec::new();
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::StackAllocation { dest, .. } => {
                    uses.allocations.insert(dest.0);
                }
                MirInstr::PopStore { value, pointer } => {
                    uses.stores.entry(pointer.0).or_default().push(*value);
                }
                MirInstr::PopLoad { pointer, .. } => {
                    *uses.loads.entry(pointer.0).or_default() += 1;
                }
                _ => {}
            }
            // A lifetime marker reads nothing of its allocation.
            if mojito_mir::mir::lifetime_marker_values(instruction).is_none() {
                mojito_mir::mir::verify::instruction_operand_regs(instruction, &mut operands);
            }
            for region in instruction_regions(instruction) {
                walk(region, uses);
            }
        }
        operands.extend(terminator_regs(&block.term));
        for reg in operands {
            *uses.reads.entry(reg.0).or_default() += 1;
        }
    }
    let mut uses = Uses::default();
    walk(&function.body, &mut uses);
    uses.stores
        .iter()
        .filter_map(|(&allocation, stored)| {
            let [value] = stored.as_slice() else {
                return None;
            };
            let loads = uses.loads.get(&allocation).copied().unwrap_or(0);
            (uses.allocations.contains(&allocation)
                && uses.reads.get(&allocation) == Some(&(loads + 1)))
            .then(|| {
                entries
                    .get(&value.0)
                    .map(|&parameter| (allocation, parameter))
            })
            .flatten()
        })
        .collect()
}

/// Add to `views` each register `block` and their regions define as a view
/// of one it holds ([`parameter_views`]), by the parameter `spills` says
/// each spill allocation holds.
fn view_chains(block: &MirBlock, spills: &HashMap<u32, VarId>, views: &mut HashMap<u32, VarId>) {
    for instruction in &block.instrs {
        let view = match &**instruction {
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } => {
                views.get(&value.0).map(|&parameter| (*dest, parameter))
            }
            MirInstr::PopLoad { dest, pointer } => {
                spills.get(&pointer.0).map(|&parameter| (*dest, parameter))
            }
            _ => None,
        };
        if let Some((dest, parameter)) = view {
            views.insert(dest.0, parameter);
        }
        for region in instruction_regions(instruction) {
            view_chains(region, spills, views);
        }
    }
}
