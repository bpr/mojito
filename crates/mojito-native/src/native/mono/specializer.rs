//! The specializer's core: the worklist and instance naming, the
//! arguments a generator removed, compile-time applications and the
//! fragments they run in, compile-time tests and closed properties,
//! function values named at their instances, struct discovery, and the
//! lifecycle members and by-parts expansions an instance demands.

use super::seam::LifecycleDemand;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::binder_scopes;
use mojito_dialect::call_bindings::signature_passes_receiver;
use mojito_dialect::call_contract::{CalleeResults, CalleeSignature};
use mojito_dialect::conformance::{TrivialLifecycle, trivial_predicate_spelling};
use mojito_dialect::declaration::SlotParameter;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::module::Callee;
use mojito_dialect::kgen::param::aggregate::StructAttr;
use mojito_dialect::kgen::param::callable::FuncSymbolAttr;
use mojito_dialect::kgen::param::conversion::constant_as;
use mojito_dialect::kgen::param::domain::{
    declared_struct, is_function, is_numeric_literal, known, vector,
};
use mojito_dialect::kgen::param::list::known_types;
use mojito_dialect::kgen::param::type_value::as_type;
use mojito_dialect::kgen::param::value::{nested_key, spelled_constant};
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::pog::{
    ArgDefaultKey, ArgDefaultPayload, ConstraintPayload, DeclExtra, PogDefault,
};
use mojito_dialect::kgen::types::{GeneratorType, SimdType};
use mojito_dialect::kgen::utils::{is_elaborated_parametric, nested_types};
use mojito_dialect::lifecycle_rules::StructTable;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::type_decl_info::{is_string_literal, literal_elements};
use mojito_dialect::lit::types::StructType;
use mojito_dialect::llvm_intrinsic::LlvmIntrinsic;
use mojito_dialect::mangling::{instance_symbol, member_table_name};
use mojito_dialect::mojito::slot::peeled;
use mojito_dialect::parameter_rules::{
    CallOperands, removed_argument_operands, removed_call_operands,
};
use mojito_dialect::pliron::builtin::type_interfaces::FunctionTypeInterface;
use mojito_dialect::pliron::builtin::types::FunctionType;
use mojito_dialect::pop::memory::holds_reference;
use mojito_dialect::type_facts::{erases_an_argument, signature_type};
use mojito_dialect::types::isa;
use mojito_symbol::symbol_ref::SymbolRef;
use mojito_vm::runtime::RuntimeError;
use std::collections::BTreeMap;

impl<'a> Specializer<'a> {
    /// The specializer of `generators`, whose module `ctx` holds, a callee
    /// it does not define being `package`'s: the worklist, instance keys and
    /// names, and call binding the elaborator over `kgen.generator` ops
    /// (`native::elaborate`) runs on.
    pub(in crate::native) fn new(
        ctx: &Context,
        generators: &GeneratorModule<'a>,
        package: Option<&'a PackageBodies>,
        target: Option<&'a NativeTarget>,
    ) -> Self {
        Self {
            target,
            functions: headers::Headers::new(generators.headers(ctx), package),
            struct_catalog: Rc::new(StructCatalog::new(generators.symbols())),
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
                module: Rc::clone(generators.symbols()),
                ..Applications::default()
            }),
            fuel: mojito_vm::crossing::CTFE_FUEL,
            vm: Backend::compile_time(target.cloned()),
            discovered_types: HashSet::new(),
            output_structs: Vec::new(),
            output_struct_positions: HashMap::new(),
            pending_struct_members: HashMap::new(),
            table_keys: HashMap::new(),
            conformance_answers: RefCell::default(),
            layout_fields: Rc::default(),
            callable_targets: HashMap::new(),
            enclosing: Bindings::default(),
            nested_generators: HashMap::new(),
            blocked: None,
            discoveries: HashMap::new(),
            unroll_spent: 0,
        }
    }

    /// Enqueue the instance of the entry `entry` and answer its name. An
    /// entry with no body, or with a parameter left unbound, is refused.
    pub(in crate::native) fn demand_entry(
        &mut self,
        ctx: &Context,
        entry: &str,
    ) -> Result<String, MonoError> {
        if !self.functions.contains_key(entry) {
            return Err(self.error(
                None,
                format!("entry function `{entry}` (not found in the program)"),
            ));
        }
        if self.is_generic_function(ctx, entry)? {
            return Err(self.error(
                Some(entry),
                format!("generic entry `{entry}` has unresolved parameters"),
            ));
        }
        self.enqueue(ctx, entry, self.base_bindings(), Vec::new())
    }

    /// Which operand of a direct call of `callee` binds its owner's
    /// parameters as a receiver: a constructor's `out self`, its result
    /// slot or destination, when `out_typed` says that has a type and the
    /// constructor is no body nested in an initializer; a method's operand
    /// 0 otherwise; `None` for a call of no method.
    pub(in crate::native) fn direct_receiver(
        &self,
        ctx: &Context,
        callee: &str,
        out_typed: bool,
    ) -> Result<Option<DirectReceiver>, MonoError> {
        if mojito_symbol::symbol::is_initializer_symbol(callee)
            && out_typed
            && !self.is_nested(ctx, callee)?
        {
            return Ok(Some(DirectReceiver::Out));
        }
        Ok(self
            .struct_catalog
            .callee(ctx, callee)?
            .filter(|declared| signature_passes_receiver(callee, &declared.operands))
            .map(|_| DirectReceiver::FirstArgument))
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
    pub(super) fn removed_params(&self, template: &str, reduced: bool) -> Rc<[ParamId]> {
        self.functions
            .get(template)
            .filter(|header| reduced || header.removed_args.is_empty())
            .map_or_else(Rc::default, |header| header.removed_params)
    }

    /// Whether a demand of `template` that `bindings` carry takes the
    /// generator with its unused arguments removed ([`InstanceKey::reduced`]),
    /// upstream's `_REMOVED_ARG` clone. The elaborator makes it where the
    /// module and its package hold none
    /// (`GeneratorModule::without_removed_arguments`).
    pub(in crate::native) fn reduces(&self, template: &str, bindings: &Bindings) -> bool {
        bindings.reduced
            && self
                .functions
                .get(template)
                .is_some_and(|header| !header.removed_args.is_empty())
    }

    /// Whether `target`'s reduced generator removed its method receiver
    /// (`GeneratorHeader::removed_args`), so a call of it passes none.
    pub(in crate::native) fn removes_receiver(
        &self,
        ctx: &Context,
        target: &str,
    ) -> Result<bool, MonoError> {
        let removed = self
            .functions
            .get(target)
            .is_some_and(|header| header.removed_args.contains(&0));
        let receives = |callee: &Callee| callee.operands.receiver.is_some();
        Ok(removed
            && self
                .struct_catalog
                .callee(ctx, target)?
                .is_some_and(receives))
    }

    /// Drop from a direct call of `target`'s reduced generator the
    /// arguments that bind the parameters it removed, as upstream rewrites
    /// each call of a generator it removed an argument from: the call binds
    /// against `target`'s full declaration, and a positional or keyword
    /// argument leaves with its place, while an omitted one, whose default
    /// is never evaluated, leaves nothing. A method call's arguments follow
    /// its receiver, so a removed slot past the receiver binds the
    /// declaration's position one lower, and the call's collector
    /// position follows the collector's operand ([`CallOperands::remove`]).
    /// It gives the operands the call no longer passes.
    pub(in crate::native) fn drop_removed_arguments<T>(
        &self,
        ctx: &Context,
        target: &str,
        mut operands: CallOperands<'_, T>,
    ) -> Result<Vec<T>, MonoError> {
        let callee = self.struct_catalog.callee(ctx, target)?;
        let Some((callee, header)) = callee.zip(self.functions.get(target)) else {
            return Ok(Vec::new());
        };
        let positional =
            removed_argument_operands(&callee.operands, &header.removed_args, operands.args.len());
        Ok(operands.remove(&positional))
    }

    /// Drop from a direct `call` of `target`'s reduced generator the
    /// operands that bind the parameters it removed, as
    /// [`Self::drop_removed_arguments`] does, a receiver the call passes as
    /// its operand 0 ([`signature_passes_receiver`]) included.
    pub(in crate::native) fn drop_removed_call_arguments<T>(
        &self,
        ctx: &Context,
        target: &str,
        mut operands: CallOperands<'_, T>,
    ) -> Result<Vec<T>, MonoError> {
        let callee = self.struct_catalog.callee(ctx, target)?;
        let Some((callee, header)) = callee.zip(self.functions.get(target)) else {
            return Ok(Vec::new());
        };
        let positional = removed_call_operands(
            (target, &callee.operands),
            &header.removed_args,
            operands.args.len(),
        );
        Ok(operands.remove(&positional))
    }

    /// [`Self::removed_params`] of `template` as binders, each with the
    /// spelling its declaration gives it: its own, an enclosing body's, or
    /// its struct's.
    fn removed_binders(
        &self,
        ctx: &Context,
        template: &str,
        reduced: bool,
    ) -> Result<Vec<ParamRef>, MonoError> {
        let removed = self.removed_params(template, reduced);
        if removed.is_empty() {
            return Ok(Vec::new());
        }
        let scope = self.binder_scope(ctx, template)?;
        let scope = DeclaredParams::new(ctx, &scope);
        let declared = |params: &DeclaredParams<'_>, id: &ParamId| {
            let ids = std::slice::from_ref(id);
            let mut params = params.arguments_params();
            params
                .find(|param| param.is_among(ids))
                .map(DeclaredParam::reference)
        };
        Ok(removed
            .iter()
            .map(|id| {
                declared(&scope, id)
                    .or_else(|| {
                        let owner = self.struct_catalog.params(ctx, &id.owner)?;
                        declared(&DeclaredParams::new(ctx, &owner), id)
                    })
                    .unwrap_or_else(|| ParamRef {
                        id: id.clone(),
                        name: id.owner.clone(),
                    })
            })
            .collect())
    }

    /// The instance arguments of `target`'s parameters `params` under
    /// `bindings`: [`bound_solution`] of each, without those the body removed.
    pub(super) fn own_arguments(
        &self,
        ctx: &Context,
        params: &DeclaredParams<'_>,
        bindings: &Bindings,
        target: &str,
    ) -> Result<Vec<PayloadTyArg>, MonoError> {
        let removed = self.removed_params(target, bindings.reduced);
        params
            .params()
            .iter()
            .filter(|param| !param.is_among(&removed))
            .map(|param| bound_solution(ctx, param, bindings, target))
            .collect()
    }

    /// The values of the origin `mut=` binders among `params`, `target`'s whole
    /// list, that are its own and its generator keeps, in declared order: upstream's generator is keyed on every
    /// parameter it keeps, so a body reading `mut` has one instance per
    /// mutability, though no instance argument carries the binder. A kept
    /// binder the call's arguments leave undecided (an argument over an
    /// erased struct instance's `mut`) is erased
    /// ([`UninitMemAttr`](mojito_dialect::interp::UninitMemAttr)) and joins `bindings`' removed parameters,
    /// as [`owner_solution`] erases a struct's.
    pub(super) fn mutability_arguments(
        &self,
        ctx: &Context,
        params: &DeclaredParams<'_>,
        bindings: &mut Bindings,
        target: &str,
    ) -> Result<Vec<PayloadTyArg>, MonoError> {
        let removed = self
            .functions
            .get(target)
            .map_or_else(Rc::default, |header| header.removed_params);
        params
            .mutability_params()
            .filter(|param| {
                !param.is_among(&removed)
                    && mojito_symbol::symbol::owns_binder(target, param.id().0)
            })
            .map(|param| {
                let binder = param.reference();
                if !bindings.values.contains_key(&binder) && !bindings.removed.contains(&binder) {
                    bindings.removed.push(binder);
                }
                owner_solution(ctx, param, bindings, target)
            })
            .collect()
    }

    /// Demand the instance of `template` under `bindings`. A member whose
    /// `where` clause these bindings disprove is not part of its owner's
    /// instance, so demanding it is an error.
    pub(super) fn enqueue(
        &mut self,
        ctx: &Context,
        template: &str,
        mut bindings: Bindings,
        arguments: Vec<PayloadTyArg>,
    ) -> Result<String, MonoError> {
        bindings.erase_origins(ctx);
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
            self.table_owner(ctx, template, &bindings)?
        };
        // A clone is declared where its body joins the program, and what its
        // `where` clause asks is its generator's.
        let generator = mojito_symbol::symbol::removed_argument_generator(template);
        if let Some(callee) = self.struct_catalog.callee(ctx, generator)?
            && let Availability::Disproven(message) =
                self.availability(ctx, callee.signature, &bindings)
        {
            let instance = bindings.self_instance.as_ref().map_or_else(
                || "this instance".to_string(),
                |(_, ty)| format!("`{}`", source(ctx, *ty)),
            );
            return Err(self.error(
                Some(template),
                format!(
                    "member `{template}`, which is unavailable in {instance}{}",
                    message.map_or_else(String::new, |message| format!(": {message}"))
                ),
            ));
        }
        let mut arguments = arguments;
        // A body nested in a closure is named under the closure's path, not
        // as a member of its storage.
        let nested_in_storage = (bindings.self_instance.as_ref())
            .is_some_and(|(owner, _)| mojito_symbol::symbol::is_closure_storage_name(owner))
            && self.enclosing_declaration(ctx, template)?.is_some();
        let owner = match bindings.self_instance.as_ref() {
            // A method that removed one of its struct's parameters is a
            // generator over the ones it kept, as upstream's method
            // generator lists them before its own: it names no owner
            // instance, and its kept owner arguments lead its own: a
            // lifecycle member too, which each struct instance's member
            // table names, and a constructor, which each
            // construction names.
            //
            // So is a body nested in a closure's storage.
            Some((owner_template, _))
                if nested_in_storage
                    || self
                        .removed_params(template, bindings.reduced)
                        .iter()
                        .any(|id| *id.owner == **owner_template) =>
            {
                let removed = self.removed_params(template, bindings.reduced);
                arguments = self
                    .owner_arguments(ctx, owner_template, &removed, &bindings, template)?
                    .into_iter()
                    .chain(arguments)
                    .collect();
                None
            }
            Some((_, instance))
                if let Some(name) = instance_struct(ctx, *instance)
                    && !is_numeric_literal(ctx, *instance)
                    && !is_string_literal(ctx, *instance)
                    && !holds_reference(ctx, *instance) =>
            {
                Some(name)
            }
            // The `SIMD` bridge, a literal, and a `Pointer`, whose
            // application keeps its template name, are no struct instance a
            // member retargets to (R1558): their owner arguments lead the
            // member's own, as a generator's kept ones do, so `Int`'s and
            // `UInt`'s instances of one member are two, as are
            // `(2.5).__neg__`'s and `(1.5).__neg__`'s, and a pointer's to
            // each pointee.
            Some((owner_template, _)) => {
                arguments = self
                    .owner_arguments(ctx, owner_template, &[], &bindings, template)?
                    .into_iter()
                    .chain(arguments)
                    .collect();
                None
            }
            None => None,
        };

        // Origins erase from the runtime ABI and from the instance symbol, so
        // two arguments differing only in an origin, a type's or a value's
        // type's, name the same native instance; keying on them would mint a
        // second instance under the same symbol and collide with the first.
        // So does the type a constant is declared at (`Writable :
        // type_of(AnyType)`), which no symbol spells either.
        let key = InstanceKey {
            template: template.to_string(),
            arguments: arguments
                .into_iter()
                .map(|argument| match argument {
                    PayloadTyArg::Ty(ty) => PayloadTyArg::Ty(type_facts::erase_origins(ctx, ty)),
                    PayloadTyArg::Val(value) => {
                        let value = type_facts::erase_param_origins(ctx, value);
                        PayloadTyArg::Val(elaborated_constant(ctx, value).unwrap_or(value))
                    }
                    argument @ PayloadTyArg::Origin(_) => argument,
                })
                .collect(),
            owner,
            reduced: bindings.reduced,
        };
        if let Some(&index) = self.instance_index.get(&key) {
            let name = self.instances[index].1.clone();
            self.record_struct_member(ctx, member.as_ref(), &name);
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
                .any(|id| key.owner.is_none() || self.struct_catalog.op(&id.owner).is_none());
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
                instance_symbol(ctx, &base, &key.arguments)
            } else {
                base
            }
        } else if spelled {
            instance_symbol(ctx, template_spelling, &key.arguments)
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
                && known.template == key.template
                && known.reduced == key.reduced
        }) {
            self.record_struct_member(ctx, member.as_ref(), &name);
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
        self.record_struct_member(ctx, member.as_ref(), &name);
        self.note_reference(&name);
        Ok(name)
    }

    /// The arguments `bindings` give the parameters an instance of the struct
    /// `owner` holds ([`DeclaredParams::instance_params`]), which lead the
    /// arguments of its member `target`, but those in `removed`.
    fn owner_arguments(
        &self,
        ctx: &Context,
        owner: &str,
        removed: &[ParamId],
        bindings: &Bindings,
        target: &str,
    ) -> Result<Vec<PayloadTyArg>, MonoError> {
        let Some(generic) = self.struct_catalog.params(ctx, owner) else {
            return Ok(Vec::new());
        };
        DeclaredParams::new(ctx, &generic)
            .instance_params()
            .filter(|param| !param.is_among(removed))
            .map(|param| owner_solution(ctx, param, bindings, target))
            .collect()
    }

    /// The concrete struct whose member table records an instance of
    /// `template` under `bindings`, with the key it records it under: its
    /// owner instance, the `SIMD` instance its bound dtype and length or
    /// the `StringLiteral` instance its bound text names, else its non-generic owner, when `template` is a member a backend
    /// reaches from its struct's type ([`Self::table_key`]). `None` for any
    /// other function.
    fn table_owner(
        &mut self,
        ctx: &Context,
        template: &str,
        bindings: &Bindings,
    ) -> Result<Option<(String, String)>, MonoError> {
        let Some(key) = self.table_key(ctx, template)? else {
            return Ok(None);
        };
        let instance = bindings
            .self_instance
            .as_ref()
            .and_then(|(_, ty)| instance_struct(ctx, *ty));
        let name = if let Some(name) = instance {
            name
        } else {
            let Some((owner, _)) = mojito_symbol::symbol::split_method_symbol(template) else {
                return Ok(None);
            };
            self.slot_instance_ty(ctx, owner, bindings)
                .and_then(|ty| member_table_name(ctx, ty))
                .unwrap_or_else(|| owner.to_string())
        };
        Ok(Some((name, key)))
    }

    /// The closed `SIMD` or string literal type a member of `owner`
    /// instantiates at, when `owner` is `SIMD` and `bindings` binds its
    /// dtype and length, or `StringLiteral` and they bind its text: such a
    /// receiver carries its instance in its slots, not as a
    /// `self_instance`.
    fn slot_instance_ty(
        &self,
        ctx: &Context,
        owner: &str,
        bindings: &Bindings,
    ) -> Option<TypeHandle> {
        if owner != LangItem::Simd.linked() && owner != LangItem::StringLiteral.linked() {
            return None;
        }
        let generic = self.struct_catalog.params(ctx, owner)?;
        let arguments = DeclaredParams::new(ctx, &generic)
            .arguments_params()
            .map(|param| {
                bindings
                    .values
                    .get(&param.reference())
                    .copied()
                    .map(PayloadTyArg::Val)
            })
            .collect::<Option<Vec<_>>>()?;
        let ty = application(ctx, owner, arguments);
        member_table_name(ctx, ty).map(|_| ty)
    }

    /// The key a struct's member table records an instance of the method
    /// `template` under, when a backend reaches it from the struct's type:
    /// a lifecycle member under its bare name (`__deinit__`); another
    /// special method or a requirement of a trait the struct declares
    /// ([`KgenModule::reached_from_type`]) under the template's method
    /// spelling, overload qualifier included (`__eq__$ov$Self`), as
    /// upstream's struct nests these members and its conformances' witness
    /// tables name them. `None` for any other function, and for a
    /// constructor, which is the instance its construction names.
    fn table_key(&mut self, ctx: &Context, template: &str) -> Result<Option<String>, MonoError> {
        if let Some(key) = self.table_keys.get(template) {
            return Ok(key.clone());
        }
        let key = match mojito_symbol::symbol::split_method_symbol(template) {
            Some((owner, method)) => self.member_key(ctx, template, (owner, method))?,
            None => None,
        };
        self.table_keys.insert(template.to_string(), key.clone());
        Ok(key)
    }

    /// The key of the method `method` of the struct `owner`, whose symbol is
    /// `template` ([`Self::table_key`]).
    fn member_key(
        &self,
        ctx: &Context,
        template: &str,
        (owner, method): (&str, &str),
    ) -> Result<Option<String>, MonoError> {
        let base = method.split('$').next().unwrap_or(method);
        if base == "__init__" {
            return Ok(None);
        }
        if mojito_dialect::struct_reads::LIFECYCLE_MEMBERS.contains(&base) {
            return Ok(Some(base.to_string()));
        }
        // Only the `Writable` witness is reached from the type; a `write_to`
        // over any other writer is an ordinary overload.
        if matches!(base, "write_to" | "write_repr_to") && !self.writes_protocol(ctx, template)? {
            return Ok(None);
        }
        let reached = self
            .struct_catalog
            .module()
            .reached_from_type(ctx, owner, method)
            .map_err(|error| unread(ctx, &error))?;
        Ok(reached.then(|| method.to_string()))
    }

    /// Record `instance` under the key `member` names in its struct's
    /// output declaration's member table, or in the one it gets when
    /// declared, as upstream's struct nests the member instances it owns:
    /// a full instance, never the generator a call names without its
    /// unused arguments.
    fn record_struct_member(
        &mut self,
        ctx: &Context,
        member: Option<&(String, String)>,
        instance: &str,
    ) {
        let Some((name, key)) = member else {
            return;
        };
        if let Some(&position) = self.output_struct_positions.get(name) {
            self.output_structs[position].record_member(ctx, key, instance);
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
    fn materialize_closure(
        &mut self,
        ctx: &Context,
        roots: &[usize],
    ) -> Result<Vec<usize>, MonoError> {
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
                let lifecycle = self.lifecycle_references(ctx, index, &mut structs);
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
    fn lifecycle_references(
        &self,
        ctx: &Context,
        index: usize,
        structs: &mut HashSet<String>,
    ) -> Vec<usize> {
        let instance = &self.instances[index].1;
        let mut types = self
            .instance_types
            .get(instance)
            .cloned()
            .unwrap_or_default();
        let mut references = Vec::new();
        while let Some(ty) = types.pop() {
            types.extend(nested_types(ctx, ty));
            let Some(applied) = declared_struct(ctx, ty) else {
                continue;
            };
            let name = applied.symbol.as_str();
            if !structs.insert(name.to_string()) {
                continue;
            }
            types.extend(self.declared_fields(ctx, ty).into_iter().flatten());
            references.extend(self.lifecycle_instances.get(name).into_iter().flatten());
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
    pub(super) fn body_bindings(
        &self,
        ctx: &Context,
        key: &InstanceKey,
        bindings: &Bindings,
    ) -> Result<Bindings, MonoError> {
        let mut removed = bindings.removed.clone();
        removed.extend(
            self.removed_binders(ctx, &key.template, key.reduced)?
                .into_iter()
                .filter(|binder| {
                    key.owner.is_none() || self.struct_catalog.op(&binder.id.owner).is_none()
                }),
        );
        Ok(Bindings {
            layout: self.layout_oracle(),
            applications: Some(Rc::clone(&self.applications)),
            removed,
            ..bindings.clone()
        })
    }

    /// Erase (`_REMOVED_ARG`) each argument of one call of `target`, whose
    /// parameters are `params`, that binds a parameter `target`
    /// removed and has no value under `bindings`: an instantiated one, or
    /// one of its static `receiver`'s.
    pub(super) fn erase_valueless_call_arguments(
        &self,
        ctx: &Context,
        target: &str,
        params: &DeclaredParams<'_>,
        instantiated_args: &mut [PayloadTyArg],
        receiver: Option<&mut TypeHandle>,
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
        // ([`super::closing`]): no origin decided it.
        let reads_erased = |argument: &PayloadTyArg| {
            matches!(argument, PayloadTyArg::Val(_)) && names_removed(ctx, argument, bindings)
        };
        let erase = |params: &DeclaredParams<'_>, arguments: &mut [PayloadTyArg]| {
            for (param, argument) in params.params().iter().zip(arguments) {
                let erasable =
                    param.is_among(&removed) || (param.is_mutability && reads_erased(argument));
                if erasable && close_argument(ctx, argument, &probe).is_err() {
                    *argument = param.removed_argument(ctx);
                }
            }
        };
        if instantiated_args.len() == params.params().len() {
            erase(params, instantiated_args);
        }
        if let Some(receiver) = receiver
            && let Some(applied) = declared_struct(ctx, *receiver)
            && let Some(generic) = self.struct_catalog.params(ctx, &applied.symbol)
            && close_type(ctx, *receiver, &probe).is_err()
        {
            let mut arguments = applied.args.clone();
            let owner = DeclaredParams::new(ctx, &generic);
            if arguments.len() == owner.params().len() {
                erase(&owner, &mut arguments);
            } else {
                erase(&owner.argument_view(), &mut arguments);
            }
            *receiver = StructType::get(ctx, applied.symbol.clone(), arguments).into();
        }
    }

    /// Demand every application the last evaluation met with no value
    /// ([`Applications::answer`]) and record its value. Whether one was
    /// answered, so that evaluating again gets further.
    pub(super) fn answer_pending(
        &mut self,
        ctx: &Context,
        template: &str,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let pending = std::mem::take(&mut *self.applications.pending.borrow_mut());
        let answered = !pending.is_empty();
        for (function, args) in pending {
            let value = self.demand_application(ctx, template, &function, &args, bindings)?;
            self.applications
                .answered
                .borrow_mut()
                .insert((function, args), value);
        }
        Ok(answered)
    }

    /// What `attempt` gives, retried while it fails having met compile-time
    /// applications nothing has run yet, each demanded first under
    /// `template`'s instance `bindings` ([`Self::answer_pending`]), as
    /// upstream's elaborator evaluates a parameter again once the callee that
    /// blocked it is built. The applications the caller met stay as they are.
    ///
    /// The failure inside is the attempt's own, and the one outside a demand's.
    pub(super) fn attempted<T>(
        &mut self,
        ctx: &Context,
        template: &str,
        bindings: &Bindings,
        mut attempt: impl FnMut(&Self) -> Result<T, MonoError>,
    ) -> Result<Result<T, MonoError>, MonoError> {
        let outer = std::mem::take(&mut *self.applications.pending.borrow_mut());
        let settled = loop {
            self.applications.pending.borrow_mut().clear();
            let attempted = attempt(self);
            if attempted.is_ok() {
                break Ok(attempted);
            }
            match self.answer_pending(ctx, template, bindings) {
                Ok(true) => {}
                Ok(false) => break Ok(attempted),
                Err(demand) => break Err(demand),
            }
        };
        *self.applications.pending.borrow_mut() = outer;
        settled
    }

    /// What `infer` gives of a callee of `owner`, whose declared result may
    /// apply a function ([`Self::attempted`]).
    pub(super) fn answering<T>(
        &mut self,
        ctx: &Context,
        owner: &str,
        infer: impl FnMut(&Self) -> Result<T, MonoError>,
    ) -> Result<T, MonoError> {
        let bindings = self.base_bindings();
        self.attempted(ctx, owner, &bindings, infer)?
    }

    /// The value the parameter `key` of `template` is at the instance
    /// `bindings` stand for, as upstream's `concretizeParameterExpr` evaluates
    /// one ([`evaluator::evaluate_reached`]): each application the evaluation
    /// reaches run, and each proposition answered. `None` for one the instance
    /// leaves open.
    ///
    /// # Errors
    ///
    /// The instance's failure: a rebind whose types disagree, a query with no
    /// answer, or an application that fails.
    pub(super) fn evaluated(
        &mut self,
        ctx: &Context,
        template: &str,
        key: ParamKey,
        bindings: &Bindings,
    ) -> Result<Option<ParamKey>, MonoError> {
        match self.attempted(ctx, template, bindings, |this| {
            this.reached_value(ctx, key, bindings)
        })? {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind == MonoErrorKind::Instantiation => Err(error),
            Err(_) => Ok(None),
        }
    }

    /// [`evaluator::evaluate_reached`], each proposition answered by the
    /// oracle that decides a `where` clause.
    pub(super) fn reached_value(
        &self,
        ctx: &Context,
        key: ParamKey,
        bindings: &Bindings,
    ) -> Result<ParamKey, MonoError> {
        evaluator::evaluate_reached(ctx, key, bindings, &|proposition| {
            self.decides(ctx, proposition, bindings)
        })
    }

    /// Evaluate the application of `function` to `args` under `bindings` by
    /// demanding its instance: the instance's reference closure, which the
    /// elaborator builds, is verified as the fragment the VM runs, and the
    /// frozen result is cached by the instance's name. The leading
    /// arguments bind the function's compile-time parameters in declared
    /// order, a lifted function's origins among them
    /// ([`DeclaredParams::applied_view`]), which the instance erases. The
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
        ctx: &Context,
        template: &str,
        function: &str,
        args: &[ParamKey],
        bindings: &Bindings,
    ) -> Result<ParamKey, MonoError> {
        let catalog = Rc::clone(&self.struct_catalog);
        let callee = catalog.callee(ctx, function)?.ok_or_else(|| {
            self.error(
                Some(template),
                format!("compile-time application of `{function}`, which has no declaration"),
            )
        })?;
        let generic = generator(ctx, callee.signature)?;
        let declared = DeclaredParams::new(ctx, &generic);
        let operands = &callee.operands;
        // A nested `def`'s generator is applied to the binders in scope where
        // it is declared before its own arguments, as the pin applies
        // `outer.mk`'s generator to `outer`'s parameters.
        let scope = match callee.enclosing {
            Some(_) => Some(self.nested_application_scope(ctx, function)?),
            None => None,
        };
        let scoped = scope.as_ref().map_or(0, |scope| scope.inputs.len());
        let (enclosing, args) = args.split_at(scoped.min(args.len()));
        // A method's receiver is its first runtime argument; an
        // `__init__`'s `out self` is its result.
        let runtime = usize::from(operands.receiver.is_some()) + operands.parameters.len();
        let arity = |params: &DeclaredParams<'_>| params.params().len() + runtime;
        // A positional collector takes a run of any length, flat, as the
        // check applies it (`total(n, 1)`).
        let collects = operands.collector.is_some();
        let takes = |params: &DeclaredParams<'_>, count: usize| {
            if collects {
                count >= arity(params)
            } else {
                count == arity(params)
            }
        };
        // A static method of a generic struct is applied to the instance it
        // is called on first (`G[n].f()`). A struct whose parameters are all
        // origins binds none of them, since origins are erased, but its
        // instance still carries them (`StringSpan[ImmStaticOrigin]`): it
        // is the owner when the application leads with that instance past
        // the method's own arity.
        let view = declared.applied_view(ctx, args);
        let owner = mojito_symbol::symbol::split_method_symbol(function)
            .filter(|_| scope.is_none())
            .filter(|(name, _)| {
                catalog.takes_arguments(ctx, name)
                    || (takes(&view, args.len().saturating_sub(1))
                        && args
                            .first()
                            .is_some_and(|arg| names_instance_of(ctx, *arg, name)))
            })
            .and_then(|(name, _)| catalog.params(ctx, name));
        let owner = owner
            .as_deref()
            .map(|generic| DeclaredParams::new(ctx, generic));
        let (instance, args) = match (owner, args.split_first()) {
            (Some(owner), Some((instance, args))) => (Some((owner, *instance)), args),
            _ => (None, args),
        };
        // The application binds every binder, as upstream's does, but for the
        // origins of a function that is no lifted one. A generic struct's
        // `__init__` restates its struct's parameters first, which the
        // instance binds and names, as a construction's receiver does: no
        // argument carries them.
        let restated = instance
            .as_ref()
            .map_or(0, |(owner, _)| owner.instance_view().restated_by(&view));
        let own = view.past(restated);
        let parameters = arity(&own);
        if !takes(&own, args.len()) {
            return Err(self.error(
                Some(template),
                format!(
                    "compile-time application of `{function}` binds {} of its {parameters} \
                     parameters",
                    args.len(),
                ),
            ));
        }
        let (args, called) = args.split_at(own.params().len());
        // A function the check applied by its own name takes the values of
        // its arguments as a call does (`SIMDLength(w)`).
        let mut called_values = Vec::with_capacity(called.len());
        for arg in called {
            let value = self.argument_value(ctx, template, *arg, bindings)?;
            called_values.push(value.ok_or_else(|| {
                self.unresolved_argument(ctx, template, function, ("an unresolved value", *arg))
            })?);
        }
        let mut called = called_values;
        // The collector's run is the one list a call passes it, at its
        // slot.
        if collects {
            let start = (0..=runtime)
                .find(|&slot| matches!(operands.slot(slot), Some((SlotParameter::Variadic, _))))
                .unwrap_or(runtime);
            let run = called.len() - runtime;
            let collected = called
                .drain(start..start + run)
                .filter_map(|value| nested_key(ctx, value))
                .collect();
            let collected = StructAttr::get(ctx, collected);
            called.insert(start, collected);
        }
        // A function a run-time argument holds is its instance, which the
        // fragment carries beside the callee's own closure, as the pin's
        // interpreter reaches `@inc` through the argument's symbol.
        let mut function_values = Vec::new();
        for value in &mut called {
            if let Some(held) = value.dyn_cast::<FuncSymbolAttr>(ctx)
                && held.arguments.is_empty()
                && let Some(instance) = self.enqueue_function_value(ctx, &held.symbol)?
            {
                function_values.push(instance.clone());
                *value = FuncSymbolAttr::get(ctx, instance, Vec::new(), held.signature);
            }
        }
        let removed = self.removed_params(function, false);
        // A removed binder's argument may not resolve: its error is dropped.
        let mut parameter_arguments = Vec::with_capacity(args.len());
        for (param, arg) in own.params().iter().zip(args) {
            let argument = self.bound_argument(ctx, template, (param, *arg), bindings);
            parameter_arguments.push(if param.is_among(&removed) {
                argument.ok().flatten()
            } else {
                argument?
            });
        }
        let (mut instance_bindings, mut arguments) = match &scope {
            Some(scope) => {
                let bound =
                    self.enclosing_bindings(ctx, template, function, scope, enclosing, bindings)?;
                self.nested_bindings(ctx, function, &bound, false)?
            }
            None => (self.base_bindings(), Vec::new()),
        };
        if let Some((owner, instance)) = instance {
            let ty = self
                .type_argument(ctx, template, (false, instance), bindings)?
                .ok_or_else(|| {
                    let what = "an unresolved instance";
                    self.unresolved_argument(ctx, template, function, (what, instance))
                })?;
            let applied = dyn_cast::<StructType>(ctx, ty).ok_or_else(|| {
                let what = "an instance that is no struct";
                self.unresolved_argument(ctx, template, function, (what, instance))
            })?;
            bind_application(ctx, &owner, &applied.args, &mut instance_bindings)
                .map_err(|error| self.error(Some(template), error))?;
            let owner = nominal_template(&applied.symbol).to_string();
            instance_bindings.self_instance = Some((owner, ty));
        }
        for ((param, arg), argument) in own.params().iter().zip(args).zip(parameter_arguments) {
            // An origin's `mut=` binder is bound here, and keyed with the
            // instance's mutability tail ([`Self::mutability_arguments`]).
            let keyed = !param.is_among(&removed) && !param.is_mutability;
            let binder = param.reference();
            let Some(argument) = argument else {
                if keyed && !param.is_origin() {
                    let what = if matches!(param.decl, DeclExtra::Type { .. }) {
                        "an unresolved type"
                    } else {
                        "an unresolved value"
                    };
                    return Err(self.unresolved_argument(ctx, template, function, (what, *arg)));
                }
                continue;
            };
            let argument = match argument {
                PayloadTyArg::Val(value) => {
                    PayloadTyArg::Val(declared_value(ctx, param, value, &instance_bindings))
                }
                argument => argument,
            };
            match &argument {
                // A type pack binds its element tuple too, which the
                // thunk's reads over the pack (`len(Ts)`) fold under.
                PayloadTyArg::Ty(ty) => match pack_elements(ctx, *ty) {
                    Some(elements) => {
                        bind_pack(ctx, &binder, &elements, &mut instance_bindings);
                    }
                    None => {
                        instance_bindings.types.insert(binder, *ty);
                    }
                },
                PayloadTyArg::Val(value) => {
                    instance_bindings.values.insert(binder, *value);
                }
                PayloadTyArg::Origin(_) => continue,
            }
            if keyed {
                arguments.push(argument);
            }
        }
        arguments.extend(self.mutability_arguments(
            ctx,
            &declared,
            &mut instance_bindings,
            function,
        )?);
        let name = self.enqueue(ctx, function, instance_bindings, arguments)?;
        if let Some(value) = self
            .evaluations
            .get(&name)
            .and_then(|evaluated| evaluated.get(&called))
        {
            return Ok(*value);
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
                        .filter(|value| value.is_constant(ctx))
                        .all(|value| value.all_structs(ctx, &|name| fragment.declares_struct(name)))
            }) {
            Rc::clone(fragment)
        } else {
            // The elaborator loads the fragment from its own instances, as
            // upstream's interpreter compiles the concrete functions the
            // elaborator built.
            let closure = self.fragment_closure(ctx, template, &name, &function_values)?;
            let request = seam::FragmentRequest {
                key: fragment_key,
                application: name.clone(),
                template: template.to_string(),
                members: closure
                    .iter()
                    .map(|&member| self.instances[member].1.clone())
                    .collect(),
                structs: self.output_structs.clone(),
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
        let values: Vec<ParamKey> = called
            .iter()
            .copied()
            .filter(|value| value.is_constant(ctx))
            .collect();
        let (value, remaining) = self
            .vm
            .evaluate(ctx, &fragment, &name, &values, self.fuel)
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
        let returned = || Some(CalleeResults::of(ctx, callee.signature)?.returned);
        let value = operands
            .result
            .map(|result| result.ty)
            .or_else(returned)
            .and_then(|ty| constant_as(ctx, nested_key(ctx, value)?, ty).ok())
            .unwrap_or(value);
        self.evaluations
            .entry(name)
            .or_default()
            .insert(called, value);
        Ok(value)
    }

    /// The value of an application's argument under `bindings`, the
    /// argument's own applications run first, as the pin folds an `apply`
    /// operand before the `apply` over it (`k[bit_width_of[dt]()]`). `None`
    /// when it stays open.
    pub(super) fn argument_value(
        &mut self,
        ctx: &Context,
        template: &str,
        arg: ParamKey,
        bindings: &Bindings,
    ) -> Result<Option<ParamKey>, MonoError> {
        let value = self.attempted(ctx, template, bindings, |_| {
            evaluator::evaluate(ctx, arg, bindings)
        })?;
        Ok(value.ok().and_then(|value| elaborated_constant(ctx, value)))
    }

    /// The type an application's argument names under `bindings`, each struct
    /// in it named by its instance; the runtime pack of the list a `variadic`
    /// binder is applied to. `None` for one that stays open, and for a value.
    fn type_argument(
        &mut self,
        ctx: &Context,
        template: &str,
        (variadic, arg): (bool, ParamKey),
        bindings: &Bindings,
    ) -> Result<Option<TypeHandle>, MonoError> {
        if let Some(ty) = as_type(ctx, arg) {
            let closed =
                self.attempted(ctx, template, bindings, |_| close_type(ctx, ty, bindings))?;
            return Ok(closed.ok());
        }
        if !variadic {
            return Ok(None);
        }
        let list = self.argument_value(ctx, template, arg, bindings)?;
        let Some(elements) = list.and_then(|list| known_types(ctx, list, None)) else {
            return Ok(None);
        };
        let closed = self.attempted(ctx, template, bindings, |_| {
            elements
                .iter()
                .map(|element| close_type(ctx, *element, bindings))
                .collect::<Result<Vec<_>, _>>()
        })?;
        Ok(closed
            .ok()
            .map(|elements| RuntimePackType::get(ctx, elements).into()))
    }

    /// What an application's argument `arg` binds the parameter `param` to
    /// under `bindings` ([`Self::type_argument`], [`Self::argument_value`]).
    /// `None` when it stays open, and for an origin.
    fn bound_argument(
        &mut self,
        ctx: &Context,
        template: &str,
        (param, arg): (&DeclaredParam<'_>, ParamKey),
        bindings: &Bindings,
    ) -> Result<Option<PayloadTyArg>, MonoError> {
        Ok(match param.decl {
            DeclExtra::Type { .. } => self
                .type_argument(ctx, template, (param.is_type_pack(), arg), bindings)?
                .map(PayloadTyArg::Ty),
            DeclExtra::Value { .. } => self
                .argument_value(ctx, template, arg, bindings)?
                .map(PayloadTyArg::Val),
            DeclExtra::Origin { .. } => None,
        })
    }

    /// The failure of the application of `function` in `template` whose
    /// argument `arg` is `what`.
    fn unresolved_argument(
        &self,
        ctx: &Context,
        template: &str,
        function: &str,
        (what, arg): (&str, ParamKey),
    ) -> MonoError {
        self.error(
            Some(template),
            format!(
                "compile-time application `{function}` reads {what} `{}`",
                source(ctx, arg)
            ),
        )
    }

    /// The binders a compile-time application of the nested body
    /// `function` binds before its own parameters
    /// ([`binder_scopes::nested_application_params`]).
    fn nested_application_scope(
        &self,
        ctx: &Context,
        function: &str,
    ) -> Result<GeneratorType, MonoError> {
        binder_scopes::nested_application_params(ctx, function, self.struct_catalog.module())
            .map_err(|error| unread(ctx, &error))
    }

    /// The bindings of the binders `scope` of the nested body `function` to
    /// the leading arguments `args` of its application under `bindings`
    /// ([`Self::nested_application_scope`]).
    fn enclosing_bindings(
        &mut self,
        ctx: &Context,
        template: &str,
        function: &str,
        scope: &GeneratorType,
        args: &[ParamKey],
        bindings: &Bindings,
    ) -> Result<Bindings, MonoError> {
        let mut bound = self.base_bindings();
        let scope = DeclaredParams::new(ctx, scope);
        let scope = scope.params();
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
        for (param, arg) in scope.iter().zip(args) {
            let what = match param.decl {
                DeclExtra::Type { .. } => "an unresolved type",
                DeclExtra::Value { .. } => "an unresolved value",
                DeclExtra::Origin { .. } => continue,
            };
            match self.bound_argument(ctx, template, (param, *arg), bindings)? {
                Some(PayloadTyArg::Ty(ty)) => bind_enclosing_type(ctx, param, ty, &mut bound),
                Some(PayloadTyArg::Val(value)) => {
                    bound.values.insert(param.reference(), value);
                }
                _ => {
                    return Err(self.unresolved_argument(ctx, template, function, (what, *arg)));
                }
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
        ctx: &Context,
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
                let closure = self.materialize_closure(ctx, &roots);
                self.demand_stack.pop();
                self.restore_frame(frame);
                closure.map_err(|mut error| {
                    error.function.get_or_insert_with(|| template.to_string());
                    error
                })
            }
        }
    }

    /// What answers a layout application in the instance being built: the
    /// target and every struct declaration known so far —
    /// the instances discovered before it and the source's non-generic
    /// structs. `None` on a host with no native target.
    pub(super) fn layout_oracle(&self) -> Option<Rc<LayoutOracle>> {
        let target = self.target?.clone();
        Some(Rc::new(LayoutOracle {
            target,
            fields: Rc::clone(&self.layout_fields),
            catalog: Rc::clone(&self.struct_catalog),
        }))
    }

    /// Declare the instance `name` of the struct `template` under `bindings`,
    /// its fields closed to `fields`: the template's op cloned and closed
    /// ([`StructDeclOp::instantiate`]), holding the member instances already
    /// filed under its name, and its fields joined to the layout index.
    fn declare_output_struct(
        &mut self,
        ctx: &mut Context,
        template: StructDeclOp,
        name: &str,
        fields: &[(String, TypeHandle)],
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let types: Vec<TypeHandle> = fields.iter().map(|(_, ty)| *ty).collect();
        let instance = template
            .instantiate(ctx, name, &types, &|ctx, conditions| {
                self.conditions_hold(ctx, conditions, bindings)
            })
            .map_err(|error| unread(ctx, &error))?;
        self.layout_fields
            .borrow_mut()
            .declared
            .insert(name.to_string(), types);
        for (member, symbol) in self
            .pending_struct_members
            .remove(name)
            .into_iter()
            .flatten()
        {
            instance.record_member(ctx, &member, &symbol);
        }
        self.output_struct_positions
            .insert(name.to_string(), self.output_structs.len());
        self.output_structs.push(instance);
        Ok(())
    }

    pub(super) fn take_frame(&mut self) -> FunctionFrame {
        FunctionFrame {
            callable_targets: std::mem::take(&mut self.callable_targets),
            enclosing: std::mem::take(&mut self.enclosing),
        }
    }

    pub(super) fn restore_frame(&mut self, frame: FunctionFrame) {
        self.callable_targets = frame.callable_targets;
        self.enclosing = frame.enclosing;
    }

    /// Whether the compile-time test `cond` of `template`, a `Bool` or its
    /// `!kgen.scalar<bool>` storage, holds under the bindings
    /// ([`Self::evaluated`]). The right operand of an `and`/`or` runs its
    /// applications only when the left one leaves it to decide.
    ///
    /// # Errors
    ///
    /// The instance's failure, or a test it does not decide.
    pub(super) fn decide_comptime_test(
        &mut self,
        ctx: &Context,
        template: &str,
        cond: ParamKey,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        self.evaluated(ctx, template, cond, bindings)?
            .and_then(|value| value.as_bool(ctx))
            .ok_or_else(|| {
                self.error(
                    Some(template),
                    format!(
                        "comptime if condition `{}` the instance does not decide",
                        source(ctx, cond)
                    ),
                )
            })
    }

    /// Check the call of the closed LLVM intrinsic `intrinsic` in an
    /// instance of `template`, which takes `operands` and gives `result`.
    ///
    /// # Errors
    ///
    /// An intrinsic outside the subset, or a signature it does not accept.
    pub(in crate::native) fn check_llvm_intrinsic(
        &self,
        ctx: &Context,
        template: &str,
        intrinsic: ParamKey,
        result: TypeHandle,
        operands: &[TypeHandle],
    ) -> Result<(), MonoError> {
        let name = intrinsic.as_kgen_string(ctx);
        let name = name.map_or_else(|| spelled_constant(ctx, intrinsic), str::to_string);
        let Some(called) = LlvmIntrinsic::parse(&name) else {
            return Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(
                    Some(template),
                    format!(
                        "the LLVM intrinsic '{name}' is outside the subset: Mojito computes {}",
                        LlvmIntrinsic::admitted_names()
                    ),
                )
            });
        };
        let result = signature_type(ctx, self.struct_catalog.translated_type(ctx, result));
        let operands: Vec<_> = operands
            .iter()
            .map(|operand| signature_type(ctx, *operand))
            .collect();
        if let Some(reason) = called.signature_error(&result, &operands) {
            return Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), reason)
            });
        }
        Ok(())
    }

    /// The type of the instance of `template` under `bindings`, from the
    /// `!kgen.generator` `declared` of a declaration, a method's when `method`:
    /// closed ([`close_signature`]), each constructed default naming its
    /// instance.
    pub(super) fn instance_signature(
        &mut self,
        ctx: &Context,
        template: &str,
        (declared, method): (TypeHandle, bool),
        bindings: &Bindings,
    ) -> Result<TypeHandle, MonoError> {
        let mut closed = close_signature(ctx, (declared, method), bindings, &|proposition| {
            self.decides(ctx, proposition, bindings)
        })?;
        let inputs = dyn_cast::<FunctionType>(ctx, closed.values)
            .map_or_else(Vec::new, |values| values.arg_types());
        for (pog, input) in closed.args.pogs.iter_mut().zip(inputs) {
            if let PogDefault::Argument(default) = pog.default {
                let ty = peeled(ctx, input);
                pog.default = self.instantiated_default(ctx, template, default, ty)?;
            }
        }
        Ok(instance_generator(ctx, closed))
    }

    /// The default `default` of a parameter of the closed type `ty` in an
    /// instance of `owner`.
    ///
    /// One a recorded constructor over a generic struct instance makes
    /// (`dir: Optional[String] = None`, `x: Optional[Int] = 5`) names the
    /// constructor's instance, demanded, which the omitted-argument path runs.
    /// The instance is keyed on the parameter's type, so the wrapped literal
    /// plays no part in selecting it. A lowered default function
    /// (`s: String = String("a")`) is the call's to run: every call leaving the
    /// slot out names its instance, so the declaration demands none.
    fn instantiated_default(
        &mut self,
        ctx: &Context,
        owner: &str,
        default: ArgDefaultKey,
        ty: TypeHandle,
    ) -> Result<PogDefault, MonoError> {
        let kept = PogDefault::Argument(default);
        let ArgDefaultPayload::Construct {
            target,
            arg,
            parameter,
            arguments,
        } = default.get(ctx)
        else {
            return Ok(kept);
        };
        if matches!(arg.get(ctx), ArgDefaultPayload::Construct { .. })
            || !self.functions.contains_key(target)
        {
            return Ok(kept);
        }
        let Some(applied) = declared_struct(ctx, ty).filter(|_| !is_elaborated_parametric(ctx, ty))
        else {
            return Ok(kept);
        };
        // A non-generic constructor needs no instance, but this default may
        // be the only thing that reaches it, so it is enqueued like any
        // other concrete callee. A struct keyed on its origins' `mut=`
        // alone binds no constructor parameter from the default's
        // type, whose slot no binder decides.
        let template = nominal_template(&applied.symbol);
        let instance =
            if applied.args.is_empty() || !self.struct_catalog.takes_arguments(ctx, template) {
                if self.reads_parameters(ctx, target)? {
                    return Ok(kept);
                }
                self.enqueue(ctx, target, self.base_bindings(), Vec::new())?
            } else {
                let (bindings, arguments) =
                    self.infer_receiver_call(ctx, owner, target, ty, ReceiverCall::default())?;
                // An instance that erased a struct parameter its constructor
                // reads names no construction for the default: each call leaving
                // the slot out builds the struct its own application spells,
                // as upstream's callee names no default.
                let removed = self.removed_params(target, false);
                if bindings
                    .removed
                    .iter()
                    .any(|binder| !removed.contains(&binder.id))
                {
                    return Ok(PogDefault::Elided);
                }
                self.enqueue(ctx, target, bindings, arguments)?
            };
        let named = ArgDefaultPayload::Construct {
            target: instance,
            arg: *arg,
            parameter: parameter.clone(),
            arguments: arguments.clone(),
        };
        Ok(PogDefault::Argument(ArgDefaultKey::new(ctx, named)))
    }

    /// The binders a body of `template` may name
    /// ([`binder_scopes::binder_scope`]). A clone without unused arguments
    /// names its generator's.
    pub(super) fn binder_scope(
        &self,
        ctx: &Context,
        template: &str,
    ) -> Result<GeneratorType, MonoError> {
        let generator = mojito_symbol::symbol::removed_argument_generator(template);
        binder_scopes::binder_scope(ctx, generator, self.struct_catalog.module())
            .map_err(|error| unread(ctx, &error))
    }

    /// Whether a compile-time parameter is in scope in `target`'s body, its
    /// own, one it is nested under ([`Self::binder_scope`]), or its struct's,
    /// so its values' types may name one and no unbound instance of it is
    /// concrete.
    fn reads_parameters(&self, ctx: &Context, target: &str) -> Result<bool, MonoError> {
        Ok(!self.binder_scope(ctx, target)?.inputs.is_empty()
            || mojito_symbol::symbol::split_method_symbol(target)
                .is_some_and(|(owner, _)| self.struct_catalog.takes_arguments(ctx, owner)))
    }

    /// Whether the function `name` declares a parameter a call gives an
    /// argument.
    pub(super) fn is_generic_function(&self, ctx: &Context, name: &str) -> Result<bool, MonoError> {
        let Some(callee) = self.struct_catalog.callee(ctx, name)? else {
            return Ok(false);
        };
        Ok(takes_arguments(ctx, &*generator(ctx, callee.signature)?))
    }

    /// The compile-time parameters of the trait whose member `template`
    /// is, or is nested in ([`binder_scopes::trait_params`]): each of its
    /// instances is keyed on them. `None` for any other function.
    pub(super) fn trait_params(
        &self,
        ctx: &Context,
        template: &str,
    ) -> Result<Option<GeneratorType>, MonoError> {
        binder_scopes::trait_params(ctx, template, self.struct_catalog.module())
            .map_err(|error| unread(ctx, &error))
    }

    /// The body the function constant of `target` at the bracket `arguments`,
    /// of type `ty`, names in an instance of `owner`: a nested body's
    /// generator applied to its enclosing binders alone, which stays a
    /// generator over its own, and otherwise its instance there
    /// ([`Self::function_value_instance`]), a static's read through
    /// `receiver`.
    pub(super) fn named_function_instance(
        &mut self,
        ctx: &Context,
        owner: &str,
        (target, arguments): (&str, &[PayloadTyArg]),
        (ty, receiver): (Option<TypeHandle>, Option<TypeHandle>),
    ) -> Result<SymbolRef, MonoError> {
        let generic = ty.is_some_and(|ty| isa::<GeneratorType>(ctx, ty) && is_function(ctx, ty));
        if generic
            && receiver.is_none()
            && self.is_nested(ctx, target)?
            && self.nested_application_scope(ctx, target)?.inputs.len() == arguments.len()
        {
            let mut generator = SymbolRef::new(target);
            let mut arguments = arguments.to_vec();
            self.apply_nested_generator(ctx, owner, &mut generator, &mut arguments)?;
            return Ok(generator);
        }
        self.function_value_instance(ctx, owner, target, arguments, receiver)
            .map(SymbolRef::new)
    }

    /// Name the instance the closure callee of `target` at the bracket
    /// `arguments` names under `owner`'s instance when `target` is a body
    /// nested in `owner`; any other is left. A bracket binding a generic
    /// nested body's own parameters (`inner[1]`, or only its origin binders as
    /// in `borrow[origin_of(x)]`) makes the closure of that instance, which
    /// then holds none of them.
    pub(super) fn name_nested_callee(
        &mut self,
        ctx: &Context,
        owner: &str,
        target: &mut SymbolRef,
        arguments: &mut Vec<PayloadTyArg>,
    ) -> Result<(), MonoError> {
        if arguments.is_empty() {
            return self.name_nested_body(ctx, owner, target);
        }
        if self.declared_around(ctx, owner, target)? {
            *target = SymbolRef::new(self.nested_value_instance(ctx, owner, target, arguments)?);
            arguments.clear();
        }
        Ok(())
    }

    /// Name the instance `target` names under `owner`'s instance when it is
    /// a nested body in scope in `owner` ([`Self::declared_around`]): a generic
    /// one's generator applied to the enclosing binders, a concrete one's
    /// instance.
    pub(super) fn name_nested_body(
        &mut self,
        ctx: &Context,
        owner: &str,
        target: &mut SymbolRef,
    ) -> Result<(), MonoError> {
        if !self.declared_around(ctx, owner, target)? {
            return Ok(());
        }
        let (bindings, arguments) = self.nested_bindings(ctx, target, &self.enclosing, false)?;
        if !self.is_generic_function(ctx, target)? {
            *target = SymbolRef::new(self.enqueue(ctx, target, bindings, arguments)?);
        } else if !arguments.is_empty() || bindings.self_instance.is_some() {
            *target = SymbolRef::new(self.nested_generator(ctx, target, bindings, &arguments));
        }
        Ok(())
    }

    /// Whether `target` is a nested body in scope in `owner`: one declared in
    /// it, in a declaration around it, or beside the closure storage it is a
    /// method of, or nested in one. A clone without unused arguments declares
    /// its generator's nested bodies.
    fn declared_around(&self, ctx: &Context, owner: &str, target: &str) -> Result<bool, MonoError> {
        let Some(declaring) = self.enclosing_declaration(ctx, target)? else {
            return Ok(false);
        };
        let mut scope = mojito_symbol::symbol::removed_argument_generator(owner);
        while scope != declaring {
            let Some(outer) = self.enclosing_declaration(ctx, scope)? else {
                return Ok(closure_storage_of(scope).is_some());
            };
            scope = outer;
        }
        Ok(true)
    }

    /// The declaration the body `target` is nested in, a clone without unused
    /// arguments where its generator is.
    fn enclosing_declaration(
        &self,
        ctx: &Context,
        target: &str,
    ) -> Result<Option<&str>, MonoError> {
        let generator = mojito_symbol::symbol::removed_argument_generator(target);
        self.struct_catalog
            .module()
            .enclosing(ctx, generator)
            .map_err(|error| unread(ctx, &error))
    }

    /// The instance the closure of the generic nested body `target`
    /// names at the bracket `arguments`: its enclosing scope's binders
    /// bound by the instance being specialized, its own by `arguments`,
    /// and defaulted past them. It removes no argument, as a call through
    /// the value passes the whole signature.
    fn nested_value_instance(
        &mut self,
        ctx: &Context,
        owner: &str,
        target: &str,
        arguments: &[PayloadTyArg],
    ) -> Result<String, MonoError> {
        let catalog = Rc::clone(&self.struct_catalog);
        let callee = catalog.callee(ctx, target)?.ok_or_else(|| {
            self.error(
                Some(owner),
                format!("closure of `{target}` lacks declaration facts"),
            )
        })?;
        let generic = generator(ctx, callee.signature)?;
        let own = DeclaredParams::new(ctx, &generic).argument_view();
        let arguments = self.enclosing_arguments(ctx, arguments)?;
        let (mut bindings, mut instance_arguments) =
            self.nested_bindings(ctx, target, &self.enclosing, false)?;
        self.bind_instantiated_arguments(ctx, owner, target, &own, &arguments, &mut bindings)?;
        apply_defaults(ctx, &own, &[], &mut bindings)?;
        instance_arguments.extend(ordered_arguments(ctx, &own, &bindings, target)?);
        self.enqueue(ctx, target, bindings, instance_arguments)
    }

    /// `arguments` closed under the instance being specialized.
    fn enclosing_arguments(
        &self,
        ctx: &Context,
        arguments: &[PayloadTyArg],
    ) -> Result<Vec<PayloadTyArg>, MonoError> {
        arguments
            .iter()
            .map(|argument| close_argument(ctx, argument, &self.enclosing))
            .collect()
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
        ctx: &Context,
        owner: &str,
        target: &str,
        arguments: &[PayloadTyArg],
        receiver: Option<TypeHandle>,
    ) -> Result<String, MonoError> {
        let catalog = Rc::clone(&self.struct_catalog);
        let callee = catalog.callee(ctx, target)?.ok_or_else(|| {
            self.error(
                Some(owner),
                format!("function value `{target}` lacks declaration facts"),
            )
        })?;
        let generic = generator(ctx, callee.signature)?;
        let declared = DeclaredParams::new(ctx, &generic);
        let view = declared.argument_view();
        let arguments = self.enclosing_arguments(ctx, arguments)?;
        let (mut bindings, mut instance_arguments, own) = if callee.enclosing.is_some() {
            let scope = self.nested_application_scope(ctx, target)?;
            let scoped = scope.inputs.len();
            if arguments.len() < scoped {
                return Err(self.error(
                    Some(owner),
                    format!(
                        "function value `{target}` binds {} of its {scoped} enclosing binders",
                        arguments.len(),
                    ),
                ));
            }
            let (enclosing, own) = arguments.split_at(scoped);
            let bound = self.bound_enclosing_arguments(ctx, owner, target, &scope, enclosing)?;
            let (bindings, instance_arguments) =
                self.nested_bindings(ctx, target, &bound, false)?;
            (bindings, instance_arguments, own)
        } else {
            (self.base_bindings(), Vec::new(), &arguments[..])
        };
        if let Some(receiver) = receiver {
            let receiver = close_type(ctx, receiver, &self.enclosing)?;
            self.bind_static_receiver(ctx, owner, target, receiver, &mut bindings)?;
        }
        // The symbol binds the whole declared list, origin binders and
        // their `mut=` binders in place, as upstream's does; an origin
        // erases, and a `mut=` binder keys the instance as a call's does.
        let count = declared.params().len();
        let whole = own.len() == count && count != view.params().len();
        let bound = if whole { &declared } else { &view };
        self.bind_instantiated_arguments(ctx, owner, target, bound, own, &mut bindings)?;
        apply_defaults(ctx, &view, &[], &mut bindings)?;
        instance_arguments.extend(ordered_arguments(ctx, &view, &bindings, target)?);
        if whole {
            instance_arguments.extend(self.mutability_arguments(
                ctx,
                &declared,
                &mut bindings,
                target,
            )?);
        }
        self.enqueue(ctx, target, bindings, instance_arguments)
    }

    /// Name the call of the nested body `target` whose leading `arguments`
    /// apply its generator to the binders in scope where it is declared (an
    /// inflated function type's callee) as that generator under the
    /// instance they spell ([`Self::nested_generator`]), its own arguments
    /// left for the call to bind.
    pub(super) fn apply_nested_generator(
        &mut self,
        ctx: &Context,
        owner: &str,
        target: &mut SymbolRef,
        arguments: &mut Vec<PayloadTyArg>,
    ) -> Result<(), MonoError> {
        let scope = self.nested_application_scope(ctx, target)?;
        let scoped = scope.inputs.len();
        if arguments.len() < scoped {
            return Err(self.error(
                Some(owner),
                format!(
                    "call of `{target}` binds {} of its {scoped} enclosing binders",
                    arguments.len(),
                ),
            ));
        }
        let own = arguments.split_off(scoped);
        let enclosing = self.enclosing_arguments(ctx, &std::mem::replace(arguments, own))?;
        let bound = self.bound_enclosing_arguments(ctx, owner, target, &scope, &enclosing)?;
        let (bindings, instance_arguments) = self.nested_bindings(ctx, target, &bound, false)?;
        *target = SymbolRef::new(self.nested_generator(ctx, target, bindings, &instance_arguments));
        Ok(())
    }

    /// The bindings of the binders `scope` in scope where the nested body
    /// `target` is declared to the closed arguments `arguments` its value
    /// applies its generator to ([`Self::function_value_instance`]).
    fn bound_enclosing_arguments(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
        scope: &GeneratorType,
        arguments: &[PayloadTyArg],
    ) -> Result<Bindings, MonoError> {
        let mut bound = self.base_bindings();
        let scope = DeclaredParams::new(ctx, scope);
        for (param, argument) in scope.params().iter().zip(arguments) {
            match (param.decl, argument) {
                (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                    bind_enclosing_type(ctx, param, *ty, &mut bound);
                }
                // A deferred slot binds nothing, so a read of the binder
                // fails as unresolved.
                (DeclExtra::Value { .. }, argument) if param.leaves_open(ctx, argument) => {}
                (DeclExtra::Value { .. }, argument)
                    if let Some(value) = argument_binding(ctx, argument) =>
                {
                    bound.values.insert(param.reference(), value);
                }
                (DeclExtra::Origin { .. }, _) => {}
                _ => {
                    return Err(self.error(
                        Some(owner),
                        format!(
                            "function value `{target}` binds its enclosing binder `{}` to \
                             `{}`",
                            param.pog.name,
                            source(ctx, argument)
                        ),
                    ));
                }
            }
        }
        Ok(bound)
    }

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
        ctx: &Context,
        target: &str,
        bindings: &Bindings,
        reduced: bool,
    ) -> Result<(Bindings, Vec<PayloadTyArg>), MonoError> {
        let mut bindings = Bindings {
            reduced,
            ..bindings.clone()
        };
        let scope = self.binder_scope(ctx, target)?;
        let scope = DeclaredParams::new(ctx, &scope);
        // A closure's storage method calls a body declared beside the storage,
        // which no member of the storage encloses. The storage's parameters
        // stand for the binders that body closes over.
        if let Some((owner, _)) = &bindings.self_instance
            && mojito_symbol::symbol::is_closure_storage_name(owner)
        {
            let root = (self.struct_catalog.module())
                .outermost(ctx, target)
                .map_err(|error| unread(ctx, &error))?;
            if closure_storage_of(root) != Some(owner) {
                if let Some(storage) = self.struct_catalog.params(ctx, owner) {
                    let storage = DeclaredParams::new(ctx, &storage);
                    bindings.stand_for(scope.params(), storage.params());
                }
                bindings.self_instance = None;
            }
        }
        if bindings.self_instance.is_none() {
            bindings.self_instance = self.nested_owner_instance(ctx, target, &bindings)?;
        }
        let own = match self.struct_catalog.callee(ctx, target)? {
            Some(callee) => {
                let generic = generator(ctx, callee.signature)?;
                DeclaredParams::new(ctx, &generic)
                    .arguments_params()
                    .count()
            }
            None => 0,
        };
        let inherited = scope.params().len().saturating_sub(own);
        let removed = self.removed_params(target, reduced);
        let mut arguments = scope.params()[..inherited]
            .iter()
            .filter(|param| !param.is_among(&removed))
            .map(|param| {
                let binder = param.reference();
                let argument = match param.decl {
                    DeclExtra::Type { .. } => {
                        bindings.types.get(&binder).copied().map(PayloadTyArg::Ty)
                    }
                    DeclExtra::Value { .. } => {
                        bindings.values.get(&binder).copied().map(PayloadTyArg::Val)
                    }
                    DeclExtra::Origin { .. } => None,
                };
                argument.ok_or_else(|| {
                    self.error(
                        Some(target),
                        format!("nested body reading unresolved parameter `{}`", binder.name),
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        // An enclosing origin's `mut=` binder the body reads keys it too,
        // though the generator scope lists no slot for it.
        let mut enclosing = Vec::new();
        let mut name = target;
        while let Some(outer) = self.enclosing_declaration(ctx, name)? {
            enclosing.push(outer);
            name = outer;
        }
        for name in enclosing.into_iter().rev() {
            let Some(callee) = self.struct_catalog.callee(ctx, name)? else {
                continue;
            };
            let generic = generator(ctx, callee.signature)?;
            for param in DeclaredParams::new(ctx, &generic)
                .mutability_params()
                .filter(|param| !param.is_among(&removed))
            {
                arguments.push(bound_solution(ctx, param, &bindings, target)?);
            }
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
        ctx: &Context,
        target: &str,
        bindings: Bindings,
        arguments: &[PayloadTyArg],
    ) -> String {
        let base = bindings
            .self_instance
            .as_ref()
            .and_then(|(_, ty)| instance_struct(ctx, *ty))
            .and_then(|name| mojito_symbol::symbol::retarget_method_symbol(target, &name))
            .unwrap_or_else(|| target.to_string());
        let generator = instance_symbol(ctx, &base, arguments);
        self.nested_generators
            .insert(generator.clone(), (target.to_string(), bindings));
        generator
    }

    /// Whether the declaration `target` is nested, at any depth, in the
    /// declaration `scope`.
    pub(super) fn nested_within(
        &self,
        ctx: &Context,
        target: &str,
        scope: &str,
    ) -> Result<bool, MonoError> {
        let scope = mojito_symbol::symbol::removed_argument_generator(scope);
        let mut name = target;
        while let Some(enclosing) = self.enclosing_declaration(ctx, name)? {
            if enclosing == scope {
                return Ok(true);
            }
            name = enclosing;
        }
        Ok(false)
    }

    /// The instance of the generic struct whose method the outermost
    /// declaration `target` is nested in is, under `bindings`: `None` when
    /// it is no such method or `bindings` leave a struct parameter unbound.
    fn nested_owner_instance(
        &self,
        ctx: &Context,
        target: &str,
        bindings: &Bindings,
    ) -> Result<Option<(String, TypeHandle)>, MonoError> {
        let root = self
            .struct_catalog
            .module()
            .outermost(ctx, target)
            .map_err(|error| unread(ctx, &error))?;
        let Some((owner, _)) = mojito_symbol::symbol::split_method_symbol(root) else {
            return Ok(None);
        };
        let Some(generic) = self.struct_catalog.params(ctx, owner) else {
            return Ok(None);
        };
        let params = DeclaredParams::new(ctx, &generic);
        if params.instance_params().next().is_none() {
            return Ok(None);
        }
        Ok(owner_instance_ty(ctx, owner, &params, bindings)
            .ok()
            .map(|ty| (owner.to_string(), ty)))
    }

    /// Whether a prefix operator on `ty` calls its declared `dunder`. A
    /// numeric literal's calls it only where the bundled library declares
    /// it: `FloatLiteral` declares no `__pos__`, as upstream's does not, so
    /// `+2.5` keeps the compiler's operator.
    pub(super) fn declares_prefix_dunder(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        dunder: &str,
    ) -> bool {
        declared_operator_receiver(ctx, ty)
            && (!is_numeric_literal(ctx, ty)
                || dyn_cast::<StructType>(ctx, ty).is_some_and(|applied| {
                    self.functions
                        .contains_key(&format!("{}.{dunder}", applied.symbol))
                }))
    }

    /// Whether the instance `name` is of a method taking a receiver.
    fn takes_receiver(&self, ctx: &Context, name: &str) -> Result<bool, MonoError> {
        let Some(&index) = self.instance_names.get(name) else {
            return Ok(false);
        };
        let template = &self.instances[index].0.template;
        let callee = self.struct_catalog.callee(ctx, template)?;
        Ok(callee.is_some_and(|callee| callee.operands.receiver.is_some()))
    }

    /// Whether the declaration `target` is a body nested in another,
    /// whose value names its generator applied to the enclosing instance
    /// ([`Self::function_value_instance`]).
    pub(in crate::native) fn is_nested(
        &self,
        ctx: &Context,
        target: &str,
    ) -> Result<bool, MonoError> {
        Ok(self.enclosing_declaration(ctx, target)?.is_some())
    }

    /// Enqueue the instance of the function value `target` names, a
    /// concrete body reached through no call, and return its symbol: `None`
    /// for a generic or still-symbolic body, left for the call sites that
    /// bind it.
    fn enqueue_function_value(
        &mut self,
        ctx: &Context,
        target: &str,
    ) -> Result<Option<String>, MonoError> {
        if !self.functions.contains_key(target) || self.reads_parameters(ctx, target)? {
            return Ok(None);
        }
        self.enqueue(ctx, target, self.base_bindings(), Vec::new())
            .map(Some)
    }

    /// Name the instance the concrete body `target` of a function value
    /// is, enqueued so the reachable graph carries the compiled target the
    /// thunk will call. A body nested in the instance already names its own
    /// ([`Self::name_nested_body`]). A generic nested `def` is no body of
    /// its own: each call site binding its parameters enqueues an instance.
    pub(super) fn name_reached_body(
        &mut self,
        ctx: &Context,
        target: &mut SymbolRef,
    ) -> Result<(), MonoError> {
        if let Some(instance) = self.enqueue_function_value(ctx, target)? {
            *target = SymbolRef::new(instance);
        }
        Ok(())
    }

    /// Name the instance each function symbol within the constant `value` (an
    /// `OptionalReg` of a function, frozen, or a pack of callables' static
    /// array) names, as upstream's `concretizeSymbolsWithin` replaces each
    /// within an attribute.
    pub(super) fn name_value_symbols(
        &mut self,
        ctx: &Context,
        owner: &str,
        value: ParamKey,
    ) -> Result<ParamKey, MonoError> {
        value.map_func_symbols(ctx, &mut |target, arguments| {
            let named = if !arguments.is_empty() || self.is_nested(ctx, target)? {
                self.function_value_instance(ctx, owner, target, arguments, None)?
            } else {
                self.enqueue_function_value(ctx, target)?
                    .unwrap_or_else(|| target.to_string())
            };
            Ok((named, Vec::new()))
        })
    }

    /// Declare each struct instance the work `types` holds reaches, each
    /// type beside whether a value of it is held, the last first. A failure
    /// answers the work left beside it, the failing type on top, for a
    /// retry a blocker forced (the seam's `closing`) to resume from.
    pub(super) fn discover_struct_stack(
        &mut self,
        ctx: &mut Context,
        owner: &str,
        mut types: DiscoveryWork,
    ) -> Result<(), (MonoError, DiscoveryWork)> {
        while let Some((ty, held)) = types.pop() {
            let depth = types.len();
            if let Err(error) = self.discover_struct_type(ctx, owner, ty, held, &mut types) {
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
        ctx: &mut Context,
        owner: &str,
        ty: TypeHandle,
        held: bool,
        types: &mut DiscoveryWork,
    ) -> Result<(), MonoError> {
        let name = declared_struct(ctx, ty).map(|applied| applied.symbol.clone());
        if name.is_some() && !self.discovered_types.insert(ty) {
            return Ok(());
        }
        let holds_nested = held && name.is_none();
        types.extend(
            nested_types(ctx, ty)
                .into_iter()
                .map(|nested| (nested, holds_nested)),
        );
        if is_string_literal(ctx, ty)
            || vector(ctx, ty).is_some_and(|vector| known(ctx, &vector).is_some())
        {
            self.declare_table_instance(ctx, owner, ty)?;
        }
        let Some(name) = name else {
            return Ok(());
        };
        let template_name = nominal_template(&name);
        let Some(template) = self.struct_catalog.op(template_name) else {
            return Ok(());
        };
        let declared = template.fields(ctx);
        // A static method being run at compile time may be what a field
        // type of its own struct applies (`SIMD[dt, Self.width()]`): the
        // struct is declared by the body that uses it, once the method
        // has run. A struct whose field types are closed lays out now,
        // for the method to construct it. A method that removed its
        // struct's parameters is named off the template. An `__init__`
        // being run constructs the struct, which is declared for it, and
        // a method taking `self` reads a value of it, which is laid out.
        if declared
            .iter()
            .any(|(_, ty)| is_elaborated_parametric(ctx, *ty))
            && self.runs_static_of(ctx, &[&name, template_name])?
        {
            self.discovered_types.remove(&ty);
            return Ok(());
        }
        let Some(bindings) = self.struct_bindings(ctx, owner, ty)? else {
            return Ok(());
        };
        // A field type may apply a function to the struct's parameters
        // (`SIMD[dt, h(Self.n)]`): the application is demanded as a
        // body's is, and the fields are closed again.
        let fields = loop {
            self.applications.pending.borrow_mut().clear();
            let fields = declared
                .iter()
                .map(|(field, ty)| Ok((field.clone(), close_field(ctx, *ty, &bindings)?)))
                .collect::<Result<Vec<_>, MonoError>>();
            if !self.answer_pending(ctx, owner, &bindings)? {
                break self.erased_layout(
                    ctx,
                    owner,
                    (template_name, &declared),
                    &bindings,
                    fields,
                );
            }
        };
        // An erased instance no value holds needs no layout, as upstream
        // lays out no pointee; one a value reaches later lays out then.
        let fields = match fields {
            Err(_) if !held => {
                self.discovered_types.remove(&ty);
                return Ok(());
            }
            fields => fields?,
        };
        if let Some(existing) = self.output_struct(&name) {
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
            let existing = existing.fields(ctx);
            if !fields_equivalent(ctx, &existing, &fields) {
                return Err(self.error(
                    Some(owner),
                    format!(
                        "struct instance `{name}` has conflicting field \
                         substitutions (instance identity collision): {} versus {}",
                        spelled_fields(ctx, &existing),
                        spelled_fields(ctx, &fields)
                    ),
                ));
            }
            return Ok(());
        }
        types.extend(fields.iter().map(|(_, ty)| (*ty, true)));
        self.declare_output_struct(ctx, template, &name, &fields, &bindings)
    }

    /// Whether a static method of a struct of `names` is being run at compile
    /// time.
    fn runs_static_of(&self, ctx: &Context, names: &[&str]) -> Result<bool, MonoError> {
        for demanded in &self.demand_stack {
            if !mojito_symbol::symbol::is_initializer_symbol(demanded)
                && mojito_symbol::symbol::split_method_symbol(demanded)
                    .is_some_and(|(instance, _)| names.contains(&instance))
                && !self.takes_receiver(ctx, demanded)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Declare the instance the closed `SIMD` type or the literal type of
    /// known text `ty` names ([`member_table_name`]), unless it is declared:
    /// upstream's `SIMD[dt, n]` and `StringLiteral[value]` are struct
    /// instances, whose fields and witness tables a backend reads from a
    /// value's type. The member instances already filed under its name join
    /// its table then, each text's its own.
    fn declare_table_instance(
        &mut self,
        ctx: &mut Context,
        owner: &str,
        ty: TypeHandle,
    ) -> Result<(), MonoError> {
        let Some(name) = member_table_name(ctx, ty) else {
            return Ok(());
        };
        if self.output_struct_positions.contains_key(name.as_str()) {
            return Ok(());
        }
        let Some((symbol, arguments)) = dyn_cast::<StructType>(ctx, ty)
            .map(|applied| (applied.symbol.clone(), applied.args.clone()))
        else {
            return Ok(());
        };
        let Some(template) = self.struct_catalog.op(&symbol) else {
            return Ok(());
        };
        let mut bindings = self.base_bindings();
        self.bind_struct(ctx, &symbol, &arguments, &mut bindings)
            .map_err(|e| {
                self.error(
                    Some(owner),
                    format!("monomorphizing struct `{symbol}`: {e}"),
                )
            })?;
        // A `SIMD`'s storage is upstream's `!pop.simd<width, dtype>`, which
        // `Self._mlir_type` denotes.
        let storage = vector(ctx, ty)
            .map(|SimdType { width, dtype }| SimdType::get(ctx, width, dtype).into());
        let fields = template
            .fields(ctx)
            .into_iter()
            .map(|(field, ty)| {
                let closed = close_field(ctx, ty, &bindings);
                let closed = match storage {
                    Some(storage) => closed
                        .ok()
                        .filter(|closed| !is_elaborated_parametric(ctx, *closed))
                        .unwrap_or(storage),
                    None => closed?,
                };
                Ok((field, closed))
            })
            .collect::<Result<Vec<_>, MonoError>>()?;
        self.declare_output_struct(ctx, template, &name, &fields, &bindings)
    }

    /// The `fields` of an instance of the struct `template` under `bindings`,
    /// closed from the `declared` ones. An erased instance
    /// (`Box[_REMOVED_ARG]`) lays out only where no field reads an erased
    /// argument; one that does fails explicitly, since the instance taking it
    /// removed a parameter its layout needs.
    fn erased_layout(
        &self,
        ctx: &Context,
        owner: &str,
        (template, declared): (&str, &[(String, TypeHandle)]),
        bindings: &Bindings,
        fields: Result<Vec<(String, TypeHandle)>, MonoError>,
    ) -> Result<Vec<(String, TypeHandle)>, MonoError> {
        if bindings.removed.is_empty() {
            return fields;
        }
        if fields.as_ref().is_ok_and(|fields| {
            !fields
                .iter()
                .any(|(_, ty)| is_elaborated_parametric(ctx, *ty))
        }) {
            return fields;
        }
        let named: HashSet<ParamRef> = declared
            .iter()
            .filter_map(|(_, ty)| parameter_references(ctx, &PayloadTyArg::Ty(*ty)).ok())
            .flatten()
            .filter_map(|binder| binder.reference().ok())
            .collect();
        match bindings
            .removed
            .iter()
            .find(|binder| named.contains(binder))
        {
            Some(binder) => Err(self.error(
                Some(owner),
                format!(
                    "`{template}` lays out parameter `{}`, which `{owner}` removed",
                    binder.name
                ),
            )),
            None => fields,
        }
    }

    /// Enqueue the lifecycle members of what an instance of `owner` tears
    /// down, copies, and moves (`demands`) without naming a member
    /// ([`Self::demand_lifecycle_members`]); `types`, the types the instance
    /// holds, name the structs a symbolic teardown, copy, or move demands
    /// every member of.
    pub(super) fn enqueue_lifecycle_demands(
        &mut self,
        ctx: &Context,
        owner: &str,
        demands: [LifecycleDemand; 3],
        mut types: Vec<TypeHandle>,
    ) -> Result<(), MonoError> {
        let mut named = Vec::new();
        if demands.iter().any(|demand| demand.symbolic) {
            while let Some(ty) = types.pop() {
                types.extend(nested_types(ctx, ty));
                if declared_struct(ctx, ty).is_some() {
                    named.push(ty);
                }
            }
        }
        for demand in demands {
            let LifecycleDemand {
                member: method,
                mut structs,
                symbolic,
            } = demand;
            if symbolic {
                structs.extend(&named);
            }
            let mut seen = HashSet::new();
            for ty in structs {
                if !seen.insert(ty) {
                    continue;
                }
                let Some(applied) = declared_struct(ctx, ty) else {
                    continue;
                };
                let template = nominal_template(&applied.symbol);
                let Some(bindings) = self.struct_bindings(ctx, owner, ty)? else {
                    continue;
                };
                if method != "__deinit__"
                    && self.keeps_an_erased_parameter(ctx, &applied, &bindings, method)
                {
                    continue;
                }
                self.enqueue_struct_members(ctx, template, &bindings, method)?;
            }
        }
        Ok(())
    }

    /// The generator the instance `instance` is of, or `instance` itself where
    /// it is a generator's own name, as a call reads it: a clone without its
    /// unused arguments is its generator's.
    pub(in crate::native) fn template_callee(
        &self,
        ctx: &Context,
        instance: &str,
    ) -> Result<Option<&Callee>, MonoError> {
        let template = self.instance_template(instance);
        let generator = mojito_symbol::symbol::removed_argument_generator(template);
        self.struct_catalog.callee(ctx, generator)
    }

    /// The template the instance `instance` is of, or `instance` itself
    /// where it is a template's own name.
    pub(in crate::native) fn instance_template<'n>(&'n self, instance: &'n str) -> &'n str {
        self.instance_names
            .get(instance)
            .map_or(instance, |&index| self.instances[index].0.template.as_str())
    }

    /// Whether copying a value of the instance type `ty` runs no code: as the
    /// source declarations answer, or, for a struct instance, as its laid-out
    /// declaration's `IsTriviallyCopyable` row holds.
    pub(super) fn instance_copy_runs_no_code(
        &self,
        ctx: &Context,
        ty: TypeHandle,
    ) -> mojito_dialect::pliron::result::Result<bool> {
        Ok(
            self.is_declared_trivial(ctx, ty, TrivialLifecycle::Copyable)
                || self.struct_catalog.info().copy_runs_no_code(ctx, ty)?,
        )
    }

    /// Whether the declared struct instance `ty` names answers the predicate of
    /// `lifecycle` (`IsTriviallyCopyable`) yes.
    pub(super) fn is_declared_trivial(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        lifecycle: TrivialLifecycle,
    ) -> bool {
        declared_struct(ctx, ty)
            .and_then(|applied| self.output_struct(&applied.symbol))
            .and_then(|instance| instance.conformance(ctx, trivial_predicate_spelling(lifecycle)))
            .is_some_and(|conditions| {
                matches!(conditions.as_slice(), [condition]
                    if *condition.get(ctx) == ConstraintPayload::Bool(true))
            })
    }

    /// The op of the struct instance `name`, when one is declared.
    pub(super) fn output_struct(&self, name: &str) -> Option<StructDeclOp> {
        let position = *self.output_struct_positions.get(name)?;
        Some(self.output_structs[position])
    }

    /// The one `member` instance of the struct instance `ty`, `None` when it
    /// has none, or when it is a copy or move constructor keeping a
    /// parameter `ty` erased, which no generator copying or moving it
    /// demands ([`Self::enqueue_lifecycle_demands`]).
    pub(super) fn lifecycle_instance(
        &mut self,
        ctx: &Context,
        owner: &str,
        ty: TypeHandle,
        member: &str,
    ) -> Result<Option<String>, MonoError> {
        let Some(applied) = declared_struct(ctx, ty) else {
            return Ok(None);
        };
        let Some(bindings) = self.struct_bindings(ctx, owner, ty)? else {
            return Ok(None);
        };
        let template = nominal_template(&applied.symbol);
        if member != "__deinit__"
            && self.keeps_an_erased_parameter(ctx, &applied, &bindings, member)
        {
            return Ok(None);
        }
        let instances = self.enqueue_struct_members(ctx, template, &bindings, member)?;
        Ok(match instances.as_slice() {
            [instance] => Some(instance.clone()),
            _ => None,
        })
    }

    /// Whether an overload of `method` of the struct instance `applied` keeps
    /// a parameter of its struct that the instance, bound by `bindings`, erased
    /// or binds to a type erasing an argument.
    fn keeps_an_erased_parameter(
        &self,
        ctx: &Context,
        applied: &StructType,
        bindings: &Bindings,
        method: &str,
    ) -> bool {
        let template_name = nominal_template(&applied.symbol);
        let Some(generic) = self.struct_catalog.params(ctx, template_name) else {
            return false;
        };
        let erased: Vec<ParamId> = DeclaredParams::new(ctx, &generic)
            .aligned(&applied.args)
            .into_iter()
            .filter(|(param, argument)| {
                let removes = |binder: &ParamRef| param.is_among(std::slice::from_ref(&binder.id));
                !param.is_origin()
                    && (bindings.removed.iter().any(removes)
                        || matches!(argument, PayloadTyArg::Ty(argument)
                            if erases_an_argument(ctx, *argument)))
            })
            .map(|(param, _)| param.param_id())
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
    pub(super) fn struct_bindings(
        &self,
        ctx: &Context,
        owner: &str,
        ty: TypeHandle,
    ) -> Result<Option<Bindings>, MonoError> {
        let Some(applied) = declared_struct(ctx, ty) else {
            return Ok(None);
        };
        let (name, arguments) = (applied.symbol.as_str(), &applied.args);
        let template_name = nominal_template(name);
        let Some(generic) = self.struct_catalog.params(ctx, template_name) else {
            return Ok(None);
        };
        let params = DeclaredParams::new(ctx, &generic);
        let view = params.argument_view();
        // An instance applied element by element binds its lone pack to
        // every argument, of which the empty tuple has none.
        let elementwise = name != template_name && view.sole_type_pack(ctx).is_some();
        if arguments.len() < view.params().len() && !elementwise {
            return Ok(None);
        }
        let mut bindings = self.base_bindings();
        bind_application(ctx, &params, arguments, &mut bindings).map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing struct `{template_name}`: {e}"),
            )
        })?;
        if name != template_name {
            bindings.self_instance = Some((template_name.to_string(), ty));
        }
        Ok(Some(bindings))
    }

    /// Bind the parameters of the struct `name` to `arguments`
    /// ([`bind_application`]); a struct declaring none binds nothing.
    pub(super) fn bind_struct(
        &self,
        ctx: &Context,
        name: &str,
        arguments: &[PayloadTyArg],
        bindings: &mut Bindings,
    ) -> Result<(), String> {
        self.struct_catalog
            .params(ctx, name)
            .map_or(Ok(()), |generic| {
                bind_application(
                    ctx,
                    &DeclaredParams::new(ctx, &generic),
                    arguments,
                    bindings,
                )
            })
    }

    /// Enqueue the members `{template_name}.{method}` the struct instance
    /// `bindings` binds has, each overload its arguments determine and its
    /// `where` clause does not disprove, and give the instance of each.
    fn enqueue_struct_members(
        &mut self,
        ctx: &Context,
        template_name: &str,
        bindings: &Bindings,
        method: &str,
    ) -> Result<Vec<String>, MonoError> {
        let mut enqueued = Vec::new();
        let catalog = Rc::clone(&self.struct_catalog);
        let Some(owner) = catalog.params(ctx, template_name) else {
            return Ok(enqueued);
        };
        let owner = DeclaredParams::new(ctx, &owner).argument_view();
        for candidate in self.functions.family(&format!("{template_name}.{method}")) {
            let Some(callee) = catalog.callee(ctx, &candidate)? else {
                continue;
            };
            // An unspecialized variadic overload cannot be instantiated
            // without a call-site arity; those sites enqueue it.
            if arity_keyed_variadic(ctx, &callee.operands) {
                continue;
            }
            let generic = generator(ctx, callee.signature)?;
            let own = DeclaredParams::new(ctx, &generic).argument_view();
            let covered = if bindings.self_instance.is_some() {
                owner.restated_by(&own)
            } else {
                0
            };
            let Ok(arguments) = self.own_arguments(ctx, &own.past(covered), bindings, &candidate)
            else {
                continue;
            };
            // A member whose `where` clause the instance disproves
            // is not part of it. A constructor whose clause stays
            // undecided waits for the call site that reaches it;
            // lowering composes the copy/move/deinit names itself,
            // so those join the instance unless disproven.
            match self.availability(ctx, callee.signature, bindings) {
                Availability::Proven => {}
                Availability::Undecided if method != "__init__" => {}
                Availability::Disproven(_) | Availability::Undecided => continue,
            }
            enqueued.push(self.enqueue(ctx, &candidate, bindings.clone(), arguments)?);
        }
        Ok(enqueued)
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

/// The comparison operator whose dunder `method` is.
pub(super) fn comparison_of_dunder(method: &str) -> Option<mojito_ast::ast::InfixOp> {
    use mojito_ast::ast::InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    [Eq, Ne, Lt, Le, Gt, Ge]
        .into_iter()
        .find(|op| op.dunder() == Some(method))
}

/// Whether `signature` collects a variadic parameter whose element count a
/// call site keys (`var *values: T`), rather than a runtime pack or a tuple.
fn arity_keyed_variadic(ctx: &Context, signature: &CalleeSignature) -> bool {
    signature
        .collector
        .is_some_and(|collector| literal_elements(ctx, collector.ty).is_none())
}

/// The pass statistics of a finished elaboration: every instance minted under
/// a name other than its template's is a generator instance. `sizes` holds
/// the instructions and the blocks of each instance's template body, and
/// `output` those of each function of the output.
pub(super) fn elaboration_counts(
    instances: &[(InstanceKey, String)],
    sizes: &HashMap<String, (usize, usize)>,
    output: &HashMap<String, (usize, usize)>,
) -> ElaborationCounts {
    let mut generators: BTreeMap<&str, GeneratorCount> = BTreeMap::new();
    for (key, name) in instances {
        if *name == key.template || !output.contains_key(name.as_str()) {
            continue;
        }
        let row = generators.entry(key.template.as_str()).or_insert_with(|| {
            let (template_instructions, template_blocks) =
                sizes.get(&key.template).copied().unwrap_or_default();
            GeneratorCount {
                template: key.template.clone(),
                template_instructions,
                template_blocks,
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
    counts.recount(output);
    counts
}

/// Whether `arg` is a type naming an instance of the struct `owner`.
fn names_instance_of(ctx: &Context, arg: ParamKey, owner: &str) -> bool {
    as_type(ctx, arg)
        .and_then(|ty| declared_struct(ctx, ty))
        .is_some_and(|applied| nominal_template(&applied.symbol) == owner)
}

/// Whether a binary operator on a `ty` left operand calls its declared
/// operator method. A pointer's arithmetic is still the checker's rule
/// (R2501), lowered as the builtin operator over a normalized index.
pub(super) fn declared_operator_receiver(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<StructType>(ctx, ty) && !holds_reference(ctx, ty)
}

/// Bind the enclosing type parameter `param` to `ty`: a type pack's list binder whole ([`super::unify::bind_pack`]),
/// as a callee's own pack binds, so a pack read in the nested body
/// (`len(Ts)`) folds.
fn bind_enclosing_type(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    ty: TypeHandle,
    bindings: &mut Bindings,
) {
    let binder = param.reference();
    if param.is_type_pack()
        && let Some(elements) = pack_elements(ctx, ty)
    {
        bind_pack(ctx, &binder, &elements, bindings);
    } else {
        bindings.types.insert(binder, ty);
    }
}

/// The closure storage the body `symbol` is a method of, if it is one.
fn closure_storage_of(symbol: &str) -> Option<&str> {
    mojito_symbol::symbol::split_method_symbol(symbol)
        .map(|(owner, _)| owner)
        .filter(|owner| mojito_symbol::symbol::is_closure_storage_name(owner))
}

/// The name of the struct `ty` applies other than `SIMD`.
fn instance_struct(ctx: &Context, ty: TypeHandle) -> Option<String> {
    dyn_cast::<StructType>(ctx, ty)
        .map(|applied| applied.symbol.clone())
        .filter(|name| *name != LangItem::Simd.linked())
}

/// The names and types of `fields`, as a diagnostic spells them.
fn spelled_fields(ctx: &Context, fields: &[(String, TypeHandle)]) -> String {
    let spelled = fields
        .iter()
        .map(|(name, ty)| format!("{name}: {}", source(ctx, *ty)));
    format!("({})", spelled.collect::<Vec<_>>().join(", "))
}
