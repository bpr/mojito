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
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    CheckedDef, CheckedNodeId, CheckedStmt, CheckedStmtId, CheckedStmtOp,
};
use mojito_checked::closure_uses::LoopIndex;
use mojito_checked::steps::{Reach, StmtPart, Suites};
use mojito_checked::unit::CheckedBody;
use mojito_common::owner::OwnerId;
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
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::pog::{PogDefault, always};
use mojito_dialect::kgen::types::{FuncType, NoneType};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::mangling::contract_target;
use pliron::r#type::TypeHandle;

use super::{
    DefaultSite, LiftedThunk, ParameterDefault, checked_or_record, declared_ty,
    fieldwise_declaration, runtime_variadic_index, synthesized_declaration,
};
use crate::binders::EnclosingBinders;
use crate::closure_analysis::{
    ClosureStorage, NestedCapture, NestedInfo, NestedNode, analyze_node, capture_parameters,
    def_of, inherited_registry, register, thunk_callables,
};
use crate::comptime_thunks::{ComptimeThunks, ThunkRequest};
use crate::storage_binders::StorageReplacement;

/// What the statements of one body declare as they are taken: the function each
/// of their compile-time expressions lifts, and each `def` and lambda.
///
/// It is what the declarations know of the body between two of its statements.
/// A compound statement is taken a part at a time
/// ([`mojito_checked::steps::StmtPart`]), as its nodes are sealed.
pub struct BodyDeclaration {
    name: String,
    /// The binders in scope at the body's root.
    binders: EnclosingBinders,
    /// The index of each `comptime for` entered, outermost first. A closure's
    /// declaration lists them as parameters of its own.
    loops: Vec<LoopIndex>,
    /// The closures in scope: the enclosing bodies', then those declared here.
    registry: HashMap<OwnerId, NestedInfo>,
    thunks: ComptimeThunks,
}

/// Where a body's declarations go, and the nodes they are read from.
pub struct Declaring<'a> {
    pub ctx: &'a Context,
    pub checked: CheckedBody<'a>,
    pub declarations: &'a mut Declarations,
    pub invariant_errors: &'a mut Vec<String>,
}

impl BodyDeclaration {
    /// Those of the body of the function `name`, over the `binders` in scope
    /// there and the closures `registry` of the bodies around it.
    pub fn new(
        name: &str,
        binders: EnclosingBinders,
        registry: HashMap<OwnerId, NestedInfo>,
    ) -> Self {
        Self {
            name: name.to_string(),
            thunks: ComptimeThunks::new(name, &binders),
            binders,
            loops: Vec::new(),
            registry,
        }
    }

    /// Declare what statement `id`, whose node is closed, declares where it is
    /// reached as `reach`.
    pub fn statement(&mut self, into: &mut Declaring<'_>, id: CheckedStmtId, reach: Reach) {
        let tables = into.checked.tables();
        let Some(node) = tables.statement(id).filter(|_| reach.live) else {
            return;
        };
        if node.op.is_compound() {
            let mut suites = Suites::of(into.ctx, &node.op, reach);
            for part in node.op.parts() {
                match part {
                    StmtPart::Expression(expression) => {
                        self.expression(into, node, expression, reach);
                    }
                    StmtPart::Statement { id, suite } => {
                        self.statement(into, id, suites.reach(suite));
                        suites.take(into.ctx, tables, suite, id);
                    }
                }
            }
            self.close(node);
            return;
        }
        match &node.op {
            CheckedStmtOp::Def(_) => self.closures(into, vec![id]),
            CheckedStmtOp::Struct(_) | CheckedStmtOp::Trait(_) => {}
            _ => {
                if reach.lowered {
                    let binders = self.binders.with_loops(into.ctx, &self.loops);
                    // The body's emission reports a display that lifts nothing.
                    let _ = (self.thunks).take_statement(into.ctx, (tables, false), node, &binders);
                    self.requested(into);
                }
                self.closures(into, tables.statement_lambda_defs(into.ctx, node));
            }
        }
    }

    /// Declare what expression `id` of the open compound statement `statement`,
    /// reached as `reach`, declares. Past its iterable, a `comptime for` has
    /// entered its loop.
    pub fn expression(
        &mut self,
        into: &mut Declaring<'_>,
        statement: &CheckedStmt,
        id: CheckedNodeId,
        reach: Reach,
    ) {
        let (ctx, tables) = (into.ctx, into.checked.tables());
        let iteration = match &statement.op {
            CheckedStmtOp::ComptimeFor { iteration, .. } => iteration.as_deref(),
            _ => None,
        };
        if reach.live {
            if reach.lowered {
                self.thunks.take_expression(ctx, tables, id, iteration);
                self.requested(into);
            }
            self.closures(into, tables.expression_lambda_defs(ctx, id));
        }
        if let Some(iteration) = iteration {
            (self.loops).push(LoopIndex::of(ctx, iteration, statement.binding));
            let inner = self.binders.with_loops(ctx, &self.loops);
            self.thunks
                .enter_loop((statement.binding, iteration), &inner);
        }
    }

    /// Close the compound statement `statement`, each of whose parts is taken.
    pub fn close(&mut self, statement: &CheckedStmt) {
        if let CheckedStmtOp::ComptimeFor {
            iteration: Some(_), ..
        } = &statement.op
        {
            self.loops.pop();
            self.thunks.leave_loop();
        }
    }

    /// Declare the functions the last part lifts. One the check named is its
    /// first owner's.
    fn requested(&mut self, into: &mut Declaring<'_>) {
        let requests = self.thunks.take_requests();
        if requests.is_empty() {
            return;
        }
        let callables = thunk_callables(&self.registry);
        for request in requests {
            let thunk = lifted_thunk(request);
            let declared = &into.declarations.functions;
            if !(declared.iter()).any(|held| held.declaration.lowered_name == thunk.name) {
                declare_thunk(
                    into.ctx,
                    (into.checked, &thunk),
                    &callables,
                    into.declarations,
                    into.invariant_errors,
                );
            }
        }
    }

    /// Declare the closures of the statements `defs`, which one part declares:
    /// each is registered before any is declared.
    fn closures(&mut self, into: &mut Declaring<'_>, defs: Vec<CheckedStmtId>) {
        let children = (defs.into_iter())
            .map(|def| Nested {
                node: analyze_node(into.ctx, into.checked, def),
                loops: self.loops.clone(),
            })
            .collect::<Vec<_>>();
        register_closures(into.ctx, &children, &mut self.registry);
        for child in &children {
            let scope = Scope {
                name: &self.name,
                binders: &self.binders,
                registry: &self.registry,
            };
            declare_nested(
                into.ctx,
                (into.checked, child),
                scope,
                into.declarations,
                into.invariant_errors,
            );
        }
    }
}

/// Declare the function `thunk` lifted for one expression, and the lambdas
/// the expression declares, which may call the nested `def`s `callables`.
pub(super) fn declare_thunk(
    ctx: &Context,
    (checked, thunk): (CheckedBody<'_>, &LiftedThunk),
    callables: &HashMap<OwnerId, NestedInfo>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    declarations.functions.push(thunk.declaration(ctx));
    let children: Vec<Nested> = (checked.tables())
        .lifted_lambda_defs(ctx, thunk.node)
        .into_iter()
        .map(|def| Nested {
            node: analyze_node(ctx, checked, def),
            loops: Vec::new(),
        })
        .collect();
    let mut registry = inherited_registry(callables);
    register_closures(ctx, &children, &mut registry);
    let scope = Scope {
        name: &thunk.name,
        binders: &thunk.binders,
        registry: &registry,
    };
    for child in &children {
        declare_nested(ctx, (checked, child), scope, declarations, invariant_errors);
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

/// A closure one scope declares, and the indices of the `comptime for` loops of
/// that scope around it, outermost first.
struct Nested {
    node: NestedNode,
    loops: Vec<LoopIndex>,
}

/// Register `children`, which one part of a body declares, among the closures in
/// scope there. The body's emission reports one it cannot register.
fn register_closures(
    ctx: &Context,
    children: &[Nested],
    registry: &mut HashMap<OwnerId, NestedInfo>,
) {
    for child in children {
        drop(register(ctx, registry, &child.node));
    }
}

/// What the declaration of the function `request` asks for reads of it.
fn lifted_thunk(request: ThunkRequest) -> LiftedThunk {
    LiftedThunk {
        name: request.name,
        node: request.node,
        binders: request.binders,
        ty: request.ty,
    }
}

/// The default of each regular parameter of the nested declaration `node`,
/// lifted as `symbol` over `binders`, those in scope in it, `None` for one
/// without.
fn nested_defaults(
    ctx: &Context,
    checked: CheckedBody<'_>,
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

/// Each parameter of `def` a call binds by position or name, with its
/// index among them all.
fn regular_parameters(
    def: &CheckedDef,
) -> impl Iterator<Item = (usize, &mojito_checked::checked::CheckedFnParam)> {
    def.params.iter().enumerate().filter(|(_, parameter)| {
        parameter.kind == ParamKind::Regular && !parameter.is_named_result()
    })
}

/// Declare the closure `nested` in the body of `scope`: its storage
/// and the storage's members when it has one ([`declare_storage`]), the
/// function each evaluated default lifts, its lifted body, which is the
/// storage's method, the storage's `__call__` ([`declare_call_witness`]),
/// and what the body nests.
fn declare_nested(
    ctx: &Context,
    (checked, nested): (CheckedBody<'_>, &Nested),
    scope: Scope<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let node = &nested.node;
    let def = def_of(checked, node.node);
    let info = scope.registry.get(&node.binding);
    let storage = info.and_then(|info| info.storage.as_ref());
    let symbol = info.map_or(&node.mangled, |info| &info.mangled);
    let binders =
        (scope.binders.with_loops(ctx, &nested.loops)).with(ctx, &def.signature.param_list(ctx));
    let from = Declared::at(declarations);
    if let Some(storage) = storage {
        declare_storage(ctx, storage, &node.captures, declarations);
    }
    let defaults = nested_defaults(ctx, checked, (symbol, node), &binders);
    for default in defaults.iter().flatten() {
        if let ParameterDefault::Evaluated(thunk) = default {
            declare_thunk(
                ctx,
                (checked, thunk),
                &HashMap::new(),
                declarations,
                invariant_errors,
            );
        }
    }
    let declaration = nested_declaration(
        ctx,
        (symbol, def),
        (nested, defaults),
        scope,
        invariant_errors,
    );
    declarations.functions.push(declaration);
    if let Some(storage) = storage {
        declare_call_witness(ctx, storage, declarations);
    }
    let registry = inherited_registry(scope.registry);
    let mut body = BodyDeclaration::new(symbol, binders, registry);
    let into = &mut Declaring {
        ctx,
        checked,
        declarations,
        invariant_errors,
    };
    let mut suites = Suites::body();
    for id in &def.body {
        body.statement(into, *id, suites.reach(0));
        suites.take(ctx, checked.tables(), 0, *id);
    }
    if let Some(storage) = storage.filter(|storage| storage.moves_binders()) {
        own_storage_binders(ctx, storage, from, declarations).unwrap_or_else(|error| {
            invariant_errors.push(format!("the closure '{symbol}': {error}"));
        });
    }
}

/// The declaration of the lifted body `symbol` of the closure `nested`,
/// whose `def` is `def`, in the body of `scope`.
///
/// A storage's method lists only its own parameters, its receiver apart,
/// over its storage's binders. Any other body is nested in its enclosing
/// declaration and takes each capture as a leading `ref` argument (R1946),
/// which names its enclosing place, as no binder of the declaration does:
/// its `!lit.ref` is untracked, as mutable as the body writes it.
fn nested_declaration(
    ctx: &Context,
    (symbol, def): (&str, &CheckedDef),
    (nested, defaults): (&Nested, Vec<Option<ParameterDefault>>),
    scope: Scope<'_>,
    invariant_errors: &mut Vec<String>,
) -> DeclaredFunction {
    let Nested { node, loops } = nested;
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
            has_receiver: method,
            param_conventions: std::iter::repeat_n(Some(ArgConvention::Ref), leading)
                .chain(regular.iter().map(|(_, parameter)| parameter.convention))
                .collect(),
            implicit_origins: effect.implicit_origins,
            returns_reference: effect.ref_result.is_some(),
            raises: effect.raises,
            enclosing: (!method).then(|| scope.name.to_string()),
            inline: *inline,
            ..FunctionDeclaration::positional(symbol, names)
        },
        types: FunctionTypes {
            param_list: signature.param_list(ctx).finish(ctx),
            region_binders: if method {
                ParamList::new(ctx)
            } else {
                LoopIndex::list(ctx, loops)
            }
            .finish(ctx),
            parameters: capture_arguments.chain(argument_types).collect(),
            variadic: variadic.map(|(_, ty, _)| ty),
            kw_variadic: kw_variadic.map(|(_, ty, _)| ty),
            error: effect.error.map(|error| error.0),
            receiver: method.then(|| AstType::self_type(ctx).0),
            defaults: std::iter::repeat_n(None, leading)
                .chain(defaults.into_iter().map(|default| {
                    default
                        .as_ref()
                        .map(|default| ParameterDefault::constant(default, ctx))
                }))
                .collect(),
            ..FunctionTypes::positional(ctx, Vec::new(), result)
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
    ctx: &Context,
    storage: &ClosureStorage,
    captures: &[NestedCapture],
    declarations: &mut Declarations,
) {
    let name = storage.declared.name.as_str();
    // The storage's initializers are declared before the storage itself,
    // whose register-passability none of them reads.
    let byref_result = declarations.initializer_byref_result(name, false);
    declarations.functions.push(fieldwise_declaration(
        ctx,
        (name, storage.param_list),
        &storage.initializer_parameters(captures),
        byref_result,
    ));
    let mut structure = storage_declaration(ctx, storage);
    for &member in storage.lifecycle_members() {
        declarations.functions.push(synthesized_declaration(
            ctx,
            (name, storage.param_list),
            member,
            member.is_initializer() && byref_result,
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
fn storage_declaration(ctx: &Context, storage: &ClosureStorage) -> DeclaredStruct {
    let copyable = storage.declared.copyable;
    let trivial = storage.declared.trivially_register_passable();
    let register_passable = storage.declared.register_passable();
    let row = |trait_name: &str, holds: bool| StructConformance {
        trait_name: trait_name.to_string(),
        conditions: holds.then(|| always(ctx)).into_iter().collect(),
    };
    let declaration = StructDeclaration {
        name: storage.declared.name.clone(),
        module: String::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        register_passable: trivial || register_passable,
        transparent_wrapper: false,
        witness_tables: Vec::new(),
        members: Vec::new(),
    };
    let types = StructTypes {
        param_list: storage.param_list,
        fields: (storage.fields.iter())
            .map(|(field, ty)| (field.clone(), ty.0))
            .collect(),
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
        ..StructTypes::empty(ctx)
    };
    DeclaredStruct { declaration, types }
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
        keyword_only: FuncSignature::keyword_only_start(
            declaration.keyword_only,
            types.parameters.len(),
        ),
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
/// same rule ([`StorageReplacement`]) once each is built.
fn own_storage_binders(
    ctx: &Context,
    storage: &ClosureStorage,
    from: Declared,
    declarations: &mut Declarations,
) -> Result<(), String> {
    let replacement = StorageReplacement::new(ctx, storage.param_list, storage.parameters);
    let moved = |ty: &mut TypeHandle| {
        *ty = Replacement::ty(&replacement, ctx, *ty).map_err(|error| error.to_string())?;
        Ok::<_, String>(())
    };
    for DeclaredStruct { declaration, types } in &mut declarations.structs[from.structs..] {
        if declaration.name == storage.declared.name {
            types.param_list = storage.parameters;
        }
        types.fields.iter_mut().try_for_each(|(_, ty)| moved(ty))?;
    }
    for DeclaredFunction { types, .. } in &mut declarations.functions[from.functions..] {
        types
            .parameters
            .iter_mut()
            .chain(std::iter::once(&mut types.result))
            .chain(types.variadic.as_mut())
            .chain(types.kw_variadic.as_mut())
            .chain(types.error.as_mut())
            .chain(types.receiver.as_mut())
            .try_for_each(moved)?;
        for list in [&mut types.param_list, &mut types.region_binders] {
            *list = replacement.list(ctx, *list);
        }
        for clause in &mut types.availability {
            *clause = replacement.constraint(ctx, *clause);
        }
    }
    Ok(())
}
