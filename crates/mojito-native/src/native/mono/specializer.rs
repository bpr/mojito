//! The specialization driver: the worklist, instance naming and
//! materialization, block rewriting, and struct discovery.

use super::method_call::MethodCallSite;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_hir::hir::VarId;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::param_expr::ParamOp;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_vm::runtime::RuntimeError;
use std::collections::{BTreeMap, BTreeSet};

impl<'a> Specializer<'a> {
    /// The elaborator of `source`: `mono`'s own, and the worklist,
    /// instance keys and names, and call binding the elaborator over
    /// `kgen.generator` ops shares (`native::elaborate`).
    pub(in crate::native) fn new(source: &'a MirProgram, target: Option<&'a NativeTarget>) -> Self {
        Self {
            source,
            target,
            functions: bodies::Bodies::new(source),
            declarations: Catalog::new(
                source
                    .declarations
                    .functions
                    .iter()
                    .map(|d| (d.lowered_name.as_str(), d)),
                source.declarations.imported.as_ref(),
            ),
            structs: Catalog::new(
                source
                    .declarations
                    .structs
                    .iter()
                    .map(|d| (d.name.as_str(), d)),
                source.declarations.imported.as_ref(),
            ),
            struct_catalog: Rc::new(StructCatalog::new(&source.declarations)),
            queue: VecDeque::new(),
            instances: Vec::new(),
            instance_index: HashMap::new(),
            instance_names: HashMap::new(),
            references: Vec::new(),
            reference_frames: Vec::new(),
            lifecycle_instances: HashMap::new(),
            states: Vec::new(),
            demand_stack: Vec::new(),
            evaluations: HashMap::new(),
            fragments: HashMap::new(),
            #[cfg(feature = "dialect")]
            recorded_fragment: None,
            instance_types: HashMap::new(),
            applications: Rc::new(Applications {
                declared: source
                    .declarations
                    .functions
                    .iter()
                    .map(|declaration| declaration.lowered_name.clone())
                    .collect(),
                imported: source.declarations.imported.clone(),
                ..Applications::default()
            }),
            fuel: mojito_vm::crossing::CTFE_FUEL,
            vm: Backend::compile_time(target.cloned()),
            discovered_types: HashSet::new(),
            output_functions: Vec::new(),
            output_positions: HashMap::new(),
            output_function_decls: Vec::new(),
            output_decl_positions: HashMap::new(),
            output_structs: Vec::new(),
            output_struct_positions: HashMap::new(),
            pending_struct_members: HashMap::new(),
            table_keys: HashMap::new(),
            conformance_answers: RefCell::default(),
            layout_structs: Rc::default(),
            constant_values: HashMap::new(),
            callable_targets: HashMap::new(),
            closure_captures: HashMap::new(),
            enclosing: Bindings::default(),
            unreached_failures: HashMap::new(),
            lowered_body: false,
            nested_generators: HashMap::new(),
            #[cfg(feature = "dialect")]
            builder: seam::Builder::Mono,
            #[cfg(feature = "dialect")]
            blocked: None,
            #[cfg(feature = "dialect")]
            discoveries: HashMap::new(),
            #[cfg(feature = "dialect")]
            unroll_spent: 0,
        }
    }

    /// Elaborate against `package` too: a callee the program does not
    /// define is the package's.
    pub(in crate::native) fn importing(mut self, package: Option<&'a PackageBodies>) -> Self {
        if let Some(package) = package {
            self.functions = self.functions.importing(package);
        }
        self
    }

    /// The declarations a reflected field-name list's construction names.
    pub(super) const fn construction_decls(&self) -> ConstructionDecls<'_, 'a> {
        ConstructionDecls {
            functions: &self.declarations,
            structs: &self.structs,
        }
    }

    pub(super) fn run(mut self, entries: &[String]) -> Result<SpecializedProgram, MonoError> {
        let demanded = self.demand(entries);
        // A package declaration the elaboration reached that does not decode
        // was a miss to every lookup that reached it, so its failure outranks
        // whatever that miss made the elaboration conclude.
        let failures = self
            .source
            .declarations
            .imported
            .as_ref()
            .map_or_default(mojito_mir::mir::link::ImportedDeclarations::failures);
        if !failures.is_empty() {
            return Err(MonoError {
                kind: MonoErrorKind::Decode,
                function: None,
                construct: failures.join("; "),
            });
        }
        let entry_map = demanded?;
        let instance_templates = self
            .instances
            .iter()
            .map(|(key, name)| (name.as_str(), key.template.as_str()))
            .collect::<HashMap<_, _>>();
        self.output_functions.sort_by_key(|(name, _)| {
            let template = instance_templates
                .get(name.as_str())
                .copied()
                .unwrap_or(name);
            self.functions.position(template).unwrap_or(usize::MAX)
        });
        self.output_function_decls.sort_by_key(|decl| {
            let template = instance_templates
                .get(decl.lowered_name.as_str())
                .copied()
                .unwrap_or(decl.lowered_name.as_str());
            self.functions.position(template).unwrap_or(usize::MAX)
        });
        let program = MirProgram {
            functions: self.output_functions,
            declarations: MirDeclarations {
                structs: self.output_structs,
                functions: self.output_function_decls,
                traits: self.source.declarations.traits.clone(),
                imported: None,
                collectors: mojito_mir::mir::variadics::CollectorParams::default(),
            },
            invariant_errors: self.source.invariant_errors.clone(),
        };
        // Each call of an instance passes its result slot by the instance's
        // signature, as upstream's `LowerArgConventions` rewrites a call
        // by its concrete callee.
        let mut program = program;
        for (_, function) in &mut program.functions {
            mojito_mir::mir::pass_result_slots(function, &program.declarations);
        }
        // Each instance keeps its runtime structured control flow, as
        // upstream's elaborator emits `hlcf`; the VM runs it, and Pliron
        // lowers it to LLVM blocks.
        let program = verified_output(program)?;
        let counts = elaboration_counts(&self.instances, &self.functions, &program);
        Ok(SpecializedProgram {
            program,
            entries: entry_map,
            counts,
            imported: self.functions.imported(),
            compile_time_output: self.vm.output(),
            compile_time_stderr: self.vm.stderr(),
        })
    }

    /// Demand every entry of `entries` and elaborate all it reaches,
    /// answering each entry's instance name.
    fn demand(&mut self, entries: &[String]) -> Result<HashMap<String, String>, MonoError> {
        let mut entry_map = HashMap::new();
        for entry in entries {
            let name = self.demand_entry(entry)?;
            entry_map.insert(entry.clone(), name);
        }
        self.drain()?;
        Ok(entry_map)
    }

    /// Enqueue the instance of the entry `entry` and answer its name. An
    /// entry with no body, or with a parameter left unbound, is refused.
    pub(in crate::native) fn demand_entry(&mut self, entry: &str) -> Result<String, MonoError> {
        let decl = self.declarations.get(entry);
        self.functions.get(entry).ok_or_else(|| {
            self.error(
                None,
                format!("entry function `{entry}` (not found in the MIR program)"),
            )
        })?;
        if decl.is_some_and(|decl| decl.argument_binders().next().is_some()) {
            return Err(self.error(
                Some(entry),
                format!("generic entry `{entry}` has unresolved parameters"),
            ));
        }
        self.enqueue(entry, self.base_bindings(), Vec::new())
    }

    /// Which operand of a direct call of `callee` binds its owner's
    /// parameters as a receiver: a constructor's `out self`, its result
    /// slot or destination, when `out_typed` says that has a type and the
    /// constructor is no body nested in an initializer; a method's operand
    /// 0 otherwise; `None` for a call of no method.
    pub(in crate::native) fn direct_receiver(
        &self,
        callee: &str,
        out_typed: bool,
    ) -> Option<DirectReceiver> {
        if mojito_symbol::symbol::is_initializer_symbol(callee)
            && !self.is_nested(callee)
            && out_typed
        {
            return Some(DirectReceiver::Out);
        }
        self.declarations
            .get(callee)
            .is_some_and(mojito_mir::mir::passes_receiver)
            .then_some(DirectReceiver::FirstArgument)
    }

    /// The next instance on the worklist still pending, in demand order.
    pub(in crate::native) fn next_pending(&mut self) -> Option<(InstanceKey, Bindings)> {
        while let Some((key, bindings)) = self.queue.pop_front() {
            if self.states[self.instance_index[&key]] == InstanceState::Pending {
                return Some((key, bindings));
            }
        }
        None
    }

    pub(super) fn base_bindings(&self) -> Bindings {
        Bindings {
            structs: Rc::clone(&self.struct_catalog),
            applications: Some(Rc::clone(&self.applications)),
            ..Bindings::default()
        }
    }

    /// The own parameters of `template` its body never reads, which the
    /// pre-elaboration pipeline removed: no instance's identity holds them.
    /// A template that also removed an argument removed them from the
    /// generator a direct call names, so they are those of a `reduced`
    /// demand alone; any other keeps every parameter.
    pub(super) fn removed_params(
        &self,
        template: &str,
        reduced: bool,
    ) -> &'a [mojito_types::param_expr::ParamId] {
        self.functions
            .get(template)
            .filter(|function| reduced || function.removed_args.is_empty())
            .map_or(&[], |function| function.removed_params.as_slice())
    }

    /// Whether a demand of `template` that `bindings` carry takes the
    /// generator with its unused arguments removed ([`InstanceKey::reduced`]).
    pub(super) fn reduces(&self, template: &str, bindings: &Bindings) -> bool {
        bindings.reduced
            && self
                .functions
                .get(template)
                .is_some_and(|function| !function.removed_args.is_empty())
    }

    /// Whether `target`'s reduced generator removed its method receiver
    /// ([`MirFunction::removed_args`]), so a call of it passes none.
    pub(in crate::native) fn removes_receiver(&self, target: &str) -> bool {
        self.declarations
            .get(target)
            .is_some_and(|declaration| declaration.has_receiver)
            && self
                .functions
                .get(target)
                .is_some_and(|function| function.removed_args.contains(&0))
    }

    /// Drop from a direct call of `target`'s reduced generator the
    /// arguments that bind the parameters it removed, as upstream rewrites
    /// each call of a generator it removed an argument from: the call binds
    /// against `target`'s full declaration, and a positional or keyword
    /// argument leaves with its place, while an omitted one, whose default
    /// is never evaluated, leaves nothing. A method call's arguments follow
    /// its receiver, so a removed slot past the receiver binds the
    /// declaration's position one lower, and the call's collector
    /// position follows the collector's operand ([`mojito_mir::mir::CallOperands::remove`]).
    /// It gives the operands the call no longer passes.
    pub(in crate::native) fn drop_removed_arguments<T>(
        &self,
        target: &str,
        mut operands: mojito_mir::mir::CallOperands<'_, T>,
    ) -> Vec<T> {
        let (Some(declaration), Some(function)) =
            (self.declarations.get(target), self.functions.get(target))
        else {
            return Vec::new();
        };
        let positional = mojito_mir::mir::removed_argument_operands(
            declaration,
            &function.removed_args,
            operands.args.len(),
        );
        operands.remove(&positional)
    }

    /// Drop from a direct `call` of `target`'s reduced generator the
    /// operands that bind the parameters it removed, as
    /// [`Self::drop_removed_arguments`] does, a receiver the call passes as
    /// its operand 0 ([`mojito_mir::mir::passes_receiver`]) included.
    pub(in crate::native) fn drop_removed_call_arguments<T>(
        &self,
        target: &str,
        mut operands: mojito_mir::mir::CallOperands<'_, T>,
    ) -> Vec<T> {
        let (Some(declaration), Some(function)) =
            (self.declarations.get(target), self.functions.get(target))
        else {
            return Vec::new();
        };
        let positional = mojito_mir::mir::removed_call_operands(
            declaration,
            &function.removed_args,
            operands.args.len(),
        );
        operands.remove(&positional)
    }

    /// Rewrite the resolved method call `instruction`, whose `resolved`
    /// names the instance of `target`, into the `call` of that instance,
    /// as upstream's method call is a `kgen.call` of the method with the
    /// receiver as its operand 0 ([`mojito_mir::mir::passes_receiver`]).
    ///
    /// Where `reduced`, the call passes no operand for a removed argument
    /// ([`Self::drop_removed_arguments`]) and, where the generator removed
    /// its receiver, no receiver either, as upstream's rewritten call names
    /// `k3(q::Holder)_REMOVED_ARG()`. A result adapter over a method that
    /// returns a reference is that reference's read and copy, as lowering
    /// reads a reference result in a value context: the call's destination
    /// becomes a fresh reference, and the instructions that read and copy
    /// it into the old destination are returned, to follow the call.
    pub(super) fn method_call_as_call(
        &self,
        target: &str,
        reduced: bool,
        function: &mut MirFunction,
        instruction: &mut MirInstr,
    ) -> Vec<MirInstr> {
        let MirInstr::MethodCall {
            dest,
            recv,
            resolved: Some(concrete),
            raises,
            result_adapter,
            args,
            capture_accesses,
            spread,
            ..
        } = instruction
        else {
            return Vec::new();
        };
        if reduced {
            self.drop_removed_arguments(target, mojito_mir::mir::CallOperands { args, spread });
        }
        let receiver = !(reduced && self.removes_receiver(target));
        let operands: Vec<Reg> = receiver
            .then_some(*recv)
            .into_iter()
            .chain(args.drain(..))
            .collect();
        let (result, postlude) = result_adapter
            .take()
            .and_then(|adapter| {
                read_reference_result(function, *dest, adapter.constructor, self.lowered_body)
            })
            .unwrap_or((*dest, Vec::new()));
        *instruction = MirInstr::Call {
            dest: result,
            func: mojito_mir::mir::FuncRef::named(concrete),
            raises: raises.take(),
            args: operands,
            capture_accesses: std::mem::take(capture_accesses),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: spread.map(|position| position + usize::from(receiver)),
            result: None,
        };
        postlude
    }

    /// Pass the `deinit` receiver of a direct call of `target` (a template
    /// or one of its instances), the owned value an indirect call of the
    /// method's value passed, as the storage upstream's call consumes, its
    /// `DeinitMem` operand: a memory-only value moves into fresh storage
    /// whose mutable reference replaces `operand`, and the call ends that
    /// storage ([`Self::spill_operand`]). A register-passable value, or a
    /// reference already, is the operand itself. It gives the instructions
    /// that address the value, to precede the call.
    fn address_deinit_receiver(
        &self,
        target: &str,
        function: &mut MirFunction,
        operand: Option<&mut Reg>,
    ) -> Option<Vec<MirInstr>> {
        let operand = operand?;
        let ty = function.reg_types.get(&operand.0)?.clone();
        if !self.spills_deinit_receiver(target, &ty) {
            return None;
        }
        let handle = TyKind::Ref(mojito_types::origin::RefTy {
            referent: ty.clone(),
            origin: mojito_types::origin::Origin::Untracked { mutable: true },
            mutability: mojito_types::origin::Mutability::Mutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
        .into();
        self.spill_operand(
            function,
            operand,
            (ty, handle),
            format!("$deinit_receiver_r{}", operand.0),
        )
    }

    /// Pass the source of each copy constructor's call in `block`, of the
    /// body `function`, that holds a memory-only value in a register (a
    /// promoted parameter's) as the storage its `read copy: Self` takes:
    /// the value's bits go to fresh storage whose immutable reference the
    /// call passes ([`Self::spill_operand`]), as upstream materializes a
    /// temporary for a value passed to a `read` parameter of a memory-only
    /// type. The register keeps the value; the storage, which only the copy
    /// reads, destroys nothing.
    fn address_copied_values(&self, function: &mut MirFunction, block: &mut MirBlock) {
        let mut out = OpBuilder::with_capacity(block.instrs.len());
        for mut instruction in std::mem::take(&mut block.instrs) {
            out.at(&instruction);
            for region in mojito_mir::mir::instruction_regions_mut(&mut instruction) {
                self.address_copied_values(function, region);
            }
            if let MirInstr::Call { func, args, .. } = &mut *instruction
                && let [operand] = args.as_mut_slice()
                && self
                    .template_declaration(&func.0)
                    .is_some_and(|declaration| {
                        mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
                            .is_some_and(|(_, member)| member.starts_with("__copyinit__"))
                            && mojito_mir::mir::returns_out_self(
                                &declaration.lowered_name,
                                declaration,
                            )
                    })
                && let Some(ty) = function.reg_types.get(&operand.0).cloned()
                && !matches!(ty.kind(), TyKind::Ref(_))
                && !self.source.declarations.register_passable(&ty)
            {
                let handle = TyKind::Ref(mojito_types::origin::RefTy {
                    referent: ty.clone(),
                    origin: mojito_types::origin::Origin::Untracked { mutable: false },
                    mutability: mojito_types::origin::Mutability::Immutable,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                })
                .into();
                let name = format!("$copied_r{}", operand.0);
                let spill = self
                    .spill_operand(function, operand, (ty, handle), name)
                    .unwrap_or_default();
                // The copy reads the spilled value last.
                let end = spill.iter().find_map(|spilled| match spilled {
                    MirInstr::StackAllocation { dest, .. } => {
                        Some(MirInstr::StackAllocLifetimeEnd {
                            values: vec![*dest],
                        })
                    }
                    _ => None,
                });
                out.extend(spill);
                out.push_op(instruction);
                out.extend(end);
                continue;
            }
            out.push_op(instruction);
        }
        block.instrs = out.finish();
    }

    /// Spill the value `operand` holds, of type `ty`, to fresh storage of
    /// `function`'s and replace `operand` by a reference of type `handle`
    /// to it: the instructions that address the value. A lowered body's
    /// storage is a `pop.stack_allocation`
    /// ([`mojito_mir::mir::spill_to_allocation`]); any other body's is a
    /// slot named `name`, which `lower-memory` lowers so.
    fn spill_operand(
        &self,
        function: &mut MirFunction,
        operand: &mut Reg,
        (ty, handle): (Ty, Ty),
        name: String,
    ) -> Option<Vec<MirInstr>> {
        let span = function
            .spans
            .0
            .get(&operand.0)
            .map(|(span, _)| span.clone());
        let reference = mojito_mir::mir::fresh_register(function, handle, span.as_ref());
        if self.lowered_body {
            let value = std::mem::replace(operand, reference);
            let (_, spill) =
                mojito_mir::mir::spill_to_allocation(value, &ty, reference, &mut |ty| {
                    mojito_mir::mir::fresh_register(function, ty, span.as_ref())
                });
            return Some(spill.into());
        }
        let slot = VarId::try_from(function.n_vars).ok()?;
        let value = std::mem::replace(operand, reference);
        function.n_vars += 1;
        function.var_names.push(name);
        function.var_tys.insert(slot, ty.clone());
        Some(vec![
            MirInstr::DefVar {
                var: slot,
                src: value,
                binding_ty: Some(ty.clone()),
                in_place: false,
            },
            MirInstr::MakeRef {
                dest: reference,
                place: MirPlace::root(slot, Some(ty)),
            },
        ])
    }

    /// Rewrite the subscript read `instruction` of `accessor`, whose
    /// contract names its instance, into the `call` of that instance, as
    /// upstream's `a[i]` is the call `a.__getitem__(i)`: the receiver is
    /// operand 0 and the indexes follow in the accessor's layout
    /// ([`Self::method_call_as_call`]). A reference the accessor returns
    /// that the read's destination holds as a value is read and copied
    /// into it by the instructions returned, to follow the call. A read of
    /// a generator without its receiver is the receiverless call
    /// [`Self::shed_subscript_read`] makes.
    fn subscript_read_as_call(
        &self,
        accessor: &DroppedOperands,
        function: &mut MirFunction,
        instruction: &mut MirInstr,
    ) -> Vec<MirInstr> {
        let target = accessor.target.as_str();
        let declared = self
            .declarations
            .get(target)
            .filter(|_| !accessor.reduced || !self.removes_receiver(target));
        let Some(declared) = declared else {
            self.shed_subscript_read(instruction, accessor);
            return Vec::new();
        };
        let dest = match instruction {
            MirInstr::Index { dest, .. } | MirInstr::MultiIndex { dest, .. } => Some(*dest),
            _ => None,
        };
        let value_of_reference = declared.returns_reference
            && dest
                .and_then(|dest| function.reg_types.get(&dest.0))
                .is_some_and(|ty| mojito_mir::mir::addressed_receiver(ty).is_none());
        if !mojito_mir::mir::subscript_read_call(instruction, &declared.call_layout()) {
            self.shed_subscript_read(instruction, accessor);
            return Vec::new();
        }
        let postlude = self.method_call_as_call(target, accessor.reduced, function, instruction);
        let (Some(dest), true, MirInstr::Call { dest: result, .. }) =
            (dest, value_of_reference, &mut *instruction)
        else {
            return postlude;
        };
        let Some((reference, postlude)) =
            read_reference_result(function, dest, None, self.lowered_body)
        else {
            return postlude;
        };
        *result = reference;
        postlude
    }

    /// Shed from the subscript read `instruction` of an accessor's reduced
    /// generator the operands `dropped` names, as upstream's rewritten call
    /// passes none for the accessor's removed arguments: an `index.get`
    /// whose one operand goes becomes a multi-subscript with none, and a
    /// read of a generator without its receiver the `call` of it.
    fn shed_subscript_read(&self, instruction: &mut MirInstr, dropped: &DroppedOperands) {
        let declared = self
            .declarations
            .get(dropped.target.as_str())
            .filter(|_| self.removes_receiver(&dropped.target));
        if let Some(declared) = declared
            && mojito_mir::mir::receiverless_subscript_call(instruction, declared)
            && let MirInstr::Call { args, spread, .. } = instruction
        {
            mojito_mir::mir::CallOperands { args, spread }.remove(&dropped.positional);
            return;
        }
        mojito_mir::mir::shed_subscript_operands(instruction, &dropped.positional);
    }

    /// [`Self::removed_params`] of `template` as binders, each with the
    /// spelling its declaration gives it: its own, an enclosing body's, or
    /// its struct's.
    fn removed_binders(&self, template: &str, reduced: bool) -> Vec<ParamRef> {
        let removed = self.removed_params(template, reduced);
        if removed.is_empty() {
            return Vec::new();
        }
        let scope = self.binder_scope(template);
        removed
            .iter()
            .map(|id| {
                scope
                    .iter()
                    .chain(
                        self.structs
                            .get(&id.owner)
                            .into_iter()
                            .flat_map(mojito_mir::mir::MirStructDeclaration::argument_binders),
                    )
                    .find(|decl| decl.id() == id)
                    .map_or_else(
                        || ParamRef {
                            id: id.clone(),
                            name: id.owner.clone(),
                        },
                        ParamDecl::binder,
                    )
            })
            .collect()
    }

    /// The instance arguments of `target`'s parameters `decls` under
    /// `bindings`: [`bound_argument`] of each past the `owner_covered` decls that
    /// restate the owner's parameters, without those the body removed.
    pub(super) fn own_arguments(
        &self,
        decls: &[ParamDecl],
        bindings: &Bindings,
        target: &str,
        owner_covered: usize,
    ) -> Result<Vec<InstanceArg>, MonoError> {
        let removed = self.removed_params(target, bindings.reduced);
        decls
            .iter()
            .skip(owner_covered)
            .filter(|decl| !removed.contains(decl.id()))
            .map(|decl| bound_argument(decl, bindings, target))
            .collect()
    }

    /// The values of `target`'s own origin `mut=` binders its generator
    /// keeps, in declared order: upstream's generator is keyed on every
    /// parameter it keeps, so a body reading `mut` has one instance per
    /// mutability, though no instance argument carries the binder. A kept
    /// binder the call's arguments leave undecided (an argument over an
    /// erased struct instance's `mut`) is erased
    /// ([`CtValue::RemovedArg`]) and joins `bindings`' removed parameters,
    /// as [`owner_argument`] erases a struct's.
    pub(super) fn mutability_arguments(
        &self,
        declaration: &MirFunctionDeclaration,
        bindings: &mut Bindings,
        target: &str,
    ) -> Result<Vec<InstanceArg>, MonoError> {
        let removed = self
            .functions
            .get(target)
            .map_or(&[][..], |function| function.removed_params.as_slice());
        let decls = &declaration.param_decls;
        declaration
            .mutability_binders()
            .filter(|decl| {
                !removed.contains(decl.id())
                    && mojito_symbol::symbol::owns_binder(target, &decl.id().owner)
            })
            .map(|decl| {
                let binder = decl.binder();
                if !bindings.values.contains_key(&binder) && !bindings.removed.contains(&binder) {
                    bindings.removed.push(binder);
                }
                owner_argument(decl, decls, bindings, target)
            })
            .collect()
    }

    /// Demand the instance of `template` under `bindings`. A member whose
    /// `where` clause these bindings disprove is not part of its owner's
    /// instance, so demanding it is an error.
    pub(super) fn enqueue(
        &mut self,
        template: &str,
        mut bindings: Bindings,
        arguments: Vec<InstanceArg>,
    ) -> Result<String, MonoError> {
        bindings.erase_origins();
        bindings.reduced = self.reduces(template, &bindings);
        // The generator without the unused arguments is the clone the
        // pipeline made of it, where the program or the package holds one
        // (a package body's finish makes it), whose every
        // direct call names it: a call the elaborator binds as direct (a
        // library body's protocol call) names it too. The template's record
        // holds the arguments the clone removed, which the call drops.
        let clone = bindings
            .reduced
            .then(|| mojito_symbol::symbol::removed_argument_symbol(template))
            .filter(|clone| self.functions.contains_key(clone.as_str()));
        let template = match clone.as_deref() {
            Some(clone) => {
                bindings.reduced = false;
                clone
            }
            None => template,
        };
        // A call names the generator without its unused arguments, a clone
        // no backend reaches from the type: only a full demand is an entry.
        let member = if bindings.reduced
            || mojito_symbol::symbol::removed_argument_generator(template) != template
        {
            None
        } else {
            self.table_owner(template, &bindings)
        };
        if let Some(declaration) = self.declarations.get(template)
            && let Availability::Disproven(message) = self.availability(declaration, &bindings)
        {
            let instance = bindings
                .self_instance
                .as_ref()
                .map_or_else(|| "this instance".to_string(), |(_, ty)| format!("`{ty}`"));
            return Err(self.error(
                Some(template),
                format!(
                    "member `{template}`, which is unavailable in {instance}{}",
                    message.map_or_else(String::new, |message| format!(": {message}"))
                ),
            ));
        }
        let mut arguments = arguments;
        let owner = match bindings.self_instance.as_ref() {
            // A method that removed one of its struct's parameters is a
            // generator over the ones it kept, as upstream's method
            // generator lists them before its own: it names no owner
            // instance, and its kept owner arguments lead its own: a
            // lifecycle member too, which each struct instance's member
            // table names, and a constructor, which each
            // construction names.
            Some((owner_template, _))
                if self
                    .removed_params(template, bindings.reduced)
                    .iter()
                    .any(|id| *id.owner == **owner_template) =>
            {
                let removed = self.removed_params(template, bindings.reduced);
                let decls = self
                    .structs
                    .get(owner_template.as_str())
                    .map_or_default(|owner| owner.param_decls.as_slice());
                arguments = ParamDecl::instance_binders(decls)
                    .filter(|decl| !removed.contains(decl.id()))
                    .map(|decl| owner_argument(decl, decls, &bindings, template))
                    .chain(arguments.into_iter().map(Ok))
                    .collect::<Result<_, _>>()?;
                None
            }
            Some((_, instance))
                if let Some((name, _)) = instance.kind().as_non_simd_struct()
                    && !instance.is_numeric_literal()
                    && !instance.is_string_literal()
                    && !instance.is_pointer_layout() =>
            {
                Some(name.to_string())
            }
            // The `SIMD` bridge, a literal, and a `Pointer`, whose
            // application keeps its template name, are no struct instance a
            // member retargets to (R1558): their owner arguments lead the
            // member's own, as a generator's kept ones do, so `Int`'s and
            // `UInt`'s instances of one member are two, as are
            // `(2.5).__neg__`'s and `(1.5).__neg__`'s, and a pointer's to
            // each pointee.
            Some((owner_template, _)) => {
                let decls = self
                    .structs
                    .get(owner_template.as_str())
                    .map_or_default(|owner| owner.param_decls.as_slice());
                arguments = ParamDecl::instance_binders(decls)
                    .map(|decl| owner_argument(decl, decls, &bindings, template))
                    .chain(arguments.into_iter().map(Ok))
                    .collect::<Result<_, _>>()?;
                None
            }
            None => None,
        };

        // Origins erase from the runtime ABI and from the instance symbol, so
        // two arguments differing only in an origin, a type's or a value's
        // type's, name the same native instance; keying on them would mint a
        // second instance under the same symbol and collide with the first.
        let key = InstanceKey {
            template: template.to_string(),
            arguments: arguments
                .into_iter()
                .map(|argument| match argument {
                    InstanceArg::Ty(ty) => InstanceArg::Ty(erase_origins(&ty)),
                    InstanceArg::Value(value) => InstanceArg::Value(value.erase_origins()),
                })
                .collect(),
            owner,
            reduced: bindings.reduced,
        };
        if let Some(&index) = self.instance_index.get(&key) {
            let name = self.instances[index].1.clone();
            self.record_struct_member(member.as_ref(), &name);
            self.note_reference(&name);
            return Ok(name);
        }
        // The one elaboration bound: counted where an instance is demanded,
        // so a wide and a deep explosion both stop here.
        if self.instances.len() >= INSTANCE_BUDGET {
            return Err(self.error(
                Some(template),
                format!("instantiation past the {INSTANCE_BUDGET}-instance budget"),
            ));
        }
        // A generic struct's method takes its concrete owner's spelling
        // (`List$mono$TInt.grow`), so lowering's name-composed constructor
        // and overload lookups against the instance struct name keep working.
        // A template whose removed parameters left no argument is still an
        // instance (`f$mono`), never the template itself.
        let spelled = !key.arguments.is_empty()
            || self
                .removed_params(template, key.reduced)
                .iter()
                .any(|id| key.owner.is_none() || !self.structs.contains_key(&id.owner));
        // The generator a direct call names with the unused arguments
        // removed is a clone of its own, as upstream's `_REMOVED_ARG`.
        let reduced_template;
        let template_spelling = if key.reduced {
            reduced_template = mojito_symbol::symbol::removed_argument_symbol(template);
            reduced_template.as_str()
        } else {
            template
        };
        let name = if let Some(owner) = &key.owner {
            let base = mojito_symbol::symbol::retarget_method_symbol(template_spelling, owner)
                .ok_or_else(|| {
                    self.error(
                        Some(template),
                        format!("owner-bound instance `{template}` is not a method symbol"),
                    )
                })?;
            if spelled {
                mojito_symbol::symbol::instance_symbol(&base, &key.arguments)
            } else {
                base
            }
        } else if spelled {
            mojito_symbol::symbol::instance_symbol(template_spelling, &key.arguments)
        } else {
            template_spelling.to_string()
        };
        // Two clones of one method whose owner instance and arguments agree
        // differ only in pointer provenance (a clone origin binder with and
        // without an interior projection), which erases natively: the second
        // is the instance the first already names. So is a member of one
        // template demanded once through its owner instance and once as the
        // generator its removed owner parameters leave, when the owner
        // instance spells nothing the template does not (`StringSpan`).
        if self.instances.iter().any(|(known, n)| {
            n == &name
                && known.arguments == key.arguments
                && ((known.owner.is_some()
                    && known.owner == key.owner
                    && self
                        .functions
                        .get(known.template.as_str())
                        .zip(self.functions.get(template))
                        .is_some_and(|(known_body, template_body)| {
                            functions_equivalent(
                                (
                                    known_body,
                                    Signature::of(self.declarations.get(known.template.as_str())),
                                ),
                                (
                                    template_body,
                                    Signature::of(self.declarations.get(template)),
                                ),
                            )
                        }))
                    || (known.template == key.template && known.reduced == key.reduced))
        }) {
            self.record_struct_member(member.as_ref(), &name);
            self.note_reference(&name);
            return Ok(name);
        }
        if (name != template && self.functions.contains_key(name.as_str()))
            || self.instance_names.contains_key(&name)
        {
            return Err(self.error(
                Some(template),
                format!("concrete instance symbol `{name}` collides with an existing declaration"),
            ));
        }
        self.instance_index
            .insert(key.clone(), self.instances.len());
        self.instance_names
            .insert(name.clone(), self.instances.len());
        // A destructor, a copy, and a move constructor are references of
        // each body that drops, copies, or moves its struct
        // (`enqueue_lifecycle_members`), and a constructor of each body that
        // calls it, not members of every value's closure.
        if let Some((owner, method)) = mojito_symbol::symbol::split_method_symbol(&name)
            && method.starts_with("__del__")
        {
            self.lifecycle_instances
                .entry(owner.to_string())
                .or_default()
                .push(self.instances.len());
        }
        self.instances.push((key.clone(), name.clone()));
        self.states.push(InstanceState::Pending);
        self.references.push(Vec::new());
        self.queue.push_back((key, bindings));
        self.record_struct_member(member.as_ref(), &name);
        self.note_reference(&name);
        Ok(name)
    }

    /// The concrete struct whose member table records an instance of
    /// `template` under `bindings`, with the key it records it under: its
    /// owner instance, the `SIMD` instance its bound dtype and length or
    /// the `StringLiteral` instance its bound text names, else its non-generic owner, when `template` is a member a backend
    /// reaches from its struct's type ([`Self::table_key`]). `None` for any
    /// other function.
    fn table_owner(&mut self, template: &str, bindings: &Bindings) -> Option<(String, String)> {
        let key = self.table_key(template)?;
        let name = if let Some((name, _)) = bindings
            .self_instance
            .as_ref()
            .and_then(|(_, ty)| ty.kind().as_non_simd_struct())
        {
            name.to_string()
        } else {
            let owner = mojito_symbol::symbol::split_method_symbol(template)?.0;
            self.slot_instance_ty(owner, bindings)
                .as_ref()
                .and_then(mojito_symbol::symbol::member_table_name)
                .map_or_else(|| owner.to_string(), std::borrow::Cow::into_owned)
        };
        Some((name, key))
    }

    /// The closed `SIMD` or string literal type a member of `owner`
    /// instantiates at, when `owner` is `SIMD` and `bindings` binds its
    /// dtype and length, or `StringLiteral` and they bind its text: such a
    /// receiver carries its instance in its slots, not as a
    /// `self_instance`.
    fn slot_instance_ty(&self, owner: &str, bindings: &Bindings) -> Option<Ty> {
        let simd = owner == LangItem::Simd.linked();
        if !simd && owner != LangItem::StringLiteral.linked() {
            return None;
        }
        let arguments = self
            .structs
            .get(owner)?
            .argument_binders()
            .map(|decl| {
                bindings
                    .values
                    .get(&decl.binder())
                    .cloned()
                    .map(TyArg::expr)
            })
            .collect::<Option<Vec<_>>>()?;
        let ty = Ty::new(TyKind::Struct(SymbolRef::new(owner), arguments));
        let closed = if simd {
            mojito_types::types::simd_shape(ty.kind()).is_some()
        } else {
            mojito_symbol::symbol::member_table_name(&ty).is_some()
        };
        closed.then_some(ty)
    }

    /// The key a struct's member table records an instance of the method
    /// `template` under, when a backend reaches it from the struct's type:
    /// a lifecycle member under its bare name (`__deinit__`); another
    /// special method or a requirement of a trait the struct declares
    /// (`MirDeclarations::reached_from_type`) under the template's method
    /// spelling, overload qualifier included (`__eq__$ov$Self`), as
    /// upstream's struct nests these members and its conformances' witness
    /// tables name them. `None` for any other function, and for a
    /// constructor, which is the instance its construction names.
    fn table_key(&mut self, template: &str) -> Option<String> {
        if let Some(key) = self.table_keys.get(template) {
            return key.clone();
        }
        let key =
            mojito_symbol::symbol::split_method_symbol(template).and_then(|(owner, method)| {
                let base = method.split('$').next().unwrap_or(method);
                if base == "__init__" {
                    return None;
                }
                if mojito_mir::mir::LIFECYCLE_MEMBERS.contains(&base) {
                    return Some(base.to_string());
                }
                // Only the `Writable` witness is reached from the type; a
                // `write_to` over any other writer is an ordinary overload.
                if matches!(base, "write_to" | "write_repr_to") && !self.writes_protocol(template) {
                    return None;
                }
                self.source
                    .declarations
                    .reached_from_type(owner, method)
                    .then(|| method.to_string())
            });
        self.table_keys.insert(template.to_string(), key.clone());
        key
    }

    /// Record `instance` under the key `member` names in its struct's
    /// output declaration's member table, or in the one it gets when
    /// declared, as upstream's struct nests the member instances it owns:
    /// a full instance, never the generator a call names without its
    /// unused arguments.
    fn record_struct_member(&mut self, member: Option<&(String, String)>, instance: &str) {
        let Some((name, key)) = member else {
            return;
        };
        if let Some(&position) = self.output_struct_positions.get(name) {
            self.output_structs[position].record_member(key, instance);
            return;
        }
        let pending = self.pending_struct_members.entry(name.clone()).or_default();
        if !pending
            .iter()
            .any(|(known, symbol)| known == key && symbol == instance)
        {
            pending.push((key.clone(), instance.to_string()));
        }
    }

    /// Materialize every pending instance on the queue, the instances their
    /// bodies enqueue included.
    fn drain(&mut self) -> Result<(), MonoError> {
        while let Some((key, bindings)) = self.next_pending() {
            self.materialize(&key, &bindings)?;
        }
        Ok(())
    }

    /// Record `name` as a reference of the instance being materialized.
    fn note_reference(&mut self, name: &str) {
        if let Some(frame) = self.reference_frames.last_mut() {
            frame.push(name.to_string());
        }
    }

    /// Materialize the reference closure of the instances at `roots` — the
    /// instances their bodies demanded, the destructors its drops run among
    /// them, the other lifecycle members of every struct its types name,
    /// theirs, and so on — and return the positions of its
    /// completed members. A pending instance off the closure stays queued
    /// for the outer drain, so a failure there is not this demand's. A path
    /// into an instance being materialized is a cycle in the parameter
    /// domain.
    fn materialize_closure(&mut self, roots: &[usize]) -> Result<Vec<usize>, MonoError> {
        // Each member beside whether a call reaches it, rather than only a
        // value of its struct.
        let mut pending: Vec<_> = roots.iter().rev().map(|&root| (root, true)).collect();
        let mut seen = HashSet::new();
        let mut structs = HashSet::new();
        let mut closure = Vec::new();
        // A member the elaborator refused refuses the application once the
        // closure past it is built, as `mono` materializes all of it.
        #[cfg(feature = "dialect")]
        let mut refused = None;
        while let Some((index, called)) = pending.pop() {
            // A lifecycle member being materialized is the struct whose
            // layout this evaluation answers; no call reaches it.
            if self.states[index] == InstanceState::Active && !called || !seen.insert(index) {
                continue;
            }
            #[cfg(feature = "dialect")]
            if let Some(application) = self.demand_stack.last().cloned()
                && let Some(blocker) = self.closure_blocker(&application, index)
            {
                if !matches!(blocker, seam::Blocker::Refused { .. }) {
                    return Err(self.block_on(&application, blocker));
                }
                refused.get_or_insert((application, blocker));
                pending.extend(self.references[index].iter().filter_map(|name| {
                    self.instance_names.get(name).map(|&member| (member, true))
                }));
                continue;
            }
            match self.states[index] {
                InstanceState::Pending => {
                    let key = self.instances[index].0.clone();
                    let bindings = self
                        .queue
                        .iter()
                        .find(|(queued, _)| *queued == key)
                        .map(|(_, bindings)| bindings.clone())
                        .expect("a pending instance is queued");
                    self.materialize(&key, &bindings)?;
                }
                InstanceState::Failed => {
                    return Err(self.error(
                        None,
                        format!(
                            "compile-time application reaches `{}`, which failed to elaborate",
                            self.instances[index].1
                        ),
                    ));
                }
                // The fragment would call an instance whose body is still
                // being written: the evaluation requires itself.
                InstanceState::Active => {
                    let path = self
                        .demand_stack
                        .iter()
                        .map(String::as_str)
                        .chain(std::iter::once(self.instances[index].1.as_str()))
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    return Err(self.error(
                        None,
                        format!(
                            "function instantiation in parameter domain that recursively \
                             requires itself: {path}"
                        ),
                    ));
                }
                InstanceState::Completed => {}
            }
            if self.states[index] == InstanceState::Completed {
                closure.push(index);
                let lifecycle = self.lifecycle_references(index, &mut structs);
                pending.extend(lifecycle.into_iter().map(|member| (member, false)));
            }
            pending.extend(
                self.references[index]
                    .iter()
                    .filter_map(|name| self.instance_names.get(name).map(|&member| (member, true))),
            );
        }
        #[cfg(feature = "dialect")]
        if let Some((application, blocker)) = refused {
            return Err(self.block_on(&application, blocker));
        }
        Ok(closure)
    }

    /// The lifecycle members of the structs the completed instance at
    /// `index` names in its types, fields of fields included, that no
    /// earlier member named (`structs`): its materialized body's, or those
    /// the elaborator listed of the instance it built.
    fn lifecycle_references(&self, index: usize, structs: &mut HashSet<String>) -> Vec<usize> {
        let instance = &self.instances[index].1;
        let mut types: Vec<Ty> = match self.output_positions.get(instance) {
            Some(&position) => {
                let (name, function) = &self.output_functions[position];
                let mut types: Vec<Ty> =
                    function_types(function, self.instance_signature(name)).collect();
                push_instruction_types(&function.body, &mut types);
                types
            }
            None => self
                .instance_types
                .get(instance)
                .cloned()
                .unwrap_or_default(),
        };
        let mut references = Vec::new();
        while let Some(ty) = types.pop() {
            collect_nested_types(&ty, &mut types);
            let Some((name, _)) = ty.kind().as_non_simd_struct() else {
                continue;
            };
            if !structs.insert(name.to_string()) {
                continue;
            }
            if let Some(&declared) = self.output_struct_positions.get(name.as_str()) {
                types.extend(
                    self.output_structs[declared]
                        .fields
                        .iter()
                        .map(|(_, ty)| ty.clone()),
                );
            }
            references.extend(
                self.lifecycle_instances
                    .get(name.as_str())
                    .into_iter()
                    .flatten(),
            );
        }
        references
    }

    /// The name the instance `key` was demanded under.
    pub(in crate::native) fn instance_name(&self, key: &InstanceKey) -> &str {
        let index = self.instance_index[key];
        self.instances[index].1.as_str()
    }

    pub(super) fn materialize(
        &mut self,
        key: &InstanceKey,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        #[cfg(feature = "dialect")]
        if self.builder == seam::Builder::Elaborator {
            return Err(self.error(
                Some(&key.template),
                format!(
                    "`{}` would be materialized by `mono` while the elaborator over the \
                     dialects builds the instances",
                    self.instance_name(key)
                ),
            ));
        }
        let index = self.instance_index[key];
        self.states[index] = InstanceState::Active;
        self.reference_frames.push(Vec::new());
        let enclosing_lowered = self.lowered_body;
        let result = self.materialize_body(key, bindings);
        self.lowered_body = enclosing_lowered;
        self.references[index] = self.reference_frames.pop().unwrap_or_default();
        self.states[index] = if result.is_ok() {
            InstanceState::Completed
        } else {
            InstanceState::Failed
        };
        result
    }

    fn materialize_body(
        &mut self,
        key: &InstanceKey,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let name = self.instance_name(key).to_string();
        // A package record the body's materialization reached that does
        // not decode outranks the symptom its miss caused, as the program's
        // own view's does in `run`.
        let reached = self.functions.reached(&key.template);
        if !reached.is_empty() {
            return Err(MonoError {
                kind: MonoErrorKind::Decode,
                function: Some(key.template.clone()),
                construct: reached.join("; "),
            });
        }
        let findings = self.functions.findings(&key.template);
        let template = self.functions.get(key.template.as_str()).ok_or_else(|| {
            let reason = if findings.is_empty() {
                String::new()
            } else {
                format!(": {}", findings.join("; "))
            };
            self.error(
                Some(&key.template),
                format!("callee `{}` has no MIR body{reason}", key.template),
            )
        })?;
        if !findings.is_empty() {
            return Err(MonoError {
                kind: MonoErrorKind::Verify,
                function: Some(key.template.clone()),
                construct: findings.join("; "),
            });
        }
        self.lowered_body = template.is_lowered_only();
        // Each direct call of a generator that removed an argument passes
        // it no operand, as upstream's `RemoveUnusedParams` rewrote the call
        // to name the clone without it, so the instance computes none, nor
        // the default of one the call leaves out. The callees whose removals
        // the body was read through answer first, then every other callee
        // ([`Self::drop_removed_arguments`]).
        let arguments = mojito_mir::mir::with_removed_argument_forwards_erased(
            &key.template,
            template,
            &self.source.declarations,
            &|callee| {
                template
                    .callee_removed_args
                    .iter()
                    .find(|(name, _)| name == callee)
                    .map(|(_, slots)| slots.as_slice())
                    .or_else(|| {
                        self.functions
                            .get(callee)
                            .map(|function| function.removed_args.as_slice())
                    })
            },
        );
        let template = arguments.as_ref().map_or(template, |(view, _)| view);
        let mut undefined_operands = arguments.as_ref().map(|(_, operands)| operands.clone());
        // The generator a direct call names has its unused arguments
        // removed, from its body and its declaration alike.
        let reduced = key
            .reduced
            .then(|| self.declarations.get(key.template.as_str()))
            .flatten()
            .map(|declaration| {
                mojito_mir::mir::without_removed_arguments(
                    template,
                    declaration,
                    &template.removed_args,
                )
            });
        // A removed argument's entry register a call still passes keeps
        // its type until the call drops it, as a kept operand does.
        if let Some((view, _)) = &reduced {
            undefined_operands.get_or_insert_with(Vec::new).extend(
                template
                    .entry_regs
                    .iter()
                    .filter(|reg| {
                        !view.entry_regs.contains(reg) && view.reg_types.contains_key(&reg.0)
                    })
                    .copied(),
            );
        }
        let template = reduced.as_ref().map_or(template, |(view, _)| view);
        // Each call of a generator that removed a parameter passes it no
        // argument, as upstream's `RemoveUnusedParams` rewrote the call, so
        // the instance evaluates none.
        let forwarded = mojito_mir::mir::with_removed_forwards_erased(
            &key.template,
            template,
            &self.source.declarations,
            &|callee| Some(self.removed_params(callee, true)),
        );
        let template = forwarded.as_ref().unwrap_or(template);
        let bindings = &self.body_bindings(key, bindings);
        // A type or a parameter argument may carry the application of a
        // lowered function (`SIMD[dt, L[0]]`), which only running it
        // answers: each one a substitution meets is demanded, and the
        // template is substituted again with its value.
        let mut function = loop {
            self.applications.pending.borrow_mut().clear();
            self.unreached_failures.clear();
            let substituted = self.substituted(&key.template, template, bindings);
            if !self.answer_pending(&key.template, bindings)? {
                break substituted?;
            }
        };
        let unreached_failures = std::mem::take(&mut self.unreached_failures);
        function.removed_params.clear();
        function.callee_removed_params.clear();
        function.callee_removed_args.clear();
        function.removed_args.clear();
        expand_pack_spreads(&key.template, &mut function)?;
        failure::discharge_comptime_asserts(&mut function).map_err(|construct| MonoError {
            kind: MonoErrorKind::Instantiation,
            ..self.error(Some(&key.template), construct)
        })?;
        self.discharge_rebinds(&key.template, &mut function)?;
        let mut blocks = std::mem::take(&mut function.body);
        let answered = self.answer_param_constants(
            &key.template,
            &mut blocks,
            bindings,
            &mut FrameSlots {
                n_regs: &mut function.n_regs,
                reg_types: &mut function.reg_types,
                n_vars: &mut function.n_vars,
                var_names: &mut function.var_names,
                var_tys: &mut function.var_tys,
                lowered: self.lowered_body,
            },
            true,
        );
        function.body = blocks;
        answered
            .and_then(|()| failure::reached_failure(&function.body, unreached_failures))
            .map_err(|mut error| {
                error.function.get_or_insert_with(|| key.template.clone());
                error
            })?;
        self.close_lane_masks(&key.template, &mut function)?;
        self.enclosing.clone_from(bindings);
        self.instantiate_nested_bodies(&key.template, &function.reg_types, &mut function.body)?;
        self.name_function_value_instances(&key.template, &mut function.body)?;
        self.constant_values = function_constant_values(&function);
        self.callable_targets = callable_targets(&function);
        self.closure_captures = function_closure_captures(&function);
        self.constant_values
            .extend(self.callable_targets.iter().map(|(reg, (target, _))| {
                (
                    *reg,
                    CtValue::FuncSymbol(FuncSymbolRef::bare(target.as_str())),
                )
            }));
        // Take the blocks out so call rewriting can read the function's
        // substituted register-type table without aliasing its body.
        let mut blocks = std::mem::take(&mut function.body);
        let arguments = parameter_argument_regs(&mut blocks);
        self.rewrite_blocks(&key.template, &mut function, &mut blocks)?;
        function.body = blocks;
        erase_dropped_argument_reads(&mut function, &arguments);
        if let Some(operands) = undefined_operands {
            shed_dropped_operand_types(&mut function, &operands);
        }
        erase_folded_generic_callees(&mut function);

        let mut owned_pack = None;
        if let Some(declaration) = reduced
            .map(|(_, declaration)| declaration)
            .or_else(|| self.declarations.get(key.template.as_str()).cloned())
        {
            let declaration =
                self.function_instance_declaration(&key.template, declaration, bindings, &name)?;
            owned_pack = mojito_mir::mir::owned_pack_slot(&declaration);
            self.output_decl_positions
                .insert(name.clone(), self.output_function_decls.len());
            self.output_function_decls.push(declaration);
        }
        self.discover_structs(&key.template, &name, &function)?;
        // The `comptime for` of a pack's library destructor, unrolled
        // after `lower-lit`, so no `consume.var` ends its slot.
        mojito_mir::mir::refine_pack_drops(&mut function, owned_pack, false, &|ty| {
            self.source.declarations.drop_runs_no_code(ty)
        });
        self.name_lifecycle_calls(&key.template, &mut function)?;
        // An instance's destructor names only a member available in it.
        self.lower_instance_consumes(&mut function);
        // A symbolic literal's truth test is its instance's `__bool__` body.
        mojito_mir::mir::lower_scalar_truth(&mut function);
        // A drop naming no destructor destroys its parts, each by the
        // destructor it names: a lowered body's storage through the
        // destroys the consumes then lower.
        self.expand_by_type_drops(&key.template, &mut function)?;
        self.lower_instance_consumes(&mut function);
        // A copy of `Variant` storage naming no constructor copies its
        // payload by the constructor each alternative names.
        self.expand_by_type_copies(&key.template, &mut function)?;
        mojito_mir::mir::lower_drops(&mut function, &|ty| {
            self.source.declarations.register_passable(ty)
        });
        mojito_mir::mir::lower_copies_and_moves(
            &mut function,
            &|instance| self.template_declaration(instance),
            false,
        );
        let mut body = std::mem::take(&mut function.body);
        self.address_copied_values(&mut function, &mut body);
        function.body = body;
        // A register move whose type names no `__moveinit__` moves its
        // bits.
        mojito_mir::mir::forward_unnamed_moves(&mut function);
        // A copy whose type's copy runs no code is the value itself.
        mojito_mir::mir::forward_trivial_copies(&mut function, &|ty| {
            self.instance_copy_runs_no_code(ty)
        });
        // A lowered body's instance is lowered MIR, which holds no slot.
        if self.lowered_body && !function.is_lowered() {
            return Err(self.error(
                Some(&key.template),
                format!(
                    "the instance of a lowered body keeps {} variable slots",
                    function.n_vars
                ),
            ));
        }
        // The ops the instance folded or erased take their registers'
        // types and spans with them, as MLIR's do, and the instance counts
        // only the registers it names, as a function op's values are the
        // ones its ops define.
        mojito_mir::mir::settle_registers(&mut function);
        ensure_concrete_function(
            &key.template,
            &name,
            (&function, self.instance_signature(&name)),
        )?;
        self.output_positions
            .insert(name.clone(), self.output_functions.len());
        self.output_functions.push((name, function));
        Ok(())
    }

    /// The bindings the body of the instance `key`, demanded under
    /// `bindings`, substitutes under: the parameters its generator removed
    /// stay bound, and layout and application queries are answered.
    pub(super) fn body_bindings(&self, key: &InstanceKey, bindings: &Bindings) -> Bindings {
        let mut removed = bindings.removed.clone();
        removed.extend(
            self.removed_binders(&key.template, key.reduced)
                .into_iter()
                .filter(|binder| {
                    key.owner.is_none() || !self.structs.contains_key(&binder.id.owner)
                }),
        );
        Bindings {
            layout: self.layout_oracle(),
            applications: Some(Rc::clone(&self.applications)),
            removed,
            ..bindings.clone()
        }
    }

    /// The declaration of the instance `name` of `template`, from the
    /// template's `declaration` under `bindings`: substituted, named for
    /// the instance, with no parameter, availability, or enclosing body
    /// left, and each constructed default naming its instance.
    pub(in crate::native) fn function_instance_declaration(
        &mut self,
        template: &str,
        mut declaration: MirFunctionDeclaration,
        bindings: &Bindings,
        name: &str,
    ) -> Result<MirFunctionDeclaration, MonoError> {
        substitute_declaration(&mut declaration, bindings)?;
        name.clone_into(&mut declaration.lowered_name);
        declaration.param_decls.clear();
        declaration.availability.clear();
        declaration.enclosing = None;
        self.instantiate_constructed_defaults(template, &mut declaration)?;
        Ok(declaration)
    }

    /// A copy of `template` with its compile-time ops elaborated and
    /// `bindings` substituted through it.
    fn substituted(
        &mut self,
        name: &str,
        template: &MirFunction,
        bindings: &Bindings,
    ) -> Result<MirFunction, MonoError> {
        let mut function = template.clone();
        // A destroy through `Deinitable`'s witness is the destroy of its
        // element, which substitution closes and the instance names.
        mojito_mir::mir::fold_destroy_witnesses(&mut function, &|_| true);
        // The instance folds each witness call as the call of its
        // requirement, which `rewrite_blocks` resolves to the member the
        // receiver's conformance records, as upstream's elaborator folds a
        // `kgen.call_param` of `#kgen.get_witness` into a `kgen.call`.
        mojito_mir::mir::witness_calls_as_method_calls(&mut function.body);
        default_construct_parameters(
            &mut function.body,
            bindings,
            &self.source.declarations,
            &mut mojito_mir::mir::RegisterTable {
                n_regs: &mut function.n_regs,
                reg_types: &mut function.reg_types,
                lowered: true,
            },
        )?;
        self.elaborate_comptime_ops(name, &mut function, bindings)?;
        self.erase_valueless_removed_arguments(&mut function.body, bindings);
        let conforms = |subject: &ParamExpr, trait_name: &str| {
            self.subject_conforms(subject, trait_name, bindings)
        };
        substitute_function(&mut function, bindings, &conforms).map_err(|mut e| {
            e.function.get_or_insert_with(|| name.to_string());
            e
        })?;
        Ok(function)
    }

    /// Erase (`_REMOVED_ARG`) each argument in `block` and their regions
    /// that binds a parameter its callee removed and has no value under
    /// `bindings` (`10 // n` at `n == 0`), in a call's `instantiated_args`
    /// (a method or subscript call's included) or its static receiver:
    /// upstream's `RemoveUnusedParams` rewrote the call without it, so
    /// nothing evaluates it. An application nothing has
    /// run is no value: upstream's call never evaluates it. One with a value
    /// stays, which binds the callee's removed parameter for inference.
    fn erase_valueless_removed_arguments(&self, block: &mut MirBlock, bindings: &Bindings) {
        for instruction in &mut block.instrs {
            for region in mojito_mir::mir::instruction_regions_mut(instruction) {
                self.erase_valueless_removed_arguments(region, bindings);
            }
            let (target, decls, instantiated_args, receiver) = match &mut **instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    receiver,
                    ..
                } => {
                    let Some(declaration) = self.declarations.get(func.0.as_str()) else {
                        continue;
                    };
                    (
                        func.0.as_str(),
                        declaration.param_decls.as_slice(),
                        instantiated_args,
                        receiver.as_mut(),
                    )
                }
                MirInstr::MethodCall {
                    resolved: Some(target),
                    param_decls,
                    instantiated_args,
                    ..
                } => (
                    target.as_str(),
                    param_decls.as_slice(),
                    instantiated_args,
                    None,
                ),
                instruction => {
                    let Some(call) = mojito_mir::mir::instruction_subscript_call_mut(instruction)
                    else {
                        continue;
                    };
                    (
                        call.target.as_str(),
                        call.param_decls.as_slice(),
                        &mut call.instantiated_args,
                        None,
                    )
                }
            };
            self.erase_valueless_call_arguments(
                target,
                decls,
                instantiated_args,
                receiver,
                bindings,
            );
        }
    }

    /// Erase (`_REMOVED_ARG`) each argument of one call of `target`, whose
    /// parameters `decls` declares, that binds a parameter `target`
    /// removed and has no value under `bindings`: an instantiated one, or
    /// one of its static `receiver`'s
    /// ([`Self::erase_valueless_removed_arguments`]).
    pub(super) fn erase_valueless_call_arguments(
        &self,
        target: &str,
        decls: &[ParamDecl],
        instantiated_args: &mut [TyArg],
        receiver: Option<&mut Ty>,
        bindings: &Bindings,
    ) {
        let removed = self.removed_params(target, true);
        if removed.is_empty() && bindings.removed.is_empty() {
            return;
        }
        let probe = Bindings {
            applications: None,
            ..bindings.clone()
        };
        // An origin's `mut=` argument reading a parameter this instance
        // erased erases too, as the slot of a struct type it holds does
        // ([`super::substitute::substitute_ty`]): no origin decided it.
        let reads_erased = |argument: &TyArg| {
            argument.as_residual().is_some_and(|read| {
                read.free_parameters()
                    .iter()
                    .any(|parameter| bindings.removed.contains(parameter))
            })
        };
        let erase = |decls: &[ParamDecl], arguments: &mut [TyArg]| {
            for (decl, argument) in decls.iter().zip(arguments) {
                let erasable = removed.contains(decl.id())
                    || (decl.is_origin_mutability_binder(decls) && reads_erased(argument));
                if erasable && substitute_arg(argument, &probe).is_err() {
                    *argument = TyArg::value(CtValue::RemovedArg);
                }
            }
        };
        if instantiated_args.len() == decls.len() {
            erase(decls, instantiated_args);
        }
        if let Some(receiver) = receiver
            && let Some((name, arguments)) = receiver.kind().as_non_simd_struct()
            && let Some(owner) = self.structs.get(name.as_str())
            && substitute_ty(receiver, &probe).is_err()
        {
            let mut arguments = arguments.clone();
            let view = owner.argument_view();
            erase(
                if arguments.len() == owner.param_decls.len() {
                    &owner.param_decls
                } else {
                    &view
                },
                &mut arguments,
            );
            *receiver = TyKind::Struct(name.clone(), arguments).into();
        }
    }

    /// Demand every application the last substitution met with no value
    /// ([`Applications::answer`]) and record its value. Whether one was
    /// answered, so that substituting again gets further.
    pub(super) fn answer_pending(
        &mut self,
        template: &str,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let pending = std::mem::take(&mut *self.applications.pending.borrow_mut());
        let mut answered = false;
        for (function, args) in pending {
            let value = self.demand_application(template, &function, &args, bindings)?;
            self.applications
                .answered
                .borrow_mut()
                .insert((function, args), value);
            answered = true;
        }
        Ok(answered)
    }

    /// `infer` retried while it fails having met compile-time applications
    /// nothing has answered yet (a callee's declared result over one), each
    /// demanded first, as an instance's substitution is retried
    /// ([`Self::answer_pending`]).
    pub(super) fn answering<T>(
        &mut self,
        owner: &str,
        mut infer: impl FnMut(&Self) -> Result<T, MonoError>,
    ) -> Result<T, MonoError> {
        let outer = std::mem::take(&mut *self.applications.pending.borrow_mut());
        let bindings = self.base_bindings();
        let result = loop {
            match infer(self) {
                Err(error) => match self.answer_pending(owner, &bindings) {
                    Ok(true) => {}
                    Ok(false) => break Err(error),
                    Err(demand) => break Err(demand),
                },
                inferred => break inferred,
            }
        };
        self.applications.pending.borrow_mut().extend(outer);
        result
    }

    /// The condition with every compile-time application in it evaluated:
    /// an application under the instance's bindings is demanded and run on
    /// the VM, a layout query is answered under the target, whether the
    /// application is the operand itself (`f(n) == True`, `size_of[T]()`)
    /// or sits under the operand's arithmetic (`L[0] + 1`).
    fn resolve_applications(
        &mut self,
        template: &str,
        cond: &GenericConstraint,
        bindings: &Bindings,
    ) -> Result<GenericConstraint, MonoError> {
        let mut resolved: Vec<(ParamExpr, CtValue)> = Vec::new();
        for expr in constraint_expressions(cond) {
            if let Some(value) = self.resolve_application(template, &expr, bindings)? {
                resolved.push((expr, value));
            }
        }
        if resolved.is_empty() {
            return Ok(cond.clone());
        }
        Ok(cond.map(&Clone::clone, &|operand| match operand {
            ConstraintOperand::Expr(expr) => resolved
                .iter()
                .find(|(application, _)| application == expr)
                .map_or_else(
                    || operand.clone(),
                    |(_, value)| ConstraintOperand::Value(value.clone()),
                ),
            other => other.clone(),
        }))
    }

    /// The value of a condition operand or a loop sequence that is a
    /// compile-time application not yet evaluated, or a conformance
    /// proposition the instance decides; `None` for any other expression.
    pub(super) fn resolve_application(
        &mut self,
        template: &str,
        expr: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<Option<CtValue>, MonoError> {
        // A conformance proposition over a dependent element the instance
        // closes (`conforms_to(types[i], Writable)`).
        if let ParamKind::Conforms {
            subject,
            trait_name,
        } = expr.kind()
        {
            let Ok(CtValue::Type(ty)) = eval_ct(subject, bindings) else {
                return Ok(None);
            };
            return Ok(self
                .type_conforms(&ty, trait_name, &mut HashSet::new())
                .map(CtValue::Bool));
        }
        let ParamKind::Apply { function, args } = expr.kind() else {
            let answered = self.applied(template, expr, bindings)?;
            return Ok((answered != *expr)
                .then(|| eval_ct(&answered, bindings).ok())
                .flatten());
        };
        // A raw list's length is an attribute fold (upstream's
        // `#kgen.param_list.size`), never a function: the list's own
        // applications are demanded, then the instance answers it.
        if function == LIST_LENGTH_FUNCTION {
            let answered = self.applied(template, expr, bindings)?;
            return eval_ct(&answered, bindings).map(Some);
        }
        if function == CURRENT_TARGET_FUNCTION {
            return self.demand_current_target(template).map(Some);
        }
        if let Some(query) = LayoutQuery::of_function(function) {
            let [subject, target] = args.as_slice() else {
                return Err(self.error(
                    Some(template),
                    format!("layout query `{expr}` applies to {} arguments", args.len()),
                ));
            };
            let ty = match subject.kind() {
                ParamKind::TypeShape(ty) => substitute_ty(ty, bindings),
                ParamKind::Constant(CtValue::Type(ty)) => Ok(ty.clone()),
                _ => {
                    return Err(self.error(
                        Some(template),
                        format!("layout query `{expr}` applies to a value"),
                    ));
                }
            }
            .map_err(|mut error| {
                error.function.get_or_insert_with(|| template.to_string());
                error
            })?;
            let target = match self.resolve_application(template, target, bindings)? {
                Some(target) => target,
                None => eval_ct(target, bindings)?,
            };
            return self
                .demand_layout(template, query, &ty, &target)
                .map(|answer| Some(CtValue::Index(answer)));
        }
        self.demand_application(template, function, args, bindings)
            .map(Some)
    }

    /// `expr` with every compile-time application of a lowered function in
    /// it evaluated under `bindings`, each demanded and run on the VM
    /// ([`Self::demand_application`]): a scalar read off a local display
    /// binding (`L[0]`, `len(L)`) is such an application, alone or under
    /// arithmetic.
    pub(super) fn applied(
        &mut self,
        template: &str,
        expr: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<ParamExpr, MonoError> {
        // A type member the instance closes to an application (`T.V` of a
        // `comptime V = P(2)` witness) is that application, run below.
        let mut reads_member = false;
        expr.visit(&mut |node| {
            reads_member |= matches!(node.kind(), ParamKind::TypeMember { .. });
        });
        let runs = |function: &str| self.declarations.contains_key(function);
        let expanded = if reads_member {
            ParamContext::detached()
                .expand_type_members(expr, &mut |subject, name, args| {
                    symbolic::type_member_application(subject, name, args, bindings, &runs)
                })
                .map_err(|error| self.error(Some(template), error.to_string()))?
        } else {
            expr.clone()
        };
        let expr = &expanded;
        let applies = |expr: &ParamExpr| {
            let mut pending = false;
            expr.visit(&mut |node| {
                pending |= matches!(node.kind(), ParamKind::Apply {
                    function,
                    ..
                } if self.declarations.contains_key(function.as_str())
                    || self.applications.lowers(function));
            });
            pending
        };
        // A binder the instance is keyed by an application of
        // ([`symbolic::closed_argument`]) reads that application.
        let reads_residual = !expr.free_parameters().is_empty()
            && bindings.values.values().any(symbolic::is_closed_residual);
        if !applies(expr) && !reads_residual {
            return Ok(expr.clone());
        }
        // The instance's values close what sits between two applications
        // (`h(L[i])` at the index), so that it folds once the inner one is
        // answered.
        let context = ParamContext::detached();
        let closed = context.replace(expr, &ct_bindings(bindings));
        let expr = closed.as_ref().unwrap_or(expr);
        if !applies(expr) {
            return Ok(expr.clone());
        }
        // An application a struct's value argument holds keys its instance
        // unevaluated, as the pin's `#kgen.apply` attribute does.
        let keyed = symbolic::keyed_applications(expr);
        let mut failure = None;
        let answered = context.answer_applications(expr, &mut |function, args| {
            if failure.is_some()
                || !self.declarations.contains_key(function)
                || keyed
                    .iter()
                    .any(|(keyed, keyed_args)| keyed == function && keyed_args == args)
            {
                return Ok(None);
            }
            Ok(self
                .demand_application(template, function, args, bindings)
                .map_err(|error| failure = Some(error))
                .ok())
        });
        match failure {
            Some(error) => Err(error),
            // A fold the answer reaches that has no value (an index past
            // its list) fails the instantiation, as `eval_ct` classifies it.
            None => answered.map_err(|error| MonoError {
                kind: if matches!(
                    error,
                    mojito_types::param_expr::ParamError::Reflect(_)
                        | mojito_types::param_expr::ParamError::Constraint(_)
                        | mojito_types::param_expr::ParamError::Arithmetic(_)
                ) {
                    MonoErrorKind::Instantiation
                } else {
                    MonoErrorKind::Unsupported
                },
                function: Some(template.to_string()),
                construct: error.to_string(),
            }),
        }
    }

    /// Evaluate the application of `function` to `args` under `bindings` by
    /// demanding its instance: the instance's reference closure is
    /// materialized now and verified as the fragment the VM runs, and the
    /// frozen result is cached by the instance's name. The leading
    /// arguments bind the function's compile-time parameters but its
    /// origins, in declared order ([`MirFunctionDeclaration::application_view`]),
    /// an origin's `mut=` binder among them. The
    /// arguments past the function's compile-time parameters are the values
    /// of its runtime ones (`h(n)`, a `def` the check applied by name), which
    /// the call passes and the cache keys beside the name. A binder the
    /// function removed is not keyed, as a call's is, and is bound only when
    /// its argument resolves: the caller may have removed the parameter it
    /// would forward. Every argument, compile-time or runtime, is valued by
    /// [`Self::argument_value`]. A demand on an instance being materialized
    /// is a cycle in the parameter domain.
    fn demand_application(
        &mut self,
        template: &str,
        function: &str,
        args: &[ParamExpr],
        bindings: &Bindings,
    ) -> Result<CtValue, MonoError> {
        self.answer_type_argument_applications(template, args, bindings)?;
        let declaration = self.declarations.get(function).ok_or_else(|| {
            self.error(
                Some(template),
                format!("compile-time application of `{function}`, which has no MIR declaration"),
            )
        })?;
        let result_ty = declaration.ret_ty.clone();
        // A nested `def`'s generator is applied to the binders in scope where
        // it is declared before its own arguments, as the pin applies
        // `outer.mk`'s generator to `outer`'s parameters.
        let scope = declaration
            .enclosing
            .is_some()
            .then(|| self.nested_application_scope(function));
        let (enclosing, args) = args.split_at(scope.as_ref().map_or(0, Vec::len).min(args.len()));
        // A method's receiver is its first runtime argument; an
        // `__init__`'s `out self` is its result.
        let receives = declaration.has_receiver;
        let arity = |decls: &[ParamDecl]| {
            decls.len() + usize::from(receives) + declaration.param_types.len()
        };
        // A positional collector takes a run of any length, flat, as the
        // check applies it (`total(n, 1)`).
        let collects = declaration.variadic.is_some();
        let takes = |decls: &[ParamDecl], count: usize| {
            if collects {
                count >= arity(decls)
            } else {
                count == arity(decls)
            }
        };
        // A static method of a generic struct is applied to the instance it
        // is called on first (`G[n].f()`). A struct whose parameters are all
        // origins binds none of them, since origins are erased, but its
        // instance still carries them (`StringSpan[ImmStaticOrigin]`): it
        // is the owner when the application leads with that instance past
        // the method's own arity.
        let owner = mojito_symbol::symbol::split_method_symbol(function)
            .filter(|_| scope.is_none())
            .and_then(|(name, _)| self.structs.get(name).map(|owner| (name, owner)))
            .filter(|(name, owner)| {
                owner.argument_binders().next().is_some()
                    || (takes(
                        &declaration.application_view(),
                        args.len().saturating_sub(1),
                    ) && args.first().is_some_and(|arg| names_instance_of(arg, name)))
            })
            .map(|(_, owner)| owner);
        let (instance, args) = match (owner, args.split_first()) {
            (Some(owner), Some((instance, args))) => (Some((owner, instance)), args),
            _ => (None, args),
        };
        // The application binds every binder but an origin, an origin's
        // `mut=` binder among them, as upstream's binds the whole list. A
        // generic struct's `__init__` restates its struct's parameters
        // first, which the instance binds and names, as a construction's
        // receiver does: no argument carries them.
        let view = declaration.application_view();
        let own_decls = &view[instance.map_or(0, |(owner, _)| {
            owner_covered_prefix(&owner.instance_view(), &view)
        })..];
        let parameters = arity(own_decls);
        if !takes(own_decls, args.len()) {
            return Err(self.error(
                Some(template),
                format!(
                    "compile-time application of `{function}` binds {} of its {parameters} \
                     parameters",
                    args.len(),
                ),
            ));
        }
        let (args, called) = args.split_at(own_decls.len());
        // A function the check applied by its own name takes the values of
        // its arguments as a call does (`SIMDLength(w)`).
        let mut called_values = Vec::with_capacity(called.len());
        for arg in called {
            let value = self.argument_value(template, arg, bindings)?;
            called_values.push(
                value
                    .and_then(|value| value.as_constant().cloned())
                    .ok_or_else(|| {
                        self.error(
                    Some(template),
                    format!(
                        "compile-time application `{function}` reads an unresolved value `{arg}`"
                    ),
                )
                    })?,
            );
        }
        let mut called = called_values;
        // The collector's run is the one list a call passes it, at its
        // slot.
        if collects {
            let declared = parameters - own_decls.len();
            let start = (0..=declared)
                .find(|&slot| {
                    declaration.slot_parameter(slot)
                        == mojito_checked::declaration::SlotParameter::Variadic
                })
                .unwrap_or(declared);
            let run = called.len() - declared;
            let collected: Vec<CtValue> = called.drain(start..start + run).collect();
            called.insert(start, CtValue::Tuple(collected));
        }
        // A function a run-time argument holds is its instance, which the
        // fragment carries beside the callee's own closure, as the pin's
        // interpreter reaches `@inc` through the argument's symbol.
        let mut function_values = Vec::new();
        let called = called
            .into_iter()
            .map(|value| match value {
                CtValue::FuncSymbol(target) if target.is_bare() => Ok(CtValue::FuncSymbol(
                    match self.enqueue_function_value(target.symbol.as_str())? {
                        Some(instance) => {
                            function_values.push(instance.clone());
                            FuncSymbolRef::bare(instance)
                        }
                        None => target,
                    },
                )),
                value => Ok(value),
            })
            .collect::<Result<Vec<_>, MonoError>>()?;
        let removed = self.removed_params(function, false);
        // A removed binder's argument may not resolve: its error is dropped.
        let parameter_values = own_decls
            .iter()
            .zip(args)
            .map(|(decl, arg)| match decl {
                ParamDecl::Type { .. } | ParamDecl::Origin { .. } => Ok(None),
                ParamDecl::Value { .. } if removed.contains(decl.id()) => {
                    Ok(self.argument_value(template, arg, bindings).ok().flatten())
                }
                ParamDecl::Value { .. } => self.argument_value(template, arg, bindings),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (mut instance_bindings, mut arguments) = match &scope {
            Some(scope) => {
                let bound =
                    self.enclosing_bindings(template, function, scope, enclosing, bindings)?;
                self.nested_bindings(function, &bound, false)?
            }
            None => (self.base_bindings(), Vec::new()),
        };
        let unresolved = |what: &str, arg: &ParamExpr| {
            self.error(
                Some(template),
                format!("compile-time application `{function}` reads {what} `{arg}`"),
            )
        };
        if let Some((owner, instance)) = instance {
            let ty = match instance.kind() {
                ParamKind::TypeShape(ty) => substitute_ty(ty, bindings).ok(),
                ParamKind::Constant(CtValue::Type(ty)) => substitute_ty(ty, bindings).ok(),
                _ => None,
            }
            .ok_or_else(|| unresolved("an unresolved instance", instance))?;
            let Some((name, arguments)) = mojito_types::types::nominal_parts(&ty) else {
                return Err(unresolved("an instance that is no struct", instance));
            };
            bind_mutability_args(&owner.param_decls, &arguments, &mut instance_bindings);
            bind_ty_args(
                &owner.argument_view(),
                &owner.view_arguments(&arguments),
                &mut instance_bindings,
            )
            .map_err(|error| self.error(Some(template), error))?;
            let template_name = nominal_template(name).to_string();
            instance_bindings.self_instance = Some((template_name, ty));
        }
        for ((decl, arg), value) in own_decls.iter().zip(args).zip(parameter_values) {
            // An origin's `mut=` binder is bound here, and keyed with the
            // instance's mutability tail ([`Self::mutability_arguments`]).
            let mutability = decl.is_origin_mutability_binder(&declaration.param_decls);
            let keyed = !removed.contains(decl.id());
            let binder = decl.binder();
            let unresolved = |what: &str| unresolved(what, arg);
            match decl {
                ParamDecl::Type { variadic, .. } => {
                    let ty = match arg.kind() {
                        ParamKind::DeclRef(reference) => bindings.types.get(reference).cloned(),
                        // A closed type names its generic structs by their
                        // instances, as a shape does once substituted.
                        ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) => {
                            substitute_ty(ty, bindings).ok()
                        }
                        // A pack bound to its element list by a caller the
                        // thunk's body was inlined into is applied to that
                        // list, as its runtime pack.
                        ParamKind::Constant(CtValue::Tuple(elements)) if *variadic => {
                            runtime_pack(elements, bindings)
                        }
                        // One bound to a list over the caller's own binders
                        // (`[T, Bool]`, a tabulation) is applied to the list
                        // the caller's instance closes it to.
                        ParamKind::ListTabulate { .. } | ParamKind::ListConcat { .. }
                            if *variadic =>
                        {
                            match eval_ct(arg, bindings) {
                                Ok(CtValue::Tuple(elements)) => runtime_pack(&elements, bindings),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    let Some(ty) = ty else {
                        if keyed {
                            return Err(unresolved("an unresolved type"));
                        }
                        continue;
                    };
                    if keyed {
                        arguments.push(InstanceArg::Ty(ty.clone()));
                    }
                    // A type pack binds its element tuple too, which the
                    // thunk's reads over the pack (`len(Ts)`) fold under.
                    match ty.kind() {
                        TyKind::RuntimePack(elements) => {
                            unify::bind_pack(&binder, elements.clone(), &mut instance_bindings);
                        }
                        _ => {
                            instance_bindings.types.insert(binder, ty);
                        }
                    }
                }
                ParamDecl::Value { .. } => {
                    let Some(value) = value else {
                        if keyed && !mutability {
                            return Err(unresolved("an unresolved value"));
                        }
                        continue;
                    };
                    if keyed && !mutability {
                        arguments.push(InstanceArg::Value(value.clone()));
                    }
                    instance_bindings.values.insert(binder, value);
                }
                ParamDecl::Origin { .. } => {}
            }
        }
        arguments.extend(self.mutability_arguments(
            declaration,
            &mut instance_bindings,
            function,
        )?);
        let name = self.enqueue(function, instance_bindings, arguments)?;
        if let Some(value) = self
            .evaluations
            .get(&name)
            .and_then(|evaluated| evaluated.get(&called))
        {
            return Ok(value.clone());
        }
        // The fragment an instance's applications run is built and verified
        // once: its closure is complete when it is first demanded. Its
        // struct table is the elaboration's as it stood then, so a value of
        // a struct instance elaborated since (an erased `Span[_REMOVED_ARG,
        // T]` where the first call passed `Span[False, T]`) rebuilds it.
        let fragment_key = std::iter::once(name.as_str())
            .chain(function_values.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        // The fragment the elaborator just loaded for this demand is run
        // whatever structs it declares: they are the elaboration's now.
        #[cfg(feature = "dialect")]
        let recorded = self.recorded_fragment.as_ref() == Some(&fragment_key);
        #[cfg(not(feature = "dialect"))]
        let recorded = false;
        let fragment = if let Some(fragment) =
            self.fragments.get(&fragment_key).filter(|fragment| {
                recorded
                    || called
                        .iter()
                        .all(|value| value.all_structs(&|name| fragment.declares_struct(name)))
            }) {
            Rc::clone(fragment)
        } else {
            // The elaborator loads the fragment from its own instances, as
            // upstream's interpreter compiles the concrete functions the
            // elaborator built.
            #[cfg(feature = "dialect")]
            if self.builder == seam::Builder::Elaborator {
                let closure = self.fragment_closure(template, &name, &function_values)?;
                let request = seam::FragmentRequest {
                    key: fragment_key,
                    application: name.clone(),
                    template: template.to_string(),
                    members: closure
                        .iter()
                        .map(|&member| self.instances[member].1.clone())
                        .collect(),
                    declarations: self.fragment_declarations(&closure),
                };
                return Err(self.block_on(&name, seam::Blocker::Fragment(Box::new(request))));
            }
            let fragment = Rc::new(ConcreteProgram::new(&self.lowered_fragment(
                template,
                &name,
                &function_values,
            )?));
            self.fragments.insert(fragment_key, Rc::clone(&fragment));
            fragment
        };
        #[cfg(feature = "dialect")]
        if recorded {
            self.recorded_fragment = None;
        }
        self.fuel = self.fuel.checked_sub(1).ok_or_else(|| {
            self.error(
                Some(template),
                "compile-time execution exceeded the VM CTFE fuel quota".to_string(),
            )
        })?;
        let (value, remaining) = self
            .vm
            .evaluate(&fragment, &name, &called, self.fuel)
            .map_err(|error| match error {
                // A program abort is the instance's own failure, as upstream
                // fails the instantiation whose interpretation aborted.
                RuntimeError::Abort(message) => MonoError {
                    kind: MonoErrorKind::Instantiation,
                    function: Some(template.to_string()),
                    construct: format!(
                        "failed to compile-time evaluate '{name}': abort: {message}"
                    ),
                },
                error => self.error(
                    Some(template),
                    format!("VM CTFE failed for '{name}': {error}"),
                ),
            })?;
        self.fuel = remaining;
        // The result is the function's declared one: a literal it returns
        // (`return y` of `comptime y: Int = 5`) is materialized at that type.
        let value = value.clone().materialize_as(&result_ty).unwrap_or(value);
        self.evaluations
            .entry(name)
            .or_default()
            .insert(called, value.clone());
        Ok(value)
    }

    /// The verified concrete fragment the instance `name` runs in: its
    /// reference closure, materialized now, and nothing else.
    /// The value of an application's argument under `bindings`, the
    /// argument's own applications demanded first, a lifted `$comptime$…`
    /// thunk's included, as the pin folds an `apply` operand before the
    /// `apply` over it (`k[bit_width_of[dt]()]`, or `k[w]` over a local
    /// `comptime w`). `None` when it stays open.
    fn argument_value(
        &mut self,
        template: &str,
        arg: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<Option<ParamExpr>, MonoError> {
        // A binder the instance is keyed by an application of passes that
        // application's value.
        if let ParamKind::DeclRef(reference) = arg.kind()
            && !bindings
                .values
                .get(reference)
                .is_some_and(symbolic::is_closed_residual)
        {
            return Ok(bindings.values.get(reference).cloned());
        }
        if let Some(value) = eval_ct(arg, bindings).ok().or_else(|| arg.frozen_struct()) {
            return Ok(value_binding(value));
        }
        let applied = self.applied(template, arg, bindings)?;
        Ok(eval_ct(&applied, bindings)
            .ok()
            .or_else(|| applied.frozen_struct())
            .and_then(value_binding))
    }

    /// The binders a compile-time application of the nested body
    /// `function` binds before its own parameters
    /// ([`mojito_mir::mir::nested_application_scope`]).
    fn nested_application_scope(&self, function: &str) -> Vec<ParamDecl> {
        mojito_mir::mir::nested_application_scope(
            function,
            |name| self.declarations.get(name),
            |name| self.structs.get(name),
            |name| self.source.declarations.trait_declaration(name),
        )
    }

    /// The bindings of the binders `scope` of the nested body `function` to
    /// the leading arguments `args` of its application under `bindings`
    /// ([`Self::nested_application_scope`]).
    fn enclosing_bindings(
        &mut self,
        template: &str,
        function: &str,
        scope: &[ParamDecl],
        args: &[ParamExpr],
        bindings: &Bindings,
    ) -> Result<Bindings, MonoError> {
        let mut bound = self.base_bindings();
        if scope.len() != args.len() {
            return Err(self.error(
                Some(template),
                format!(
                    "compile-time application of `{function}` binds {} of its {} enclosing binders",
                    args.len(),
                    scope.len(),
                ),
            ));
        }
        for (decl, arg) in scope.iter().zip(args) {
            let binder = decl.binder();
            match decl {
                ParamDecl::Type { variadic, .. } => {
                    let ty = match arg.kind() {
                        ParamKind::DeclRef(reference) => bindings.types.get(reference).cloned(),
                        ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) => {
                            substitute_ty(ty, bindings).ok()
                        }
                        // An enclosing pack is read as its list, which the
                        // instance closes to its runtime pack.
                        ParamKind::Constant(CtValue::Tuple(elements)) if *variadic => {
                            runtime_pack(elements, bindings)
                        }
                        ParamKind::ListTabulate { .. } | ParamKind::ListConcat { .. }
                            if *variadic =>
                        {
                            match eval_ct(arg, bindings) {
                                Ok(CtValue::Tuple(elements)) => runtime_pack(&elements, bindings),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    let ty = ty.ok_or_else(|| {
                        self.error(
                            Some(template),
                            format!(
                                "compile-time application `{function}` reads an unresolved \
                                 type `{arg}`"
                            ),
                        )
                    })?;
                    bind_enclosing_type(decl, &binder, ty, &mut bound);
                }
                ParamDecl::Value { .. } => {
                    let value = self
                        .argument_value(template, arg, bindings)?
                        .ok_or_else(|| {
                            self.error(
                                Some(template),
                                format!(
                                    "compile-time application `{function}` reads an unresolved \
                                 value `{arg}`"
                                ),
                            )
                        })?;
                    bound.values.insert(binder, value);
                }
                ParamDecl::Origin { .. } => {}
            }
        }
        Ok(bound)
    }

    /// [`Self::verified_fragment`] after `lower-memory`, as the VM runs
    /// it.
    fn lowered_fragment(
        &mut self,
        template: &str,
        name: &str,
        function_values: &[String],
    ) -> Result<LoweredMir, MonoError> {
        let fragment = self.verified_fragment(template, name, function_values)?;
        mojito_mir::mir::lower_memory(fragment).map_err(|findings| {
            self.error(
                Some(template),
                format!(
                    "compile-time application `{name}` over MIR that does not lower: {}",
                    findings.join("; ")
                ),
            )
        })
    }

    /// The members of the fragment the application of instance `name`
    /// runs, by their positions: its reference closure, materialized now
    /// in `mono`'s run, and those of the function instances
    /// `function_values` its run-time arguments hold. A demand on an
    /// instance being materialized is a cycle in the parameter domain.
    fn fragment_closure(
        &mut self,
        template: &str,
        name: &str,
        function_values: &[String],
    ) -> Result<Vec<usize>, MonoError> {
        let index = self.instance_names[name];
        #[cfg(feature = "dialect")]
        if self.states[index] == InstanceState::Failed
            && let Some(blocker) = self.closure_blocker(name, index)
        {
            return Err(self.block_on(name, blocker));
        }
        match self.states[index] {
            InstanceState::Active => {
                let path = self
                    .demand_stack
                    .iter()
                    .map(String::as_str)
                    .chain(std::iter::once(name))
                    .collect::<Vec<_>>()
                    .join(" -> ");
                Err(self.error(
                    Some(template),
                    format!(
                        "function instantiation in parameter domain that recursively requires \
                         itself: {path}"
                    ),
                ))
            }
            InstanceState::Failed => Err(self.error(
                Some(template),
                format!("compile-time application `{name}` failed to elaborate"),
            )),
            // The fragment the VM runs holds every instance the thunk can
            // reach, and only those: the demand blocks on its own closure.
            InstanceState::Pending | InstanceState::Completed => {
                let frame = self.take_frame();
                self.demand_stack.push(name.to_string());
                let roots: Vec<usize> = std::iter::once(index)
                    .chain(
                        function_values
                            .iter()
                            .filter_map(|value| self.instance_names.get(value).copied()),
                    )
                    .collect();
                let closure = self.materialize_closure(&roots);
                self.demand_stack.pop();
                self.restore_frame(frame);
                closure.map_err(|mut error| {
                    error.function.get_or_insert_with(|| template.to_string());
                    error
                })
            }
        }
    }

    /// The declarations of the fragment whose members are at `closure`:
    /// every struct instance, its member table cut to the members, each
    /// member's function declaration, and the source's traits.
    fn fragment_declarations(&self, closure: &[usize]) -> MirDeclarations {
        let names: HashSet<&str> = closure
            .iter()
            .map(|&member| self.instances[member].1.as_str())
            .collect();
        MirDeclarations {
            // A member table names only the instances the fragment
            // holds.
            structs: self
                .output_structs
                .iter()
                .map(|declaration| {
                    let mut declaration = declaration.clone();
                    declaration
                        .members
                        .retain(|entry| names.contains(entry.symbol.as_str()));
                    declaration
                })
                .collect(),
            functions: self
                .output_function_decls
                .iter()
                .filter(|declaration| names.contains(declaration.lowered_name.as_str()))
                .cloned()
                .collect(),
            traits: self.source.declarations.traits.clone(),
            imported: None,
            collectors: mojito_mir::mir::variadics::CollectorParams::default(),
        }
    }

    /// The verified fragment the application of instance `name` runs:
    /// its closure, and those of the function instances `function_values`
    /// its run-time arguments hold.
    fn verified_fragment(
        &mut self,
        template: &str,
        name: &str,
        function_values: &[String],
    ) -> Result<ConcreteMir, MonoError> {
        let closure = self.fragment_closure(template, name, function_values)?;
        let mut program = MirProgram {
            functions: closure
                .iter()
                .filter_map(|&member| self.output_positions.get(&self.instances[member].1))
                .map(|&position| self.output_functions[position].clone())
                .collect(),
            declarations: self.fragment_declarations(&closure),
            invariant_errors: Vec::new(),
        };
        // The fragment runs as a concrete program, so it takes
        // `LowerArgConventions` first, as the concrete pipelines do: each
        // instance's entry registers are rebound as it binds them, then an
        // operand an instance makes register-passable is loaded for its
        // by-value callee.
        for (name, function) in &mut program.functions {
            mojito_mir::mir::rebind_entry_registers(name, function, &program.declarations);
            mojito_mir::mir::load_register_passable_operands(function, &program.declarations);
            mojito_mir::mir::pass_result_slots(function, &program.declarations);
        }
        let fragment = ConcreteMir::verified(program).map_err(|findings| {
            self.error(
                Some(template),
                format!(
                    "compile-time application `{name}` over MIR that does not verify: {}",
                    findings.join("; ")
                ),
            )
        })?;
        let template_of = |callee: &str| {
            self.instance_names
                .get(callee)
                .map_or(callee, |&index| self.instances[index].0.template.as_str())
                .to_string()
        };
        if let Some(effectful) = effectful_callee(&fragment, name, template_of) {
            return Err(self.error(
                Some(template),
                format!(
                    "'{name}' is not safe for VM-backed compile-time execution: it reaches \
                     `{effectful}`"
                ),
            ));
        }
        Ok(fragment)
    }

    /// `query`'s answer for the concrete `ty` under the `!kgen.target`
    /// `target`: the layout application a type or a condition carries.
    fn demand_layout(
        &self,
        template: &str,
        query: LayoutQuery,
        ty: &Ty,
        target: &CtValue,
    ) -> Result<i64, MonoError> {
        let Some(native) = self.target else {
            return Err(self.error(
                Some(template),
                "layout query: no native target for this host".to_string(),
            ));
        };
        layout_query_answer(
            native,
            &self.struct_catalog,
            &self.layout_structs,
            query,
            ty,
            target,
        )
        .map_err(|mut error| {
            error.function.get_or_insert_with(|| template.to_string());
            error
        })
    }

    /// The elaboration's native target as the `!kgen.target` KGEN's
    /// `current_target` answers.
    fn demand_current_target(&self, template: &str) -> Result<CtValue, MonoError> {
        self.target
            .map(|target| CtValue::KgenTarget(Box::new(target.kgen_target())))
            .ok_or_else(|| {
                self.error(
                    Some(template),
                    "current target: no native target for this host".to_string(),
                )
            })
    }

    /// What answers a layout application in the instance being
    /// materialized: the target and every struct declaration known so far —
    /// the instances discovered before it and the source's non-generic
    /// structs. `None` on a host with no native target.
    pub(super) fn layout_oracle(&self) -> Option<Rc<LayoutOracle>> {
        let target = self.target?.clone();
        Some(Rc::new(LayoutOracle {
            target,
            structs: Rc::clone(&self.layout_structs),
            catalog: Rc::clone(&self.struct_catalog),
        }))
    }

    /// Add `declaration` to the output structs and, unless a non-generic
    /// source struct already answers its name, to the layout field index.
    fn declare_output_struct(&mut self, mut declaration: MirStructDeclaration) {
        for (member, instance) in self
            .pending_struct_members
            .remove(&declaration.name)
            .into_iter()
            .flatten()
        {
            declaration.record_member(&member, &instance);
        }
        let shadowed = self
            .structs
            .get(declaration.name.as_str())
            .is_some_and(|source| source.argument_binders().next().is_none());
        if !shadowed {
            self.layout_structs.borrow_mut().insert(
                declaration.name.clone(),
                declaration
                    .fields
                    .iter()
                    .map(|(_, ty)| ty.clone())
                    .collect(),
            );
        }
        self.output_struct_positions
            .insert(declaration.name.clone(), self.output_structs.len());
        self.output_structs.push(declaration);
    }

    pub(super) fn take_frame(&mut self) -> FunctionFrame {
        FunctionFrame {
            constant_values: std::mem::take(&mut self.constant_values),
            callable_targets: std::mem::take(&mut self.callable_targets),
            closure_captures: std::mem::take(&mut self.closure_captures),
            enclosing: std::mem::take(&mut self.enclosing),
        }
    }

    pub(super) fn restore_frame(&mut self, frame: FunctionFrame) {
        self.constant_values = frame.constant_values;
        self.callable_targets = frame.callable_targets;
        self.closure_captures = frame.closure_captures;
        self.enclosing = frame.enclosing;
    }

    /// Whether a compile-time test holds under the bindings, decided from
    /// `value`, its `Bool` parameter value ([`Self::decide_comptime_value`]).
    pub(super) fn decide_comptime_test(
        &mut self,
        template: &str,
        value: &Const,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        match value {
            Const::Bool(value) => Ok(*value),
            Const::Param(value) => self.decide_comptime_value(template, value, bindings),
            other => Err(self.error(
                Some(template),
                format!("a compile-time test whose value `{other:?}` is not a `Bool`"),
            )),
        }
    }

    /// Whether the `Bool` parameter value of a compile-time test holds under
    /// the bindings, folded as upstream folds the test's
    /// `ParamOperatorAttr`: a `Cond` decides its condition first and then
    /// only the arm it selects, so the right operand of an `and`/`or` runs
    /// its compile-time applications only when it is reached, and `not` is
    /// the exclusive-or with `True` over its operand, and a commutative
    /// `BoolAnd`/`BoolOr` decides each operand. Any other node is a
    /// leaf: a proposition (`conforms_to`, `IsTrivially*`, a pack query) is
    /// answered by the oracle that decides a `where` clause, and any other
    /// value has its applications demanded and folds to its `Bool`.
    pub(super) fn decide_comptime_value(
        &mut self,
        template: &str,
        value: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        if let Some(value) = value.as_bool() {
            return Ok(value);
        }
        if let ParamKind::Op { op, operands } = value.kind() {
            match (op, operands.as_slice()) {
                (ParamOp::Cond, [condition, then, orelse]) => {
                    let holds = self.decide_comptime_value(template, condition, bindings)?;
                    let selected = if holds { then } else { orelse };
                    if selected == condition {
                        return Ok(holds);
                    }
                    return self.decide_comptime_value(template, selected, bindings);
                }
                (ParamOp::BoolXor, [operand, flip]) if flip.as_bool() == Some(true) => {
                    return Ok(!self.decide_comptime_value(template, operand, bindings)?);
                }
                // `conforms_to(T, A & B)`: the conjunction of its
                // propositions.
                (ParamOp::BoolAnd | ParamOp::BoolOr, _) => {
                    let conjunction = *op == ParamOp::BoolAnd;
                    for operand in operands {
                        if self.decide_comptime_value(template, operand, bindings)? != conjunction {
                            return Ok(!conjunction);
                        }
                    }
                    return Ok(conjunction);
                }
                _ => {}
            }
        }
        let leaf = proposition_constraint(value).unwrap_or_else(|| {
            GenericConstraint::Eq(
                ConstraintOperand::Expr(value.clone()),
                ConstraintOperand::Value(CtValue::Bool(true)),
            )
        });
        self.decide_proposition(template, &leaf, bindings)
    }

    /// Whether the proposition `leaf` of a compile-time test's value holds
    /// under the bindings, answered by the oracle that decides a `where`
    /// clause once the leaf's applications have run.
    fn decide_proposition(
        &mut self,
        template: &str,
        leaf: &GenericConstraint,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let cond = self.resolve_applications(template, leaf, bindings)?;
        self.constraint_holds(&cond, bindings, &mut HashSet::new())
            .ok_or_else(|| {
                self.error(
                    Some(template),
                    format!("comptime if condition `{cond:?}` the instance does not decide"),
                )
            })
    }

    /// Fold every parameter constant of the instance, and every bracket
    /// argument's expression, to the value its
    /// expression denotes under the bindings: a pack's length by
    /// replacement, a pack's membership, conformance, or predicate by the
    /// oracle that decides a `comptime if`, and a compile-time application
    /// by demanding it. One the bindings leave open stays for
    /// the verifier's concrete mode to name; one the bindings close with no
    /// answer (a reflection query of a field the struct lacks) fails the
    /// instantiation. A display constant is the frozen `Array` its lifted
    /// application built; a reflected field-name list read at an `Array` is
    /// constructed at the read's register type instead
    /// ([`array_display_construction`]), minting
    /// its parts' registers and slots in `frame`. A failure in blocks
    /// the instance has not yet `reached` (an unrolled iteration, before
    /// its branches are decided) is held in `unreached_failures` and
    /// reported only if the instance reaches the read.
    pub(super) fn answer_param_constants(
        &mut self,
        template: &str,
        block: &mut MirBlock,
        bindings: &Bindings,
        frame: &mut FrameSlots<'_>,
        reached: bool,
    ) -> Result<(), MonoError> {
        let mut instrs = OpBuilder::with_capacity(block.instrs.len());
        for mut instruction in std::mem::take(&mut block.instrs) {
            instrs.at(&instruction);
            let regions = mojito_mir::mir::instruction_regions_mut(&mut instruction);
            if !regions.is_empty() {
                for region in regions {
                    self.answer_param_constants(template, region, bindings, frame, reached)?;
                }
                instrs.push_op(instruction);
                continue;
            }
            // A bracket argument read off a local `comptime` binding
            // (`g[e]()` after `comptime e = L[1]`) is the application
            // the callee's instance is keyed by.
            // One that applies a lowered function once closed keys it by
            // that application, unevaluated ([`symbolic::closed_argument`]).
            // A `conforms_to` query in one is the `Bool` the instance
            // answers, as in a bracket's recorded argument
            // ([`substitute_function`]).
            for argument in mojito_mir::mir::instruction_param_args_mut(&mut instruction) {
                if let Some(expr) = &argument.expr {
                    let expr = mojito_types::param_expr::ParamContext::detached()
                        .answer_conformances(expr, &mut |subject, trait_name| {
                            self.subject_conforms(subject, trait_name, bindings)
                        })
                        .unwrap_or_else(|_| expr.clone());
                    argument.expr = Some(match symbolic::closed_argument(&expr, bindings) {
                        Ok(closed) if symbolic::is_closed_residual(&closed) => closed,
                        _ => self.applied(template, &expr, bindings)?,
                    });
                }
            }
            // A `pop.array` op's or `kgen.struct.extract`'s index attribute
            // is the instance's, and so are a `kgen.source_loc`'s inline
            // count and a `pop.global_constant`'s value.
            if let MirInstr::ArrayGet { index, .. }
            | MirInstr::ArrayReplace { index, .. }
            | MirInstr::StructExtract { index, .. }
            | MirInstr::SourceLoc {
                inline_count: index,
                ..
            }
            | MirInstr::GlobalConstant { value: index, .. } = &mut *instruction
            {
                self.close_property(template, index, bindings)?;
            }
            if let Some(fastmath) = instruction.fastmath_mut() {
                self.close_fastmath(template, fastmath, bindings, reached)?;
            }
            if let MirInstr::Atomic { .. } = &*instruction {
                self.close_atomic(template, &mut instruction, bindings, reached)?;
            }
            if let MirInstr::CallLlvmIntrinsic { .. } = &*instruction {
                self.close_llvm_intrinsic(
                    template,
                    &mut instruction,
                    bindings,
                    frame.reg_types,
                    reached,
                )?;
            }
            let MirInstr::Const {
                dest,
                k: Const::Param(value),
            } = &*instruction
            else {
                instrs.push_op(instruction);
                continue;
            };
            let dest = *dest;
            let ty = frame.reg_types.get(&dest.0).cloned();
            let constant = match self
                .answer_conformance_subjects(template, value, bindings)
                .and_then(|()| self.judge_param_rebinds(template, value, bindings))
                .and_then(|()| self.applied(template, value, bindings))
                .and_then(|value| self.param_constant(&value, bindings, ty.as_ref()))
            {
                // An unrolled iteration's arm may be one the instance
                // never takes: its failure waits for the branches.
                // It keeps its value closed over the iteration's
                // binders, which the reached pass meets again.
                Err(error) if !reached && error.kind == MonoErrorKind::Instantiation => {
                    self.unreached_failures.insert(dest.0, error);
                    ParamContext::detached()
                        .replace(value, &symbolic::ct_bindings(bindings))
                        .ok()
                        .map(Const::Param)
                }
                constant => constant?,
            };
            match constant {
                // A reflected field-name list read at an `Array` is
                // built by its list-literal initializer; any other value
                // is the constant typed by `dest`'s register.
                Some(k)
                    if let Some(ty) = &ty
                        && let Some(owned) = constructed_parameter_constant(&k, ty) =>
                {
                    instrs.extend(array_display_construction(
                        dest,
                        &owned,
                        ty,
                        frame,
                        (self.construction_decls(), bindings),
                    )?);
                }
                Some(k) => instrs.push(MirInstr::Const { dest, k }),
                None => instrs.push_op(instruction),
            }
        }
        block.instrs = instrs.finish();

        Ok(())
    }

    /// Close the property `constant` of an op in `template`'s instance, as
    /// upstream's elaboration concretizes an op's attribute: a parameter
    /// value with its applications run, then evaluated. One the bindings
    /// leave open stays a parameter.
    pub(super) fn close_property(
        &mut self,
        template: &str,
        constant: &mut Const,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        if let Const::Param(value) = constant {
            let value = self.applied(template, value, bindings)?;
            match symbolic::eval_reached_ct(&value, bindings) {
                Ok(closed) => *constant = Const::Value(closed),
                Err(error) if error.kind == MonoErrorKind::Instantiation => return Err(error),
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// Close an LLVM intrinsic call's name and side-effect flag for the
    /// instance, and, once it is reached, reject a name outside the table
    /// or a signature the intrinsic does not take, as LLVM translation
    /// rejects the reached call, on the result type it sees
    /// ([`Self::translated_type`]).
    /// Close a `pop` op's `fastmathFlags` attribute in `template`'s
    /// instance, as upstream's elaboration closes the property: an
    /// application such as `flags(c)` runs at compile time. On a reached
    /// instance a closed attribute must be a `#pop.fmf<flag>` one, the
    /// pin's property conversion; an open one stays a parameter.
    fn close_fastmath(
        &mut self,
        template: &str,
        fastmath: &mut Const,
        bindings: &Bindings,
        reached: bool,
    ) -> Result<(), MonoError> {
        self.close_property(template, fastmath, bindings)?;
        match fastmath {
            Const::Value(closed) if reached && !is_fastmath_value(closed) => Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(
                    Some(template),
                    format!("Invalid attribute `fastmathFlags` in property conversion: {closed}"),
                )
            }),
            _ => Ok(()),
        }
    }

    /// Close an atomic op's ordering, failure ordering, and scope for the
    /// instance, as upstream's elaboration closes the properties, and,
    /// once it is reached, reject an ordering the op refuses
    /// ([`mojito_types::mlir::AtomicOp::ordering_error`]), as the pin's
    /// verifier rejects the reached op.
    fn close_atomic(
        &mut self,
        template: &str,
        instruction: &mut MirInstr,
        bindings: &Bindings,
        reached: bool,
    ) -> Result<(), MonoError> {
        let MirInstr::Atomic {
            ordering,
            failure_ordering,
            syncscope,
            ..
        } = instruction
        else {
            return Ok(());
        };
        for constant in std::iter::once(&mut *ordering)
            .chain(failure_ordering.as_mut())
            .chain(syncscope.as_mut())
        {
            self.close_property(template, constant, bindings)?;
        }
        if !reached {
            return Ok(());
        }
        atomic_failure(instruction).map_or(Ok(()), |reason| {
            Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), reason)
            })
        })
    }

    fn close_llvm_intrinsic(
        &mut self,
        template: &str,
        instruction: &mut MirInstr,
        bindings: &Bindings,
        reg_types: &HashMap<u32, Ty>,
        reached: bool,
    ) -> Result<(), MonoError> {
        let MirInstr::CallLlvmIntrinsic {
            dest,
            intrinsic,
            has_side_effect,
            args,
            spread,
        } = instruction
        else {
            return Ok(());
        };
        for constant in [&mut *intrinsic, &mut *has_side_effect] {
            self.close_property(template, constant, bindings)?;
        }
        if !reached || spread.is_some() {
            return Ok(());
        }
        let ty = |reg: &Reg| reg_types.get(&reg.0).cloned();
        let result = dest.as_ref().map_or_else(|| Some(Ty::none()), ty);
        let operands = args.iter().map(ty).collect::<Option<Vec<_>>>();
        self.check_llvm_intrinsic(template, intrinsic, result.zip(operands))
    }

    /// Check the call of the closed LLVM intrinsic `intrinsic` in an
    /// instance of `template`, with its result and operand types when
    /// known: an intrinsic outside the subset, or a signature it does not
    /// accept, fails the instance.
    pub(super) fn check_llvm_intrinsic(
        &self,
        template: &str,
        intrinsic: &Const,
        types: Option<(Ty, Vec<Ty>)>,
    ) -> Result<(), MonoError> {
        let Some(called) = intrinsic.llvm_intrinsic() else {
            let name = match intrinsic {
                Const::Value(CtValue::KgenString(name)) => name.clone(),
                other => format!("{other:?}"),
            };
            return Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(
                    Some(template),
                    format!(
                        "the LLVM intrinsic '{name}' is outside the subset: Mojito computes {}",
                        mojito_types::llvm_intrinsic::LlvmIntrinsic::admitted_names()
                    ),
                )
            });
        };
        if let Some((result, operands)) = types
            && let Some(reason) = called.signature_error(&self.translated_type(&result), &operands)
        {
            return Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), reason)
            });
        }
        Ok(())
    }

    /// The type LLVM translation sees for a value of `ty`
    /// (`MirDeclarations::translated_type`), asked of a struct instance's
    /// template at the instance's arguments, since the instance is
    /// declared only once its body is discovered.
    pub(super) fn translated_type(&self, ty: &Ty) -> Ty {
        let template = match ty.kind() {
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                Ty::new(TyKind::Struct(
                    SymbolRef::new(name.split("$mono").next().unwrap_or(name)),
                    arguments.clone(),
                ))
            }
            _ => ty.clone(),
        };
        self.source.declarations.translated_type(&template)
    }

    pub(super) fn param_constant(
        &self,
        value: &ParamExpr,
        bindings: &Bindings,
        ty: Option<&Ty>,
    ) -> Result<Option<Const>, MonoError> {
        if let ParamKind::PackQuery {
            query: PackQuery::Contains(element),
            ..
        } = value.kind()
            && type_operand(element).is_none()
        {
            return Ok(None);
        }
        // A callable binder bound to a function symbol is that symbol,
        // whose arguments may keep a closed application unevaluated (a
        // nested body's generator applied to the instance it is declared
        // in), which no folded constant holds.
        if let Some(reference) = value.as_decl_ref()
            && let Some(function @ CtValue::FuncSymbol(_)) = bindings
                .values
                .get(reference)
                .and_then(ParamExpr::as_constant)
        {
            return Ok(Const::of_parameter_value(function, ty));
        }
        let proposition = match value.kind() {
            ParamKind::PackQuery { .. } => proposition_constraint(value),
            _ => None,
        };
        // A generator applied at the instance (`P[Int]` over a predicate
        // alias `conforms_to(T, Copyable)`) is its body there.
        let applied = match value.kind() {
            ParamKind::BindParams { .. } => mojito_types::param_expr::ParamContext::detached()
                .replace(value, &symbolic::ct_bindings(bindings))
                .ok(),
            _ => None,
        };
        // Each proposition the instance closes is answered, as upstream
        // folds `#kgen.type_conforms_to_trait` and the lifecycle queries
        // over a concrete type, and the operators above it fold with it
        // (`not conforms_to(T, Copyable)`).
        let answered = mojito_types::param_expr::ParamContext::detached()
            .answer_propositions(
                applied.as_ref().unwrap_or(value),
                &mut |node| match node.kind() {
                    ParamKind::Conforms {
                        subject,
                        trait_name,
                    } => self.subject_conforms(subject, trait_name, bindings),
                    _ => proposition_constraint(node).and_then(|proposition| {
                        self.constraint_holds(&proposition, bindings, &mut HashSet::new())
                    }),
                },
            )
            .ok();
        if let Some(answer) = answered.as_ref().and_then(ParamExpr::as_bool) {
            return Ok(Some(Const::Bool(answer)));
        }
        // A value the instance leaves partly open is read with the
        // propositions it closes answered.
        let value = answered
            .as_ref()
            .filter(|answered| *answered != applied.as_ref().unwrap_or(value))
            .unwrap_or(value);
        match proposition {
            Some(proposition) => Ok(self
                .constraint_holds(&proposition, bindings, &mut HashSet::new())
                .map(Const::Bool)),
            None => match symbolic::eval_reached_ct(value, bindings) {
                // A value pack spread whole into a bracket (`f[*vs]()`) is
                // its bound list, which the callee's instance keys.
                Ok(list @ CtValue::Tuple(_))
                    if matches!(value.meta(), mojito_types::param_expr::MetaTy::ParamList(_)) =>
                {
                    Ok(Some(Const::Value(list)))
                }
                Ok(value) => Ok(Const::of_parameter_value(&value, ty)),
                Err(error) if error.kind == MonoErrorKind::Instantiation => Err(error),
                // An origin value read at run time is an `Origin`, whose
                // parameters are all its state: the erased origin leaves
                // the struct with no fields, as upstream materializes it.
                Err(_) => Ok(ty
                    .and_then(|ty| ty.kind().as_non_simd_struct())
                    .filter(|(name, _)| {
                        mojito_types::types::is_nominal_instance(name, LangItem::Origin.linked())
                    })
                    .map(|(name, _)| {
                        Const::Value(CtValue::Struct {
                            name: name.clone(),
                            fields: Vec::new(),
                        })
                    })),
            },
        }
    }

    /// Whether the type `subject` closes to under the bindings conforms to
    /// `trait_name`; `None` for a subject the instance leaves open. A type
    /// shape is the type the instance substitutes, each application in it
    /// answered (`H[_current_target()]`).
    pub(super) fn subject_conforms(
        &self,
        subject: &ParamExpr,
        trait_name: &str,
        bindings: &Bindings,
    ) -> Option<bool> {
        let ty = match (subject.kind(), eval_ct(subject, bindings)) {
            (_, Ok(CtValue::Type(ty))) => ty,
            (ParamKind::TypeShape(ty), _) => substitute_ty(ty, bindings).ok()?,
            _ => return None,
        };
        self.type_conforms(&ty, trait_name, &mut HashSet::new())
    }

    /// A parameter defaulting to a recorded constructor over a generic struct
    /// instance (`dir: Optional[String] = None`, `x: Optional[Int] = 5`):
    /// the omitted-argument path runs the constructor's instance for the
    /// concrete parameter type, so enqueue it and respell the default's target
    /// to that instance. The instance is keyed on the parameter's type, so the
    /// wrapped literal plays no part in selecting it. A lowered default
    /// function (`s: String = String("a")`) is the call's to run: every call
    /// leaving the slot out names its instance, so the declaration enqueues
    /// none.
    fn instantiate_constructed_defaults(
        &mut self,
        owner: &str,
        declaration: &mut MirFunctionDeclaration,
    ) -> Result<(), MonoError> {
        let value_types = declaration.value_types();
        for (index, default) in declaration.defaults.iter_mut().enumerate() {
            let Some(CheckedConst::Construct { target, arg, .. }) = default else {
                continue;
            };
            if matches!(**arg, CheckedConst::Construct { .. }) {
                continue;
            }
            if !self.functions.contains_key(target.as_str()) {
                continue;
            }
            let Some(param_ty) = value_types.get(index) else {
                continue;
            };
            let Some((struct_name, arguments)) = param_ty.kind().as_non_simd_struct() else {
                continue;
            };
            if is_symbolic(param_ty) {
                continue;
            }
            // A non-generic constructor needs no instance, but this default may
            // be the only thing that reaches it, so it is enqueued like any
            // other concrete callee. A struct keyed on its origins' `mut=`
            // alone binds no constructor parameter from the default's
            // type, whose slot no binder decides.
            if arguments.is_empty()
                || self
                    .struct_catalog
                    .declaration(nominal_template(struct_name))
                    .is_none_or(|declaration| declaration.argument_binders().next().is_none())
            {
                let Some(body) = self.functions.get(target.as_str()) else {
                    continue;
                };
                if function_types(body, Signature::of(self.declarations.get(target.as_str())))
                    .any(|ty| is_symbolic(&ty))
                {
                    continue;
                }
                *target = SymbolRef::new(self.enqueue(target, self.base_bindings(), Vec::new())?);
                continue;
            }
            let (bindings, arguments, _) =
                self.infer_receiver_call(owner, target, param_ty, ReceiverCall::default())?;
            // An instance that erased a struct parameter its constructor
            // reads names no construction for the default: each call leaving
            // the slot out builds the struct its own application spells
            // (`mir::fill_omitted_arguments`), as upstream's callee names no
            // default.
            let removed = self.removed_params(target, false);
            if bindings
                .removed
                .iter()
                .any(|binder| !removed.contains(&binder.id))
            {
                *default = None;
                continue;
            }
            let instance = self.enqueue(target, bindings, arguments)?;
            *target = SymbolRef::new(instance);
        }
        Ok(())
    }

    /// The binders a body of `template` may name: its trait's `_Self` when
    /// it is a trait member or nested in one, then those of each
    /// declaration it is nested in, outermost first, then its own.
    pub(super) fn binder_scope(&self, template: &str) -> Vec<ParamDecl> {
        self.trait_owner_binders(template)
            .unwrap_or_default()
            .iter()
            .chain(mojito_mir::mir::binder_scope(
                template,
                |name| self.declarations.get(name),
                |name| self.structs.get(name),
            ))
            .cloned()
            .collect()
    }

    /// The compile-time parameters of the trait whose member `template`
    /// is, or is nested in: upstream's `_Self`, which encloses the member
    /// as a struct's binders enclose its methods, so each of its instances
    /// is keyed on it. `None` for any other function.
    pub(super) fn trait_owner_binders(&self, template: &str) -> Option<&[ParamDecl]> {
        mojito_mir::mir::trait_owner_binders(
            template,
            |name| self.declarations.get(name),
            |name| self.structs.get(name),
            |name| self.source.declarations.trait_declaration(name),
        )
    }

    /// Point each closure and function value naming a body nested in
    /// `owner` at that body's full instance under the instance of `owner`
    /// being specialized: the nested body is a generator over `owner`'s
    /// binders, not a function of its own. A call of it by name is a
    /// direct call, which names its reduced generator as any direct call
    /// does. A generic nested body's value names its generator under this
    /// instance, its enclosing binders bound and its own open, which a call
    /// binding its own parameters extends. A nested generator's symbol at
    /// a generic function register (a `def[...] thin` value binder's
    /// argument) names that generator under the instance its symbol
    /// applies it to, its own binders left for each call through the
    /// register to bind, as the pin's `#kgen.func.symbol` of a nested
    /// `def` leaves them.
    fn instantiate_nested_bodies(
        &mut self,
        owner: &str,
        reg_types: &HashMap<u32, Ty>,
        block: &mut MirBlock,
    ) -> Result<(), MonoError> {
        for instruction in &mut block.instrs {
            self.name_nested_value(owner, reg_types, instruction)?;
            for region in mojito_mir::mir::instruction_regions_mut(instruction) {
                self.instantiate_nested_bodies(owner, reg_types, region)?;
            }
        }
        Ok(())
    }

    /// [`Self::instantiate_nested_bodies`] at the one `instruction`, a
    /// constant or closure naming a body nested in `owner`; any other is
    /// left.
    pub(super) fn name_nested_value(
        &mut self,
        owner: &str,
        reg_types: &HashMap<u32, Ty>,
        instruction: &mut MirInstr,
    ) -> Result<(), MonoError> {
        // A clone without unused arguments declares its generator's
        // nested bodies.
        let generator = mojito_symbol::symbol::removed_argument_generator(owner);
        match instruction {
            MirInstr::Const {
                dest,
                k:
                    Const::FunctionInstance {
                        function: target,
                        arguments,
                        receiver: None,
                    },
            } if self.is_nested(target)
                && reg_types
                    .get(&dest.0)
                    .is_some_and(|ty| matches!(ty.kind(), TyKind::GenericFunc(_)))
                && self.nested_application_scope(target).len() == arguments.len() =>
            {
                let mut generator = target.clone();
                self.apply_nested_generator(owner, &mut generator, arguments)?;
                *instruction = MirInstr::Const {
                    dest: *dest,
                    k: Const::Function(generator),
                };
            }
            // A bracket binding a generic nested body's own parameters
            // (`inner[1]`, or only its origin binders as in
            // `borrow[origin_of(x)]`) makes the closure of that instance.
            MirInstr::MakeClosure {
                function: target,
                arguments,
                ..
            } if !arguments.is_empty()
                && self
                    .declarations
                    .get(target.as_str())
                    .is_some_and(|declaration| {
                        declaration.enclosing.as_deref() == Some(generator)
                    }) =>
            {
                *target = SymbolRef::new(self.nested_value_instance(owner, target, arguments)?);
                arguments.clear();
            }
            MirInstr::MakeClosure {
                function: target, ..
            }
            | MirInstr::Const {
                k: Const::Function(target),
                ..
            } if self
                .declarations
                .get(target.as_str())
                .is_some_and(|declaration| {
                    declaration.enclosing.as_deref() == Some(generator)
                        && declaration.argument_binders().next().is_none()
                }) =>
            {
                let (bindings, arguments) = self.nested_bindings(target, &self.enclosing, false)?;
                *target = SymbolRef::new(self.enqueue(target, bindings, arguments)?);
            }
            MirInstr::MakeClosure {
                function: target, ..
            }
            | MirInstr::Const {
                k: Const::Function(target),
                ..
            } if self
                .declarations
                .get(target.as_str())
                .is_some_and(|declaration| declaration.enclosing.as_deref() == Some(generator)) =>
            {
                let (bindings, arguments) = self.nested_bindings(target, &self.enclosing, false)?;
                if !arguments.is_empty() || bindings.self_instance.is_some() {
                    *target = SymbolRef::new(self.nested_generator(target, bindings, &arguments));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The instance the closure of the generic nested body `target`
    /// names at the bracket `arguments`: its enclosing scope's binders
    /// bound by the instance being specialized, its own by `arguments`,
    /// and defaulted past them. It removes no argument, as a call through
    /// the value passes the whole signature.
    fn nested_value_instance(
        &mut self,
        owner: &str,
        target: &str,
        arguments: &[TyArg],
    ) -> Result<String, MonoError> {
        let decls = self
            .declarations
            .get(target)
            .map(|declaration| declaration.argument_view().into_owned())
            .ok_or_else(|| {
                self.error(
                    Some(owner),
                    format!("closure of `{target}` lacks declaration facts"),
                )
            })?;
        let arguments = arguments
            .iter()
            .map(|argument| substitute_arg(argument, &self.enclosing))
            .collect::<Result<Vec<_>, _>>()?;
        let (mut bindings, mut instance_arguments) =
            self.nested_bindings(target, &self.enclosing, false)?;
        self.bind_instantiated_arguments(owner, target, &decls, &arguments, &mut bindings)?;
        apply_defaults(&decls, &[], &mut bindings)?;
        instance_arguments.extend(ordered_arguments(&decls, &bindings, target)?);
        self.enqueue(target, bindings, instance_arguments)
    }

    /// Name the instance each generic function's value in `block` names
    /// at the arguments its bracket bound, as the pin's value of a
    /// specialized function is the constant symbol of its instance: a
    /// call through it is then a call of a known callee.
    fn name_function_value_instances(
        &mut self,
        owner: &str,
        block: &mut MirBlock,
    ) -> Result<(), MonoError> {
        for instruction in &mut block.instrs {
            for region in mojito_mir::mir::instruction_regions_mut(instruction) {
                self.name_function_value_instances(owner, region)?;
            }
            self.name_function_value(owner, instruction)?;
        }
        Ok(())
    }

    /// [`Self::name_function_value_instances`] at the one `instruction`, a
    /// generic function's value; any other is left.
    pub(super) fn name_function_value(
        &mut self,
        owner: &str,
        instruction: &mut MirInstr,
    ) -> Result<(), MonoError> {
        if let MirInstr::Const { k, .. } = instruction
            && let Const::FunctionInstance {
                function,
                arguments,
                receiver,
            } = k
        {
            let instance =
                self.function_value_instance(owner, function, arguments, receiver.as_ref())?;
            *k = Const::Function(SymbolRef::new(instance));
        }
        Ok(())
    }

    /// The instance a generic function's value names: `target`'s
    /// parameters bound to `arguments`, closed under the instance being
    /// specialized, and defaulted past them, and a static's struct
    /// parameters bound from the struct instance `receiver` it is read
    /// through. A nested body's generator is applied to the binders in
    /// scope where it is declared before its own parameters, as the pin's
    /// `#kgen.func.symbol` of a nested `def` applies it to the enclosing
    /// instance: its leading arguments bind those
    /// ([`Self::nested_application_scope`]), and it names the instance a
    /// closure of it made in that enclosing instance names. It removes no
    /// argument, as a call through the value passes the whole signature.
    fn function_value_instance(
        &mut self,
        owner: &str,
        target: &str,
        arguments: &[TyArg],
        receiver: Option<&Ty>,
    ) -> Result<String, MonoError> {
        let (decls, declared, nested) = self
            .declarations
            .get(target)
            .map(|declaration| {
                (
                    declaration.argument_view().into_owned(),
                    declaration.param_decls.clone(),
                    declaration.enclosing.is_some(),
                )
            })
            .ok_or_else(|| {
                self.error(
                    Some(owner),
                    format!("function value `{target}` lacks declaration facts"),
                )
            })?;
        let arguments = arguments
            .iter()
            .map(|argument| substitute_arg(argument, &self.enclosing))
            .collect::<Result<Vec<_>, _>>()?;
        let (mut bindings, mut instance_arguments, own) = if nested {
            let scope = self.nested_application_scope(target);
            if arguments.len() < scope.len() {
                return Err(self.error(
                    Some(owner),
                    format!(
                        "function value `{target}` binds {} of its {} enclosing binders",
                        arguments.len(),
                        scope.len(),
                    ),
                ));
            }
            let (enclosing, own) = arguments.split_at(scope.len());
            let bound = self.bound_enclosing_arguments(owner, target, &scope, enclosing)?;
            let (bindings, instance_arguments) = self.nested_bindings(target, &bound, false)?;
            (bindings, instance_arguments, own)
        } else {
            (self.base_bindings(), Vec::new(), &arguments[..])
        };
        if let Some(receiver) = receiver {
            let receiver = substitute_ty(receiver, &self.enclosing)?;
            self.bind_static_receiver(owner, target, &receiver, &mut bindings)?;
        }
        // The symbol binds the whole declared list, origin binders and
        // their `mut=` binders in place, as upstream's does; an origin
        // erases, and a `mut=` binder keys the instance as a call's does.
        let whole = own.len() == declared.len() && declared.len() != decls.len();
        let bound_decls = if whole { &declared } else { &decls };
        self.bind_instantiated_arguments(owner, target, bound_decls, own, &mut bindings)?;
        apply_defaults(&decls, &[], &mut bindings)?;
        instance_arguments.extend(ordered_arguments(&decls, &bindings, target)?);
        if whole && let Some(declaration) = self.declarations.get(target) {
            instance_arguments.extend(self.mutability_arguments(
                declaration,
                &mut bindings,
                target,
            )?);
        }
        self.enqueue(target, bindings, instance_arguments)
    }

    /// Name the call of the nested body `target` whose leading `arguments`
    /// apply its generator to the binders in scope where it is declared (an
    /// inflated function type's callee) as that generator under the
    /// instance they spell ([`Self::nested_generator`]), its own arguments
    /// left for the call to bind.
    pub(super) fn apply_nested_generator(
        &mut self,
        owner: &str,
        target: &mut SymbolRef,
        arguments: &mut Vec<TyArg>,
    ) -> Result<(), MonoError> {
        let scope = self.nested_application_scope(target);
        if arguments.len() < scope.len() {
            return Err(self.error(
                Some(owner),
                format!(
                    "call of `{target}` binds {} of its {} enclosing binders",
                    arguments.len(),
                    scope.len(),
                ),
            ));
        }
        let enclosing = arguments
            .drain(..scope.len())
            .map(|argument| substitute_arg(&argument, &self.enclosing))
            .collect::<Result<Vec<_>, _>>()?;
        let bound = self.bound_enclosing_arguments(owner, target, &scope, &enclosing)?;
        let (bindings, instance_arguments) = self.nested_bindings(target, &bound, false)?;
        *target = SymbolRef::new(self.nested_generator(target, bindings, &instance_arguments));
        Ok(())
    }

    /// The bindings of the binders `scope` in scope where the nested body
    /// `target` is declared to the closed arguments `arguments` its value
    /// applies its generator to ([`Self::function_value_instance`]).
    fn bound_enclosing_arguments(
        &self,
        owner: &str,
        target: &str,
        scope: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<Bindings, MonoError> {
        let mut bound = self.base_bindings();
        for (decl, argument) in scope.iter().zip(arguments) {
            let binder = decl.binder();
            match (decl, argument) {
                (ParamDecl::Type { .. }, TyArg::Ty(ty)) => {
                    bind_enclosing_type(decl, &binder, ty.clone(), &mut bound);
                }
                // A deferred slot binds nothing, so a read of the binder
                // fails as unresolved.
                (ParamDecl::Value { .. }, argument) if argument.leaves_open(decl) => {}
                (ParamDecl::Value { .. }, argument)
                    if let Some(value) = argument_binding(argument) =>
                {
                    bound.values.insert(binder, value);
                }
                (ParamDecl::Origin { .. }, _) => {}
                _ => {
                    return Err(self.error(
                        Some(owner),
                        format!(
                            "function value `{target}` binds its enclosing binder `{}` to \
                             `{argument}`",
                            binder.name
                        ),
                    ));
                }
            }
        }
        Ok(bound)
    }

    /// Whether `target` is a closure's body as its storage's method
    /// without parameters of its own.
    /// The bindings and instance arguments of the nested body `target` under
    /// `bindings`, those of the instance (or the unrolled region copy) it is
    /// declared in: keyed by the solution of each binder of the scope it is
    /// declared in, its enclosing declarations' and its regions', but those
    /// the body removed, from its `reduced` generator or its full one. A
    /// body nested in a method of a generic struct is named under the
    /// struct's instance its parameters' solutions spell, when the caller
    /// is no method of it: a function the check lifts from the method's
    /// body, whose own binders they are.
    pub(super) fn nested_bindings(
        &self,
        target: &str,
        bindings: &Bindings,
        reduced: bool,
    ) -> Result<(Bindings, Vec<InstanceArg>), MonoError> {
        let mut bindings = Bindings {
            reduced,
            ..bindings.clone()
        };
        if bindings.self_instance.is_none() {
            bindings.self_instance = self.nested_owner_instance(target, &bindings);
        }
        let mut scope = self.binder_scope(target);
        let own = self
            .declarations
            .get(target)
            .map_or(0, |declaration| declaration.argument_view().len());
        scope.truncate(scope.len().saturating_sub(own));
        let removed = self.removed_params(target, reduced);
        let mut arguments = scope
            .iter()
            .filter(|decl| !removed.contains(decl.id()))
            .map(|decl| {
                let binder = decl.binder();
                let argument = match decl {
                    ParamDecl::Type { .. } => {
                        bindings.types.get(&binder).cloned().map(InstanceArg::Ty)
                    }
                    ParamDecl::Value { .. } => bindings
                        .values
                        .get(&binder)
                        .cloned()
                        .map(InstanceArg::Value),
                    ParamDecl::Origin { .. } => None,
                };
                argument.ok_or_else(|| {
                    self.error(
                        Some(target),
                        format!("nested body reading unresolved parameter `{}`", binder.name),
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut enclosing: Vec<&MirFunctionDeclaration> = std::iter::successors(
            self.declarations
                .get(target)
                .and_then(|declaration| declaration.enclosing.as_deref()),
            |name| {
                self.declarations
                    .get(name)
                    .and_then(|declaration| declaration.enclosing.as_deref())
            },
        )
        .filter_map(|name| self.declarations.get(name))
        .collect();
        enclosing.reverse();
        // An enclosing origin's `mut=` binder the body reads keys it too,
        // though the generator scope lists no slot for it.
        for decl in enclosing
            .iter()
            .flat_map(|declaration| declaration.mutability_binders())
            .filter(|decl| !removed.contains(decl.id()))
        {
            arguments.push(bound_argument(decl, &bindings, target)?);
        }
        Ok((bindings, arguments))
    }

    /// Name the generic nested body `target`'s value under `bindings`, those
    /// of the instance (or unrolled region copy) it is declared in, with
    /// `arguments` their solutions of its enclosing scope's binders: the
    /// generator over its own parameters that a call binding them extends.
    /// A body nested in a method is spelled under its owner instance, as
    /// [`Self::enqueue`] spells the method's, so two instances of a generic
    /// struct name two generators.
    pub(super) fn nested_generator(
        &mut self,
        target: &str,
        bindings: Bindings,
        arguments: &[InstanceArg],
    ) -> String {
        let base = match bindings.self_instance.as_ref().map(|(_, ty)| ty.kind()) {
            Some(struct_ty) if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                mojito_symbol::symbol::retarget_method_symbol(target, name)
                    .unwrap_or_else(|| target.to_string())
            }
            _ => target.to_string(),
        };
        let generator = mojito_symbol::symbol::instance_symbol(&base, arguments);
        self.nested_generators
            .insert(generator.clone(), (target.to_string(), bindings));
        generator
    }

    /// Whether the declaration `target` is nested, at any depth, in the
    /// declaration `scope`.
    pub(super) fn nested_within(&self, target: &str, scope: &str) -> bool {
        std::iter::successors(Some(target), |name| {
            self.declarations
                .get(name)
                .and_then(|declaration| declaration.enclosing.as_deref())
        })
        .skip(1)
        .any(|enclosing| enclosing == mojito_symbol::symbol::removed_argument_generator(scope))
    }

    /// The instance of the generic struct whose method the outermost
    /// declaration `target` is nested in is, under `bindings`: `None` when
    /// it is no such method or `bindings` leave a struct parameter unbound.
    fn nested_owner_instance(&self, target: &str, bindings: &Bindings) -> Option<(String, Ty)> {
        let mut root = target;
        while let Some(enclosing) = self
            .declarations
            .get(root)
            .and_then(|declaration| declaration.enclosing.as_deref())
        {
            root = enclosing;
        }
        let (owner, _) = mojito_symbol::symbol::split_method_symbol(root)?;
        let decls = &self.structs.get(owner)?.param_decls;
        ParamDecl::instance_binders(decls).next()?;
        owner_instance_ty(owner, decls, bindings)
            .ok()
            .map(|ty| (owner.to_string(), ty))
    }

    /// Whether a prefix operator on `ty` calls its declared `dunder`. A
    /// numeric literal's calls it only where the bundled library declares
    /// it: `FloatLiteral` declares no `__pos__`, as upstream's does not, so
    /// `+2.5` keeps the compiler's operator.
    pub(super) fn declares_prefix_dunder(&self, ty: &Ty, dunder: &str) -> bool {
        declared_operator_receiver(ty)
            && (!ty.is_numeric_literal()
                || mojito_types::types::nominal_parts(ty).is_some_and(|(name, _)| {
                    self.declarations.contains_key(&format!("{name}.{dunder}"))
                }))
    }

    /// The by-address verdict of each regular operand, positional then
    /// keyword, of a requirement call `instruction` whose builtin receiver
    /// answers it itself (no witness declares the requirement): the
    /// requirement's, as lowering addressed them
    /// ([`mojito_mir::mir::call_by_address_operands`]), so each addressed
    /// operand is read back for the builtin. `None` for any other
    /// instruction.
    fn builtin_dispatch_by_address(
        &self,
        function: &MirFunction,
        instruction: &MirInstr,
    ) -> Option<Vec<bool>> {
        let MirInstr::MethodCall { recv, resolved, .. } = instruction else {
            return None;
        };
        let receiver = function.reg_types.get(&recv.0)?;
        if !self.answers_requirement_itself(resolved.as_deref(), receiver) {
            return None;
        }
        Some(
            mojito_mir::mir::call_by_address_operands(
                function,
                instruction,
                &self.source.declarations,
            )
            .map_or_default(|call| {
                call.operands
                    .iter()
                    .map(|operand| operand.by_address.is_some())
                    .collect()
            }),
        )
    }
    /// Whether the instance `name` is of a method taking a receiver.
    fn takes_receiver(&self, name: &str) -> bool {
        self.instance_names
            .get(name)
            .and_then(|&index| self.declarations.get(&self.instances[index].0.template))
            .is_some_and(|declaration| declaration.has_receiver)
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "TODO: split this pass"
    )]
    pub(super) fn rewrite_blocks(
        &mut self,
        owner: &str,
        function: &mut MirFunction,
        block: &mut MirBlock,
    ) -> Result<(), MonoError> {
        // Argument loads a devirtualized capturing call needs, spliced in
        // ahead of the call once the walk over this block is done.
        let mut preludes: Vec<(usize, Vec<MirInstr>)> = Vec::new();
        // The read and copy of a method's reference result its result
        // adapter became, which follow the call, past its error region.
        let mut postludes: Vec<(usize, Vec<MirInstr>)> = Vec::new();
        for (index, instruction) in block.instrs.iter_mut().enumerate() {
            let regions = mojito_mir::mir::instruction_regions_mut(instruction);
            if !regions.is_empty() {
                for region in regions {
                    self.rewrite_blocks(owner, function, region)?;
                }
                continue;
            }
            // A `def(...)` bound's `__call__` requirement called on an
            // inflated function type is its callee's direct call.
            if let Some(bound) =
                mojito_mir::mir::direct_from_inflated_bound_call(instruction, function)
                && let MirInstr::Call {
                    func,
                    param_arg_regs,
                    instantiated_args,
                    ..
                } = &mut **instruction
            {
                if let Some(declaration) = self.declarations.get(func.0.as_str()) {
                    mojito_mir::mir::witness_arguments(
                        &bound,
                        &declaration.param_decls,
                        param_arg_regs,
                    );
                }
                // A nested callee's leading arguments apply its generator
                // to the instance it is declared in, over the view of its
                // declared list its generator scope binds.
                if self.is_nested(&func.0) {
                    if let Some(declaration) = self.declarations.get(func.0.as_str()) {
                        *instantiated_args = ParamDecl::argument_view_arguments(
                            &declaration.param_decls,
                            instantiated_args,
                        );
                    }
                    self.apply_nested_generator(owner, &mut func.0, instantiated_args)?;
                }
            }
            if let Some(folded) = folded_literal_operator(instruction, &function.reg_types) {
                **instruction = folded;
                continue;
            }
            // A prefix `-`/`~` on a struct operand, a `SIMD` among them,
            // calls its dunder (`__neg__`/`__invert__`); `not` arrives
            // over the `Bool` its operand's `__bool__` returned. Only a
            // register-passable operand reaches here: MIR lowers an
            // operator its check contracted as its method's call, whose
            // receiver is addressed where the method takes it so.
            if let MirInstr::UnOp {
                op,
                dest,
                a,
                raises,
            } = &mut **instruction
                && matches!(
                    op,
                    mojito_ast::ast::PrefixOp::Neg
                        | mojito_ast::ast::PrefixOp::Invert
                        | mojito_ast::ast::PrefixOp::Pos
                )
                && function
                    .reg_types
                    .get(&a.0)
                    .is_some_and(|ty| self.prefix_calls_dunder(ty, op.dunder()))
            {
                let raises = raises.take();
                **instruction =
                    dunder_method_call(*dest, *a, op.dunder(), None, raises, Vec::new());
            }
            // A comparison through a bound names its requirement, which a
            // struct instance (a `SIMD` among them) or a `Pointer` answers
            // with its witness dunder below; any other builtin answers it
            // itself.
            if let MirInstr::BinOp { a, resolved, .. } = &mut **instruction
                && let Some(dispatch) = resolved
                    .as_deref()
                    .filter(|symbol| mojito_symbol::symbol::is_trait_dispatch_symbol(symbol))
                && !function
                    .reg_types
                    .get(&a.0)
                    .is_some_and(|ty| self.keeps_operator_dispatch(ty, dispatch))
            {
                *resolved = None;
            }
            // A binary operator on a struct left operand, a `SIMD` among
            // them, calls its operator method, so the shared resolver
            // monomorphizes the compiled instance (`String.__add__`,
            // `SIMD.__lt__`, user `__eq__`, …).
            // `in`/`not in` dispatch on the right operand and stay
            // untouched (they keep their contextual rejection). As with
            // the prefix arm, a contracted operator never reaches here, so
            // the left operand is register-passable.
            if let MirInstr::BinOp {
                op,
                dest,
                a,
                b,
                resolved,
                raises,
                ..
            } = &mut **instruction
                && let Some(method) = mojito_mir::mir::operator_method(*op)
                && function
                    .reg_types
                    .get(&a.0)
                    .is_some_and(|ty| self.operator_calls_method(ty, resolved.as_deref()))
            {
                let (resolved, raises) = (resolved.take(), raises.take());
                **instruction = dunder_method_call(*dest, *a, method, resolved, raises, vec![*b]);
            }
            // A comparison requirement called on a builtin instance
            // (`a.__lt__(b)`, or `a < b` through a bound) is the
            // builtin's own comparison; a `SIMD` instance's is its
            // declared dunder, which the witness resolves.
            if let MirInstr::MethodCall {
                dest,
                recv,
                method,
                resolved,
                args,
                raises,
                ..
            } = &mut **instruction
                && let [other] = args.as_slice()
                && let Some(op) = comparison_of_dunder(method)
                && function
                    .reg_types
                    .get(&recv.0)
                    .is_some_and(|ty| self.compares_as_builtin(method, resolved.as_deref(), 1, ty))
            {
                **instruction = MirInstr::BinOp {
                    op,
                    dest: *dest,
                    a: *recv,
                    b: *other,
                    resolved: None,
                    raises: raises.take(),
                    refined_bound: None,
                    fastmath: None,
                };
            }
            let dispatch_by_address = self.builtin_dispatch_by_address(function, instruction);
            match &mut **instruction {
                MirInstr::Call {
                    dest,
                    func,
                    args,
                    param_arg_regs,
                    receiver: static_receiver,
                    instantiated_args,
                    spread,
                    result,
                    ..
                } => {
                    // A generic nested body's value is named as its
                    // generator under the instance or unrolled region
                    // copy it is declared in, whose bindings its
                    // instance inherits.
                    let region = self.nested_generators.get(func.0.as_str()).cloned();
                    if let Some((template, _)) = &region {
                        func.0 = SymbolRef::new(template);
                    }
                    if !self.functions.contains_key(func.0.as_str()) {
                        continue;
                    }
                    // A direct constructor call's `out self` is its result
                    // slot, or its destination when it passes none, not
                    // the declared `None` return — bind it as the
                    // receiver. A body nested in an initializer shares
                    // its symbol's prefix but takes no receiver. A call
                    // of a method passes its receiver as operand 0, which
                    // binds the owner's parameters as a method call's
                    // receiver does.
                    let out = result.unwrap_or(*dest);
                    let receiver = match self
                        .direct_receiver(&func.0, function.reg_types.contains_key(&out.0))
                    {
                        Some(DirectReceiver::Out) => Some(out),
                        Some(DirectReceiver::FirstArgument) => args.first().copied(),
                        None => None,
                    };
                    // A nested `def`'s direct call binds its enclosing
                    // binders from this instance's, or from its region
                    // copy's.
                    // The instance identity carries the spelled receiver
                    // of a static call, so the resolved call keeps none.
                    let spelled = static_receiver.take();
                    let receiver = CallReceiver::of(function, receiver, out, owner)?;
                    let (target, bindings, arguments) = self.answering(owner, |this| {
                        this.infer_call(
                            owner,
                            &func.0,
                            receiver.as_ref(),
                            param_arg_regs,
                            instantiated_args,
                            Some(
                                region
                                    .as_ref()
                                    .map_or(&this.enclosing, |(_, bindings)| bindings),
                            ),
                            spelled.as_ref(),
                        )
                    })?;
                    let reduced = bindings.reduced;
                    func.0 = SymbolRef::new(self.enqueue(&target, bindings, arguments)?);
                    if reduced {
                        self.drop_removed_call_arguments(
                            &target,
                            mojito_mir::mir::CallOperands { args, spread },
                        );
                    }
                    param_arg_regs.clear();
                    instantiated_args.clear();
                }
                MirInstr::MethodCall {
                    dest,
                    recv,
                    method,
                    resolved,
                    result_adapter,
                    args,
                    param_arg_regs,
                    param_decls,
                    instantiated_args,
                    ..
                } => {
                    let receiver = function.reg_types.get(&recv.0).ok_or_else(|| {
                        self.error(Some(owner), "method receiver lacks a MIR type")
                    })?;
                    if let Some(by_address) = dispatch_by_address {
                        // The builtin answers the call itself, taking its
                        // operands by value and none of the requirement's
                        // compile-time arguments.
                        *resolved = None;
                        param_decls.clear();
                        instantiated_args.clear();
                        param_arg_regs.clear();
                        let operands = args.iter_mut().enumerate().map(|(index, register)| {
                            (register, by_address.get(index).copied().unwrap_or(false))
                        });
                        let loads =
                            mojito_mir::mir::read_addressed_operands(function, recv, operands);
                        if !loads.is_empty() {
                            preludes.push((index, loads));
                        }
                        continue;
                    }
                    let receiver = CallReceiver {
                        ty: receiver.clone(),
                        result_slot: *recv == *dest,
                    };
                    let site = MethodCallSite {
                        method,
                        resolved: resolved.as_deref(),
                        arguments: args.len(),
                        param_decls,
                    };
                    let Some(bound) = self.resolve_method_call(
                        owner,
                        &receiver,
                        site,
                        param_arg_regs,
                        instantiated_args,
                    )?
                    else {
                        continue;
                    };
                    // The adapter copies the element out of a reference
                    // the method returns: one that returns the element
                    // itself needs none.
                    if !bound.returns_reference {
                        *result_adapter = None;
                    }
                    *resolved = Some(SymbolRef::new(bound.instance));
                    let postlude = self.method_call_as_call(
                        &bound.target,
                        bound.reduced,
                        function,
                        instruction,
                    );
                    if !postlude.is_empty() {
                        postludes.push((index, postlude));
                    }
                }
                // An indirect call of a function value naming a known body
                // becomes its direct call; any other keeps the
                // instruction and lowers through its two-word
                // `{invoke, env}` value.
                MirInstr::CallIndirect {
                    dest,
                    callee,
                    raises,
                    args,
                    capture_accesses,
                    param_arg_regs,
                    param_decls: contract,
                    resolved,
                    instantiated_args,
                    instantiated_contract,
                    spread,
                    ..
                } => {
                    let dependent_callable = function.reg_types.get(&callee.0).is_some_and(|ty| {
                        matches!(
                            peel_refs(ty).kind(),
                            TyKind::GenericFunc(_)
                                | TyKind::Param {
                                    callable_bound: Some(_),
                                    ..
                                }
                        )
                    });
                    if let Some((callable, captures_are_empty)) =
                        self.callable_targets.get(&callee.0).cloned()
                        && (captures_are_empty || dependent_callable)
                    {
                        let target = callable.to_string();
                        // The lifted body takes its environment as leading
                        // reference parameters: the direct call passes the
                        // captured places themselves.
                        if !captures_are_empty {
                            let captured = self.capture_arguments(owner, function, &callable)?;
                            args.splice(0..0, captured.iter().map(|(reg, _)| *reg));
                            let loads = captured
                                .into_iter()
                                .map(|(dest, place)| MirInstr::MakeRef { dest, place })
                                .collect();
                            preludes.push((index, loads));
                        }
                        let first = args.first().copied();
                        let out = *dest;
                        let caller = &*function;
                        let receiver = |receiver: DirectReceiver| {
                            let register = match receiver {
                                DirectReceiver::FirstArgument => first,
                                DirectReceiver::Out => {
                                    caller.reg_types.contains_key(&out.0).then_some(out)
                                }
                            };
                            CallReceiver::of(caller, register, out, owner)
                        };
                        let concrete = match self.bind_known_callee(
                            owner,
                            &target,
                            contract,
                            (param_arg_regs, instantiated_args),
                            &receiver,
                        )? {
                            KnownCallee::Bound {
                                template,
                                instance,
                                reduced,
                            } => {
                                if reduced {
                                    self.drop_removed_call_arguments(
                                        &template,
                                        mojito_mir::mir::CallOperands { args, spread },
                                    );
                                }
                                instance
                            }
                            KnownCallee::Named(concrete) => concrete,
                        };
                        if let Some(address) =
                            self.address_deinit_receiver(&concrete, function, args.first_mut())
                        {
                            preludes.push((index, address));
                        }
                        **instruction = MirInstr::Call {
                            dest: *dest,
                            func: mojito_mir::mir::FuncRef(SymbolRef::new(concrete)),
                            raises: raises.clone(),
                            args: std::mem::take(args),
                            capture_accesses: std::mem::take(capture_accesses),
                            param_arg_regs: Vec::new(),
                            receiver: None,
                            instantiated_args: Vec::new(),
                            spread: spread.take(),
                            result: None,
                        };
                        continue;
                    }
                    let kept = kept_indirect_call(
                        contract,
                        resolved.as_deref(),
                        function.reg_types.get(&callee.0),
                    );
                    if kept.clears_contract {
                        param_arg_regs.clear();
                        instantiated_args.clear();
                        contract.clear();
                        *instantiated_contract = None;
                    }
                    if let Some(target) = kept.resolved {
                        *resolved = Some(SymbolRef::new(target));
                    }
                }
                site @ (MirInstr::MakeClosure { .. }
                | MirInstr::Const {
                    k: Const::Function(_) | Const::Value(_),
                    ..
                }
                | MirInstr::GlobalConstant {
                    value: Const::Value(_),
                    ..
                }) => self.name_reached_value(owner, site)?,
                // A value-parameter read (`Self.length`) resolves to
                // the bound constant carried by the receiver instance's
                // type arguments — the VM's `get_field` value-parameter
                // fallback over reified `value_params`.
                MirInstr::GetField { dest, base, field } => {
                    let Some(receiver) = function.reg_types.get(&base.0) else {
                        continue;
                    };
                    let Some(constant) =
                        self.value_param_constant(receiver, field, function.reg_types.get(&dest.0))
                    else {
                        continue;
                    };
                    **instruction = MirInstr::Const {
                        dest: *dest,
                        k: constant,
                    };
                }
                // A projection below a struct-typed parameter value
                // (`Self.e.rows`) folds through the bound value's fields.
                MirInstr::LoadPlace { dest, place }
                    if !place.is_whole_root()
                        && place.steps().all(|projection| {
                            matches!(projection, mojito_mir::mir::Proj::Field(_))
                        }) =>
                {
                    let mut steps = place.steps();
                    let Some(mojito_mir::mir::Proj::Field(field)) = steps.next() else {
                        continue;
                    };
                    let Some(receiver) = function.var_tys.get(&place.root) else {
                        continue;
                    };
                    let read = function.reg_types.get(&dest.0);
                    let Some(constant) =
                        steps
                            .try_fold(
                                self.value_param_constant(receiver, field, read),
                                |constant, projection| {
                                    let (
                                        mojito_mir::mir::Proj::Field(field),
                                        Some(Const::Value(CtValue::Struct { fields, .. })),
                                    ) = (projection, constant)
                                    else {
                                        return None;
                                    };
                                    Some(fields.iter().find(|(name, _)| name == field).and_then(
                                        |(_, value)| Const::of_parameter_value(value, read),
                                    ))
                                },
                            )
                            .flatten()
                    else {
                        continue;
                    };
                    let dest = *dest;
                    **instruction = MirInstr::Const { dest, k: constant };
                }
                // Checker-selected subscript invocations retarget to
                // their concrete instances exactly like method calls;
                // intrinsic storage subscripts carry no nominal call and
                // pass through.
                MirInstr::Index {
                    dest,
                    base,
                    call: Some(contract),
                    ..
                } => {
                    let (dest, base) = (*dest, *base);
                    let accessor = self.rewrite_subscript_call(
                        owner,
                        function,
                        base,
                        1,
                        Some(dest),
                        contract,
                    )?;
                    if let Some(accessor) = accessor {
                        let postlude =
                            self.subscript_read_as_call(&accessor, function, instruction);
                        if !postlude.is_empty() {
                            postludes.push((index, postlude));
                        }
                    }
                }
                MirInstr::MultiIndex {
                    dest,
                    object,
                    args,
                    call: Some(call),
                } => {
                    let (dest, object) = (*dest, *object);
                    let accessor = self.rewrite_subscript_call(
                        owner,
                        function,
                        object,
                        args.len(),
                        Some(dest),
                        call,
                    )?;
                    if let Some(accessor) = accessor {
                        let postlude =
                            self.subscript_read_as_call(&accessor, function, instruction);
                        if !postlude.is_empty() {
                            postludes.push((index, postlude));
                        }
                    }
                }
                // A store is the call of its setter: one naming the
                // generator without the setter's unused arguments
                // becomes that call, which passes none for them.
                // The value is the setter's last operand.
                MirInstr::MultiSet {
                    receiver,
                    args,
                    call,
                    ..
                } => {
                    let receiver = *receiver;
                    let dropped = self.rewrite_subscript_call(
                        owner,
                        function,
                        receiver,
                        args.len() + 1,
                        None,
                        call,
                    )?;
                    if let Some(dropped) = dropped
                        && let Some(declared) = self.declarations.get(dropped.target.as_str())
                    {
                        let dest = Reg(function.n_regs);
                        function.n_regs += 1;
                        function.reg_types.insert(dest.0, Ty::none());
                        if !mojito_mir::mir::subscript_store_call(
                            instruction,
                            dest,
                            &declared.call_layout(),
                        ) {
                            return Err(self.error(
                                Some(owner),
                                format!(
                                    "the store through `{}` does not fill its setter's slots",
                                    dropped.target
                                ),
                            ));
                        }
                        self.method_call_as_call(
                            &dropped.target,
                            dropped.reduced,
                            function,
                            instruction,
                        );
                    }
                }
                _ => {}
            }
        }
        block
            .instrs
            .iter_mut()
            .for_each(|op| drop_parameter_slots(op));
        let mut preludes: Vec<(usize, Vec<MirOp>)> = preludes
            .into_iter()
            .map(|(index, prelude)| (index, block.instrs[index].replacing(prelude).collect()))
            .collect();
        // A postlude follows its call's error region, which decides the
        // call's result defined, and precedes any prelude of the
        // instruction after it. A region that hands the result on, an
        // inlined raising body's yielding the value its call returned,
        // reads it in its normal arm, which the postlude opens instead. A
        // region the block's terminator carries, a discarded result's
        // inlined raising body breaking with the flag, has no normal arm to
        // open, so the postlude takes one of its own after the call, as the
        // body of upstream's witness thunk decides its call's result before
        // reading it.
        for (index, postlude) in postludes.into_iter().rev() {
            let flag = block.instrs[index].raise_edge().map(|raises| raises.flag);
            let result = postlude_result(&postlude);
            let mut postlude: Vec<MirOp> = block.instrs[index].replacing(postlude).collect();
            let region = flag.and_then(|flag| {
                block.instrs[index + 1..]
                    .iter()
                    .position(|instruction| matches!(&**instruction, MirInstr::If { cond, .. } if *cond == flag))
                    .map(|region| index + 1 + region)
            });
            if let Some(region) = region
                && let Some(result) = result
                && let MirInstr::If { orelse, .. } = &mut *block.instrs[region]
                && reads_register(orelse, result)
            {
                orelse.instrs.splice(0..0, postlude);
                continue;
            }
            if region.is_none()
                && let Some(flag) = flag
                && mojito_mir::mir::terminator_regs(&block.term).contains(&flag)
                && result.is_none_or(|result| {
                    !mojito_mir::mir::terminator_regs(&block.term).contains(&result)
                })
            {
                postlude = block.instrs[index]
                    .replacing([normal_arm(flag, postlude)])
                    .collect();
            }
            let at = region.map_or(index + 1, |region| region + 1);
            let position = preludes.partition_point(|(prelude, _)| *prelude < at);
            preludes.insert(position, (at, postlude));
        }
        for (index, prelude) in preludes.into_iter().rev() {
            block.instrs.splice(index..index, prelude);
        }

        Ok(())
    }

    /// Whether the declaration `target` is a body nested in another,
    /// whose value names its generator applied to the enclosing instance
    /// ([`Self::function_value_instance`]).
    pub(in crate::native) fn is_nested(&self, target: &str) -> bool {
        self.declarations
            .get(target)
            .is_some_and(|declaration| declaration.enclosing.is_some())
    }

    /// Enqueue the instance of the function value `target` names, a
    /// concrete body reached through no call, and return its symbol: `None`
    /// for a generic or still-symbolic body, left for the call sites that
    /// bind it.
    fn enqueue_function_value(&mut self, target: &str) -> Result<Option<String>, MonoError> {
        let Some(body) = self.functions.get(target) else {
            return Ok(None);
        };
        if function_types(body, Signature::of(self.declarations.get(target)))
            .any(|ty| is_symbolic(&ty))
            || self
                .declarations
                .get(target)
                .is_some_and(|declaration| declaration.argument_binders().next().is_some())
        {
            return Ok(None);
        }
        self.enqueue(target, self.base_bindings(), Vec::new())
            .map(Some)
    }

    /// Name the instance the function value `instruction` reaches, as
    /// [`Self::rewrite_blocks`] names each: a retained callable names its
    /// lifted body on the instruction, enqueued so the reachable graph
    /// carries the compiled target the thunk will call. A body nested in
    /// this one already names its instance
    /// ([`Self::instantiate_nested_bodies`]). A generic nested `def` is no
    /// body of its own: each call site binding its parameters enqueues an
    /// instance. A closed constant's function symbols (an `OptionalReg` of
    /// a function, frozen, or a pack of callables' static array) are
    /// function values the instance reaches, each named at its instance.
    /// Any other instruction is left.
    pub(super) fn name_reached_value(
        &mut self,
        owner: &str,
        instruction: &mut MirInstr,
    ) -> Result<(), MonoError> {
        match instruction {
            MirInstr::MakeClosure {
                function: target, ..
            }
            | MirInstr::Const {
                k: Const::Function(target),
                ..
            } => {
                if let Some(instance) = self.enqueue_function_value(target)? {
                    *target = SymbolRef::new(instance);
                }
                Ok(())
            }
            MirInstr::Const {
                k: Const::Value(value),
                ..
            }
            | MirInstr::GlobalConstant {
                value: Const::Value(value),
                ..
            } => value.visit_func_symbols_mut(&mut |target| {
                if target.is_bare() && !self.is_nested(&target.symbol) {
                    if let Some(instance) = self.enqueue_function_value(&target.symbol)? {
                        target.symbol = SymbolRef::new(instance);
                    }
                    Ok::<_, MonoError>(())
                } else {
                    let instance = self.function_value_instance(
                        owner,
                        &target.symbol,
                        &target.arguments,
                        None,
                    )?;
                    *target = FuncSymbolRef::bare(instance);
                    Ok(())
                }
            }),
            _ => Ok(()),
        }
    }

    /// The signature of the output instance `name`, read from the
    /// declaration its materialization made.
    pub(super) fn instance_signature(&self, name: &str) -> Signature<'_> {
        Signature::of(
            self.output_decl_positions
                .get(name)
                .map(|&position| &self.output_function_decls[position]),
        )
    }

    /// Discover the structs the instance `function` of `owner`, named
    /// `name`, names.
    pub(super) fn discover_structs(
        &mut self,
        owner: &str,
        name: &str,
        function: &MirFunction,
    ) -> Result<(), MonoError> {
        let mut seeds = function_types(function, self.instance_signature(name)).collect::<Vec<_>>();
        // Storage take/destroy intrinsics name their element type directly on
        // the instruction; seed it so the element's struct lays out and its
        // lifecycle members join the walk even when no register or variable
        // carries the bare element type.
        push_instruction_types(&function.body, &mut seeds);
        self.discover_struct_types(owner, seeds)?;
        self.enqueue_lifecycle_members(owner, name, function)
    }

    /// Declare each struct instance `seeds`, the types an instance of
    /// `owner` names, reach, and each one its fields reach in turn: a
    /// `SIMD` and a `StringLiteral` instance among them.
    pub(super) fn discover_struct_types(
        &mut self,
        owner: &str,
        seeds: Vec<Ty>,
    ) -> Result<(), MonoError> {
        // Each type beside whether a value of it is held: a struct's
        // argument and a pointee are not laid out by the type naming them.
        let types = seeds.into_iter().map(|ty| (ty, true)).collect::<Vec<_>>();
        self.discover_struct_stack(owner, types)
            .map_err(|(error, _)| error)
    }

    /// [`Self::discover_struct_types`] over the work `types` holds, each
    /// type beside whether a value of it is held, the last first. A failure
    /// answers the work left beside it, the failing type on top, for a
    /// retry a blocker forced (the seam's `closing`) to resume from.
    pub(super) fn discover_struct_stack(
        &mut self,
        owner: &str,
        mut types: DiscoveryWork,
    ) -> Result<(), (MonoError, DiscoveryWork)> {
        while let Some((ty, held)) = types.pop() {
            let depth = types.len();
            if let Err(error) = self.discover_struct_type(owner, &ty, held, &mut types) {
                types.truncate(depth);
                types.push((ty, held));
                return Err((error, types));
            }
        }
        Ok(())
    }

    /// Discover the type `ty` of [`Self::discover_struct_stack`], held when
    /// `held`, pushing the types it reaches onto `types`.
    fn discover_struct_type(
        &mut self,
        owner: &str,
        ty: &Ty,
        held: bool,
        types: &mut Vec<(Ty, bool)>,
    ) -> Result<(), MonoError> {
        if ty.kind().is_non_simd_struct() && !self.discovered_types.insert(ty.clone()) {
            return Ok(());
        }
        let mut nested = Vec::new();
        collect_nested_types(ty, &mut nested);
        let opaque = ty.is_non_simd_struct();
        types.extend(nested.into_iter().map(|nested| (nested, held && !opaque)));
        if ty.kind().known_simd().is_some() {
            self.declare_simd_instance(owner, ty)?;
        }
        if ty.is_string_literal() {
            self.declare_string_literal_instance(owner, ty)?;
        }
        let Some((name, _)) = ty.kind().as_non_simd_struct() else {
            return Ok(());
        };
        let template_name = name.split("$mono").next().unwrap_or(name).to_string();
        let Some(template) = self.structs.get(template_name.as_str()) else {
            return Ok(());
        };
        // A static method being run at compile time may be what a field
        // type of its own struct applies (`SIMD[dt, Self.width()]`): the
        // struct is declared by the body that uses it, once the method
        // has run. A struct whose field types are closed lays out now,
        // for the method to construct it. A method that removed its
        // struct's parameters is named off the template. An `__init__`
        // being run constructs the struct, which is declared for it, and
        // a method taking `self` reads a value of it, which is laid out.
        if template.fields.iter().any(|(_, ty)| is_symbolic(ty))
            && self.demand_stack.iter().any(|demanded| {
                !mojito_symbol::symbol::is_initializer_symbol(demanded)
                    && !self.takes_receiver(demanded)
                    && mojito_symbol::symbol::split_method_symbol(demanded)
                        .is_some_and(|(instance, _)| instance == name || instance == template_name)
            })
        {
            self.discovered_types.remove(ty);
            return Ok(());
        }
        let Some(bindings) = self.struct_bindings(owner, ty)? else {
            return Ok(());
        };
        // A field type may apply a function to the struct's parameters
        // (`SIMD[dt, h(Self.n)]`): the application is demanded as a
        // body's is, and the fields are substituted again.
        let fields = loop {
            self.applications.pending.borrow_mut().clear();
            let fields = template
                .fields
                .iter()
                .map(|(field, ty)| Ok((field.clone(), substitute_field(ty, &bindings)?)))
                .collect::<Result<Vec<_>, MonoError>>();
            if !self.answer_pending(owner, &bindings)? {
                break self.erased_layout(owner, template, &bindings, fields);
            }
        };
        // An erased instance no value holds needs no layout, as upstream
        // lays out no pointee; one a value reaches later lays out then.
        let fields = match fields {
            Err(_) if !held => {
                self.discovered_types.remove(ty);
                return Ok(());
            }
            fields => fields?,
        };
        if let Some(existing) = self
            .output_struct_positions
            .get(name.as_str())
            .map(|&position| &self.output_structs[position])
        {
            // Output declarations dedupe by name, but a checker-concrete
            // generic application keeps its template name — two distinct
            // instantiations would silently share whichever declaration
            // was discovered first. Sharing is benign only when the field
            // substitutions are equivalent modulo pointer element types
            // (every pointer is one opaque target word and drops inertly
            // — the `ThinAllocation`/`List` shape); anything else rejects
            // contextually instead of laying out against the wrong
            // instance. Renaming concrete applications to instance
            // symbols is the Collections slice's canonicalization
            // prerequisite.
            if !fields_equivalent(&existing.fields, &fields) {
                return Err(self.error(
                    Some(owner),
                    format!(
                        "struct instance `{name}` has conflicting field \
                         substitutions (instance identity collision): {:?} versus {fields:?}",
                        existing.fields
                    ),
                ));
            }
            return Ok(());
        }
        types.extend(fields.iter().map(|(_, ty)| (ty.clone(), true)));
        let declaration = self.instance_declaration(template, name, fields, &bindings);
        self.declare_output_struct(declaration);
        Ok(())
    }

    /// Declare the `SIMD` instance the closed `SIMD` type `ty` names
    /// ([`mojito_symbol::symbol::member_table_name`]), unless it is
    /// declared: upstream's `SIMD[dt, n]` is a struct instance whose
    /// fields and witness tables a backend reads from a value's type. It is
    /// declared for every closed `SIMD` a discovered body holds, and for a
    /// member demanded from a type no body holds; the member instances
    /// already filed under its name join its table then.
    pub(super) fn declare_simd_instance(&mut self, owner: &str, ty: &Ty) -> Result<(), MonoError> {
        let Some(name) = mojito_symbol::symbol::member_table_name(ty) else {
            return Ok(());
        };
        if self.output_struct_positions.contains_key(name.as_ref()) {
            return Ok(());
        }
        let (Some(template), Some((_, arguments)), Some((dtype, width))) = (
            self.structs.get(LangItem::Simd.linked()),
            mojito_types::types::nominal_parts(ty),
            ty.kind().known_simd(),
        ) else {
            return Ok(());
        };
        let mut bindings = self.base_bindings();
        bind_mutability_args(&template.param_decls, &arguments, &mut bindings);
        bind_ty_args(
            &template.argument_view(),
            &template.view_arguments(&arguments),
            &mut bindings,
        )
        .map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing struct `{}`: {e}", template.name),
            )
        })?;
        // The storage is upstream's `!pop.simd<width, dtype>`, which
        // `Self._mlir_type` denotes.
        let fields = template
            .fields
            .iter()
            .map(|(field, field_ty)| {
                let substituted = substitute_field(field_ty, &bindings)
                    .ok()
                    .filter(|substituted| !is_symbolic(substituted))
                    .unwrap_or_else(|| mojito_types::types::kgen_simd_ty(dtype, width));
                (field.clone(), substituted)
            })
            .collect();
        let declaration = self.instance_declaration(template, &name, fields, &bindings);
        self.declare_output_struct(declaration);
        Ok(())
    }

    /// Declare the `StringLiteral` instance the literal type `ty` of known
    /// text names ([`mojito_symbol::symbol::member_table_name`]), unless it
    /// is declared: upstream's `StringLiteral[value]` is a struct instance,
    /// field-less, whose witness tables a backend reads from a value's
    /// type, so each text's member instances join its own table.
    fn declare_string_literal_instance(&mut self, owner: &str, ty: &Ty) -> Result<(), MonoError> {
        let Some(name) = mojito_symbol::symbol::member_table_name(ty) else {
            return Ok(());
        };
        if self.output_struct_positions.contains_key(name.as_ref()) {
            return Ok(());
        }
        let (Some(template), Some((_, arguments))) = (
            self.structs.get(LangItem::StringLiteral.linked()),
            mojito_types::types::nominal_parts(ty),
        ) else {
            return Ok(());
        };
        let mut bindings = self.base_bindings();
        bind_mutability_args(&template.param_decls, &arguments, &mut bindings);
        bind_ty_args(
            &template.argument_view(),
            &template.view_arguments(&arguments),
            &mut bindings,
        )
        .map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing struct `{}`: {e}", template.name),
            )
        })?;
        let fields = template
            .fields
            .iter()
            .map(|(field, field_ty)| Ok((field.clone(), substitute_field(field_ty, &bindings)?)))
            .collect::<Result<Vec<_>, MonoError>>()?;
        let declaration = self.instance_declaration(template, &name, fields, &bindings);
        self.declare_output_struct(declaration);
        Ok(())
    }

    /// The concrete declaration `name` of the struct instance `template`
    /// under `bindings` lays out as `fields`: the template's, with its
    /// parameters, associated members, and tables cleared and its
    /// conformances decided under `bindings`.
    fn instance_declaration(
        &self,
        template: &MirStructDeclaration,
        name: &str,
        fields: Vec<(String, Ty)>,
        bindings: &Bindings,
    ) -> MirStructDeclaration {
        let mut declaration = template.clone();
        declaration.fields = fields;
        declaration.name = name.to_string();
        declaration.param_decls.clear();
        declaration.associated_types.clear();
        declaration.parameterized_associated_types.clear();
        declaration.associated_values.clear();
        declaration.parameterized_associated_values.clear();
        declaration.members.clear();
        declaration.witness_tables.clear();
        declaration.conformances = self.instance_conformances(&template.conformances, bindings);
        declaration.declared = self.instance_conformances(&template.declared, bindings);
        declaration
    }

    /// The substituted `fields` of a struct instance under `bindings`. An
    /// erased instance (`Box[_REMOVED_ARG]`) lays out only where no field
    /// reads an erased argument; one that does fails explicitly, since the
    /// instance taking it removed a parameter its layout needs.
    fn erased_layout(
        &self,
        owner: &str,
        template: &MirStructDeclaration,
        bindings: &Bindings,
        fields: Result<Vec<(String, Ty)>, MonoError>,
    ) -> Result<Vec<(String, Ty)>, MonoError> {
        if bindings.removed.is_empty() {
            return fields;
        }
        if fields
            .as_ref()
            .is_ok_and(|fields| !fields.iter().any(|(_, ty)| is_symbolic(ty)))
        {
            return fields;
        }
        let read = bindings.removed.iter().find(|binder| {
            template
                .fields
                .iter()
                .any(|(_, ty)| mojito_types::types::names_binder(ty, binder))
        });
        match read {
            Some(binder) => Err(self.error(
                Some(owner),
                format!(
                    "`{}` lays out parameter `{}`, which `{owner}` removed",
                    template.name, binder.name
                ),
            )),
            None => fields,
        }
    }

    /// Enqueue the destructor of every struct `function` tears down
    /// ([`destroyed_structs`]), and the copy and move constructors of every
    /// struct it copies and moves ([`relocated_structs`]), without naming
    /// them, as upstream's destructor and copy/move insertion leaves a call
    /// to each at its site: the member is a reference of the body, as a
    /// call is. A body that drops, copies, or moves a value of a symbolic
    /// type demands that member of every struct it names. A copy or move
    /// of an erased instance (`Box[_REMOVED_ARG]`), or of one over an
    /// erased type, runs its member only when that member removed every
    /// erased parameter, as the generator that copies or moves it read the
    /// member's kept parameters alone (`mir::StructReads::member_reads`);
    /// a member keeping one is demanded by no generator that erased it.
    fn enqueue_lifecycle_members(
        &mut self,
        owner: &str,
        name: &str,
        function: &MirFunction,
    ) -> Result<(), MonoError> {
        let structs = |name: &str| {
            self.output_struct_positions
                .get(name)
                .map(|&position| &self.output_structs[position])
        };
        let fields = |name: &str| structs(name).map(|declaration| declaration.fields.as_slice());
        let destroyed = destroyed_structs(function, &fields);
        let relocated = relocated_structs(function, &structs);
        let types = if destroyed.symbolic || relocated.symbolic {
            let mut types =
                function_types(function, self.instance_signature(name)).collect::<Vec<_>>();
            push_instruction_types(&function.body, &mut types);
            types
        } else {
            Vec::new()
        };
        self.enqueue_lifecycle_demands(owner, destroyed, relocated, types)
    }

    /// Enqueue the members [`Self::enqueue_lifecycle_members`] demands of
    /// what an instance of `owner` tears down (`destroyed`) and copies and
    /// moves (`relocated`) without naming a member; `types`, the types the
    /// instance holds, name the structs a symbolic teardown, copy, or move
    /// demands every member of.
    pub(super) fn enqueue_lifecycle_demands(
        &mut self,
        owner: &str,
        destroyed: Destroyed,
        relocated: Relocated,
        mut types: Vec<Ty>,
    ) -> Result<(), MonoError> {
        let mut named = Vec::new();
        if destroyed.symbolic || relocated.symbolic {
            while let Some(ty) = types.pop() {
                collect_nested_types(&ty, &mut types);
                if ty.kind().is_non_simd_struct() {
                    named.push(ty);
                }
            }
        }
        let demands = [
            ("__deinit__", destroyed.structs, destroyed.symbolic),
            ("__copyinit__", relocated.copied, relocated.symbolic),
            ("__moveinit__", relocated.moved, relocated.symbolic),
        ];
        for (method, mut structs, symbolic) in demands {
            if symbolic {
                structs.extend(named.iter().cloned());
            }
            let mut seen = HashSet::new();
            for ty in structs {
                if !seen.insert(ty.clone()) {
                    continue;
                }
                let Some((name, _)) = ty.kind().as_non_simd_struct() else {
                    continue;
                };
                let template_name = name.split("$mono").next().unwrap_or(name).to_string();
                let Some(bindings) = self.struct_bindings(owner, &ty)? else {
                    continue;
                };
                if method != "__deinit__"
                    && self.keeps_an_erased_parameter(&template_name, &ty, &bindings, method)
                {
                    continue;
                }
                self.enqueue_struct_members(&template_name, &bindings, method)?;
            }
        }
        Ok(())
    }

    /// The declaration of the template the instance `instance` is of, or of
    /// `instance` itself where it is a template's own name.
    pub(super) fn template_declaration(
        &self,
        instance: &str,
    ) -> Option<&'a MirFunctionDeclaration> {
        self.declarations.get(self.instance_template(instance))
    }

    /// The template the instance `instance` is of, or `instance` itself
    /// where it is a template's own name.
    pub(in crate::native) fn instance_template<'n>(&'n self, instance: &'n str) -> &'n str {
        self.instance_names
            .get(instance)
            .map(|&index| self.instances[index].0.template.as_str())
            .or_else(|| mojito_symbol::symbol::specialization_template(instance))
            .unwrap_or(instance)
    }

    /// Name, at each drop of `function`, the `__deinit__` instance of the
    /// dropped value's type, and at each copy or move the `__copyinit__` or
    /// `__moveinit__` instance of the copied or moved value's type, as
    /// upstream's elaborator specializes the call its destructor and
    /// copy/move insertion left at each site: the instance [`Self::enqueue`]
    /// makes, which the struct's concrete member table records. A site
    /// whose type was symbolic in the template gets its instance's member
    /// here too.
    fn name_lifecycle_calls(
        &mut self,
        owner: &str,
        function: &mut MirFunction,
    ) -> Result<(), MonoError> {
        let mut named: HashMap<(Ty, &'static str), Option<SymbolRef>> = HashMap::new();
        for_each_lifecycle_site_mut(
            &mut function.body,
            &function.var_tys,
            &function.reg_types,
            &mut |ty, member, symbol| {
                let key = (ty.clone(), member);
                if !named.contains_key(&key) {
                    let instance = self.lifecycle_instance(owner, ty, member)?;
                    named.insert(key.clone(), instance.map(SymbolRef::new));
                }
                symbol.clone_from(&named[&key]);
                Ok(())
            },
        )
    }

    /// Lower each consuming pointer load of the instance `function`
    /// ([`mojito_mir::mir::lower_pointer_consumes`]), every destructor it
    /// names available in the instance.
    fn lower_instance_consumes(&self, function: &mut MirFunction) {
        self.with_instance_consume_judge(|judge| {
            mojito_mir::mir::lower_pointer_consumes(function, judge);
        });
    }

    /// Run `f` with the judge an instance's consuming loads lower by
    /// ([`Self::lower_instance_consumes`]).
    pub(super) fn with_instance_consume_judge<R>(
        &self,
        f: impl FnOnce(&mojito_mir::mir::ConsumeJudge<'_>) -> R,
    ) -> R {
        f(&mojito_mir::mir::ConsumeJudge {
            register_passable: &|ty| self.source.declarations.register_passable(ty),
            // A struct element names its `__deinit__` by now when it has
            // one.
            runs_no_code: &|ty| {
                ty.kind().as_non_simd_struct().is_some()
                    || self.source.declarations.drop_runs_no_code(ty)
            },
            instance: true,
            lowered: self.lowered_body,
        })
    }

    /// Whether copying a value of the instance type `ty` runs no code: as
    /// the source declarations answer
    /// ([`mojito_mir::mir::MirDeclarations::copy_runs_no_code`]), or, for a
    /// struct instance, as its laid-out declaration's `IsTriviallyCopyable`
    /// row holds.
    pub(super) fn instance_copy_runs_no_code(&self, ty: &Ty) -> bool {
        self.source.declarations.copy_runs_no_code(ty)
            || ty
                .kind()
                .as_non_simd_struct()
                .and_then(|(name, _)| self.output_struct_positions.get(name.as_str()))
                .is_some_and(|&position| {
                    self.output_structs[position]
                        .conformances
                        .iter()
                        .any(|row| {
                            row.trait_name == "IsTriviallyCopyable"
                                && row.conditions == [GenericConstraint::Bool(true)]
                        })
                })
    }

    /// Write every drop of `function`, an instance of `owner`, that names no
    /// destructor as the named drops of its parts
    /// ([`mojito_mir::mir::expand_by_type_drops`]), demanding each part's
    /// destructor instance.
    fn expand_by_type_drops(
        &mut self,
        owner: &str,
        function: &mut MirFunction,
    ) -> Result<(), MonoError> {
        let mut parts = InstanceDropParts {
            specializer: self,
            owner,
            destructors: HashMap::new(),
            error: None,
        };
        mojito_mir::mir::expand_by_type_drops(function, &mut parts);
        parts.error.map_or(Ok(()), Err)
    }

    /// The ops destroying each of `sites` by its parts in an instance of
    /// `owner`, as [`Self::expand_by_type_drops`] then the second
    /// [`Self::lower_instance_consumes`] write them, one fragment per site:
    /// every site's expansion first, then every fragment's destroys
    /// lowered, the registers counting from `first_register` across them.
    /// `None` for a site one of whose parts names nothing.
    #[cfg(feature = "dialect")]
    pub(super) fn expand_storage_destroys(
        &mut self,
        owner: &str,
        sites: &[super::seam::StorageDestroy],
        first_register: u32,
    ) -> Result<Vec<Option<Box<MirFunction>>>, MonoError> {
        let mut parts = InstanceDropParts {
            specializer: self,
            owner,
            destructors: HashMap::new(),
            error: None,
        };
        let mut next = first_register;
        let mut fragments: Vec<Option<Box<MirFunction>>> = Vec::with_capacity(sites.len());
        for site in sites {
            let (pointer, pointer_ty) = &site.pointer;
            let mut fragment = MirFunction {
                n_regs: next,
                reg_types: HashMap::from([(pointer.0, pointer_ty.clone())]),
                ..MirFunction::default()
            };
            let expansion = mojito_mir::mir::destroy_storage_by_parts(
                &mut fragment,
                *pointer,
                &site.element,
                &mut parts,
            );
            next = fragment.n_regs;
            fragments.push(expansion.map(|instrs| {
                fragment.body.instrs = mojito_mir::mir::unlocated(instrs);
                Box::new(fragment)
            }));
        }
        if let Some(error) = parts.error {
            return Err(error);
        }
        for fragment in fragments.iter_mut().flatten() {
            fragment.n_regs = next;
            self.lower_instance_consumes(fragment);
            next = fragment.n_regs;
        }
        Ok(fragments)
    }

    /// Write every copy of `Variant` storage in `function`, an instance of
    /// `owner`, that names no constructor and runs code as the switch over
    /// its alternatives' named payload copies
    /// ([`mojito_mir::mir::expand_by_type_copies`]), demanding each
    /// alternative's copy constructor instance.
    fn expand_by_type_copies(
        &mut self,
        owner: &str,
        function: &mut MirFunction,
    ) -> Result<(), MonoError> {
        let mut parts = InstanceCopyParts {
            specializer: self,
            owner,
            error: None,
        };
        mojito_mir::mir::expand_by_type_copies(function, &mut parts);
        parts.error.map_or(Ok(()), Err)
    }

    /// The fragments [`Specializer::copy_storage_by_parts`] gives for
    /// `sites` of an instance of `owner`, by [`Self::expand_by_type_copies`]'
    /// per-site step.
    #[cfg(feature = "dialect")]
    pub(super) fn expand_storage_copies(
        &mut self,
        owner: &str,
        sites: &[super::seam::StorageCopy],
        first_register: u32,
    ) -> Result<Vec<Option<Box<MirFunction>>>, MonoError> {
        let mut parts = InstanceCopyParts {
            specializer: self,
            owner,
            error: None,
        };
        let mut next = first_register;
        let mut fragments = Vec::with_capacity(sites.len());
        for site in sites {
            let (source, ty) = &site.source;
            let mut fragment = MirFunction {
                n_regs: next,
                reg_types: HashMap::from([(source.0, ty.clone()), (site.dest.0, ty.clone())]),
                ..MirFunction::default()
            };
            let expansion = mojito_mir::mir::copy_storage_by_parts(
                &mut fragment,
                site.dest,
                *source,
                ty,
                &mut parts,
            );
            next = fragment.n_regs;
            fragments.push(expansion.map(|instrs| {
                fragment.body.instrs = mojito_mir::mir::unlocated(instrs);
                Box::new(fragment)
            }));
        }
        parts.error.map_or(Ok(fragments), Err)
    }

    /// The one `member` instance of the struct instance `ty`, `None` when it
    /// has none, or when it is a copy or move constructor keeping a
    /// parameter `ty` erased, which no generator copying or moving it
    /// demands ([`Self::enqueue_lifecycle_members`]).
    pub(super) fn lifecycle_instance(
        &mut self,
        owner: &str,
        ty: &Ty,
        member: &str,
    ) -> Result<Option<String>, MonoError> {
        let Some((name, _)) = ty.kind().as_non_simd_struct() else {
            return Ok(None);
        };
        let Some(bindings) = self.struct_bindings(owner, ty)? else {
            return Ok(None);
        };
        let template = nominal_template(name);
        if member != "__deinit__" && self.keeps_an_erased_parameter(template, ty, &bindings, member)
        {
            return Ok(None);
        }
        let instances = self.enqueue_struct_overloads(template, &bindings, member, &|_, _| true)?;
        Ok(match instances.as_slice() {
            [(_, instance)] => Some(instance.clone()),
            _ => None,
        })
    }

    /// Whether an overload of `{template_name}.{method}` keeps a parameter
    /// of its struct that the instance `ty`, bound by `bindings`, erased or
    /// binds to a type erasing an argument.
    fn keeps_an_erased_parameter(
        &self,
        template_name: &str,
        ty: &Ty,
        bindings: &Bindings,
        method: &str,
    ) -> bool {
        let Some(template) = self.structs.get(template_name) else {
            return false;
        };
        let arguments = match ty.kind() {
            struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => {
                arguments.as_slice()
            }
            _ => &[],
        };
        let erased: Vec<&mojito_types::param_expr::ParamId> =
            ParamDecl::aligned_pairs(&template.param_decls, arguments)
                .filter(|(decl, argument)| {
                    !decl.is_origin()
                        && (bindings
                            .removed
                            .iter()
                            .any(|binder| binder.id == *decl.id())
                            || matches!(argument, TyArg::Ty(argument)
                                if mojito_types::types::erases_an_argument(argument)))
                })
                .map(|(decl, _)| decl.id())
                .collect();
        !erased.is_empty()
            && self
                .functions
                .family(&format!("{template_name}.{method}"))
                .iter()
                .any(|candidate| {
                    let removed = self.removed_params(candidate, false);
                    erased.iter().any(|id| !removed.contains(id))
                })
    }

    /// The bindings of the struct instance `ty`, `None` when it names no
    /// struct template or applies too few of its parameters.
    fn struct_bindings(&self, owner: &str, ty: &Ty) -> Result<Option<Bindings>, MonoError> {
        let Some((name, arguments)) = ty.kind().as_non_simd_struct() else {
            return Ok(None);
        };
        let template_name = name.split("$mono").next().unwrap_or(name);
        let Some(template) = self.structs.get(template_name) else {
            return Ok(None);
        };
        // An instance applied element by element binds its lone pack to
        // every argument, of which the empty tuple has none.
        let elementwise =
            name != template_name && ParamDecl::sole_type_pack(&template.argument_view()).is_some();
        if arguments.len() < template.argument_view().len() && !elementwise {
            return Ok(None);
        }
        let mut bindings = self.base_bindings();
        bind_mutability_args(&template.param_decls, arguments, &mut bindings);
        bind_ty_args(
            &template.argument_view(),
            &template.view_arguments(arguments),
            &mut bindings,
        )
        .map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing struct `{template_name}`: {e}"),
            )
        })?;
        if name != template_name {
            bindings.self_instance = Some((
                template_name.to_string(),
                TyKind::Struct(name.clone(), arguments.clone()).into(),
            ));
        }
        Ok(Some(bindings))
    }

    /// Enqueue the members `{template_name}.{method}` the struct instance
    /// `bindings` binds has: each overload its arguments determine and its
    /// `where` clause does not disprove.
    fn enqueue_struct_members(
        &mut self,
        template_name: &str,
        bindings: &Bindings,
        method: &str,
    ) -> Result<(), MonoError> {
        self.enqueue_struct_overloads(template_name, bindings, method, &|_, _| true)
            .map(drop)
    }

    /// Enqueue the overloads `{template_name}.{method}` of the struct
    /// instance `bindings` binds that `select` accepts, as
    /// [`Self::enqueue_struct_members`] does, and return each overload
    /// with the instance it names.
    fn enqueue_struct_overloads(
        &mut self,
        template_name: &str,
        bindings: &Bindings,
        method: &str,
        select: &dyn Fn(&str, &MirFunctionDeclaration) -> bool,
    ) -> Result<Vec<(String, String)>, MonoError> {
        let mut enqueued = Vec::new();
        let Some(template) = self.structs.get(template_name) else {
            return Ok(enqueued);
        };
        let base = format!("{template_name}.{method}");
        for candidate in self.functions.family(&base) {
            let Some(function_decl) = self.declarations.get(candidate.as_str()) else {
                continue;
            };
            if !select(&candidate, function_decl) {
                continue;
            }
            // An unspecialized variadic overload cannot materialize
            // without a call-site arity; those sites enqueue it.
            if arity_keyed_variadic(function_decl) {
                continue;
            }
            let covered = if bindings.self_instance.is_some() {
                owner_covered_prefix(&template.argument_view(), &function_decl.argument_view())
            } else {
                0
            };
            let Ok(method_arguments) = self.own_arguments(
                &function_decl.argument_view(),
                bindings,
                &candidate,
                covered,
            ) else {
                continue;
            };
            // A member whose `where` clause the instance disproves
            // is not part of it. A constructor whose clause stays
            // undecided waits for the call site that reaches it;
            // lowering composes the copy/move/deinit names itself,
            // so those join the instance unless disproven.
            match self.availability(function_decl, bindings) {
                Availability::Proven => {}
                Availability::Undecided if method != "__init__" => {}
                Availability::Disproven(_) | Availability::Undecided => continue,
            }
            let instance = self.enqueue(&candidate, bindings.clone(), method_arguments)?;
            enqueued.push((candidate, instance));
        }
        Ok(enqueued)
    }

    /// The captured places a direct call to the lifted body `target` passes
    /// ahead of its source arguments, each paired with a fresh register
    /// holding its address, as upstream's `lit.call` takes a `!lit.ref` of
    /// each captured place the lifted body's leading reference parameter
    /// binds.
    fn capture_arguments(
        &self,
        owner: &str,
        function: &mut MirFunction,
        target: &str,
    ) -> Result<Vec<(Reg, MirPlace)>, MonoError> {
        let captures = self
            .closure_captures
            .get(target)
            .map_or(&[][..], Vec::as_slice);
        if captures.is_empty() {
            return Err(self.error(
                Some(owner),
                format!("retained callable `{target}` has no captured environment"),
            ));
        }
        captures
            .iter()
            .map(|capture| {
                let ty = mojito_mir::mir::mir_place_handle_ty(
                    &capture.place,
                    function.binds_reference(capture.place.root),
                    Some(mojito_types::origin::Mutability::Mutable),
                )
                .ok_or_else(|| {
                    self.error(
                        Some(owner),
                        format!("capture of retained callable `{target}` is untyped"),
                    )
                })?;
                let reg = Reg(function.n_regs);
                function.n_regs += 1;
                function.reg_types.insert(reg.0, ty);
                Ok((reg, capture.place.clone()))
            })
            .collect()
    }

    /// Answer every application nested in the type a `conforms_to` query
    /// of `value` asks about (`conforms_to(H[_current_target()], P)`), so
    /// the instance decides it.
    pub(super) fn answer_conformance_subjects(
        &mut self,
        template: &str,
        value: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let mut subjects = Vec::new();
        value.visit(&mut |node| {
            if let ParamKind::Conforms { subject, .. } = node.kind() {
                subjects.push(subject.clone());
            }
        });
        if subjects.is_empty() {
            return Ok(());
        }
        self.answer_type_argument_applications(template, &subjects, bindings)
    }

    /// Answer every application nested in a type argument (`bitcast[uint,
    /// 1]` with `uint` an application) before the instance it is passed to
    /// is keyed, innermost first, keeping the caller's pending entries.
    fn answer_type_argument_applications(
        &mut self,
        template: &str,
        args: &[ParamExpr],
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let record = |args: &[ParamExpr]| {
            for arg in args {
                if let ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) =
                    arg.kind()
                {
                    substitute_ty(ty, bindings).ok();
                }
            }
        };
        let outer = std::mem::take(&mut *self.applications.pending.borrow_mut());
        record(args);
        let answered = loop {
            match self.answer_pending(template, bindings) {
                Ok(true) => record(args),
                done => break done,
            }
        };
        self.applications.pending.borrow_mut().extend(outer);
        answered.map(|_| ())
    }

    #[allow(
        clippy::unused_self,
        reason = "TODO: make an associated function or use the receiver"
    )]
    pub(super) fn error(&self, function: Option<&str>, construct: impl Into<String>) -> MonoError {
        MonoError {
            kind: MonoErrorKind::Unsupported,
            function: function.map(str::to_string),
            construct: construct.into(),
        }
    }
}

/// `program`, the elaborated output, admitted as concrete MIR, or the
/// verifier's findings as the elaboration's failure.
pub(super) fn verified_output(program: MirProgram) -> Result<ConcreteMir, MonoError> {
    ConcreteMir::verified(program).map_err(|findings| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!(
            "specialized MIR that does not verify: {}",
            findings.join("; ")
        ),
    })
}

/// Why the closed atomic `instruction` fails its instance: an ordering
/// that is no closed ordering, or one its op refuses
/// ([`mojito_types::mlir::AtomicOp::ordering_error`]), as the pin's
/// verifier rejects the reached op; `None` for any other instruction.
pub(super) fn atomic_failure(instruction: &MirInstr) -> Option<String> {
    use mojito_types::mlir::AtomicOrdering;
    let MirInstr::Atomic {
        op,
        ordering,
        failure_ordering,
        syncscope,
        ..
    } = instruction
    else {
        return None;
    };
    let closed = |constant: &Const| match constant {
        Const::Value(CtValue::MlirAttr(attribute)) => AtomicOrdering::parse(attribute),
        _ => None,
    };
    let failure = failure_ordering.as_ref().map(closed);
    match (closed(ordering), failure) {
        (None, _) | (_, Some(None)) => Some(format!(
            "Invalid attribute `ordering` in property conversion: {ordering:?}"
        )),
        (Some(success), failure) => {
            op.ordering_error(success, failure.flatten(), syncscope.is_some())
        }
    }
}

/// The constraint a proposition node of a parameter value states, which
/// the oracle deciding a `where` clause answers: a pack query, or an
/// `IsTrivially*` over a type. `None` for any other node, or an operand
/// no constraint operand spells.
pub(super) fn proposition_constraint(value: &ParamExpr) -> Option<GenericConstraint> {
    match value.kind() {
        ParamKind::PackQuery { pack, query } => {
            let operand = pack_operand(pack);
            Some(match query {
                PackQuery::Conforms(trait_name) => GenericConstraint::conforms(
                    ConstraintOperand::Values(Box::new(operand)),
                    trait_name,
                ),
                PackQuery::Predicate { predicate, all } => GenericConstraint::PackPredicate {
                    operand,
                    predicate: predicate.clone(),
                    all: *all,
                },
                PackQuery::Contains(element) => GenericConstraint::PackContains {
                    operand,
                    element: type_operand(element)?,
                },
                PackQuery::Length | PackQuery::IndexOf(_) => return None,
            })
        }
        ParamKind::Trivial { lifecycle, subject } => Some(GenericConstraint::Trivial(
            *lifecycle,
            match subject.kind() {
                ParamKind::DeclRef(binder) => ConstraintOperand::Param(binder.clone()),
                _ => type_operand(subject)?,
            },
        )),
        _ => None,
    }
}

/// Every register a compile-time argument slot in `block` holds, their
/// regions included.
pub(super) fn parameter_argument_regs(block: &mut MirBlock) -> HashSet<u32> {
    let mut regs = HashSet::new();
    for instruction in &mut block.instrs {
        regs.extend(
            mojito_mir::mir::instruction_param_args_mut(instruction)
                .into_iter()
                .filter_map(|argument| argument.value.map(|reg| reg.0)),
        );
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            regs.extend(parameter_argument_regs(region));
        }
    }
    regs
}

/// Erase the constant each of `arguments` was read into once no
/// instruction reads it: the call it fed takes its compile-time argument
/// as an attribute, as upstream's call carries a parameter, so the instance
/// holds no register for it.
pub(super) fn erase_dropped_argument_reads(function: &mut MirFunction, arguments: &HashSet<u32>) {
    if arguments.is_empty() {
        return;
    }
    let mut reads = vec![0; function.n_regs as usize];
    mojito_mir::mir::count_register_reads(&mut function.body, &mut reads);
    let dead: HashSet<u32> = arguments
        .iter()
        .copied()
        .filter(|reg| reads.get(*reg as usize) == Some(&0))
        .collect();
    let mut erased = HashSet::new();
    erase_constants(&mut function.body, &dead, &mut erased);
    for reg in erased {
        function.reg_types.remove(&reg);
        function.spans.0.remove(&reg);
    }
}

/// The comparison operator whose dunder `method` is.
pub(super) fn comparison_of_dunder(method: &str) -> Option<mojito_ast::ast::InfixOp> {
    use mojito_ast::ast::InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    [Eq, Ne, Lt, Le, Gt, Ge]
        .into_iter()
        .find(|op| op.dunder() == Some(method))
}

/// Whether `declaration` collects a variadic parameter whose element count a
/// call site keys (`var *values: T`), rather than a runtime pack or a tuple.
fn arity_keyed_variadic(declaration: &MirFunctionDeclaration) -> bool {
    matches!(&declaration.variadic, Some(element)
        if !matches!(element.kind(), TyKind::RuntimePack(_) | TyKind::Tuple(_)))
}

/// Drops the compile-time argument slots `instruction` still carries: a
/// concrete call has no parameter list, its compile-time arguments being
/// attributes its instantiated arguments carry. A slot that still holds a
/// run-time register stays, with every other slot of its call, for the
/// concrete verifier to report.
fn drop_parameter_slots(instruction: &mut MirInstr) {
    let slots = match instruction {
        MirInstr::Call { param_arg_regs, .. }
        | MirInstr::MethodCall { param_arg_regs, .. }
        | MirInstr::CallParam { param_arg_regs, .. }
        | MirInstr::CallIndirect { param_arg_regs, .. } => param_arg_regs,
        MirInstr::Index {
            call: Some(call), ..
        }
        | MirInstr::MultiIndex {
            call: Some(call), ..
        }
        | MirInstr::MultiSet { call, .. } => &mut call.param_arg_regs,
        _ => return,
    };
    if slots.iter().all(|slot| slot.value.is_none()) {
        slots.clear();
    }
}

/// Erase the definition of each generic callable value no instruction
/// reads once its calls have folded to their callee's direct call, and
/// each slot or stack allocation that held one and is no longer read: a
/// generic function has
/// no run-time value, and upstream's `kgen.call` names such a callee as an
/// attribute, its symbol or the `#kgen.param.decl.ref` of the binder
/// holding it, so the instance holds no register or slot for one. A
/// generic callable register or slot still read is left for the concrete
/// check to reject.
fn erase_folded_generic_callees(function: &mut MirFunction) {
    loop {
        let generic: HashSet<u32> = function
            .reg_types
            .iter()
            .filter(|(_, ty)| matches!(ty.kind(), TyKind::GenericFunc(_)))
            .map(|(reg, _)| *reg)
            .collect();
        let mut reads = vec![0; function.n_regs as usize];
        mojito_mir::mir::count_register_reads(&mut function.body, &mut reads);
        let dead: HashSet<u32> = generic
            .into_iter()
            .filter(|reg| reads.get(*reg as usize) == Some(&0))
            .collect();
        let mut erased = HashSet::new();
        erase_callee_definitions(&mut function.body, &dead, &mut erased);
        for reg in &erased {
            function.reg_types.remove(reg);
            function.spans.0.remove(reg);
        }
        let slots = erase_unread_generic_slots(function);
        let allocations = erase_unread_generic_allocations(function);
        if erased.is_empty() && !slots && !allocations {
            return;
        }
    }
}

/// Retire each local generic callable slot of `function` whose every
/// mention stores, declares, or ends it, those mentions with it; whether
/// one was.
fn erase_unread_generic_slots(function: &mut MirFunction) -> bool {
    let generic: HashSet<VarId> = function
        .var_tys
        .iter()
        .filter(|(var, ty)| {
            **var as usize >= function.n_params && matches!(ty.kind(), TyKind::GenericFunc(_))
        })
        .map(|(var, _)| *var)
        .collect();
    if generic.is_empty() {
        return false;
    }
    let mut read = HashSet::new();
    generic_slot_reads(&function.body, &generic, &mut read);
    let unread: BTreeSet<VarId> = generic.difference(&read).copied().collect();
    if unread.is_empty() {
        return false;
    }
    erase_slot_mentions(&mut function.body, &unread);
    retire_slots(function, &unread);
    true
}

/// Retire each stack allocation of `function` holding a generic callable
/// that nothing reads but the stores into it, those stores with it;
/// whether one was. An unread address of one that `mem-2-reg` left as an
/// `uninitmem` constant, a region result's value on a path that never
/// stored it, goes too.
fn erase_unread_generic_allocations(function: &mut MirFunction) -> bool {
    let generic: HashSet<u32> = function
        .reg_types
        .iter()
        .filter(|(_, ty)| {
            ty.kind()
                .kgen_pointee()
                .is_some_and(|element| matches!(element.kind(), TyKind::GenericFunc(_)))
        })
        .map(|(reg, _)| *reg)
        .collect();
    if generic.is_empty() {
        return false;
    }
    let mut reads = vec![0; function.n_regs as usize];
    mojito_mir::mir::count_register_reads(&mut function.body, &mut reads);
    // A store into one or a lifetime marker of it reads nothing of it.
    let mut stores = HashMap::new();
    for instruction in mojito_mir::mir::nested_instructions(&function.body) {
        let written = match instruction {
            MirInstr::PopStore { pointer, .. } => std::slice::from_ref(pointer),
            _ => mojito_mir::mir::lifetime_marker_values(instruction).unwrap_or(&[]),
        };
        for pointer in written
            .iter()
            .filter(|pointer| generic.contains(&pointer.0))
        {
            *stores.entry(pointer.0).or_insert(0) += 1;
        }
    }
    let unread: HashSet<u32> = generic
        .into_iter()
        .filter(|reg| reads.get(*reg as usize) == Some(stores.get(reg).unwrap_or(&0)))
        .collect();
    if unread.is_empty() {
        return false;
    }
    erase_allocation_mentions(&mut function.body, &unread);
    for reg in &unread {
        function.reg_types.remove(reg);
        function.spans.0.remove(reg);
    }
    true
}

/// Remove each definition of one of `allocations` in `block`, each store
/// into one, and each lifetime marker's mention of one, its regions
/// included.
fn erase_allocation_mentions(block: &mut MirBlock, allocations: &HashSet<u32>) {
    mojito_mir::mir::erase_lifetime_markers(block, &|value| allocations.contains(&value.0));
    block.instrs.retain(|instruction| match &**instruction {
        MirInstr::StackAllocation { dest, .. }
        | MirInstr::Const {
            dest,
            k: Const::UninitMem,
        } => !allocations.contains(&dest.0),
        MirInstr::PopStore { pointer, .. } => !allocations.contains(&pointer.0),
        _ => true,
    });
    for instruction in &mut block.instrs {
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            erase_allocation_mentions(region, allocations);
        }
    }
}

/// Record in `read` each of `generic` an instruction of `block`, its
/// regions included, mentions other than to store, declare, or end it.
fn generic_slot_reads(block: &MirBlock, generic: &HashSet<VarId>, read: &mut HashSet<VarId>) {
    for instruction in &block.instrs {
        for region in mojito_mir::mir::instruction_regions(instruction) {
            generic_slot_reads(region, generic, read);
        }
        if !is_slot_bookkeeping(instruction) {
            read.extend(
                mojito_mir::mir::instruction_slots(instruction)
                    .into_iter()
                    .filter(|var| generic.contains(var)),
            );
        }
    }
}

/// Remove each store, declaration, or end of one of `slots` in `block`,
/// its regions included.
fn erase_slot_mentions(block: &mut MirBlock, slots: &BTreeSet<VarId>) {
    block.instrs.retain(|instruction| {
        !is_slot_bookkeeping(instruction)
            || !mojito_mir::mir::instruction_slots(instruction)
                .iter()
                .any(|var| slots.contains(var))
    });
    for instruction in &mut block.instrs {
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            erase_slot_mentions(region, slots);
        }
    }
}

/// Whether `instruction` stores, declares, or ends a slot without reading it.
const fn is_slot_bookkeeping(instruction: &MirInstr) -> bool {
    matches!(
        instruction,
        MirInstr::DefVar { .. }
            | MirInstr::DeclareVar { .. }
            | MirInstr::DropVar { .. }
            | MirInstr::ConsumeVar { .. }
    )
}

/// Drop the types of `operands`, the registers a call passed for a
/// removed argument whose definitions the instance erased
/// ([`mojito_mir::mir::with_removed_argument_forwards_erased`]), once no
/// instruction reads them: the call dropped them, as upstream's rewritten
/// call passes none, so the instance holds no register for one.
fn shed_dropped_operand_types(function: &mut MirFunction, operands: &[Reg]) {
    let mut reads = vec![0; function.n_regs as usize];
    mojito_mir::mir::count_register_reads(&mut function.body, &mut reads);
    for reg in operands {
        if reads.get(reg.0 as usize) == Some(&0) {
            function.reg_types.remove(&reg.0);
            function.spans.0.remove(&reg.0);
        }
    }
}

/// Remove each `Const` in `blocks`, their regions included, that defines
/// one of `dead`, recording its register in `erased`.
fn erase_constants(block: &mut MirBlock, dead: &HashSet<u32>, erased: &mut HashSet<u32>) {
    block.instrs.retain(|instruction| match &**instruction {
        MirInstr::Const { dest, .. } if dead.contains(&dest.0) => {
            erased.insert(dest.0);
            false
        }
        _ => true,
    });
    for instruction in &mut block.instrs {
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            erase_constants(region, dead, erased);
        }
    }
}

/// Remove each definition in `blocks`, their regions included, of one of
/// `dead`, a generic callee's constant, its capture-free closure, or a read
/// of the whole slot or allocation holding it, recording its register in `erased`.
fn erase_callee_definitions(block: &mut MirBlock, dead: &HashSet<u32>, erased: &mut HashSet<u32>) {
    block.instrs.retain(|instruction| match &**instruction {
        MirInstr::Const { dest, .. }
        | MirInstr::UseVar { dest, .. }
        | MirInstr::PopLoad { dest, .. }
            if dead.contains(&dest.0) =>
        {
            erased.insert(dest.0);
            false
        }
        MirInstr::LoadPlace { dest, place }
            if place.proj.is_empty() && place.through.is_none() && dead.contains(&dest.0) =>
        {
            erased.insert(dest.0);
            false
        }
        MirInstr::MakeClosure { dest, captures, .. }
            if captures.is_empty() && dead.contains(&dest.0) =>
        {
            erased.insert(dest.0);
            false
        }
        _ => true,
    });
    for instruction in &mut block.instrs {
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            erase_callee_definitions(region, dead, erased);
        }
    }
}

/// The first callee that reads the program's input (the library `input`)
/// `entry` reaches in `program`, through every edge by which one function
/// names another; `template_of` names the template an instance closes. A
/// compile-time `print` runs, its output the elaboration's
/// ([`SpecializedProgram::compile_time_output`]), as upstream's interpreter
/// prints while it elaborates; nothing feeds a compile-time read.
fn effectful_callee(
    program: &MirProgram,
    entry: &str,
    template_of: impl Fn(&str) -> String,
) -> Option<String> {
    let mut pending = vec![entry.to_string()];
    let mut seen = HashSet::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some((_, function)) = program.functions.iter().find(|(known, _)| *known == name) else {
            continue;
        };
        let mut referenced = Vec::new();
        collect_referenced_functions(&function.body.instrs, &mut referenced);
        for callee in referenced {
            let template = template_of(&callee);
            if template == mojito_ast::lang_items::LangItem::Input.linked() {
                return Some(mojito_ast::lang_items::LangItem::Input.name().to_string());
            }
            pending.push(callee);
        }
    }
    None
}

/// The functions `instructions` name: a call's callee, a method call's or a
/// subscript's resolved target, a callable struct's `__call__`, a closure's
/// lifted body, and those of the regions they hold.
fn collect_referenced_functions(instructions: &[MirOp], referenced: &mut Vec<String>) {
    for instruction in instructions {
        match &**instruction {
            MirInstr::Call { func, .. } => referenced.push(func.0.to_string()),
            MirInstr::MethodCall { resolved, .. } | MirInstr::CallIndirect { resolved, .. } => {
                referenced.extend(resolved.iter().map(SymbolRef::to_string));
            }
            MirInstr::MakeClosure { function, .. } => referenced.push(function.to_string()),
            MirInstr::Index { call, .. } | MirInstr::MultiIndex { call, .. } => {
                referenced.extend(call.iter().map(|call| call.target.to_string()));
            }
            MirInstr::MultiSet { call, .. } => referenced.push(call.target.to_string()),
            instruction => {
                for block in mojito_mir::mir::instruction_regions(instruction) {
                    collect_referenced_functions(&block.instrs, referenced);
                }
            }
        }
    }
}

/// Every expression operand of a constraint, in reading order.
/// A pack query's pack as a constraint operand: its binder, the list a
/// substitution bound it to, or an expression computing the list.
fn pack_operand(pack: &ParamExpr) -> ConstraintOperand {
    match pack.kind() {
        ParamKind::DeclRef(binder) => ConstraintOperand::Param(binder.clone()),
        ParamKind::Constant(value) => ConstraintOperand::Value(value.clone()),
        _ => ConstraintOperand::Expr(pack.clone()),
    }
}

/// A type-valued parameter expression as a constraint's type operand.
fn type_operand(value: &ParamExpr) -> Option<ConstraintOperand> {
    match value.kind() {
        ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) => {
            Some(ConstraintOperand::Type(ty.clone()))
        }
        _ => None,
    }
}

fn constraint_expressions(constraint: &GenericConstraint) -> Vec<ParamExpr> {
    let expressions = std::cell::RefCell::new(Vec::new());
    let Ok(_) = constraint.try_map::<std::convert::Infallible>(&|operand| {
        if let ConstraintOperand::Expr(expr) = operand {
            expressions.borrow_mut().push(expr.clone());
        }
        Ok(operand.clone())
    });
    expressions.into_inner()
}

/// The pass statistics of a finished elaboration: every instance minted under
/// a name other than its template's is a generator instance.
fn elaboration_counts(
    instances: &[(InstanceKey, String)],
    templates: &bodies::Bodies<'_>,
    program: &MirProgram,
) -> ElaborationCounts {
    let output: HashSet<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let mut generators: BTreeMap<&str, GeneratorCount> = BTreeMap::new();
    for (key, name) in instances {
        if *name == key.template || !output.contains(name.as_str()) {
            continue;
        }
        let row = generators.entry(key.template.as_str()).or_insert_with(|| {
            let template = templates.get(&key.template);
            GeneratorCount {
                template: key.template.clone(),
                template_instructions: template.map_or(0, MirFunction::instruction_count),
                template_blocks: template.map_or(0, MirFunction::block_count),
                ..GeneratorCount::default()
            }
        });
        row.instances += 1;
        row.instance_names.push(name.clone());
    }
    let mut counts = ElaborationCounts {
        generators: generators.into_values().collect(),
        concrete_instructions: 0,
        concrete_blocks: 0,
    };
    counts.recount(program);
    counts
}

/// What [`for_each_lifecycle_site_mut`] calls on each site: its value's
/// type, the lifecycle member it runs, and its symbol operand.
type LifecycleNamer<'n> =
    dyn FnMut(&Ty, &'static str, &mut Option<SymbolRef>) -> Result<(), MonoError> + 'n;

/// Call `name` on each `drop.var`, `drop.place`, `drop.reg`, cleanup-list drop,
/// storage destroy, variant payload move, owned closure capture
/// (its constructor and its destructor), copying or moving `var.use`,
/// `value.copy`, and `value.move` of `blocks`, regions included, with the value's type, the
/// member the site runs, and its `destructor` or `constructor`.
fn for_each_lifecycle_site_mut(
    block: &mut MirBlock,
    var_tys: &HashMap<mojito_hir::hir::VarId, Ty>,
    reg_types: &HashMap<u32, Ty>,
    name: &mut LifecycleNamer<'_>,
) -> Result<(), MonoError> {
    for instruction in &mut block.instrs {
        let site = match &mut **instruction {
            MirInstr::DropVar { var, destructor } => {
                var_tys.get(var).map(|ty| (ty, "__deinit__", destructor))
            }
            MirInstr::DropPlace { place, destructor } => {
                place.ty.as_ref().map(|ty| (ty, "__deinit__", destructor))
            }
            MirInstr::Drop { reg, destructor } => reg_types
                .get(&reg.0)
                .map(|ty| (ty, "__deinit__", destructor)),
            MirInstr::UseVar {
                var,
                mode,
                constructor,
                ..
            } => var_tys
                .get(var)
                .zip(mojito_mir::mir::use_constructor_member(*mode))
                .map(|(ty, member)| (ty, member, constructor)),
            MirInstr::CopyValue {
                dest, constructor, ..
            } => reg_types
                .get(&dest.0)
                .map(|ty| (ty, "__copyinit__", constructor)),
            MirInstr::MoveValue {
                dest, constructor, ..
            } => reg_types
                .get(&dest.0)
                .map(|ty| (ty, "__moveinit__", constructor)),
            MirInstr::PointerStorageDestroy {
                element,
                destructor,
                ..
            } => Some((&*element, "__deinit__", destructor)),
            MirInstr::MakeVariant {
                alternatives,
                index,
                constructor,
                ..
            } => mojito_mir::mir::variant_payload_ty(alternatives, index)
                .map(|ty| (ty, "__moveinit__", constructor)),
            _ => None,
        };
        if let Some((ty, member, symbol)) = site {
            name(ty, member, symbol)?;
        }
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            for_each_lifecycle_site_mut(region, var_tys, reg_types, name)?;
        }
    }
    Ok(())
}

/// Whether `arg` is a type naming an instance of the struct `owner`.
fn names_instance_of(arg: &ParamExpr, owner: &str) -> bool {
    match arg.kind() {
        ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) => ty
            .kind()
            .as_non_simd_struct()
            .is_some_and(|(name, _)| nominal_template(name) == owner),
        _ => false,
    }
}

/// Whether an operator on a receiver of `ty` calls its declared dunder: a
/// struct's, a `SIMD`, a `StringLiteral`, and a numeric literal
/// application's included.
/// The constant an operator over numeric literals is, when its result's
/// type carries a closed literal value: upstream's literal dunders are
/// `@always_inline("builtin")`, which its parser inlines into a body the
/// result type alone defines, so the elaborator writes the result as the
/// value its type holds, whichever passes ran before it.
fn folded_literal_operator(
    instruction: &MirInstr,
    reg_types: &HashMap<u32, Ty>,
) -> Option<MirInstr> {
    let (dest, operands) = match instruction {
        MirInstr::BinOp {
            dest,
            a,
            b,
            raises: None,
            ..
        } => (*dest, vec![*a, *b]),
        MirInstr::UnOp {
            dest,
            a,
            raises: None,
            ..
        } => (*dest, vec![*a]),
        _ => return None,
    };
    let literal = |reg: &Reg| reg_types.get(&reg.0).is_some_and(Ty::is_numeric_literal);
    if !operands.iter().all(literal) {
        return None;
    }
    let ty = reg_types.get(&dest.0)?.kind();
    let k = ty
        .int_literal_value()
        .cloned()
        .map(Const::IntLiteral)
        .or_else(|| ty.float_literal_value().cloned().map(Const::FloatLiteral))?;
    Some(MirInstr::Const { dest, k })
}

/// Whether a binary operator on a `ty` left operand calls its declared
/// operator method. A pointer's arithmetic is still the checker's rule
/// (R2501), lowered as the builtin operator over a normalized index.
pub(super) fn declared_operator_receiver(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::Struct(..)) && !ty.is_pointer()
}

/// The runtime pack of the type list `elements`, each substituted under
/// `bindings`; `None` when one is no type or stays open.
fn runtime_pack(elements: &[CtValue], bindings: &Bindings) -> Option<Ty> {
    elements
        .iter()
        .map(|element| match element {
            CtValue::Type(ty) => substitute_ty(ty, bindings).ok(),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(|elements| TyKind::RuntimePack(elements).into())
}

/// Whether `value` is a `#pop.fmf<flag>` fast-math attribute.
fn is_fastmath_value(value: &CtValue) -> bool {
    matches!(value, CtValue::MlirAttr(attribute) if mojito_types::mlir::is_fastmath_attribute(attribute))
}

/// Bind the enclosing binder `binder`, declared as the type binder `decl`,
/// to `ty`: a type pack's list binder whole ([`super::unify::bind_pack`]),
/// as a callee's own pack binds, so a pack read in the nested body
/// (`len(Ts)`) folds.
fn bind_enclosing_type(decl: &ParamDecl, binder: &ParamRef, ty: Ty, bindings: &mut Bindings) {
    match ty.kind() {
        TyKind::RuntimePack(elements) if matches!(decl, ParamDecl::Type { variadic: true, .. }) => {
            super::unify::bind_pack(binder, elements.clone(), bindings);
        }
        _ => {
            bindings.types.insert(binder.clone(), ty);
        }
    }
}

/// The register a result adapter's postlude defines: its `value.copy`'s
/// destination, the method call's old one.
fn postlude_result(postlude: &[MirInstr]) -> Option<Reg> {
    postlude.iter().find_map(|instruction| match instruction {
        MirInstr::CopyValue { dest, .. } => Some(*dest),
        _ => None,
    })
}

/// An `if` on a raising call's `flag` whose normal arm runs `instrs`,
/// the call's result decided defined there.
fn normal_arm(flag: Reg, instrs: Vec<MirOp>) -> MirInstr {
    let arm = |instrs| {
        Box::new(MirBlock {
            instrs,
            term: mojito_mir::mir::MirTerm::Yield(Vec::new()),
        })
    };
    MirInstr::If {
        results: Vec::new(),
        cond: flag,
        then: arm(Vec::new()),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: arm(instrs),
    }
}

/// Whether `block`, at any depth, reads `register`.
fn reads_register(block: &MirBlock, register: Reg) -> bool {
    let mut reads = Vec::new();
    block.instrs.iter().any(|instruction| {
        reads.clear();
        mojito_mir::mir::verify::instruction_operand_regs(instruction, &mut reads);
        reads.contains(&register)
            || mojito_mir::mir::instruction_regions(instruction)
                .into_iter()
                .any(|region| reads_register(region, register))
    }) || mojito_mir::mir::terminator_regs(&block.term).contains(&register)
}

/// The read of the reference a call's fresh destination receives, and its
/// copy into `dest`, which held the value: a method's reference result read
/// in a value context, as lowering reads one (`MirInstr::CopyValue`), its
/// copy naming `constructor` once lifecycle naming runs. The read is a
/// `ref.read`, a `pop.load` in a `lowered` body. Returns the fresh
/// destination and the instructions that follow the call, or `None` where
/// `dest` has no type.
fn read_reference_result(
    function: &mut MirFunction,
    dest: Reg,
    constructor: Option<SymbolRef>,
    lowered: bool,
) -> Option<(Reg, Vec<MirInstr>)> {
    let value_ty = function.reg_types.get(&dest.0).cloned()?;
    let span = function.spans.0.get(&dest.0).cloned();
    let mut fresh = |ty: Ty| {
        let register = Reg(function.n_regs);
        function.n_regs += 1;
        function.reg_types.insert(register.0, ty);
        if let Some(span) = span.clone() {
            function.spans.0.insert(register.0, span);
        }
        register
    };
    let reference = fresh(Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent: value_ty.clone(),
        origin: mojito_types::origin::Origin::Untracked { mutable: false },
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    })));
    let read = fresh(value_ty);
    Some((
        reference,
        vec![
            if lowered {
                MirInstr::PopLoad {
                    dest: read,
                    pointer: reference,
                }
            } else {
                MirInstr::ReadRef {
                    dest: read,
                    reference,
                }
            },
            MirInstr::CopyValue {
                dest,
                value: read,
                constructor,
            },
        ],
    ))
}

/// The struct facts an instance's drop expansion reads
/// ([`mojito_mir::mir::DropParts`]): each struct's destructor instance,
/// demanded once, and its laid-out fields.
struct InstanceDropParts<'s, 'a> {
    specializer: &'s mut Specializer<'a>,
    owner: &'s str,
    destructors: HashMap<Ty, Option<SymbolRef>>,
    error: Option<MonoError>,
}

impl mojito_mir::mir::DropParts for InstanceDropParts<'_, '_> {
    fn trivially_deinitable(&mut self, ty: &Ty) -> bool {
        self.declaration(ty).is_some_and(|declaration| {
            declaration.conformances.iter().any(|row| {
                row.trait_name == "IsTriviallyDeinitable"
                    && row.conditions == [GenericConstraint::Bool(true)]
            })
        })
    }

    fn destructor(&mut self, ty: &Ty) -> Option<SymbolRef> {
        if let Some(named) = self.destructors.get(ty) {
            return named.clone();
        }
        let named = match self
            .specializer
            .lifecycle_instance(self.owner, ty, "__deinit__")
        {
            Ok(instance) => instance.map(SymbolRef::new),
            Err(error) => {
                self.error.get_or_insert(error);
                None
            }
        };
        self.destructors.insert(ty.clone(), named.clone());
        named
    }

    fn fields(&mut self, ty: &Ty) -> Option<Vec<(String, Ty)>> {
        self.declaration(ty)
            .map(|declaration| declaration.fields.clone())
    }
}

impl InstanceDropParts<'_, '_> {
    /// The laid-out declaration of the struct instance `ty`.
    fn declaration(&self, ty: &Ty) -> Option<&MirStructDeclaration> {
        let (name, _) = ty.kind().as_non_simd_struct()?;
        let position = *self
            .specializer
            .output_struct_positions
            .get(name.as_str())?;
        Some(&self.specializer.output_structs[position])
    }
}

/// The elaborator's answers to [`mojito_mir::mir::expand_by_type_copies`]
/// for one instance of `owner`, keeping the first error a demand raised.
struct InstanceCopyParts<'s, 'a> {
    specializer: &'s mut Specializer<'a>,
    owner: &'s str,
    error: Option<MonoError>,
}

impl mojito_mir::mir::CopyParts for InstanceCopyParts<'_, '_> {
    fn copy_runs_no_code(&mut self, ty: &Ty) -> bool {
        self.specializer.source.declarations.copy_runs_no_code(ty)
    }

    fn copy_constructor(&mut self, ty: &Ty) -> Option<SymbolRef> {
        self.specializer
            .lifecycle_instance(self.owner, ty, "__copyinit__")
            .unwrap_or_else(|error| {
                self.error.get_or_insert(error);
                None
            })
            .map(SymbolRef::new)
    }
}
