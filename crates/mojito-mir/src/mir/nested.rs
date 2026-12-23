//! The MIR lifting of a body's nested declarations and their closure
//! storages, over the analysis `mojito_ir::closures` makes of them and
//! what the declaration pass declared each
//! (`mojito_ir::declare::nested`).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ir::closures::{ForwardedArgument, forwarded_reference};
use mojito_ir::declare::nested::{nested_binders, nested_defaults};
use mojito_ir::storage_binders::StorageBinders;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;

// --- Nested `def` (closure) lifting -----------------------------------------

/// Lower a function body (`name` its registered/mangled name) plus every nested
/// `def` it defines, pushing the function and each lifted nested function into
/// `out`. A liftable nested `def` takes the symbol the check gave it
/// (`name$inner` for one `name` declares), and its closure's storage
/// struct as its leading parameter, or, for a body without storage, its
/// captured enclosing locals as leading reference parameters (R1946); a
/// nested `def` we can't lift stays a clean `Unsupported` at execution.
pub(super) struct FunctionLowering<'a> {
    pub(super) checked: &'a mojito_checked::checked::CheckedProgram,
    pub(super) name: &'a str,
    pub(super) parameter_names: &'a [String],
    pub(super) parameter_types: Vec<Ty>,
    /// The enclosing struct's binders, then the function's own.
    pub(super) enclosing_binders: EnclosingBinders,
    pub(super) owned_parameters: Vec<bool>,
    pub(super) reference_parameters: Vec<bool>,
    /// Per parameter, the receiver counted, the binder a `ref`
    /// parameter's handle is as mutable as: the origin binder its clause
    /// names, a bare `ref`'s implicit `x_is_origin` among them.
    pub(super) handle_binders: Vec<Option<mojito_types::origin::Mutability>>,
    pub(super) returns_reference: bool,
    /// Checked return type and raising contract of the declaration.
    pub(super) ret_ty: Ty,
    pub(super) raises: bool,
    pub(super) error_ty: Option<Ty>,
    /// The `out` argument the function's result is: a declared `out`
    /// parameter, or an initializer's `out self`. Its slot follows the
    /// parameters.
    pub(super) named_result: Option<&'a str>,
    /// Whether the result is the `out self` of an initializer, which a
    /// `return value` initializes.
    pub(super) receiver_result: bool,
    /// How the named result is passed: [`ResultConvention::Slot`] for the
    /// trailing `byref_result` parameter
    /// ([`MirFunctionDeclaration::byref_result`]); otherwise every exit
    /// returns its value.
    pub(super) result_convention: ResultConvention,
    /// The body's statement nodes, which HIR lowers and nested discovery
    /// walks.
    pub(super) statements: &'a [CheckedStmtId],
    /// An expression thunk's returned value, which HIR lowers after
    /// `body`.
    pub(super) returned: Option<CheckedNodeId>,
    pub(super) overloads: &'a std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    /// The nested `def`s of the declaration a lifted expression is lifted
    /// from, which it calls directly, as the pin's compile-time expression
    /// names `outer::inner` over the enclosing parameters
    /// ([`mojito_ir::closures::thunk_callables`]). Empty for any other body.
    pub(super) callables: &'a HashMap<mojito_types::origin::OwnerId, NestedInfo>,
}

pub(super) fn lower_fn_nested(
    request: FunctionLowering<'_>,
    out: &mut Vec<(String, MirFunction)>,
    declarations: &MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let FunctionLowering {
        checked,
        name,
        parameter_names: param_names,
        parameter_types: param_types,
        enclosing_binders,
        owned_parameters: owned_params,
        reference_parameters: ref_params,
        handle_binders,
        returns_reference,
        ret_ty,
        raises,
        error_ty,
        named_result,
        receiver_result,
        result_convention,
        statements,
        returned,
        overloads,
        callables,
    } = request;
    let byref_result = result_convention == ResultConvention::Slot;
    let start = out.len();
    let children = analyze_root_children(checked, statements, returned);
    let registry = scope_registry(&children, callables, invariant_errors);

    let cfg = returned.map_or_else(
        || Cfg::build_checked_fn(checked, param_names, statements),
        |value| Cfg::build_checked_thunk(checked, param_names, statements, value),
    );
    // A frame's declaration types its parameter and named result slots; a
    // named result holds the declared result type whether or not the body
    // assigns it whole.
    let mut declared: HashMap<VarId, Ty> = param_types
        .iter()
        .enumerate()
        .map(|(slot, ty)| (slot as VarId, ty.clone()))
        .collect();
    if let Some(slot) =
        named_result.and_then(|result| cfg.vars.iter().position(|candidate| candidate == result))
    {
        declared.insert(slot as VarId, ret_ty.clone());
    }
    // A function lifted for one expression computes the bindings its
    // prologue holds.
    let thunks = if returned.is_some() {
        ComptimeThunks::of_expression(name)
    } else {
        body_thunks(&cfg, name, &enclosing_binders, invariant_errors)
    };
    let mut f = lower_cfg_nested(
        &cfg,
        declared,
        &registry,
        overloads,
        returns_reference,
        &ref_params,
        &handle_binders,
        &owned_params,
        &CaptureSlots::default(),
        &enclosing_binders,
        &thunks,
        raises.then(|| error_ty.clone().unwrap_or_else(Ty::error)),
        returned.map(|_| ret_ty.clone()),
    );
    lower_thunks(
        (&thunks, &registry),
        (checked, overloads),
        out,
        declarations,
        invariant_errors,
    );
    f.n_params = param_types.len() + usize::from(byref_result && named_result.is_some());
    for (slot, ty) in param_types.into_iter().enumerate() {
        f.var_tys.entry(slot as VarId).or_insert(ty);
    }
    if receiver_result {
        initialize_receiver_returns(&mut f);
    }
    if let Some(result) = named_result.filter(|_| !byref_result) {
        materialize_named_result_return(&mut f, result);
    }
    out.push((name.to_string(), f));

    let mut moved = HashSet::new();
    for child in children {
        moved.extend(lower_nested_node(
            checked,
            child,
            overloads,
            out,
            declarations,
            invariant_errors,
            Enclosing {
                registry: &registry,
                binders: &enclosing_binders,
            },
        ));
    }
    follow_moved_contracts(&moved, &mut out[start..], declarations);
}

/// Give each call of `functions` that carries its callee's argument view,
/// as an artifact before MIR 1.204 writes it, its callee's whole declared
/// list: a method call's or subscript's declared target's, an indirect
/// call's or a `def[...]` bound's generic contract's.
pub(super) fn upgrade_call_parameter_lists(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) {
    fn widen(param_decls: &mut Vec<ParamDecl>, declared: Option<&[ParamDecl]>) {
        if let Some(declared) = declared
            && *ParamDecl::argument_view(declared) == **param_decls
        {
            *param_decls = declared.to_vec();
        }
    }
    fn generic_contract(ty: Option<&Ty>) -> Option<&[ParamDecl]> {
        match ty.map(|ty| receiver_value_ty(ty).kind()) {
            Some(TyKind::GenericFunc(generic)) => Some(&generic.decls),
            Some(TyKind::Param {
                callable_bound: Some(bound),
                ..
            }) => generic_contract(Some(bound)),
            _ => None,
        }
    }
    fn upgrade(block: &mut MirBlock, function: &MirFunction, declarations: &MirDeclarations) {
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                upgrade(region, function, declarations);
            }
            match &mut **instruction {
                MirInstr::MethodCall {
                    recv,
                    resolved: Some(callee),
                    param_decls,
                    ..
                } => widen(
                    param_decls,
                    declarations
                        .function(callee)
                        .map(|declaration| declaration.param_decls.as_slice())
                        .or_else(|| generic_contract(function.reg_types.get(&recv.0))),
                ),
                MirInstr::CallIndirect {
                    callee,
                    param_decls,
                    ..
                } => widen(
                    param_decls,
                    generic_contract(function.reg_types.get(&callee.0)),
                ),
                instruction => {
                    if let Some(call) = instruction_subscript_call_mut(instruction) {
                        let declared = declarations
                            .function(&call.target)
                            .map(|declaration| declaration.param_decls.as_slice());
                        widen(&mut call.param_decls, declared);
                    }
                }
            }
        }
    }
    for (_, function) in functions.iter_mut() {
        let mut body = std::mem::take(&mut function.body);
        upgrade(&mut body, function, declarations);
        function.body = body;
    }
}

/// Give each call of `functions` whose `instantiated_args` bind its
/// callee's argument view, as an artifact before MIR 1.205 writes them, a
/// value for every declared parameter: each origin binder's left unbound
/// and each `mut=` binder's its origin's static mutability, or deferred to
/// the elaborated call ([`ParamDecl::place_origins`]), as an older call
/// solved neither.
pub(super) fn upgrade_instantiated_arguments(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) {
    fn widen(arguments: &mut Vec<TyArg>, declared: &[ParamDecl]) {
        if !arguments.is_empty()
            && arguments.len() != declared.len()
            && arguments.len() == ParamDecl::argument_binders(declared).count()
        {
            *arguments = ParamDecl::place_origins(declared, arguments.drain(..), []);
        }
    }
    fn upgrade(block: &mut MirBlock, declarations: &MirDeclarations) {
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                upgrade(region, declarations);
            }
            match &mut **instruction {
                MirInstr::Call {
                    func,
                    instantiated_args,
                    ..
                } => {
                    if let Some(declaration) = declarations.function(&func.0) {
                        widen(instantiated_args, &declaration.param_decls);
                    }
                }
                MirInstr::MethodCall {
                    param_decls,
                    instantiated_args,
                    ..
                }
                | MirInstr::CallIndirect {
                    param_decls,
                    instantiated_args,
                    ..
                } => widen(instantiated_args, param_decls),
                _ => {}
            }
        }
    }
    for (_, function) in functions.iter_mut() {
        upgrade(&mut function.body, declarations);
    }
}

/// Move the references `functions`, those lowered under the closure
/// storage `storage`, make to the enclosing binders it names to the
/// struct's own, as upstream's `liftClosure` replaces them once the body is
/// emitted: every type and parameter expression, and one to a parameter
/// such a binder types. Their declarations took that form before any body
/// (`mojito_ir::declare::nested`), and the storages declared among them
/// moved theirs already. The storage type the enclosing body spells keeps
/// the enclosing binders as its arguments.
fn own_storage_binders(
    storage: &ClosureStorage,
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) {
    let mut binders = StorageBinders::new(&storage.param_decls, &storage.parameters);
    binders.retype(
        functions
            .iter()
            .filter_map(|(name, _)| declarations.function(name))
            .flat_map(|declaration| {
                declaration
                    .param_decls
                    .iter()
                    .chain(&declaration.region_binders)
            }),
    );
    for (_, function) in functions {
        let Ok(()) = crate::mir::visit::walk_function_mut(&mut binders, function);
    }
}

/// Copy into each method call in `functions` of one of the `moved`
/// declarations that declaration's compile-time parameters, which a call
/// carries as its callee declares them.
fn follow_moved_contracts(
    moved: &HashSet<String>,
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) {
    fn follow(block: &mut MirBlock, moved: &HashSet<String>, declarations: &MirDeclarations) {
        for instruction in &mut block.instrs {
            if let MirInstr::MethodCall {
                resolved: Some(callee),
                param_decls,
                ..
            } = &mut **instruction
                && moved.contains(callee.as_str())
                && let Some(declaration) = declarations.function(callee)
            {
                param_decls.clone_from(&declaration.param_decls);
            }
            for region in instruction_regions_mut(instruction) {
                follow(region, moved, declarations);
            }
        }
    }
    if moved.is_empty() {
        return;
    }
    for (_, function) in functions {
        follow(&mut function.body, moved, declarations);
    }
}

impl crate::mir::visit::MutTypeVisitor for StorageBinders {
    type Error = std::convert::Infallible;

    fn visit_ty(&mut self, ty: &mut Ty, _: crate::mir::visit::TySite) -> Result<(), Self::Error> {
        *ty = self.moved(ty);
        Ok(())
    }

    fn visit_ty_arg(&mut self, arg: &mut TyArg) -> Result<(), Self::Error> {
        self.move_ty_arg(arg);
        Ok(())
    }

    fn visit_variant_alternatives(
        &mut self,
        alternatives: &mut Vec<Ty>,
    ) -> Result<(), Self::Error> {
        for ty in alternatives {
            *ty = self.moved(ty);
        }
        Ok(())
    }

    fn visit_variant_index(
        &mut self,
        index: &mut mojito_types::types::VariantIndex,
    ) -> Result<(), Self::Error> {
        self.move_variant_index(index);
        Ok(())
    }

    fn visit_field_index(
        &mut self,
        index: &mut mojito_types::types::FieldIndex,
    ) -> Result<(), Self::Error> {
        self.move_field_index(index);
        Ok(())
    }

    fn visit_field_step(&mut self, step: &mut Proj, _: Option<&Ty>) -> Result<(), Self::Error> {
        if let Proj::FieldAt(index) = step {
            *index = self.moved_expr(index);
        }
        Ok(())
    }

    fn visit_lane_mask(
        &mut self,
        mask: &mut mojito_types::types::LaneMask,
    ) -> Result<(), Self::Error> {
        self.move_lane_mask(mask);
        Ok(())
    }

    fn visit_param_arg(
        &mut self,
        arg: &mut MirParamArg,
        _: crate::mir::visit::ParamArgSite,
    ) -> Result<(), Self::Error> {
        self.move_param_arg(arg);
        Ok(())
    }

    fn visit_param_decls(
        &mut self,
        decls: &mut [ParamDecl],
        _: crate::mir::visit::ParamDeclSite,
    ) -> Result<(), Self::Error> {
        self.move_decls(decls);
        Ok(())
    }

    fn visit_constant(&mut self, constant: &mut Const) -> Result<(), Self::Error> {
        self.move_constant(constant);
        Ok(())
    }

    fn visit_param_ref(
        &mut self,
        param: &mut mojito_types::param_expr::ParamRef,
    ) -> Result<(), Self::Error> {
        self.move_param_ref(param);
        Ok(())
    }

    fn visit_sequence(
        &mut self,
        source: &mut mojito_checked::checked::ComptimeSequence,
    ) -> Result<(), Self::Error> {
        self.move_sequence(source);
        Ok(())
    }
}

/// Lower the members synthesized for `storage`, the storage struct of the
/// closure `node` ([`mojito_ir::declare::nested`] declares each): its
/// fieldwise `__init__`, then its lifecycle members
/// ([`ClosureStorage::lifecycle_members`]). The members' ops are at the
/// closure's declaration, as `checked` locates it.
fn lower_storage_members(
    checked: &mojito_checked::checked::CheckedProgram,
    (storage, node): (&ClosureStorage, &NestedNode),
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let location = checked
        .tables()
        .statement(node.node)
        .map(|statement| statement.location().without_syntax());
    let frame = (
        storage.declared.name.as_str(),
        storage.param_decls.as_slice(),
        location.as_ref(),
    );
    let mut byref_result = |member: &str| {
        declared_frame(
            declarations,
            &format!("{}.{member}", storage.declared.name),
            invariant_errors,
        )
        .map(MirFunctionDeclaration::byref_result)
    };
    if let Some(byref_result) = byref_result("__init__") {
        let parameters = storage.initializer_parameters(&node.captures);
        lower_fieldwise_members(frame, &parameters, byref_result, functions);
    }
    for &member in storage.lifecycle_members() {
        if let Some(byref_result) = byref_result(member.member()) {
            lower_synthesized_member(frame, &storage.fields, member, byref_result, functions);
        }
    }
}

/// Push upstream's `__call__` witness of the closure storage `storage`
/// (`emitStorageCallWitness`): an always-inline method forwarding every
/// argument to the storage's method, as `declarations` declares it, and
/// returning its result, its signature the method's, defaults included, so
/// a `f.__call__(x)` leaving an argument out fills it as `f(x)` does, and so
/// the storage conforms to its closure trait and a call through a value of
/// it devirtualizes to the witness. `parameters` are the method's own
/// parameter slots, its receiver aside, in slot order, each with its name,
/// slot type, and convention: a `*args` or `**kwargs` collector forwards
/// whole as the collector of the method's call, a parameter the check
/// judged by-address (`CheckedClosureStorage::parameters_by_address`)
/// forwards its slot's address, and a reference result is returned as the
/// reference the call produces. A generic closure's
/// witness takes the method's parameters and forwards them as its own.
/// The call writes its receiver (`writes_self`) when the body writes a
/// `var` capture of the storage.
fn lower_storage_call_witness(
    storage: &ClosureStorage,
    parameters: &[(String, Ty, Option<ArgConvention>)],
    writes_self: bool,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &MirDeclarations,
) {
    let Some(method) = declarations.function(&storage.method) else {
        return;
    };
    let symbol = format!("{}.__call__", storage.declared.name);
    let mut reg_types = HashMap::new();
    let mut register = |ty: &Ty| {
        let reg = Reg(reg_types.len() as u32);
        reg_types.insert(reg.0, ty.clone());
        reg
    };
    let root = |var: usize, ty: &Ty| MirPlace::root(var as VarId, Some(ty.clone()));
    let mut instrs = Vec::new();
    let mut forward = |var: usize, ty: &Ty, forwarded: ForwardedArgument| match forwarded {
        ForwardedArgument::Owned => {
            let dest = register(ty);
            instrs.push(MirInstr::UseVar {
                dest,
                var: var as VarId,
                mode: UseMode::Forward,
                constructor: None,
            });
            dest
        }
        ForwardedArgument::Address(mutability) => {
            let place = root(var, ty);
            let handle = crate::mir::mir_place_handle_ty(&place, false, Some(mutability))
                .unwrap_or_else(Ty::error);
            let dest = register(&handle);
            instrs.push(MirInstr::MakeRef { dest, place });
            dest
        }
        ForwardedArgument::Value => {
            let dest = register(ty);
            instrs.push(MirInstr::LoadPlace {
                dest,
                place: root(var, ty),
            });
            dest
        }
    };
    let recv = forward(0, &storage.ty, storage.forwarded_receiver());
    let mut args = Vec::new();
    let mut spread = None;
    for (index, (_, ty, convention)) in parameters.iter().enumerate() {
        let var = index + 1;
        // Every parameter forwards at its slot of the method's layout, the
        // positional collector as the spread pack and the `**kwargs`
        // collector as the forwarded one.
        if method.slot_parameter(var) == mojito_checked::declaration::SlotParameter::Variadic {
            spread = Some(args.len());
        }
        args.push(forward(
            var,
            ty,
            storage.forwarded_argument(index, *convention),
        ));
    }
    // The method's reference result, as the witness returns it.
    let reference = forwarded_reference(method);
    let dest = register(&reference.clone().map_or_else(
        || method.ret_ty.clone(),
        |reference| TyKind::Ref(reference).into(),
    ));
    let error_ty = method.error_ty.clone().unwrap_or_else(Ty::error);
    // The witness's error slot follows `self` and the method's parameters,
    // and the call raises into it.
    let error_slot = (parameters.len() + 1) as VarId;
    let raises = method.raises.then(|| Raises {
        ty: error_ty.clone(),
        flag: register(&Ty::bool()),
        error: ErrorSlot::Var(error_slot),
    });
    instrs.push(MirInstr::MethodCall {
        dest,
        recv,
        method: method_name(method),
        resolved: Some(SymbolRef::new(method.lowered_name.clone())),
        raises: raises.clone(),
        reference_result: reference.map(Box::new),
        result_adapter: None,
        args,
        recv_writes: writes_self,
        receiver_convention: None,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: method.param_decls.clone(),
        instantiated_args: method
            .argument_binders()
            .map(ParamDecl::own_argument)
            .collect(),
        spread,
        refined_bound: None,
    });
    if let Some(raises) = &raises {
        let region = |instrs, term| Box::new(MirBlock { instrs, term });
        instrs.push(MirInstr::If {
            results: Vec::new(),
            cond: raises.flag,
            then: region(
                vec![
                    MirInstr::MarkInitialized {
                        place: root(error_slot as usize, &error_ty),
                    }
                    .into(),
                ],
                MirTerm::ErrorReturn,
            ),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: region(Vec::new(), MirTerm::Yield(Vec::new())),
        });
    }
    let returned = (method.ret_ty != TyKind::None).then_some(dest);
    let param_types: Vec<Ty> = std::iter::once(storage.ty.clone())
        .chain(parameters.iter().map(|(_, ty, _)| ty.clone()))
        .collect();
    let n_params = param_types.len();
    let error_slot = method.raises.then_some(error_slot);
    let mut var_tys: HashMap<VarId, Ty> = param_types
        .into_iter()
        .enumerate()
        .map(|(var, ty)| (var as VarId, ty))
        .collect();
    var_tys.extend(error_slot.map(|slot| (slot, error_ty)));
    functions.push((
        symbol,
        MirFunction {
            body: MirBlock {
                instrs: unlocated(instrs),
                term: MirTerm::Return(returned),
            },
            n_regs: reg_types.len() as u32,
            n_vars: n_params + usize::from(error_slot.is_some()),
            var_names: std::iter::once("self".to_string())
                .chain(parameters.iter().map(|(name, ..)| name.clone()))
                .chain(error_slot.map(|_| "$error".to_string()))
                .collect(),
            n_params,
            var_tys,
            reg_types,
            error_slot: error_slot.map(ErrorSlot::Var),
            ..MirFunction::default()
        },
    ));
}

/// The source name of the closure method `method`, its symbol's last
/// segment.
fn method_name(method: &mojito_checked::declaration::FunctionDeclaration) -> String {
    mojito_symbol::symbol::split_method_symbol(&method.lowered_name)
        .map_or_else(|| method.lowered_name.clone(), |(_, name)| name.to_string())
}

/// The declaration a nested function is lowered inside: the nested `def`s
/// registered in its scope and the binders in scope there.
#[derive(Clone, Copy)]
struct Enclosing<'a> {
    registry: &'a HashMap<mojito_types::origin::OwnerId, NestedInfo>,
    binders: &'a EnclosingBinders,
}

/// Lower the closure `node`, nested in the body of `enclosing`, against
/// its declaration: its storage's members, the function each evaluated
/// default lifts, the storage's `__call__`, its lifted body, and what that
/// body nests. Returns the functions whose declarations a storage's
/// binders moved, whose call sites [`follow_moved_contracts`] updates.
fn lower_nested_node(
    checked: &mojito_checked::checked::CheckedProgram,
    node: NestedNode,
    overloads: &std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    out: &mut Vec<(String, MirFunction)>,
    declarations: &MirDeclarations,
    invariant_errors: &mut Vec<String>,
    enclosing: Enclosing<'_>,
) -> Vec<String> {
    let start = out.len();
    let def = def_of(checked, node.node);
    let dparams = &def.params;
    let signature = &def.signature;
    let info = enclosing.registry.get(&node.binding);
    let storage = info.and_then(|info| info.storage.clone());
    // A body that is its storage's method is lowered under the method's
    // symbol, and the declarations nested in it are named under it, as
    // those of an ordinary method are.
    let mangled = &info.map_or_else(|| node.mangled.clone(), |info| info.mangled.clone());
    let Some(result) =
        declared_frame(declarations, mangled, invariant_errors).map(DeclaredResult::of)
    else {
        return Vec::new();
    };
    let enclosing_binders = &nested_binders(enclosing.binders, &node, signature);
    let registry = scope_registry(&node.children, enclosing.registry, invariant_errors);
    let captures = &node.captures;
    if let Some(storage) = &storage {
        lower_storage_members(
            checked,
            (storage, &node),
            out,
            declarations,
            invariant_errors,
        );
    }
    let (capture_types, capture_writes) = capture_parameters(captures, enclosing.registry);
    let named_result = dparams
        .iter()
        .find(|parameter| matches!(parameter.convention, Some(ArgConvention::Out)));
    let caller_params: Vec<_> = dparams
        .iter()
        .enumerate()
        .filter(|(_, parameter)| !matches!(parameter.convention, Some(ArgConvention::Out)))
        .collect();
    // A body with storage takes it as its one leading `read` parameter,
    // as upstream's lifted method takes `self`, and holds its captures in
    // frame locals; a body without storage takes each capture as a
    // leading reference parameter (R1946).
    let capture_names: Vec<String> = captures
        .iter()
        .map(|capture| capture.name.clone())
        .collect();
    let (mut names, mut ptys) = match &storage {
        Some(storage) => {
            let (names, types, _) = storage_parameter(storage, captures);
            (names, types)
        }
        None => (capture_names.clone(), capture_types),
    };
    let leading = names.len();
    names.extend(
        caller_params
            .iter()
            .map(|(_, parameter)| parameter.name.clone()),
    );
    if let Some(result) = named_result {
        names.push(result.name.clone());
    }
    let capture_locals = names.len();
    if storage.is_some() {
        names.extend(capture_names);
    }
    ptys.extend(caller_params.iter().map(|(param, p)| {
        mojito_ir::declare::body_parameter_ty(
            p,
            parameter_ty(signature, *param),
            declarations.collectors.decls(),
        )
    }));
    // A lifted invocation only borrows its storage or its captures; it
    // must neither destroy nor duplicate them on each call.
    let mut owned2: Vec<bool> = vec![false; leading];
    owned2.extend(
        caller_params
            .iter()
            .map(|(_, parameter)| is_owned(&parameter.convention)),
    );
    // A capture without storage is `mut` (its final value is written back
    // to the enclosing variable); a storage is read.
    let mut refp2: Vec<bool> = vec![storage.is_none(); leading];
    refp2.extend(
        caller_params
            .iter()
            .map(|(_, parameter)| is_ref(&parameter.convention)),
    );
    let regular: Vec<_> = dparams
        .iter()
        .enumerate()
        .filter(|(_, parameter)| {
            parameter.kind == ParamKind::Regular
                && !matches!(parameter.convention, Some(ArgConvention::Out))
        })
        .collect();
    for default in nested_defaults(checked, (mangled, &node), enclosing_binders)
        .into_iter()
        .flatten()
    {
        if let ParameterDefault::Evaluated(thunk) = default {
            lower_default_thunk(checked, &thunk, out, declarations, invariant_errors);
        }
    }
    if let Some(storage) = &storage {
        let parameters: Vec<_> = caller_params
            .iter()
            .zip(&ptys[leading..])
            .map(|((_, parameter), ty)| (parameter.name.clone(), ty.clone(), parameter.convention))
            .collect();
        let writes_self = captures
            .iter()
            .any(|capture| capture.kind == mojito_ast::ast::CaptureKind::Move);
        lower_storage_call_witness(storage, &parameters, writes_self, out, declarations);
    }
    let immutable_captures = shadowed_captures(captures, &capture_writes);
    let ncfg = Cfg::build_checked_fn_with_captures(checked, &names, immutable_captures, &def.body);
    // Every lifted slot takes its checker-owned storage type. In particular,
    // an intermediate closure may only forward a captured sibling closure to
    // a descendant, so no op in its body declares that callable type.
    let declared: HashMap<VarId, Ty> = ptys
        .iter()
        .enumerate()
        .map(|(slot, ty)| (slot as VarId, ty.clone()))
        .collect();
    let capture_slots = CaptureSlots::of(
        captures,
        storage.as_ref(),
        if storage.is_some() { capture_locals } else { 0 },
        checked
            .tables()
            .statement(node.node)
            .expect("a nested def names a node of its tables")
            .location(),
    );
    // The error type the body raises is spelled over the enclosing binders,
    // as its other types are until they move.
    let effect = signature.effect.clone().unwrap_or_default();
    let handle_binders =
        nested_handle_binders(leading, &caller_params, &regular, &effect.ref_arguments);
    let thunks = body_thunks(&ncfg, mangled, enclosing_binders, invariant_errors);
    let mut nf = lower_cfg_nested(
        &ncfg,
        declared,
        &registry,
        overloads,
        result.returns_reference,
        &refp2,
        &handle_binders,
        &owned2,
        &capture_slots,
        enclosing_binders,
        &thunks,
        result
            .raises
            .then(|| effect.error.unwrap_or_else(Ty::error)),
        None,
    );
    lower_thunks(
        (&thunks, &registry),
        (checked, overloads),
        out,
        declarations,
        invariant_errors,
    );
    nf.n_params = ptys.len();
    for (slot, ty) in ptys.into_iter().enumerate() {
        nf.var_tys.entry(slot as VarId).or_insert(ty);
    }
    if let Some(result) = named_result {
        materialize_named_result_return(&mut nf, &result.name);
    }
    out.push((mangled.clone(), nf));
    let mut moved = Vec::new();
    for child in node.children {
        moved.extend(lower_nested_node(
            checked,
            child,
            overloads,
            out,
            declarations,
            invariant_errors,
            Enclosing {
                registry: &registry,
                binders: enclosing_binders,
            },
        ));
    }
    if let Some(storage) = storage.filter(|storage| !storage.param_decls.is_empty()) {
        if storage.moves_binders() {
            own_storage_binders(&storage, &mut out[start..], declarations);
        }
        moved.extend(out[start..].iter().map(|(name, _)| name.clone()));
    }
    moved
}

/// Return the named `out` result at every exit that returns nothing else:
/// the result is transferred to the caller, so no destructor runs on it
/// here, and it is forwarded, running no move initializer, as upstream's
/// result slot is the result: a `__moveinit__` returning its `out self`
/// calls no `__moveinit__`. The exits are the function's own blocks' and those of the region
/// ops among them, never a `try` part's.
fn materialize_named_result_return(function: &mut MirFunction, result: &str) {
    let slot = function
        .var_names
        .iter()
        .position(|name| name == result)
        .expect("named result was seeded into the function variables") as VarId;
    let mut blocks = std::mem::take(&mut function.body);
    materialize_named_result_exits(&mut blocks, slot, &mut function.n_regs);
    function.body = blocks;
}

/// Make each `return value` exit of an initializer store the value into
/// its `out self` and return nothing, as `self = value; return` does:
/// upstream's `return` in an initializer stores into the result. The exits
/// are the function's own blocks' and those of the region ops among them,
/// never a `try` part's.
fn initialize_receiver_returns(function: &mut MirFunction) {
    let receiver = function
        .var_names
        .iter()
        .position(|name| name == "self")
        .expect("an initializer's `out self` follows its parameters") as VarId;
    initialize_receiver_exits(&mut function.body, receiver);
}

fn initialize_receiver_exits(block: &mut MirBlock, receiver: VarId) {
    for instruction in &mut block.instrs {
        if !matches!(&mut **instruction, MirInstr::Try { .. }) {
            for region in instruction_regions_mut(instruction) {
                initialize_receiver_exits(region, receiver);
            }
        }
    }
    if let MirTerm::Return(Some(value)) = block.term {
        block.instrs.push(
            MirInstr::DefVar {
                var: receiver,
                src: value,
                binding_ty: None,
                in_place: false,
            }
            .into(),
        );
        block.term = MirTerm::Return(None);
    }
}

fn materialize_named_result_exits(block: &mut MirBlock, slot: VarId, n_regs: &mut u32) {
    for instruction in &mut block.instrs {
        if !matches!(&mut **instruction, MirInstr::Try { .. }) {
            for region in instruction_regions_mut(instruction) {
                materialize_named_result_exits(region, slot, n_regs);
            }
        }
    }
    if matches!(block.term, MirTerm::Return(None) | MirTerm::TryYield(_)) {
        let register = Reg(*n_regs);
        *n_regs += 1;
        block.instrs.push(
            MirInstr::UseVar {
                dest: register,
                var: slot,
                mode: UseMode::Forward,
                constructor: None,
            }
            .into(),
        );
        block.term = MirTerm::Return(Some(register));
    }
}

/// Move the origin tail of every struct instance `functions` and
/// `declarations` spell, as an artifact before MIR 1.206 writes them after
/// the instance's type and value arguments, to its binders' positions
/// ([`ParamDecl::place_origins`]), as the struct's declared list orders
/// them.
pub(super) fn upgrade_struct_instance_arguments(
    functions: &mut [(String, MirFunction)],
    declarations: &mut MirDeclarations,
) {
    let placing = OriginTails {
        decls: declarations
            .structs
            .iter()
            .filter(|structure| structure.param_decls.iter().any(ParamDecl::is_origin))
            .map(|structure| (structure.name.clone(), structure.param_decls.clone()))
            .collect(),
        in_place: false,
    };
    place_struct_origins(placing, functions, declarations);
}

/// Give every struct instance `functions` and `declarations` spell, as an
/// artifact before MIR 1.209 writes it without its origins' `mut=`
/// arguments, each of them at its binder's position: its origin's static
/// mutability, or the binder's own reference ([`ParamDecl::place_origins`]).
pub(super) fn upgrade_struct_instance_mutability(
    functions: &mut [(String, MirFunction)],
    declarations: &mut MirDeclarations,
) {
    let placing = OriginTails {
        decls: declarations
            .structs
            .iter()
            .filter(|structure| {
                structure
                    .param_decls
                    .iter()
                    .any(|decl| decl.is_origin_mutability_binder(&structure.param_decls))
            })
            .map(|structure| (structure.name.clone(), structure.param_decls.clone()))
            .collect(),
        in_place: true,
    };
    place_struct_origins(placing, functions, declarations);
}

/// Give each member body `functions` and `declarations` hold of a struct
/// declaring parameters, as an artifact before MIR 1.213 spells its owner
/// bare, that owner at every declared parameter
/// ([`ParamDecl::self_arguments`]): upstream's `Self`, which a member's
/// receiver and every own-type spelling in its body now carry. A nested
/// body is its enclosing member's.
pub(super) fn upgrade_bare_owner_spellings(
    functions: &mut [(String, MirFunction)],
    declarations: &mut MirDeclarations,
) {
    let owner_self = |name: &str, declarations: &MirDeclarations| {
        let mut root = name;
        while let Some(enclosing) = declarations
            .function(root)
            .and_then(|declaration| declaration.enclosing.as_deref())
        {
            root = enclosing;
        }
        let (owner, _) = mojito_symbol::symbol::split_method_symbol(root)?;
        let structure = declarations.structure(owner)?;
        (!structure.param_decls.is_empty()).then(|| BareOwner {
            name: owner.to_string(),
            spelled: ParamDecl::self_arguments(&structure.param_decls),
        })
    };
    for (name, function) in functions.iter_mut() {
        if let Some(owner) = owner_self(name, declarations) {
            let Ok(()) = crate::mir::visit::walk_function_mut(&mut Rewriting(owner), function);
        }
    }
    let owners: Vec<_> = declarations
        .functions
        .iter()
        .map(|function| owner_self(&function.lowered_name, declarations))
        .collect();
    for (function, owner) in declarations.functions.iter_mut().zip(owners) {
        if let Some(owner) = owner {
            Rewriting(owner).declared(function);
        }
    }
}

/// Rewrite every struct instance `functions` and `declarations` spell by
/// `placing`.
fn place_struct_origins(
    placing: OriginTails,
    functions: &mut [(String, MirFunction)],
    declarations: &mut MirDeclarations,
) {
    if placing.decls.is_empty() {
        return;
    }
    let mut placing = Rewriting(placing);
    for (_, function) in functions.iter_mut() {
        let Ok(()) = crate::mir::visit::walk_function_mut(&mut placing, function);
    }
    for structure in &mut declarations.structs {
        for (_, field) in &mut structure.fields {
            *field = placing.placed(field);
        }
    }
    for function in &mut declarations.functions {
        placing.declared(function);
    }
}

/// [`upgrade_bare_owner_spellings`]'s rewrite: the owner a member body
/// spells bare, and its arguments at its own parameters.
struct BareOwner {
    name: String,
    spelled: Vec<TyArg>,
}

impl mojito_types::types::TyRewrite for BareOwner {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        ty.kind()
            .as_non_simd_struct()
            .is_some_and(|(name, arguments)| *name == self.name && arguments.is_empty())
            .then(|| {
                ty.reusing(TyKind::Struct(
                    SymbolRef::new(self.name.clone()),
                    self.spelled.clone(),
                ))
            })
    }

    fn expr(
        &mut self,
        expr: &mojito_types::param_expr::ParamExpr,
    ) -> Result<mojito_types::param_expr::ParamExpr, mojito_types::param_expr::ParamError> {
        Ok(expr.clone())
    }

    fn visits_closed(&self) -> bool {
        true
    }
}

/// A body's and a declaration's types rewritten by the [`TyRewrite`]
/// `R`: an upgrade of an older artifact's struct spellings.
///
/// [`TyRewrite`]: mojito_types::types::TyRewrite
pub(super) struct Rewriting<R>(pub(super) R);

impl<R: mojito_types::types::TyRewrite> Rewriting<R> {
    fn placed(&mut self, ty: &Ty) -> Ty {
        mojito_types::types::rewrite_ty(ty, &mut self.0).unwrap_or_else(|_| ty.clone())
    }

    /// Rewrite each type `function`'s declaration spells.
    fn declared(&mut self, function: &mut MirFunctionDeclaration) {
        for ty in function
            .param_types
            .iter_mut()
            .chain(&mut function.variadic)
            .chain(&mut function.kw_variadic)
            .chain(std::iter::once(&mut function.ret_ty))
            .chain(&mut function.error_ty)
        {
            *ty = self.placed(ty);
        }
    }
}

/// [`upgrade_struct_instance_arguments`]'s and
/// [`upgrade_struct_instance_mutability`]'s rewrite: the declared list of
/// each struct it rewrites the instances of.
struct OriginTails {
    decls: HashMap<String, Vec<ParamDecl>>,
    /// Whether the instances hold their origins in place, and lack only
    /// their `mut=` arguments, rather than as a tail.
    in_place: bool,
}

impl OriginTails {
    fn placed(&mut self, ty: &Ty) -> Ty {
        mojito_types::types::rewrite_ty(ty, self).unwrap_or_else(|_| ty.clone())
    }

    fn placed_argument(&mut self, argument: &TyArg) -> TyArg {
        match argument {
            TyArg::Ty(ty) => TyArg::Ty(self.placed(ty)),
            other => other.clone(),
        }
    }
}

impl mojito_types::types::TyRewrite for OriginTails {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let (name, arguments) = ty.kind().as_non_simd_struct()?;
        let arguments: Vec<TyArg> = arguments
            .iter()
            .map(|argument| self.placed_argument(argument))
            .collect();
        let placed = match self.decls.get(name.as_str()) {
            Some(decls)
                if !arguments.is_empty()
                    && if self.in_place {
                        arguments.len() + ParamDecl::mutability_binders(decls).count()
                            == decls.len()
                    } else {
                        arguments
                            .iter()
                            .skip_while(|argument| !matches!(argument, TyArg::Origin(..)))
                            .all(|argument| matches!(argument, TyArg::Origin(..)))
                    } =>
            {
                let (view, tail): (Vec<TyArg>, Vec<TyArg>) = arguments
                    .into_iter()
                    .partition(|argument| !matches!(argument, TyArg::Origin(..)));
                ParamDecl::place_origins(
                    decls,
                    view,
                    tail.into_iter().filter_map(|argument| match argument {
                        TyArg::Origin(origin, ..) => Some(origin),
                        _ => None,
                    }),
                )
            }
            _ => arguments,
        };
        Some(ty.reusing(TyKind::Struct(name.clone(), placed)))
    }

    fn expr(
        &mut self,
        expr: &mojito_types::param_expr::ParamExpr,
    ) -> Result<mojito_types::param_expr::ParamExpr, mojito_types::param_expr::ParamError> {
        Ok(expr.clone())
    }

    fn visits_closed(&self) -> bool {
        true
    }
}

impl<R: mojito_types::types::TyRewrite> crate::mir::visit::MutTypeVisitor for Rewriting<R> {
    type Error = std::convert::Infallible;

    fn visit_ty(&mut self, ty: &mut Ty, _: crate::mir::visit::TySite) -> Result<(), Self::Error> {
        *ty = self.placed(ty);
        Ok(())
    }

    fn visit_ty_arg(&mut self, arg: &mut TyArg) -> Result<(), Self::Error> {
        if let TyArg::Ty(ty) = arg {
            *ty = self.placed(ty);
        }
        Ok(())
    }

    fn visit_variant_alternatives(
        &mut self,
        alternatives: &mut Vec<Ty>,
    ) -> Result<(), Self::Error> {
        for ty in alternatives {
            *ty = self.placed(ty);
        }
        Ok(())
    }

    fn visit_variant_index(
        &mut self,
        _: &mut mojito_types::types::VariantIndex,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_field_index(
        &mut self,
        _: &mut mojito_types::types::FieldIndex,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_field_step(&mut self, _: &mut Proj, _: Option<&Ty>) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_lane_mask(
        &mut self,
        _: &mut mojito_types::types::LaneMask,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_param_arg(
        &mut self,
        _: &mut MirParamArg,
        _: crate::mir::visit::ParamArgSite,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_param_decls(
        &mut self,
        _: &mut [ParamDecl],
        _: crate::mir::visit::ParamDeclSite,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_constant(&mut self, _: &mut Const) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_param_ref(
        &mut self,
        _: &mut mojito_types::param_expr::ParamRef,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_sequence(
        &mut self,
        _: &mut mojito_checked::checked::ComptimeSequence,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}
