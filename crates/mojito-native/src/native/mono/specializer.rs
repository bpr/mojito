//! The specializer's core: the worklist and instance naming, the
//! arguments a generator removed, compile-time applications and the
//! fragments they run in, compile-time tests and closed properties,
//! function values named at their instances, struct discovery, and the
//! lifecycle members and by-parts expansions an instance demands.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::param_expr::ParamOp;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_vm::runtime::RuntimeError;
use std::collections::BTreeMap;

impl<'a> Specializer<'a> {
    /// The specializer of `source`: the worklist, instance keys and names,
    /// and call binding the elaborator over `kgen.generator` ops
    /// (`native::elaborate`) runs on.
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
            lowered_body: false,
            nested_generators: HashMap::new(),
            blocked: None,
            discoveries: HashMap::new(),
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
        // (`enqueue_lifecycle_demands`), and a constructor of each body that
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

    /// Record `name` as a reference of the instance being built.
    fn note_reference(&mut self, name: &str) {
        if let Some(frame) = self.reference_frames.last_mut() {
            frame.push(name.to_string());
        }
    }

    /// The positions of the completed members of the reference closure of
    /// the instances at `roots` — the instances their bodies demanded, the
    /// destructors its drops run among them, the other lifecycle members of
    /// every struct its types name, theirs, and so on. A member the
    /// elaborator has not built blocks the demand. A pending instance off
    /// the closure stays queued for the outer drain, so a failure there is
    /// not this demand's. A path into an instance being built is a cycle in
    /// the parameter domain.
    fn materialize_closure(&mut self, roots: &[usize]) -> Result<Vec<usize>, MonoError> {
        // Each member beside whether a call reaches it, rather than only a
        // value of its struct.
        let mut pending: Vec<_> = roots.iter().rev().map(|&root| (root, true)).collect();
        let mut seen = HashSet::new();
        let mut structs = HashSet::new();
        let mut closure = Vec::new();
        // A member the elaborator refused refuses the application once the
        // closure past it is built.
        let mut refused = None;
        while let Some((index, called)) = pending.pop() {
            // A lifecycle member being built is the struct whose
            // layout this evaluation answers; no call reaches it.
            if self.states[index] == InstanceState::Active && !called || !seen.insert(index) {
                continue;
            }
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
                    return Err(self.error(
                        None,
                        format!(
                            "`{}` is pending while no compile-time application demands it",
                            self.instances[index].1
                        ),
                    ));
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
        if let Some((application, blocker)) = refused {
            return Err(self.block_on(&application, blocker));
        }
        Ok(closure)
    }

    /// The lifecycle members of the structs the completed instance at
    /// `index` names in its types, fields of fields included, that no
    /// earlier member named (`structs`): those the elaborator listed of the
    /// instance it built.
    fn lifecycle_references(&self, index: usize, structs: &mut HashSet<String>) -> Vec<usize> {
        let instance = &self.instances[index].1;
        let mut types: Vec<Ty> = self
            .instance_types
            .get(instance)
            .cloned()
            .unwrap_or_default();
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

    /// Erase (`_REMOVED_ARG`) each argument of one call of `target`, whose
    /// parameters `decls` declares, that binds a parameter `target`
    /// removed and has no value under `bindings`: an instantiated one, or
    /// one of its static `receiver`'s.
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
    /// demanding its instance: the instance's reference closure, which the
    /// elaborator builds, is verified as the fragment the VM runs, and the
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
    /// [`Self::argument_value`]. A demand on an instance being built is a
    /// cycle in the parameter domain.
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
        let recorded = self.recorded_fragment.as_ref() == Some(&fragment_key);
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
        };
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

    /// The members of the fragment the application of instance `name`
    /// runs, by their positions: its reference closure, and those of the
    /// function instances `function_values` its run-time arguments hold. A
    /// demand on an instance being built is a cycle in the parameter
    /// domain.
    fn fragment_closure(
        &mut self,
        template: &str,
        name: &str,
        function_values: &[String],
    ) -> Result<Vec<usize>, MonoError> {
        let index = self.instance_names[name];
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
            collectors: mojito_checked::declarations::CollectorParams::default(),
        }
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

    /// What answers a layout application in the instance being built: the
    /// target and every struct declaration known so far —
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

    /// Name the instance the one `instruction`, a constant or closure
    /// naming a body nested in `owner`, names under `owner`'s instance; any
    /// other is left.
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

    /// Name the instance the one `instruction`, a generic function's value,
    /// names at its bracket's arguments; any other is left.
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

    /// Whether the instance `name` is of a method taking a receiver.
    fn takes_receiver(&self, name: &str) -> bool {
        self.instance_names
            .get(name)
            .and_then(|&index| self.declarations.get(&self.instances[index].0.template))
            .is_some_and(|declaration| declaration.has_receiver)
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

    /// Name the instance the function value `instruction` reaches: a
    /// retained callable names its lifted body on the instruction, enqueued
    /// so the reachable graph carries the compiled target the thunk will
    /// call. A body nested in this one already names its instance
    /// ([`Self::name_nested_value`]). A generic nested `def` is no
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
    /// declaration recorded for it ([`Self::declare_instance`]).
    pub(super) fn instance_signature(&self, name: &str) -> Signature<'_> {
        Signature::of(
            self.output_decl_positions
                .get(name)
                .map(|&position| &self.output_function_decls[position]),
        )
    }

    /// Declare each struct instance the work `types` holds reaches, each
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

    /// Enqueue the lifecycle members of what an instance of `owner` tears
    /// down (`destroyed`) and copies and moves (`relocated`) without naming
    /// a member ([`Self::demand_lifecycle_members`]); `types`, the types the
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

    /// The ops destroying each of `sites` by its parts in an instance of
    /// `owner`, one fragment per site, each by the per-site step of
    /// [`mojito_mir::mir::destroy_storage_by_parts`]: every site's expansion
    /// first, then every fragment's destroys lowered
    /// ([`Self::lower_instance_consumes`]), the registers counting from
    /// `first_register` across them.
    /// `None` for a site one of whose parts names nothing.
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

    /// The fragments [`Specializer::copy_storage_by_parts`] gives for
    /// `sites` of an instance of `owner`, by the per-site step of
    /// [`mojito_mir::mir::copy_storage_by_parts`].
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
    /// demands ([`Self::enqueue_lifecycle_demands`]).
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
            // An unspecialized variadic overload cannot be instantiated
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
pub(super) fn elaboration_counts(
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

/// The elaborator's answers to [`mojito_mir::mir::copy_storage_by_parts`]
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
