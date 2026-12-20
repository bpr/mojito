//! `inline-parametric`: upstream's `InlineParametric` over `kgen.generator`s.
//!
//! It opens the second round of upstream's pre-elaboration pipeline, and
//! splices the calls that bind nothing of their callee or bind its own
//! compile-time parameters or its owner's.
//!
//! - **The walk** is the call graph's strongly connected components
//!   bottom-up (`mojito_mir::mir::call_graph`), along the calls of
//!   always-inline callees, as MIR's copy walks it ([`ProgramGraph`]). A
//!   callee reaching a cycle of such calls has no body a caller reads.
//! - **Each caller**, the module initializer aside, is walked as MIR's
//!   `inline_in_block` walks it: the regions of each op before the op, in
//!   MIR's order, a `comptime for`'s binder in scope over its body. A splice
//!   resumes the walk at its scope, so the spliced body is walked again in
//!   the caller.
//! - **A direct `kgen.call` is spliced** when its callee is in scope
//!   (`mojito_mir::mir::splice::scoped_declaration`), is admitted as MIR's
//!   `Admission::Parametric` admits it (never `@no_inline`, a plain
//!   `@always_inline` callee below `INLINE_SIZE_BOUND` by the generator's
//!   price, with the records of the splices the run made into it
//!   ([`InlineParametricRun::fresh`]), any other always-inline level at
//!   any size), and the call binds
//!   nothing of it (`mojito_mir::mir::instantiation::binding_of`). The
//!   splice is `inlineRegion`'s ([`inline_region`], generator mode), its
//!   values numbered as MIR's registers are: past MIR's count of each
//!   callee's registers, which this walk keeps for each function it
//!   rewrites.
//! - **A direct `kgen.call` binding its callee's own compile-time
//!   parameters, or its owner's, is spliced from the callee's instance**,
//!   as upstream's `inlineGeneratorCall` splices one: the generator
//!   cloned, the call's binding (the owner's binders bound to the type
//!   `call_owner` reads: the call's spelled receiver, its receiver
//!   operand's type, or an initializer's result) replaced through the
//!   clone and its reads run
//!   ([`instance`]), the instance spliced in the call's place, typed by
//!   its declaration and binding each operand as the generator takes it,
//!   and then erased. A binding the substitution cannot close keeps the
//!   call, as MIR's does.
//! - **A resolved `mojito.call_method` is tried as the `kgen.call` of its
//!   member** upstream emits for it, the receiver operand 0
//!   ([`method_as_call`]), as MIR's `direct_call` tries it: a member taking
//!   its receiver, the call adapting no reference it returns. The method
//!   call is back in place when the splice keeps the call.
//! - **A `kgen.call_indirect` stays**, as upstream's call graph holds a
//!   `kgen.call` edge and no other; `canonicalize` makes a call through a
//!   known closure direct first. So does a raising callee called with no
//!   raise edge, as in MIR's copy.
//! - **After a caller's walk**, when something was spliced, in MIR's order:
//!   what only computed a spliced call's compile-time operands goes
//!   ([`erase_unread`]), the callees the caller now calls are recorded
//!   ([`record_lowered_callees`]), each resolved `mojito.call_method`
//!   becomes a direct call (MIR's `call_resolved_methods`), each lifecycle
//!   site a splice made concrete is named and lowered
//!   ([`name_spliced_lifecycles`]), and each single-exit scope folds
//!   ([`fold_inlined_scopes`]). A method call through a trait bound becomes
//!   its witness's `kgen.call_param`; one of a method taking its receiver
//!   becomes the method's `kgen.call` ([`call_resolved_method`]), binding
//!   the compile-time arguments it binds, lending a `ref self` receiver it
//!   does not write through immutably, and reading and copying the
//!   reference a result adapter adapts past the call, so the copy is a
//!   lifecycle site the naming lowers.
//!
//! Every other call stays, and the pass records why for each call MIR's
//! copy might splice ([`Unported`]): a callee's removed arguments.
//!
//! The module's own generators alone are walked. A callee the module does
//! not define is read across the package seam ([`PackageSeam`]) as its own
//! finish staged it at the running pass, under MIR's rule for a package
//! callee (`Callees::body`): imported into the module when the walk first
//! reaches it, with MIR's count of its registers and the records of the
//! splices its own run made, and erased when the run ends. A module holding
//! one package body a finish runs the pipeline over
//! ([`SeamCaller::PackageBody`]) records its package callees' removed
//! parameters after a splice too, as MIR's package seam does, and the run
//! gives the records and counts its stage carries
//! ([`InlineParametricRun::fresh_registers`],
//! [`InlineParametricRun::registers`]).

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_checked::declaration::InlineLevel;
use mojito_mir::mir::inline_cost::INLINE_SIZE_BOUND;
use mojito_mir::mir::instantiation::{
    Arguments, Binding, Instantiation, Owner, OwnerInstance, binding_of, call_owner, owner_instance,
};
use mojito_mir::mir::splice::scoped_declaration;
use mojito_mir::mir::{
    FreshSplice, MODULE_INITIALIZER, MirDeclarations, MirFunctionDeclaration, MirInstr, Reg,
    as_witness_call, directly_called_method, entry_parameter_ty, is_initializer,
    method_call_witness, passes_receiver,
};
use mojito_types::param_expr::ParamId;
use mojito_types::types::TyArg;

use crate::export::{body_removals, export_body, export_instruction, mir_ordered_ops};
use crate::fold::FoldAdaptor;
use crate::hlcf::ops::ComptimeForOp;
use crate::import::param_id as record_param;
use crate::kgen::call::{CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::mojito::call::{CallMethodOp, name_of};
use crate::rewriter::{
    PatternRewriter, arguments, named_register_bound, named_values, nested_ops, region_block,
    region_blocks, replace_results, results,
};
use crate::transforms::callees::{
    Callees, PackageCallees, PackageCycles, PackageSeam, ProgramGraph, SeamCaller,
    declared_signature,
};
use crate::transforms::forward_view::erase_unread;
use crate::transforms::inline_cost::{inline_cost, is_pointer_conversion};
use crate::transforms::inlining_utils::{
    FreshContext, InlinedScope, Instance, Splicing, inline_region, record_lowered_callees,
    recorded_removed_params,
};
use crate::transforms::instantiation::{Instanced, instance, remake};
use crate::transforms::lifecycle_calls::is_destroy_index;
use crate::transforms::method_calls::{call_resolved_method, method_as_call};
use crate::transforms::simplify_cf::fold_inlined_scopes;
use crate::transforms::spliced_lifecycles::name_spliced_lifecycles;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::ExportContext;

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "inline-parametric";

/// `inline-parametric` over a `builtin.module` of `kgen.generator`s.
#[derive(Debug, Default, Clone)]
pub struct InlineParametricPass {
    declarations: Option<MirDeclarations>,
    unported: Vec<(String, Unported)>,
    fresh: HashMap<String, Vec<FreshSplice<Value>>>,
}

impl InlineParametricPass {
    /// The pass reading `declarations`, the program's and its imported
    /// package's, as `remove-unused-params` reads them. The default reads
    /// the module's alone, and refuses a module that links a package.
    pub fn reading(declarations: MirDeclarations) -> Self {
        Self {
            declarations: Some(declarations),
            unported: Vec::new(),
            fresh: HashMap::new(),
        }
    }

    /// Each call the last run kept that MIR's copy might splice, by the
    /// caller holding it, with why.
    pub fn unported(&self) -> &[(String, Unported)] {
        &self.unported
    }

    /// The records of the last run's splices ([`InlineParametricRun::fresh`]).
    pub const fn fresh(&self) -> &HashMap<String, Vec<FreshSplice<Value>>> {
        &self.fresh
    }
}

impl Pass for InlineParametricPass {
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
        let run = inline_parametric(ctx, module, self.declarations.clone(), None)?;
        self.unported = run.unported;
        self.fresh = run.fresh;
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(run.changed);
        Ok(result)
    }
}

/// Why the pass kept a call MIR's copy might splice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unported {
    /// A callee read with removed arguments, which MIR's copy splices as
    /// its reduced generator. No corpus program reaches such a splice: MIR
    /// keeps every call of a package callee it reads with removals, and
    /// `docs/non-goals.md` records the port as not done.
    RemovedArguments,
}

/// What one run of the pass did ([`inline_parametric`]).
pub struct InlineParametricRun {
    /// Whether it changed the module.
    pub changed: bool,
    /// Each call it kept that MIR's copy might splice, by the caller holding
    /// it, with why ([`Unported`]).
    pub unported: Vec<(String, Unported)>,
    /// The records of the splices it made into each generator, by its
    /// symbol, in splice order (`inline_cost::fresh_splice`): what the
    /// price of a generator the run spliced into reads, as MIR's reads
    /// `MirFunction::fresh_splices`. Upstream holds no such record: its
    /// count reads the uncleaned splices themselves, which the round's
    /// `SROA`, `Mem2Reg`, and `Canonicalizer` clean, and a record lives as
    /// long, the run.
    pub fresh: HashMap<String, Vec<FreshSplice<Value>>>,
    /// The same records by the registers their values are named after,
    /// taken before the run erased any of them, as MIR's
    /// `MirFunction::fresh_splices` keeps them: what a package body's
    /// stage carries for a caller's splice of it to price.
    pub fresh_registers: HashMap<String, Vec<FreshSplice<Reg>>>,
    /// MIR's count of the registers of each generator the run spliced into,
    /// by its symbol: a caller's splice of it numbers its values past it.
    pub registers: HashMap<String, u32>,
}

/// Run the pass over the generators of `module`, callees first, reading
/// `declarations` when given and the module's own otherwise, and each
/// package callee across `package`, when given.
///
/// # Errors
///
/// A body or declaration that does not export, and a package callee's
/// staged body that does not import.
pub fn inline_parametric(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: Option<MirDeclarations>,
    package: Option<PackageSeam<'_>>,
) -> Result<InlineParametricRun> {
    let mut walk = Walk::new(ctx, module, declarations, package)?;
    let ran = walk.run_all(ctx);
    walk.package.erase(ctx);
    let changed = ran?;
    let symbol = |row: usize| walk.graph.functions[row].0.clone();
    let fresh = walk
        .fresh
        .into_iter()
        .map(|(row, records)| (symbol(row), records))
        .collect();
    let fresh_registers = walk
        .fresh_registers
        .into_iter()
        .map(|(row, records)| (symbol(row), records))
        .collect();
    let registers = walk
        .registers
        .into_iter()
        .map(|(row, count)| (symbol(row), count))
        .collect();
    Ok(InlineParametricRun {
        changed,
        unported: walk.unported,
        fresh,
        fresh_registers,
        registers,
    })
}

/// The walk over a module's generators, callees first.
struct Walk<'a> {
    module: ModuleOp,
    graph: ProgramGraph,
    params: ExportContext,
    types: TrivialTypes,
    callees: Callees,
    /// MIR's count of each rewritten function's registers, by row: every
    /// register its splices made, even one they dropped.
    registers: HashMap<usize, u32>,
    /// The records of the splices the run made into each row, in splice
    /// order.
    fresh: HashMap<usize, Vec<FreshSplice<Value>>>,
    /// [`Self::fresh`] by register ([`InlineParametricRun::fresh_registers`]).
    fresh_registers: HashMap<usize, Vec<FreshSplice<Reg>>>,
    unported: Vec<(String, Unported)>,
    /// The package callees the run reads.
    package: PackageCallees<'a>,
}

impl<'a> Walk<'a> {
    fn new(
        ctx: &Context,
        module: ModuleOp,
        read: Option<MirDeclarations>,
        package: Option<PackageSeam<'a>>,
    ) -> Result<Self> {
        let params = ExportContext::default();
        let graph = ProgramGraph::build(ctx, (module, PASS_NAME), &params, read, follows)?;
        let types = TrivialTypes::new(graph.declarations.clone());
        let callees = Callees::of_module(ctx, module)?;
        Ok(Self {
            module,
            graph,
            params,
            types,
            callees,
            registers: HashMap::new(),
            fresh: HashMap::new(),
            fresh_registers: HashMap::new(),
            unported: Vec::new(),
            package: PackageCallees::new(package, PASS_NAME, follows, PackageCycles::Reached),
        })
    }

    /// Run over every row callees first; returns whether a run spliced.
    fn run_all(&mut self, ctx: &mut Context) -> Result<bool> {
        let mut changed = false;
        for row in self.graph.walk.order.clone() {
            changed |= self.run(ctx, row)?;
        }
        Ok(changed)
    }

    /// Splice into the function at `row`, the module initializer aside,
    /// each call that binds nothing of an admitted callee, and finish the
    /// caller as MIR's `inline_calls` does; returns whether it spliced one.
    fn run(&mut self, ctx: &mut Context, row: usize) -> Result<bool> {
        let (name, function) = self.graph.functions[row].clone();
        if name == MODULE_INITIALIZER {
            return Ok(false);
        }
        let mut next = Some(self.registers(ctx, row));
        let before = nested_ops(ctx, function);
        // A held address is recorded at its root among the conversions the
        // caller holds before the run, as MIR's `CallerBody` reads them.
        let conversions = before
            .iter()
            .copied()
            .filter(|op| is_pointer_conversion(ctx, *op))
            .map(|op| (op.deref(ctx).get_result(0), op.deref(ctx).get_operand(0)))
            .collect();
        let mut caller = Caller {
            name: &name,
            binders: Vec::new(),
            next: &mut next,
            conversions,
            records: Vec::new(),
            spliced: false,
        };
        let body = region_block(ctx, function, 0);
        self.walk_block(ctx, &mut caller, body)?;
        if !caller.spliced {
            return Ok(false);
        }
        // A record may name a value the walk erased since: no register
        // stands for it, as none does in the body a caller imports.
        let live: HashMap<Value, u32> = named_values(ctx, function)
            .into_iter()
            .map(|(reg, value)| (value, reg))
            .collect();
        let registers = caller
            .records
            .iter()
            .map(|record| record.filter_map_registers(|value| live.get(&value).copied().map(Reg)))
            .collect();
        self.fresh_registers.insert(row, registers);
        self.fresh.insert(row, std::mem::take(&mut caller.records));
        let Some(declaration) = self.graph.declarations.function(&name) else {
            return input_err!(
                function.deref(ctx).loc(),
                "`{PASS_NAME}` splices into `{name}`, which no declaration declares"
            );
        };
        // Only the destroy indexes this run minted are read until the
        // splices' lifecycles are lowered, as MIR's folded destroys read
        // theirs; one the caller held before is dead.
        let before: HashSet<Ptr<Operation>> = before.into_iter().collect();
        let mut destroy_indexes = HashSet::new();
        for op in nested_ops(ctx, function) {
            if !before.contains(&op) && is_destroy_index(ctx, self.types.params(), op)? {
                destroy_indexes.insert(op);
            }
        }
        erase_unread(
            ctx,
            (&name, function),
            declaration,
            (&self.callees, &self.types),
            &destroy_indexes,
        )?;
        // MIR's record reads the program's own callees alone at the
        // program seam, and a package body's package callees as their own
        // runs left them (`Callees::unit_removals`).
        record_lowered_callees(ctx, function, &|symbol| match self.package.caller() {
            SeamCaller::Program => self
                .program_readable(symbol)
                .map(|callee| recorded_removed_params(ctx, self.graph.functions[callee].1)),
            SeamCaller::PackageBody { .. } => {
                if self.graph.rows.contains_key(symbol) {
                    return None;
                }
                let (_, params) = self
                    .package
                    .staged_removals(&self.graph.declarations, symbol)?;
                Some(params.iter().map(record_param).collect())
            }
        });
        self.call_resolved_methods(ctx, (&name, function), &mut next)?;
        name_spliced_lifecycles(ctx, function, (&self.types, &self.callees), &mut next)?;
        fold_inlined_scopes(ctx, function);
        if let Some(next) = next {
            self.registers.insert(row, next);
        }
        Ok(true)
    }

    /// Walk the ops of `block`, each after its regions, splicing each
    /// call [`Self::splice`] takes and walking its scope in its place.
    fn walk_block(
        &mut self,
        ctx: &mut Context,
        caller: &mut Caller<'_>,
        block: Ptr<BasicBlock>,
    ) -> Result<()> {
        let mut cursor = block.deref(ctx).get_head();
        while let Some(op) = cursor {
            let mut current = op;
            loop {
                self.walk_regions(ctx, caller, current)?;
                match self.splice(ctx, caller, current)? {
                    Some(scope) => current = scope,
                    None => break,
                }
            }
            cursor = current.deref(ctx).get_next();
        }
        Ok(())
    }

    /// Walk the regions of `op` in MIR's order, a `comptime for`'s binder
    /// in scope over its body alone.
    fn walk_regions(
        &mut self,
        ctx: &mut Context,
        caller: &mut Caller<'_>,
        op: Ptr<Operation>,
    ) -> Result<()> {
        if let Some(comptime_for) = Operation::get_op::<ComptimeForOp>(op, ctx) {
            let binder = comptime_for.sequence(ctx)?.param_decl.reference()?.id;
            caller.binders.push(binder);
            self.walk_block(ctx, caller, region_block(ctx, op, 0))?;
            caller.binders.pop();
            return self.walk_block(ctx, caller, region_block(ctx, op, 1));
        }
        for region in region_blocks(ctx, op) {
            self.walk_block(ctx, caller, region)?;
        }
        Ok(())
    }

    /// Splice the call `op` when MIR's copy splices it and it binds
    /// nothing: a `kgen.call` ([`Self::splice_call`]) or a resolved
    /// `mojito.call_method` ([`Self::splice_method`]); returns the scope
    /// standing in its place. A `kgen.call_indirect` stays, as upstream's
    /// call graph holds no such edge.
    fn splice(
        &mut self,
        ctx: &mut Context,
        caller: &mut Caller<'_>,
        op: Ptr<Operation>,
    ) -> Result<Option<Ptr<Operation>>> {
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            return self.splice_call(ctx, caller, call);
        }
        match Operation::get_op::<CallMethodOp>(op, ctx) {
            Some(method) => self.splice_method(ctx, caller, method),
            None => Ok(None),
        }
    }

    /// Splice the resolved method call `method` as the `kgen.call` of its
    /// member upstream emits for it ([`method_as_call`]), as MIR's
    /// `direct_call` tries it: a member taking its receiver, the call
    /// adapting no reference it returns. The call stands after `method`,
    /// reading its operands and read in its place, so the ops past it, its
    /// error region among them, stay past it; `method` is back in place
    /// when the splice keeps the call.
    fn splice_method(
        &mut self,
        ctx: &mut Context,
        caller: &mut Caller<'_>,
        method: CallMethodOp,
    ) -> Result<Option<Ptr<Operation>>> {
        let Some(symbol) = method.gap(ctx).and_then(|gap| name_of(&gap.resolved)) else {
            return Ok(None);
        };
        let takes_receiver = self
            .graph
            .declarations
            .function(&symbol)
            .is_some_and(passes_receiver);
        if !takes_receiver || self.readable(ctx, &symbol)?.is_none() {
            return Ok(None);
        }
        let Some(signature) = self
            .callees
            .callee(ctx, &symbol)?
            .map(|callee| callee.signature)
        else {
            return Ok(None);
        };
        let Some(call) = method_as_call(ctx, method, signature) else {
            return Ok(None);
        };
        let (op, made) = (method.get_operation(), call.get_operation());
        made.insert_after(ctx, op);
        replace_results(ctx, op, &results(ctx, made));
        let scope = self.splice_call(ctx, caller, call)?;
        if scope.is_some() {
            Operation::erase(op, ctx);
        } else {
            replace_results(ctx, made, &results(ctx, op));
            Operation::erase(made, ctx);
        }
        Ok(scope)
    }

    /// Splice the direct call `call` when MIR's copy splices it and it
    /// binds nothing; returns the scope standing in its place. Any other
    /// call MIR's copy might splice is recorded ([`Unported`]).
    fn splice_call(
        &mut self,
        ctx: &mut Context,
        caller: &mut Caller<'_>,
        call: CallOp,
    ) -> Result<Option<Ptr<Operation>>> {
        let op = call.get_operation();
        let Some(symbol) = call.callee(ctx).map(|callee| callee.symbol) else {
            return Ok(None);
        };
        let Some(read) = self.readable(ctx, &symbol)? else {
            return Ok(None);
        };
        let callee = self.callee_op(read);
        let callee_registers = self.callee_registers(ctx, read);
        let declarations = &self.graph.declarations;
        let Some(declaration) =
            scoped_declaration(declarations, caller.name, &caller.binders, &symbol)
        else {
            return Ok(None);
        };
        // A direct call names the generator without its removed arguments,
        // which no program's call of its own name reaches.
        let refusal =
            if !is_initializer(&symbol, declarations) && !body_removals(ctx, callee).0.is_empty() {
                Some(Unported::RemovedArguments)
            } else {
                match declaration.inline {
                    InlineLevel::Never => return Ok(None),
                    InlineLevel::Always
                        if inline_cost(
                            ctx,
                            callee,
                            &self.types,
                            &self.callees,
                            self.records(read),
                        )? >= INLINE_SIZE_BOUND =>
                    {
                        return Ok(None);
                    }
                    InlineLevel::Always
                    | InlineLevel::NoDebug
                    | InlineLevel::Builtin
                    | InlineLevel::Automatic => {
                        match self.binding(ctx, caller.name, (op, callee), &symbol)? {
                            CallBinding::Kept => return Ok(None),
                            CallBinding::Nothing => None,
                            CallBinding::Parameters { arguments, owner } => {
                                return self.splice_instance(
                                    ctx,
                                    caller,
                                    (call, read, callee_registers),
                                    (declaration, owner.as_ref(), &arguments),
                                );
                            }
                        }
                    }
                }
            };
        if let Some(reason) = refusal {
            self.unported.push((caller.name.to_string(), reason));
            return Ok(None);
        }
        let splicing = Splicing::Generator {
            callee_registers,
            fresh: FreshContext {
                records: self.records(read),
                conversions: &caller.conversions,
            },
        };
        let scope = inline_region(
            ctx,
            (call, callee),
            (splicing, None),
            (caller.next, &mut None),
            (&self.types, &self.callees),
        )?;
        Ok(scope.map(|scope| caller.spliced(scope)))
    }

    /// Splice the direct call `call` of the generator `read`, declared
    /// `declaration` and holding `template_registers` registers,
    /// which binds its callee's own compile-time parameters to `arguments`
    /// and its owner's to the type `owner` applies: the generator's
    /// instance at the binding
    /// ([`instance`]), spliced in its place and then erased, as upstream's
    /// `inlineGeneratorCall` splices the instance it builds. A binding the
    /// substitution cannot close keeps the call, as MIR's does. The
    /// splice numbers the instance's values past MIR's count of them,
    /// which its folds grow.
    fn splice_instance(
        &self,
        ctx: &mut Context,
        caller: &mut Caller<'_>,
        (call, read, template_registers): (CallOp, Readable, u32),
        (declaration, owner, arguments): (
            &MirFunctionDeclaration,
            Option<&OwnerInstance<'_>>,
            &[TyArg],
        ),
    ) -> Result<Option<Ptr<Operation>>> {
        let callee = self.callee_op(read);
        let declarations = &self.graph.declarations;
        let Some(mut instantiation) = Instantiation::new(
            declaration,
            owner,
            &Arguments {
                compile_time: arguments,
            },
            (declarations, caller.name),
        ) else {
            return Ok(None);
        };
        let (op, bound, mapping, callee_registers) = match instance(
            ctx,
            (callee, template_registers),
            (&mut instantiation, declaration),
            (declarations, caller.name),
        )? {
            Instanced::Bound {
                op,
                declaration,
                mapping,
                registers,
            } => (op, declaration, mapping, registers),
            Instanced::Kept => return Ok(None),
        };
        // The generator's records, read in the instance's values.
        let records: Vec<FreshSplice<Value>> = self
            .records(read)
            .iter()
            .map(|record| record.filter_map_registers(|value| mapping.lookup_value(value)))
            .collect();
        let splicing = Splicing::Generator {
            callee_registers,
            fresh: FreshContext {
                records: &records,
                conversions: &caller.conversions,
            },
        };
        let scope = inline_region(
            ctx,
            (call, op),
            (
                splicing,
                Some(Instance {
                    template: callee,
                    declaration: &bound,
                }),
            ),
            (caller.next, &mut None),
            (&self.types, &self.callees),
        );
        Operation::erase(op, ctx);
        Ok(scope?.map(|scope| caller.spliced(scope)))
    }

    /// The records of the splices made into the callee `read`: those the
    /// run made into a program function, and those a package callee's own
    /// run made.
    fn records(&self, read: Readable) -> &[FreshSplice<Value>] {
        match read {
            Readable::Program(row) => self.fresh.get(&row).map_or(&[], Vec::as_slice),
            Readable::Package(at) => &self.package.callee(at).fresh,
        }
    }

    /// The function op of the callee `read`.
    fn callee_op(&self, read: Readable) -> Ptr<Operation> {
        match read {
            Readable::Program(row) => self.graph.functions[row].1,
            Readable::Package(at) => self.package.callee(at).op,
        }
    }

    /// MIR's count of the registers of the callee `read` ([`Self::registers`]
    /// for a program function, its own run's count for a package callee).
    fn callee_registers(&mut self, ctx: &Context, read: Readable) -> u32 {
        match read {
            Readable::Program(row) => self.registers(ctx, row),
            Readable::Package(at) => self.package.callee(at).registers,
        }
    }

    /// What the call `op` of the generator `callee` named `symbol`, made in
    /// `caller`, binds, as MIR's `instance` reads it off the call: the type
    /// its callee's owner takes, and the compile-time arguments it passes.
    fn binding(
        &self,
        ctx: &Context,
        caller: &str,
        (op, callee): (Ptr<Operation>, Ptr<Operation>),
        symbol: &str,
    ) -> Result<CallBinding<'_>> {
        let declarations = &self.graph.declarations;
        let Some(declaration) = declarations.function(symbol) else {
            return Ok(CallBinding::Kept);
        };
        let MirInstr::Call {
            receiver,
            instantiated_args,
            ..
        } = export_instruction(ctx, &self.params, caller, op)?
        else {
            return Ok(CallBinding::Kept);
        };
        let Some(operands) = Operation::get_op::<CallOp>(op, ctx).and_then(|call| {
            let operands = call.call_operands(ctx)?;
            Some((operands, call.value_result(ctx)))
        }) else {
            return Ok(CallBinding::Kept);
        };
        let (operands, value) = operands;
        let export = |value: pliron::value::Value| self.types.export(ctx, value.get_type(ctx));
        let receiver_operand = match operands.arguments.first() {
            Some(&first) if passes_receiver(declaration) => Some(export(first)?),
            _ => None,
        };
        // The value an initializer's `out self` initializes: the result
        // slot's referent when the call passes one, else the call's own.
        let result_ty = match (operands.result_slot, value) {
            (Some(slot), _) => export(slot)?
                .kind()
                .address_parts()
                .map(|(element, _)| element.clone()),
            (None, Some(value)) => Some(export(value)?),
            (None, None) => None,
        };
        let Some((owner_ty, template)) = call_owner(
            symbol,
            (declaration, declaration),
            receiver.as_ref(),
            (receiver_operand.as_ref(), result_ty.as_ref()),
        ) else {
            return Ok(CallBinding::Kept);
        };
        let receiver_slot = || {
            let block = region_block(ctx, callee, 0);
            let entry = arguments(ctx, block).into_iter().next()?;
            let ty = export(entry).ok()?;
            Some(entry_parameter_ty(&ty).clone())
        };
        let owner =
            owner_ty.map(|ty| owner_instance(caller, template, receiver_slot, ty, declarations));
        let owner = match owner {
            Some(None) => return Ok(CallBinding::Kept),
            Some(Some(Owner::Applied(owner))) => Some(owner),
            Some(Some(Owner::Unbound)) | None => None,
        };
        let arguments = Arguments {
            compile_time: &instantiated_args,
        };
        Ok(match binding_of(declaration, owner.as_ref(), &arguments) {
            Binding::Nothing => CallBinding::Nothing,
            Binding::Kept => CallBinding::Kept,
            Binding::Parameters => CallBinding::Parameters {
                arguments: instantiated_args,
                owner,
            },
        })
    }

    /// The callee `symbol` whose body a call reads, as MIR's
    /// `Callees::body` answers at the program seam: the program's function,
    /// when the module defines it ([`Self::program_readable`]), and
    /// otherwise the package callee the seam reads, imported on first reach
    /// and answered by the module's callees from then on.
    fn readable(&mut self, ctx: &mut Context, symbol: &str) -> Result<Option<Readable>> {
        if self.graph.rows.contains_key(symbol) {
            return Ok(self.program_readable(symbol).map(Readable::Program));
        }
        let Some(at) = self
            .package
            .body(ctx, self.module, &self.graph.declarations, symbol)?
        else {
            return Ok(None);
        };
        self.callees.insert(ctx, self.package.callee(at).op)?;
        Ok(Some(Readable::Package(at)))
    }

    /// The row of the program's function `symbol` whose body a call reads:
    /// one the pass follows, reaching no cycle of followed calls.
    fn program_readable(&self, symbol: &str) -> Option<usize> {
        let &row = self.graph.rows.get(symbol)?;
        (self.graph.followed.contains(&row) && !self.graph.walk.reaching.contains(&row))
            .then_some(row)
    }

    /// MIR's count of the registers of the function at `row`: what the run
    /// left it, or, for one the run has not rewritten, the bound its values
    /// name, which the import makes MIR's count.
    fn registers(&mut self, ctx: &Context, row: usize) -> u32 {
        let function = self.graph.functions[row].1;
        *self
            .registers
            .entry(row)
            .or_insert_with(|| named_register_bound(ctx, function).unwrap_or(0))
    }

    /// Make each resolved `mojito.call_method` of `function`, the function
    /// op `name`, a direct call, in MIR's order, as MIR's
    /// `call_resolved_methods` does after a splice: one naming a declared
    /// method taking its receiver (`directly_called_method`) the
    /// `kgen.call` of its method, typed by its declaration
    /// ([`call_resolved_method`]), and one through a trait bound the
    /// `kgen.call_param` of its witness (`as_witness_call`). The values it
    /// makes are named from `next` on, which it leaves past the last.
    fn call_resolved_methods(
        &self,
        ctx: &mut Context,
        (name, function): (&str, Ptr<Operation>),
        next: &mut Option<u32>,
    ) -> Result<()> {
        let (_, exported, _) = export_body(ctx, &self.params, function)?;
        let declarations = &self.graph.declarations;
        let constants = |_: &Context, _: Value| None;
        let mut rewriter = PatternRewriter::numbered_from(
            FoldAdaptor::new(&self.types, &self.callees, &constants),
            *next,
        );
        let calls: Vec<CallMethodOp> = mir_ordered_ops(ctx, function)
            .into_iter()
            .filter_map(|op| Operation::get_op::<CallMethodOp>(op, ctx))
            .collect();
        for call in calls {
            let op = call.get_operation();
            let mut instruction = export_instruction(ctx, &self.params, name, op)?;
            if method_call_witness(&exported, &instruction, declarations).is_some() {
                as_witness_call(&exported, &mut instruction, declarations);
                remake(ctx, (op, name), instruction, (&exported, declarations))?;
                continue;
            }
            let Some(declaration) = directly_called_method(&exported, &instruction, declarations)
            else {
                continue;
            };
            let MirInstr::MethodCall {
                resolved: Some(callee),
                ..
            } = &instruction
            else {
                continue;
            };
            let Some(signature) = declared_signature(ctx, declarations, callee)? else {
                return input_err!(
                    op.deref(ctx).loc(),
                    "`{PASS_NAME}` calls `{callee}`, which no declaration types"
                );
            };
            call_resolved_method(
                ctx,
                &mut rewriter,
                &self.params,
                (call, signature),
                declaration,
            )?;
        }
        *next = rewriter.next_register();
        Ok(())
    }
}

/// A callee whose body a call reads ([`Walk::readable`]).
#[derive(Clone, Copy)]
enum Readable {
    /// The program's function at a row of the walk.
    Program(usize),
    /// A package callee, by its import ([`PackageCallees::callee`]).
    Package(usize),
}

/// The caller the walk is in.
struct Caller<'c> {
    name: &'c str,
    /// The binders of the `comptime for` loops enclosing the walk,
    /// outermost first.
    binders: Vec<ParamId>,
    /// The register the next value a splice makes is named after.
    next: &'c mut Option<u32>,
    /// The address each pointer conversion or bitcast the caller held
    /// before the walk converts, by its value.
    conversions: HashMap<Value, Value>,
    /// The record of each splice the walk made, in splice order.
    records: Vec<FreshSplice<Value>>,
    spliced: bool,
}

impl Caller<'_> {
    /// Keep the record of the splice that built `scope`, and return the
    /// scope.
    fn spliced(&mut self, scope: InlinedScope) -> Ptr<Operation> {
        self.spliced = true;
        self.records.extend(scope.fresh);
        scope.scope
    }
}

/// What a call binds of its callee, as the walk decides it.
enum CallBinding<'d> {
    /// Nothing: the call is spliced.
    Nothing,
    /// The call stays, as it does in MIR's copy.
    Kept,
    /// The callee's own compile-time parameters, to the call's
    /// `arguments`, and its owner's, to the type `owner` applies: the call
    /// is spliced from the generator's instance.
    Parameters {
        arguments: Vec<TyArg>,
        owner: Option<OwnerInstance<'d>>,
    },
}

/// Whether the pass reads the body of a callee so declared, as MIR's copy
/// follows one: an always-inline callee.
const fn follows(declaration: &MirFunctionDeclaration, _: &MirDeclarations) -> bool {
    declaration.inline.is_always_inline()
}
