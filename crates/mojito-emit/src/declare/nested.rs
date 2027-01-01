//! The declarations a body nests.
//!
//! They are its nested `def`s and lambdas, each capturing one's storage
//! struct with its members, and the functions lifted for its compile-time
//! expressions, with what each declares in turn.
//!
//! Upstream emits a closure's body, then declares its storage struct, and
//! `liftClosure` moves what the storage holds to the storage's own parameters.
//! Here what a body nests is declared as its statements are taken
//! ([`BodyDeclaration::enter_def`]), and its storage as it closes, when what it
//! holds is moved ([`own_storage_binders`]). The bodies move once they are
//! emitted.
//!
//! A closure whose storage the check recorded no uses for, and a
//! compile-time expression its application does not declare, are declared
//! no further: the body's emission reports each.

use pliron::context::Context;
use std::collections::HashMap;
use std::ops::Range;

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind};
use mojito_ast::call::{effective_keyword_only_index, regular_marker_index};
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    CheckedDef, CheckedNodeId, CheckedStmt, CheckedStmtId, CheckedStmtOp,
};
use mojito_checked::closure_uses::{LiftedReferences, LoopIndex};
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
    /// Where what it declares begins, for a nested `def`'s.
    from: Declared,
    /// The closure trait of each storage it declares, until no `def` is open
    /// ([`Self::spell_closure_traits`]).
    closure_traits: Vec<ClosureTrait>,
}

/// Where the declarations of a closed nested `def` are, those its body made
/// after its own.
pub struct ClosedDef {
    /// Its defaults' functions and itself.
    pub functions: Range<usize>,
    /// Where its storage, or what its body declared, begins.
    pub structs: usize,
}

/// Where a body's declarations go, and the nodes they are read from.
pub struct Declaring<'a> {
    pub ctx: &'a Context,
    pub checked: CheckedBody<'a>,
    pub declarations: &'a mut Declarations,
    pub invariant_errors: &'a mut Vec<String>,
}

/// The closure trait the storage struct `storage` conforms to.
///
/// A conformance holds its trait spelled, and the close of a closure around the
/// storage may still name what the type refers to ([`name_references`]).
pub struct ClosureTrait {
    storage: String,
    ty: TypeHandle,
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
            from: Declared::NONE,
            closure_traits: Vec::new(),
        }
    }

    /// Enter the body of the nested `def` `def`, the next statement of this one,
    /// which lowers to `symbol` and whose own declarations follow those of
    /// `declarations`.
    pub fn enter_def(&self, ctx: &Context, def: &CheckedDef, declarations: &Declarations) -> Self {
        let symbol = def.lowered();
        let binders =
            (self.binders.with_loops(ctx, &self.loops)).with(ctx, &def.signature.param_list(ctx));
        Self {
            from: Declared::at(declarations),
            ..Self::new(&symbol, binders, inherited_registry(&self.registry))
        }
    }

    /// The nested `def` `def` at statement `id`, which this body is about to
    /// enter, as what it nests and its own body see it until it closes: over the
    /// binders of the declarations around it, with no default.
    pub fn provisional(
        &self,
        ctx: &Context,
        checked: CheckedBody<'_>,
        (id, def): (CheckedStmtId, &CheckedDef),
    ) -> DeclaredFunction {
        let nested = Nested {
            node: analyze_node(ctx, checked, id),
            loops: self.loops.clone(),
        };
        let scope = Scope {
            name: &self.name,
            binders: &self.binders,
            registry: &self.registry,
        };
        let defaults = regular_parameters(def).map(|_| None).collect();
        let declared = (def.lowered(), def, def.capture_list);
        // Its close reports a type the check did not record.
        nested_declaration(ctx, declared, (&nested, defaults), scope, &mut Vec::new())
    }

    /// Declare the nested `def` at statement `id`, whose node is closed and whose
    /// body `inner` declared: its storage and itself ([`declare_nested`]), ahead
    /// of what its body did. `references` are those its lift named as it closed.
    /// What is answered is where the structs of it all begin.
    pub fn close_def(
        &mut self,
        into: &mut Declaring<'_>,
        (id, inner): (CheckedStmtId, Self),
        references: &LiftedReferences,
    ) -> ClosedDef {
        let ctx = into.ctx;
        let child = Nested {
            node: analyze_node(ctx, into.checked, id),
            loops: self.loops.clone(),
        };
        // The body's emission reports one it cannot register.
        drop(register(ctx, &mut self.registry, &child.node));
        let scope = Scope {
            name: &self.name,
            binders: &self.binders,
            registry: &self.registry,
        };
        let from = inner.from;
        let functions = into.declarations.functions.split_off(from.functions);
        let structs = into.declarations.structs.split_off(from.structs);
        let mut closure_traits = declare_nested(into, &child, scope);
        let own = into.declarations.functions.len();
        closure_traits.extend(inner.closure_traits);
        into.declarations.functions.extend(functions);
        into.declarations.structs.extend(structs);
        if !references.is_empty() {
            name_references(ctx, references, from, into.declarations);
            for closure in &mut closure_traits {
                closure.ty = references.ty(ctx, closure.ty);
            }
        }
        let info = self.registry.get(&child.node.binding);
        let storage = info.and_then(|info| info.storage.as_ref());
        if let Some(storage) = storage.filter(|storage| storage.moves_binders())
            && let Err(error) = own_storage_binders(ctx, storage, from, into.declarations)
        {
            (into.invariant_errors).push(format!("the closure '{}': {error}", inner.name));
        }
        self.closure_traits.extend(closure_traits);
        ClosedDef {
            functions: from.functions..own,
            structs: from.structs,
        }
    }

    /// Spell in `declarations` the closure trait of each storage declared here.
    /// Each is final (`ended`) once no `def` is open around it.
    pub fn spell_closure_traits(
        &mut self,
        ctx: &Context,
        declarations: &mut Declarations,
        ended: bool,
    ) {
        spell_closure_traits(ctx, &self.closure_traits, declarations);
        if ended {
            self.closure_traits.clear();
        }
    }

    /// Declare what statement `id`, whose node is closed, declares where it is
    /// reached as `reach`.
    pub fn statement(&mut self, into: &mut Declaring<'_>, id: CheckedStmtId, reach: Reach) {
        let tables = into.checked.tables();
        let Some(node) = tables.statement(id).filter(|_| reach.live) else {
            return;
        };
        if let CheckedStmtOp::Def(def) = &node.op {
            let mut inner = self.enter_def(into.ctx, def, into.declarations);
            let mut reach = Reach::BODY;
            for id in &def.body {
                inner.statement(into, *id, reach);
                reach = reach.past(into.ctx, tables, *id);
            }
            self.close_def(into, (id, inner), &LiftedReferences::default());
            return;
        }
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
            CheckedStmtOp::Def(_) | CheckedStmtOp::Struct(_) | CheckedStmtOp::Trait(_) => {}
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
    /// entered its loop. A `def`'s header is declared as it closes.
    pub fn expression(
        &mut self,
        into: &mut Declaring<'_>,
        statement: &CheckedStmt,
        id: CheckedNodeId,
        reach: Reach,
    ) {
        if matches!(statement.op, CheckedStmtOp::Def(_)) {
            return;
        }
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
                let traits = declare_thunk(into, &thunk, &callables);
                self.closure_traits.extend(traits);
            }
        }
    }

    /// Declare the lambdas of the statements `defs`, which one part declares.
    fn closures(&mut self, into: &mut Declaring<'_>, defs: Vec<CheckedStmtId>) {
        for def in defs {
            self.statement(into, def, Reach::BODY);
        }
    }
}

/// Declare the function `thunk` lifted for one expression, and the lambdas
/// the expression declares, which may call the nested `def`s `callables`. The
/// closure traits of their storages are still to be spelled
/// ([`spell_closure_traits`]).
pub(super) fn declare_thunk(
    into: &mut Declaring<'_>,
    thunk: &LiftedThunk,
    callables: &HashMap<OwnerId, NestedInfo>,
) -> Vec<ClosureTrait> {
    let (ctx, tables) = (into.ctx, into.checked.tables());
    into.declarations.functions.push(thunk.declaration(ctx));
    let registry = inherited_registry(callables);
    let mut body = BodyDeclaration::new(&thunk.name, thunk.binders.clone(), registry);
    body.closures(into, tables.lifted_lambda_defs(ctx, thunk.node));
    body.closure_traits
}

/// Record each of `traits` as its storage's conformance: its one requirement,
/// `__call__`, is answered by the storage's witness, as a declared `def(...)`
/// conformance records it.
pub(super) fn spell_closure_traits(
    ctx: &Context,
    traits: &[ClosureTrait],
    declarations: &mut Declarations,
) {
    for ClosureTrait { storage, ty } in traits {
        // The storage was among the last structs declared.
        let declared = (declarations.structs.iter_mut().rev())
            .map(|structure| &mut structure.declaration)
            .find(|structure| structure.name == *storage);
        if let (Some(structure), Some(requirement)) = (declared, contract_target(ctx, *ty)) {
            structure.witness_tables = vec![WitnessTable {
                trait_name: source(ctx, *ty).to_string(),
                witnesses: vec![Witness {
                    requirement,
                    member: format!("{storage}.__call__"),
                }],
            }];
        }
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
/// storage's method, and the storage's `__call__` ([`declare_call_witness`]).
/// The closure traits of the storages declared are still to be spelled
/// ([`spell_closure_traits`]).
fn declare_nested(
    into: &mut Declaring<'_>,
    nested: &Nested,
    scope: Scope<'_>,
) -> Vec<ClosureTrait> {
    let (ctx, checked) = (into.ctx, into.checked);
    let mut closure_traits = Vec::new();
    let node = &nested.node;
    let def = def_of(checked, node.node);
    let info = scope.registry.get(&node.binding);
    let storage = info.and_then(|info| info.storage.as_ref());
    let symbol = info.map_or(&node.mangled, |info| &info.mangled);
    let binders =
        (scope.binders.with_loops(ctx, &nested.loops)).with(ctx, &def.signature.param_list(ctx));
    if let Some(storage) = storage {
        declare_storage(ctx, storage, &node.captures, into.declarations);
    }
    let defaults = nested_defaults(ctx, checked, (symbol, node), &binders);
    for default in defaults.iter().flatten() {
        if let ParameterDefault::Evaluated(thunk) = default {
            closure_traits.extend(declare_thunk(into, thunk, &HashMap::new()));
        }
    }
    let declaration = nested_declaration(
        ctx,
        (symbol.clone(), def, storage.is_some()),
        (nested, defaults),
        scope,
        into.invariant_errors,
    );
    into.declarations.functions.push(declaration);
    closure_traits
        .extend(storage.and_then(|storage| declare_call_witness(ctx, storage, into.declarations)));
    closure_traits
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
    (symbol, def, method): (String, &CheckedDef, bool),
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
            ..FunctionDeclaration::positional(&symbol, names)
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
/// out fills it as `f(x)` does, recorded in the struct's member table. What is
/// answered is the closure trait the witness makes it conform to, by which a
/// call through a value of it devirtualizes to the witness.
fn declare_call_witness(
    ctx: &Context,
    storage: &ClosureStorage,
    declarations: &mut Declarations,
) -> Option<ClosureTrait> {
    let method = declarations
        .functions
        .iter()
        .find(|declared| declared.declaration.lowered_name == storage.method);
    let method = method.cloned()?;
    let symbol = format!("{}.__call__", storage.declared.name);
    if let Some(structure) = declarations
        .structs
        .iter_mut()
        .map(|structure| &mut structure.declaration)
        .find(|structure| structure.name == storage.declared.name)
    {
        structure.record_member("__call__", &symbol);
    }
    let closure_trait = closure_trait(ctx, &method);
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
    Some(ClosureTrait {
        storage: storage.declared.name.clone(),
        ty: closure_trait?,
    })
}

/// The closure trait of a storage, the function type of the closure's `method`.
fn closure_trait(ctx: &Context, method: &DeclaredFunction) -> Option<TypeHandle> {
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
    Some(FuncType::get(ctx, func.values, func.metadata, func.args).into())
}

/// How many functions and structs a program had declared where a
/// closure's declarations began.
#[derive(Clone, Copy)]
struct Declared {
    functions: usize,
    structs: usize,
}

impl Declared {
    const NONE: Self = Self {
        functions: 0,
        structs: 0,
    };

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
        for default in types.defaults.iter_mut().flatten() {
            *default = replacement.argument_default(ctx, *default);
        }
    }
    Ok(())
}

/// Name `references` in everything declared `from` on.
fn name_references(
    ctx: &Context,
    references: &LiftedReferences,
    from: Declared,
    declarations: &mut Declarations,
) {
    let named = |ty: &mut TypeHandle| *ty = references.ty(ctx, *ty);
    for DeclaredStruct { types, .. } in &mut declarations.structs[from.structs..] {
        named(&mut types.param_list);
        types.fields.iter_mut().for_each(|(_, ty)| named(ty));
    }
    for DeclaredFunction { types, .. } in &mut declarations.functions[from.functions..] {
        (types.parameters.iter_mut())
            .chain([
                &mut types.result,
                &mut types.param_list,
                &mut types.region_binders,
            ])
            .chain(types.variadic.as_mut())
            .chain(types.kw_variadic.as_mut())
            .chain(types.error.as_mut())
            .chain(types.receiver.as_mut())
            .for_each(named);
        for clause in &mut types.availability {
            *clause = references.constraint(ctx, *clause);
        }
        for default in types.defaults.iter_mut().flatten() {
            *default = references.argument_default(ctx, *default);
        }
    }
}
