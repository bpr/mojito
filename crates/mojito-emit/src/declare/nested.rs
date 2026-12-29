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

use pliron::context::Context;
use std::collections::HashMap;

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind};
use mojito_ast::call::{effective_keyword_only_index, regular_marker_index};
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_checked::checked::{CheckedDef, CheckedProgram, CheckedSignature, CheckedStmtId};
use mojito_dialect::attr_type_replacer::Replacement;
use mojito_dialect::declaration::{
    DeclaredCollector, DeclaredFunction, DeclaredStruct, FunctionDeclaration, FunctionProvenance,
    FunctionTypes, InlineLevel, StructConformance, StructDeclaration, StructTypes, Witness,
    WitnessTable,
};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::display::source;
use mojito_dialect::kgen::decl::collector_input;
use mojito_dialect::kgen::func::{FnEffects, FuncSignature, PayloadConvention, RegularArgument};
use mojito_dialect::kgen::pog::PogDefault;
use mojito_dialect::kgen::types::{FuncType, NoneType};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::mangling::contract_target;
use mojito_symbol::symbol::MODULE_INITIALIZER;
use mojito_types::origin::OwnerId;
use mojito_types::types::{FuncTy, GenericConstraint};
use pliron::r#type::TypeHandle;

use super::{
    DefaultSite, LiftedThunk, ParameterDefault, checked_or_record, declared_ty,
    fieldwise_declaration, params_or_record, runtime_variadic_index, synthesized_declaration,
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
    ctx: &Context,
    enclosing: &EnclosingBinders,
    node: &NestedNode,
    signature: &CheckedSignature,
) -> EnclosingBinders {
    enclosing
        .with_loops(ctx, &node.loop_indices)
        .with(ctx, &signature.argument_list(ctx))
}

/// The default of each regular parameter of the nested declaration `node`,
/// lifted as `symbol` over `binders` ([`nested_binders`]), `None` for one
/// without.
pub fn nested_defaults(
    ctx: &Context,
    checked: &CheckedProgram,
    (symbol, node): (&str, &NestedNode),
    binders: &EnclosingBinders,
) -> Vec<Option<ParameterDefault>> {
    let def = def_of(checked, node.node);
    regular_parameters(def)
        .map(|(index, parameter)| {
            let site = DefaultSite {
                checked,
                owner: symbol,
                parameter: &parameter.name,
                default: node.default(index),
                binders,
                ty: def.signature.param(index).copied(),
            };
            ParameterDefault::of(ctx, site)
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
        binders: &EnclosingBinders::new(seam.ctx()),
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
            .any(|declared| declared.declaration.lowered_name == thunk.name)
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
    let binders = nested_binders(seam.ctx(), scope.binders, node, &def.signature);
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
    let defaults = nested_defaults(seam.ctx(), checked, (symbol, node), &binders);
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
        declare_call_witness(seam.ctx(), storage, declarations);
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
        own_storage_binders(seam.ctx(), storage, from, declarations).unwrap_or_else(|error| {
            invariant_errors.push(format!("the closure '{symbol}': {error}"));
        });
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
) -> DeclaredFunction {
    let CheckedDef {
        name,
        signature,
        params,
        positional_only,
        keyword_only,
        inline,
        ..
    } = def;
    let ctx = seam.ctx();
    let method = scope
        .registry
        .get(&node.binding)
        .is_some_and(|info| info.storage.is_some());
    let captures: &[NestedCapture] = if method { &[] } else { &node.captures };
    let leading = captures.len();
    let (capture_types, capture_writes) = capture_parameters(ctx, captures, scope.registry);
    let capture_arguments =
        capture_types
            .into_iter()
            .zip(capture_writes)
            .map(|(referent, mutable)| {
                RefType::untracked(ctx, referent.0, OriginMutSlot::Known(mutable))
            });
    let regular: Vec<_> = regular_parameters(def).collect();
    let argument_types: Vec<TypeHandle> = regular
        .iter()
        .enumerate()
        .map(|(position, (index, parameter))| {
            let reference = signature
                .effect
                .as_ref()
                .and_then(|effect| effect.ref_arguments.get(position).cloned().flatten());
            checked_or_record(
                ctx,
                (signature.param(*index)).map(|ty| declared_ty(ctx, *ty, reference)),
                &format!("parameter '{}' of nested function '{name}'", parameter.name),
                invariant_errors,
            )
        })
        .collect();
    let mut collector = |kind: ParamKind| {
        let index = params.iter().position(|parameter| parameter.kind == kind)?;
        let ty = checked_or_record(
            ctx,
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
    let variadic_index = variadic.map(|(index, ..)| index);
    let effect = signature.effect.clone().unwrap_or_default();
    let result = signature.result.map_or_else(
        || NoneType::get(ctx).into(),
        |result| declared_ty(ctx, result, effect.ref_result.clone()).0,
    );
    let names = captures
        .iter()
        .map(|capture| &capture.name)
        .chain(regular.iter().map(|(_, parameter)| &parameter.name))
        .cloned()
        .collect();
    DeclaredFunction {
        declaration: FunctionDeclaration {
            required: std::iter::repeat_n(true, leading)
                .chain(
                    regular
                        .iter()
                        .map(|(_, parameter)| parameter.default.is_none()),
                )
                .collect(),
            variadic: variadic.map(|(_, _, convention)| DeclaredCollector { convention }),
            variadic_index: runtime_variadic_index(params, variadic_index)
                .map(|index| leading + index),
            kw_variadic: kw_variadic.map(|(_, _, convention)| DeclaredCollector { convention }),
            positional_only: regular_marker_index(params, *positional_only)
                .map(|index| leading + index),
            keyword_only: effective_keyword_only_index(params, *keyword_only, variadic_index)
                .map(|index| leading + index),
            param_decls: params_or_record(
                seam,
                signature.parameters,
                &format!("function '{symbol}'"),
                invariant_errors,
            ),
            has_receiver: method,
            param_conventions: std::iter::repeat_n(Some(ArgConvention::Ref), leading)
                .chain(regular.iter().map(|(_, parameter)| parameter.convention))
                .collect(),
            implicit_origins: effect.implicit_origins,
            returns_reference: effect.ref_result.is_some(),
            raises: effect.raises,
            enclosing: (!method).then(|| scope.name.to_string()),
            region_binders: if method {
                Vec::new()
            } else {
                node.region_binders(seam).unwrap_or_else(|error| {
                    invariant_errors.push(format!("a loop index of '{symbol}': {error}"));
                    Vec::new()
                })
            },
            inline: *inline,
            ..FunctionDeclaration::positional(symbol, names)
        },
        types: FunctionTypes {
            parameters: capture_arguments.chain(argument_types).collect(),
            variadic: variadic.map(|(_, ty, _)| ty),
            kw_variadic: kw_variadic.map(|(_, ty, _)| ty),
            result,
            error: effect.error.map(|error| error.0),
            receiver: method.then(|| AstType::self_type(ctx).0),
            defaults: std::iter::repeat_n(None, leading)
                .chain(defaults.into_iter().map(|default| {
                    default
                        .as_ref()
                        .map(|default| ParameterDefault::constant(default, ctx))
                }))
                .collect(),
        },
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
        seam.ctx(),
        (name, &storage.param_decls),
        &storage.initializer_parameters(captures),
        byref_result,
        invariant_errors,
    ));
    let mut structure = storage_declaration(storage);
    for &member in storage.lifecycle_members() {
        declarations.functions.push(synthesized_declaration(
            seam.ctx(),
            (name, &storage.param_decls),
            member,
            member.is_initializer() && byref_result,
            invariant_errors,
        ));
        structure
            .declaration
            .record_member(member.member(), &member.symbol(name));
    }
    declarations.structs.push(structure);
}

/// The declaration of the storage struct `storage`, its member table
/// empty.
///
/// Its conformances are upstream's: `Copyable` and `ImplicitlyCopyable` by
/// `allCopyable`, and the `IsTrivially*` markers by triviality.
fn storage_declaration(storage: &ClosureStorage) -> DeclaredStruct {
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
    let declaration = StructDeclaration {
        name: storage.declared.name.clone(),
        module: String::new(),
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
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        witness_tables: Vec::new(),
        members: Vec::new(),
    };
    DeclaredStruct {
        declaration,
        types: StructTypes {
            fields: (storage.fields.iter())
                .map(|(field, ty)| (field.clone(), ty.0))
                .collect(),
            ..StructTypes::default()
        },
    }
}

/// Declare upstream's `__call__` witness of the closure storage `storage`
/// (`emitStorageCallWitness`): an always-inline method of its method's
/// signature, defaults included, so a `f.__call__(x)` leaving an argument
/// out fills it as `f(x)` does, recorded in the struct's member table and
/// as its conformance to its closure trait, so a call through a value of
/// it devirtualizes to the witness.
fn declare_call_witness(ctx: &Context, storage: &ClosureStorage, declarations: &mut Declarations) {
    let method = declarations
        .functions
        .iter()
        .find(|declared| declared.declaration.lowered_name == storage.method);
    let Some(method) = method.cloned() else {
        return;
    };
    let symbol = format!("{}.__call__", storage.declared.name);
    if let Some(structure) = declarations
        .structs
        .iter_mut()
        .map(|structure| &mut structure.declaration)
        .find(|structure| structure.name == storage.declared.name)
    {
        structure.record_member("__call__", &symbol);
        structure
            .witness_tables
            .extend(closure_trait_witness_table(ctx, &method, &symbol));
    }
    declarations.functions.push(DeclaredFunction {
        declaration: FunctionDeclaration {
            lowered_name: symbol,
            inline: InlineLevel::Always,
            provenance: FunctionProvenance::Synthesized,
            enclosing: None,
            ..method.declaration
        },
        types: method.types,
    });
}

/// The storage's conformance to its closure trait, the function type of
/// the closure's `method`: its one requirement, `__call__`, answered by the
/// witness `symbol`, as a declared `def(...)` conformance records it.
fn closure_trait_witness_table(
    ctx: &Context,
    method: &DeclaredFunction,
    symbol: &str,
) -> Option<WitnessTable> {
    let DeclaredFunction { declaration, types } = method;
    let arguments = (types.parameters.iter().zip(&declaration.param_names))
        .zip(&declaration.param_conventions)
        .map(|((ty, name), convention)| RegularArgument {
            name: name.clone(),
            ty: *ty,
            convention: PayloadConvention::import(*convention),
            default: PogDefault::Absent,
        })
        .collect();
    let signature = FuncSignature {
        arguments,
        variadic: collector_input(types.variadic, declaration.variadic),
        kw_variadic: types
            .kw_variadic
            .map(|ty| (ty, PayloadConvention::Unspelled)),
        positional_only: None,
        keyword_only: FuncTy::keyword_only_start(declaration.keyword_only, types.parameters.len()),
        result: types.result,
        effects: FnEffects {
            throws: declaration.raises,
            refresult: declaration.returns_reference,
        },
        error: types.error,
        origins: FnOriginMetadata {
            implicit_origins: declaration.implicit_origins,
            environment: PayloadEnvironment::Default,
        },
    };
    let func = signature.build(ctx).ok()?;
    let closure_trait = FuncType::get(ctx, func.values, func.metadata, func.args).into();
    Some(WitnessTable {
        trait_name: source(ctx, closure_trait).to_string(),
        witnesses: vec![Witness {
            requirement: contract_target(ctx, closure_trait)?,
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
fn own_storage_binders(
    ctx: &Context,
    storage: &ClosureStorage,
    from: Declared,
    declarations: &mut Declarations,
) -> Result<(), String> {
    let mut binders = StorageBinders::new(&storage.param_decls, &storage.parameters);
    let functions = &mut declarations.functions[from.functions..];
    binders.retype(functions.iter().flat_map(|function| {
        function
            .declaration
            .param_decls
            .iter()
            .chain(&function.declaration.region_binders)
    }));
    let replacement = binders
        .replacement(ctx)
        .map_err(|error| error.err.to_string())?;
    let moved = |ty: &mut TypeHandle| {
        *ty = Replacement::ty(&replacement, ctx, *ty).map_err(|error| error.to_string())?;
        Ok::<_, String>(())
    };
    for DeclaredStruct { declaration, types } in &mut declarations.structs[from.structs..] {
        if declaration.name == storage.declared.name {
            declaration.param_decls.clone_from(&storage.parameters);
        }
        types.fields.iter_mut().try_for_each(|(_, ty)| moved(ty))?;
    }
    for DeclaredFunction { declaration, types } in functions {
        types
            .parameters
            .iter_mut()
            .chain(std::iter::once(&mut types.result))
            .chain(types.variadic.as_mut())
            .chain(types.kw_variadic.as_mut())
            .chain(types.error.as_mut())
            .try_for_each(moved)?;
        binders.move_decls(&mut declaration.param_decls);
        binders.move_decls(&mut declaration.region_binders);
        for constraint in &mut declaration.availability {
            binders.move_constraint(constraint);
        }
    }
    Ok(())
}
