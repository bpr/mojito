//! The declarations a body nests.
//!
//! They are its nested `def`s and lambdas, each capturing one's storage
//! struct with its members, and the functions lifted for its compile-time
//! expressions, with what each declares in turn.
//!
//! Upstream resolves a closure's signature and declares its storage struct
//! before it emits the body, and once the body is emitted `liftClosure`
//! moves what the storage holds to the storage's own parameters. Here the
//! declarations take that form at once ([`own_storage_binders`]), and the
//! bodies move to it once they are emitted.
//!
//! A closure whose storage the check recorded no uses for, and a
//! compile-time expression its application does not declare, are declared
//! no further: the body's emission reports each.

use std::collections::HashMap;

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind};
use mojito_ast::call::{effective_keyword_only_index, regular_marker_index};
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::Seam;
use mojito_checked::checked::{CheckedDef, CheckedProgram, CheckedSignature, CheckedStmtId};
use mojito_dialect::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, ResultConvention, StructConformance,
    StructDeclaration, Witness, WitnessTable,
};
use mojito_dialect::declarations::Declarations;
use mojito_symbol::symbol::MODULE_INITIALIZER;
use mojito_types::origin::{CallableEnvironment, Mutability, Origin, OwnerId, RefTy};
use mojito_types::types::{AddressSpaceSlot, FuncTy, GenericConstraint, Ty, TyKind};

use super::{
    DefaultSite, LiftedThunk, ParameterDefault, checked_or_record, declared_argument_ty,
    error_or_record, fieldwise_declaration, runtime_variadic_index, synthesized_declaration,
};
use crate::binders::EnclosingBinders;
use crate::closure_analysis::{
    ClosureStorage, NestedCapture, NestedInfo, NestedNode, analyze_root_children,
    capture_parameters, def_of, scope_registry, thunk_callables,
};
use crate::comptime_thunks::ComptimeThunks;
use crate::storage_binders::StorageBinders;

/// The binders in scope of the nested declaration `node`, declared where
/// `enclosing` are: those, the indices of the `comptime for` loops around
/// it, and its own.
pub fn nested_binders(
    enclosing: &EnclosingBinders,
    node: &NestedNode,
    signature: &CheckedSignature,
) -> EnclosingBinders {
    enclosing
        .with_loops(&node.loop_indices)
        .with(signature.argument_binders())
}

/// The default of each regular parameter of the nested declaration `node`,
/// lifted as `symbol` over `binders` ([`nested_binders`]), `None` for one
/// without.
///
/// # Errors
///
/// Those of [`ParameterDefault::of`], one per parameter.
pub fn nested_defaults(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    (symbol, node): (&str, &NestedNode),
    binders: &EnclosingBinders,
) -> Vec<Result<Option<ParameterDefault>, String>> {
    let def = def_of(checked, node.node);
    regular_parameters(def)
        .enumerate()
        .map(|(position, (index, parameter))| {
            let ty = argument_ty(seam, &def.signature, index, position);
            let ty = ty.map(|ty| seam.handle(&ty?)).transpose()?;
            let site = DefaultSite {
                checked,
                owner: symbol,
                parameter: &parameter.name,
                default: node.default(index),
                binders,
                ty,
            };
            ParameterDefault::of(seam, site)
        })
        .collect()
}

/// Declare what the body of the function `name` nests, its statements
/// `statements`, over the `binders` in scope there: the function each of
/// its compile-time expressions lifts, then each `def` and lambda.
pub(super) fn declare_body(
    seam: &Seam<'_>,
    (checked, name, statements): (&CheckedProgram, &str, &[CheckedStmtId]),
    binders: &EnclosingBinders,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let ctx = seam.ctx();
    let children = analyze_root_children(ctx, checked, statements, None);
    let registry = scope_registry(ctx, &children, &HashMap::new(), &mut Vec::new());
    let scope = Scope {
        name,
        binders,
        registry: &registry,
    };
    declare_thunks(
        seam,
        (checked, statements),
        scope,
        declarations,
        invariant_errors,
    );
    for child in &children {
        declare_nested(
            seam,
            (checked, child),
            scope,
            declarations,
            invariant_errors,
        );
    }
}

/// Declare the function each compile-time expression of `statements`, at
/// module scope, lifts, which is all a module body has declared.
pub(super) fn declare_module_thunks(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    statements: &[CheckedStmtId],
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let scope = Scope {
        name: MODULE_INITIALIZER,
        binders: &EnclosingBinders::default(),
        registry: &HashMap::new(),
    };
    declare_thunks(
        seam,
        (checked, statements),
        scope,
        declarations,
        invariant_errors,
    );
}

/// Declare the function `thunk` lifted for one expression, and the lambdas
/// the expression declares, which may call the nested `def`s `callables`.
pub(super) fn declare_thunk(
    seam: &Seam<'_>,
    (checked, thunk): (&CheckedProgram, &LiftedThunk),
    callables: &HashMap<OwnerId, NestedInfo>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    declarations
        .functions
        .push(thunk.declaration(seam, invariant_errors));
    let ctx = seam.ctx();
    let children = analyze_root_children(ctx, checked, &[], Some(thunk.node));
    let registry = scope_registry(ctx, &children, callables, &mut Vec::new());
    let scope = Scope {
        name: &thunk.name,
        binders: &thunk.binders,
        registry: &registry,
    };
    for child in &children {
        declare_nested(
            seam,
            (checked, child),
            scope,
            declarations,
            invariant_errors,
        );
    }
}

/// The body a declaration is nested in: its symbol, the binders in scope
/// there, and the closures it registers.
#[derive(Clone, Copy)]
struct Scope<'a> {
    name: &'a str,
    binders: &'a EnclosingBinders,
    registry: &'a HashMap<OwnerId, NestedInfo>,
}

/// Each parameter of `def` a call binds by position or name, with its
/// index among them all.
fn regular_parameters(
    def: &CheckedDef,
) -> impl Iterator<Item = (usize, &mojito_checked::checked::CheckedFnParam)> {
    def.params.iter().enumerate().filter(|(_, parameter)| {
        parameter.kind == ParamKind::Regular && !parameter.is_named_result()
    })
}

/// The type `signature` declares its parameter `index`, the regular one at
/// `position`, at, as a declaration holds it; `None` where the check recorded
/// none.
fn argument_ty(
    seam: &Seam<'_>,
    signature: &CheckedSignature,
    index: usize,
    position: usize,
) -> Option<Result<Ty, String>> {
    let reference = signature
        .effect
        .as_ref()
        .and_then(|effect| effect.ref_arguments.get(position).cloned().flatten());
    let ty = seam.ty(*signature.param(index)?);
    Some(ty.map(|ty| declared_argument_ty(ty, reference)))
}

/// Declare the function each compile-time expression of `statements`, the
/// body of `scope`, lifts. One the check named is its first owner's.
fn declare_thunks(
    seam: &Seam<'_>,
    (checked, statements): (&CheckedProgram, &[CheckedStmtId]),
    scope: Scope<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let thunks = ComptimeThunks::declared(
        seam.ctx(),
        checked.tables(),
        statements,
        scope.name,
        scope.binders,
    )
    .unwrap_or_default();
    if thunks.is_empty() {
        return;
    }
    let callables = thunk_callables(scope.registry);
    for thunk in &thunks {
        if !declarations
            .functions
            .iter()
            .any(|declared| declared.lowered_name == thunk.name)
        {
            declare_thunk(
                seam,
                (checked, thunk),
                &callables,
                declarations,
                invariant_errors,
            );
        }
    }
}

/// Declare the closure `node`, nested in the body of `scope`: its storage
/// and the storage's members when it has one ([`declare_storage`]), the
/// function each evaluated default lifts, its lifted body, which is the
/// storage's method, the storage's `__call__` ([`declare_call_witness`]),
/// and what the body nests.
fn declare_nested(
    seam: &Seam<'_>,
    (checked, node): (&CheckedProgram, &NestedNode),
    scope: Scope<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let def = def_of(checked, node.node);
    let info = scope.registry.get(&node.binding);
    let storage = info.and_then(|info| info.storage.as_ref());
    let symbol = info.map_or(&node.mangled, |info| &info.mangled);
    let binders = nested_binders(scope.binders, node, &def.signature);
    let from = Declared::at(declarations);
    if let Some(storage) = storage {
        declare_storage(
            seam,
            storage,
            &node.captures,
            declarations,
            invariant_errors,
        );
    }
    let defaults: Vec<_> = nested_defaults(seam, checked, (symbol, node), &binders)
        .into_iter()
        .map(|default| {
            default.unwrap_or_else(|error| {
                invariant_errors.push(format!("a parameter default of '{symbol}': {error}"));
                None
            })
        })
        .collect();
    for default in defaults.iter().flatten() {
        if let ParameterDefault::Evaluated(thunk) = default {
            declare_thunk(
                seam,
                (checked, thunk),
                &HashMap::new(),
                declarations,
                invariant_errors,
            );
        }
    }
    let declaration = nested_declaration(
        seam,
        (symbol, def),
        (node, defaults),
        scope,
        invariant_errors,
    );
    declarations.functions.push(declaration);
    if let Some(storage) = storage {
        declare_call_witness(storage, declarations);
    }
    let registry = scope_registry(seam.ctx(), &node.children, scope.registry, &mut Vec::new());
    let inner = Scope {
        name: symbol,
        binders: &binders,
        registry: &registry,
    };
    declare_thunks(
        seam,
        (checked, &def.body),
        inner,
        declarations,
        invariant_errors,
    );
    for child in &node.children {
        declare_nested(
            seam,
            (checked, child),
            inner,
            declarations,
            invariant_errors,
        );
    }
    if let Some(storage) = storage.filter(|storage| storage.moves_binders()) {
        own_storage_binders(storage, from, declarations);
    }
}

/// The declaration of the lifted body `symbol` of the closure `node`,
/// whose `def` is `def`, nested in the body of `scope`.
///
/// A storage's method lists only its own parameters, its receiver apart,
/// over its storage's binders. Any other body is nested in its enclosing
/// declaration and takes each capture as a leading `ref` argument (R1946),
/// which names its enclosing place, as no binder of the declaration does:
/// its `!lit.ref` is untracked, as mutable as the body writes it.
fn nested_declaration(
    seam: &Seam<'_>,
    (symbol, def): (&str, &CheckedDef),
    (node, defaults): (&NestedNode, Vec<Option<ParameterDefault>>),
    scope: Scope<'_>,
    invariant_errors: &mut Vec<String>,
) -> FunctionDeclaration {
    let CheckedDef {
        name,
        signature,
        params,
        positional_only,
        keyword_only,
        inline,
        ..
    } = def;
    let method = scope
        .registry
        .get(&node.binding)
        .is_some_and(|info| info.storage.is_some());
    let captures: &[NestedCapture] = if method { &[] } else { &node.captures };
    let leading = captures.len();
    let (capture_types, capture_writes) = capture_parameters(seam.ctx(), captures, scope.registry);
    let capture_arguments: Vec<Ty> = capture_types
        .into_iter()
        .zip(capture_writes)
        .zip(captures)
        .map(|((referent, mutable), capture)| {
            Ty::lit_ref(RefTy {
                referent: checked_or_record(
                    seam,
                    Some(referent),
                    &format!("capture '{}' of nested function '{name}'", capture.name),
                    invariant_errors,
                ),
                origin: Origin::Untracked { mutable },
                mutability: Mutability::of(mutable),
                address_space: AddressSpaceSlot::GENERIC,
            })
        })
        .collect();
    let regular: Vec<_> = regular_parameters(def).collect();
    let argument_types: Vec<Ty> = regular
        .iter()
        .enumerate()
        .map(|(position, (index, parameter))| {
            let reference = signature
                .effect
                .as_ref()
                .and_then(|effect| effect.ref_arguments.get(position).cloned().flatten());
            let ty = checked_or_record(
                seam,
                signature.param(*index).copied(),
                &format!("parameter '{}' of nested function '{name}'", parameter.name),
                invariant_errors,
            );
            declared_argument_ty(ty, reference)
        })
        .collect();
    let mut collector = |kind: ParamKind| {
        let index = params.iter().position(|parameter| parameter.kind == kind)?;
        let ty = checked_or_record(
            seam,
            signature.param(index).copied(),
            &format!(
                "parameter '{}' of nested function '{name}'",
                params[index].name
            ),
            invariant_errors,
        );
        Some((index, ty, params[index].convention))
    };
    let variadic = collector(ParamKind::Variadic);
    let kw_variadic = collector(ParamKind::KwVariadic);
    let variadic_index = variadic.as_ref().map(|(index, ..)| *index);
    let effect = signature.effect.clone().unwrap_or_default();
    let description = format!("nested function '{name}'");
    let error_ty = error_or_record(seam, &effect, &description, invariant_errors);
    let ret_ty = signature.result.map_or_else(Ty::none, |result| {
        let description = format!("return type of {description}");
        checked_or_record(seam, Some(result), &description, invariant_errors)
    });
    FunctionDeclaration {
        lowered_name: symbol.to_string(),
        param_names: captures
            .iter()
            .map(|capture| &capture.name)
            .chain(regular.iter().map(|(_, parameter)| &parameter.name))
            .cloned()
            .collect(),
        param_types: capture_arguments
            .into_iter()
            .chain(argument_types)
            .collect(),
        defaults: std::iter::repeat_n(None, leading)
            .chain(
                defaults
                    .into_iter()
                    .map(|default| default.as_ref().map(ParameterDefault::constant)),
            )
            .collect(),
        required: std::iter::repeat_n(true, leading)
            .chain(
                regular
                    .iter()
                    .map(|(_, parameter)| parameter.default.is_none()),
            )
            .collect(),
        variadic_convention: variadic.as_ref().and_then(|(_, _, convention)| *convention),
        variadic: variadic.map(|(_, ty, _)| ty),
        variadic_index: runtime_variadic_index(params, variadic_index).map(|index| leading + index),
        kw_variadic_convention: kw_variadic
            .as_ref()
            .and_then(|(_, _, convention)| *convention),
        kw_variadic: kw_variadic.map(|(_, ty, _)| ty),
        positional_only: regular_marker_index(params, *positional_only)
            .map(|index| leading + index),
        keyword_only: effective_keyword_only_index(params, *keyword_only, variadic_index)
            .map(|index| leading + index),
        param_decls: signature.parameters.clone(),
        has_receiver: method,
        receiver_convention: None,
        param_conventions: std::iter::repeat_n(Some(ArgConvention::Ref), leading)
            .chain(regular.iter().map(|(_, parameter)| parameter.convention))
            .collect(),
        ret_ty,
        returns_reference: effect.returns_reference,
        result_convention: ResultConvention::Direct,
        raises: effect.raises,
        error_ty,
        ref_params: std::iter::repeat_n(true, leading)
            .chain(
                regular
                    .iter()
                    .map(|(_, parameter)| ArgConvention::is_reference(parameter.convention)),
            )
            .collect(),
        receiver_ty: None,
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: (!method).then(|| scope.name.to_string()),
        region_binders: if method {
            Vec::new()
        } else {
            node.region_binders()
        },
        inline: *inline,
        provenance: FunctionProvenance::Source,
    }
}

/// Declare the storage struct `storage` of a closure, whose fields hold
/// `captures`, and its synthesized members.
///
/// The fieldwise `__init__` the closure's declaration calls reads a `var`
/// capture, takes a moved one, and stores a reference to a reference
/// capture's referent, as upstream's `ClosureEmitter` synthesizes it.
/// Unless the storage is trivially register-passable, its fieldwise
/// `__deinit__`, `__moveinit__`, and (when every capture is copyable)
/// `__copyinit__` follow, as upstream's `liftClosure` synthesizes them.
fn declare_storage(
    seam: &Seam<'_>,
    storage: &ClosureStorage,
    captures: &[NestedCapture],
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let name = storage.declared.name.as_str();
    // The storage's initializers are declared before the storage itself,
    // whose register-passability none of them reads.
    let byref_result = declarations.initializer_byref_result(name, false);
    declarations.functions.push(fieldwise_declaration(
        seam,
        (name, &storage.param_decls),
        &storage.initializer_parameters(captures),
        byref_result,
        invariant_errors,
    ));
    let mut structure = storage_declaration(seam, storage, invariant_errors);
    for &member in storage.lifecycle_members() {
        declarations.functions.push(synthesized_declaration(
            name,
            &storage.param_decls,
            member,
            member.is_initializer() && byref_result,
        ));
        structure.record_member(member.member(), &member.symbol(name));
    }
    declarations.structs.push(structure);
}

/// The declaration of the storage struct `storage`, its member table
/// empty.
///
/// Its conformances are upstream's: `Copyable` and `ImplicitlyCopyable` by
/// `allCopyable`, and the `IsTrivially*` markers by triviality.
fn storage_declaration(
    seam: &Seam<'_>,
    storage: &ClosureStorage,
    invariant_errors: &mut Vec<String>,
) -> StructDeclaration {
    let copyable = storage.declared.copyable;
    let trivial = storage.declared.trivially_register_passable();
    let register_passable = storage.declared.register_passable();
    let row = |trait_name: &str, holds: bool| StructConformance {
        trait_name: trait_name.to_string(),
        conditions: holds
            .then_some(GenericConstraint::Bool(true))
            .into_iter()
            .collect(),
    };
    StructDeclaration {
        name: storage.declared.name.clone(),
        module: String::new(),
        fields: storage
            .fields
            .iter()
            .map(|(field, ty)| {
                let description = format!("field '{field}' of '{}'", storage.declared.name);
                let ty = checked_or_record(seam, Some(*ty), &description, invariant_errors);
                (field.clone(), ty)
            })
            .collect(),
        param_decls: storage.param_decls.clone(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: [
            ("Copyable", copyable),
            ("ImplicitlyCopyable", copyable),
            ("Movable", true),
            ("Deinitable", true),
            ("IsTriviallyCopyable", trivial),
            ("IsTriviallyMovable", trivial),
            ("IsTriviallyDeinitable", trivial),
        ]
        .into_iter()
        .map(|(trait_name, holds)| row(trait_name, holds))
        .collect(),
        declared: [
            ("Movable", true),
            ("Deinitable", true),
            ("Copyable", copyable),
            ("ImplicitlyCopyable", copyable),
            (LangItem::TrivialRegisterPassable.linked(), trivial),
            (LangItem::RegisterPassable.linked(), register_passable),
        ]
        .into_iter()
        .filter(|(_, holds)| *holds)
        .map(|(trait_name, holds)| row(trait_name, holds))
        .collect(),
        register_passable: trivial || register_passable,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        witness_tables: Vec::new(),
        members: Vec::new(),
    }
}

/// Declare upstream's `__call__` witness of the closure storage `storage`
/// (`emitStorageCallWitness`): an always-inline method of its method's
/// signature, defaults included, so a `f.__call__(x)` leaving an argument
/// out fills it as `f(x)` does, recorded in the struct's member table and
/// as its conformance to its closure trait, so a call through a value of
/// it devirtualizes to the witness.
fn declare_call_witness(storage: &ClosureStorage, declarations: &mut Declarations) {
    let Some(method) = declarations.function(&storage.method).cloned() else {
        return;
    };
    let symbol = format!("{}.__call__", storage.declared.name);
    if let Some(structure) = declarations
        .structs
        .iter_mut()
        .find(|structure| structure.name == storage.declared.name)
    {
        structure.record_member("__call__", &symbol);
        structure
            .witness_tables
            .extend(closure_trait_witness_table(&method, &symbol));
    }
    declarations.functions.push(FunctionDeclaration {
        lowered_name: symbol,
        inline: InlineLevel::Always,
        provenance: FunctionProvenance::Synthesized,
        enclosing: None,
        ..method
    });
}

/// The storage's conformance to its closure trait, the function type of
/// the closure's `method`: its one requirement, `__call__`, answered by the
/// witness `symbol`, as a declared `def(...)` conformance records it.
fn closure_trait_witness_table(method: &FunctionDeclaration, symbol: &str) -> Option<WitnessTable> {
    let arity = method.param_types.len();
    let closure_trait = Ty::new(TyKind::Func(Box::new(FuncTy {
        environment: CallableEnvironment::Default,
        params: method.value_types(),
        names: method.param_names.clone(),
        ret: method.ret_ty.clone(),
        required: vec![true; arity],
        variadic: method.variadic.clone(),
        variadic_convention: method.variadic_convention,
        kw_variadic: method.kw_variadic.clone(),
        positional_only: None,
        keyword_only: FuncTy::keyword_only_start(method.keyword_only, arity),
        raises: method.raises,
        error: method.error_ty.clone(),
        conventions: method.param_conventions.clone(),
        ref_params: vec![None; arity],
        ref_return: None,
        defaults: None,
    })));
    let requirement = mojito_symbol::symbol::callable_contract_target(&closure_trait)?;
    Some(WitnessTable {
        trait_name: closure_trait.to_string(),
        witnesses: vec![Witness {
            requirement,
            member: symbol.to_string(),
        }],
    })
}

/// How many functions and structs a program had declared where a
/// closure's declarations began.
#[derive(Clone, Copy)]
struct Declared {
    functions: usize,
    structs: usize,
}

impl Declared {
    const fn at(declarations: &Declarations) -> Self {
        Self {
            functions: declarations.functions.len(),
            structs: declarations.structs.len(),
        }
    }
}

/// Declare the enclosing binders the closure storage `storage` names as
/// the struct's own, as upstream's `liftClosure` declares its storage's
/// parameters, reusing their spellings, in everything declared under it,
/// `from` on: each reference to one moves to the struct's binder, a
/// declaration copying one (a synthesized member's, a lifted expression's)
/// declares the struct's instead, and a reference to a binder typed by one
/// is retyped. The storage type the enclosing body spells keeps the
/// enclosing binders as its arguments. The bodies declared here move by the
/// same rule ([`StorageBinders`]) once each is built.
fn own_storage_binders(storage: &ClosureStorage, from: Declared, declarations: &mut Declarations) {
    let mut binders = StorageBinders::new(&storage.param_decls, &storage.parameters);
    let functions = &mut declarations.functions[from.functions..];
    binders.retype(functions.iter().flat_map(|declaration| {
        declaration
            .param_decls
            .iter()
            .chain(&declaration.region_binders)
    }));
    for structure in &mut declarations.structs[from.structs..] {
        if structure.name == storage.declared.name {
            structure.param_decls.clone_from(&storage.parameters);
        }
        for (_, ty) in &mut structure.fields {
            *ty = binders.moved(ty);
        }
    }
    for declaration in functions {
        for ty in declaration
            .param_types
            .iter_mut()
            .chain(std::iter::once(&mut declaration.ret_ty))
            .chain(declaration.variadic.as_mut())
            .chain(declaration.kw_variadic.as_mut())
            .chain(declaration.error_ty.as_mut())
        {
            *ty = binders.moved(ty);
        }
        binders.move_decls(&mut declaration.param_decls);
        binders.move_decls(&mut declaration.region_binders);
        for constraint in &mut declaration.availability {
            binders.move_constraint(constraint);
        }
    }
}
