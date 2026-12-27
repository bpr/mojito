//! `remove-unused-params`: upstream's `RemoveUnusedParams`
//! (`lib/Transforms/RemoveUnusedParams.cpp`), which opens each round of its
//! pre-elaboration pipeline, over a module's `kgen.generator` ops.
//!
//! - **The walk** is the call graph's strongly connected components
//!   bottom-up ([`super::callee_reads::followed_callees`]), along the calls of a
//!   generator that has a parameter a call may pass on
//!   ([`has_parameters`]). A callee on a cycle has no removals a caller
//!   reads, as upstream's walk reads none.
//! - **Each generator** records on its `mojito.body` the arguments its body
//!   never uses (upstream's `identifyUnusedArguments`,
//!   [`identify_unused_arguments`]), and the compile-time parameters its
//!   body and signature never read once those are gone
//!   ([`ReducedBody::unread_parameters`]), each with the removals of the
//!   callees it reads through at hand, and the callees whose removals it
//!   relied on.
//! - **Each generator that removed an argument** gains its clone without them
//!   (`_REMOVED_ARG`, here `$REMOVED$ARG`), and every direct call of it, its
//!   own included, calls the clone and passes no operand for them, what only
//!   computed one erased ([`retarget_calls`]). The generator stays, every
//!   argument included, for a function value or any other use, until
//!   `eliminate-dead-symbols` finds nothing names it.
//!
//! The driver's census closures read a callee's parameter removals only for the
//! callees the body calls or whose lifecycle member it runs, and a nested or
//! lifted body's for those it names, a nested body a closure or function value
//! names reading every binder when it removed an argument
//! ([`ReducedBody::named_bodies`]).
//!
//! The module's own generators alone are walked, but before each one's run, the
//! module initializer's included, each direct call of a package callee whose
//! own run of the pass removed an argument is rewritten to call the package's
//! clone ([`PackageSeam`]), as upstream rewrites a program's call of a
//! package's `ignores` to `ignores_REMOVED_ARG`, reading the callee's removals
//! as its own finish staged them. A module holding the one package body a
//! finish runs the pipeline over ([`SeamCaller::PackageBody`]) reads its
//! package callees' removals in its census too, and its clone is handed over
//! rather than kept ([`RemoveUnusedParamsRun::clone`]): the package registers
//! its declaration, and the clone is finished from the next pass on first use.

use mojito_ast::ast::InfixOp;
use mojito_symbol::symbol::{MODULE_INITIALIZER, removed_argument_symbol};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{Use, Value};

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::{Declarations, receiver_value_ty};
use mojito_types::param_expr::ParamId;
use mojito_types::types::Ty;

use crate::call_bindings::{
    addressed_operand, by_address_parameter, by_address_receiver, passes_receiver,
};
use crate::export::{binary_operator, body_removals, export_function_declaration};
use crate::import::{STD_PACKAGE, param_id as record_param};
use crate::kgen::call::{CallOp, CallOpInterface, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::decl::import_declaration;
use crate::kgen::module::declare_package_function;
use crate::kgen::ops::{GeneratorOp, Signature, function_type};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::mojito::call::{CallAttr, CallMethodOp, name_of, optional_name};
use crate::mojito::constant::SourceSitesAttr;
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::slot::referent;
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, CalleeArgs, CalleeParams, FnDeclAttr,
    PayloadErrorSlot,
};
use crate::parameter_rules::{
    ForwardedParameters, declaration_without_arguments, has_parameters, removed_argument_operands,
    removed_call_operands,
};
use crate::rewriter::{arguments, nested_ops, region_blocks, remove_arguments, remove_operands};
use crate::transforms::callee_reads::{call_target, direct_callers};
use crate::transforms::callees::{
    Callees, PackageCallees, PackageCycles, PackageSeam, ProgramGraph, SeamCaller,
    unique_identifier,
};
use crate::transforms::forward_view::{Body, View, apply_exits, drop_results, erase_dead};
use crate::transforms::trivial_types::TrivialTypes;
use crate::transforms::unused_arguments::identify_unused_arguments;
use crate::transforms::unused_parameters::ReducedBody;
use crate::types::{ExportContext, dyn_cast, import_type};

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "remove-unused-params";

/// `remove-unused-params` over a `builtin.module` of `kgen.generator`s.
#[derive(Debug, Default, Clone)]
pub struct RemoveUnusedParamsPass {
    declarations: Option<Declarations>,
}

impl RemoveUnusedParamsPass {
    /// The pass reading `declarations`, the program's and its imported
    /// package's, which the module's own ops do not hold all of: a call of
    /// a package function is read by the function's declaration, and the
    /// package the module links resolves to the one
    /// `declarations` import. The default reads the module's alone, and
    /// refuses a module that links a package.
    pub const fn reading(declarations: Declarations) -> Self {
        Self {
            declarations: Some(declarations),
        }
    }
}

impl Pass for RemoveUnusedParamsPass {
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
        let mut result = PassResult::default();
        let declarations = self.declarations.clone();
        let run = remove_unused_params(ctx, module, declarations, None)?;
        result.ir_changed = IRStatus::from(run.changed);
        Ok(result)
    }
}

/// What one run of the pass did ([`remove_unused_params`]).
pub struct RemoveUnusedParamsRun {
    /// Whether it changed the module.
    pub changed: bool,
    /// The clone without its unused arguments of the package body the module
    /// holds, as the run that first removed one of its arguments made it
    /// ([`SeamCaller::PackageBody`]), its declaration registered with the
    /// package. It is the module's last op, which the caller takes out: the
    /// rest of the pipeline finishes it from the next index in a module of
    /// its own.
    pub clone: Option<Ptr<Operation>>,
}

/// Run the pass over the generators of `module`, callees first.
///
/// It reads `declarations` when given and the module's own otherwise, and
/// the removals of each package callee across `package`, when given: at a
/// program's seam only those a direct call's rewrite to the callee's clone
/// reads, and in a package body's finish those its census reads too.
///
/// # Errors
///
/// A body or declaration that does not export, a census that refuses a
/// generator, and a call whose rewrite to a clone this port does not
/// make: one of a member that keeps its receiver, where the member's call
/// is named later (`call_resolved_methods`).
pub fn remove_unused_params(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: Option<Declarations>,
    package: Option<PackageSeam<'_>>,
) -> Result<RemoveUnusedParamsRun> {
    let mut walk = Walk::new(ctx, module, declarations, package)?;
    let (mut changed, mut clone) = (false, None);
    for row in walk.order.clone() {
        changed |= walk.rewrite_package_calls(ctx, row)?;
        changed |= walk.run(ctx, row)?;
        match walk.package.caller() {
            SeamCaller::Program => changed |= walk.clone_generator(ctx, row)?,
            SeamCaller::PackageBody { cloned } => {
                if !cloned && clone.is_none() {
                    clone = walk.package_clone(ctx, row)?;
                    changed |= clone.is_some();
                }
            }
        }
    }
    Ok(RemoveUnusedParamsRun { changed, clone })
}

/// Add to the back of `module` the clone of the generator `op` without the
/// arguments its record says a run of the pass removed, declared by
/// `declaration`, `op`'s without them.
///
/// # Errors
///
/// An op that is no `kgen.generator`, a body that reads an argument its
/// run removed, and a declaration that does not import.
pub(crate) fn clone_without_removed_arguments(
    ctx: &mut Context,
    module: ModuleOp,
    op: Ptr<Operation>,
    declaration: &FunctionDeclaration,
) -> Result<Ptr<Operation>> {
    let (slots, _) = body_removals(ctx, op);
    let (signature, extra) = import_declaration(ctx, declaration)?;
    make_clone(ctx, module, op, &slots, &signature, extra)
}

/// The walk over a module's function ops, callees first.
struct Walk<'a> {
    module: ModuleOp,
    /// Each function op with a body, by row, in the module's order, and
    /// the clones the walk adds after them.
    functions: Vec<(String, Ptr<Operation>)>,
    rows: HashMap<String, usize>,
    /// The rows of the functions the pass follows ([`has_parameters`]).
    followed: HashSet<usize>,
    /// The followed rows on a cycle of followed calls.
    cyclic: HashSet<usize>,
    order: Vec<usize>,
    /// The rows that call each callee directly when the walk began.
    callers: HashMap<String, Vec<usize>>,
    /// The program's symbols and declarations, each clone's included as it
    /// is added.
    types: TrivialTypes,
    callees: Callees,
    /// The package callees whose removals a direct call's rewrite reads.
    package: PackageCallees<'a>,
}

impl<'a> Walk<'a> {
    fn new(
        ctx: &Context,
        module: ModuleOp,
        read: Option<Declarations>,
        package: Option<PackageSeam<'a>>,
    ) -> Result<Self> {
        let params = ExportContext::default();
        let ProgramGraph {
            functions,
            rows,
            followed,
            walk,
            types,
        } = ProgramGraph::build(ctx, module, &params, read, has_parameters)?;
        let callers = direct_callers(ctx, functions.iter().map(|(_, function)| *function));
        let callees = Callees::of(types.module());
        Ok(Self {
            module,
            functions,
            rows,
            followed,
            cyclic: walk.cyclic,
            order: walk.order,
            callers,
            types,
            callees,
            package: PackageCallees::new(
                package,
                PASS_NAME,
                has_parameters,
                PackageCycles::Refused,
            ),
        })
    }

    /// Rewrite each direct call of a package callee in the function at
    /// `row`, the module initializer included, to call the clone without
    /// the arguments its own run removed ([`PackageCallees::clone_removals`]),
    /// before the function's run; returns whether it rewrote one.
    ///
    /// The clone's declaration is the one the package registered when its
    /// finish made it.
    fn rewrite_package_calls(&self, ctx: &mut Context, row: usize) -> Result<bool> {
        if !self.package.crosses() {
            return Ok(false);
        }
        let (caller, function) = self.functions[row].clone();
        let targets = call_targets(ctx, function);
        let mut changed = false;
        for name in &targets {
            if self.rows.contains_key(name) {
                continue;
            }
            let Some(slots) = self
                .package
                .clone_removals(ctx, &self.types, &caller, name)?
            else {
                continue;
            };
            let symbols = self.types.module();
            let Some(declaration) = symbols.declaration(ctx, name)? else {
                continue;
            };
            let clone = removed_argument_symbol(name);
            // The package registers each clone its finish makes; one it has
            // not is declared as the clone step declares a program's.
            if let Some(package) = self.package.generators() {
                package.import_clone(ctx, &clone)?;
            }
            if symbols.lookup_function(&clone)?.is_none() {
                let mut cloned = declaration_without_arguments(declaration, &slots);
                cloned.lowered_name.clone_from(&clone);
                declare_package_function(ctx, STD_PACKAGE, &cloned)?;
            }
            let Some(cloned) = symbols.callee(ctx, &clone)? else {
                return input_err!(
                    function.deref(ctx).loc(),
                    "`{PASS_NAME}` rewrites a call of `{name}`, whose clone nothing declares"
                );
            };
            let target = Retarget {
                name,
                clone: &clone,
                slots: &slots,
                declaration,
                cloned: &cloned.declaration,
                signature: cloned.signature,
            };
            if retarget_calls(
                ctx,
                &self.types,
                &self.callees,
                (&caller, function),
                &target,
            )? {
                retarget_removals(ctx, function, name, &clone);
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Record the unused arguments and unread parameters of the function
    /// at `row`, the module initializer aside; returns whether its record
    /// changed.
    fn run(&mut self, ctx: &mut Context, row: usize) -> Result<bool> {
        let (name, op) = self.functions[row].clone();
        if name == MODULE_INITIALIZER {
            return Ok(false);
        }
        let forwarded = call_targets(ctx, op);
        self.prepare(ctx, &name, &forwarded)?;
        // A call of a callee the module holds the clone of names it, so it
        // passes every argument the callee declares.
        let mut argument_removals: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for target in &forwarded {
            if self.cloned(target)? {
                continue;
            }
            if let Some((args, _)) = self.unit_removals(ctx, target)?
                && !args.is_empty()
            {
                argument_removals.insert(target, args);
            }
        }
        let arguments = |callee: &str| argument_removals.get(callee).map(Vec::as_slice);
        let mut removed_args =
            identify_unused_arguments(ctx, op, &self.callees, &self.types, &arguments)?;
        // Every direct call names the clone without the arguments the
        // generator's record holds: the record keeps them.
        let (recorded_args, _) = body_removals(ctx, op);
        if self.cloned(&name)? && !recorded_args.is_empty() {
            removed_args = recorded_args;
        }
        let census = loop {
            match self.census(ctx, (&name, op), &removed_args, &arguments)? {
                Ok(census) => break census,
                Err(unprepared) => self.prepare(ctx, &name, &unprepared)?,
            }
        };
        let mut record = op
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .cloned()
            .unwrap_or_else(|| BodyAttr {
                error_slot: PayloadErrorSlot::Absent,
                removed_params: Vec::new(),
                callee_removed_params: Vec::new(),
                removed_args: Vec::new(),
                callee_removed_args: Vec::new(),
            });
        let made = BodyAttr {
            error_slot: record.error_slot,
            removed_params: census.unread.iter().map(record_param).collect(),
            callee_removed_params: census
                .parameter_callees
                .iter()
                .map(|(callee, params)| CalleeParams {
                    callee: callee.clone(),
                    params: params.iter().map(record_param).collect(),
                })
                .collect(),
            removed_args,
            callee_removed_args: census
                .argument_callees
                .into_iter()
                .map(|(callee, args)| CalleeArgs { callee, args })
                .collect(),
        };
        if made == record {
            return Ok(false);
        }
        record = made;
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_BODY.clone(), record);
        Ok(true)
    }

    /// The compile-time parameters the function op `op`, which `name` names,
    /// never reads once the arguments `removed_args` are gone, beside the
    /// callees whose removals that relied on; nothing for an undeclared
    /// function. The callees it reads that were not prepared
    /// ([`Self::prepare`]), if any, are the inner error.
    fn census<'r>(
        &self,
        ctx: &Context,
        (name, op): (&str, Ptr<Operation>),
        removed_args: &[u32],
        arguments: &dyn Fn(&str) -> Option<&'r [u32]>,
    ) -> Result<std::result::Result<Census, BTreeSet<String>>> {
        let signature = Signature::of(ctx, op)?;
        let declaration = export_function_declaration(ctx, self.types.params(), op, &signature)?;
        let (Some(declaration), Some(entry)) =
            (&declaration, region_blocks(ctx, op).first().copied())
        else {
            return Ok(Ok(Census::default()));
        };
        let body = Body {
            ctx,
            function: op,
            ops: nested_ops(ctx, op),
            symbol: name,
            declaration,
            callees: &self.callees,
            types: &self.types,
            destroy_indexes: &HashSet::new(),
        };
        let reduced = ReducedBody::of(&body, entry, removed_args, arguments)?;
        let reads = reduced.named_bodies(self.types.module().declaration(ctx, name)?)?;
        let read: BTreeSet<&String> = reads
            .targets
            .iter()
            .chain(&reads.called)
            .chain(&reads.valued)
            .chain(&reads.lifted)
            .collect();
        let unprepared: BTreeSet<String> = read
            .iter()
            .filter(|target| !self.prepared(target))
            .map(|target| (*target).clone())
            .collect();
        if !unprepared.is_empty() {
            return Ok(Err(unprepared));
        }
        let mut unit: HashMap<&str, (Vec<u32>, Vec<ParamId>)> = HashMap::new();
        for target in read {
            if let Some(removals) = self.unit_removals(ctx, target)? {
                unit.insert(target, removals);
            }
        }
        // A nested body a closure or function value names keeps its full
        // generator beside the reduced one its direct calls name, which
        // reads every binder.
        let mut full = BTreeSet::new();
        let nested: BTreeMap<&str, &[ParamId]> = reads
            .called
            .iter()
            .chain(&reads.valued)
            .chain(&reads.lifted)
            .filter_map(|target| {
                unit.get(target.as_str()).map(|(args, params)| {
                    if !args.is_empty() && reads.valued.contains(target) {
                        full.insert(target.as_str());
                        (target.as_str(), &[][..])
                    } else {
                        (target.as_str(), params.as_slice())
                    }
                })
            })
            .collect();
        let parameters = |callee: &str| {
            reads
                .targets
                .contains(callee)
                .then(|| unit.get(callee).map(|(_, params)| params.as_slice()))
                .flatten()
        };
        let nested_removals = |body: &str| nested.get(body).copied();
        let ForwardedParameters {
            unread,
            mut discounted,
        } = reduced.unread_parameters(&parameters, &nested_removals)?;
        if unread.is_empty() {
            discounted.clear();
        } else {
            for (body, ids) in &nested {
                if (!ids.is_empty() || reads.lifted.contains(*body) || full.contains(body))
                    && !discounted.iter().any(|(callee, _)| callee == body)
                {
                    discounted.push(((*body).to_string(), ids.to_vec()));
                }
            }
            discounted.sort();
        }
        let argument_callees = if removed_args.is_empty() && unread.is_empty() {
            Vec::new()
        } else {
            reduced
                .argument_callees()
                .iter()
                .map(|callee| {
                    let slots = if callee == name {
                        removed_args
                    } else {
                        arguments(callee).unwrap_or_default()
                    };
                    (callee.clone(), slots.to_vec())
                })
                .collect()
        };
        Ok(Ok(Census {
            unread,
            parameter_callees: discounted,
            argument_callees,
        }))
    }

    /// Add the clone of the function at `row` without the arguments its
    /// run removed, unless the module holds it, and rewrite every direct
    /// call of the function in each body that called it when the walk
    /// began, and in its own, to call the clone ([`retarget_calls`]);
    /// returns whether it changed the module.
    ///
    /// The clone takes the record the run made of the generator, its
    /// removed parameters and the callee removals they relied on, and
    /// removes no argument itself; a call rewritten to name it relies on
    /// its removals where it relied on the function's.
    fn clone_generator(&mut self, ctx: &mut Context, row: usize) -> Result<bool> {
        let (name, op) = self.functions[row].clone();
        let (slots, _) = body_removals(ctx, op);
        if slots.is_empty() || name == MODULE_INITIALIZER {
            return Ok(false);
        }
        let Some(declaration) = self.types.module().declaration(ctx, &name)?.cloned() else {
            return Ok(false);
        };
        let clone = removed_argument_symbol(&name);
        let added = !self.rows.contains_key(&clone);
        let mut cloned = declaration_without_arguments(&declaration, &slots);
        cloned.lowered_name.clone_from(&clone);
        let (signature, extra) = import_declaration(ctx, &cloned)?;
        let target = Retarget {
            name: &name,
            clone: &clone,
            slots: &slots,
            declaration: &declaration,
            cloned: &cloned,
            signature: signature.func_type_generator,
        };
        let mut changed = false;
        let callers = self.callers.get(&name).cloned().unwrap_or_default();
        let mut rewritten = Vec::new();
        for at in callers.into_iter().chain(std::iter::once(row)) {
            if rewritten.contains(&at) {
                continue;
            }
            let (caller, function) = self.functions[at].clone();
            if retarget_calls(
                ctx,
                &self.types,
                &self.callees,
                (&caller, function),
                &target,
            )? {
                retarget_removals(ctx, function, &name, &clone);
                rewritten.push(at);
                changed = true;
            }
        }
        if added {
            let made = make_clone(ctx, self.module, op, &slots, &signature, extra)?;
            retarget_removals(ctx, made, &name, &clone);
            let at = self.functions.len();
            self.functions.push((clone.clone(), made));
            self.rows.insert(clone, at);
            // The rules a census asks read the clone from the table.
            let mut declarations = self.types.declarations().clone();
            declarations.functions.push(cloned);
            self.types = TrivialTypes::of_module(ctx, self.module, declarations)?;
            self.callees = Callees::of(self.types.module());
            if self
                .types
                .module()
                .declaration(ctx, &self.functions[at].0)?
                .is_some_and(|clone| has_parameters(clone, self.types.declarations()))
            {
                self.followed.insert(at);
            }
            if self.cyclic.contains(&row) {
                self.cyclic.insert(at);
            }
            changed = true;
        }
        Ok(changed)
    }

    /// Add the clone of the package body at `row` without the arguments its run
    /// removed: register its declaration with the package, rewrite the body's
    /// own direct calls of itself to call the clone ([`retarget_calls`]), and
    /// give the clone, the module's last op; `None` when the run removed no
    /// argument.
    fn package_clone(&self, ctx: &mut Context, row: usize) -> Result<Option<Ptr<Operation>>> {
        let (name, op) = self.functions[row].clone();
        let (slots, _) = body_removals(ctx, op);
        let Some(package) = self.package.generators() else {
            return Ok(None);
        };
        if slots.is_empty() || name == MODULE_INITIALIZER {
            return Ok(None);
        }
        let Some(declaration) = self.types.module().declaration(ctx, &name)?.cloned() else {
            return Ok(None);
        };
        let clone = removed_argument_symbol(&name);
        let mut cloned = declaration_without_arguments(&declaration, &slots);
        cloned.lowered_name.clone_from(&clone);
        let (signature, extra) = import_declaration(ctx, &cloned)?;
        package.declare_clone(ctx, cloned.clone())?;
        let target = Retarget {
            name: &name,
            clone: &clone,
            slots: &slots,
            declaration: &declaration,
            cloned: &cloned,
            signature: signature.func_type_generator,
        };
        if retarget_calls(ctx, &self.types, &self.callees, (&name, op), &target)? {
            retarget_removals(ctx, op, &name, &clone);
        }
        let made = make_clone(ctx, self.module, op, &slots, &signature, extra)?;
        retarget_removals(ctx, made, &name, &clone);
        Ok(Some(made))
    }

    /// Finish each of `names` that is a package callee of the package body
    /// `caller`, so [`Self::cloned`] and [`Self::unit_removals`] answer for
    /// it from a shared context. A program's seam asks neither across it.
    fn prepare(&mut self, ctx: &mut Context, caller: &str, names: &BTreeSet<String>) -> Result<()> {
        for name in names {
            if self.prepared(name) {
                continue;
            }
            self.package.prepare(ctx, &self.types, name)?;
            self.package
                .prepare_clone(ctx, &self.types, (caller, name))?;
        }
        Ok(())
    }

    /// Whether [`Self::unit_removals`] answers for `name`: any but a package
    /// callee of a package body [`Self::prepare`] was not given.
    fn prepared(&self, name: &str) -> bool {
        self.package.caller() == SeamCaller::Program
            || self.rows.contains_key(name)
            || self.package.prepared(name)
    }

    /// Whether every direct call of `name` names its clone without its unused
    /// arguments: at a program's seam when the module holds the clone, and in a
    /// package body's finish for the body once its finish made its clone, and
    /// for a package callee whose calls [`Self::rewrite_package_calls`]
    /// rewrites.
    fn cloned(&self, name: &str) -> Result<bool> {
        match self.package.caller() {
            SeamCaller::Program => Ok(self.rows.contains_key(&removed_argument_symbol(name))),
            SeamCaller::PackageBody { cloned } => {
                if self.rows.contains_key(name) {
                    Ok(cloned)
                } else {
                    self.package.calls_clone(name)
                }
            }
        }
    }

    /// The removed arguments and parameters of the callee `name` as its run
    /// left them: at a program's seam a function the module holds, when the
    /// pass follows it and it lies on no cycle of followed calls; in a package
    /// body's finish a package callee as its own run of the pass at this index
    /// left it ([`PackageCallees::staged_removals`]), never the body being
    /// finished.
    fn unit_removals(&self, ctx: &Context, name: &str) -> Result<Option<(Vec<u32>, Vec<ParamId>)>> {
        match self.package.caller() {
            SeamCaller::Program => Ok(self
                .rows
                .get(name)
                .filter(|row| self.followed.contains(row) && !self.cyclic.contains(row))
                .map(|&row| body_removals(ctx, self.functions[row].1))),
            SeamCaller::PackageBody { .. } => {
                if self.rows.contains_key(name) {
                    return Ok(None);
                }
                Ok(self.package.staged_removals(name)?.cloned())
            }
        }
    }
}

/// What a function's census found once its removed arguments are gone.
#[derive(Default)]
struct Census {
    /// The compile-time parameters nothing reads.
    unread: Vec<ParamId>,
    /// The callees whose parameter removals the census read through.
    parameter_callees: Vec<(String, Vec<ParamId>)>,
    /// The callees whose calls passed an argument they removed.
    argument_callees: Vec<(String, Vec<u32>)>,
}

/// A function the run removed arguments from, and its clone without them.
struct Retarget<'r> {
    name: &'r str,
    clone: &'r str,
    slots: &'r [u32],
    declaration: &'r FunctionDeclaration,
    cloned: &'r FunctionDeclaration,
    /// The clone's `!kgen.generator`.
    signature: TypeHandle,
}

/// How one call of a [`Retarget`]'s function becomes the call of its clone.
enum Rewrite {
    /// A `kgen.call`, which drops the operands at `positional`; one that
    /// dropped a method's receiver spells its type.
    Call {
        positional: Vec<usize>,
        receiver: Option<Ty>,
    },
    /// A resolved `mojito.call_method` that keeps its receiver, which names
    /// the clone and drops the arguments at `positional`.
    Method { positional: Vec<usize> },
    /// A resolved `mojito.call_method` or `mojito.operator_call` whose
    /// callee removed its receiver: the `kgen.call` of the clone over its
    /// kept arguments, `operands`, spelling the receiver's type.
    Static { operands: Vec<usize>, receiver: Ty },
}

/// Rewrite each direct call of `target`'s function in the body of
/// `caller`, the function op `function`, to call its clone and pass no
/// operand for the removed arguments, erasing what only computed one;
/// returns whether it rewrote one.
///
/// A resolved method call or operator whose callee removed its receiver
/// becomes a `kgen.call` of the clone spelling the receiver's type, which
/// still names the struct parameters the clone binds. A resolved operator
/// that passes a value where the callee takes the address of its place is
/// no call of the clone, and stays. The erasures are the census's
/// ([`Body::erase_forward_chains`]): an op only a dropped operand read, an
/// allocation only stored to, with its stores and its lifetime markers,
/// and an `hlcf.if` or `hlcf.loop` result nothing reads, with what its
/// exits carry for it, if any. The module initializer keeps them all: the VM
/// reads its variables once the program ends.
fn retarget_calls(
    ctx: &mut Context,
    types: &TrivialTypes,
    callees: &Callees,
    (caller, function): (&str, Ptr<Operation>),
    target: &Retarget<'_>,
) -> Result<bool> {
    let ops = nested_ops(ctx, function);
    let mut rewrites = Vec::new();
    for &op in &ops {
        if let Some(rewrite) = rewrite_of(ctx, types, op, target)? {
            rewrites.push((op, rewrite));
        }
    }
    if rewrites.is_empty() {
        return Ok(false);
    }
    let mut view = View::default();
    for (op, rewrite) in &rewrites {
        for index in dropped_operands(ctx, *op, rewrite) {
            view.dropped.insert((*op, index));
        }
    }
    let declaration = types
        .module()
        .declaration(ctx, caller)?
        .unwrap_or(target.declaration);
    let body = Body {
        ctx,
        function,
        ops: ops.clone(),
        symbol: caller,
        declaration,
        callees,
        types,
        destroy_indexes: &HashSet::new(),
    };
    if caller != MODULE_INITIALIZER {
        body.erase_forward_chains(&mut view)?;
    }
    let dropped = apply_exits(ctx, &view);
    for (op, rewrite) in rewrites {
        rewrite_call(ctx, op, rewrite, target)?;
    }
    erase_dead(ctx, &ops, &view.dead);
    drop_results(ctx, dropped);
    Ok(true)
}

/// How `op` becomes a call of `target`'s clone, if it calls its function
/// directly and a rewrite fits it.
fn rewrite_of(
    ctx: &Context,
    types: &TrivialTypes,
    op: Ptr<Operation>,
    target: &Retarget<'_>,
) -> Result<Option<Rewrite>> {
    let declaration = target.declaration;
    let receiver_removed = declaration.has_receiver && target.slots.contains(&0);
    let spelled = |value: Value| -> Result<Ty> {
        let ty = types.export(ctx, value.get_type(ctx))?;
        Ok(receiver_value_ty(&ty).clone())
    };
    if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
        let (Some(callee), Some(operands), Some(gap)) =
            (call.callee(ctx), call.call_operands(ctx), call.gap(ctx))
        else {
            return Ok(None);
        };
        if callee.symbol != target.name {
            return Ok(None);
        }
        let positional: Vec<usize> =
            removed_call_operands(declaration, target.slots, operands.arguments.len())
                .into_iter()
                .collect();
        let receiver = if passes_receiver(declaration)
            && positional.contains(&0)
            && gap.receiver == OptionalType::Absent
        {
            Some(spelled(operands.arguments[0])?)
        } else {
            None
        };
        return Ok(Some(Rewrite::Call {
            positional,
            receiver,
        }));
    }
    if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        let (Some(gap), Some(operands)) = (call.gap(ctx), call.call_operands(ctx)) else {
            return Ok(None);
        };
        if name_of(&gap.resolved).as_deref() != Some(target.name) {
            return Ok(None);
        }
        let positional: BTreeSet<usize> =
            removed_argument_operands(declaration, target.slots, operands.arguments.len());
        if !receiver_removed {
            if passes_receiver(target.cloned) {
                return input_err!(
                    op.deref(ctx).loc(),
                    "`{PASS_NAME}` makes no `kgen.call` of `{}` from a method call keeping its receiver",
                    target.clone
                );
            }
            return Ok(Some(Rewrite::Method {
                positional: positional.into_iter().collect(),
            }));
        }
        let Some(receiver) = operands.leading else {
            return Ok(None);
        };
        let kept = (0..operands.arguments.len())
            .filter(|index| !positional.contains(index))
            .collect();
        return Ok(Some(Rewrite::Static {
            operands: kept,
            receiver: spelled(receiver)?,
        }));
    }
    let Some(gap) = Operation::get_op::<OperatorCallOp>(op, ctx).and_then(|call| call.gap(ctx))
    else {
        return Ok(None);
    };
    if gap.resolved != target.name
        || binary_operator(ctx, op)
            .and_then(InfixOp::operator_method)
            .is_none()
    {
        return Ok(None);
    }
    let (a, b) = {
        let operation = op.deref(ctx);
        (operation.get_operand(0), operation.get_operand(1))
    };
    let (a_ty, b_ty) = (a.get_type(ctx), b.get_type(ctx));
    let Some(callee) = types.module().callee(ctx, target.name)? else {
        return Ok(None);
    };
    let (signature, info) = (&callee.operands, types.type_decl_info());
    let argument_removed = removed_argument_operands(declaration, target.slots, 1).contains(&0);
    let receiver_fits = receiver_removed
        || referent(ctx, a_ty).is_some()
        || by_address_receiver(ctx, signature, a_ty, info)?.is_none();
    let argument_fits = argument_removed
        || by_address_parameter(ctx, signature, 0, b_ty, info)?.is_none()
        || signature
            .parameters
            .first()
            .is_some_and(|param| addressed_operand(ctx, b_ty, param.ty).is_some());
    if !(receiver_fits && argument_fits) {
        return Ok(None);
    }
    if !receiver_removed {
        return input_err!(
            op.deref(ctx).loc(),
            "`{PASS_NAME}` makes no `kgen.call` of `{}` from an operator keeping its receiver",
            target.clone
        );
    }
    Ok(Some(Rewrite::Static {
        operands: if argument_removed {
            Vec::new()
        } else {
            vec![0]
        },
        receiver: spelled(a)?,
    }))
}

/// The operands of `op` that `rewrite` no longer passes, by index.
fn dropped_operands(ctx: &Context, op: Ptr<Operation>, rewrite: &Rewrite) -> Vec<usize> {
    match rewrite {
        Rewrite::Call { positional, .. } => positional.clone(),
        // The receiver leads the operands.
        Rewrite::Method { positional } => positional.iter().map(|index| index + 1).collect(),
        Rewrite::Static { operands, .. } => {
            let arguments = if Operation::is_op::<OperatorCallOp>(op, ctx) {
                1
            } else {
                Operation::get_op::<CallMethodOp>(op, ctx)
                    .and_then(|call| call.call_operands(ctx))
                    .map_or(0, |operands| operands.arguments.len())
            };
            std::iter::once(0)
                .chain(
                    (0..arguments)
                        .filter(|index| !operands.contains(index))
                        .map(|index| index + 1),
                )
                .collect()
        }
    }
}

/// Make `op` the call `rewrite` says of `target`'s clone.
fn rewrite_call(
    ctx: &mut Context,
    op: Ptr<Operation>,
    rewrite: Rewrite,
    target: &Retarget<'_>,
) -> Result<()> {
    match rewrite {
        Rewrite::Call {
            positional,
            receiver,
        } => {
            let Some(call) = Operation::get_op::<CallOp>(op, ctx) else {
                return Ok(());
            };
            call.drop_arguments(ctx, &positional, target.signature);
            let (Some(mut callee), Some(mut gap)) = (call.callee(ctx), call.gap(ctx)) else {
                return Ok(());
            };
            callee.symbol = target.clone.to_string();
            if let Some(receiver) = receiver {
                gap.receiver = OptionalType::Some(import_type(ctx, &receiver)?);
            }
            call.set_callee(ctx, callee, gap);
        }
        Rewrite::Method { positional } => {
            let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) else {
                return Ok(());
            };
            let Some(mut gap) = call.gap(ctx) else {
                return Ok(());
            };
            let operands: Vec<usize> = positional.iter().map(|index| index + 1).collect();
            remove_operands(ctx, op, &operands);
            gap.resolved = optional_name(Some(target.clone));
            gap.spread = shifted_spread(&gap.spread, &positional);
            op.deref_mut(ctx).attributes.set(
                crate::mojito::call::ATTR_KEY_MOJITO_METHOD_CALL.clone(),
                gap,
            );
        }
        Rewrite::Static { operands, receiver } => {
            static_call(ctx, op, &operands, &receiver, target)?;
        }
    }
    Ok(())
}

/// Put the `kgen.call` of `target`'s clone in place of `op`, a resolved
/// `mojito.call_method` or `mojito.operator_call` whose callee removed its
/// receiver, over the arguments at `kept`, spelling `receiver`: the
/// `kgen.call`'s spelled receiver names the struct parameters the clone
/// binds.
fn static_call(
    ctx: &mut Context,
    op: Ptr<Operation>,
    kept: &[usize],
    receiver: &Ty,
    target: &Retarget<'_>,
) -> Result<()> {
    let (arguments, tail, gap) = if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        let (Some(gap), Some(operands)) = (call.gap(ctx), call.call_operands(ctx)) else {
            return Ok(());
        };
        let dropped: Vec<usize> = (0..operands.arguments.len())
            .filter(|index| !kept.contains(index))
            .collect();
        let tail: Vec<Value> = operands
            .error_slot
            .into_iter()
            .chain(operands.registers)
            .collect();
        let gap = (
            gap.instantiated_args,
            shifted_spread(&gap.spread, &dropped),
            gap.param_args,
        );
        (operands.arguments, tail, gap)
    } else {
        let operation = op.deref(ctx);
        let arguments = vec![operation.get_operand(1)];
        (
            arguments,
            Vec::new(),
            (Vec::new(), OptionalNumber::Absent, Vec::new()),
        )
    };
    let (instantiated, spread, param_args) = gap;
    let operands: Vec<Value> = kept
        .iter()
        .map(|&index| arguments[index])
        .chain(tail)
        .collect();
    let callee = FuncSymbolAttr {
        symbol: target.clone.to_string(),
        arguments: instantiated,
        signature: target.signature,
    };
    let gap = CallAttr {
        receiver: OptionalType::Some(import_type(ctx, receiver)?),
        spread,
        param_args,
    };
    let (results, location) = {
        let operation = op.deref(ctx);
        let results: Vec<Value> = operation.results().collect();
        (results, operation.loc().clone())
    };
    let result_types = results.iter().map(|result| result.get_type(ctx)).collect();
    let made = CallOp::new(ctx, callee, gap, operands, result_types).get_operation();
    made.deref_mut(ctx).set_loc(location);
    SourceSitesAttr::pass_call_site(ctx, op, made);
    let made_results: Vec<Value> = made.deref(ctx).results().collect();
    for (old, new) in results.into_iter().zip(made_results) {
        new.set_name(ctx, old.given_name(ctx));
        old.replace_all_uses_with(ctx, &new);
    }
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
    Ok(())
}

/// The position of the argument a call spreads once the arguments at the
/// ascending `dropped` positions go: it follows its argument, or leaves
/// with it.
fn shifted_spread(spread: &OptionalNumber, dropped: &[usize]) -> OptionalNumber {
    match spread {
        OptionalNumber::Some(position) if !dropped.contains(&(*position as usize)) => {
            let below = dropped
                .iter()
                .filter(|index| **index < *position as usize)
                .count();
            OptionalNumber::Some(position - below as u32)
        }
        _ => OptionalNumber::Absent,
    }
}

/// Retarget the removals the body of `function` relied on of the generator
/// `name` to its clone `clone`, whose calls replaced the generator's: its
/// removed parameters join the clone's entry, and its removed arguments,
/// which no call passes any more, leave.
fn retarget_removals(ctx: &Context, function: Ptr<Operation>, name: &str, clone: &str) {
    let mut op = function.deref_mut(ctx);
    let Some(mut body) = op
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned()
    else {
        return;
    };
    body.callee_removed_args
        .retain(|entry| entry.callee != name);
    if let Some(at) = body
        .callee_removed_params
        .iter()
        .position(|entry| entry.callee == name)
    {
        let entry = body.callee_removed_params.remove(at);
        match body
            .callee_removed_params
            .binary_search_by(|held| held.callee.as_str().cmp(clone))
        {
            Ok(at) => {
                let held = &mut body.callee_removed_params[at].params;
                held.extend(entry.params);
                held.sort_by_key(|id| id.slot);
                held.dedup();
            }
            Err(at) => body.callee_removed_params.insert(
                at,
                CalleeParams {
                    callee: clone.to_string(),
                    params: entry.params,
                },
            ),
        }
    }
    op.attributes.set(ATTR_KEY_MOJITO_BODY.clone(), body);
}

/// Add to the back of `module` the clone of the generator `op` without the
/// arguments at `slots`, carrying `signature` and `extra`: each argument's
/// dead spill goes with it, and its record removes no argument and relies
/// on no callee's.
fn make_clone(
    ctx: &mut Context,
    module: ModuleOp,
    op: Ptr<Operation>,
    slots: &[u32],
    signature: &Signature,
    extra: FnDeclAttr,
) -> Result<Ptr<Operation>> {
    let mut map = IrMapping::new();
    let made = clone_operation(
        op,
        ctx,
        &mut IRRewriter::<DummyListener>::default(),
        &mut map,
    );
    let Some(generator) = Operation::get_op::<GeneratorOp>(made, ctx) else {
        return input_err!(
            op.deref(ctx).loc(),
            "`{PASS_NAME}` clones a `kgen.generator`"
        );
    };
    let block = generator.body(ctx);
    let entries = arguments(ctx, block);
    let positions: Vec<usize> = slots.iter().map(|&slot| slot as usize).collect();
    for &position in &positions {
        let Some(&argument) = entries.get(position) else {
            continue;
        };
        erase_dead_spill(ctx, argument);
        if !argument.uses(ctx).is_empty() {
            return input_err!(
                op.deref(ctx).loc(),
                "`{}` reads argument {position}, which its run removed",
                signature.symbol
            );
        }
    }
    remove_arguments(ctx, block, &positions);
    let inputs: Vec<TypeHandle> = arguments(ctx, block)
        .iter()
        .map(|argument| argument.get_type(ctx))
        .collect();
    let results = function_type(ctx, op)
        .and_then(|ty| dyn_cast::<FunctionType>(ctx, ty).map(|ty| ty.res_types()))
        .unwrap_or_default();
    let function = FunctionType::get(ctx, inputs, results).into();
    signature.set(ctx, made, function);
    generator.set_symbol_name(ctx, unique_identifier(ctx, module, &signature.symbol));
    let mut attributes = made.deref_mut(ctx);
    attributes
        .attributes
        .set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
    if let Some(mut body) = attributes
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned()
    {
        body.removed_args.clear();
        body.callee_removed_args.clear();
        attributes
            .attributes
            .set(ATTR_KEY_MOJITO_BODY.clone(), body);
    }
    drop(attributes);
    made.insert_at_back(module.get_body(ctx, 0), ctx);
    Ok(made)
}

/// Erase the spill of the entry argument `argument` into an allocation
/// nothing but its lifetime markers names: the store, the allocation, and
/// the markers' operands for it, a marker left naming none with it.
fn erase_dead_spill(ctx: &mut Context, argument: Value) {
    let view = View::default();
    let spills: Vec<Ptr<Operation>> = argument
        .uses(ctx)
        .iter()
        .filter(|using| view.is_dead_spill(ctx, using))
        .map(Use::user_op)
        .collect();
    for store in spills {
        let address = store.deref(ctx).get_operand(1);
        let Some(allocation) = address.defining_op() else {
            continue;
        };
        Operation::erase(store, ctx);
        let markers: Vec<(Ptr<Operation>, usize)> = address
            .uses(ctx)
            .iter()
            .map(|using| (using.user_op(), using.find_index(ctx)))
            .collect();
        for (marker, index) in markers {
            remove_operands(ctx, marker, &[index]);
            if marker.deref(ctx).get_num_operands() == 0 {
                Operation::erase(marker, ctx);
            }
        }
        Operation::erase(allocation, ctx);
    }
}

/// The callee of each call and resolved operator the function op
/// `function` holds, and the requirement each witness call names.
fn call_targets(ctx: &Context, function: Ptr<Operation>) -> BTreeSet<String> {
    nested_ops(ctx, function)
        .into_iter()
        .filter_map(|op| call_target(ctx, op))
        .collect()
}
