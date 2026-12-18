//! `dead-argument-elimination`, upstream's `DeadArgumentElimination`.
//!
//! It runs over the concrete functions once they are inlined and folded:
//! each `kgen.func` that nothing but its `kgen.call`s names loses the
//! arguments nothing uses, and its calls the operands for them.
//!
//! One survey of the call graph decides every argument (upstream's
//! `surveyFunction`), as MIR's pass of the name does, which says where the
//! two leave upstream's:
//!
//! - an op that is not pure ([`Effects::speculatable`] of its
//!   [`op_effects`]), or a terminator, uses what it reads;
//! - a pure op uses nothing: the readers of its results decide;
//! - a call uses an operand when its callee's argument is live.
//!
//! An argument is live when some use of it is, so one that functions on a
//! cycle only pass to each other is dead. The pure ops computed from a dead
//! argument go with it; what computed a caller's dropped operand stays, for
//! LLVM to remove.
//!
//! A function's signature and every call of it change together, as
//! [`verify_symbol_uses`](crate::kgen::call::verify_symbol_uses) holds each
//! call to its callee's. Upstream builds each call anew; here the call is
//! edited in place, so it keeps its location and its results' names.

use std::collections::{BTreeMap, HashMap, HashSet};

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::LinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HSet;
use pliron::value::{Use, Value};

use mojito_common::timing;
use mojito_mir::mir::{MODULE_INITIALIZER, declaration_without_arguments};

use super::symbol_uses::{ModuleSymbols, SymbolUses};
use crate::effects::op_effects;
use crate::export::export_function_declaration;
use crate::kgen::call::{ATTR_KEY_CALLEE, CallOp, FuncSymbolAttr};
use crate::kgen::decl::{import_declaration, passes_byref_result};
use crate::kgen::ops::{FuncOp, Signature};
use crate::lit::structs::export_struct;
use crate::lit::traits::export_trait;
use crate::mojito::FnDeclAttr;
use crate::types::ExportContext;

#[cfg(doc)]
use mojito_mir::mir::core::Effects;

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "dead-argument-elimination";

/// `dead-argument-elimination` over a `builtin.module`.
///
/// `main`, the module initializer, an exported symbol, and a function
/// anything but a `kgen.call` names, or the module initializer calls, keep
/// their signatures. So does each `byref_result` input, which a call passes
/// apart from its arguments.
#[derive(Debug, Default, Clone)]
pub struct DeadArgumentEliminationPass {
    exports: Vec<String>,
}

impl DeadArgumentEliminationPass {
    /// The pass over a module exporting `exports` beside its entry roots.
    pub fn new(exports: &[String]) -> Self {
        Self {
            exports: exports.to_vec(),
        }
    }
}

impl Pass for DeadArgumentEliminationPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let symbols = ModuleSymbols::of(ctx, module)?;
        let (reducible, calls) = call_graph(ctx, &symbols, &self.exports)?;
        let dead = survey(ctx, &symbols, &reducible);
        let params = ExportContext::default();
        let mut reductions = HashMap::new();
        for (name, arguments) in &dead {
            let reduction = Reduction::of(ctx, &params, reducible[name].func, arguments)?;
            reductions.insert(*name, reduction);
        }
        for (callee, call) in calls {
            if let Some(reduction) = reductions.get(callee) {
                call.drop_arguments(ctx, &reduction.positions, reduction.declared);
            }
        }
        for arguments in dead.values() {
            erase_computed(ctx, &arguments.computed);
        }
        let removed: usize = reductions
            .values()
            .map(|reduction| reduction.positions.len())
            .sum();
        timing::count("dead_arguments", removed as u64);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(removed > 0);
        for Reduction {
            func,
            positions,
            declared,
            extra,
        } in reductions.into_values()
        {
            func.drop_parameters(ctx, &positions, declared, extra)?;
        }
        Ok(result)
    }
}

/// A function that may lose arguments.
struct Reducible {
    func: FuncOp,
    /// How many arguments its calls pass it, its first inputs.
    arguments: usize,
}

/// The dead arguments of one function.
#[derive(Default)]
struct DeadArguments {
    /// Their positions among its inputs and its calls' operands, ascending.
    positions: Vec<usize>,
    /// The pure ops computed from one.
    computed: Vec<Ptr<Operation>>,
}

/// A function's signature without its dead arguments.
struct Reduction {
    func: FuncOp,
    positions: Vec<usize>,
    declared: TypeHandle,
    extra: FnDeclAttr,
}

impl Reduction {
    fn of(
        ctx: &Context,
        params: &ExportContext,
        func: FuncOp,
        arguments: &DeadArguments,
    ) -> Result<Self> {
        let op = func.get_operation();
        let signature = Signature::of(ctx, op)?;
        let Some(declaration) = export_function_declaration(ctx, params, op, &signature)? else {
            return input_err!(
                func.loc(ctx),
                "`{}` loses an argument no declaration declares",
                signature.symbol
            );
        };
        let slots: Vec<u32> = arguments
            .positions
            .iter()
            .map(|&position| position as u32)
            .collect();
        let reduced = declaration_without_arguments(&declaration, &slots);
        let (declared, extra) = import_declaration(ctx, &reduced)?;
        Ok(Self {
            func,
            positions: arguments.positions.clone(),
            declared: declared.func_type_generator,
            extra,
        })
    }
}

/// Each `kgen.call` of a module, with the symbol it calls.
type Calls<'s> = Vec<(&'s str, CallOp)>;

/// The functions of `symbols` that may lose arguments, by name, and every
/// call: upstream's `markLiveMaybeIndirectCalled`, which reads the symbols
/// each op but a call holds.
fn call_graph<'s>(
    ctx: &Context,
    symbols: &'s ModuleSymbols,
    exports: &[String],
) -> Result<(HashMap<&'s str, Reducible>, Calls<'s>)> {
    let names = symbols.functions.iter().map(|(name, _)| name.as_str());
    let mut uses = SymbolUses::new(ctx, names);
    let mut kept: HashSet<&str> = ["main", MODULE_INITIALIZER]
        .into_iter()
        .chain(exports.iter().map(String::as_str))
        .collect();
    for (name, func) in &symbols.functions {
        let before = uses.calls.len();
        uses.function(*func)?;
        if name == MODULE_INITIALIZER {
            kept.extend(uses.calls[before..].iter().map(|(callee, _)| *callee));
        }
    }
    for (_, structure) in &symbols.structs {
        let declaration = export_struct(ctx, &uses.params, *structure)?;
        uses.structure(&declaration);
    }
    for declaration in &symbols.traits {
        let declaration = export_trait(ctx, &uses.params, *declaration)?;
        uses.trait_declaration(&declaration);
    }
    kept.extend(uses.referenced);
    kept.extend(uses.named);
    let reducible = symbols
        .functions
        .iter()
        .filter(|(name, _)| !kept.contains(name.as_str()))
        .filter_map(|(name, func)| {
            let declared = func.declared(ctx)?;
            let inputs = func.body(ctx).deref(ctx).get_num_arguments();
            let arguments = inputs - usize::from(passes_byref_result(ctx, declared));
            Some((
                name.as_str(),
                Reducible {
                    func: *func,
                    arguments,
                },
            ))
        })
        .collect();
    Ok((reducible, uses.calls))
}

/// An argument: its function, and its position among that function's inputs
/// and its calls' operands.
type Argument<'s> = (&'s str, usize);

/// What an argument no op certainly uses reaches.
#[derive(Default)]
struct Reached<'s> {
    passed: Vec<Argument<'s>>,
    computed: Vec<Ptr<Operation>>,
}

/// The dead arguments of the functions `reducible` holds, by function, in
/// name order: every other argument of the module is live.
fn survey<'s>(
    ctx: &Context,
    symbols: &'s ModuleSymbols,
    reducible: &HashMap<&'s str, Reducible>,
) -> BTreeMap<&'s str, DeadArguments> {
    let mut maybe_live: BTreeMap<Argument<'s>, Reached<'s>> = BTreeMap::new();
    let mut live = Vec::new();
    for (name, _) in &symbols.functions {
        let Some(function) = reducible.get(name.as_str()) else {
            continue;
        };
        let block = function.func.body(ctx);
        for position in 0..function.arguments {
            let argument = (name.as_str(), position);
            let entry = block.deref(ctx).get_argument(position);
            match reached(ctx, entry, reducible) {
                Some(reached) => {
                    maybe_live.insert(argument, reached);
                }
                None => live.push(argument),
            }
        }
    }
    let mut passers: HashMap<Argument<'s>, Vec<Argument<'s>>> = HashMap::new();
    for (&passer, reached) in &maybe_live {
        for &argument in &reached.passed {
            passers.entry(argument).or_default().push(passer);
        }
    }
    while let Some(argument) = live.pop() {
        for passer in passers.remove(&argument).unwrap_or_default() {
            if maybe_live.remove(&passer).is_some() {
                live.push(passer);
            }
        }
    }
    let mut dead: BTreeMap<&'s str, DeadArguments> = BTreeMap::new();
    for ((name, position), reached) in maybe_live {
        let function = dead.entry(name).or_default();
        function.positions.push(position);
        function.computed.extend(reached.computed);
    }
    dead
}

/// What `entry` reaches through pure ops; `None` when one of its uses is
/// live.
fn reached<'s>(
    ctx: &Context,
    entry: Value,
    reducible: &HashMap<&'s str, Reducible>,
) -> Option<Reached<'s>> {
    let mut reached = Reached::default();
    let mut visited = HSet::default();
    let mut pending = vec![entry];
    while let Some(value) = pending.pop() {
        for using in value.uses(ctx) {
            let op = using.user_op();
            if let Some(argument) = passed_argument(ctx, &using, reducible) {
                reached.passed.push(argument);
                continue;
            }
            let op_ref = op.deref(ctx);
            let terminator = op_ref.get_next().is_none();
            if terminator || op_ref.num_regions() > 0 || !op_effects(ctx, op).speculatable() {
                return None;
            }
            if visited.insert(op) {
                reached.computed.push(op);
                pending.extend(op_ref.results());
            }
        }
    }
    Some(reached)
}

/// The argument of a function `reducible` holds that the call making `using`
/// passes; `None` for any other op, callee, and operand.
fn passed_argument<'s>(
    ctx: &Context,
    using: &Use<Value>,
    reducible: &HashMap<&'s str, Reducible>,
) -> Option<Argument<'s>> {
    let op = using.user_op();
    if !Operation::is_op::<CallOp>(op, ctx) {
        return None;
    }
    let op = op.deref(ctx);
    let callee = op.attributes.get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE)?;
    let (&name, function) = reducible.get_key_value(callee.symbol.as_str())?;
    let position = using.find_index(ctx);
    (position < function.arguments).then_some((name, position))
}

/// Erase the ops `computed`, each after the ones reading its results, which
/// are all among them: one reached from two arguments is named twice.
fn erase_computed(ctx: &mut Context, computed: &[Ptr<Operation>]) {
    let mut left: HSet<Ptr<Operation>> = computed.iter().copied().collect();
    let mut pending = computed.to_vec();
    while let Some(&op) = pending.last() {
        let readers: Vec<Ptr<Operation>> = if left.contains(&op) {
            op.deref(ctx).uses().map(|using| using.user_op()).collect()
        } else {
            pending.pop();
            continue;
        };
        if readers.is_empty() {
            pending.pop();
            left.remove(&op);
            Operation::erase(op, ctx);
        } else {
            pending.extend(readers);
        }
    }
}
