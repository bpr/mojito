//! Source validation of compile-time control flow (`validate_comptime_templates`):
//! a `comptime if` condition is typed as a compile-time `Bool`, every arm and
//! `comptime for` body is checked in its own scope with the declaration's
//! parameters symbolic, and function-local `comptime` bindings the elaborator
//! would otherwise consume are bound here. Extracted from `checker.rs`; see
//! `docs/symbol-map.md`.

use super::demand::DemandDriver;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{CaptureList, ParamArg};
use mojito_ast::lang_items::{LangItem, STUBS_MODULE};
use mojito_types::conformance::Conformance;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ConstraintOperand, GenericConstraint};
use mojito_types::types::{TyKind, is_simd_length};

/// A local `comptime` binding of a display the elaborator evaluates per
/// instance (`comptime L = [n, n + 1]`).
#[derive(Debug, Clone)]
pub(in crate::checker) struct BoundDisplay {
    /// The display's own type, which a runtime read would materialize.
    ty: Ty,
    /// What the binding denotes in a type or a parameter argument: the
    /// application of the function MIR lifts for the display to the binders
    /// in scope, a list of the display's elements.
    sequence: ParamExpr,
    /// Whether a subscript reads an element by position, as a list
    /// display's does.
    positional: bool,
}

impl BoundDisplay {
    /// The parameter expression of element `index` of the binding
    /// (`L[0]`), for a display a subscript indexes by position.
    pub(in crate::checker) fn element(
        &self,
        context: &ParamContext,
        index: &ParamExpr,
    ) -> Option<Result<ParamExpr, TypeError>> {
        self.positional.then(|| {
            context
                .list_get(&self.sequence, index)
                .map_err(super::annotations::param_error)
        })
    }

    /// The parameter expression of the binding's length (`len(L)`).
    pub(in crate::checker) fn length(
        &self,
        context: &ParamContext,
    ) -> Result<ParamExpr, TypeError> {
        context
            .list_length(&self.sequence)
            .map_err(super::annotations::param_error)
    }
}

/// A compile-time expression the check named a lifted function for
/// ([`Checker::lifted_application`]), with what tells it from another
/// occurrence of the same syntax: the binders it is applied to and the
/// bindings its names resolve to.
#[derive(Debug)]
pub(in crate::checker) struct LiftedApplication {
    owner: String,
    expression: Expr,
    binders: Vec<ParamExpr>,
    bindings: Vec<Option<mojito_types::origin::OwnerId>>,
    application: ParamExpr,
}

/// Where a binder-free `comptime` binding is declared, which decides
/// whether a collection display initializer is lifted
/// ([`super::lifts_comptime_value`]): a module constant's is, typed by its
/// annotation (`comptime E: Dict[String, Int] = {}`), while a local display
/// binding keeps its display route and only a local constructor call is
/// lifted.
#[derive(Clone, Copy, Debug)]
pub(super) enum ConstantScope<'a> {
    Module(Option<&'a Expr>),
    Local,
}

/// The compile-time test a condition belongs to, which words its
/// diagnostics as the pin does for each.
#[derive(Clone, Copy, Debug)]
pub(super) enum ComptimeTest {
    If,
    Assert,
    /// A `comptime match` subject, and each test its patterns compile to.
    MatchSubject,
}

impl ComptimeTest {
    /// The position the pin names when the test reads a run-time value
    /// ([`Checker::dynamic_value_error`]).
    pub(super) const fn dynamic_value_position(self) -> &'static str {
        match self {
            Self::If => "'comptime if' condition",
            Self::Assert => "'comptime assert' expression",
            Self::MatchSubject => "'match' subject",
        }
    }

    const fn context(self) -> &'static str {
        match self {
            Self::If => "comptime if condition",
            Self::Assert => "comptime assert condition",
            Self::MatchSubject => "match subject",
        }
    }

    const fn raising_call(self) -> &'static str {
        match self {
            Self::If => "cannot call raising function in 'comptime if' condition",
            Self::Assert => "cannot call raising function in 'comptime assert' expression",
            Self::MatchSubject => "cannot call raising function in boolean condition",
        }
    }
}

/// A call argument that forwards a variadic pack whole (`*args`, `*args^`)
/// while the pack is still a parameter.
pub(super) struct ForwardedPack {
    /// The collector binding the spread names.
    pub(super) binding: String,
    /// The pack as its bounded binder (`*Ts` with its declared bounds).
    pub(super) pack: Ty,
    /// Whether the spread carries the `^`.
    pub(super) transferred: bool,
    /// Whether the collector was declared `var`.
    pub(super) owned: bool,
}

/// An operand [`Checker::with_built_operands`] holds the built value of,
/// and the positions it was built in.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::checker) struct BuiltOperandKey {
    span: SourceSpan,
    comptime_positions: usize,
    lifting_positions: usize,
}

/// A callable a compile-time call applies by name
/// ([`Checker::called_application`]): a module `def`, a static method of a
/// struct, a struct's `__init__`, or an `@always_inline("builtin")` method
/// taking `self`. Its own compile-time parameters are any but an origin or
/// a callable, packs included; each runtime parameter is taken `read` or
/// `var` at a type a parameter expression holds ([`parameter_value_type`])
/// — a scalar, a `String` (the domain's `StringLiteral`), a `DType`, a
/// struct, its struct's `Self` or own parameters, or one of its own type
/// parameters — and so is each argument its positional collector takes,
/// at its element or at its type pack's; it has no keyword collector; and
/// it returns a scalar or a named type. A call binds its parameters as a
/// runtime call's do ([`Checker::resolve_use_params`]), its `where` clauses
/// included.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(in crate::checker) struct ApplicableFunction {
    /// The owner of its own compile-time parameters' binders, and its
    /// argument slots': declaration-relative, its listed name and its
    /// position among that name's overloads
    /// ([`mojito_symbol::symbol::applicable_owner`]), and a nested `def`'s
    /// name, as its check owns them.
    owner: String,
    /// The declaration it lists: a module `def`'s statement, a method's
    /// index among its struct's, or the struct itself for the synthesized
    /// fieldwise `__init__`. A source location is local to the check of
    /// its module, so a packaged entry, whose declaration no later check
    /// registers, has none.
    #[serde(skip)]
    site: Option<mojito_checked::checked::GenericSite>,
    /// The MIR declaration it names: its plain name, or, when its name is
    /// overloaded, the symbol its typed signature spells, once its
    /// signature classifies ([`Checker::classify_applicable_signatures`]),
    /// which its registered signature then reads; `None` until it does,
    /// and an unclassified callable is applied by no call.
    symbol: Option<String>,
    /// The enclosing binders a nested `def`'s generator is applied to
    /// before its own arguments, in the elaborator's order
    /// ([`NestedScope::binders`]); empty for a module declaration.
    #[serde(skip)]
    enclosing: Vec<ParamExpr>,
    /// Whether it is a static method or an `__init__` of a generic struct,
    /// which is applied to the instance it is called on, or constructs,
    /// before any other argument.
    on_instance: bool,
    /// What its `self` is, if it has one.
    self_slot: SelfSlot,
    /// The names of the callable's own compile-time parameters, in
    /// declared order: every declared binder until [`classify_entry`]
    /// replaces them with its classified argument binders.
    binders: Vec<String>,
    /// Those parameters classified as the callable's own check classifies
    /// them, and its result over them
    /// ([`Checker::classify_applicable_signatures`]); `None` until they
    /// classify, and a callable whose parameters do not is applied by no
    /// call.
    signature: Option<AppliedSignature>,
    /// Its runtime parameters, in declared order, but its collector.
    params: Vec<ApplicableParameter>,
    /// Its positional collector, which a call passes the run of its
    /// arguments at the collector's position, flat, as the pin's
    /// application keeps them (`total(n, Int(1))`).
    collector: Option<ApplicableCollector>,
    positional_only: Option<usize>,
    keyword_only: Option<usize>,
    /// The declared result: a scalar, `None`, a `DType`, a named struct, one
    /// of its own type parameters, or `Self`, which a call resolves at the instance
    /// it constructs or is called on. For a reference result it is the
    /// referent ([`Self::returns`]); for a named `out` result, the `out`
    /// parameter's type.
    result: Expr,
    /// How it returns its result.
    returns: ResultConvention,
    /// Whether it is declared `raises`, which no type or parameter argument
    /// may call.
    raises: bool,
    /// A refined initializer's `out self` annotation (`out self:
    /// Scalar[target_dtype]`): the type a construction's instance must
    /// unify with, inferring the initializer's own parameters, as the pin
    /// resolves the overload.
    refined_self: Option<Expr>,
    /// Whether it is an `@implicit` initializer.
    implicit: bool,
    /// The inline level its decorators name.
    pub(in crate::checker) inline: mojito_checked::declaration::InlineLevel,
    /// An `@always_inline("builtin")` body folded over
    /// [`super::annotations::builtin_body_binder`] slots, one per argument
    /// in [`Checker::called_application`]'s order, which a call substitutes
    /// its arguments into ([`Checker::fold_builtin_bodies`]).
    pub(in crate::checker) folded_body: Option<FoldedBody>,
    /// Whether it is builtin and its body, or a builtin it calls, holds a
    /// `comptime assert`, which the fold drops, so a run-time call over
    /// parameter operands folds it away
    /// ([`Checker::record_folded_builtin_call`]).
    pub(in crate::checker) assertions: BuiltinAssertions,
    /// Its `where` clauses as the declaration spells them.
    where_clauses: Vec<Expr>,
    /// The conditional conformance gating a synthesized member
    /// ([`mojito_ast::ast::MethodProvenance::SynthesizedDefault`]), whose
    /// compiled header condition joins its constraints.
    gate: Option<String>,
    /// Those clauses as its signature emits them, over its own declared
    /// binders and its struct's ([`Checker::compile_application_constraints`]):
    /// the callable's one emission, which its registered signature reads
    /// ([`Checker::emitted_def_constraints`]) or, when the early emission
    /// could not compile them, fills. `None` until they compile, and a
    /// callable whose clauses do not is applied by no call.
    pub(in crate::checker) constraints: Option<Vec<GenericConstraint>>,
}

/// Whether a builtin callable's fold drops a `comptime assert`
/// ([`ApplicableFunction::assertions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::checker) enum BuiltinAssertions {
    /// No assertion: its body, and every builtin it calls, asserts nothing.
    None,
    /// Its body, or a builtin it calls, holds one the fold drops.
    Dropped,
}

/// A folded `@always_inline("builtin")` body
/// ([`ApplicableFunction::folded_body`]).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(in crate::checker) enum FoldedBody {
    /// A function's or static method's result.
    Value(ParamExpr),
    /// The fields an `__init__` stores, in declaration order: a call is the
    /// struct value over them ([`mojito_types::param_expr::ParamContext::struct_value`]).
    Fields(Vec<(String, ParamExpr)>),
}

impl ApplicableFunction {
    /// The MIR declaration the elaborator runs ([`Self::symbol`]).
    pub(in crate::checker) fn symbol(&self) -> Option<&str> {
        self.symbol.as_deref()
    }

    /// The owner of its binders and argument slots: the key of its fold's
    /// demand ([`super::demand::Demand::Fold`]), which an
    /// entry has before its signature classifies, as its symbol may not.
    pub(in crate::checker) fn owner(&self) -> &str {
        &self.owner
    }

    /// Whether its signature has classified ([`Self::signature`]).
    pub(in crate::checker) const fn is_classified(&self) -> bool {
        self.signature.is_some()
    }

    /// Whether it lists a declaration of the module being checked.
    pub(in crate::checker) const fn is_local(&self) -> bool {
        self.site.is_some()
    }

    /// How many of its [`Self::argument_slots`] are run-time arguments, the
    /// last ones: `self`, the runtime parameters, and the collector.
    pub(in crate::checker) fn runtime_slot_count(&self) -> usize {
        self.params.len() + usize::from(self.takes_self()) + usize::from(self.collector.is_some())
    }

    /// The compile-time parameters, then `self`, then the runtime
    /// parameters, in [`Checker::called_application`]'s argument order, each
    /// declared as its slot's own binder
    /// ([`super::annotations::builtin_body_binder`]): a type parameter a type
    /// binder, and every other slot a value binder typed over them, `self`
    /// and a `Self` parameter typed `owner`: the struct template in its own
    /// scope, the instance at a call. A parameter type reading a value
    /// binder (`w: W[k]`, or an auto-parameterized `w: W`) reads its slot,
    /// so `w.v` in the body folds to the call's argument. A method's struct
    /// parameters are no slot: its body reads them as its struct's own
    /// binders, which a call binds from the instance. `None` for a slot typed `Self` without an
    /// `owner`, or a callable whose parameters have not classified.
    pub(in crate::checker) fn argument_slots(&self, owner: Option<&Ty>) -> Option<Vec<ParamDecl>> {
        let signature = self.signature.as_ref()?;
        let binder = |slot: usize, name: &str| {
            super::annotations::builtin_body_binder(&self.owner, slot, name)
        };
        let subst: TySubst = signature
            .decls
            .iter()
            .enumerate()
            .filter_map(|(slot, decl)| {
                let ParamDecl::Type {
                    id,
                    bounds,
                    callable_bound,
                    ..
                } = decl
                else {
                    return None;
                };
                let ty = TyKind::Param {
                    binder: binder(slot, decl.name()),
                    bounds: bounds.clone(),
                    callable_bound: callable_bound.clone(),
                    trait_param: None,
                };
                Some((id.clone(), ty.into()))
            })
            .collect();
        let context = mojito_types::param_expr::ParamContext::detached();
        let mut values = mojito_types::param_expr::ParamBindings::new();
        for (slot, decl) in signature.decls.iter().enumerate() {
            if let ParamDecl::Value { id, name, ty, .. } = decl {
                values.bind(
                    id.clone(),
                    context.decl_ref(
                        binder(slot, name).id,
                        name.trim_start_matches('*'),
                        mojito_types::param_expr::MetaTy::value(substitute(ty, &subst)),
                    ),
                );
            }
        }
        let slot_ty = |ty: &Ty| {
            let ty = substitute(ty, &subst);
            mojito_types::types::replace_parameters(&context, &ty, &values, 0).unwrap_or(ty)
        };
        let receiver = self
            .takes_self()
            .then(|| Some(("self", Some(owner?.clone()), false)));
        let mut slots = ParamDecl::argument_binders(&signature.decls)
            .map(|decl| match decl {
                ParamDecl::Value { name, ty, .. } => Some((name.as_str(), Some(ty.clone()), false)),
                ParamDecl::Type { name, .. } | ParamDecl::Origin { name, .. } => {
                    Some((name.as_str(), None, false))
                }
            })
            .chain(receiver)
            .chain(self.params.iter().map(|param| {
                Some((
                    param.name.as_str(),
                    Some(param.ty.resolved(owner)?.clone()),
                    false,
                ))
            }))
            .collect::<Option<Vec<_>>>()?;
        if let Some(collector) = &self.collector {
            let element = collector.element.resolved(owner)?.clone();
            slots.insert(
                self.collector_slot()?,
                (collector.name.as_str(), Some(element), true),
            );
        }
        Some(
            slots
                .into_iter()
                .enumerate()
                .map(|(slot, (name, ty, variadic))| {
                    let id = binder(slot, name).id;
                    if let Some(ty) = ty {
                        return ParamDecl::Value {
                            id,
                            name: name.to_string(),
                            ty: if variadic {
                                TyKind::ParamList(slot_ty(&ty)).into()
                            } else {
                                slot_ty(&ty)
                            },
                            default: None,
                            callable_default: None,
                            infer_only: false,
                            variadic,
                            constraints: Vec::new(),
                        };
                    }
                    let mut decl = signature.decls[slot].clone();
                    if let ParamDecl::Type {
                        id: declared,
                        default,
                        constraints,
                        ..
                    } = &mut decl
                    {
                        *declared = id;
                        *default = None;
                        constraints.clear();
                    }
                    decl
                })
                .collect(),
        )
    }

    /// Its own compile-time parameters as its signature declares them,
    /// which its `where` clauses read; `None` until they classify.
    pub(in crate::checker) fn declared_binders(&self) -> Option<&[ParamDecl]> {
        self.signature
            .as_ref()
            .map(|signature| signature.decls.as_slice())
    }

    /// Whether its classified signature, its result, a value parameter's
    /// type, or a runtime parameter's, holds an application of one of
    /// `symbols`.
    fn applies_any_of(&self, symbols: &HashSet<String>) -> bool {
        let Some(signature) = &self.signature else {
            return false;
        };
        let mut search = ApplicationSearch {
            symbols,
            found: false,
        };
        let declared = self
            .params
            .iter()
            .map(|param| &param.ty)
            .chain(self.collector.as_ref().map(|collector| &collector.element))
            .filter_map(|slot| match slot {
                SlotType::Declared(_, ty) => ty.as_ref(),
                _ => None,
            });
        let decl_types = signature
            .decls
            .iter()
            .filter_map(ParamDecl::value_element_ty);
        for ty in signature
            .result
            .iter()
            .chain(&signature.refined_self)
            .chain(declared)
            .chain(decl_types)
        {
            if search.found {
                break;
            }
            let _ = mojito_types::types::rewrite_ty(ty, &mut search);
        }
        search.found
    }

    /// Its constraints re-owned from its own declared binders onto `decls`,
    /// the binders of the same positions its registered signature declares:
    /// an overloaded callable's signature owns them by its typed symbol, or
    /// a provisional one, not its key. `None` until they compile, or when
    /// they do not re-own.
    fn emitted_constraints(
        &self,
        context: &mojito_types::param_expr::ParamContext,
        decls: &[ParamDecl],
    ) -> Option<Vec<GenericConstraint>> {
        let constraints = self.constraints.as_ref()?;
        reowned_constraints(context, self.declared_binders()?, decls, constraints)
    }

    /// Take `clauses`, emitted by its registered signature over its binders
    /// `decls`, as its constraints when none has emitted yet, each binder
    /// re-owned to the one its own declared binder at that position is.
    /// Clauses that do not re-own leave it applied by no call.
    fn publish_constraints(
        &mut self,
        context: &mojito_types::param_expr::ParamContext,
        decls: &[ParamDecl],
        clauses: Option<Vec<GenericConstraint>>,
    ) {
        if self.constraints.is_some() {
            return;
        }
        let Some(own) = self.declared_binders() else {
            return;
        };
        self.constraints =
            clauses.and_then(|clauses| reowned_constraints(context, decls, own, &clauses));
    }

    /// The [`Self::argument_slots`] position of its collector, which takes
    /// the run of a call's arguments from there: past its own compile-time
    /// parameters, its `self`, and the runtime parameters before it.
    fn collector_slot(&self) -> Option<usize> {
        self.collector
            .as_ref()
            .map(|collector| self.binders.len() + usize::from(self.takes_self()) + collector.index)
    }

    /// A call's flat `arguments` ([`Checker::called_application`]'s order)
    /// bound to its `slots` ([`Self::argument_slots`]): a type slot its
    /// argument's type, and its collector's run grouped into the one tuple
    /// a run-time call passes it. `None` when the arguments are not one
    /// call's.
    fn grouped_arguments(
        &self,
        slots: &[ParamDecl],
        arguments: &[ParamExpr],
    ) -> Option<Vec<TyArg>> {
        let mut grouped: Vec<TyArg> = arguments.iter().cloned().map(TyArg::expr).collect();
        if let Some(start) = self.collector_slot() {
            let run = (arguments.len() + 1).checked_sub(slots.len())?;
            let collected: Vec<TyArg> = grouped.drain(start..start.checked_add(run)?).collect();
            grouped.insert(start, TyArg::value_list(collected)?);
        }
        (grouped.len() == slots.len()).then(|| {
            slots
                .iter()
                .zip(grouped)
                .map(|(slot, argument)| match (slot, argument.as_type_value()) {
                    (ParamDecl::Type { .. }, Some(ty)) => TyArg::Ty(ty.clone()),
                    _ => argument,
                })
                .collect()
        })
    }

    /// Whether it is an `__init__`, whose result is the instance it
    /// constructs.
    pub(in crate::checker) fn constructs(&self) -> bool {
        self.self_slot == SelfSlot::Constructed
    }

    /// Whether it has a positional collector.
    pub(in crate::checker) const fn has_collector(&self) -> bool {
        self.collector.is_some()
    }

    /// Whether it is a method taking `self`.
    const fn takes_self(&self) -> bool {
        matches!(self.self_slot, SelfSlot::Receiver { .. })
    }

    /// Whether it is declared `raises`.
    pub(in crate::checker) const fn raises(&self) -> bool {
        self.raises
    }

    /// A refined initializer's `out self` annotation.
    pub(in crate::checker) const fn refined_self(&self) -> Option<&Expr> {
        self.refined_self.as_ref()
    }

    /// The declared result.
    pub(in crate::checker) const fn result(&self) -> &Expr {
        &self.result
    }

    /// Its `where` clauses as the declaration spells them.
    pub(in crate::checker) fn where_clauses(&self) -> &[Expr] {
        &self.where_clauses
    }

    /// The conditional conformance gating it, when it is a synthesized
    /// member.
    pub(in crate::checker) fn gate(&self) -> Option<&str> {
        self.gate.as_deref()
    }
}

/// A callable [`applicable_functions`] lists, with the name a call spells
/// and the body it declares.
pub(super) struct ApplicableDeclaration<'a> {
    pub(super) name: String,
    pub(super) function: ApplicableFunction,
    pub(super) body: &'a [Stmt],
    /// The struct statement declaring a static method or an `__init__`;
    /// `None` for a module `def`.
    pub(super) owner: Option<&'a Stmt>,
    /// The method it is, `None` for a module `def` or a synthesized
    /// fieldwise `__init__`.
    method: Option<&'a mojito_ast::ast::Method>,
    /// Its own compile-time parameters as it declares them.
    type_params: &'a [mojito_ast::ast::TypeParam],
}

/// A body being checked, as a nested `def` or lambda it declares is
/// referred to as a compile-time value ([`Checker::nested_function_ref`])
/// or applied by a compile-time call ([`Checker::list_nested_application`]):
/// the pin applies the nested function's generator to the enclosing
/// parameters.
pub(in crate::checker) struct NestedScope {
    /// The symbol the body lowers to, which names each `def` nested in it
    /// a compile-time call applies (`outer$mk`); `None` for a body none of
    /// whose nested `def`s such a call names: a lambda's, one its scope
    /// spells more than once, one with a capture list, or one whose binders
    /// are unknown ([`Self::applicable`]).
    symbol: Option<String>,
    /// Whether the binders in scope are known, so that a body nested here
    /// is its generator applied to them: a type or value pack to its list,
    /// a callable binder to the enclosing instance's function.
    applicable: bool,
    /// The binders in scope in the body, as the elaborator reads a nested
    /// body's generator: a method's struct's, then each enclosing
    /// declaration's `comptime for` indices and own binders, outermost
    /// first, origins erased.
    binders: Vec<ParamDecl>,
    /// How many times the body spells each nested `def`'s name.
    spellings: HashMap<String, usize>,
    /// The signatures of the nested `def`s bound so far in any block of
    /// the body, by name: a nested `def`'s identity is scoped to its
    /// enclosing function, though its name is looked up in its block.
    signatures: HashMap<String, Vec<Ty>>,
    /// The index binders of the body's own `comptime for` loops around
    /// the statement being checked, outermost first.
    loops: Vec<ParamDecl>,
    /// How many function bodies are open while this one is checked.
    depth: usize,
}

impl Checker {
    /// Open the body `body` lowering to `symbol`, whose binders in scope are
    /// `binders` ([`NestedScope`]), before its function scope opens; `None`
    /// for a body declared where no open body names its binders.
    pub(super) fn enter_nested_scope(
        &mut self,
        symbol: Option<String>,
        binders: Option<Vec<ParamDecl>>,
        body: &[Stmt],
    ) {
        let applicable = binders.is_some();
        let mut binders: Vec<ParamDecl> = binders
            .into_iter()
            .flatten()
            .filter(|decl| !matches!(decl, ParamDecl::Origin { .. }))
            .collect();
        let mut seen = HashSet::new();
        binders.retain(|decl| seen.insert(decl.id().clone()));
        // A body a failed check left open is no longer being checked.
        let depth = self.function_bases.len();
        self.nested_scopes.retain(|scope| scope.depth <= depth);
        self.nested_scopes.push(NestedScope {
            symbol: symbol.filter(|_| applicable),
            applicable,
            binders,
            spellings: nested_def_spellings(body),
            signatures: HashMap::new(),
            loops: Vec::new(),
            depth: self.function_bases.len() + 1,
        });
    }

    /// Record the signature `ty` of the nested `def` `name` bound in the
    /// body being checked, rejecting one an earlier `def` of that name in
    /// any block of the same body already declares, as the pin's
    /// "redefinition of function with identical signature" does: the
    /// nested functions of one body share its function scope.
    pub(super) fn declare_nested_signature(
        &mut self,
        name: &str,
        ty: &Ty,
    ) -> Result<(), TypeError> {
        let depth = self.function_bases.len();
        let Some(scope) = self
            .nested_scopes
            .last_mut()
            .filter(|scope| scope.depth == depth)
        else {
            return Ok(());
        };
        let declared = scope.signatures.entry(name.to_string()).or_default();
        if declared
            .iter()
            .any(|earlier| same_callable_signature(earlier, ty))
        {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        declared.push(ty.clone());
        Ok(())
    }

    /// Close the body [`Self::enter_nested_scope`] opened last.
    pub(super) fn leave_nested_scope(&mut self) {
        self.nested_scopes.pop();
    }

    /// The symbol and binders of the body of the nested `def` `name`, whose
    /// own binders are `decls`, declared in the body being checked: under
    /// that body's symbol, as the check names it once its uses are
    /// collected (`nested_lifted_name`), for the compile-time calls of the
    /// `def`s nested in it. `None` where no body being checked declares it.
    pub(super) fn nested_body_scope(
        &self,
        name: &str,
        lambda: bool,
        capture_list: bool,
        decls: &[ParamDecl],
    ) -> Option<(Option<String>, Vec<ParamDecl>)> {
        let parent = self
            .nested_scopes
            .last()
            .filter(|scope| scope.depth == self.function_bases.len())?;
        let symbol = parent
            .symbol
            .as_deref()
            .filter(|_| !lambda && !capture_list && parent.spellings.get(name) == Some(&1))
            .map(|parent| mojito_symbol::symbol::nested_lifted_name(parent, name));
        let binders = parent
            .binders
            .iter()
            .chain(&parent.loops)
            .chain(decls)
            .cloned()
            .collect();
        Some((symbol, binders))
    }

    /// The nested `def` or lambda whose (hidden) declaration is the node
    /// `syntax`, declared in the body being checked, applied to the binders
    /// in scope there: the pin's `#kgen.func.symbol` of the nested
    /// generator applied to the enclosing instance. The check names it by
    /// its check-time symbol
    /// ([`mojito_symbol::symbol::nested_check_name`]), which the
    /// collection of closure uses renames to the symbol the body is lifted
    /// to, as upstream's `liftClosure` renames every use of the nested op.
    /// `None` where the binders in scope are unknown
    /// ([`NestedScope::applicable`]).
    pub(super) fn nested_function_ref(&self, syntax: SyntaxId) -> Option<FuncSymbolRef> {
        let parent = self
            .nested_scopes
            .last()
            .filter(|scope| scope.depth == self.function_bases.len() && scope.applicable)?;
        Some(FuncSymbolRef {
            symbol: SymbolRef::new(mojito_symbol::symbol::nested_check_name(syntax)),
            arguments: parent
                .binders
                .iter()
                .chain(&parent.loops)
                .map(ParamDecl::own_argument)
                .collect(),
        })
    }

    /// Record the symbol of the nested `def` `stmt`, just bound in the body
    /// being checked, when it has no capture list or an empty one (`{}`),
    /// which the pin types as capture-free too
    /// ([`Self::nested_function_ref`]), for a read of it as a compile-time
    /// value ([`Self::nested_callable_symbol`]).
    pub(super) fn record_nested_symbol(&mut self, stmt: &Stmt) {
        let StmtKind::Def { name, captures, .. } = &stmt.kind else {
            return;
        };
        if captures.as_ref().is_none_or(CaptureList::is_empty)
            && let Some(binding) = self.lookup_owner(name)
            && let Some(symbol) = self.nested_function_ref(stmt.syntax_id)
        {
            self.nested_symbols.insert(binding, symbol);
        }
    }

    /// The symbol of the capture-free nested `def` or lambda `expr` (no
    /// capture list, or an empty `{}` one) reads as a compile-time value, generic or not, applied to the binders in scope
    /// where it is declared with its own binders left open
    /// ([`Self::nested_function_ref`]), or a bracket over such a `def`
    /// (`inner[5]`): that symbol applied next to the arguments the bracket
    /// bound, upstream's `#kgen.func.symbol` of the specialization. `None`
    /// for any other expression and for a body whose binders in scope are
    /// unknown.
    pub(super) fn nested_callable_symbol(&self, expr: &Expr) -> Option<FuncSymbolRef> {
        if let Some((name, _)) = expr.bracket_application() {
            let mut symbol = self.nested_binding_symbol(name)?;
            let bound = self.fact(&expr.source_span(), |facts| {
                facts
                    .generic_instantiation
                    .as_ref()
                    .map(|instantiation| &instantiation.arguments)
            })?;
            symbol.arguments.extend(bound);
            return Some(symbol);
        }
        match &expr.kind {
            ExprKind::Identifier(name) => self.nested_binding_symbol(name),
            ExprKind::Lambda { def } => match &def.kind {
                StmtKind::Def { captures, .. }
                    if captures.as_ref().is_none_or(CaptureList::is_empty) =>
                {
                    self.nested_function_ref(def.syntax_id)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// `f` run inside a `comptime for` of the body being checked whose
    /// index is the binder `index`, over which the `def`s nested in the
    /// loop are generators too.
    pub(super) fn in_comptime_loop<T>(
        &mut self,
        index: ParamDecl,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let depth = self.function_bases.len();
        let counted = self
            .nested_scopes
            .last_mut()
            .filter(|scope| scope.depth == depth)
            .map(|scope| scope.loops.push(index))
            .is_some();
        let result = f(self);
        if counted && let Some(scope) = self.nested_scopes.last_mut() {
            scope.loops.pop();
        }
        result
    }

    /// List the nested `def` `stmt`, just bound in the body being checked,
    /// as a callable a compile-time call applies by name: the generator the
    /// elaborator runs under the symbol MIR gives it, applied to the
    /// binders in scope where it is declared before its own arguments
    /// ([`ApplicableFunction::enclosing`]). Whether a call captures nothing
    /// is the call's question ([`Self::compile_time_callee`]).
    pub(super) fn list_nested_application(&mut self, stmt: &Stmt) {
        let StmtKind::Def { name, captures, .. } = &stmt.kind else {
            return;
        };
        let Some((Some(symbol), enclosing)) =
            self.nested_body_scope(name, false, captures.is_some(), &[])
        else {
            return;
        };
        let Some(binding) = self.lookup_owner(name) else {
            return;
        };
        let Some(mut declaration) =
            applicable_declarations(std::slice::from_ref(stmt), &*self.overload_sets).pop()
        else {
            return;
        };
        let function = &mut declaration.function;
        // Its own binders are owned by its name, as its check owns them.
        function.owner.clone_from(name);
        function.symbol = Some(symbol);
        function.enclosing = enclosing
            .iter()
            .map(|decl| match decl {
                ParamDecl::Value { ty, .. } => super::annotations::value_parameter_expr(decl, ty),
                _ => self.param_context.decl_ref(
                    decl.id().clone(),
                    decl.spelling(),
                    mojito_types::param_expr::MetaTy::Type,
                ),
            })
            .collect();
        let Some((signature, params)) = self.applied_signature(&declaration) else {
            return;
        };
        classify_entry(&mut declaration.function, signature, params);
        if declaration.function.constraints.is_none() {
            declaration.function.constraints =
                self.in_signature_clause_scope(&declaration, |checker, _| {
                    declaration
                        .function
                        .where_clauses()
                        .iter()
                        .map(|clause| checker.compile_where_clause(clause))
                        .collect::<Result<Vec<_>, _>>()
                        .ok()
                });
        }
        self.nested_applications
            .insert(binding, vec![declaration.function]);
    }

    /// List the wrapper of a trait default that struct `declaration`
    /// inherits, `method`, its `method_index`-th member, as a callable a compile-time
    /// call applies under `Type.method`: its signature is the one its
    /// registration resolved from the trait's (`signature`), lowered to
    /// `lowered`, as upstream's `synthesizeDefaultTraitMethodWrapper` gives
    /// the wrapper the resolved trait function signature, so `a != b` over
    /// `Equatable`'s `__ne__` applies the struct's member. A wrapper whose
    /// receiver or parameters take no compile-time value, that collects
    /// arguments, or that returns a reference is listed for no call.
    pub(super) fn list_default_wrapper(
        &mut self,
        declaration: &super::StructDeclaration<'_>,
        method: &str,
        method_index: usize,
        lowered: &str,
        params: &[mojito_checked::checked::SignatureParam],
        signature: &super::MethodSig,
    ) {
        let Some(self_ty) = self.self_ty.clone() else {
            return;
        };
        let passed = |convention: Option<ArgConvention>| {
            matches!(
                convention,
                None | Some(ArgConvention::Imm | ArgConvention::Var | ArgConvention::Ref)
            )
        };
        if signature.variadic.is_some()
            || signature.kw_variadic.is_some()
            || signature.ref_return.is_some()
            || !signature.has_self
            || !passed(signature.self_convention)
            || params.len() != signature.params.len()
        {
            return;
        }
        let slot = |ty: &Ty| {
            if *ty == self_ty {
                Some(SlotType::Owner)
            } else {
                parameter_value_type(ty).then(|| SlotType::Declared(None, Some(ty.clone())))
            }
        };
        // A defaulted parameter's default is the trait member's, which a
        // call omitting it does not reach here: every argument is spelled.
        let Some(applicable_params) = params
            .iter()
            .zip(&signature.params)
            .map(|(param, ty)| {
                (param.kind == mojito_ast::ast::ParamKind::Regular && passed(param.convention))
                    .then_some(())?;
                Some(ApplicableParameter {
                    name: param.name.clone(),
                    ty: slot(ty)?,
                    default: None,
                    by_reference: param.convention == Some(ArgConvention::Ref),
                    convention: param.convention,
                })
            })
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let decls = ParamDecl::argument_decls(&signature.declared);
        // Its `where` clauses are its registered availability, over the
        // binders its signature declares.
        if decls.len() != signature.declared.len() && !signature.availability.is_empty() {
            return;
        }
        let (result, applied_result) = if signature.ret == self_ty {
            (Expr::from(ExprKind::Identifier("Self".to_string())), None)
        } else {
            (Expr::from(ExprKind::None), Some(signature.ret.clone()))
        };
        let name = format!("{}.{method}", declaration.name);
        let ordinal = self.applicable_functions.get(&name).map_or(0, Vec::len);
        let function = ApplicableFunction {
            owner: mojito_symbol::symbol::applicable_owner(&name, ordinal),
            site: Some(mojito_checked::checked::GenericSite::Method {
                module: declaration.module.clone(),
                declaration: declaration.name.to_string(),
                method: method_index,
            }),
            symbol: Some(lowered.to_string()),
            enclosing: Vec::new(),
            on_instance: !declaration.type_params.is_empty(),
            self_slot: SelfSlot::Receiver {
                by_reference: signature.self_convention == Some(ArgConvention::Ref),
            },
            binders: decls.iter().map(|decl| decl.name().to_string()).collect(),
            signature: Some(AppliedSignature {
                decls,
                result: applied_result,
                refined_self: None,
            }),
            params: applicable_params,
            collector: None,
            positional_only: signature.positional_only,
            keyword_only: signature.keyword_only,
            result,
            returns: ResultConvention::Value,
            raises: signature.raises,
            refined_self: None,
            implicit: false,
            inline: mojito_checked::declaration::InlineLevel::Automatic,
            folded_body: None,
            assertions: BuiltinAssertions::None,
            where_clauses: Vec::new(),
            gate: None,
            constraints: Some(signature.availability.clone()),
        };
        match self.applicable_functions.get_mut(&name) {
            Some(overloads) => overloads.push(function),
            None => {
                self.applicable_functions.insert(name, vec![function]);
            }
        }
    }

    /// The nested `def` a call of `name` applies, when `name` is a nested
    /// `def` that captures nothing the check listed
    /// ([`Self::list_nested_application`]).
    pub(super) fn nested_application(&self, name: &str) -> Option<&[ApplicableFunction]> {
        if !self.compile_time_callee(name) {
            return None;
        }
        self.nested_applications
            .get(&self.lookup_owner(name)?)
            .map(Vec::as_slice)
    }

    /// The symbol of the capture-free nested `def` the binding `name` holds
    /// ([`Self::record_nested_symbol`]), its own binders left open.
    fn nested_binding_symbol(&self, name: &str) -> Option<FuncSymbolRef> {
        let function = self
            .lookup(name)
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_)));
        if !function || !self.compile_time_callee(name) {
            return None;
        }
        self.nested_symbols.get(&self.lookup_owner(name)?).cloned()
    }
}

/// Whether a compile-time value declared of type `ty` may be a type: `ty`
/// is a type of types (a trait metatype, `AnyType`'s own type, a
/// trait-valued binder's dependent type, a pack's list, a generator).
pub(super) fn admits_type(ty: &Ty) -> bool {
    matches!(
        ty.kind(),
        TyKind::TypeType
            | TyKind::Trait(_)
            | TyKind::AnyTrait(_)
            | TyKind::Dependent(_)
            | TyKind::ParamList(_)
            | TyKind::Generator(_)
    )
}

/// The rejection of a raw parameter list (`KGENParamList[T]`, a pack's
/// `vs.values`) read as a runtime value, which the pin materializes and
/// Mojito does not.
pub(super) fn raw_list_runtime_read(meta: &mojito_types::param_expr::MetaTy) -> TypeError {
    let spelled = meta
        .value_ty()
        .map_or_else(|| meta.to_string(), |ty| ty.to_string());
    TypeError::Unsupported(format!(
        "a raw parameter list ('{spelled}') read at run time is not supported; \
         read it through 'ParameterList[...]'"
    ))
}

/// The value and type of the attribute `` __mlir_attr.`text` ``.
///
/// An untyped attribute is upstream's `!kgen.deferred` constant
/// ([`CtValue::MlirAttr`]); a `#pop.fmf<…>` one must spell a fast-math
/// flag, as the pin's attribute parser rejects any other where it is
/// written. A typed one, whose type follows a colon outside
/// the attribute's brackets, is a constant of that type: a
/// `` `#kgen.simd<…> : !kgen.scalar<dt>` `` (or `!kgen.simd<n, dt>`) lane
/// constant of the storage type, held as its vector, and an
/// `` `7 : index` `` builtin `index`, and a
/// `` `#pop.array<i, …> : !pop.array<n, index>` `` array of `n` indices,
/// a typed [`CtValue::PopArray`], and a
/// `` `#kgen.dtype.constant<si64> : !kgen.dtype` `` dtype constant, a
/// [`CtValue::Dtype`]. Any other typed attribute is outside the subset.
pub(super) fn mlir_attribute(text: &str) -> Result<(CtValue, Ty), TypeError> {
    let mut depth = 0_usize;
    let colon = text.char_indices().find_map(|(at, c)| {
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        (c == ':' && depth == 0).then_some(at)
    });
    let Some(colon) = colon else {
        if text.starts_with(mojito_types::mlir::FASTMATH_ATTRIBUTE_PREFIX)
            && !mojito_types::mlir::is_fastmath_attribute(text)
        {
            return Err(TypeError::BadCall {
                func: "__mlir_attr".to_string(),
                reason: "invalid MLIR attribute: failed to parse POP_FastmathFlagsAttr \
                         parameter 'value' which is to be a `::M::KGEN::POP::FastmathFlags`"
                    .to_string(),
            });
        }
        return Ok((
            CtValue::MlirAttr(text.to_string()),
            TyKind::KgenDeferred.into(),
        ));
    };
    let (body, ty) = (text[..colon].trim(), text[colon + 1..].trim());
    if let Some(array) = index_array_attribute(body, ty) {
        return array;
    }
    if let Some(dtype) = dtype_attribute(body, ty) {
        return dtype;
    }
    typed_mlir_attribute(body, ty).ok_or_else(|| {
        TypeError::Unsupported(format!(
            "the typed attribute '__mlir_attr.`{text}`' is outside the subset; only an untyped \
             '{}' attribute, a '#kgen.simd<...>' constant of a '!kgen.scalar<dtype>' or \
             '!kgen.simd<width, dtype>' type, an integer of type 'index', a \
             '#pop.array<...>' of type '!pop.array<size, index>', a \
             '#kgen.dtype.constant<...>' of type '!kgen.dtype', and a \
             '#kgen.target<...>' or '#kgen.param.expr<current_target>' of type \
             '!kgen.target' are read",
            mojito_types::types::KGEN_DEFERRED_TYPE_SPELLING
        ))
    })
}

/// [`mlir_attribute`] as a parameter expression, beside its type: KGEN's
/// `#kgen.param.expr<current_target>` is the compilation target's
/// application ([`ParamContext::current_target`]), which the elaborator
/// answers, and any other attribute is the constant it spells.
pub(super) fn mlir_attribute_expr(
    context: &ParamContext,
    text: &str,
) -> Result<(ParamExpr, Ty), TypeError> {
    let shape: String = text.split_whitespace().collect();
    if shape == "#kgen.param.expr<current_target>:!kgen.target" {
        return Ok((context.current_target(), TyKind::KgenTarget.into()));
    }
    let (value, ty) = mlir_attribute(text)?;
    Ok((context.typed_constant(value, &ty).map_err(param_error)?, ty))
}

/// The rejection of an untyped `__mlir_attr` read at run time outside a
/// body that returns `!kgen.deferred`, which the pin elides and Mojito does
/// not hold.
pub(super) fn kgen_deferred_runtime_read() -> TypeError {
    TypeError::Unsupported(format!(
        "a '{}' value read at run time is not supported; only a compile-time position or a \
         function returning one reads it",
        mojito_types::types::KGEN_DEFERRED_TYPE_SPELLING
    ))
}

/// The rejection of a run-time call whose result is `!kgen.deferred`,
/// which the pin cannot lower.
pub(super) fn kgen_deferred_runtime_call(callee: &str) -> TypeError {
    TypeError::Unsupported(format!(
        "failed to convert call result type: '{callee}' returns '{}', which only a \
         compile-time position may call",
        mojito_types::types::KGEN_DEFERRED_TYPE_SPELLING
    ))
}

/// The callables a compile-time call applies by name
/// ([`Checker::called_application`]), every overload under the name a call
/// spells: `h` for a module `def`, `S.f` for a static method.
pub(super) fn applicable_functions(
    stmts: &[Stmt],
    overloads: &impl mojito_symbol::symbol::OverloadLookup,
) -> HashMap<String, Vec<ApplicableFunction>> {
    let mut functions = HashMap::<String, Vec<ApplicableFunction>>::new();
    for declaration in applicable_declarations(stmts, overloads) {
        functions
            .entry(declaration.name)
            .or_default()
            .push(declaration.function);
    }
    functions
}

/// [`applicable_functions`]' callables in source order, each with its body.
pub(super) fn applicable_declarations<'a>(
    stmts: &'a [Stmt],
    overloads: &impl mojito_symbol::symbol::OverloadLookup,
) -> Vec<ApplicableDeclaration<'a>> {
    let mut declarations = Vec::new();
    let mut listed = HashMap::<String, usize>::new();
    let mut owner = |name: &str| {
        let ordinal = listed.entry(name.to_string()).or_default();
        *ordinal += 1;
        mojito_symbol::symbol::applicable_owner(name, *ordinal - 1)
    };
    for statement in stmts {
        match &statement.kind {
            StmtKind::Def {
                name,
                decorators,
                type_params,
                params,
                positional_only,
                keyword_only,
                captures: None,
                raises,
                ret,
                ret_reference,
                where_clauses,
                body,
                ..
            } => {
                // A `def` without `->` returns `None`, as `-> None` does.
                let shape = ApplicableShape {
                    decorators,
                    type_params,
                    params,
                    positional_only: *positional_only,
                    keyword_only: *keyword_only,
                    raises: *raises,
                    ret: ret
                        .clone()
                        .filter(|ret| !ret.is_sentinel())
                        .unwrap_or_else(|| Expr::from(ExprKind::None)),
                    reference: ret_reference.is_some(),
                    where_clauses,
                    gate: None,
                };
                let symbol =
                    (!overloads.function_is_overloaded(name, params.len())).then(|| name.clone());
                let site = mojito_checked::checked::GenericSite::Function {
                    module: statement.module.clone(),
                    declaration: statement.span,
                    syntax: statement.syntax_id,
                };
                declarations.extend(
                    shape
                        .applicable(owner(name), symbol, site, false, SelfSlot::None)
                        .map(|function| ApplicableDeclaration {
                            name: name.clone(),
                            function,
                            body,
                            owner: None,
                            method: None,
                            type_params,
                        }),
                );
            }
            StmtKind::Struct {
                name,
                type_params,
                methods,
                fields,
                fieldwise_init,
                ..
            } => {
                let on_instance = !type_params.is_empty();
                // A construction calls its `__init__` under the struct's
                // name, its `out self` the result.
                let constructed = Expr::new(ExprKind::Identifier(name.clone()), statement.span);
                let mut list =
                    |source: String,
                     function: Option<ApplicableFunction>,
                     method: Option<&'a mojito_ast::ast::Method>| {
                        declarations.extend(function.map(|function| ApplicableDeclaration {
                            name: source,
                            function,
                            body: method.map_or(&[], |method| method.body.as_slice()),
                            owner: Some(statement),
                            method,
                            type_params: method.map_or(&[], |method| method.type_params.as_slice()),
                        }));
                    };
                if mojito_checked::unit::synthesizes_fieldwise_constructor(
                    *fieldwise_init,
                    methods.iter().map(super::calls::lifecycle_method_name),
                ) {
                    let params: Vec<_> = fields
                        .iter()
                        .map(|field| mojito_ast::ast::FnParam {
                            name: field.name.clone(),
                            ty: field.ty.clone(),
                            default: None,
                            kind: mojito_ast::ast::ParamKind::Regular,
                            convention: None,
                            origin: None,
                        })
                        .collect();
                    let shape = ApplicableShape {
                        decorators: &[],
                        type_params: &[],
                        params: &params,
                        positional_only: None,
                        keyword_only: None,
                        raises: false,
                        ret: constructed.clone(),
                        reference: false,
                        where_clauses: &[],
                        gate: None,
                    };
                    let site = mojito_checked::checked::GenericSite::Struct {
                        module: statement.module.clone(),
                        declaration: name.clone(),
                    };
                    list(
                        name.clone(),
                        shape.applicable(
                            owner(name),
                            Some(format!("{name}.__init__")),
                            site,
                            on_instance,
                            SelfSlot::Constructed,
                        ),
                        None,
                    );
                }
                for (index, method) in methods.iter().enumerate() {
                    // A name the struct does not overload is its plain
                    // `Type.method` symbol.
                    let plain = {
                        let source = format!(
                            "{name}.{}",
                            mojito_symbol::symbol::lifecycle_method_name(method)
                        );
                        (!overloads.method_is_overloaded(&source, method.params.len()))
                            .then_some(source)
                    };
                    // The index `register_struct_method_signatures` registers
                    // the method's signature at.
                    let site = mojito_checked::checked::GenericSite::Method {
                        module: statement.module.clone(),
                        declaration: name.clone(),
                        method: index,
                    };
                    if method.name == "__init__"
                        && method.self_convention == Some(ArgConvention::Out)
                    {
                        let shape = ApplicableShape {
                            decorators: &method.decorators,
                            type_params: &method.type_params,
                            params: &method.params,
                            positional_only: method.positional_only,
                            keyword_only: method.keyword_only,
                            raises: method.raises,
                            ret: constructed.clone(),
                            reference: false,
                            where_clauses: &method.where_clauses,
                            gate: synthesized_gate(method),
                        };
                        let function = shape
                            .applicable(
                                owner(name),
                                plain,
                                site,
                                on_instance,
                                SelfSlot::Constructed,
                            )
                            .map(|function| ApplicableFunction {
                                refined_self: method
                                    .self_type
                                    .clone()
                                    .filter(|refined| !refined.is_sentinel()),
                                ..function
                            });
                        list(name.clone(), function, Some(method));
                        continue;
                    }
                    // A method's `self` is its receiver, taken by value
                    // (`read`, `var`) or stored in compile-time memory
                    // (`ref`), as the pin applies `a.method()`; a `mut`,
                    // `deinit`, or `out` receiver takes no compile-time
                    // value. A static method without `->` returns `None`.
                    if method.has_self
                        && !matches!(
                            method.self_convention,
                            None | Some(
                                ArgConvention::Imm | ArgConvention::Var | ArgConvention::Ref
                            )
                        )
                    {
                        continue;
                    }
                    let Some(ret) = method.ret.as_ref().map_or_else(
                        || (!method.has_self).then(|| Expr::from(ExprKind::None)),
                        |ret| (!ret.is_sentinel()).then(|| ret.clone()),
                    ) else {
                        continue;
                    };
                    let shape = ApplicableShape {
                        decorators: &method.decorators,
                        type_params: &method.type_params,
                        params: &method.params,
                        positional_only: method.positional_only,
                        keyword_only: method.keyword_only,
                        raises: method.raises,
                        ret,
                        reference: method.ret_reference.is_some(),
                        where_clauses: &method.where_clauses,
                        gate: synthesized_gate(method),
                    };
                    let source = format!("{name}.{}", method.name);
                    let function_owner = owner(&source);
                    list(
                        source,
                        shape.applicable(
                            function_owner,
                            plain,
                            site,
                            on_instance,
                            if method.has_self {
                                SelfSlot::Receiver {
                                    by_reference: method.self_convention
                                        == Some(ArgConvention::Ref),
                                }
                            } else {
                                SelfSlot::None
                            },
                        ),
                        Some(method),
                    );
                }
            }
            _ => {}
        }
    }
    declarations
}

/// The name [`applicable_functions`] lists module `def` `statement` under,
/// and the site its entry is found by.
fn def_entry_site(statement: &Stmt) -> Option<(&str, mojito_checked::checked::GenericSite)> {
    let StmtKind::Def { name, .. } = &statement.kind else {
        return None;
    };
    Some((
        name,
        mojito_checked::checked::GenericSite::Function {
            module: statement.module.clone(),
            declaration: statement.span,
            syntax: statement.syntax_id,
        },
    ))
}

/// The name [`applicable_functions`] lists method `m`, the `method`-th of
/// struct `declaration`, under (an `out self` initializer's the struct's),
/// and the site its entry is found by.
fn method_entry_site(
    declaration: &super::StructDeclaration<'_>,
    method: usize,
    m: &mojito_ast::ast::Method,
) -> (String, mojito_checked::checked::GenericSite) {
    let structure = declaration.name;
    let listed = if m.name == "__init__" && m.self_convention == Some(ArgConvention::Out) {
        structure.to_string()
    } else {
        format!("{structure}.{}", m.name)
    };
    let site = mojito_checked::checked::GenericSite::Method {
        module: declaration.module.clone(),
        declaration: structure.to_string(),
        method,
    };
    (listed, site)
}

/// `clauses` over the binders `from` with each binder re-owned to the one
/// of the same position in `to`; `None` when one does not re-own.
fn reowned_constraints(
    context: &mojito_types::param_expr::ParamContext,
    from: &[ParamDecl],
    to: &[ParamDecl],
    clauses: &[GenericConstraint],
) -> Option<Vec<GenericConstraint>> {
    if from
        .iter()
        .map(ParamDecl::id)
        .eq(to.iter().map(ParamDecl::id))
    {
        return Some(clauses.to_vec());
    }
    let bindings = mojito_types::types::own_parameter_bindings(from, to);
    clauses
        .iter()
        .map(|clause| {
            mojito_types::types::replace_constraint_parameters(context, clause, &bindings).ok()
        })
        .collect()
}

impl Checker {
    /// A `comptime if` condition must be a compile-time `Bool`: a generic
    /// constraint over the parameters in scope (`T == Int`, `n == 0`,
    /// `conforms_to(T, Copyable)`, a `TypeList` proposition, a predicate
    /// alias), or an ordinary `Bool` expression over compile-time bindings
    /// (a `comptime for` variable, a `Bool` parameter). It is typed, never
    /// evaluated: selection is the elaborator's. Every leaf under
    /// `not`/`and`/`or`, and the whole condition, is recorded on its span
    /// (`SemanticAdjustment::ComptimeCondition`) for the MIR branch: a leaf
    /// the constraint compiler does not close — an application, a `Bool`
    /// binding — is its parameter expression compared with `True`
    /// ([`Self::evaluated_condition`]). What is recorded is the
    /// condition's `Bool` parameter value, the one `i1` attribute upstream's
    /// `hlcf.comptime.if` takes, composed leaf by leaf
    /// ([`Self::check_ct_bool`]). The constraint the condition compiles to
    /// is returned for the assumptions it introduces, never recorded.
    pub(super) fn check_comptime_condition(
        &self,
        cond: &Expr,
        test: ComptimeTest,
    ) -> Result<GenericConstraint, TypeError> {
        self.compile_comptime_condition(cond, test)
            .map(|condition| condition.constraint)
    }

    /// A `comptime if` or `comptime assert` condition compiled to both its
    /// bound reading and its canonical parameter value, and recorded.
    fn compile_comptime_condition(
        &self,
        cond: &Expr,
        test: ComptimeTest,
    ) -> Result<CompiledCondition, TypeError> {
        let _position = self.comptime_position();
        let inlined = self.inline_local_comptime_values(cond);
        let condition = self.check_ct_bool(&inlined, test)?;
        self.record_comptime_condition(cond, &condition);
        Ok(condition)
    }

    /// A `comptime assert`: its condition is checked as a `comptime if`
    /// condition is, never judged here — the elaborator judges it per
    /// reached instance, and its message is a compile-time string
    /// ([`Self::check_assert_message`]). The condition's bound reading,
    /// for the knowledge it introduces. A condition the pin's parameter
    /// canonicalizer folds to `False` — a closed one, or an open one such as
    /// `n != n` or `False and n == 2` — is recorded as a failing assertion,
    /// which ends every path through it.
    pub(super) fn check_comptime_assert(
        &self,
        cond: &Expr,
        message: Option<&Expr>,
    ) -> Result<GenericConstraint, TypeError> {
        let CompiledCondition { constraint, value } =
            self.compile_comptime_condition(cond, ComptimeTest::Assert)?;
        if let Some(message) = message {
            self.check_assert_message(message)?;
        }
        if value.as_bool() == Some(false)
            || matches!(
                self.fold_closed_constraint(constraint.clone()),
                GenericConstraint::Bool(false)
            )
        {
            self.record_at(cond.source_span()).failing_assertion = true;
        }
        Ok(constraint)
    }

    /// A `comptime assert` message: a compile-time expression converting
    /// to a `StringSpan`, which upstream's `emitStringExprAsDataToStr`
    /// makes the assertion's string attribute — a literal, or a `String`
    /// or `StaticString` expression over the parameters in scope
    /// (`String("n is ") + String(n)`, `"lit" + "eral"`). A template string
    /// is first the `String` it writes, the construction
    /// `String(t"n is {n}")` spelled in its place. Recorded on the
    /// message's span as the parameter expression it denotes, or the
    /// application of the function lifted for it, which the elaborator
    /// evaluates for an instance the assertion fails.
    fn check_assert_message(&self, message: &Expr) -> Result<(), TypeError> {
        use mojito_types::ct::CtValue;
        let value = if let ExprKind::Str(text) = &message.kind {
            self.param_context
                .constant(CtValue::Str(text.clone()))
                .map_err(|error| TypeError::InvariantViolation(error.to_string()))?
        } else {
            self.reject_dynamic_condition(message, ComptimeTest::Assert)?;
            let _position = self.comptime_position();
            let spelled =
                matches!(message.kind, ExprKind::TString { .. }).then(|| written_string(message));
            let written = spelled.as_ref().unwrap_or(message);
            let ty = self.infer(written)?;
            if let Some(construction) = &spelled {
                self.record_spelled_construction(message, construction.clone(), &ty)?;
            }
            let stringish = ty.is_string_literal()
                || matches!(ty.kind(), TyKind::KgenString)
                || ty
                    .kind()
                    .as_non_pointer_struct()
                    .is_some_and(|(name, args)| {
                        (args.is_empty() && mojito_types::types::is_stdlib_string_struct(name))
                            || mojito_types::types::is_stdlib_string_span_struct(name)
                    });
            if !stringish {
                return Err(TypeError::Unsupported(format!(
                    "cannot implicitly convert '{ty}' to a `StringSpan`"
                )));
            }
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(written).or_else(|error| {
                self.lifted_application(written)
                    .or_else(|| self.requested_message(written, ty))
                    .ok_or(error)
            })?
        };
        self.record_at(message.source_span()).comptime_value = Some(Box::new(value));
        Ok(())
    }

    /// The application of the function MIR lifts for a message `message`
    /// of type `ty` no other route compiles (`StaticString(_get_kgen_string
    /// ["a", "b"]())`): the message is a compile-time value whatever it
    /// constructs, as a local `comptime` binding's initializer is
    /// ([`Self::requested_binding`]). `None` when it reads a run-time value.
    fn requested_message(&self, message: &Expr, ty: Ty) -> Option<ParamExpr> {
        if !self.reads_compile_time_alone(message) {
            return None;
        }
        let application = self.named_application(message, &names_read(message), ty)?;
        self.lifted_expressions
            .borrow_mut()
            .insert(message.source_span(), application.clone());
        Some(application)
    }

    /// Whether the condition of a conditional expression is a parameter
    /// value, which upstream's `IfElseOpNode` lowers as `hlcf.comptime.if`
    /// (`getIfPValue`): a `Bool` literal, a `Bool` compile-time binding, a
    /// `comptime(e)`, a conformance or trivial-type predicate, a `TypeList`
    /// proposition, `not` of one, or a comparison of compile-time scalars or
    /// of types. `and`/`or` and a nested conditional are run-time `hlcf.if`s, a call of
    /// an ordinary function a run-time value, so none of those is one.
    pub(super) fn parameter_valued_condition(&self, cond: &Expr) -> bool {
        match &cond.kind {
            ExprKind::Bool(_) => true,
            ExprKind::Prefix(PrefixOp::Not, inner) => self.parameter_valued_condition(inner),
            ExprKind::Identifier(_) | ExprKind::Member { .. } => self
                .parameter_value_ty(cond)
                .is_some_and(|ty| ty.kind().is_bool()),
            ExprKind::Call { name, args, .. } => {
                (name == "comptime" || name == "conforms_to") && !args.is_empty()
            }
            _ if cond.bracket_application().is_some() => {
                self.predicate_alias_application(cond).is_some()
                    || predicate_spelling(cond).is_some_and(|name| {
                        mojito_types::types::trivial_predicate_name(name).is_some()
                    })
            }
            ExprKind::Invoke { .. } => {
                matches!(self.compile_typelist_proposition(cond), Ok(Some(_)))
            }
            ExprKind::Infix(
                InfixOp::Eq | InfixOp::Ne | InfixOp::Lt | InfixOp::Le | InfixOp::Gt | InfixOp::Ge,
                left,
                right,
            ) => {
                (self.parameter_valued_scalar(left) && self.parameter_valued_scalar(right))
                    || [left, right]
                        .iter()
                        .all(|operand| matches!(self.comptime_type_operand(operand), Ok(Some(_))))
            }
            _ => false,
        }
    }

    /// The type of the parameter value `operand` names: a value binder, a
    /// `comptime for` variable, a local or module `comptime` binding, or the
    /// enclosing struct's value parameter (`Self.flag`).
    pub(super) fn parameter_value_ty(&self, operand: &Expr) -> Option<&Ty> {
        match &operand.kind {
            ExprKind::Identifier(name)
                if self.is_compile_time_binding(name)
                    || self.lookup_owner(name).is_some_and(|owner| {
                        self.value_parameter_owners.contains(&owner)
                            || self.is_comptime_binding_owner(owner)
                    }) =>
            {
                self.lookup(name)
            }
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
                self.self_decls.iter().find_map(|decl| match decl {
                    ParamDecl::Value {
                        name,
                        ty,
                        variadic: false,
                        ..
                    } if name == field => Some(ty),
                    _ => None,
                })
            }
            _ => None,
        }
    }

    /// Record the `Bool` parameter value `value` of a compile-time test at
    /// `cond` and at each spelling the check gave it: a condition the check
    /// respelled (`Cur.lowers` over a type alias `Cur`, then the alias's own
    /// member read) reaches HIR as its last spelling, which holds the
    /// value.
    pub(super) fn record_condition_through_spellings(&self, cond: &Expr, value: &ParamExpr) {
        let mut spelled = Some(cond.clone());
        while let Some(expression) = spelled {
            self.record_at(expression.source_span()).comptime_condition = Some(value.clone());
            spelled = self.spelled_construction(&expression);
        }
    }

    /// Record `condition`'s value as the compile-time reading of `cond`.
    fn record_comptime_condition(&self, cond: &Expr, condition: &CompiledCondition) {
        self.record_condition_through_spellings(cond, &condition.value);
    }

    /// Whether `operand` of a comparison is a parameter value whose builtin
    /// operators fold at compile time: an integer or `Bool` literal, or a
    /// `Bool` or integral scalar (`Int`, `UInt8`, ...) parameter value,
    /// under arithmetic. A float's
    /// comparison is a run-time value, as the pin has it.
    fn parameter_valued_scalar(&self, operand: &Expr) -> bool {
        match &operand.kind {
            ExprKind::Int(_) | ExprKind::Bool(_) => true,
            ExprKind::Identifier(_) | ExprKind::Member { .. } => {
                self.parameter_value_ty(operand).is_some_and(|ty| {
                    ty.is_bool()
                        || ty.kind().is_int_literal()
                        || ty
                            .kind()
                            .known_simd()
                            .is_some_and(|(dtype, width)| width == 1 && dtype.is_integral())
                })
            }
            ExprKind::Prefix(PrefixOp::Neg | PrefixOp::Invert | PrefixOp::Pos, inner) => {
                self.parameter_valued_scalar(inner)
            }
            ExprKind::Infix(
                InfixOp::Add
                | InfixOp::Sub
                | InfixOp::Mul
                | InfixOp::Div
                | InfixOp::FloorDiv
                | InfixOp::Mod
                | InfixOp::Shl
                | InfixOp::Shr
                | InfixOp::BitAnd
                | InfixOp::BitOr
                | InfixOp::BitXor,
                left,
                right,
            ) => self.parameter_valued_scalar(left) && self.parameter_valued_scalar(right),
            _ => false,
        }
    }

    /// The recursive form of [`Self::check_comptime_condition`]: a
    /// connective recurses so a concrete conformance fact can sit beside a
    /// symbolic constraint; a leaf is a generic constraint over the
    /// parameters in scope, a conformance of a concrete type, or a `Bool`
    /// value expression. The constraint the condition compiles to, beside its
    /// `Bool` parameter value: `not` is upstream's exclusive-or with `True`,
    /// and `and`/`or` its `POC::Cond` on the left operand
    /// ([`ParamContext::short_circuit`]), which keeps the right operand unreached where the
    /// left decides the connective.
    fn check_ct_bool(
        &self,
        cond: &Expr,
        test: ComptimeTest,
    ) -> Result<CompiledCondition, TypeError> {
        match &cond.kind {
            ExprKind::Bool(value) => {
                return Ok(CompiledCondition {
                    constraint: GenericConstraint::Bool(*value),
                    value: self.param_context.boolean(*value),
                });
            }
            ExprKind::Prefix(PrefixOp::Not, inner) => {
                let inner = self.check_ct_bool(inner, test)?;
                return Ok(CompiledCondition {
                    constraint: GenericConstraint::Not(Box::new(inner.constraint)),
                    value: self.param_context.not(&inner.value).map_err(param_error)?,
                });
            }
            ExprKind::Infix(op @ (InfixOp::And | InfixOp::Or), left, right) => {
                let left = self.check_ct_bool(left, test)?;
                let right = self.check_ct_bool(right, test)?;
                let value = self
                    .param_context
                    .short_circuit(*op == InfixOp::And, &left.value, &right.value)
                    .map_err(param_error)?;
                let (left, right) = (Box::new(left.constraint), Box::new(right.constraint));
                return Ok(CompiledCondition {
                    constraint: if *op == InfixOp::And {
                        GenericConstraint::And(left, right)
                    } else {
                        GenericConstraint::Or(left, right)
                    },
                    value,
                });
            }
            // `conforms_to(MaybeUninit[Int], RegisterPassable)`: a fact about
            // a type that is not a parameter, which the constraint compiler
            // reserves for parameters.
            ExprKind::Call { name, args, .. }
                if name == "conforms_to"
                    && args.len() == 2
                    && let Some(operand) = self
                        .comptime_type_operand(&args[0])?
                        .filter(|operand| !matches!(operand.kind(), TyKind::Param { .. })) =>
            {
                let Some(trait_names) = self.conformance_traits(&args[1]) else {
                    return Err(TypeError::Unsupported(
                        "conforms_to takes a trait name, or a '&' conjunction of trait names, \
                         as its second argument"
                            .to_string(),
                    ));
                };
                let trait_names = trait_names?;
                // A closed type's conformance is a fact decided here. An
                // open one's (a symbolic struct, a reflected field type at a
                // loop index) is, where unknown, the conjunction of its
                // conformance propositions, which the elaborator below MIR
                // decides once the type is closed.
                let mut refuted = mojito_types::conformance::reflects_no_conformance(&operand);
                let mut propositions = Vec::new();
                let mut values = Vec::new();
                for trait_name in &trait_names {
                    let unknown = match self.conformance(&operand, trait_name) {
                        Conformance::Proven => continue,
                        Conformance::Refuted => None,
                        Conformance::Unknown => self.conformance_subject(&operand),
                    };
                    let Some(subject) = unknown else {
                        refuted = true;
                        continue;
                    };
                    let conforms = self
                        .param_context
                        .conforms(&subject, trait_name)
                        .map_err(param_error)?;
                    values.push(conforms.clone());
                    propositions.push(GenericConstraint::Eq(
                        ConstraintOperand::Expr(conforms),
                        ConstraintOperand::Value(mojito_types::ct::CtValue::Bool(true)),
                    ));
                }
                let condition = if refuted {
                    CompiledCondition {
                        constraint: GenericConstraint::Bool(false),
                        value: self.param_context.boolean(false),
                    }
                } else {
                    CompiledCondition {
                        constraint: propositions
                            .into_iter()
                            .reduce(|all, proposition| {
                                GenericConstraint::And(Box::new(all), Box::new(proposition))
                            })
                            .unwrap_or(GenericConstraint::Bool(true)),
                        value: values
                            .into_iter()
                            .try_fold(self.param_context.boolean(true), |all, conforms| {
                                self.param_context.short_circuit(true, &all, &conforms)
                            })
                            .map_err(param_error)?,
                    }
                };
                self.record_comptime_condition(cond, &condition);
                return Ok(condition);
            }
            // An application of an undeclared name (`TriviallyCopyable[Int]`)
            // is neither a predicate nor a type.
            _ if let Some((name, _)) = self.parameter_application(cond)
                && mojito_types::types::trivial_predicate_name(name).is_none()
                && self.comptime_name_resolves(name).is_err() =>
            {
                return Err(TypeError::UnknownType(name.to_string()));
            }
            _ => {}
        }
        match self.compile_generic_constraint(cond) {
            // A name the builder reads as no parameter (a runtime local, or
            // a local `comptime` binding the elaborator evaluates, `comptime
            // e = L[1]`) makes the leaf one the elaborator runs.
            Err(TypeError::NotComptime(_)) => {
                self.expect_evaluated_bool(cond, test)?;
                self.evaluated_condition(cond, test)
            }
            Ok(constraint) => {
                // The leaf's value is what the one builder reads it as, a
                // call in it the callee's application (`f(n) == 4`, a
                // struct operand's builtin `__lt__`), as upstream emits the
                // condition as a parameter expression.
                let value = {
                    let _lifting = self.lifting_position();
                    self.compile_dependent_ct_expr(cond)
                }
                .ok()
                .filter(|value| *value.meta() == mojito_types::param_expr::MetaTy::bool())
                .ok_or_else(|| {
                    TypeError::Unsupported(format!(
                        "a {} that compiles to no `Bool` parameter value",
                        test.context()
                    ))
                })?;
                let condition = CompiledCondition {
                    constraint: self.fold_closed_constraint(constraint),
                    value,
                };
                self.record_comptime_condition(cond, &condition);
                Ok(condition)
            }
            Err(constraint_error) => match self.expect_evaluated_bool(cond, test) {
                Ok(()) => self.evaluated_condition(cond, test),
                // A condition over types or a `TypeList` has no value
                // reading; its constraint diagnosis is the one that names
                // the problem.
                Err(_) if self.condition_is_compile_time_shaped(cond) => Err(constraint_error),
                Err(error) => Err(error),
            },
        }
    }

    /// A leaf of a compile-time test that compiles to no constraint:
    /// `h(n) > 4`, `b`, `Self.flag`, `t[0] > 1`, or `n` over an `Int`. A
    /// `Bool` leaf is the one parameter expression a bracket argument
    /// spelling it is, compared with `True`: built structurally where the
    /// parameter domain expresses it, a call it cannot express applying the
    /// function the check lifts for that call (`lt(2, $c0(n))` for
    /// `abs(n) > 2`), and otherwise the application of the function lifted
    /// for the whole leaf. An integer leaf is its `Bool(x)`, which
    /// `Int.__bool__` spells `x != 0`; any other leaf that converts is the
    /// application of the function lifted for its conversion. The
    /// elaborator decides it per instance.
    fn evaluated_condition(
        &self,
        cond: &Expr,
        test: ComptimeTest,
    ) -> Result<CompiledCondition, TypeError> {
        use mojito_types::ct::CtValue;
        self.reject_dynamic_condition(cond, test)?;
        let ty = self.infer(cond)?;
        let structural = || {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(cond).ok()
        };
        let operand = |expression: ParamExpr| match expression.as_constant() {
            Some(value) => ConstraintOperand::Value(value.clone()),
            None => expression.as_decl_ref().map_or_else(
                || ConstraintOperand::Expr(expression.clone()),
                |binder| ConstraintOperand::Param(binder.clone()),
            ),
        };
        let integer = ty.is_int() || ty.is_uint() || ty.kind().is_int_literal();
        let truth = |expression: ParamExpr| CompiledCondition {
            constraint: GenericConstraint::Eq(
                operand(expression.clone()),
                ConstraintOperand::Value(CtValue::Bool(true)),
            ),
            value: expression,
        };
        let condition = match ty.kind() {
            kind if kind.is_bool() => structural()
                .or_else(|| self.lifted_application(cond))
                .map(truth),
            // `Int.__bool__` is `x != 0`.
            _ if integer && let Some(expression) = structural() => Some(CompiledCondition {
                value: self
                    .param_context
                    .constant(CtValue::IntLiteral(0.into()))
                    .and_then(|zero| self.param_context.infix(InfixOp::Ne, &expression, &zero))
                    .map_err(param_error)?,
                constraint: GenericConstraint::Ne(
                    operand(expression),
                    ConstraintOperand::Value(CtValue::Int(0)),
                ),
            }),
            _ => self.converted_condition(cond).map(truth),
        }
        .ok_or_else(|| {
            TypeError::Unsupported(format!(
                "a {} that compiles to no parameter expression",
                test.context()
            ))
        })?;
        let condition = CompiledCondition {
            constraint: self.fold_closed_constraint(condition.constraint),
            value: condition.value,
        };
        self.record_comptime_condition(cond, &condition);
        Ok(condition)
    }

    /// The application of the function lifted for the `Bool(x)` conversion
    /// of the condition leaf `cond`, which MIR lowers as the leaf's
    /// truthiness (`comptime if y >= 1.5:` over a `Float32`, `comptime if
    /// alias:` over an `Optional`).
    fn converted_condition(&self, cond: &Expr) -> Option<ParamExpr> {
        let application = self.named_application(cond, &names_read(cond), Ty::bool())?;
        self.lifted_expressions
            .borrow_mut()
            .insert(cond.source_span(), application.clone());
        Some(application)
    }

    /// A condition over no parameter is a fact: the closed verdict of
    /// `constraint`, as the pin folds a constant parameter expression, or
    /// the constraint itself while a leaf stays open for the elaborator.
    pub(super) fn fold_closed_constraint(
        &self,
        constraint: GenericConstraint,
    ) -> GenericConstraint {
        if !constraint_is_closed(&constraint) {
            return constraint;
        }
        match self.constraint_verdict(&constraint, &ConstraintEnvironment::default()) {
            Ok(mojito_types::param_expr::ConstraintVerdict::Proven) => {
                GenericConstraint::Bool(true)
            }
            Ok(mojito_types::param_expr::ConstraintVerdict::Disproven) => {
                GenericConstraint::Bool(false)
            }
            _ => constraint,
        }
    }

    /// Require the leaf `cond` of a compile-time test, which the
    /// elaborator runs, to be a `Bool` that calls no raising function: a
    /// raising call (a `raises` `__eq__`) is the pin's rejection.
    fn expect_evaluated_bool(&self, cond: &Expr, test: ComptimeTest) -> Result<(), TypeError> {
        let (checked, raised) = self.observing_raises(|| self.expect_bool(cond, test.context()));
        checked?;
        if raised {
            return Err(TypeError::Unsupported(test.raising_call().to_string()));
        }
        Ok(())
    }

    /// A `comptime if` condition the constraint compiler does not close
    /// runs in a function the elaborator evaluates, so it reads compile-time
    /// bindings alone; one over a runtime local is the pin's rejection.
    fn reject_dynamic_condition(&self, cond: &Expr, test: ComptimeTest) -> Result<(), TypeError> {
        if self.reads_compile_time_alone(cond) {
            return Ok(());
        }
        Err(self.dynamic_value_error(cond, test.dynamic_value_position()))
    }

    /// The conformances a `comptime if` condition proves of its operands for
    /// an arm, as the pinned Mojo licenses them: when the arm is the one the
    /// condition guards (`holds`), every `conforms_to(X, A & B)` atom under
    /// `and`; when the arm follows the condition's failure, every such atom
    /// under `not` where the failure distributes it (`not (a or b)` is
    /// `not a and not b`, and a double negation is its atom). Each is keyed
    /// by what `X` denotes — a parameter's binder, a dependent element's
    /// canonical expression — so the proof reaches exactly that element, and
    /// only below the condition. Any other leaf proves nothing.
    pub(super) fn conformance_arm_assumptions(
        &self,
        cond: &Expr,
        holds: bool,
    ) -> Result<Vec<ParamExpr>, TypeError> {
        let cond = self.inline_local_comptime_values(cond);
        let mut proved = Vec::new();
        self.collect_arm_assumptions(&cond, holds, &mut proved)?;
        Ok(proved)
    }

    fn collect_arm_assumptions(
        &self,
        cond: &Expr,
        holds: bool,
        proved: &mut Vec<ParamExpr>,
    ) -> Result<(), TypeError> {
        match &cond.kind {
            ExprKind::Infix(InfixOp::And, left, right) if holds => {
                self.collect_arm_assumptions(left, holds, proved)?;
                self.collect_arm_assumptions(right, holds, proved)
            }
            ExprKind::Infix(InfixOp::Or, left, right) if !holds => {
                self.collect_arm_assumptions(left, holds, proved)?;
                self.collect_arm_assumptions(right, holds, proved)
            }
            ExprKind::Prefix(PrefixOp::Not, operand) => {
                self.collect_arm_assumptions(operand, !holds, proved)
            }
            ExprKind::Call { name, args, .. }
                if holds && name == "conforms_to" && args.len() == 2 =>
            {
                let Some(Ok(trait_names)) = self.conformance_traits(&args[1]) else {
                    return Ok(());
                };
                let Some(operand) = self.comptime_type_operand(&args[0])? else {
                    return Ok(());
                };
                let subject = match operand.kind() {
                    TyKind::Param { .. } => self.param_context.type_shape(operand.clone()),
                    TyKind::Dependent(dependent) => dependent.expr().clone(),
                    _ => return Ok(()),
                };
                for trait_name in &trait_names {
                    proved.push(
                        self.param_context
                            .conforms(&subject, trait_name)
                            .map_err(param_error)?,
                    );
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Check a `comptime for` by upstream's iterator protocol
    /// ([`Self::check_comptime_iterator_for`]) over its iterable with every
    /// local compile-time value inlined.
    pub(super) fn check_comptime_for(
        &mut self,
        stmt: &Stmt,
        var: &str,
        iter: &Expr,
        body: &[Stmt],
        ret: Option<&Ty>,
    ) -> Result<(), TypeError> {
        let inlined = self.inline_local_comptime_values(iter);
        self.check_comptime_iterator_for(stmt, var, (iter, &inlined), body, ret)
    }

    /// Whether every local `expr` names is a compile-time binding: a value
    /// binder, a `comptime for` variable, or a local `comptime` constant or
    /// display. Such an expression can run in a function the elaborator
    /// evaluates per instance.
    pub(super) fn reads_compile_time_alone(&self, expr: &Expr) -> bool {
        if reads_comptime_interpreter_query(expr) {
            return false;
        }
        let mut names = value_names_read(expr);
        for receiver in self.type_only_receivers(expr) {
            if let Some(position) = names.iter().position(|name| *name == receiver) {
                names.swap_remove(position);
            }
        }
        names
            .iter()
            .all(|name| self.reads_compile_time_binding(name))
            && !self.calls_run_time_callee(expr)
    }

    /// The pin's rejection of a compile-time expression `expr` that reads a
    /// run-time value, worded for the position that consumes it.
    ///
    /// The pin's compile-time emitter carries a read of a run-time local
    /// through an ordinary operator, call, or member (`x + 1`, `twice(x)`)
    /// as one dynamic expression, which the enclosing context (`outer`,
    /// e.g. "comptime initializer") rejects whole. A consumer that needs the
    /// run-time value itself rejects it where it stands: an `and`/`or`/`not`
    /// operand, a display element, a ternary's condition or branch, and any
    /// position a capturing closure's call result reaches
    /// ([`Self::dynamic_value_consumer`]).
    pub(super) fn dynamic_value_error(&self, expr: &Expr, outer: &str) -> TypeError {
        let position = self.dynamic_value_consumer(expr).unwrap_or(outer);
        TypeError::Unsupported(format!("cannot use a dynamic value in {position}"))
    }

    /// The pin's rejection of a parameter argument `expr` that reads a
    /// run-time value: a run-time variable itself is no parameter value
    /// ([`TypeError::DynamicParameterValue`]), and any other expression is
    /// rejected as a type parameter, or where a consumer inside it rejects
    /// the value ([`Self::dynamic_value_error`]).
    pub(super) fn dynamic_parameter_error(&self, expr: &Expr) -> TypeError {
        if matches!(&expr.kind, ExprKind::Identifier(name) if self.lookup(name).is_some()) {
            return TypeError::DynamicParameterValue;
        }
        self.dynamic_value_error(expr, "type parameter")
    }

    /// Whether `expr` calls a local callee by name that is no compile-time
    /// value: a capturing nested `def`, or a run-time binding of a function
    /// value (`var f = mk`), whose compile-time call is the pin's
    /// dynamic-value rejection.
    pub(super) fn calls_run_time_callee(&self, expr: &Expr) -> bool {
        callees_read(expr).iter().any(|callee| {
            !(self.reads_compile_time_binding(callee) || self.compile_time_callee(callee))
        })
    }

    /// Whether the name `name` reads is a compile-time binding: a module
    /// name, a value binder, a `comptime for` variable, or a local
    /// `comptime` constant or display.
    pub(super) fn reads_compile_time_binding(&self, name: &str) -> bool {
        self.binding_scope(name).is_none_or(|scope| scope == 0)
            || self.is_compile_time_binding(name)
            || self.lookup_owner(name).is_some_and(|owner| {
                self.value_parameter_owners.contains(&owner)
                    || self.is_comptime_binding_owner(owner)
            })
    }

    /// Whether the local callee `name` is a nested `def` that captures
    /// nothing: the pin's generator over the enclosing parameters, which a
    /// compile-time expression calls with the binders in scope.
    pub(super) fn compile_time_callee(&self, name: &str) -> bool {
        self.binding_scope(name).is_some_and(|scope| scope > 0)
            && self
                .lookup_owner(name)
                .is_some_and(|owner| self.nested_function_owners.contains(&owner))
            && self
                .lookup(name)
                .and_then(Ty::callable)
                .is_some_and(|callable| {
                    callable
                        .environment
                        .captures()
                        .is_none_or(|captures| captures.0.is_empty())
                })
    }

    /// Whether `expr` is a call of a nested `def` that captures nothing
    /// ([`Self::compile_time_callee`]) by name.
    fn calls_compile_time_callee(&self, expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Call { name, .. } if self.compile_time_callee(name))
    }

    /// The position inside `expr` that rejects a run-time value it reads,
    /// as [`Self::dynamic_value_error`] words it, in the pin's evaluation
    /// order: every operand is emitted, with its own consumers, before a
    /// consumer binds the operands. `None` when no consumer inside `expr`
    /// needs the run-time value itself.
    fn dynamic_value_consumer(&self, expr: &Expr) -> Option<&'static str> {
        use ConsumerWording as W;
        fn call_args<'e>(
            args: &'e [Expr],
            kwargs: &'e [mojito_ast::ast::KwArg],
        ) -> Vec<(&'e Expr, ConsumerWording)> {
            args.iter()
                .chain(kwargs.iter().map(|argument| &argument.value))
                .map(|argument| (argument, ConsumerWording::CALL_ARGUMENT))
                .collect()
        }
        let operands: Vec<(&Expr, ConsumerWording)> = match &expr.kind {
            ExprKind::Call { name, .. } if name == "type_of" => Vec::new(),
            ExprKind::Prefix(PrefixOp::Not, operand) => vec![(operand, W::TRUTH_OPERAND)],
            ExprKind::Prefix(_, operand) => vec![(operand, W::OPERAND)],
            ExprKind::Infix(op, left, right) => {
                let wording = if matches!(op, InfixOp::And | InfixOp::Or) {
                    W::TRUTH_OPERAND
                } else {
                    W::OPERAND
                };
                vec![(left, wording), (right, wording)]
            }
            ExprKind::Compare { first, rest } => std::iter::once(&**first)
                .chain(rest.iter().map(|(_, operand)| operand))
                .map(|operand| (operand, W::OPERAND))
                .collect(),
            ExprKind::Call { args, kwargs, .. } => call_args(args, kwargs),
            ExprKind::Invoke { args, kwargs, .. } => call_args(args, kwargs),
            ExprKind::MethodCall {
                object,
                args,
                kwargs,
                ..
            } => std::iter::once((&**object, W::RECEIVER))
                .chain(call_args(args, kwargs))
                .collect(),
            ExprKind::Member { object, .. } => vec![(object, W::RECEIVER)],
            ExprKind::Index { object, index } => vec![(object, W::NONE), (index, W::NONE)],
            ExprKind::TupleLit(elements) => elements
                .iter()
                .map(|element| (element, W::TUPLE_ELEMENT))
                .collect(),
            ExprKind::ListLit(elements) => elements
                .iter()
                .map(|element| (element, W::LIST_ELEMENT))
                .collect(),
            ExprKind::IfExpr {
                cond,
                then_branch,
                else_branch,
            } => vec![
                (cond, W::CONDITION),
                (then_branch, W::BRANCH),
                (else_branch, W::BRANCH),
            ],
            _ => Vec::new(),
        };
        operands
            .iter()
            .find_map(|(operand, _)| self.dynamic_value_consumer(operand))
            .or_else(|| {
                operands
                    .iter()
                    .find_map(|(operand, wording)| match &operand.kind {
                        ExprKind::Identifier(name) if !self.reads_compile_time_binding(name) => {
                            wording.name
                        }
                        ExprKind::Call { name, .. }
                            if !(self.reads_compile_time_binding(name)
                                || self.compile_time_callee(name)) =>
                        {
                            wording.call
                        }
                        _ => None,
                    })
            })
    }

    /// The bindings `expr` reads only for their type, once per read: a
    /// collector's `args.__len__()` is its pack's length, and a value's
    /// parameter member (`x.dtype`) is its type's parameter.
    fn type_only_receivers(&self, expr: &Expr) -> Vec<String> {
        struct Receivers<'c> {
            checker: &'c Checker,
            names: Vec<String>,
        }
        impl mojito_ast::visit::Visitor for Receivers<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                let receiver = match &expr.kind {
                    ExprKind::MethodCall { object, .. }
                        if self.checker.pack_length_binder(expr).is_some() =>
                    {
                        object
                    }
                    ExprKind::Member { object, field }
                        if matches!(&object.kind, ExprKind::Identifier(name)
                        if self.checker.lookup(name).is_some_and(|ty| {
                            self.checker.is_parameter_member(ty, field)
                        })) =>
                    {
                        object
                    }
                    _ => return,
                };
                if let ExprKind::Identifier(name) = &receiver.kind {
                    self.names.push(name.clone());
                }
            }
        }
        let mut receivers = Receivers {
            checker: self,
            names: Vec::new(),
        };
        mojito_ast::visit::walk_expr(&mut receivers, expr);
        receivers.names
    }

    /// [`Self::lifted_application`] where the check stands in a lifting
    /// position ([`Self::lifting_position`]).
    pub(super) fn positioned_application(&self, expr: &Expr) -> Option<ParamExpr> {
        (self.lifting_positions.get() > 0)
            .then(|| self.lifted_application(expr))
            .flatten()
    }

    /// The parameter expression of a compile-time `Int`, `UInt`, `Bool`,
    /// `Float64`, `None`, or `String` expression that compiles to none (`h(L[0])`,
    /// `n > 2`, `min(L[0], L[1])`, `half(n)`, `pick(n) + "!"`), written in a
    /// type or a parameter argument or bound by a local `comptime`.
    ///
    /// A call of a module function is the application of that function to
    /// what its arguments denote ([`Self::called_application`]), wherever
    /// it is spelled: a signature, a field type, or a body. A call of a
    /// builtin function is its body's expression instead. Any other
    /// expression of a body is the application of the function MIR lifts
    /// for it, named here, to the binders it reads
    /// (`SemanticAdjustment::ComptimeApplication`, [`Self::binders_read`]).
    /// Such an expression reads compile-time bindings alone. Source
    /// validation lifts one that names a binder or a local binding, and
    /// leaves a closed one to the elaborator.
    ///
    /// Two occurrences of one lifted expression over the same bindings
    /// denote one application, as the pin identifies them by structure, and
    /// it is not the value it computes: `h(n)` is not `n * 2`, unless `h`
    /// is builtin. `None` for any other expression.
    pub(super) fn lifted_application(&self, expr: &Expr) -> Option<ParamExpr> {
        let (called, raising) = self.called_application_raising(expr);
        // A signature or a field type has no body to lift a function from,
        // and no compile-time argument calls a raising function.
        if self.outside_bodies() || raising {
            return called;
        }
        let names = names_read(expr);
        if called.is_none() && !self.reads_compile_time_alone(expr) {
            return None;
        }
        // The expression's own arguments are typed where they stand. One
        // that raises (`M["a"]` over a dictionary) lifts nothing: its
        // binding reports the pin's rejection ([`Self::requested_binding`]).
        let lifting = self.lifting_positions.replace(0);
        let (ty, raised) = self.observing_raises(|| {
            let _position = self.comptime_position();
            self.infer(expr)
        });
        self.lifting_positions.set(lifting);
        if raised {
            return None;
        }
        let ty = ty.ok()?;
        let ty = match ty.kind() {
            kind if kind.is_int() || kind.is_int_literal() => Ty::int(),
            kind if kind.is_uint() => Ty::uint(),
            kind if kind.is_bool() => Ty::bool(),
            kind if kind.is_float64() || kind.is_float_literal() => Ty::float64(),
            // A struct-, sized-scalar-, or attribute-valued call is an
            // application the elaborator below MIR runs and materializes
            // (an attribute only where an op's attribute takes it), and so
            // is any `String` expression, which it freezes to a
            // compile-time string, and any `!kgen.string` expression; no
            // other struct expression lifts. A `None`-valued call is an
            // application too (`_constrain[dtype]()`).
            kind if kind.is_simd()
                || matches!(
                    kind,
                    TyKind::Struct(..)
                        | TyKind::None
                        | TyKind::Index
                        | TyKind::I1
                        | TyKind::Ui8
                        | TyKind::KgenDtype
                        | TyKind::KgenDeferred
                        | TyKind::KgenTarget
                ) && !kind.is_pointer()
                    && (called.is_some() || self.calls_compile_time_callee(expr)) =>
            {
                ty
            }
            struct_ty
                if let Some((name, args)) = struct_ty.as_non_pointer_struct()
                    && args.is_empty()
                    && mojito_types::types::is_stdlib_string_struct(name) =>
            {
                ty
            }
            TyKind::KgenString => ty,
            _ => return None,
        };
        let application = match called {
            Some(application) => application,
            None => self.named_application(expr, &names, ty)?,
        };
        self.lifted_expressions
            .borrow_mut()
            .insert(expr.source_span(), application.clone());
        Some(application)
    }

    /// Record on `expr`, a compile-time `Int` or `Bool` expression of a body,
    /// the parameter expression the check compiled it to when that applies
    /// a function (`add(list_length(L), 1)` for `len(L) + 1`, `lt(4, h(n))`
    /// for `h(n) > 4`): MIR reads it wherever the expression's value is needed, as
    /// upstream reads sema's `kgen.param.constant`, and lifts nothing of its
    /// own. Arithmetic over binders alone (`n + 1`, a `comptime for`
    /// variable's `paramfor_next_value` among them) MIR builds from the
    /// expression's node. A lifted function's application is recorded only
    /// where the function is lifted ([`Self::lifted_application`]): MIR
    /// lifts it from the node that carries it.
    pub(super) fn record_compiled_expression(&self, expr: &Expr, expression: &ParamExpr) {
        if let mojito_types::param_expr::ParamKind::Apply { function, .. } = expression.kind()
            && mojito_symbol::symbol::lifted_owner(function).is_some()
        {
            return;
        }
        let is_stub = |function: &str| {
            LangItem::ALL
                .iter()
                .filter(|item| item.module() == STUBS_MODULE)
                .any(|item| function.starts_with(item.linked()))
        };
        let mut applies = false;
        expression.visit(&mut |node| {
            applies |= matches!(
                node.kind(),
                mojito_types::param_expr::ParamKind::Apply { function, .. }
                    if !is_stub(function)
            );
        });
        let scalar = expression
            .meta()
            .as_value()
            .is_some_and(|ty| ty.is_int() || ty.kind().is_bool());

        if self.outside_bodies() || !applies || !scalar || expression.as_constant().is_some() {
            return;
        }
        self.lifted_expressions
            .borrow_mut()
            .insert(expr.source_span(), expression.clone());
    }

    /// The application a call of a module function, a static method, or a
    /// struct's `__init__` denotes when every argument is a compile-time
    /// value of its parameter's type (`h(n)`, `h(Self.n + 1)`,
    /// `twice[n]()`, `S.f(n)`, `d(n, m=4)`, `Extent(n, 2)`, `G[2](n)`,
    /// `idt(n)` over `idt[T: ImplicitlyCopyable](x: T)`, `mylen(Foo(n))`,
    /// `ln(s)` over a `String` parameter, a construction's result the
    /// instance it constructs, `Box(5)`'s the one its run-time construction
    /// infers): the callable applied to its
    /// compile-time parameters as the call binds them
    /// ([`Self::applied_arguments`]), then to its runtime arguments in
    /// declared order, a default standing where the call omits one, as the
    /// pin's call node is. It
    /// names no declaration's binders, so a caller that binds them spells
    /// the same value (`h(2)` for `h(n)` at `n = 2`, `d(1, 3)` for `d(1)`),
    /// and the elaborator runs the callable on the argument values. A call
    /// of an `@always_inline("builtin")` callable whose body folds is that
    /// body's expression over the arguments instead, as upstream's
    /// `foldInlineBuiltinFunction` clones the body with the call's operands
    /// substituted, so `twice(n)` is `n + n`, and a static method's body
    /// reads its struct's parameters, which the call binds from the
    /// instance, so `G[1].plus(n)` over `return n + Self.k` is `n + 1`. A
    /// builtin `__init__`'s call is the struct value of the fields its body
    /// stores, spelled as the application, so `L(n).v` over `self.v = v` is
    /// `n`. A builtin method's call on a compile-time struct value binds
    /// `self` to the receiver, so `L(n).doubled()` over `return self.v +
    /// self.v` is `2 * n`, and a struct value its body builds is spelled as
    /// the method's call.
    /// `None` for a callee that is
    /// no such callable ([`applicable_functions`]), a call that selects no
    /// one overload, or an argument that denotes no parameter expression.
    pub(super) fn called_application(&self, expr: &Expr) -> Option<ParamExpr> {
        // A construction through a member alias (`Self._Mask(mlir_value=m)`)
        // constructs the instance the alias names, which no run-time typing
        // of the spelled call gives while a builtin body folds.
        if let Some(construction) = self.type_member_construction(expr) {
            let spelled = self
                .spelled_instances
                .borrow()
                .get(&construction.source_span())
                .cloned();
            return self.applied_call(&construction, spelled.as_ref());
        }
        if let Some(construction) = self.type_of_construction(expr) {
            return self.called_application(&construction);
        }
        self.applied_call(expr, None)
    }

    /// Whether `expr` calls an `@always_inline("builtin")` callable, every
    /// argument of the call a parameter expression.
    pub(super) fn applies_builtin(&self, expr: &Expr) -> bool {
        self.selected_application(expr).is_some_and(|selected| {
            selected.function.inline == mojito_checked::declaration::InlineLevel::Builtin
        })
    }

    /// The application of the operator dunder call `expr`
    /// ([`Self::called_application`]), and whether it is the kept
    /// application of an `@always_inline("builtin")` callable whose body
    /// did not fold over the call's arguments
    /// ([`Self::fold_builtin_bodies`]). `None` for a call no compile-time
    /// call applies.
    pub(super) fn operator_application(&self, expr: &Expr) -> Option<(ParamExpr, bool)> {
        let selected = self.selected_application(expr)?;
        if self.application_constraint_failure(&selected).is_some() {
            return None;
        }
        self.selected_call_folding(selected)
    }

    /// The dunder call the check binds the operator occurrence `expr` to,
    /// as upstream's parser spells the operator as the call it resolved:
    /// `Some(true)` for the reflected dunder on the right operand
    /// (`right.__radd__(left)`), `Some(false)` for the dunder on the left
    /// one. An occurrence the check has not reached is typed in place, as
    /// a call's contract is ([`Self::checked_contract`]). `None` when the
    /// check binds no call, or while that typing is under way.
    pub(super) fn bound_operator(&self, expr: &Expr) -> Option<bool> {
        let span = expr.source_span();
        if self.has_fact(&span, |facts| facts.selected_call.is_some()) {
            return Some(self.has_fact(&span, |facts| facts.reflected_operator));
        }
        if !self.instance_inferences.borrow_mut().insert(span.clone()) {
            return None;
        }
        let typed = self.run_time_typing(expr);
        self.instance_inferences.borrow_mut().remove(&span);
        typed
            .ok()
            .and_then(|typed| typed.contract.is_some().then_some(typed.reflected))
    }

    /// Run `apply` with each of `operands` standing for the value already
    /// built for it, as upstream emits an operator's operands once and
    /// applies its dunder to the emitted values: the dunder's receiver and
    /// arguments read them ([`Self::built_operand`]) rather than building
    /// each operand again, which would cost a nest of operators time
    /// exponential in its depth.
    pub(super) fn with_built_operands<R>(
        &self,
        operands: &[(&Expr, &ParamExpr)],
        apply: impl FnOnce() -> R,
    ) -> R {
        let mark = self.built_operands.borrow().len();
        let entries: Vec<_> = operands
            .iter()
            .map(|(operand, built)| (self.built_operand_key(operand), (*built).clone()))
            .collect();
        self.built_operands.borrow_mut().extend(entries);
        let result = apply();
        self.built_operands.borrow_mut().truncate(mark);
        result
    }

    /// Whether `expr` calls an `@always_inline("builtin")` callable whose
    /// body folded and holds a `comptime assert`
    /// ([`Self::fold_builtin_bodies`]), every argument of the call a
    /// parameter expression.
    pub(super) fn applies_folded_builtin(&self, expr: &Expr) -> bool {
        self.selected_application(expr).is_some_and(|selected| {
            selected.function.inline == mojito_checked::declaration::InlineLevel::Builtin
                && selected.function.folded_body.is_some()
                && selected.function.assertions == BuiltinAssertions::Dropped
        })
    }

    /// The application of the `@implicit` `__init__` of the struct `ty` that
    /// converts a parameter argument of type `source` (`f[3]()` over `def
    /// f[w: W]()`), as a run-time argument's conversion selects it
    /// ([`Self::implicit_conversion_constructor`]): the constructor's call
    /// node over the parameter expression `argument` builds at its
    /// parameter's type, closed or symbolic, so `T[3]` is `T[W(3)]` and a
    /// builtin constructor folds. `None` when no constructor converts
    /// `source` or `argument` builds nothing, an error for a conversion no
    /// compile-time call applies, or one its `where` clause or `raises`
    /// rejects.
    pub(super) fn implicit_parameter_application(
        &self,
        source: &Ty,
        ty: &Ty,
        argument: impl FnOnce(&Ty) -> Option<ParamExpr>,
    ) -> Result<Option<ParamExpr>, TypeError> {
        let owner = match ty.kind() {
            struct_ty if let Some((owner, _)) = struct_ty.as_non_pointer_struct() => owner.as_str(),
            kind if kind.is_simd() => LangItem::Simd.linked(),
            _ => return Ok(None),
        };
        let name = template_name(owner).to_string();
        let overloads = self.applicable_functions.get(&name);
        let conversion = self.implicit_conversion_constructor(source, ty)?;
        let classified = conversion.as_ref().and_then(|conversion| {
            overloads?.iter().find(|function| {
                function.constructs() && function.symbol() == Some(conversion.target.as_str())
            })
        });
        let unclassified = overloads.is_some_and(|overloads| {
            overloads
                .iter()
                .any(|function| function.constructs() && function.symbol().is_none())
        });
        let (function, own_arguments, borrowed) = match (conversion, classified) {
            (Some(conversion), Some(function)) => (
                function,
                conversion.own_arguments,
                conversion
                    .borrowed_origin
                    .map(|id| (id, conversion.constructed)),
            ),
            (Some(conversion), None) if !unclassified => {
                return Err(TypeError::Unsupported(format!(
                    "a parameter argument converted by '{}' is not supported yet: its \
                     parameter type is not one a compile-time call applies",
                    conversion.target
                )));
            }
            (None, _)
                if self
                    .structs
                    .get(owner)
                    .is_some_and(|info| info.methods.contains_key("__init__")) =>
            {
                return Ok(None);
            }
            // A builtin body folds before the struct's initializers
            // register, and a parameter typed before their table entries
            // classify (a shell's `key: SIMD[DType.uint64, 4]`) converts
            // before the entries do: the `@implicit` initializer taking
            // `source` converts.
            _ => {
                // Its own parameters solve from `source` (`IntLiteral[4]`
                // binds `value: IntLiteral`'s `$value_value`).
                let converts = |function: &&ApplicableFunction| {
                    let [param] = function.params.as_slice() else {
                        return None;
                    };
                    let param = param.ty.resolved(Some(ty))?;
                    if *param == *source {
                        return Some(Vec::new());
                    }
                    let decls = &function.signature.as_ref()?.decls;
                    let bound = self
                        .resolve_use_params(
                            &name,
                            decls,
                            &[],
                            std::slice::from_ref(param),
                            std::slice::from_ref(source),
                        )
                        .ok()?;
                    let values = DependentValues::own(&self.param_context, decls, &bound.arguments);
                    let solved = self
                        .resolve_dependent_ty(&substitute(param, &bound.subst), &values)
                        .ok()?;
                    (solved == *source).then_some(bound.arguments)
                };
                let Some((function, own_arguments)) = overloads.and_then(|overloads| {
                    overloads
                        .iter()
                        .filter(|function| {
                            function.constructs()
                                && function.implicit
                                && function.refined_self.is_none()
                                && function.collector.is_none()
                        })
                        .find_map(|function| Some((function, converts(&function)?)))
                }) else {
                    return Ok(None);
                };
                (function, own_arguments, None)
            }
        };
        // A slot declared over the struct's parameters (`Optional`'s
        // `Self.T`) takes the instance's arguments (`Int`).
        let at_instance = |declared: &Ty| {
            mojito_types::types::nominal_parts(ty)
                .and_then(|(owner, args)| {
                    let info = self.structs.get(template_name(owner))?;
                    Some(self.substitute_at(declared, info, &args))
                })
                .unwrap_or_else(|| declared.clone())
        };
        let Some(param) = function.params.first() else {
            return Ok(None);
        };
        // The constructor's own parameters lead, as the conversion solved
        // them from the source (`length` of `Array[Self.T, _]`), and the
        // argument builds at its parameter's type under them
        // (`IntLiteral[4]` for `value: IntLiteral`).
        let own = function
            .signature
            .as_ref()
            .filter(|_| !own_arguments.is_empty())
            .map(|signature| {
                (
                    struct_subst(&signature.decls, &own_arguments),
                    DependentValues::own(&self.param_context, &signature.decls, &own_arguments),
                    &signature.decls,
                )
            });
        let resolve = |declared: &Ty| match &own {
            Some((subst, values, _)) => self
                .resolve_dependent_ty(&substitute(&at_instance(declared), subst), values)
                .ok(),
            None => Some(at_instance(declared)),
        };
        let Some(argument) = param
            .ty
            .resolved(Some(ty))
            .and_then(resolve)
            .as_ref()
            .and_then(argument)
        else {
            return Ok(None);
        };
        // A `ref` source is passed as the compile-time memory holding it.
        let argument = if param.by_reference {
            self.param_context
                .store_to_mem(&argument)
                .map_err(|error| TypeError::NotComptime(error.to_string()))?
        } else {
            argument
        };
        // A view constructor's `ref [Self.origin]` source, passed as the
        // compile-time memory holding it, binds that origin to compile-time
        // memory's, immutable, as the pin types the converted value
        // (`Span[Float64, ComptimeOrigin]`).
        let instance = match borrowed.filter(|_| param.by_reference) {
            Some((id, constructed)) => self.structs.get(template_name(owner)).map_or_else(
                || ty.clone(),
                |info| {
                    let origin = mojito_types::origin::Origin::Static;
                    super::instance_with_origin(&info.params, &constructed, id, &origin, |decl| {
                        self.origin_mutability_slot(
                            decl,
                            &origin,
                            Some(mojito_types::origin::Mutability::Immutable),
                        )
                    })
                },
            ),
            None => ty.clone(),
        };
        let mut arguments = match &own {
            Some((_, _, decls)) => {
                let Some(own) = self.own_parameter_arguments(decls, &own_arguments, resolve) else {
                    return Ok(None);
                };
                own
            }
            None => Vec::new(),
        };
        arguments.push(argument);
        let selected = Selected {
            name,
            function,
            instance: function.on_instance.then_some(instance),
            arguments,
            result: None,
            conversions: 0,
            raises: function.raises,
            checked: false,
        };
        if let Some(error) = self.application_constraint_failure(&selected) {
            return Err(error);
        }
        if function.raises {
            return Err(TypeError::BadCall {
                func: function
                    .symbol()
                    .map_or_else(|| selected.name.clone(), str::to_string),
                reason: "cannot call raising function in type parameter".to_string(),
            });
        }
        Ok(self.selected_call(selected))
    }

    /// The application of the literal constructor a tuple or list display
    /// denotes in a parameter position, as upstream's parser emits it and
    /// keeps it unfolded through the check, closed or not: `(n, 1)` is
    /// `Tuple(n, Int(1))`, and `[n, 1]` is `List(n, Int(1),
    /// __list_literal__=None)` at a `List[Int]` slot. A display at a slot
    /// whose type has no such constructor, or at none, applies its natural
    /// type's (`Array[T, n]` for a list, as its run-time typing infers it),
    /// then converts to the slot through its `@implicit` constructor
    /// ([`Self::implicit_parameter_application`]). Each element is applied
    /// at its element of the constructed instance, a nested display in that
    /// element's context. `None` for any other expression.
    pub(super) fn display_application(
        &self,
        display: &Expr,
        target: Option<&Ty>,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let (ExprKind::ListLit(elements) | ExprKind::TupleLit(elements)) = &display.kind else {
            return None;
        };
        let list = matches!(display.kind, ExprKind::ListLit(_));
        let element = |index: usize, ty: &Ty| {
            let element = &elements[index];
            self.display_application(element, Some(ty)).map_or_else(
                || Ok(self.applied_argument(element, ty)),
                |applied| applied.map(Some),
            )
        };
        // A display its slot's literal constructor does not take is its
        // natural type's, which the slot's conversion then rejects.
        match target
            .and_then(|target| self.literal_application(list, elements.len(), target, element))
        {
            Some(Ok(Some(applied))) => return Some(Ok(applied)),
            Some(Err(error)) => return Some(Err(error)),
            Some(Ok(None)) | None => {}
        }
        // Its natural type, typed without a context, leaves the facts the
        // display's own check recorded in its context.
        let Some(natural) = self.probe(|| self.run_time_type(display)) else {
            return Some(Err(TypeError::NotComptime(
                "a display whose type does not infer".to_string(),
            )));
        };
        let applied = self.literal_application(list, elements.len(), &natural, element);
        Some(self.converted_display(applied, &natural, target))
    }

    /// A closed raw tuple or list value (a closed tuple constant's folded
    /// attribute) as the application of its literal constructor at its
    /// natural type, as
    /// the display it was given denotes it ([`Self::display_application`]),
    /// converted to `target`. `None` for any other value.
    pub(super) fn aggregate_application(
        &self,
        value: &CtValue,
        target: &Ty,
    ) -> Option<Result<ParamExpr, TypeError>> {
        let (list, elements) = match value {
            CtValue::Tuple(elements) => (false, elements),
            CtValue::List(elements) => (true, elements),
            _ => return None,
        };
        let natural = self.aggregate_type(value)?;
        let element = |index: usize, ty: &Ty| {
            let element = &elements[index];
            self.aggregate_application(element, ty).map_or_else(
                || {
                    Ok(match element {
                        CtValue::Expr(residual) => self.applied_value(residual.clone(), ty),
                        closed => self.applied_closed(closed.clone(), ty),
                    })
                },
                |applied| applied.map(Some),
            )
        };
        let applied = self.literal_application(list, elements.len(), &natural, element);
        Some(self.converted_display(applied, &natural, Some(target)))
    }

    /// The compile-time value `expr`, compiled to `compiled`, converted to
    /// the struct type `ty` it is declared with through the struct's
    /// `@implicit` constructor, as a bracket argument is
    /// ([`Self::implicit_parameter_application`]): a parameter default
    /// (`w: W = 3`) or a `comptime` member's value (`comptime f:
    /// OptionalReg[Int] = None`). `None` for a value already of its type
    /// or one no constructor converts, which its use rejects.
    pub(super) fn converted_parameter_value(
        &self,
        expr: &Expr,
        compiled: &ParamExpr,
        ty: &Ty,
    ) -> Option<ParamExpr> {
        if let Some(applied) = self.display_application(expr, Some(ty)) {
            return applied.ok();
        }
        let found = compiled.meta().as_value()?;
        // A compile-time string is the `String` it materializes to.
        if self.coerces_by_origins(found, ty)
            || mojito_types::types::is_nominal_string(ty)
                && matches!(compiled.as_constant(), Some(CtValue::Str(_)))
        {
            return None;
        }
        if let Some(lanes) = self.simd_length_lanes(found, ty, compiled) {
            return lanes.ok();
        }
        let source = {
            let _position = self.comptime_position();
            self.infer(expr).unwrap_or_else(|_| found.clone())
        };
        self.implicit_parameter_application(&source, ty, |slot| self.applied_argument(expr, slot))
            .ok()
            .flatten()
    }

    /// The lane count a compile-time `SIMDLength` `value` of type `found`
    /// binds in an `Int` slot `ty`, as upstream's builtin
    /// `SIMD.__init__(SIMDLength)` folded: an explicit bracket argument and
    /// a parameter default (`output_size: Int = Self.length`) alike. `None`
    /// for any other pair of types.
    pub(super) fn simd_length_lanes(
        &self,
        found: &Ty,
        ty: &Ty,
        value: &ParamExpr,
    ) -> Option<Result<ParamExpr, TypeError>> {
        (is_simd_length(found) && ty.is_int()).then(|| {
            mojito_types::types::simd_length_image(&self.param_context, value).map_err(param_error)
        })
    }

    /// Whether `expr` calls a `raises` callable a compile-time call would
    /// otherwise apply, which the pin rejects in a type or a parameter
    /// argument.
    pub(super) fn calls_raising_application(&self, expr: &Expr) -> Option<&str> {
        let selected = self.selected_application(expr)?;
        selected.function.symbol().filter(|_| selected.raises)
    }

    /// [`Self::called_application`], and whether `expr` calls a `raises`
    /// callable ([`Self::calls_raising_application`]): a plain call's
    /// overload is selected once for both, so its arguments compile once.
    fn called_application_raising(&self, expr: &Expr) -> (Option<ParamExpr>, bool) {
        if self.type_member_construction(expr).is_some()
            || self.type_of_construction(expr).is_some()
        {
            return (
                self.called_application(expr),
                self.calls_raising_application(expr).is_some(),
            );
        }
        let Some(selected) = self.selected_application(expr) else {
            return (None, false);
        };
        let raising = selected.raises && selected.function.symbol().is_some();
        let called = if self.application_constraint_failure(&selected).is_some() {
            None
        } else {
            self.selected_call(selected)
        };
        (called, raising)
    }

    /// Emit the `where` clauses of each callable `stmts` declare that a
    /// compile-time call applies, as its signature emits them: in its
    /// signature's scope, over its own declared binders and its struct's
    /// ([`Self::in_signature_clause_scope`]), joined by a synthesized
    /// member's gating conformance condition, already compiled over its
    /// struct's binders. A callable whose clauses do not compile yet keeps
    /// none, and a later run, once the aliases and traits a clause names
    /// have registered, emits them again; one already emitted is kept. The
    /// emission is the callable's only one: its registered signature reads
    /// it rather than compiling the clauses again.
    pub(super) fn compile_application_constraints(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let declarations = self.listed_declarations(stmts);
        for declaration in declarations {
            if declaration.function.constraints.is_some() {
                continue;
            }
            let compiled = self.with_demands(driver, None, |checker| {
                Ok(checker.compiled_application_constraints(&declaration))
            })?;
            if let Some(entry) = self.applicable_entry(&declaration) {
                entry.constraints = compiled;
            }
        }
        Ok(())
    }

    /// Classify the own compile-time parameters of each callable `stmts`
    /// declare that a compile-time call applies, as its own check does and
    /// under the binder owner its check names them by, and resolve its
    /// `DType`- or binder-typed runtime parameters and its result over them,
    /// in its struct's member scope ([`ApplicableFunction::signature`]). A
    /// callable whose parameter default applies another waits for that one
    /// to classify; one that classifies in no round stays unclassified, and
    /// a later run retries it.
    pub(super) fn classify_applicable_signatures(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let declarations = self.listed_declarations(stmts);
        let mut pending: Vec<_> = declarations
            .iter()
            .filter(|declaration| declaration.function.signature.is_none())
            .collect();
        loop {
            let before = pending.len();
            let mut waiting = Vec::with_capacity(pending.len());
            for declaration in pending {
                // A fold served on demand classifies its callable first
                // ([`Self::serve_fold`]).
                let classified = self
                    .applicable_entry(declaration)
                    .is_some_and(|entry| entry.is_classified());
                if !classified && !self.classify_declaration(driver, declaration)? {
                    waiting.push(declaration);
                }
            }
            pending = waiting;
            if pending.is_empty() || pending.len() == before {
                return Ok(());
            }
        }
    }

    /// Classify `declaration`'s signature
    /// ([`Self::classify_applicable_signatures`]), serving what it demands,
    /// returning whether it classified.
    pub(super) fn classify_declaration(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Result<bool, TypeError> {
        let applied = self.with_demands(driver, None, |checker| {
            Ok(checker.owner_applied_signature(declaration))
        })?;
        let Some((signature, params)) = applied else {
            return Ok(false);
        };
        let symbol = self.classified_symbol(declaration, &signature, &params);
        if let Some(entry) = self.applicable_entry(declaration) {
            classify_entry(entry, signature, params);
            entry.symbol = entry.symbol.take().or(symbol);
        }
        Ok(true)
    }

    /// Classify again each callable `stmts` declare whose classified
    /// signature applies a builtin `stmts` declare whose body has since folded, so the
    /// application folds in it as the pin folds an `@always_inline("builtin")`
    /// application wherever it is built: `SIMD.reduce_add`'s `SIMD[Self.dtype,
    /// size_out]` width converts through `SIMDLength.__init__`, which folds
    /// after the signatures it appears in first classify.
    pub(super) fn reclassify_signatures_over_folded_builtins(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        let declarations = self.listed_declarations(stmts);
        let folded: HashSet<String> = declarations
            .iter()
            .filter(|declaration| declaration.function.folded_body.is_some())
            .filter_map(|declaration| declaration.function.symbol().map(str::to_string))
            .collect();
        if folded.is_empty() {
            return Ok(());
        }
        let stale: Vec<_> = declarations
            .into_iter()
            .filter(|declaration| declaration.function.applies_any_of(&folded))
            .collect();
        if stale.is_empty() {
            return Ok(());
        }
        for declaration in &stale {
            if let Some(entry) = self.applicable_entry(declaration) {
                entry.signature = None;
            }
        }
        self.classify_applicable_signatures(stmts, driver)
    }

    /// [`applicable_declarations`] of `stmts`, each callable as
    /// [`Self::applicable_functions`] holds it, its signature classified and
    /// its body folded so far.
    pub(super) fn listed_declarations<'a>(
        &self,
        stmts: &'a [Stmt],
    ) -> Vec<ApplicableDeclaration<'a>> {
        let mut declarations = applicable_declarations(stmts, &*self.overload_sets);
        for declaration in &mut declarations {
            if let Some(listed) =
                self.applicable_functions
                    .get(&declaration.name)
                    .and_then(|overloads| {
                        overloads.iter().find(|function| {
                            function.site.is_some() && function.site == declaration.function.site
                        })
                    })
            {
                declaration.function = listed.clone();
            }
        }
        declarations
    }

    /// The `where` clauses of module `def` `statement` as its one emission
    /// holds them ([`ApplicableFunction::constraints`]), re-owned onto the
    /// binders `decls` its registered signature declares, which reads them
    /// rather than compiling them again, as upstream emits a signature
    /// once. `None` when it lists no entry or its clauses have not
    /// compiled.
    pub(super) fn emitted_def_constraints(
        &self,
        statement: &Stmt,
        decls: &[ParamDecl],
    ) -> Option<Vec<GenericConstraint>> {
        let (listed, site) = def_entry_site(statement)?;
        self.applicable_functions
            .get(listed)?
            .iter()
            .find(|function| function.site.as_ref() == Some(&site))?
            .emitted_constraints(&self.param_context, decls)
    }

    /// [`Self::emitted_def_constraints`] for method `m`, the `method`-th of
    /// struct `declaration`: its availability, its gate included.
    pub(super) fn emitted_method_constraints(
        &self,
        declaration: &super::StructDeclaration<'_>,
        method: usize,
        m: &mojito_ast::ast::Method,
        decls: &[ParamDecl],
    ) -> Option<Vec<GenericConstraint>> {
        let (listed, site) = method_entry_site(declaration, method, m);
        self.applicable_functions
            .get(&listed)?
            .iter()
            .find(|function| function.site.as_ref() == Some(&site))?
            .emitted_constraints(&self.param_context, decls)
    }

    /// Fill the empty emission of module `def` `statement` with the `where`
    /// clauses its registered signature compiled over its binders `decls`:
    /// a callable whose clauses the early emission could not compile in
    /// its rebuilt scope ([`Self::compile_application_constraints`]) is
    /// emitted once, by its registered signature. `None` for clauses no
    /// call can bind (an erased origin-mutability binder's).
    pub(super) fn publish_def_constraints(
        &mut self,
        statement: &Stmt,
        decls: &[ParamDecl],
        clauses: Option<Vec<GenericConstraint>>,
    ) {
        let context = self.param_context.clone();
        if let Some(entry) = self.listed_def_entry(statement) {
            entry.publish_constraints(&context, decls, clauses);
        }
    }

    /// [`Self::publish_def_constraints`] for method `m`, the `method`-th of
    /// struct `declaration`: its availability, its gate included.
    pub(super) fn publish_method_constraints(
        &mut self,
        declaration: &super::StructDeclaration<'_>,
        method: usize,
        m: &mojito_ast::ast::Method,
        decls: &[ParamDecl],
        availability: &[GenericConstraint],
    ) {
        let context = self.param_context.clone();
        if let Some(entry) = self.listed_method_entry(declaration, method, m) {
            entry.publish_constraints(&context, decls, Some(availability.to_vec()));
        }
    }

    /// The entry [`applicable_functions`] lists for `declaration`.
    pub(super) fn applicable_entry(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<&mut ApplicableFunction> {
        self.applicable_functions
            .get_mut(&declaration.name)?
            .iter_mut()
            .find(|function| function.site.is_some() && function.site == declaration.function.site)
    }

    /// The entry [`applicable_functions`] lists for module `def`
    /// `statement`.
    fn listed_def_entry(&mut self, statement: &Stmt) -> Option<&mut ApplicableFunction> {
        let (listed, site) = def_entry_site(statement)?;
        self.applicable_functions
            .get_mut(listed)?
            .iter_mut()
            .find(|function| function.site.as_ref() == Some(&site))
    }

    /// The entry [`applicable_functions`] lists for method `m`, the
    /// `method`-th of struct `declaration`.
    fn listed_method_entry(
        &mut self,
        declaration: &super::StructDeclaration<'_>,
        method: usize,
        m: &mojito_ast::ast::Method,
    ) -> Option<&mut ApplicableFunction> {
        let (listed, site) = method_entry_site(declaration, method, m);
        self.applicable_functions
            .get_mut(&listed)?
            .iter_mut()
            .find(|function| function.site.as_ref() == Some(&site))
    }

    /// The `where` clauses of `declaration` compiled in its signature's
    /// scope, joined by its gating conformance condition; `None` when a
    /// clause or the gate's condition does not compile yet.
    fn compiled_application_constraints(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<Vec<GenericConstraint>> {
        let gate = match declaration.function.gate() {
            None => Some(None),
            Some(gate) => declaration
                .owner
                .and_then(|owner| match &owner.kind {
                    StmtKind::Struct { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .and_then(|owner| self.conformance_availability(&owner, gate).ok()),
        };
        self.in_signature_clause_scope(declaration, |checker, _| {
            declaration
                .function
                .where_clauses()
                .iter()
                .map(|clause| checker.compile_where_clause(clause))
                .collect::<Result<Vec<_>, _>>()
                .ok()
        })
        .zip(gate)
        .map(|(mut compiled, gate)| {
            compiled.extend(gate);
            compiled
        })
    }

    /// The symbol an overloaded `declaration` lowers to, named once its
    /// own compile-time parameters classify as `signature` and its declared
    /// runtime parameters as `params`: the one its registration recorded,
    /// or else the one the classified signature spells, recorded for its
    /// registration to read, as upstream names a declaration from its
    /// resolved signature. `None` for a callable named at listing.
    fn classified_symbol(
        &self,
        declaration: &ApplicableDeclaration<'_>,
        signature: &AppliedSignature,
        params: &[Option<Ty>],
    ) -> Option<String> {
        let function = &declaration.function;
        if function.symbol.is_some() {
            return None;
        }
        let site = function.site.clone()?;
        if let Some(recorded) = self.declaration_symbols.borrow().get(&site) {
            return Some(recorded.clone());
        }
        let structure = declaration.owner.and_then(|owner| match &owner.kind {
            StmtKind::Struct { name, .. } => Some(name.as_str()),
            _ => None,
        });
        let instance: Option<Ty> = structure.and_then(|name| {
            let info = self.structs.get(name)?;
            Some(Self::struct_instance_type(name, info.self_arguments()))
        });
        let mut declared = params.iter();
        let mut slot_ty = |slot: &SlotType| {
            let declared = declared.next().cloned().flatten();
            match slot {
                SlotType::Scalar(ty) => Some(ty.clone()),
                SlotType::Owner => instance.clone(),
                SlotType::Declared(..) => declared,
            }
        };
        let mut types = function
            .params
            .iter()
            .map(|param| slot_ty(&param.ty))
            .collect::<Option<Vec<_>>>()?;
        if let Some(collector) = &function.collector {
            types.insert(
                collector.index.min(types.len()),
                slot_ty(&collector.element)?,
            );
        }
        let names: Vec<String> = function
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect();
        let symbol = match (structure, declaration.method) {
            (Some(structure), Some(method)) => super::overload_support::method_parts_symbol(
                structure,
                mojito_symbol::symbol::lifecycle_method_name(method),
                super::overload_support::SignatureParts {
                    types: types.iter().collect(),
                    kw_variadic: None,
                    keyword_names: function
                        .keyword_only
                        .map(|index| names[index.min(names.len())..].to_vec())
                        .unwrap_or_default(),
                    decls: &signature.decls,
                    custom_receiver: None,
                },
                self.self_instance_ty(structure).as_ref(),
                method.has_self,
                method.self_convention,
            ),
            (None, None) => super::overload_support::function_parts_symbol(
                &declaration.name,
                super::overload_support::SignatureParts {
                    types: types.iter().collect(),
                    kw_variadic: None,
                    keyword_names: function
                        .collector
                        .as_ref()
                        .map(|collector| names[collector.index.min(names.len())..].to_vec())
                        .unwrap_or_default(),
                    decls: &signature.decls,
                    custom_receiver: None,
                },
                &function
                    .params
                    .iter()
                    .map(|param| param.convention)
                    .collect::<Vec<_>>(),
            ),
            _ => return None,
        };
        self.declaration_symbols
            .borrow_mut()
            .insert(site, symbol.clone());
        Some(symbol)
    }

    /// [`Self::applied_signature`] in `declaration`'s struct's member
    /// scope.
    fn owner_applied_signature(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<(AppliedSignature, Vec<Option<Ty>>)> {
        self.in_owner_scope(declaration, |checker| {
            checker.applied_signature(declaration)
        })
        .flatten()
    }

    /// `declaration`'s own compile-time parameters classified, its result
    /// over them, and the type of each runtime parameter its signature
    /// declares rather than spells ([`SlotType::Declared`]), its
    /// collector's element last.
    fn applied_signature(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
    ) -> Option<(AppliedSignature, Vec<Option<Ty>>)> {
        let function = &declaration.function;
        let declared = self
            .classify_param_list(&function.owner, declaration.type_params)
            .ok()?;
        if declared.iter().filter(|decl| !decl.is_pack_list()).count() != function.binders.len() {
            return None;
        }
        // An origin binder, and the mutability that qualifies it, is no
        // argument binder: the application binds compile-time memory's
        // origin, as the pin binds `ComptimeOrigin`.
        let decls = ParamDecl::argument_decls(&declared);
        self.push_param_scope(&decls);
        let params = function
            .params
            .iter()
            .map(|param| &param.ty)
            .chain(
                function
                    .collector
                    .as_ref()
                    .map(|collector| &collector.element),
            )
            .map(|slot| match slot {
                SlotType::Declared(Some(source), _) => self.ty_from_anno(source).ok().map(Some),
                SlotType::Declared(None, ty) => Some(ty.clone()),
                SlotType::Scalar(_) | SlotType::Owner => Some(None),
            })
            .collect::<Option<Vec<_>>>();
        // The result reads the receiver, the runtime parameters, and the
        // collector as the signature's typed names (`StringLiteral.__add__`'s
        // `StringLiteral[#pop.string_concat<self.value, rhs.value>]`,
        // `Index`'s `IndexList[args.__len__(), element_type=dtype]`).
        let receiver = self.self_ty.clone().filter(|_| function.takes_self());
        let owner = self.self_ty.clone();
        let result = match &function.result {
            _ if function.constructs() => Some(None),
            result if result.is_self_annotation() => Some(None),
            result => self
                .in_signature_scope(receiver.as_ref(), |checker| {
                    for (param, declared) in function.params.iter().zip(params.iter().flatten()) {
                        if let Some(ty) = declared
                            .as_ref()
                            .or_else(|| param.ty.resolved(owner.as_ref()))
                        {
                            checker.declare_signature_parameter(&param.name, ty.clone())?;
                        }
                    }
                    if let Some(collector) = &function.collector
                        && let Some(element) = params
                            .iter()
                            .flatten()
                            .nth(function.params.len())
                            .and_then(Option::as_ref)
                            .or_else(|| collector.element.resolved(owner.as_ref()))
                    {
                        checker.declare_signature_parameter(
                            &collector.name,
                            mojito_types::types::variadic_collector_type(element.clone(), None),
                        )?;
                    }
                    checker.ty_from_anno(result)
                })
                .ok()
                .map(Some),
        };
        let refined_self = match &function.refined_self {
            Some(refined) => self.ty_from_anno(refined).ok().map(Some),
            None => Some(None),
        };
        self.pop_param_scope();
        Some((
            AppliedSignature {
                decls,
                result: result?,
                refined_self: refined_self?,
            },
            params?,
        ))
    }

    /// `f` run in `declaration`'s signature scope, as its own signature is
    /// emitted ([`Self::in_signature_scope`]): within its struct's member
    /// scope, its declared binders open, its `self` and runtime parameters
    /// typed names, its collector the list of its element. `f` receives the
    /// declared binders; `None` until its parameters classify.
    fn in_signature_clause_scope<T>(
        &mut self,
        declaration: &ApplicableDeclaration<'_>,
        f: impl FnOnce(&mut Self, &[ParamDecl]) -> Option<T>,
    ) -> Option<T> {
        let function = &declaration.function;
        let decls = function.declared_binders()?;
        self.in_owner_scope(declaration, |checker| {
            let receiver = checker.self_ty.clone().filter(|_| function.takes_self());
            checker.push_param_scope(decls);
            let result = checker
                .in_signature_scope(receiver.as_ref(), |checker| {
                    let owner = checker.self_ty.clone();
                    let params = function
                        .params
                        .iter()
                        .map(|param| {
                            Some((
                                param.name.as_str(),
                                param.ty.resolved(owner.as_ref())?.clone(),
                            ))
                        })
                        .chain(function.collector.as_ref().map(|collector| {
                            let element = collector.element.resolved(owner.as_ref())?.clone();
                            Some((
                                collector.name.as_str(),
                                mojito_types::types::variadic_collector_type(element, None),
                            ))
                        }))
                        .collect::<Option<Vec<_>>>();
                    let Some(params) = params else {
                        return Ok(None);
                    };
                    for (name, ty) in params {
                        checker.declare_signature_parameter(name, ty)?;
                    }
                    Ok(f(checker, decls))
                })
                .ok()
                .flatten();
            checker.pop_param_scope();
            result
        })
        .flatten()
    }

    /// The rejection of a compile-time call whose callee's `where` clause
    /// its arguments violate, or which they leave unproven where the
    /// enclosing declaration's own clauses do not prove it, as a runtime
    /// call's are judged (`h[0](n)` over `where k > 0`).
    pub(super) fn violated_application_constraint(&self, expr: &Expr) -> Option<TypeError> {
        self.application_constraint_failure(&self.selected_application(expr)?)
    }

    /// The callable a compile-time call applies, the struct instance a
    /// static method is called on, or a method's receiver and its type,
    /// and the parameter expressions of its arguments: the one overload
    /// under the spelled name the arguments bind and type, whose `where`
    /// clauses have compiled. `Self(...)` in a struct's member is the
    /// construction of the instance `Self` is bound to, the struct over its
    /// own parameters, and a slice subscript
    /// is its receiver's `__getitem__` of the slice literal's construction
    /// ([`Self::slice_literal_spelling`]).
    fn selected_application(&self, expr: &Expr) -> Option<Selected<'_>> {
        self.selected_application_at(expr, None)
    }

    /// The application of `expr` ([`Self::called_application`]), a
    /// construction of the instance `spelled` when it names one.
    pub(super) fn applied_call(&self, expr: &Expr, spelled: Option<&Ty>) -> Option<ParamExpr> {
        let selected = self.selected_application_at(expr, spelled)?;
        if self.application_constraint_failure(&selected).is_some() {
            return None;
        }
        self.selected_call(selected)
    }

    /// [`Self::selected_application`], a construction spelled without its
    /// instance's bracket constructing `spelled` when it is given. A slice
    /// subscript's selection builds the slice literal's construction the
    /// check spelled for it as its argument, syntax no node holds, so it is
    /// selected inside an evaluation.
    fn selected_application_at(&self, expr: &Expr, spelled: Option<&Ty>) -> Option<Selected<'_>> {
        match expr.kind {
            ExprKind::Slice { .. } => self.evaluating(|| self.selection_at(expr, spelled)),
            _ => self.selection_at(expr, spelled),
        }
    }

    /// [`Self::selected_application_at`]'s selection.
    fn selection_at(&self, expr: &Expr, spelled: Option<&Ty>) -> Option<Selected<'_>> {
        // The construction bracket of an initializer called by name
        // (`S[2].__init__[3, 0]()`), whose own bracket binds the
        // initializer's own parameters, as its run-time call's does
        // ([`Self::infer_initializer_call`]).
        let mut explicit_initializer = None;
        let slice_spelling: Vec<Expr>;
        let index_spelling: Vec<ParamArg>;
        let index_args: Vec<Expr>;
        let no_kwargs: Vec<mojito_ast::ast::KwArg> = Vec::new();
        let (name, instance, receiver, param_args, args, kwargs) = match &expr.kind {
            // A slice subscript (`c[:2]`) is `c.__getitem__` of its slice
            // literal's construction, as upstream's parser desugars it.
            ExprKind::Slice { object, .. } => {
                let (name, instance, receiver) = self.applied_receiver(object, "__getitem__")?;
                self.run_time_type(expr)?;
                slice_spelling = vec![self.slice_literal_spelling(expr)?];
                (
                    name,
                    Some(instance),
                    receiver,
                    [].as_slice(),
                    &slice_spelling,
                    &no_kwargs,
                )
            }
            // A subscript (`l[0]`, `(2, 1)[0]`) is its getter's application
            // over the receiver, as upstream's `SubscriptNode` is: a
            // `__getitem_param__[index]()` or a `__getitem__(index)`.
            ExprKind::Index { object, index } => {
                let getter = self
                    .run_time_type(object)
                    .and_then(|ty| self.subscript_getter(&ty))?;
                let method = match getter {
                    super::indexing::SubscriptGetter::Param => "__getitem_param__",
                    super::indexing::SubscriptGetter::Call => "__getitem__",
                };
                let (name, instance, receiver) = self.applied_receiver(object, method)?;
                // The pin's `Array` constant subscript is `__getitem_param__`,
                // which the bundled `Array` lacks.
                if instance
                    .kind()
                    .as_non_pointer_struct()
                    .is_some_and(|(owner, _)| template_name(owner) == LangItem::Array.linked())
                {
                    return None;
                }
                let index = (**index).clone();
                (index_spelling, index_args) = match getter {
                    super::indexing::SubscriptGetter::Param => {
                        (vec![ParamArg::Value(index)], Vec::new())
                    }
                    super::indexing::SubscriptGetter::Call => (Vec::new(), vec![index]),
                };
                (
                    name,
                    Some(instance),
                    receiver,
                    index_spelling.as_slice(),
                    &index_args,
                    &no_kwargs,
                )
            }
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } if let ExprKind::Member { object, field } = &callee.kind
                && field == "__init__"
                && let Some((name, struct_args)) = match &object.kind {
                    ExprKind::Identifier(name) => Some((name.as_str(), Vec::new())),
                    _ => object
                        .bracket_application()
                        .map(|(name, args)| (name, args.into_owned())),
                }
                && self.lookup(name).is_none()
                && self.structs.contains_key(name) =>
            {
                explicit_initializer = Some(struct_args);
                (
                    name.to_string(),
                    None,
                    None,
                    param_args.as_slice(),
                    args,
                    kwargs,
                )
            }
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if name == "Self" && self.lookup("Self").is_none() => (
                self.self_struct_owner()?,
                Some(self.self_ty.clone()?),
                None,
                param_args.as_slice(),
                args,
                kwargs,
            ),
            // A local of the name shadows the module function, but a
            // nested `def` that captures nothing is applied as its generator.
            ExprKind::Call {
                name,
                param_args,
                args,
                kwargs,
            } if self.binding_scope(name).is_none_or(|scope| scope == 0)
                || self.nested_application(name).is_some() =>
            {
                (
                    name.clone(),
                    None,
                    None,
                    param_args.as_slice(),
                    args,
                    kwargs,
                )
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } => {
                let (name, instance, receiver) = self.applied_receiver(object, method)?;
                (name, Some(instance), receiver, [].as_slice(), args, kwargs)
            }
            // A method given its own compile-time arguments (`S.t[n]()`,
            // `l.scaled[2]()`).
            ExprKind::Invoke {
                callee,
                param_args,
                args,
                kwargs,
            } => {
                let ExprKind::Member { object, field } = &callee.kind else {
                    return None;
                };
                let (name, instance, receiver) = self.applied_receiver(object, field)?;
                (
                    name,
                    Some(instance),
                    receiver,
                    param_args.as_slice(),
                    args,
                    kwargs,
                )
            }
            _ => return None,
        };
        // A call the check bound is the application of its contract, as
        // upstream wraps the call it already bound in `#pop.apply`.
        if explicit_initializer.is_none()
            && let Some(contract) = self.checked_contract(expr)
            && let Some(selected) = self.contract_selection(
                &contract,
                instance.as_ref(),
                receiver.as_ref(),
                args,
                kwargs,
            )
        {
            return Some(selected);
        }
        self.table_selection(
            expr,
            spelled,
            SpelledCall {
                name,
                instance,
                receiver,
                param_args,
                args,
                kwargs,
                explicit_initializer,
            },
        )
    }

    /// [`Self::selection_at`]'s selection of a call the check bound no
    /// contract for: the one overload of the applicable table the call's
    /// spelled arguments bind ([`Self::applied_arguments`]).
    fn table_selection(
        &self,
        expr: &Expr,
        spelled: Option<&Ty>,
        call: SpelledCall<'_>,
    ) -> Option<Selected<'_>> {
        let SpelledCall {
            name,
            instance,
            receiver,
            param_args,
            args,
            kwargs,
            explicit_initializer,
        } = call;
        // The construction's run-time type is the same for every candidate:
        // typing it once keeps a nested construction's check linear in its
        // depth.
        let run_time_type = std::cell::OnceCell::new();
        let run_time_type = || {
            run_time_type
                .get_or_init(|| self.run_time_type(expr))
                .clone()
        };
        // The call applies the overload its check resolved, as upstream
        // folds a call from its resolved callee: its arguments compile
        // against that one candidate, so nested overloaded calls stay linear
        // in their depth. The overload is found by its identity, so a callee
        // spelled through an alias (`WW(5)` over `comptime WW = W`) applies
        // the struct's initializer. Where the check has not typed the call,
        // the spelled name's one candidate is the callee, and the run-time
        // typing resolves a choice among several.
        let spelled_name = name;
        let named = match &expr.kind {
            ExprKind::Call { .. } if let Some(nested) = self.nested_application(&spelled_name) => {
                Some(nested)
            }
            _ => self
                .applicable_functions
                .get(&spelled_name)
                .map(Vec::as_slice),
        };
        let mut resolved = self.resolved_overload(expr);
        // A call through a type alias (`Scalar[dt](1)`, `V(5, 6)`, `Int(x)`)
        // is the construction of the type the alias names, as upstream's
        // name lookup reads an alias as its value: a struct, or a vector,
        // which `SIMD` constructs.
        let alias_instance = match &expr.kind {
            ExprKind::Call { .. } if named.is_none() => self
                .evaluating(|| self.applied_type(&spelled_name, param_args))
                .ok()
                .map(|(ty, _)| ty)
                .filter(|ty| ty.is_simd() || ty.kind().is_non_pointer_struct()),
            _ => None,
        };
        let aliased = alias_instance.as_ref().and_then(|instance| {
            let owner = match instance.kind().as_non_pointer_struct() {
                Some((owner, _)) => owner.as_str(),
                None => LangItem::Simd.linked(),
            };
            let listed = template_name(owner).to_string();
            let overloads = self.applicable_functions.get(&listed)?;
            Some((listed, overloads.as_slice()))
        });
        if named.is_none() && resolved.is_none() && aliased.is_none() {
            resolved = self.run_time_overload(expr);
        }
        let (name, overloads) = match (named, resolved.as_deref()) {
            (Some(named), Some(target))
                if !named
                    .iter()
                    .any(|function| function.symbol() == Some(target)) =>
            {
                self.overloads_of(target)?
            }
            (Some(named), _) => (spelled_name.clone(), named),
            (None, Some(target)) => self.overloads_of(target)?,
            (None, None) => aliased?,
        };
        // The instance a construction's bracket list applies is evaluated
        // to its type alone, as upstream's parameter evaluator folds a type
        // application into an attribute.
        let instance_type = |param_args: &[ParamArg]| {
            self.evaluating(|| self.applied_type(&spelled_name, param_args))
                .ok()
                .map(|(ty, _)| ty)
        };
        let candidates = |only: Option<&str>| -> Vec<_> {
            overloads
                .iter()
                .filter(|function| only.is_none_or(|target| function.symbol() == Some(target)))
                .filter(|function| function.takes_self() == receiver.is_some())
                .filter(|function| explicit_initializer.is_none() || function.constructs())
                .filter_map(|function| {
                    // A generic struct's construction is bracketed by the
                    // instance it constructs (`G[2](n)`), not by binders of its
                    // `__init__`; spelled without them (`G(n)`), it constructs
                    // the instance its run-time construction infers.
                    let (instance, param_args) = match (function.constructs(), function.on_instance)
                    {
                        (true, true) if let Some(struct_args) = &explicit_initializer => (
                            if struct_args.is_empty() {
                                run_time_type()
                            } else {
                                instance_type(struct_args)
                            },
                            param_args,
                        ),
                        (true, true) if !param_args.is_empty() => {
                            (instance_type(param_args), [].as_slice())
                        }
                        (true, true) => (
                            spelled
                                .or(instance.as_ref())
                                .or(alias_instance.as_ref())
                                .cloned()
                                .or_else(|| {
                                    self.spelled_instances
                                        .borrow()
                                        .get(&expr.source_span())
                                        .cloned()
                                })
                                .or_else(run_time_type),
                            param_args,
                        ),
                        _ => (instance.clone(), param_args),
                    };
                    if (function.on_instance && instance.is_none())
                        || function.constraints.is_none()
                    {
                        return None;
                    }
                    // A `Self` slot takes the instance a call is made on, or the
                    // struct a non-generic one constructs.
                    let owner = instance
                        .clone()
                        .or_else(|| function.constructs().then(|| instance_type(&[])).flatten());
                    let (mut arguments, result, conversions) = self.applied_arguments(
                        &name,
                        function,
                        owner.as_ref(),
                        param_args,
                        args,
                        kwargs,
                    )?;
                    if let Some(receiver) = &receiver {
                        let receiver = match function.self_slot {
                            SelfSlot::Receiver { by_reference: true } => {
                                self.param_context.store_to_mem(receiver).ok()?
                            }
                            _ => receiver.clone(),
                        };
                        arguments.insert(function.binders.len(), receiver);
                    }
                    Some(Selected {
                        name: name.clone(),
                        function,
                        instance,
                        arguments,
                        result,
                        conversions,
                        raises: function.raises,
                        checked: false,
                    })
                })
                .collect()
        };
        if resolved.is_some() {
            let mut selected = candidates(resolved.as_deref());
            return (selected.len() == 1).then(|| selected.remove(0));
        }
        let mut selected = candidates(None);
        if selected.len() > 1 {
            // Several overloads take the arguments' values (`W(3)` over
            // `__init__(IntLiteral)` and `__init__(Int)`): the call applies
            // the one its run-time typing resolves. A call evaluated before
            // its callee's struct registers its initializers (a struct's own
            // `comptime MAX = Self(x)`) has no run-time typing yet, and the
            // pin's ranking applies to the candidates directly: fewest
            // conversions, then no variadic arguments, then fewest own
            // parameters, so `SIMD`'s `Scalar[Self.dtype]` splat ranks above
            // its element list and above its dtype cast.
            if let Some(target) = self.run_time_overload(expr) {
                selected.retain(|selected| selected.function.symbol() == Some(target.as_str()));
            } else {
                let rank = |selected: &Selected<'_>| {
                    let own = selected
                        .function
                        .signature
                        .as_ref()
                        .map_or(0, |signature| signature.decls.len());
                    overload_support::overload_rank(
                        selected.conversions,
                        selected.function.collector.is_some(),
                        own,
                        own > 0,
                    )
                };
                let best = selected.iter().map(rank).min()?;
                selected.retain(|selected| rank(selected) == best);
            }
        }
        (selected.len() == 1).then(|| selected.remove(0))
    }

    /// The contract the call check bound the call `expr` by: its node's
    /// `selected_call` fact, else the one its run-time typing records.
    /// `None` while that typing is under way, or for a call the check
    /// binds no contract for.
    fn checked_contract(
        &self,
        expr: &Expr,
    ) -> Option<mojito_checked::checked::CheckedCallContract> {
        self.recorded_contract(expr).or_else(|| {
            let span = expr.source_span();
            if !self.instance_inferences.borrow_mut().insert(span.clone()) {
                return None;
            }
            let typed = self.run_time_typing(expr);
            self.instance_inferences.borrow_mut().remove(&span);
            typed.ok()?.contract
        })
    }

    /// The `selected_call` fact of the call `expr`'s node, or of the
    /// construction the check spelled in its place (`W(5)` for `WW(5)`
    /// over `comptime WW = W`).
    fn recorded_contract(
        &self,
        expr: &Expr,
    ) -> Option<mojito_checked::checked::CheckedCallContract> {
        let mut spelled = Some(expr.clone());
        while let Some(expression) = spelled {
            if let Some(contract) = self.fact(&expression.source_span(), |facts| {
                facts.selected_call.as_deref()
            }) {
                return Some(contract);
            }
            spelled = self.spelled_construction(&expression);
        }
        None
    }

    /// The application of the call the check bound by `contract`, on
    /// `instance` and `receiver` for a method: its callee is the
    /// contract's target, its own compile-time arguments the contract's
    /// solved ones, each run-time argument the call supplies built at its
    /// parameter's type (a display through [`Self::display_application`],
    /// one its callee takes by reference stored in compile-time memory),
    /// and its result the contract's. A construction is applied at the
    /// instance its contract constructs. `None` for a target the table
    /// lists no entry of.
    fn contract_selection(
        &self,
        contract: &mojito_checked::checked::CheckedCallContract,
        instance: Option<&Ty>,
        receiver: Option<&ParamExpr>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Selected<'_>> {
        use mojito_checked::checked::CheckedCallArgumentSource;
        if contract.receiver_elided {
            return None;
        }
        let (name, overloads) = self
            .overloads_of(&contract.target)
            .or_else(|| self.nested_overloads_of(&contract.target))?;
        let function = overloads
            .iter()
            .find(|function| function.symbol() == Some(contract.target.as_str()))?;
        let constructed = function.constructs().then(|| contract.result_ty.clone());
        let instance = constructed.as_ref().or(instance);
        if function.takes_self() != receiver.is_some()
            || (function.on_instance && instance.is_none())
        {
            return None;
        }
        let declared = &contract.param_decls;
        let (decls, own): (Vec<ParamDecl>, Vec<TyArg>) =
            ParamDecl::aligned_pairs(declared, &contract.instantiated_args)
                .filter(|(decl, _)| decl.is_argument_binder(declared))
                .map(|(decl, argument)| (decl.clone(), argument.clone()))
                .unzip();
        if decls.len() != ParamDecl::argument_binders(declared).count() {
            return None;
        }
        // A parameter typed by its struct's parameters (`v: Self.T`) is
        // typed at the instance, and by its own at the call's arguments.
        let at_owner = |ty: &Ty| match instance.and_then(mojito_types::types::nominal_parts) {
            Some((name, instance_args)) => self.structs.get(template_name(name)).map_or_else(
                || ty.clone(),
                |info| self.substitute_at(ty, info, &instance_args),
            ),
            None => ty.clone(),
        };
        let subst = mojito_types::types::struct_argument_substitution(&decls, &own);
        let values = DependentValues::own(&self.param_context, &decls, &own);
        let resolve = |ty: &Ty| {
            self.resolve_dependent_ty(&substitute(&at_owner(ty), &subst), &values)
                .ok()
        };
        let mut arguments = self.own_parameter_arguments(&decls, &own, resolve)?;
        if let Some(receiver) = receiver {
            arguments.push(if contract.receiver_requires_place {
                self.param_context.store_to_mem(receiver).ok()?
            } else {
                receiver.clone()
            });
        }
        let supplied = |source: CheckedCallArgumentSource| match source {
            CheckedCallArgumentSource::Positional(index) => args.get(index),
            CheckedCallArgumentSource::Keyword(index) => {
                kwargs.get(index).map(|kwarg| &kwarg.value)
            }
            CheckedCallArgumentSource::Default => None,
        };
        let (slotted, run) = contract.arguments.split_at_checked(function.params.len())?;
        let mut applied_params = Vec::with_capacity(slotted.len());
        for (argument, param) in slotted.iter().zip(&function.params) {
            let ty = &argument.parameter_ty;
            let value = match supplied(argument.source) {
                Some(expression) => {
                    let compiled = self.compiled_call_argument(expression)?;
                    match self.display_application(expression, Some(ty)) {
                        Some(applied) => applied.ok()?,
                        None => self.applied_value(compiled, ty)?,
                    }
                }
                None => self.applied_default(param.default.as_ref()?, ty)?,
            };
            applied_params.push(if argument.requires_place {
                self.param_context.store_to_mem(&value).ok()?
            } else {
                value
            });
        }
        // The collector's run sits at its position, flat, each argument at
        // its own element's type.
        if !run.is_empty() && function.collector.is_none() {
            return None;
        }
        let applied_run = run
            .iter()
            .map(|argument| match argument.source {
                CheckedCallArgumentSource::Positional(index) => self.applied_value(
                    self.compiled_call_argument(args.get(index)?)?,
                    &argument.parameter_ty,
                ),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let run_at = function
            .collector
            .as_ref()
            .map_or(applied_params.len(), |collector| collector.index);
        let after = applied_params.split_off(run_at.min(applied_params.len()));
        arguments.extend(applied_params);
        arguments.extend(applied_run);
        arguments.extend(after);
        let result = contract.reference_result.as_ref().map_or_else(
            || contract.result_ty.clone(),
            |reference| reference.referent.clone(),
        );
        Some(Selected {
            name,
            function,
            instance: instance.cloned(),
            arguments,
            result: Some(result),
            conversions: 0,
            raises: contract.raises.is_some(),
            checked: true,
        })
    }

    /// The overload the check resolved for the call `expr`: its node's
    /// `overload_target` fact, or that of the construction the check spelled
    /// in its place (`W(5)` for `WW(5)` over `comptime WW = W`).
    fn resolved_overload(&self, expr: &Expr) -> Option<String> {
        let mut spelled = Some(expr.clone());
        while let Some(expression) = spelled {
            if let Some(target) = self.fact(&expression.source_span(), |facts| {
                facts.overload_target.as_ref()
            }) {
                return Some(target);
            }
            spelled = self.spelled_construction(&expression);
        }
        None
    }

    /// The name [`applicable_functions`] lists the overload whose symbol is
    /// `target` under, and that name's overloads: a struct's initializer
    /// under the struct, a method under `Struct.method`, and a function
    /// under its own name.
    fn overloads_of(&self, target: &str) -> Option<(String, &[ApplicableFunction])> {
        let base = mojito_symbol::symbol::overload_qualifier(target).map_or(target, |qualifier| {
            &target[..target.len() - qualifier.len()]
        });
        let member =
            mojito_symbol::symbol::split_method_symbol(base).map(|(owner, method)| {
                match (template_name(owner), method) {
                    (owner, "__init__") => owner.to_string(),
                    (owner, method) => format!("{owner}.{method}"),
                }
            });
        member
            .into_iter()
            .chain(std::iter::once(base.to_string()))
            .find_map(|listed| {
                let overloads = self.applicable_functions.get(&listed)?;
                overloads
                    .iter()
                    .any(|function| function.symbol() == Some(target))
                    .then_some((listed, overloads.as_slice()))
            })
    }

    /// The capture-free nested `def` whose symbol is `target`, listed
    /// under that symbol ([`Self::list_nested_application`]).
    fn nested_overloads_of(&self, target: &str) -> Option<(String, &[ApplicableFunction])> {
        self.nested_applications
            .values()
            .find(|listed| {
                listed
                    .iter()
                    .any(|function| function.symbol() == Some(target))
            })
            .map(|listed| (target.to_string(), listed.as_slice()))
    }

    /// The callable `expr`'s run-time call resolves to: its node's
    /// `overload_target` fact, else the callee its run-time typing
    /// resolves. `None` while that typing is under way, as
    /// [`Self::run_time_type`]'s.
    fn run_time_overload(&self, expr: &Expr) -> Option<String> {
        let span = expr.source_span();
        self.resolved_overload(expr).or_else(|| {
            if !self.instance_inferences.borrow_mut().insert(span.clone()) {
                return None;
            }
            let typed = self.run_time_typing(expr);
            self.instance_inferences.borrow_mut().remove(&span);
            typed.ok()?.callee
        })
    }

    /// Why the run-time check of the call `expr` rejects it, as a body's
    /// call of the same callee reports it: a compile-time call is the
    /// application of the overload that check resolves, so a call it
    /// resolves to no overload reports the check's failure. `None` for an
    /// expression that is no call, one the check accepts, or one whose
    /// typing is under way.
    pub(super) fn run_time_call_rejection(&self, expr: &Expr) -> Option<TypeError> {
        if !matches!(
            expr.kind,
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
        ) {
            return None;
        }
        let span = expr.source_span();
        if !self.instance_inferences.borrow_mut().insert(span.clone()) {
            return None;
        }
        let typed = self.run_time_typing(expr);
        self.instance_inferences.borrow_mut().remove(&span);
        typed.err()
    }

    /// The struct `expr`'s run-time construction builds, as its run-time
    /// typing infers it (`Box[Int]` for `Box(5)`). `None` while that typing
    /// is under way, which asks for no application of `expr` itself.
    fn run_time_type(&self, expr: &Expr) -> Option<Ty> {
        let span = expr.source_span();
        if !self.instance_inferences.borrow_mut().insert(span.clone()) {
            return None;
        }
        let typed = self.run_time_typing(expr);
        self.instance_inferences.borrow_mut().remove(&span);
        typed
            .ok()
            .map(|typed| typed.ty)
            .filter(|ty| ty.kind().is_non_pointer_struct() || ty.kind().is_numeric_literal())
    }

    /// `expr` typed as a run-time expression in a compile-time position,
    /// lifting nothing, only to evaluate it: its type and the callee its
    /// call resolves to, read off its record before the evaluation erases
    /// it, as upstream's parameter evaluator reads the callee off the op it
    /// emitted speculatively.
    fn run_time_typing(&self, expr: &Expr) -> Result<RunTimeTyping, TypeError> {
        self.evaluating(|| {
            let lifting = self.lifting_positions.replace(0);
            let typed = {
                let _position = self.comptime_position();
                self.infer(expr)
            };
            self.lifting_positions.set(lifting);
            Ok(RunTimeTyping {
                ty: typed?,
                callee: self.resolved_overload(expr),
                contract: self.recorded_contract(expr),
                reflected: self.has_fact(&expr.source_span(), |facts| facts.reflected_operator),
            })
        })
    }

    /// The application of the literal constructor of `ty`'s struct a list
    /// (`list`) or tuple display of `count` elements calls, each element's
    /// parameter expression at its element of `ty` given by `element`: a
    /// list display's `__list_literal__` initializer, or a tuple display's
    /// collector at a `Tuple`. Upstream's parser emits the call
    /// positionally, so its arguments are the elements in order, then
    /// `None` for the marker. `None` for a struct with no such constructor,
    /// `Some(Ok(None))` for a display that does not fit `ty` (its arity, or
    /// an element no parameter expression of its element type holds).
    fn literal_application(
        &self,
        list: bool,
        count: usize,
        ty: &Ty,
        element: impl Fn(usize, &Ty) -> Result<Option<ParamExpr>, TypeError>,
    ) -> Option<Result<Option<ParamExpr>, TypeError>> {
        let (name, instance_args) = ty.kind().as_non_pointer_struct()?;
        let symbol = if list {
            self.literal_constructor(ty, mojito_symbol::symbol::is_list_literal_constructor)?
                .0
        } else {
            mojito_types::types::tuple_elements(ty.kind())?;
            self.collector_constructor(name)?
        };
        let name = template_name(name).to_string();
        let function = self.applicable_functions.get(&name).and_then(|overloads| {
            overloads.iter().find(|function| {
                function.constructs() && function.symbol() == Some(symbol.as_str())
            })
        });
        let (Some(function), Some(info)) = (function, self.structs.get(name.as_str())) else {
            return Some(Err(TypeError::Unsupported(format!(
                "a display whose literal constructor '{symbol}' no compile-time call applies"
            ))));
        };
        let (Some(signature), Some(collector)) = (&function.signature, &function.collector) else {
            return Some(Err(TypeError::Unsupported(format!(
                "a display whose literal constructor '{symbol}' takes no positional collector"
            ))));
        };
        if function
            .params
            .iter()
            .any(|param| param.name != "__list_literal__")
        {
            return Some(Err(TypeError::Unsupported(format!(
                "a display whose literal constructor '{symbol}' is not the literal shape"
            ))));
        }
        // Its own parameters (`Array`'s `__literal_size__`) bind where its
        // refined `out self` meets `ty`, as a call's do at its instance.
        let own = match self.literal_own_arguments(name.as_str(), signature, ty) {
            Some(Ok(own)) => own,
            Some(Err(())) => return Some(Ok(None)),
            None => {
                return Some(Err(TypeError::Unsupported(format!(
                    "a display whose literal constructor '{symbol}' binds own parameters no \
                     refined `out self` names"
                ))));
            }
        };
        // Each element at the collector's element, or at its own element
        // of the struct's type pack (`*args: *Self.Ts`).
        let declared = match &collector.element {
            SlotType::Declared(_, Some(declared)) => {
                self.substitute_variadic_at(declared, info, instance_args)
            }
            slot => match slot.resolved(Some(ty)) {
                Some(slot) => slot.clone(),
                None => return Some(Ok(None)),
            },
        };
        let element_types = match declared.kind() {
            TyKind::RuntimePack(elements) => elements.clone(),
            _ => vec![declared; count],
        };
        let length = mojito_types::types::array_parts(ty.kind()).map(|(_, length)| length);
        if element_types.len() != count
            || length.is_some_and(|length| usize::try_from(length).ok() != Some(count))
        {
            return Some(Ok(None));
        }
        let applied = (|| {
            let mut run = Vec::with_capacity(count);
            for (index, element_ty) in element_types.iter().enumerate() {
                match element(index, element_ty)? {
                    Some(applied) => run.push(applied),
                    None => return Ok(None),
                }
            }
            let mut arguments = Vec::with_capacity(own.len() + count + function.params.len());
            for param in &function.params {
                let Some(marker) = param
                    .ty
                    .resolved(Some(ty))
                    .and_then(|marker| self.applied_closed(CtValue::None, marker))
                else {
                    return Ok(None);
                };
                arguments.push(marker);
            }
            let run_at = collector.index.min(arguments.len());
            arguments.splice(run_at..run_at, run);
            arguments.splice(0..0, own);
            let selected = Selected {
                name: name.clone(),
                function,
                instance: function.on_instance.then(|| ty.clone()),
                arguments,
                result: None,
                conversions: 0,
                raises: function.raises,
                checked: false,
            };
            if let Some(error) = self.application_constraint_failure(&selected) {
                return Err(error);
            }
            Ok(self.selected_call(selected))
        })();
        Some(applied)
    }

    /// The parameter expressions of a literal constructor's own
    /// compile-time arguments at the display's type `ty`: none for one
    /// declaring none, else each bound where its refined `out self`
    /// (`Array[Self.T, __literal_size__]`) meets `ty`
    /// ([`Self::refined_self_binding`]). `None` for own parameters no
    /// refined `out self` binds, `Some(Err(()))` for a `ty` the refinement
    /// does not construct.
    fn literal_own_arguments(
        &self,
        name: &str,
        signature: &AppliedSignature,
        ty: &Ty,
    ) -> Option<Result<Vec<ParamExpr>, ()>> {
        if signature.decls.is_empty() {
            return Some(Ok(Vec::new()));
        }
        let decls: Vec<ParamDecl> = ParamDecl::argument_binders(&signature.decls)
            .cloned()
            .collect();
        let Some(bound) =
            self.refined_self_binding(name, &decls, signature.refined_self.as_ref()?, ty)
        else {
            return Some(Err(()));
        };
        let values = DependentValues::own(&self.param_context, &decls, &bound.arguments);
        let resolve = |ty: &Ty| {
            self.resolve_dependent_ty(&substitute(ty, &bound.subst), &values)
                .ok()
        };
        Some(
            self.own_parameter_arguments(&decls, &bound.arguments, resolve)
                .ok_or(()),
        )
    }

    /// A display's application at its `natural` type, converted to the
    /// slot type `target` through its `@implicit` constructor when the two
    /// differ ([`Self::display_application`]).
    fn converted_display(
        &self,
        applied: Option<Result<Option<ParamExpr>, TypeError>>,
        natural: &Ty,
        target: Option<&Ty>,
    ) -> Result<ParamExpr, TypeError> {
        let mismatch = || TypeError::TypeMismatch {
            expected: target.unwrap_or(natural).to_string(),
            found: natural.to_string(),
            context: "a display's literal constructor".to_string(),
        };
        let applied = applied
            .unwrap_or_else(|| Err(mismatch()))?
            .ok_or_else(mismatch)?;
        match target {
            Some(target) if target != natural => self
                .implicit_parameter_application(natural, target, |_| Some(applied))?
                .ok_or_else(mismatch),
            _ => Ok(applied),
        }
    }

    /// The natural type of a closed raw tuple or list value: a tuple of its
    /// elements' types, or the `Array` of a list's, each literal at its
    /// default materialization, as the display it was given types.
    fn aggregate_type(&self, value: &CtValue) -> Option<Ty> {
        let element = |value: &CtValue| {
            self.aggregate_type(value).or_else(|| {
                self.ct_value_ty(value, &Ty::none())
                    .map(|ty| mojito_types::types::default_literal(&ty))
            })
        };
        match value {
            CtValue::Tuple(elements) => elements
                .iter()
                .map(element)
                .collect::<Option<Vec<_>>>()
                .map(mojito_types::types::tuple_type),
            CtValue::List(elements) => Some(mojito_types::types::array_type(
                element(elements.first()?)?,
                elements.len() as i64,
            )),
            _ => None,
        }
    }

    /// The value of the builtin application `function(args)` a `where`
    /// clause recorded before the callee's body folded
    /// ([`Self::fold_builtin_bodies`]), as upstream's
    /// `foldInlineBuiltinFunction` folds the call where it is built: the
    /// body over the arguments, when that closes. `None` for a callee with
    /// no folded body, whose fold the call demands
    /// ([`super::builtin_fold::BuiltinFolds::record`]), or a fold that stays
    /// symbolic.
    pub(super) fn builtin_application_value(
        &self,
        function: &str,
        args: &[ParamExpr],
    ) -> Option<CtValue> {
        let family = function
            .split_once(mojito_symbol::symbol::OV_SEP)
            .map_or(function, |(family, _)| family);
        let function = self
            .applicable_functions
            .get(family)?
            .iter()
            .find(|candidate| candidate.symbol() == Some(function))?;
        if function.folded_body.is_none() {
            self.builtin_folds.record(function);
            return None;
        }
        let (instance, arguments) = if function.on_instance {
            let (instance, arguments) = args.split_first()?;
            let instance = match instance.kind() {
                ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) => ty.clone(),
                _ => return None,
            };
            (Some(instance), arguments)
        } else {
            (None, args)
        };
        match self.folded_builtin_call(function, instance.as_ref(), arguments, None) {
            BuiltinFold::Folded(folded) => folded.as_constant().cloned(),
            BuiltinFold::Applied | BuiltinFold::Unbound => None,
        }
    }

    /// The application `selected` denotes ([`Self::called_application`]):
    /// the callable applied to its arguments, or a builtin body folded over
    /// them. `None` for a result no parameter expression holds or a
    /// `raises` callable.
    fn selected_call(&self, selected: Selected<'_>) -> Option<ParamExpr> {
        self.selected_call_folding(selected)
            .map(|(application, _)| application)
    }

    /// [`Self::selected_call`], and whether its value is the kept
    /// application of a builtin callable whose body did not fold.
    fn selected_call_folding(&self, selected: Selected<'_>) -> Option<(ParamExpr, bool)> {
        let Selected {
            function,
            instance,
            arguments,
            result,
            raises,
            ..
        } = selected;
        let result = match &instance {
            Some(instance) if function.constructs() || function.result.is_self_annotation() => {
                Some(instance.clone())
            }
            _ => result.or_else(|| self.ty_from_anno(&function.result).ok()),
        }
        .filter(|ty| {
            ty.is_simd()
                || !ty.is_pointer()
                    && matches!(
                        ty.kind(),
                        TyKind::Index
                            | TyKind::I1
                            | TyKind::Ui8
                            | TyKind::None
                            | TyKind::KgenDtype
                            | TyKind::Struct(..)
                            | TyKind::KgenDeferred
                            | TyKind::KgenTarget
                            | TyKind::KgenString
                    )
        })?;
        if raises {
            return None;
        }
        let mut applied = function.enclosing.clone();
        applied.reserve(arguments.len() + 1);
        if function.on_instance {
            applied.push(self.param_context.type_shape(instance.clone()?));
        }
        applied.extend(arguments.iter().cloned());
        // A reference result is applied at an immutable reference into
        // compile-time memory, the call its `load_from_mem`.
        if function.returns == ResultConvention::Reference {
            let reference = TyKind::Ref(mojito_types::origin::RefTy {
                referent: result,
                origin: mojito_types::origin::Origin::Static,
                mutability: mojito_types::origin::Mutability::Immutable,
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            });
            let application = self.param_context.apply(
                function.symbol()?,
                &applied,
                mojito_types::param_expr::MetaTy::value(reference.into()),
            );
            return self
                .param_context
                .load_from_mem(&application)
                .ok()
                .map(|value| (value, false));
        }
        let application = self.param_context.apply(
            function.symbol()?,
            &applied,
            mojito_types::param_expr::MetaTy::value(result),
        );
        match self.folded_builtin_call(function, instance.as_ref(), &arguments, Some(&application))
        {
            BuiltinFold::Folded(folded) => Some((folded, false)),
            BuiltinFold::Applied => Some((
                application,
                function.inline == mojito_checked::declaration::InlineLevel::Builtin,
            )),
            BuiltinFold::Unbound => None,
        }
    }

    /// `function`'s folded builtin body over `arguments`, at `instance` for
    /// a method, as [`Self::selected_call`] substitutes a call's arguments
    /// into it. A struct value it builds is spelled as `application`, and
    /// is no value without one. A builtin of the module whose body has not
    /// folded is applied, and the call demands its fold
    /// ([`super::builtin_fold::BuiltinFolds::record`]).
    fn folded_builtin_call(
        &self,
        function: &ApplicableFunction,
        instance: Option<&Ty>,
        arguments: &[ParamExpr],
        application: Option<&ParamExpr>,
    ) -> BuiltinFold {
        let Some(body) = &function.folded_body else {
            self.builtin_folds.record(function);
            return BuiltinFold::Applied;
        };
        let mut bindings = mojito_types::param_expr::ParamBindings::new();
        for (slot, argument) in arguments.iter().enumerate() {
            let id = super::annotations::builtin_body_binder(&function.owner, slot, "").id;
            // A `ref` slot's body reads the referent its reference holds.
            let Ok(argument) = self.param_context.referent(argument) else {
                return BuiltinFold::Unbound;
            };
            // A type slot binds the type its argument's shape names, so
            // the folded body is typed at the instance (`Int`, not `T`).
            if let ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) =
                argument.kind()
            {
                bindings.bind_type(id.clone(), ty.clone());
            }
            bindings.bind(id, argument);
        }
        let nominal = instance.and_then(mojito_types::types::nominal_parts);
        let declared = match &nominal {
            Some((owner, instance_args)) => {
                let Some(info) = self.structs.get(template_name(owner)) else {
                    return BuiltinFold::Unbound;
                };
                let decls = info.decls().into_owned();
                let instance_args = info.view_arguments(instance_args);
                let declared =
                    mojito_types::types::declared_pack_arguments(owner, &decls, &instance_args)
                        .into_owned();
                if self
                    .bind_declared(&mut bindings, &decls, &declared)
                    .is_err()
                {
                    return BuiltinFold::Unbound;
                }
                Some((decls, declared))
            }
            None => None,
        };
        let replaced = |expr: &ParamExpr| {
            self.param_context
                .replace(expr, &bindings)
                .ok()
                .filter(|folded| {
                    declared.as_ref().is_none_or(|(decls, instance_args)| {
                        !reads_rebound_binder(folded, decls, instance_args)
                    })
                })
        };
        let folded = match body {
            FoldedBody::Value(value) => replaced(value).and_then(|folded| match application {
                Some(application) => Some(respelled_struct_value(
                    &self.param_context,
                    folded,
                    application,
                )),
                None => (!matches!(folded.kind(), ParamKind::StructValue { .. })).then_some(folded),
            }),
            FoldedBody::Fields(fields) => application.and_then(|application| {
                fields
                    .iter()
                    .map(|(name, value)| Some((name.clone(), replaced(value)?)))
                    .collect::<Option<Vec<_>>>()
                    .map(|fields| self.param_context.struct_value(&fields, application))
            }),
        };
        folded.map_or(BuiltinFold::Applied, BuiltinFold::Folded)
    }

    /// The name a call of `method` on `object` spells, the struct instance
    /// it is called on, and the receiver it binds to `self`: a static
    /// method of a type `object` names ([`Self::applied_owner`]), or a
    /// method with `self` of a compile-time struct value `object` builds
    /// (`L(n).doubled()`, `l.doubled()` over a binder `l: L`), as the pin
    /// calls a method on a parameter value.
    fn applied_receiver(
        &self,
        object: &Expr,
        method: &str,
    ) -> Option<(String, Ty, Option<ParamExpr>)> {
        if let Some((owner, instance)) = self.applied_owner(object, method) {
            return Some((format!("{owner}.{method}"), instance, None));
        }
        let receiver = self.built_operand(object).or_else(|| {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(object).ok()
        })?;
        let instance = receiver.meta().as_value()?.clone();
        // A numeric literal is its declared struct's application, whose
        // dunders a literal construction (`type_of(exp)()`) applies; a
        // vector is `SIMD`'s, whose builtin members fold (`v.lt(w)`) and
        // whose others the elaborator runs (`v.reduce_add()`).
        let owner = match instance.kind() {
            kind if kind.is_int_literal() => LangItem::IntLiteral.linked(),
            kind if kind.is_float_literal() => LangItem::FloatLiteral.linked(),
            _ if instance.is_simd() => LangItem::Simd.linked(),
            kind => kind.as_non_pointer_struct()?.0.as_str(),
        };
        let name = format!("{}.{method}", template_name(owner));
        self.applicable_functions
            .get(&name)?
            .iter()
            .any(ApplicableFunction::takes_self)
            .then_some((name, instance, Some(receiver)))
    }

    /// The value [`Self::with_built_operands`] holds for `expr`, built in
    /// the positions the check stands in now.
    fn built_operand(&self, expr: &Expr) -> Option<ParamExpr> {
        let key = self.built_operand_key(expr);
        self.built_operands
            .borrow()
            .iter()
            .rev()
            .find(|(built, _)| *built == key)
            .map(|(_, value)| value.clone())
    }

    fn built_operand_key(&self, expr: &Expr) -> BuiltOperandKey {
        BuiltOperandKey {
            span: expr.source_span(),
            comptime_positions: self.comptime_positions.get(),
            lifting_positions: self.lifting_positions.get(),
        }
    }

    /// The rejection of `selected`'s call by a `where` clause of its
    /// callee, its own compile-time and runtime parameters bound to the
    /// call's arguments and its struct's to the instance it is called on.
    fn application_constraint_failure(&self, selected: &Selected<'_>) -> Option<TypeError> {
        if selected.checked {
            return None;
        }
        let constraints = selected.function.constraints.as_deref()?;
        if constraints.is_empty() {
            return None;
        }
        let slots = selected
            .function
            .argument_slots(selected.instance.as_ref())?;
        let arguments = selected
            .function
            .grouped_arguments(&slots, &selected.arguments)?;
        let instance = match selected.instance.as_ref().map(Ty::kind) {
            Some(struct_ty)
                if let Some((owner, instance_args)) = struct_ty.as_non_pointer_struct() =>
            {
                let info = self.structs.get(template_name(owner))?;
                let decls = info.decls().into_owned();
                let instance_args = info.view_arguments(instance_args);
                let declared =
                    mojito_types::types::declared_pack_arguments(owner, &decls, &instance_args)
                        .into_owned();
                Some((decls, declared))
            }
            _ => None,
        };
        let declared_binders = selected.function.declared_binders()?;
        let mut environment = ConstraintEnvironment::declared(
            declared_binders,
            arguments.get(..declared_binders.len())?,
        );
        if let Some((decls, declared)) = &instance {
            environment.bind_declared(decls, declared);
        }
        let callee = selected
            .name
            .rsplit_once('.')
            .map_or(selected.name.as_str(), |(_, method)| method);
        constraints.iter().find_map(|constraint| {
            self.validate_constraint_in_environment(callee, constraint, &environment)
                .err()
        })
    }

    /// The struct whose static method `method` a call on `object` names
    /// (`S.f(n)`, `G[n].f()`, `Self.f()`), with the instance `object`
    /// spells; `None` for a receiver that is a value, or a struct with no
    /// applicable `method`.
    pub(super) fn applied_owner(&self, object: &Expr, method: &str) -> Option<(String, Ty)> {
        let applicable = |owner: &str| {
            self.applicable_functions
                .contains_key(&format!("{owner}.{method}"))
        };
        let named = |name: &str, args: Vec<ParamArg>| {
            (self.binding_scope(name).is_none() && applicable(name))
                .then(|| self.applied_type(name, &args).ok().map(|(ty, _)| ty))
                .flatten()
        };
        let instance = match &object.kind {
            ExprKind::Identifier(name) if name == "Self" => self.self_ty.clone().filter(|ty| {
                ty.kind()
                    .as_non_pointer_struct()
                    .is_some_and(|(owner, _)| applicable(template_name(owner)))
            }),
            ExprKind::Identifier(name) => named(name, Vec::new()),
            _ if let Some((name, args)) = object.bracket_application() => {
                named(name, args.into_owned())
            }
            _ => None,
        }?;
        match instance.kind() {
            struct_ty if let Some((owner, _)) = struct_ty.as_non_pointer_struct() => {
                Some((template_name(owner).to_string(), instance.clone()))
            }
            _ => None,
        }
    }

    /// The parameter expressions a call's arguments give `function`, its
    /// compile-time parameters first, a `Self` parameter typed `owner`, its
    /// result under them, and the conversion cost of the arguments
    /// ([`Self::applied_conversions`]). Its compile-time parameters bind as a runtime
    /// call's do ([`Self::resolve_use_params`]): from the bracket arguments
    /// the call spells, from the runtime arguments their declared types
    /// read, or from their defaults. A type parameter is its type's shape.
    /// `None` when they do not bind its parameters or one is not a
    /// compile-time value of its parameter's type.
    fn applied_arguments(
        &self,
        name: &str,
        function: &ApplicableFunction,
        owner: Option<&Ty>,
        param_args: &[ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<(Vec<ParamExpr>, Option<Ty>, usize)> {
        use mojito_ast::call::{ArgSlot, CallVariadics, match_call_slots};
        let signature = function.signature.as_ref()?;
        let names: Vec<String> = function
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect();
        let required: Vec<bool> = function
            .params
            .iter()
            .map(|param| param.default.is_none())
            .collect();
        let keywords: Vec<&str> = kwargs.iter().map(|kwarg| kwarg.name.as_str()).collect();
        let matched = match_call_slots(
            &names,
            &required,
            function.positional_only,
            function.keyword_only,
            args.len(),
            &keywords,
            CallVariadics {
                positional: function.collector.is_some(),
                keyword: false,
            },
        )
        .ok()?;
        // Each argument the call supplies is a compile-time value, built
        // once; one typed by a declared parameter binds that parameter.
        let compiled = |argument: &Expr| self.compiled_call_argument(argument);
        let supplied_expressions: Vec<Option<&Expr>> = matched
            .slots
            .iter()
            .map(|slot| match slot {
                ArgSlot::Positional(index) => Some(&args[*index]),
                ArgSlot::Keyword(index) => Some(&kwargs[*index].value),
                ArgSlot::Default => None,
            })
            .collect();
        let supplied = supplied_expressions
            .iter()
            .map(|argument| argument.map_or(Some(None), |argument| compiled(argument).map(Some)))
            .collect::<Option<Vec<_>>>()?;
        // The collector's run, each argument at its element.
        let collected = matched
            .positional_overflow
            .iter()
            .map(|index| compiled(&args[*index]))
            .collect::<Option<Vec<_>>>()?;
        // A slot typed by its struct's parameters (`v: Self.T`) is typed at
        // the instance.
        let at_owner = |ty: &Ty| match owner.and_then(mojito_types::types::nominal_parts) {
            Some((name, instance_args)) => self.structs.get(template_name(name)).map_or_else(
                || ty.clone(),
                |info| self.substitute_at(ty, info, &instance_args),
            ),
            None => ty.clone(),
        };
        let mut patterns = Vec::new();
        let mut actuals = Vec::new();
        // A refined initializer's `out self` is the instance it constructs.
        if let (Some(refined), Some(owner)) = (&signature.refined_self, owner) {
            patterns.push(at_owner(refined));
            actuals.push(owner.clone());
        }
        let collector_element = function
            .collector
            .as_ref()
            .map(|collector| &collector.element);
        let typed_by_declaration = supplied
            .iter()
            .zip(&function.params)
            .filter_map(|(argument, param)| Some((&param.ty, argument.as_ref()?)))
            .chain(
                collected
                    .iter()
                    .filter_map(|argument| Some((collector_element?, argument))),
            );
        for (slot, argument) in typed_by_declaration {
            if let SlotType::Declared(_, declared) = slot {
                patterns.push(at_owner(declared.as_ref()?));
                // A literal constant is of the literal type carrying its
                // value, which a bare `IntLiteral` parameter binds (R1780).
                actuals.push(
                    argument
                        .as_constant()
                        .and_then(Ty::of_literal_value)
                        .or_else(|| {
                            argument
                                .meta()
                                .as_value()
                                .filter(|ty| parameter_value_type(ty))
                                .cloned()
                        })?,
                );
            }
        }
        // Its own value parameters typed by its struct's (`*values:
        // Self.element_type`) are typed at the instance.
        let decls: Vec<ParamDecl> = ParamDecl::argument_binders(&signature.decls)
            .map(|decl| match decl {
                ParamDecl::Value { ty, .. } => decl.with_value_type(at_owner(ty)),
                ParamDecl::Type { .. } | ParamDecl::Origin { .. } => decl.clone(),
            })
            .collect();
        let bound = self
            .resolve_use_params(name, &decls, param_args, &patterns, &actuals)
            .ok()?;
        let values = DependentValues::own(&self.param_context, &decls, &bound.arguments);
        let resolve = |ty: &Ty| {
            self.resolve_dependent_ty(&substitute(ty, &bound.subst), &values)
                .ok()
        };
        if let (Some(refined), Some(owner)) = (&signature.refined_self, owner)
            && resolve(&at_owner(refined)).as_ref() != Some(owner)
        {
            return None;
        }
        let mut arguments =
            Vec::with_capacity(decls.len() + function.params.len() + collected.len());
        arguments.extend(self.own_parameter_arguments(&decls, &bound.arguments, resolve)?);
        let declared_ty = |slot: &SlotType| match slot {
            SlotType::Declared(_, declared) => {
                resolve(&at_owner(declared.as_ref()?)).filter(parameter_value_type)
            }
            slot => slot.resolved(owner).cloned(),
        };
        let mut conversions = 0;
        let mut applied_params = Vec::with_capacity(function.params.len());
        for ((argument, expression), param) in supplied
            .into_iter()
            .zip(supplied_expressions)
            .zip(&function.params)
        {
            let ty = declared_ty(&param.ty)?;
            let value = match argument {
                // A display is its literal constructor's application at the
                // slot's type, as the run-time call constructs it (`[1, 2]`
                // at a `List[Int]` slot is a `List`).
                Some(_)
                    if let Some(applied) = expression
                        .and_then(|expression| self.display_application(expression, Some(&ty))) =>
                {
                    applied.ok()?
                }
                Some(argument) => {
                    conversions += self.applied_conversions(&argument, &ty);
                    self.applied_value(argument, &ty)?
                }
                None => self.applied_default(param.default.as_ref()?, &ty)?,
            };
            applied_params.push(if param.by_reference {
                self.param_context.store_to_mem(&value).ok()?
            } else {
                value
            });
        }
        // The run sits at the collector's position, flat, each argument at
        // the collector's element, or at its own element of the type pack
        // the collector is typed by: the callable's own pack as the call
        // bound it, the struct's (`*args: *Self.Ts`) as the instance does.
        let mut applied_run = Vec::with_capacity(collected.len());
        if let Some(collector) = &function.collector {
            let pack = match &collector.element {
                SlotType::Declared(_, Some(declared))
                    if let TyKind::Param { binder, .. } = declared.kind()
                        && binder.name.starts_with('*') =>
                {
                    let own = decls.iter().position(|decl| *decl.id() == binder.id);
                    Some(if let Some(position) = own {
                        bound.arguments[position].type_list_elements()?
                    } else {
                        let (name, instance_args) =
                            owner.and_then(mojito_types::types::nominal_parts)?;
                        let info = self.structs.get(template_name(name))?;
                        let elements = self.substitute_variadic_at(declared, info, &instance_args);
                        let TyKind::RuntimePack(elements) = elements.kind() else {
                            return None;
                        };
                        elements.clone()
                    })
                }
                _ => None,
            };
            for (index, argument) in collected.into_iter().enumerate() {
                let ty = match &pack {
                    Some(elements) => elements.get(index)?.clone(),
                    None => declared_ty(&collector.element)?,
                };
                conversions += self.applied_conversions(&argument, &ty);
                applied_run.push(self.applied_value(argument, &ty)?);
            }
        }
        let run_at = function
            .collector
            .as_ref()
            .map_or(applied_params.len(), |collector| collector.index);
        let after = applied_params.split_off(run_at.min(applied_params.len()));
        arguments.extend(applied_params);
        arguments.extend(applied_run);
        arguments.extend(after);
        // An element of its struct's pack (`Self.Ts[index]`) closes at the
        // instance, as a run-time method call's result does.
        let close = |ty: Ty| match owner.and_then(mojito_types::types::nominal_parts) {
            Some((name, instance_args))
                if let Some(info) = self.structs.get(template_name(name)) =>
            {
                self.close_pack_elements(
                    ty,
                    &[
                        (&decls, &bound.arguments),
                        (
                            &info.decls(),
                            &positional_pack_arguments(
                                &info.decls(),
                                &info.view_arguments(&instance_args),
                            ),
                        ),
                    ],
                )
            }
            _ => self.close_pack_elements(ty, &[(&decls, &bound.arguments)]),
        };
        let result = match &signature.result {
            Some(result) => Some(close(resolve(&at_owner(result))?)),
            None => None,
        };
        Some((arguments, result, conversions))
    }

    /// The compile-time value of a call's run-time argument `argument`: an
    /// initializer list is the construction its run-time typing spelled
    /// for the slot (`{1, 2}` at a `Box`), and an operand already built
    /// ([`Self::with_built_operands`]) is not built again.
    fn compiled_call_argument(&self, argument: &Expr) -> Option<ParamExpr> {
        let spelled = self.spelled_construction(argument);
        if spelled.is_none()
            && let Some(built) = self.built_operand(argument)
        {
            return Some(built);
        }
        let _lifting = self.lifting_position();
        if let Some(pack) = self.pack_visible_binder(argument) {
            return Some(pack);
        }
        self.compile_dependent_ct_expr(spelled.as_ref().unwrap_or(argument))
            .ok()
    }

    /// The conversion cost of applying the compile-time `value` at a slot of
    /// type `ty`, as [`Self::applied_value`] applies it: none for a value
    /// of the slot's type.
    fn applied_conversions(&self, value: &ParamExpr, ty: &Ty) -> usize {
        self.param_expr_ty(value, ty)
            .map_or(0, |source| overload_support::conversion_count(&source, ty))
    }

    /// The parameter expressions of a callable's own compile-time arguments
    /// `arguments`, bound to its parameters `decls`, each value at its
    /// parameter's type as `resolve` reads it under the bound arguments: a
    /// type parameter is its type's shape, a pack its element list.
    fn own_parameter_arguments(
        &self,
        decls: &[ParamDecl],
        arguments: &[TyArg],
        resolve: impl Fn(&Ty) -> Option<Ty>,
    ) -> Option<Vec<ParamExpr>> {
        ParamDecl::aligned_pairs(decls, arguments)
            .map(|(decl, argument)| {
                Some(match (decl, argument) {
                    (ParamDecl::Type { .. }, TyArg::Ty(ty)) => {
                        self.param_context.type_shape(ty.clone())
                    }
                    // A type pack its collector bound is its element list.
                    (ParamDecl::Type { variadic: true, .. }, TyArg::Val(_))
                        if argument.is_parameter_list() =>
                    {
                        argument.binding(&self.param_context)?
                    }
                    // A pack's visible binder is its zero-sized
                    // `ParameterList` or `TypeList`.
                    (ParamDecl::Value { variadic: true, .. }, _) => {
                        self.param_context.constant(decl.pack_value()?).ok()?
                    }
                    // A value pack's list holds each its element's value.
                    (ParamDecl::Value { ty, .. }, TyArg::Val(_))
                        if decl.is_pack_list()
                            && let Some(values) = argument.value_list_elements() =>
                    {
                        let TyKind::ParamList(element) = ty.kind() else {
                            return None;
                        };
                        let element = resolve(element)?;
                        let values = values
                            .iter()
                            .map(|value| {
                                self.applied_value_argument(value, &element)?
                                    .as_constant()
                                    .cloned()
                            })
                            .collect::<Option<Vec<_>>>()?;
                        self.param_context.constant(CtValue::Tuple(values)).ok()?
                    }
                    // A caller's pack forwarded whole (`[*mask]`) is that
                    // pack's list, which the binding checked against the
                    // element.
                    (ParamDecl::Value { .. }, TyArg::Val(_))
                        if decl.is_pack_list()
                            && let Some(pack) = argument.as_residual() =>
                    {
                        pack.clone()
                    }
                    (ParamDecl::Value { ty, .. }, TyArg::Val(_)) => {
                        self.applied_value_argument(argument, &resolve(ty)?)?
                    }
                    _ => return None,
                })
            })
            .collect()
    }

    /// The parameter expression of a call argument for a parameter of type
    /// `ty`.
    pub(super) fn applied_argument(&self, argument: &Expr, ty: &Ty) -> Option<ParamExpr> {
        let _lifting = self.lifting_position();
        let argument = self.compile_dependent_ct_expr(argument).ok()?;
        self.applied_value(argument, ty)
    }

    /// The parameter expression of a declared default a call omits, for a
    /// parameter of type `ty`. The default is its declaration's, so it
    /// stands only where every name it reads means what it means there: no
    /// local and no binder of the calling declaration.
    fn applied_default(&self, default: &Expr, ty: &Ty) -> Option<ParamExpr> {
        names_read(default)
            .iter()
            .all(|name| {
                name != "Self"
                    && self.binding_scope(name).is_none_or(|scope| scope == 0)
                    && self.value_parameter_in_scope(name).is_none()
            })
            .then(|| self.applied_argument(default, ty))
            .flatten()
    }

    /// `value` as the argument of a parameter of type `ty`. A literal is the
    /// value the parameter holds, so that `h(2)` is `h(n)` at `n = 2`. A
    /// value of another type converts to a struct `ty` through its
    /// `@implicit` constructor, as the run-time argument does, so `L(4) + 1`
    /// over `__add__(self, rhs: Self)` applies `__add__` to `L(4)` and
    /// `L(1)` ([`Self::implicit_parameter_application`]).
    pub(super) fn applied_value(&self, value: ParamExpr, ty: &Ty) -> Option<ParamExpr> {
        match value.as_constant() {
            Some(closed) => self.applied_closed(closed.clone(), ty),
            None => self.applied_residual(value, ty),
        }
    }

    /// [`Self::applied_value`] of a closed value.
    pub(super) fn applied_closed(&self, value: CtValue, ty: &Ty) -> Option<ParamExpr> {
        let argument = match &value {
            // A function's symbol carries no signature: it is a value of
            // the function type it materializes at.
            closed @ CtValue::FuncSymbol(_) => {
                self.param_context.constant_as(closed.clone(), ty).ok()
            }
            closed => closed
                .clone()
                .materialize_as(ty)
                .and_then(|closed| self.param_context.constant(closed).ok()),
        };
        if let Some(argument) = argument.filter(|argument| argument.meta().as_value() == Some(ty)) {
            return Some(argument);
        }
        let source = self.ct_value_ty(&value, ty).filter(|source| source != ty)?;
        self.implicit_parameter_application(&source, ty, |slot| self.applied_closed(value, slot))
            .ok()
            .flatten()
    }

    /// [`Self::applied_value`] of the value argument `argument`.
    fn applied_value_argument(&self, argument: &TyArg, ty: &Ty) -> Option<ParamExpr> {
        match (argument.spelled_value(), argument.as_residual()) {
            (Some(closed), _) => self.applied_closed(closed.into_owned(), ty),
            (_, Some(residual)) => self.applied_residual(residual.clone(), ty),
            _ => None,
        }
    }

    /// [`Self::applied_value`] of a residual, a string parameter's
    /// application at a string `ty` included.
    fn applied_residual(&self, value: ParamExpr, ty: &Ty) -> Option<ParamExpr> {
        let argument = self
            .string_parameter_application(&value, ty)
            .unwrap_or(value);
        if argument.meta().as_value() == Some(ty) {
            return Some(argument);
        }
        let source = argument
            .meta()
            .value_ty()
            .or_else(|| self.type_pack_list_ty(&argument))
            .filter(|source| source != ty)?;
        self.implicit_parameter_application(&source, ty, |slot| {
            self.applied_residual(argument.clone(), slot)
        })
        .ok()
        .flatten()
    }

    /// The application of the function MIR lifts for `expr`, an expression
    /// of a body of type `ty` that reads `names`: one function per
    /// expression over the same binders and bindings.
    pub(super) fn named_application(
        &self,
        expr: &Expr,
        names: &[String],
        ty: Ty,
    ) -> Option<ParamExpr> {
        // The function is over the binders the expression reads, so that it
        // is one function under a `comptime for` and outside it.
        let mut binders = self.binders_in_scope();
        if let Some(mut read) = self.binders_read(expr, names) {
            // A binder typed over another (a loop's iterator over `T`)
            // brings that one too.
            loop {
                let typed_over: Vec<_> = binders
                    .iter()
                    .filter_map(ParamExpr::as_decl_ref)
                    .filter(|candidate| {
                        !read.contains(&candidate.id)
                            && binders.iter().any(|kept| {
                                kept.as_decl_ref()
                                    .is_some_and(|kept| read.contains(&kept.id))
                                    && meta_names_binder(kept.meta(), candidate)
                            })
                    })
                    .map(|candidate| candidate.id.clone())
                    .collect();
                if typed_over.is_empty() {
                    break;
                }
                read.extend(typed_over);
            }
            binders.retain(|binder| {
                binder
                    .as_decl_ref()
                    .is_some_and(|reference| read.contains(&reference.id))
            });
        }
        let bindings: Vec<_> = names
            .iter()
            .cloned()
            .chain(callees_read(expr))
            .map(|name| self.lookup_owner(&name))
            .collect();
        let owner = self.lifted_function_owner();
        let known = self
            .lifted_applications
            .borrow()
            .iter()
            .find(|known| {
                known.owner == owner
                    && known.expression == *expr
                    && known.binders == binders
                    && known.bindings == bindings
                    && known.application.meta().as_value() == Some(&ty)
            })
            .map(|known| known.application.clone());
        known.or_else(|| {
            let name = self.lifted_function_name(&owner);
            let application = self.param_context.apply(
                &name,
                &binders,
                mojito_types::param_expr::MetaTy::value(ty),
            );
            self.lifted_applications
                .borrow_mut()
                .push(LiftedApplication {
                    owner,
                    expression: expr.clone(),
                    binders,
                    bindings,
                    application: application.clone(),
                });
            Some(application)
        })
    }

    /// The declaration that owns a function the check lifts here: the one
    /// whose body is being checked, or `__toplevel__` at module scope.
    fn lifted_function_owner(&self) -> String {
        self.lifting_owner
            .clone()
            .unwrap_or_else(|| "__toplevel__".to_string())
    }

    /// A new function `owner` lifts, named by `owner` and the count of
    /// those it lifted before, so the name is the same in every
    /// compilation.
    fn lifted_function_name(&self, owner: &str) -> String {
        let mut counts = self.lifted_counts.borrow_mut();
        let index = counts.entry(owner.to_string()).or_default();
        let name = mojito_symbol::symbol::lifted_check_name(owner, *index);
        *index += 1;
        name
    }

    /// The binders `expr` reads through the `names` it spells: each binder
    /// it names, those a local display binding, a local `comptime`
    /// parameter expression, or a local reflection handle it names is over,
    /// and the enclosing struct's for `Self`. A type alias, type parameter,
    /// or `Self` it calls as a constructor (`TInt(…)`, `Self()`) counts as
    /// one it names. `None` when the binders are not known (a type-shaped
    /// argument, a local value that denotes no parameter expression), where
    /// every binder in scope stands in, as for a call of a nested `def`.
    fn binders_read(
        &self,
        expr: &Expr,
        names: &[String],
    ) -> Option<HashSet<mojito_types::param_expr::ParamId>> {
        struct Types(bool);
        impl mojito_ast::visit::Visitor for Types {
            fn visit_annotation(&mut self, _annotation: &Expr) {
                self.0 = true;
            }
        }
        let mut types = Types(false);
        mojito_ast::visit::walk_expr(&mut types, expr);
        // A nested `def` is a generator over the whole enclosing scope.
        if types.0
            || callees_read(expr)
                .iter()
                .any(|callee| self.compile_time_callee(callee))
        {
            return None;
        }
        let aliases: Vec<String> = callees_read(expr)
            .into_iter()
            .filter(|callee| callee == "Self" || self.lookup_tparam(callee).is_some())
            .collect();
        let mut read = HashSet::new();
        for name in names.iter().chain(&aliases) {
            if name == "Self" {
                // `Self` holds every binder of its struct, an origin's
                // `mut=` binder among them.
                read.extend(self.self_decls.iter().map(|decl| decl.id().clone()));
                read.extend(
                    self.self_struct_params()
                        .into_iter()
                        .flat_map(ParamDecl::mutability_binders)
                        .map(|decl| decl.id().clone()),
                );
                continue;
            }
            // A bare type argument (`width[T]()`) names its binder; a local
            // type alias (`comptime F = G[dtype]`) is over binders unknown
            // here.
            let type_parameter = self.lookup_tparam(name);
            match type_parameter.as_ref().map(Ty::kind) {
                Some(TyKind::Param { binder, .. }) => {
                    read.insert(binder.id.clone());
                    continue;
                }
                Some(_) => return None,
                None => {}
            }
            let denoted = match self.display_named(name) {
                Some(display) => Some(display.sequence.clone()),
                None => self.value_parameter_in_scope(name),
            };
            match denoted {
                Some(denoted) => {
                    // A type it embeds over a binder (the instance an
                    // `__init__` application constructs) is type-shaped,
                    // but a bare type binder (a `reflect[T]` query's
                    // subject) is the binder it reads.
                    let mut typed = false;
                    denoted.visit(&mut |node| {
                        for embedded in node.embedded_types() {
                            typed |= !read_type_binder(embedded, &mut read);
                        }
                        if let mojito_types::param_expr::ParamKind::DeclRef(reference) = node.kind()
                        {
                            read.insert(reference.id.clone());
                        }
                    });
                    if typed {
                        return None;
                    }
                }
                // A local reflection handle (`comptime r = reflect[T]`)
                // reads the binders its subject names.
                None if let Some(subject) = self
                    .local_comptime_value(name)
                    .and_then(|bound| self.reflection_handle(bound).ok().flatten()) =>
                {
                    if !read_type_binder(&subject, &mut read) {
                        return None;
                    }
                }
                None if self.binding_scope(name).is_none_or(|scope| scope == 0) => {}
                None => return None,
            }
        }
        Some(read)
    }

    /// Record on each expression the executable check lifted the
    /// application it denotes, beside the expression's own checked
    /// operation (`SemanticAdjustment::ComptimeApplication`).
    pub(super) fn record_lifted_applications(&self) {
        use mojito_checked::checked::SemanticAdjustment;
        // A lifted application no node holds was built inside an
        // enclosing application, whose attribute already folds it.
        for (span, application) in self
            .lifted_expressions
            .borrow()
            .iter()
            .filter(|(span, _)| self.emitter.borrow().holds(span))
        {
            let mut record = self.record_at(span.clone());
            let operation = match record.adjustment.take().map(|operation| *operation) {
                Some(SemanticAdjustment::ComptimeApplication { operation, .. }) => operation,
                operation => operation.map(Box::new),
            };
            record.adjustment = Some(Box::new(SemanticAdjustment::ComptimeApplication {
                operation,
                application: application.clone(),
            }));
        }
    }

    /// Whether `element` is a nominal `Tuple`, or a non-generic fieldwise
    /// struct, whose elements or fields are numbers, booleans, strings, or
    /// such aggregates: a parameter value a loop binder holds, which a
    /// backend materializes as a closed constant, or constructs where a
    /// string leaf makes it no constant.
    fn parameter_aggregate_element(&self, element: &Ty) -> bool {
        let leaf = |ty: &Ty| {
            (ty.is_int()
                || ty.is_float64()
                || ty.is_bool()
                || ty.is_string_literal()
                || ty.kind().is_numeric_literal())
                || ty
                    .kind()
                    .as_non_pointer_struct()
                    .is_some_and(|(name, args)| {
                        args.is_empty() && mojito_types::types::is_stdlib_string_struct(name)
                    })
                || self.parameter_aggregate_element(ty)
        };
        if let Some(elements) = mojito_types::types::tuple_elements(element) {
            return !elements.is_empty() && elements.into_iter().all(leaf);
        }
        element
            .kind()
            .as_non_pointer_struct()
            .is_some_and(|(name, args)| {
                args.is_empty()
                    && self.structs.get(name).is_some_and(|info| {
                        info.fieldwise_init
                            && info.decls().is_empty()
                            && !info.fields.is_empty()
                            && info.fields.iter().all(|(_, ty)| leaf(ty))
                    })
            })
    }

    /// Whether `iter` is a display the elaborator evaluates per instance
    /// when the check does not close it: a collection display of scalars
    /// ([`evaluated_display`]), or a list display of parameter aggregates
    /// ([`Self::parameter_aggregate_element`]).
    fn evaluated_display(&self, iter: &Expr, element: &Ty) -> bool {
        evaluated_display(iter, element)
            || (matches!(&iter.kind, ExprKind::ListLit(items) if !items.is_empty())
                && self.parameter_aggregate_element(element))
    }

    /// The value-parameter scope beside the innermost open type-parameter
    /// scope, edited by `edit`. A level past it is dead: `pop_param_scope`
    /// closes both.
    pub(super) fn edit_innermost_value_scope(
        &self,
        edit: impl FnOnce(&mut HashMap<String, ParamExpr>),
    ) {
        let mut scopes = self.param_scopes.borrow_mut();
        let level = scopes.types.len().checked_sub(1);
        level
            .and_then(|level| scopes.values.get_mut(level))
            .map(edit);
    }

    /// What a `comptime NAME = value` with no binders in scope denotes
    /// where it is read at compile time: its parameter expression, or the
    /// application of the function the check lifts for its initializer. A
    /// module constant's lifted function is named by the constant
    /// (`$comptime$NAME$module`), the same in every pass, so a display
    /// constant is one application, evaluated once, whatever reads it.
    /// `None` when the initializer denotes nothing.
    pub(super) fn binderless_comptime_expression(
        &self,
        name: &str,
        value: &Expr,
        scope: ConstantScope<'_>,
    ) -> Result<Option<ParamExpr>, TypeError> {
        // A closed module constant is the attribute its declaration folded
        // to, which every read denotes, and a type-valued one is an alias:
        // neither requests anything.
        if matches!(scope, ConstantScope::Module(_))
            && (self.closed_module_attribute(value).is_some()
                || self
                    .compile_dependent_ct_expr(value)
                    .is_ok_and(|built| *built.meta() == mojito_types::param_expr::MetaTy::Type))
        {
            return Ok(None);
        }
        if let Some(expression) = self.comptime_value_expression(value) {
            return Ok(Some(expression));
        }
        Ok(self
            .requested_binding(value, scope)?
            .map(|application| self.module_lifted_application(name, value, application)))
    }

    /// Bind a local `comptime NAME = value` over the binders of the template
    /// body being checked, which the elaborator keeps (`comptime m = N + 1`):
    /// a type-valued one is a scoped type alias, and a value-valued one names
    /// its parameter expression wherever the body reads a compile-time value
    /// (a type argument, a `comptime if` condition), as upstream's
    /// `comptime` alias does. A type alias records no statement binding, so
    /// MIR gives it no runtime form. Returns `false` when the binding is not
    /// symbolic, or when the ordinary binding path still types its runtime
    /// reads.
    /// The rejection of a `comptime` declaration whose annotation names a
    /// value type and whose initializer is a type (`comptime x: Int = T`),
    /// as [`Self::type_value_mismatch`] reports it. `None` when the
    /// annotation admits a type or the initializer is not one.
    pub(super) fn type_initializer_mismatch(
        &self,
        annotation: &Expr,
        value: &Expr,
    ) -> Option<TypeError> {
        let CtMemberReq::Value(expected) = self.ct_member_req_from_anno(&[], annotation).ok()?
        else {
            return None;
        };
        let operand = self.comptime_type_operand(value).ok()??;
        self.type_value_mismatch(operand, &expected)
    }

    /// The rejection of a value initializer under a type-of-types
    /// annotation (`comptime X: Movable = 3`): upstream converts the
    /// value's type to the declared trait metatype, which no value type
    /// converts to.
    pub(super) fn value_initializer_mismatch(
        &self,
        annotation: &Expr,
        value: &Expr,
    ) -> Option<TypeError> {
        let CtMemberReq::Type { bounds, .. } =
            self.ct_member_req_from_anno(&[], annotation).ok()?
        else {
            return None;
        };
        let built = self
            .evaluating(|| self.compile_dependent_ct_expr(value))
            .ok()?;
        let found = built.meta().as_value()?;
        Some(self.metatype_conversion(found, &bounds))
    }

    /// The rejection of a parameterized body that evaluates to a value
    /// under a type requirement bounded by `bounds` (``comptime Raw[i: Int]:
    /// Movable = i``), evaluated under its binders `decls`:
    /// upstream converts the value's type to the declared metatype, which
    /// no value type converts to. `None` when the body evaluates to no value.
    pub(super) fn parameterized_value_mismatch(
        &self,
        decls: &[ParamDecl],
        value: &Expr,
        bounds: &[String],
    ) -> Option<TypeError> {
        let built = self.lower_parametric_value(decls, value, None).ok()?;
        let found = built.meta().as_value()?;
        Some(self.metatype_conversion(found, bounds))
    }

    /// The rejection of the type `ty` bound where a value of `expected` is
    /// declared: upstream converts the type's metatype to `expected`, and a
    /// type binder's metatype (its trait bound) or a struct's
    /// (`AnyStruct[S]`) converts to no value type. `None` when `expected`
    /// is itself a type of types.
    pub(super) fn type_value_mismatch(&self, ty: Ty, expected: &Ty) -> Option<TypeError> {
        if admits_type(expected) {
            return None;
        }
        let ty = self.opaque_element(&ty).unwrap_or(ty);
        if !matches!(ty.kind(), TyKind::Param { .. }) && ty == *expected {
            return Some(TypeError::TypeAsInstance(ty.to_string()));
        }
        Some(TypeError::MetatypeConversion {
            found: self.metatype_of(ty).to_string(),
            expected: expected.to_string(),
        })
    }

    /// The metatype of the type `ty` read as a value, as upstream types the
    /// reference: a type binder's is its trait bound (`AnyType` when
    /// unbounded), any other type's its `AnyStruct`.
    pub(super) fn metatype_of(&self, ty: Ty) -> Ty {
        match ty.kind() {
            TyKind::Param { bounds, .. } => {
                TyKind::Trait(self.binder_metatype_traits(bounds)).into()
            }
            _ => TyKind::AnyStruct(ty).into(),
        }
    }

    /// The metatype of a type binder bounded by `bounds`, as upstream
    /// spells it: the canonical trait composition, or `AnyType`.
    pub(super) fn binder_metatype(&self, bounds: &[String]) -> String {
        self.binder_metatype_traits(bounds).join(" & ")
    }

    /// The trait set of the metatype of a type binder bounded by `bounds`:
    /// the canonical set, or `AnyType` alone.
    pub(super) fn binder_metatype_traits(&self, bounds: &[String]) -> Vec<String> {
        if bounds.is_empty() {
            return vec!["AnyType".to_string()];
        }
        self.canonical_trait_set(bounds)
    }

    pub(super) fn bind_template_comptime(
        &mut self,
        stmt: &Stmt,
        name: &str,
        annotation_expression: Option<&Expr>,
        value: &Expr,
    ) -> Result<bool, TypeError> {
        let annotation = annotation_expression;
        // An annotation naming a struct the value is not converts it
        // through the struct's `@implicit` constructor, as a parameter
        // argument converts: `comptime w: L = 4` binds `L(4)`.
        if !self.function_bases.is_empty()
            && let Some(annotation) = annotation
            && let Some(converted) = self.annotated_comptime_conversion(annotation, value)
        {
            let level = self.param_depth().saturating_sub(1);
            self.local_comptime_parameters
                .last_mut()
                .ok_or_else(|| {
                    TypeError::InvariantViolation("checker scope stack is empty".to_string())
                })?
                .insert(name.to_string(), (level, converted));
            return Ok(false);
        }
        // A string literal's KGEN string, or a closed raw list read off a
        // struct's parameter, is compile-time only before any probe below
        // types it as a template's expression.
        if self.reads_raw_list(value) {
            self.check_raw_list_annotation(name, annotation, value)?;
            return self.bind_compile_time_only_value(name, annotation, value);
        }
        if self.reads_literal_value(value) || self.builds_attribute(value) {
            return self.bind_compile_time_only_value(name, annotation, value);
        }
        // A reflected field type (`comptime F = r.field_at[1].T`) is a type
        // alias where a type is read, and the `AnyType` value it spells
        // where a binder takes it.
        if !self.function_bases.is_empty()
            && let Some(ty) = self.reflected_type_operand(value)?
        {
            self.bind_local_type_alias(name, ty, value)?;
            self.local_comptime_values
                .last_mut()
                .ok_or_else(|| {
                    TypeError::InvariantViolation("checker scope stack is empty".to_string())
                })?
                .insert(name.to_string(), value.clone());
            return Ok(true);
        }
        // A module generator constant is bound ahead of its statement, or,
        // reading a struct's member, by it.
        if self.function_bases.is_empty() && self.scopes.len() == 1 {
            if matches!(self.module_values.get(name), Some(CtValue::Generator(_))) {
                return Ok(true);
            }
            if let Ok(folded) = self.fold_ct_expr(value)
                && let Some(generator @ CtValue::Generator(_)) = folded.as_constant()
            {
                self.module_values
                    .insert(name.to_string(), generator.clone());
                return Ok(true);
            }
        }
        // A parameterized declaration read unapplied (`comptime g = T.get`,
        // `comptime t = Twice`) is a generator, compile-time data with no
        // runtime form: the binding is its parameter expression alone.
        if !self.function_bases.is_empty()
            && let Ok(generator) = self.compile_dependent_ct_expr(value)
            && generator
                .meta()
                .as_value()
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Generator(_)))
        {
            if let Some(annotation) = annotation {
                let expected = self
                    .resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?;
                let found = generator.meta().to_string();
                if !generator
                    .meta()
                    .is_generator_of(&MetaTy::value(expected.clone()))
                {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.to_string(),
                        found,
                        context: format!("comptime '{name}'"),
                    });
                }
            }
            let level = self.param_depth().saturating_sub(1);
            self.local_comptime_parameters
                .last_mut()
                .ok_or_else(|| {
                    TypeError::InvariantViolation("checker scope stack is empty".to_string())
                })?
                .insert(name.to_string(), (level, generator));
            return Ok(true);
        }
        // A function named bare or specialized is its symbol (`comptime h =
        // sq`, `comptime g = twice[4]`), which a call of the binding calls;
        // the statement types the binding. A module constant's symbol
        // folded before any declaration, unless its annotation selects it
        // from an overload set, which binds here.
        if let Some(symbol) = self.annotated_function_value(annotation, value) {
            let symbol = symbol?;
            if self.function_bases.is_empty() {
                if let Some(folded) = symbol.as_constant()
                    && !self.has_module_constant_entry(name)
                {
                    self.module_values.insert(name.to_string(), folded.clone());
                }
            } else {
                let level = self.param_depth().saturating_sub(1);
                if let Some(scope) = self.local_comptime_parameters.last_mut() {
                    scope.insert(name.to_string(), (level, symbol));
                }
            }
            return Ok(false);
        }
        let Some(level) = self.param_depth().checked_sub(1) else {
            if self.bind_compile_time_only_value(name, annotation, value)? {
                return Ok(true);
            }
            // A body with no binders keeps a binding only when it applies a
            // callable (`comptime x = f(1)`): its reads in a compile-time
            // position are the application, and the rest of the statement
            // is typed as any binding is.
            let scope = if self.function_bases.is_empty() {
                // A closed constant folds to its attribute where its
                // initializer first builds, which may read a constant bound
                // only by its own statement (`NAMES[1]`).
                if let Some(folded) = self.closed_module_attribute(value)
                    && !self.has_module_constant_entry(name)
                {
                    self.module_values.insert(name.to_string(), folded);
                }
                ConstantScope::Module(annotation_expression)
            } else {
                ConstantScope::Local
            };
            if let Some(expression) = self.binderless_comptime_expression(name, value, scope)?
                && let Some(scope) = self.local_comptime_parameters.last_mut()
            {
                scope.insert(name.to_string(), (0, expression));
            }
            return Ok(false);
        };
        if let Some(ty) = self.comptime_type_operand(value)? {
            self.bind_local_type_alias(name, ty, value)?;
            return Ok(true);
        }
        if let Some((target, display)) = self.aliased_display(value) {
            // An alias of a display binding (`comptime A = L`) is another
            // name of that binding: it denotes the same sequence, and MIR
            // sees a read of it, and the statement, as the display's.
            self.declare_alias(name, target)?;
            self.record_statement_binding(stmt, name);
            self.local_comptime_displays
                .last_mut()
                .ok_or_else(|| {
                    TypeError::InvariantViolation("checker scope stack is empty".to_string())
                })?
                .insert(name.to_string(), display);
            return Ok(true);
        }
        // A subscript of a binding of an application is the subscript's own
        // application, its element loaded as upstream's `load_from_mem`.
        let denoted = self
            .comptime_value_expression(value)
            .filter(|_| !self.subscripts_application(value));
        if let Some(expression) = denoted.clone() {
            // An annotation names the parameter expression's own type: no
            // conversion applies to one.
            if let (Some(annotation), Some(found)) = (annotation, expression.meta().as_value()) {
                let expected = self
                    .resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?;
                // A `SIMDLength` in an `Int` binding binds its lane count,
                // as an `Int` parameter slot does, and every read
                // materializes that count.
                if let Some(lanes) = self.simd_length_lanes(found, &expected, &expression) {
                    let lanes = lanes?;
                    self.declare_immutable(name, expected)?;
                    self.record_statement_binding(stmt, name);
                    self.record_at(stmt.source_span()).comptime_value =
                        Some(Box::new(lanes.clone()));
                    if let Some(scope) = self.local_comptime_parameters.last_mut() {
                        scope.insert(name.to_string(), (level, lanes));
                    }
                    return Ok(true);
                }
                // Any other annotation converts the value, as a runtime
                // binding's does (`comptime x: Float64 = i`).
                if &expected != found && !(expected.is_int() || expected.kind().is_bool()) {
                    return Ok(false);
                }
                if &expected != found {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.to_string(),
                        found: found.to_string(),
                        context: format!("comptime '{name}'"),
                    });
                }
            }
            // A raw parameter list (`comptime raw = vs.values`) is
            // compile-time data with no runtime form: the binding is its
            // parameter expression alone, which every read names.
            let raw_list = self.value_pack_named(value).is_none()
                && expression.as_decl_ref().is_some()
                && matches!(
                    expression.meta(),
                    mojito_types::param_expr::MetaTy::ParamList(_)
                );
            let expression = self.alias_value(value, expression);
            if let Some(scope) = self.local_comptime_parameters.last_mut() {
                scope.insert(name.to_string(), (level, expression));
            }
            if raw_list {
                return Ok(true);
            }
        }
        if let Some((element, ty, construction)) = self.evaluated_display_binding(value, annotation)
        {
            // The name is typed for the compile-time expressions that read
            // it, and its statement binding is the one a lifted function
            // binds the display to.
            self.declare_immutable(name, ty.clone())?;
            self.record_statement_binding(stmt, name);
            let display = self.record_display_binding(name, value, &element, ty, construction)?;
            self.local_comptime_displays
                .last_mut()
                .ok_or_else(|| {
                    TypeError::InvariantViolation("checker scope stack is empty".to_string())
                })?
                .insert(name.to_string(), display);
            return Ok(true);
        }
        if self.bind_compile_time_only_value(name, annotation, value)? {
            return Ok(true);
        }
        // A closed binding is the application it requests, else the
        // constant it builds to (`comptime s = "Lo"`). An annotation that
        // holds it as a constant of its own type (`comptime n: Int = 1`)
        // binds that constant, which MIR reads off the initializer; any
        // other annotation converts it.
        let expression = match denoted {
            Some(_) => None,
            None => match self.requested_binding(value, ConstantScope::Local)? {
                Some(requested) => Some(requested),
                None => self.closed_constant_expression(value).and_then(|closed| {
                    let Some(annotation) = annotation else {
                        return Some(closed);
                    };
                    let expected = self
                        .resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)
                        .ok()?;
                    let held = self
                        .applied_closed(closed.as_constant()?.clone(), &expected)
                        .filter(|held| held.as_constant().is_some())?;
                    self.lifted_expressions
                        .borrow_mut()
                        .insert(value.source_span(), held.clone());
                    Some(held)
                }),
            },
        };
        if let Some(expression) = expression
            && let Some(scope) = self.local_comptime_parameters.last_mut()
        {
            scope.insert(name.to_string(), (level, expression));
        }
        Ok(false)
    }

    /// The application of the `@implicit` constructor of the struct
    /// `annotation` names that converts a `comptime` binding's `value` of
    /// another type, which the pin binds: `comptime w: L = 4` is `L(4)`
    /// ([`Self::converted_parameter_value`]). `None` for an annotation
    /// naming no struct, a value already of its type, or one no
    /// constructor converts, which the binding's ordinary check rejects.
    pub(super) fn annotated_comptime_conversion(
        &self,
        annotation: &Expr,
        value: &Expr,
    ) -> Option<ParamExpr> {
        // A trait (`comptime C: Hooks = …`) names no struct to convert to.
        let expected = self
            .resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)
            .ok()
            .filter(|expected| expected.kind().is_non_pointer_struct())?;
        let compiled = self.compile_dependent_ct_expr(value).ok()?;
        self.converted_parameter_value(value, &compiled, &expected)
    }

    /// The conversion of a value of type `found` to the metatype of types
    /// bounded by `bounds`, which never succeeds.
    fn metatype_conversion(&self, found: &Ty, bounds: &[String]) -> TypeError {
        TypeError::MetatypeConversion {
            found: found.to_string(),
            expected: TyKind::Trait(self.binder_metatype_traits(bounds)).to_string(),
        }
    }

    /// Require a raw list binding's annotation, if any, to name the list's
    /// type (`comptime raw: _MLIR.KGENParamListType[Int] =
    /// ParameterList.of[4, 5].values`).
    fn check_raw_list_annotation(
        &self,
        name: &str,
        annotation: Option<&Expr>,
        value: &Expr,
    ) -> Result<(), TypeError> {
        let (Some(annotation), Some(found)) = (annotation, self.member_value_type(value)) else {
            return Ok(());
        };
        let expected =
            self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?;
        if self.coerces_by_origins(&found, &expected) || self.param_list_converts(&found, &expected)
        {
            return Ok(());
        }
        Err(TypeError::TypeMismatch {
            expected: expected.to_string(),
            found: found.to_string(),
            context: format!("comptime '{name}'"),
        })
    }

    /// Require a `TypeList` binding's annotation, if any, to accept the
    /// list's type (`comptime tl: TypeList[Trait=Movable, Ts.values] = Ts`),
    /// as a runtime binding's does.
    fn check_type_list_annotation(
        &self,
        name: &str,
        annotation: Option<&Expr>,
        value: &Expr,
    ) -> Result<(), TypeError> {
        let Some(annotation) = annotation else {
            return Ok(());
        };
        let found = {
            let _position = self.comptime_position();
            self.infer(value)?
        };
        let expected =
            self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?;
        if self.coerces_by_origins(&found, &expected) {
            return Ok(());
        }
        Err(TypeError::TypeMismatch {
            expected: expected.to_string(),
            found: found.to_string(),
            context: format!("comptime '{name}'"),
        })
    }

    /// Bind a reflection handle (`reflect[T]`, `r.field["x"]`), a reflected
    /// list (`r.field_names()`), a string literal's KGEN string
    /// (`"None".value`), a closed raw list (`ParameterList.of[4, 5].values`),
    /// or a `TypeList` value (`Ts`, `TypeList.of[Trait=AnyType, Int]()`,
    /// `TypeList._concat[Self.Ts.values, OtherTs.values]()`): a compile-time
    /// position reads the bound expression, and a run-time read of a
    /// `TypeList` spells it again ([`Self::infer_type_list_binding_read`]).
    /// `false` when `value` is none of these.
    fn bind_compile_time_only_value(
        &mut self,
        name: &str,
        annotation: Option<&Expr>,
        value: &Expr,
    ) -> Result<bool, TypeError> {
        let type_list = matches!(self.type_list_operand(value), Ok(Some(_)));
        // A handle binds as written: a bad selection
        // (`reflect[P].field["missing"]`) is reported where it is read, as
        // the pin runs an unread binding.
        if !(type_list
            || super::reflection::spells_reflection_handle(value)
            || matches!(self.reflection_handle(value), Ok(Some(_)))
            || matches!(self.reflection_list(value), Ok(Some(_)))
            || self.reads_literal_value(value)
            || self.builds_attribute(value)
            || self.reads_raw_list(value))
        {
            return Ok(false);
        }
        if type_list {
            self.check_type_list_annotation(name, annotation, value)?;
        }
        self.local_comptime_values
            .last_mut()
            .ok_or_else(|| {
                TypeError::InvariantViolation("checker scope stack is empty".to_string())
            })?
            .insert(name.to_string(), value.clone());
        Ok(true)
    }

    /// The application a local `comptime` binding of a body denotes when
    /// its initializer applies a callable at a type no parameter expression
    /// spells (`comptime s = label(3)`, a `String`): the function MIR lifts
    /// for it, at the initializer's own type, which the elaborator below MIR
    /// demands and runs once per instance. A module constant's collection
    /// display, and a dictionary or set constructor call in either scope, is
    /// one too ([`super::lifts_comptime_value`]). `None` for any other
    /// initializer.
    fn requested_binding(
        &self,
        value: &Expr,
        scope: ConstantScope<'_>,
    ) -> Result<Option<ParamExpr>, TypeError> {
        let (lifted, annotation) = match scope {
            // A module constant the one builder does not fold closed
            // (`max(3, 4)`) is the application its initializer computes.
            ConstantScope::Module(annotation) => (
                super::lifts_comptime_value(value, self)
                    || (self.calls_builtin_function(value)
                        && self.closed_module_constant(value).is_none()),
                annotation,
            ),
            // A local display keeps its display route
            // (`evaluated_display_binding`); a constructor call is lifted,
            // and so is a subscript of a binding of an application
            // (`L[0]`), upstream's `load_from_mem` of its element.
            ConstantScope::Local => (
                (matches!(value.kind, ExprKind::Call { .. })
                    && super::lifts_comptime_value(value, self))
                    || self.subscripts_application(value),
                None,
            ),
        };
        if !(lifted || self.applies_callable(value)) {
            return Ok(None);
        }
        // A display takes its annotation as its contextual type, as a `var`
        // initializer does.
        let expected = annotation
            .filter(|_| {
                matches!(
                    value.kind,
                    ExprKind::ListLit(_) | ExprKind::BraceLit(_) | ExprKind::InitializerList { .. }
                )
            })
            .map(|annotation| {
                self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)
            })
            .transpose()?;
        if let ExprKind::Call { name, .. } = &value.kind
            && self
                .lookup(name)
                .and_then(Ty::callable)
                .is_some_and(|func| func.raises)
        {
            return Err(TypeError::Unsupported(
                "cannot call raising function in comptime initializer".to_string(),
            ));
        }
        if !self.reads_compile_time_alone(value) {
            return Err(self.dynamic_value_error(value, "comptime initializer"));
        }
        // A raising operation anywhere in it (`{"a": 1}["a"]`) is the
        // pin's rejection too.
        let (ty, raised) = self.observing_raises(|| {
            let _position = self.comptime_position();
            match &expected {
                Some(expected) => self.infer_with_expected(value, expected, true),
                None => self.infer(value),
            }
        });
        if raised {
            return Err(TypeError::Unsupported(
                "cannot call raising function in comptime initializer".to_string(),
            ));
        }
        let ty = mojito_types::types::default_literal(&ty?);
        let application = self.named_application(value, &names_read(value), ty.clone());
        if let Some(application) = &application {
            self.lifted_expressions
                .borrow_mut()
                .insert(value.source_span(), application.clone());
        }
        self.load_compile_time_result(value, &ty, application.is_some());
        Ok(application)
    }

    /// The attribute a closed module constant other than a collection
    /// display folds to ([`Self::closed_module_constant`]); a display is
    /// the application the check lifts.
    fn closed_module_attribute(&self, value: &Expr) -> Option<CtValue> {
        if super::lifts_comptime_value(value, self) {
            return None;
        }
        self.closed_module_constant(value)
    }

    /// Whether `value` calls a builtin function the check types itself
    /// (`max(3, 4)`, `abs(n)`): an application the elaborator does not
    /// fold, as upstream's interpreter runs the library function. The
    /// queries the elaborator folds (`range`, `reflect`,
    /// `conforms_to`, `materialize`) are not.
    fn calls_builtin_function(&self, value: &Expr) -> bool {
        struct Finder<'c> {
            checker: &'c Checker,
            found: bool,
        }
        impl mojito_ast::visit::Visitor for Finder<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                if let ExprKind::Call { name, .. } = &expr.kind {
                    self.found |= !super::builtins::names_range(name)
                        && !matches!(name.as_str(), "reflect" | "conforms_to" | "materialize")
                        && self.checker.binding_scope(name).is_none()
                        && super::CalleeOracle::callee(self.checker, name) == super::Callee::Other;
                }
            }
        }
        let mut finder = Finder {
            checker: self,
            found: false,
        };
        mojito_ast::visit::walk_expr(&mut finder, value);
        finder.found
    }

    /// Run `check`, reporting whether it typed a raising operation that no
    /// `try` inside it handles.
    fn observing_raises<T>(&self, check: impl FnOnce() -> T) -> (T, bool) {
        self.raise_observation_frames
            .borrow_mut()
            .push((self.handled_raise_depth, false));
        let checked = check();
        let raised = self
            .raise_observation_frames
            .borrow_mut()
            .pop()
            .is_some_and(|(_, raised)| raised);
        (checked, raised)
    }

    /// Whether `value` subscripts a `comptime` binding of an application,
    /// local or module (`L[0]` over `comptime L = [mk(3), mk(4)]`).
    fn subscripts_application(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Index { object, .. }
        if matches!(&object.kind, ExprKind::Identifier(name)
            if self.local_comptime_application(name).is_some()
                || (self.binding_scope(name) == Some(0)
                    && self.module_constant_value(name).is_some_and(|expression| {
                        matches!(
                            expression.kind(),
                            mojito_types::param_expr::ParamKind::Apply { .. }
                        )
                    }))))
    }

    /// Whether `value` applies a callable ([`super::applies_callable`]), as
    /// the elaborator keeps a binding of one for the check, or reads a
    /// module constant or a local display binding that does. A module
    /// constant folded to a scalar or a string is an attribute, which
    /// applies nothing.
    fn applies_callable(&self, value: &Expr) -> bool {
        super::applies_callable(value, self)
            || names_read(value).iter().any(|name| {
                (self.binding_scope(name) == Some(0)
                    && self.module_constant_value(name).is_some_and(|expression| {
                        !expression.as_constant().is_some_and(is_scalar_attribute)
                    }))
                    || self.display_named(name).is_some()
            })
    }

    /// `application`, the function lifted for the module constant `name`'s
    /// initializer `value`, renamed by the constant: a body's facts carried
    /// from an earlier pass name it, and MIR lifts it from the toplevel
    /// under that name. A function-local binding keeps its declaration's
    /// name. The application keeps its initializer's type: a display
    /// constant is its literal constructor's `Array`, or the collection its
    /// annotation names, as the pin's alias is that value, and a subscript,
    /// `len`, or a loop header reads it through that type's methods.
    fn module_lifted_application(
        &self,
        name: &str,
        value: &Expr,
        application: ParamExpr,
    ) -> ParamExpr {
        if !self.function_bases.is_empty() {
            return application;
        }
        let mojito_types::param_expr::ParamKind::Apply { args, .. } = application.kind() else {
            return application;
        };
        let renamed = self.param_context.apply(
            &mojito_symbol::symbol::lifted_constant_name(name),
            args,
            application.meta().clone(),
        );
        self.lifted_expressions
            .borrow_mut()
            .insert(value.source_span(), renamed.clone());
        renamed
    }

    /// What the value of a local `comptime` binding over a template body's
    /// binders denotes wherever the body reads it at compile time: its
    /// parameter expression, or the application of the function lifted for
    /// an `Int` or a `Bool` that compiles to none (`comptime e = h(n)`).
    /// A tuple display denotes its literal constructor's application, as
    /// upstream's alias is its value, so every spelling of an element read
    /// is one expression. `None` for a constant, a value that denotes
    /// nothing, or a list display, which is bound by the function lifted
    /// for it at its annotation ([`Self::requested_binding`]).
    fn comptime_value_expression(&self, value: &Expr) -> Option<ParamExpr> {
        if matches!(value.kind, ExprKind::ListLit(_)) {
            return None;
        }
        let _lifting = self.lifting_position();
        let expression = self
            .compile_dependent_ct_expr(value)
            .ok()
            .or_else(|| self.lifted_application(value))
            .filter(|expression| expression.as_constant().is_none())?;
        self.record_compiled_expression(value, &expression);
        Some(expression)
    }

    /// The value a local `comptime` binding of `value` holds, given the
    /// `expression` it denotes: a struct value keeps its fields, its
    /// identity, but is spelled by the binding's lifted application, as
    /// upstream's alias reference stands for the folded value. A binder is
    /// then never solved through the construction the alias hides
    /// (`comptime L = SIMDLength(n)` does not solve `w` of `SIMDLength(w)`).
    /// Any other expression is held as it is.
    fn alias_value(&self, value: &Expr, expression: ParamExpr) -> ParamExpr {
        let mojito_types::param_expr::ParamKind::StructValue { fields, .. } = expression.kind()
        else {
            return expression;
        };
        let Some(alias) = expression
            .meta()
            .as_value()
            .and_then(|ty| self.named_application(value, &names_read(value), ty.clone()))
        else {
            return expression;
        };
        self.lifted_expressions
            .borrow_mut()
            .insert(value.source_span(), alias.clone());
        self.param_context.struct_value(fields, &alias)
    }

    /// The constant value a closed local `comptime` binding builds to
    /// (`"Lo"`, `2.5`, `n > 2` over a closed `n`). `None` for a type, and
    /// for an expression the builder does not fold.
    fn closed_constant_expression(&self, value: &Expr) -> Option<ParamExpr> {
        self.compile_dependent_ct_expr(value)
            .ok()
            .filter(|expression| {
                expression.as_constant().is_some() && expression.meta().as_value().is_some()
            })
    }

    /// Type the display a local `comptime` binding of a template body holds
    /// (`comptime L = [n, n + 1]`): a collection display of scalar elements,
    /// or a list display of closed aggregates (`[(1, n), (n, 2)]`),
    /// which the elaborator evaluates per instance. Gives the element its
    /// sequence lists, the display's own type, and its checked construction;
    /// `None` for any other binding, which the ordinary path types. A brace
    /// annotated with any type but a set or dictionary is that type's
    /// initializer list (`comptime t: Tuple[Int, Int] = {1, 2}`), and a list
    /// display annotated with a type that takes it but `List` or `Array` is
    /// that type's literal construction (`comptime v: SIMD[DType.int32, 2]
    /// = [1, 2]`), so the ordinary path types both too.
    fn evaluated_display_binding(
        &self,
        value: &Expr,
        annotation: Option<&Expr>,
    ) -> Option<(Ty, Ty, mojito_checked::checked::SemanticAdjustment)> {
        let annotated = || {
            annotation.and_then(|annotation| {
                self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)
                    .ok()
            })
        };
        let constructs = match value.kind {
            ExprKind::BraceLit(_) => {
                annotation.is_some()
                    && annotated().is_none_or(|ty| {
                        mojito_types::types::set_element(&ty).is_none()
                            && mojito_types::types::dict_elements(&ty).is_none()
                    })
            }
            ExprKind::ListLit(_) => annotated().is_some_and(|ty| self.list_literal_constructs(&ty)),
            _ => false,
        };
        if constructs {
            return None;
        }
        let element = self.display_listed_element(value)?;
        if !self.evaluated_display(value, &element) {
            return None;
        }
        let ty = self.infer(value).ok()?;
        let construction = self.fact(&value.source_span(), |facts| facts.adjustment.as_deref())?;
        Some((element, ty, construction))
    }

    /// Record the display the declared local `comptime` binding `name` holds
    /// for MIR to lift (`SemanticAdjustment::ComptimeDisplay`). It is a
    /// compile-time value with no runtime form: a type or a parameter
    /// argument reads an element or the length as a parameter expression
    /// over its sequence, any other compile-time expression (a `comptime
    /// for`'s `L.__iter__()` among them) reads it in a function the
    /// elaborator runs, and
    /// `materialize[L]()` builds it where it is written.
    ///
    /// The sequence is the application of the function MIR lifts for the
    /// display, named here by the binding, to every binder in scope: the pin
    /// keeps a read of the binding symbolic the same way, so `L[0]` is not
    /// the element the display spells.
    fn record_display_binding(
        &self,
        name: &str,
        value: &Expr,
        element: &Ty,
        ty: Ty,
        construction: mojito_checked::checked::SemanticAdjustment,
    ) -> Result<BoundDisplay, TypeError> {
        let owner = self.lookup_owner(name).ok_or_else(|| {
            TypeError::InvariantViolation(format!("comptime binding '{name}' has no owner"))
        })?;
        let sequence = self.display_sequence(owner, element);
        self.record_at(value.source_span()).adjustment = Some(Box::new(
            mojito_checked::checked::SemanticAdjustment::ComptimeDisplay {
                construction: Box::new(construction),
                sequence: sequence.clone(),
            },
        ));
        Ok(BoundDisplay {
            ty,
            sequence,
            positional: matches!(value.kind, ExprKind::ListLit(_)),
        })
    }

    /// The sequence the display binding `identity` denotes, a list of
    /// `element`s: the application of a function its declaration lifts to
    /// every binder in scope, the one the binding was first given.
    fn display_sequence(&self, identity: mojito_types::origin::OwnerId, element: &Ty) -> ParamExpr {
        use mojito_types::param_expr::MetaTy;
        let owner = self.lifted_function_owner();
        let key = (owner, identity);
        if let Some(sequence) = self.lifted_displays.borrow().get(&key) {
            return sequence.clone();
        }
        let sequence = self.param_context.apply(
            &self.lifted_function_name(&key.0),
            &self.binders_in_scope(),
            MetaTy::ParamList(Box::new(MetaTy::value(element.clone()))),
        );
        self.lifted_displays
            .borrow_mut()
            .insert(key, sequence.clone());
        sequence
    }

    /// The display binding a local `comptime` alias's `value` names
    /// (`comptime A = L`), which the alias denotes whole, with its name.
    fn aliased_display<'v>(&self, value: &'v Expr) -> Option<(&'v str, BoundDisplay)> {
        let ExprKind::Identifier(target) = &value.kind else {
            return None;
        };
        Some((target, self.display_named(target)?.clone()))
    }

    /// Every binder in scope as the reference a parameter expression names
    /// it by, outermost declaration first: the enclosing struct's
    /// parameters, then each open declaration's type parameters, value
    /// packs' list binders, and non-callable value parameters, a `comptime
    /// for` index among them, but no origin and no `mut=` binder of one.
    fn binders_in_scope(&self) -> Vec<ParamExpr> {
        use mojito_types::param_expr::MetaTy;
        // `Self`'s binders: its argument binders and each origin's `mut=`
        // binder, which `Self` holds too.
        let mutability_binders = self
            .self_struct_params()
            .into_iter()
            .flat_map(ParamDecl::mutability_binders);
        let mut binders: Vec<ParamExpr> = self
            .self_decls
            .iter()
            .chain(mutability_binders)
            .filter_map(|decl| match decl {
                ParamDecl::Type { variadic, .. } => Some(self.param_context.decl_ref(
                    decl.id().clone(),
                    decl.spelling(),
                    if *variadic {
                        MetaTy::type_list()
                    } else {
                        MetaTy::Type
                    },
                )),
                ParamDecl::Value {
                    ty,
                    callable_default: None,
                    ..
                } if !decl.binds_callables() => {
                    Some(super::annotations::value_parameter_expr(decl, ty))
                }
                ParamDecl::Value { .. } | ParamDecl::Origin { .. } => None,
            })
            .collect();
        let scopes = self.param_scopes.borrow();
        for (level, types) in scopes.types.iter().enumerate() {
            let packs = scopes.packs.get(level);
            let mut types: Vec<ParamExpr> = types
                .values()
                .filter_map(|ty| match ty.kind() {
                    TyKind::Param { binder, .. } => Some(
                        packs
                            .and_then(|packs| packs.get(binder.name.trim_start_matches('*')))
                            .cloned()
                            .unwrap_or_else(|| {
                                self.param_context.decl_ref(
                                    binder.id.clone(),
                                    &binder.name,
                                    MetaTy::Type,
                                )
                            }),
                    ),
                    _ => None,
                })
                .collect();
            types.sort();
            binders.extend(types);
            // A value pack's list binder (`vs.values`), which its visible
            // binder's `ParameterList[T, vs.values]` type names.
            let mut lists: Vec<ParamExpr> = packs
                .into_iter()
                .flat_map(HashMap::values)
                .filter(|list| *list.meta() != MetaTy::type_list())
                .cloned()
                .collect();
            lists.sort();
            binders.extend(lists);
            // A lifted function is applied to its declaration's value
            // binders, an origin's `mut=` binder among them, which the
            // instance binds; an origin binder has no value to pass.
            let mut values: Vec<ParamExpr> = scopes
                .values
                .get(level)
                .into_iter()
                .flat_map(HashMap::values)
                .filter(|value| value.as_decl_ref().is_some() && !denotes_origin(value))
                .cloned()
                .collect();
            values.sort();
            binders.extend(values);
        }
        let mut seen = HashSet::new();
        binders.retain(|binder| {
            binder
                .as_decl_ref()
                .is_some_and(|reference| seen.insert(reference.id.clone()))
        });
        binders
    }

    /// The local binding of an evaluated display `expr` names: the binding
    /// its name resolves to, when that one is a display's.
    pub(super) fn bound_display(&self, expr: &Expr) -> Option<&BoundDisplay> {
        let ExprKind::Identifier(name) = &expr.kind else {
            return None;
        };
        self.display_named(name)
    }

    /// The local binding of an evaluated display `name` resolves to.
    pub(super) fn display_named(&self, name: &str) -> Option<&BoundDisplay> {
        self.local_comptime_displays
            .get(self.binding_scope(name)?)?
            .get(name)
    }

    /// Reject a read of a local display binding outside every compile-time
    /// position: it would materialize the whole collection, which is not
    /// implicitly copyable, as the pin rejects it.
    pub(super) fn reject_display_crossing(&self, expr: &Expr) -> Result<(), TypeError> {
        if !self.crosses_to_runtime() {
            return Ok(());
        }
        // A field read of a compile-time value is a projection, as at the
        // pin: the value itself never crosses.
        if self.projected_object.borrow().as_ref() == Some(&expr.source_span()) {
            return Ok(());
        }
        if let Some(display) = self.bound_display(expr) {
            return Err(TypeError::ComptimeCrossing(
                materialized_collection_spelling(&display.ty),
            ));
        }
        // A collection a request builds (`comptime l = mk(n)`) is never
        // implicitly copyable: it has no runtime form to read.
        let ExprKind::Identifier(name) = &expr.kind else {
            return Ok(());
        };
        // A value parameter read whole (a receiver, a subscript's base, an
        // argument) materializes its implicit copy, as the pin does.
        if self.is_value_parameter(name)
            && let Some(ty) = self
                .lookup(name)
                .map(mojito_types::types::default_literal)
                .filter(|ty| {
                    !mojito_types::types::is_symbolic(ty) && !self.is_implicitly_copyable(ty)
                })
        {
            return Err(TypeError::ComptimeCrossing(
                materialized_collection_spelling(&ty),
            ));
        }
        // A collection constant the check lifted is read whole at its
        // declared type.
        let requested = self
            .local_comptime_parameters
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .or_else(|| self.installed_comptime_parameter(name))
            .and_then(|(_, expression)| match expression.meta() {
                mojito_types::param_expr::MetaTy::ParamList(_) => self.lookup(name).cloned(),
                meta => meta.as_value().cloned(),
            })
            .filter(|ty| {
                self.lookup(name) == Some(ty)
                    && (mojito_types::types::list_element(ty).is_some()
                        || mojito_types::types::set_element(ty).is_some()
                        || mojito_types::types::dict_elements(ty).is_some()
                        || !self.is_implicitly_copyable(ty))
            });
        match requested {
            Some(ty) => Err(TypeError::ComptimeCrossing(
                materialized_collection_spelling(&ty),
            )),
            None => Ok(()),
        }
    }

    /// Reject a run-time read the check compiled to a parameter value — a
    /// field folded off a compile-time value (`MO.g`) or a type's
    /// compile-time member (`S.k`, an enum case) — whose type is not
    /// `ImplicitlyCopyable`, as the pin rejects materializing it. The object of an enclosing
    /// field read (`MO.g` of `MO.g.s`) is a projection and never crosses;
    /// a method's receiver does.
    pub(super) fn reject_field_crossing(&self, expr: &Expr, ty: &Ty) -> Result<(), TypeError> {
        if !self.crosses_to_runtime()
            || self.projected_object.borrow().as_ref() == Some(&expr.source_span())
            || !self.is_parameter_value_read(expr)
        {
            return Ok(());
        }
        let resolved = mojito_types::types::default_literal(ty);
        if mojito_types::types::is_symbolic(&resolved) || self.is_implicitly_copyable(&resolved) {
            return Ok(());
        }
        Err(TypeError::ComptimeCrossing(
            materialized_collection_spelling(&resolved),
        ))
    }

    /// The type an expression denotes in a compile-time position, as the
    /// one builder reads it ([`Self::type_operand_expression`]); `None` for
    /// a value, or for an expression that denotes nothing at compile time.
    /// An unknown type argument (`List[Foo]`) is the diagnostic.
    pub(super) fn comptime_type_operand(&self, expr: &Expr) -> Result<Option<Ty>, TypeError> {
        match &expr.kind {
            // A reflection handle is a compile-time value, not a type, and a
            // predicate or value `comptime` alias or a trivial predicate
            // applies to a value.
            _ if let Some((name, _)) = self.parameter_application(expr)
                && (self
                    .comptime_aliases
                    .get(name)
                    .is_some_and(|alias| !matches!(alias.body, super::AliasBody::Type(_)))
                    || mojito_types::types::trivial_predicate_name(name).is_some()) =>
            {
                Ok(None)
            }
            _ if matches!(expr.bracket_application(), Some(("reflect", _))) => Ok(None),
            _ if let Some(reflected) = self.reflected_type_operand(expr).transpose() => {
                reflected.map(Some)
            }
            _ => match self.type_operand_expression(expr) {
                Ok(Some(ty)) => Ok(Some(ty)),
                // An element of a compile-time `TypeList` value past its
                // end is the read's own failure.
                Err(error)
                    if matches!(error, TypeError::UnknownType(_))
                        || expr.is_type_expression()
                        || self.parameter_application(expr).is_some()
                        || matches!(&expr.kind, ExprKind::Call { name, .. } if name == "type_of")
                        || matches!(&expr.kind, ExprKind::Index { object, .. }
                            if matches!(self.type_list_operand(object), Ok(Some(_)))) =>
                {
                    Err(error)
                }
                Ok(None) | Err(_) => Ok(None),
            },
        }
    }

    /// Type a pack element's default construction while the pack is still a
    /// parameter: `Self.Ts[i]()`, or a `def`'s own `Ts[i]()`, is the
    /// dependent element type, and the element must be `Defaultable` by the
    /// pack's bound or a `where` clause. `None` when `pack` (read through
    /// `Self` when `through_self`) names no unbound pack or the call is not a
    /// nullary construction at one index.
    pub(super) fn infer_pack_element_construction(
        &self,
        span: SourceSpan,
        pack: &str,
        through_self: bool,
        param_args: &[ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<Ty, TypeError>> {
        let [ParamArg::Value(index)] = param_args else {
            return None;
        };
        if !args.is_empty() || !kwargs.is_empty() {
            return None;
        }
        let starred = format!("*{pack}");
        let (pack_ty, spelled, reference) = if through_self {
            let declared = ParamDecl::type_pack_list(&self.self_decls, pack).is_some();
            let reference = self.pack_reference(pack).filter(|_| declared)?;
            let pack_ty = self
                .self_pack_type(&starred)
                .ok()
                .filter(|ty| matches!(ty.kind(), TyKind::Param { .. }))?;
            (pack_ty, format!("Self.{pack}"), reference)
        } else {
            let reference = self
                .type_pack_in_scope(pack)
                .filter(|_| self.lookup(pack).is_none() || self.is_value_parameter(pack))?;
            (self.lookup_tparam(&starred)?, pack.to_string(), reference)
        };
        Some(self.pack_element_type(&pack_ty, index).and_then(|element| {
            if self.default_constructs(&element) {
                // A symbolic element is the template's construction,
                // which the elaborator resolves per instance; a closed
                // one is an ordinary construction of its type.
                if mojito_types::types::is_symbolic(&element)
                    && let Some(pack) = reference.as_decl_ref()
                {
                    self.record_at(span).adjustment = Some(Box::new(
                        mojito_checked::checked::SemanticAdjustment::ConstructPackElement {
                            pack: pack.clone(),
                        },
                    ));
                    self.record_element_index(index);
                }
                Ok(element)
            } else {
                Err(self.not_default_constructible(&spelled, &element))
            }
        }))
    }

    /// Record the parameter expression a pack element construction's index
    /// denotes on the index (`i` of `Ts[i]()`, a local `comptime` binding,
    /// or the alias a `comptime for` over an iterator binds), the element
    /// the elaborator selects per instance.
    fn record_element_index(&self, index: &Expr) {
        let Ok(value) = self.compile_dependent_ct_expr(index) else {
            return;
        };
        let mut record = self.record_at(index.source_span());
        if record.adjustment.is_none() && value.as_constant().is_none() {
            record.adjustment = Some(Box::new(
                mojito_checked::checked::SemanticAdjustment::ParamValue {
                    value,
                    materialized: None,
                    literal_target: None,
                },
            ));
        }
    }

    /// `materialize[X]()` in the executable check: the crossing pass folds
    /// every operand it evaluates, so `X` is over a binder of a template
    /// body, and the call is the runtime value of that operand at its type.
    /// A whole field-name list (`materialize[names]()`) is the `Array` the
    /// elaborator constructs per instance. An operand reading a run-time
    /// value is the pin's rejection ([`Self::dynamic_parameter_error`]).
    pub(super) fn infer_template_materialize(
        &self,
        span: &SourceSpan,
        param_args: &[ParamArg],
    ) -> Result<Ty, TypeError> {
        let [ParamArg::Value(operand)] = param_args else {
            return Err(TypeError::Unsupported(
                "materialize[...]() takes one compile-time value".to_string(),
            ));
        };
        if let Some(ty) = self.materialized_reflection_list(span, operand)? {
            return Ok(ty);
        }
        if !self.reads_compile_time_alone(operand) {
            return Err(self.dynamic_parameter_error(operand));
        }
        self.record_crossing_operand(operand);
        let _position = self.comptime_position();
        self.infer(operand)
    }

    /// Record the parameter expression a crossing's compile-time operand
    /// compiles to (`list_get(L, 0)` for `comptime(L[0])`,
    /// [`Self::record_compiled_expression`]), which the elaborator
    /// evaluates; a display crossing whole is built where it crosses.
    /// Whether the operand compiled.
    fn record_crossing_operand(&self, operand: &Expr) -> bool {
        if self.bound_display(operand).is_some() {
            return false;
        }
        let compiled = {
            let _lifting = self.lifting_position();
            self.compile_dependent_ct_expr(operand).ok()
        };
        compiled
            .map(|expression| self.record_compiled_expression(operand, &expression))
            .is_some()
    }

    /// `comptime(e)` in the executable check: one the crossing pass left is
    /// over a binder of a template body, and the call is the runtime value
    /// of its compile-time operand, which reads compile-time bindings alone.
    /// A display binding does not cross whole this way.
    pub(super) fn infer_template_comptime(&self, operand: &Expr) -> Result<Ty, TypeError> {
        if !self.reads_compile_time_alone(operand) {
            return Err(TypeError::NotComptime(
                "a 'comptime(...)' operand that reads a runtime value".to_string(),
            ));
        }
        // An operand that applies a callable and compiles to no parameter
        // expression is the application MIR lifts, which the elaborator
        // below MIR evaluates.
        if !self.record_crossing_operand(operand)
            && self.applies_callable(operand)
            && self.lifted_application(operand).is_none()
        {
            self.requested_binding(operand, ConstantScope::Local)?;
        }
        let ty = {
            let _position = self.comptime_position();
            self.infer(operand)?
        };
        if let Some(display) = self.bound_display(operand) {
            return Err(TypeError::ComptimeCrossing(
                materialized_collection_spelling(&display.ty),
            ));
        }
        // The runtime value of a compile-time operand is its implicit copy,
        // as the pin materializes one: a collection or a struct that is
        // not `ImplicitlyCopyable` does not cross.
        let resolved = mojito_types::types::default_literal(&ty);
        if self.crosses_to_runtime()
            && !mojito_types::types::is_symbolic(&resolved)
            && !self.is_implicitly_copyable(&resolved)
        {
            return Err(TypeError::ComptimeCrossing(
                materialized_collection_spelling(&resolved),
            ));
        }
        Ok(ty)
    }

    /// The parameter-list reference of the variadic pack a spread names: a
    /// pack of an enclosing `def` or method first, then the enclosing
    /// struct's own.
    pub(super) fn pack_reference(&self, pack: &str) -> Option<ParamExpr> {
        let bare = pack.trim_start_matches('*');
        self.type_pack_in_scope(bare).or_else(|| {
            pack_scope(&self.self_decls)
                .remove(bare)
                .map(|reference| self.param_context.intern(&reference))
        })
    }

    /// Whether `list` is the parameter-list reference of a variadic pack in
    /// scope ([`Self::pack_reference`] of its spelling).
    pub(super) fn pack_in_scope(&self, list: &ParamExpr) -> bool {
        list.as_decl_ref().is_some_and(|reference| {
            self.pack_reference(&reference.name).is_some_and(|found| {
                found
                    .as_decl_ref()
                    .is_some_and(|found| found.id == reference.id)
            })
        })
    }

    /// The raw list type a type pack's `Ts.values` has, as upstream types
    /// it: a list of the pack's bound used as a type
    /// (`KGENParamList[AnyType]`), or of the trait-valued binder bounding it
    /// (`*Ts: Tr` lists `Tr`). `None` when `pack` names no type pack.
    pub(super) fn type_pack_list_ty(&self, pack: &ParamExpr) -> Option<Ty> {
        let trait_value = self.type_pack_trait(pack)?;
        let element = match (trait_value.as_value(), trait_value.as_residual()) {
            (_, Some(reference)) => mojito_types::types::DependentType::resolve(reference.clone()),
            (Some(CtValue::Trait(set)), _) => TyKind::Trait(self.canonical_trait_set(set)).into(),
            _ => return None,
        };
        Some(TyKind::ParamList(element).into())
    }

    /// The `Trait` argument of the `TypeList` a type pack is: the first
    /// argument of its visible binder's declared `TypeList[Tr, Ts.values]`,
    /// with a trait-valued binder of the enclosing struct read as the
    /// instance binds it. `None` when `pack` names no type pack.
    pub(super) fn type_pack_trait(&self, pack: &ParamExpr) -> Option<TyArg> {
        let declared = self.type_pack_declared(pack)?;
        let TyKind::Struct(_, arguments) = declared.kind() else {
            return None;
        };
        let trait_value = arguments.first().filter(|argument| argument.is_value())?;
        let Some(trait_expr) = trait_value.as_residual() else {
            return Some(trait_value.clone());
        };
        let Some(trait_binder) = trait_expr.as_decl_ref() else {
            return Some(trait_value.clone());
        };
        let in_scope = self
            .value_parameter_in_scope(&trait_binder.name)
            .and_then(|reference| {
                reference
                    .as_decl_ref()
                    .map(|found| found.id == trait_binder.id)
            })
            .unwrap_or(false);
        // The instance's binding of the binder: a residual, or a closed
        // value that binds; a placeholder binds no trait.
        match (!in_scope)
            .then(|| self.self_param_value(&trait_binder.name))
            .flatten()
        {
            None => Some(trait_value.clone()),
            Some(value)
                if value.as_residual().is_some()
                    || value.binding(&self.param_context).is_some() =>
            {
                Some(value)
            }
            Some(_) => None,
        }
    }

    /// The bundled `TypeList` a type pack is, as upstream's variadic type
    /// parameter is one: its visible binder's declared `TypeList[Tr,
    /// Ts.values]`, its `Trait` argument as [`Self::type_pack_trait`] reads
    /// it. `None` when `pack` names no type pack.
    pub(super) fn type_pack_type_list(&self, pack: &ParamExpr) -> Option<Ty> {
        let trait_value = self.type_pack_trait(pack)?;
        Some(
            TyKind::Struct(
                SymbolRef::from(LangItem::TypeList),
                vec![trait_value, TyArg::expr(pack.clone())],
            )
            .into(),
        )
    }

    /// Element `index` of a type pack that is still a parameter, as upstream
    /// reads `Ts[index]`: the bundled `TypeList`'s `__getitem_param__`
    /// applied at the index.
    pub(super) fn type_pack_element(
        &self,
        pack: &ParamExpr,
        index: &ParamExpr,
    ) -> Result<Ty, TypeError> {
        let type_list = self
            .type_pack_type_list(pack)
            .ok_or_else(|| TypeError::InvariantViolation(format!("'{pack}' is not a type pack")))?;
        let index = index
            .as_constant()
            .cloned()
            .map_or_else(|| TyArg::expr(index.clone()), TyArg::value);
        self.associated_type_from_base(&type_list, "__getitem_param__", &[index])
    }

    /// The type pack an expression names by itself while it is still a
    /// parameter: a bare `Ts` of an enclosing `def` or method, or the
    /// enclosing struct's `Self.Ts`. The counterpart of
    /// [`Self::value_pack_named`].
    pub(super) fn type_pack_named(&self, expr: &Expr) -> Option<ParamExpr> {
        match &expr.kind {
            // A signature binds no local: there the name is the binder alone.
            ExprKind::Identifier(name)
                if self.lookup(name).is_none() || self.is_value_parameter(name) =>
            {
                self.type_pack_in_scope(name)
            }
            ExprKind::Member { object, field }
                if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                    && ParamDecl::type_pack_list(&self.self_decls, field).is_some() =>
            {
                self.pack_reference(field)
            }
            _ => None,
        }
    }

    /// The list binder of the type pack a subscript's `object` reads an
    /// element of: the pack itself (`Ts`, `Self.Ts`) or its `TypeList`
    /// member spelled out (`Self.Ts.__getitem_param__`), which `Ts[i]` is
    /// sugar for upstream.
    pub(super) fn type_pack_subscripted(&self, object: &Expr) -> Option<ParamExpr> {
        match &object.kind {
            ExprKind::Member {
                object: list,
                field,
            } if field == "__getitem_param__" => self.type_pack_named(list),
            _ => self.type_pack_named(object),
        }
    }

    /// The list binder of the value pack an expression names while it is
    /// still a parameter: a `def`'s own `*values: Int`, whose local is its
    /// visible `ParameterList` binder and which no other local shadows, or
    /// the enclosing struct's `Self.values`.
    pub(super) fn value_pack_named(&self, expr: &Expr) -> Option<ParamExpr> {
        if let ExprKind::Member { object, field } = &expr.kind
            && matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
        {
            return self.self_value_pack(field);
        }
        let ExprKind::Identifier(name) = &expr.kind else {
            return None;
        };
        // A signature binds no local: there the name is the binder alone.
        if self.lookup(name).is_some() && !self.is_value_parameter(name) {
            return None;
        }
        self.value_pack_in_scope(name)
    }

    /// The raw parameter list a bare name denotes when it is no runtime
    /// binding and no pack: a `values: KGENParamList[T]` parameter, or a
    /// local `comptime raw = vs.values`.
    pub(super) fn raw_list_named(&self, name: &str) -> Option<ParamExpr> {
        if self.lookup(name).is_some() || self.value_pack_in_scope(name).is_some() {
            return None;
        }
        self.value_parameter_in_scope(name)
            .filter(|raw| matches!(raw.meta(), mojito_types::param_expr::MetaTy::ParamList(_)))
    }

    /// A call through an element of the value pack `name` (`fs[i]()` over
    /// `*fs: def() thin -> None`): upstream parses the brackets on a value
    /// as its subscript, so the call is the invocation of `fs[i]`, which
    /// reads the pack's `ParameterList` element. It is spelled as that
    /// invocation in the call's place. `None` for any other call.
    pub(super) fn infer_pack_element_call(
        &self,
        call: &Expr,
        name: &str,
        param_args: &[ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<Ty, TypeError>> {
        let [ParamArg::Value(index)] = param_args else {
            return None;
        };
        let pack = super::initializer_list::spelled_node(
            call,
            2,
            ExprKind::Identifier(name.to_string()),
            call.span,
        );
        self.value_pack_named(&pack)?;
        let element = super::initializer_list::spelled_node(
            call,
            1,
            ExprKind::Index {
                object: Box::new(pack),
                index: Box::new(index.clone()),
            },
            call.span,
        );
        let invocation = super::initializer_list::spelled_node(
            call,
            0,
            ExprKind::Invoke {
                callee: Box::new(element),
                param_args: Vec::new(),
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
            call.span,
        );
        Some(self.infer(&invocation).and_then(|ty| {
            self.record_spelled_construction(call, invocation, &ty)
                .map(|()| ty)
        }))
    }

    /// A run-time read of a `comptime` binding of a `TypeList` value
    /// (`comptime tl = Ts`, `comptime types = TypeList.of[...]()`): the
    /// binding's initializer spelled again in the read's place, under
    /// identities derived from the read's. The pin keeps one parameter
    /// attribute per declaration and materializes it at each read; for the
    /// zero-sized `TypeList`, building the construction again at each read
    /// is the same value. `None` when `name` binds no `TypeList` value.
    pub(super) fn infer_type_list_binding_read(
        &self,
        expression: &Expr,
        name: &str,
    ) -> Option<Result<Ty, TypeError>> {
        let bound = self.local_comptime_value(name)?;
        if !matches!(self.type_list_operand(bound), Ok(Some(_))) {
            return None;
        }
        let computed = match &bound.kind {
            ExprKind::MethodCall { .. } => true,
            ExprKind::Invoke { callee, .. } => {
                matches!(&callee.kind, ExprKind::Member { field, .. } if field == "_concat")
            }
            _ => false,
        };
        if computed {
            return Some(Err(TypeError::Unsupported(format!(
                "a computed TypeList read at run time ('{name}')"
            ))));
        }
        let mut spelled = bound.clone();
        mojito_ast::visit::walk_expr_mut(
            &mut mojito_ast::visit::DerivedIdentities {
                parent: expression.syntax_id,
                next: 1,
            },
            &mut spelled,
        );
        Some(self.infer(&spelled).and_then(|ty| {
            self.record_spelled_construction(expression, spelled, &ty)
                .map(|()| ty)
        }))
    }

    /// The raw parameter list a bracket argument names: any compile-time
    /// value that is one (`Self.values`, `vs.values`, a `raw:
    /// KGENParamList[T]` parameter).
    pub(super) fn raw_list_argument(&self, argument: &ParamArg) -> Option<ParamExpr> {
        match argument {
            ParamArg::Value(expr) => self.compile_dependent_ct_expr(expr).ok().filter(|raw| {
                raw.as_decl_ref().is_some()
                    && matches!(raw.meta(), mojito_types::param_expr::MetaTy::ParamList(_))
            }),
            ParamArg::Named { .. } => None,
        }
    }

    /// The element type and raw list of a `ParameterList` construction a
    /// bracket argument spreads (`*ParameterList[Self.values]()`), which
    /// binds a variadic value parameter to that list whole, as upstream's
    /// `_ParameterListIter[*ParameterList[...]()]` does. `None` for any other
    /// argument.
    pub(super) fn parameter_list_spread(
        &self,
        argument: &ParamArg,
    ) -> Option<Result<(Ty, TyArg), TypeError>> {
        let ParamArg::Value(Expr {
            kind: ExprKind::Spread(operand),
            ..
        }) = argument
        else {
            return None;
        };
        let ExprKind::Call {
            name,
            param_args,
            args,
            kwargs,
        } = &operand.kind
        else {
            return None;
        };
        if name != LangItem::ParameterList.linked() || !args.is_empty() || !kwargs.is_empty() {
            return None;
        }
        Some(
            self.applied_type(name, param_args)
                .and_then(|(ty, _)| match ty.kind() {
                    struct_ty if let Some((_, arguments)) = struct_ty.as_non_pointer_struct() => {
                        match arguments.as_slice() {
                            [TyArg::Ty(element), raw @ TyArg::Val(_), ..] => {
                                Ok((element.clone(), raw.clone()))
                            }
                            _ => Err(TypeError::InvariantViolation(format!(
                                "'{ty}' binds no raw parameter list"
                            ))),
                        }
                    }
                    _ => Err(TypeError::InvariantViolation(format!(
                        "'{ty}' is not a 'ParameterList'"
                    ))),
                }),
        )
    }

    /// The value pack a bracket argument spreads whole: `*vs` of a `def`'s
    /// or method's own value pack, or `*Self.vs` of the enclosing struct's.
    pub(super) fn value_pack_spread(&self, argument: &ParamArg) -> Option<ParamExpr> {
        let operand = argument.spread_operand()?;
        match (&operand.kind, operand.self_member()) {
            (_, Some(field)) => self.self_value_pack(field),
            // The struct's own pack arrives here too: pack qualification
            // folds `*Self.vs` onto the bare spread.
            (ExprKind::Identifier(name), None) => self
                .value_pack_named(operand)
                .or_else(|| self.self_value_pack(name)),
            _ => None,
        }
    }

    /// The enclosing struct's pack visible binder named `field` (`Self.vs`,
    /// `Self.Ts`): `vs: ParameterList[T, vs.values]` or `Ts: TypeList[Tr,
    /// Ts.values]`.
    pub(super) fn self_pack_visible(&self, field: &str) -> Option<&ParamDecl> {
        self.self_decls.iter().find(|decl| {
            decl.pack_list_ref().is_some() && decl.name().trim_start_matches('*') == field
        })
    }

    /// The visible binder a pack named whole as a call argument is
    /// (`len(Ts)`, `len(Self.values)`): its `TypeList[Tr, Ts.values]` or
    /// `ParameterList[T, vs.values]` value, as upstream passes the pack
    /// itself (`len[TypeList[Ts.values]](Ts)`). `None` for any other
    /// argument.
    pub(super) fn pack_visible_binder(&self, argument: &Expr) -> Option<ParamExpr> {
        match &argument.kind {
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") =>
            {
                let decl = self.self_pack_visible(field)?;
                let ParamDecl::Value { ty, .. } = decl else {
                    return None;
                };
                Some(
                    self.param_context
                        .intern(&super::annotations::value_parameter_expr(decl, ty)),
                )
            }
            ExprKind::Identifier(name)
                if self.type_pack_in_scope(name).is_some()
                    || self.value_pack_in_scope(name).is_some() =>
            {
                self.value_parameter_in_scope(name)
            }
            _ => None,
        }
    }

    /// The enclosing struct's own value pack `Self.<field>`, as the
    /// parameter-list reference its binder declares.
    pub(super) fn self_value_pack(&self, field: &str) -> Option<ParamExpr> {
        self.self_decls.iter().find_map(|decl| match decl {
            ParamDecl::Value {
                name,
                variadic: true,
                ..
            } if name.trim_start_matches('*') == field && !decl.is_type_pack() => Some(
                self.param_context
                    .intern(&super::annotations::pack_list_expr(&self.self_decls, decl)?),
            ),
            _ => None,
        })
    }

    /// Record a query of a pack that is still a parameter, read as a runtime
    /// value at `span`: the constant MIR carries and the elaborator folds.
    pub(super) fn record_pack_query_value(
        &self,
        span: SourceSpan,
        pack: &ParamExpr,
        query: mojito_types::param_expr::PackQuery,
    ) {
        if pack.as_decl_ref().is_some() {
            self.record_at(span).adjustment = Some(Box::new(
                mojito_checked::checked::SemanticAdjustment::ParamValue {
                    value: self.param_context.pack_query(pack, query),
                    materialized: None,
                    literal_target: None,
                },
            ));
        }
    }

    /// Record the `Bool` a `TypeList` proposition over a pack that is still
    /// a parameter (`Us.contains[T]()`) reads at runtime: the same value the
    /// proposition emits in a condition, which each instance folds.
    pub(super) fn record_pack_proposition_value(
        &self,
        span: SourceSpan,
        pack: &ParamExpr,
        proposition: &GenericConstraint,
    ) -> Result<(), TypeError> {
        if pack.as_decl_ref().is_some() {
            let value = self.pack_proposition_value(proposition)?;
            self.record_at(span).adjustment = Some(Box::new(
                mojito_checked::checked::SemanticAdjustment::ParamValue {
                    value,
                    materialized: None,
                    literal_target: None,
                },
            ));
        }
        Ok(())
    }

    /// The type of element `index` of a variadic pack that is still a
    /// parameter: [`Self::type_pack_element`] at an index that is a
    /// compile-time expression over the parameters and `comptime for`
    /// variables in scope.
    pub(super) fn pack_element_type(&self, pack: &Ty, index: &Expr) -> Result<Ty, TypeError> {
        let TyKind::Param { binder, .. } = pack.kind() else {
            return Err(TypeError::InvariantViolation(format!(
                "'{pack}' is not a variadic pack parameter"
            )));
        };
        let name = &binder.name;
        let list = self
            .pack_reference(name)
            .ok_or_else(|| TypeError::SymbolicBoundary(format!("pack '{name}' is not in scope")))?;
        let index = self
            .compile_dependent_ct_expr(index)
            .map_err(|_| TypeError::TypeMismatch {
                expected: "a compile-time Int index".to_string(),
                found: "a runtime value".to_string(),
                context: "variadic-pack index".to_string(),
            })?;
        self.type_pack_element(&list, &index)
    }

    /// Whether a spread's operand (`*args`, `*args^`) is a binding of a pack
    /// that is still a parameter.
    pub(super) fn spreads_unbound_pack(&self, spread: &Expr) -> bool {
        self.forwarded_pack_operand(spread).is_some()
    }

    /// Note a positional collector declared `var *args` once it is bound.
    pub(super) fn record_owned_pack(
        &mut self,
        name: &str,
        kind: mojito_ast::ast::ParamKind,
        convention: Option<ArgConvention>,
    ) {
        if kind == mojito_ast::ast::ParamKind::Variadic
            && matches!(convention, Some(ArgConvention::Var))
            && let Some(owner) = self.lookup_owner(name)
        {
            self.owned_packs.insert(owner);
        }
    }

    /// Note a function's positional collector as it is declared (`None` when
    /// it has no collector): its parameter name and whether it is `var`.
    /// Overloads of one name that disagree leave the name unrecorded.
    pub(super) fn record_positional_collector(
        &mut self,
        name: &str,
        collector: Option<(&str, bool)>,
    ) {
        let Some((parameter, owned)) = collector else {
            return;
        };
        record_agreed(&mut self.owned_collectors, name, owned);
        record_agreed(&mut self.collector_names, name, parameter.to_string());
    }

    /// A callee with no pack collector cannot take a forwarded pack: the
    /// binding's own diagnostics say why (no collector, or a homogeneous
    /// one).
    pub(super) fn reject_forwarded_pack(
        &self,
        callee: &str,
        args: &[Expr],
        collector: Option<&Ty>,
    ) -> Result<(), TypeError> {
        if let Some((position, forwarded)) =
            self.forwarded_pack_argument(callee, args, collector.is_some())?
            && let Some(collector) = collector
        {
            self.bind_forwarded_pack(callee, &args[position], &forwarded, collector, None)?;
        }
        Ok(())
    }

    /// The pack a call argument forwards whole (`*args`, `*args^`) when that
    /// pack is still a parameter, or `None` for any other argument.
    pub(super) fn forwarded_pack(&self, argument: &Expr) -> Option<ForwardedPack> {
        match &argument.kind {
            ExprKind::Spread(spread) => self.forwarded_pack_operand(spread),
            _ => None,
        }
    }

    /// [`Self::forwarded_pack`] for the spread's operand (`args`, `args^`).
    fn forwarded_pack_operand(&self, spread: &Expr) -> Option<ForwardedPack> {
        let (source, transferred) = match &spread.kind {
            ExprKind::Transfer(inner) => (&**inner, true),
            _ => (spread, false),
        };
        let ExprKind::Identifier(binding) = &source.kind else {
            return None;
        };
        let binding_ty = self.lookup(binding)?;
        let element = mojito_types::types::collector_pack_spread(binding_ty)?;
        let TyKind::Param { binder, .. } = element.kind() else {
            return None;
        };
        // The binder in scope carries the declared bounds; a pack reached
        // through a capture keeps the bounds its binding type has.
        let pack = self
            .lookup_tparam(&binder.name)
            .unwrap_or_else(|| element.clone());
        Some(ForwardedPack {
            binding: binding.clone(),
            pack,
            transferred,
            owned: self
                .lookup_owner(binding)
                .is_some_and(|owner| self.owned_packs.contains(&owner)),
        })
    }

    /// The pack a call forwards among its positional arguments, with its
    /// place in the argument list checked: one spread, last, and only where
    /// the callee has a positional collector. `None` when no argument
    /// forwards a pack that is still a parameter.
    pub(super) fn forwarded_pack_argument(
        &self,
        callee: &str,
        args: &[Expr],
        has_collector: bool,
    ) -> Result<Option<(usize, ForwardedPack)>, TypeError> {
        let spreads: Vec<usize> = args
            .iter()
            .enumerate()
            .filter(|(_, argument)| self.forwarded_pack(argument).is_some())
            .map(|(position, _)| position)
            .collect();
        let Some(position) = mojito_ast::call::spread_position(&spreads, args.len())
            .map_err(|error| error.into_type_error(callee))?
        else {
            return Ok(None);
        };
        if !has_collector {
            return Err(mojito_ast::call::MatchError::SpreadOutsideVariadic.into_type_error(callee));
        }
        let forwarded = self
            .forwarded_pack(&args[position])
            .expect("selected among the forwarded arguments");
        Ok(Some((position, forwarded)))
    }

    /// Bind a forwarded pack to a callee's positional collector: the
    /// collector is itself a pack (`*args: *Us`), its ownership agrees with
    /// the caller's (`var` needs the `^`, a read pack cannot be transferred,
    /// and a collector known to be `var` or read — `collector_owned` — takes
    /// the same kind of pack), and every bound it declares holds of the
    /// caller's pack. The whole pack is the collector's one actual, and
    /// `argument` (the spread) is typed as it so a later reading of the
    /// call's arguments finds the binding rather than the bare spread.
    pub(super) fn bind_forwarded_pack(
        &self,
        callee: &str,
        argument: &Expr,
        forwarded: &ForwardedPack,
        collector: &Ty,
        collector_owned: Option<bool>,
    ) -> Result<Ty, TypeError> {
        let TyKind::Param {
            bounds: expected, ..
        } = collector.kind()
        else {
            return Err(TypeError::TypeMismatch {
                expected: format!("{}[{collector}]", LangItem::VariadicList.name()),
                found: format!("a variadic pack ('{}')", forwarded.binding),
                context: format!("argument to '{callee}'"),
            });
        };
        if !forwarded.owned && forwarded.transferred {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: format!(
                    "cannot transfer out of the read pack '{}'",
                    forwarded.binding
                ),
            });
        }
        if collector_owned.is_some_and(|owned| owned != forwarded.owned) {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: "cannot unpack a variadic pack into a call that requires a different \
                         ownership"
                    .to_string(),
            });
        }
        if forwarded.owned && !forwarded.transferred {
            return Err(TypeError::ImplicitCopy {
                ty: format!("{}[{}]", LangItem::VariadicPack.name(), forwarded.pack),
                context: format!("argument to '{callee}'"),
                transferable: true,
                copyable: false,
            });
        }
        // The collector is the forwarded pack itself retyped by a struct's
        // pack (`*b: *Self.Ts` on `V[*Ts]`): pack types are invariant in
        // their bounds.
        let retyped = matches!((collector.kind(), forwarded.pack.kind()),
            (TyKind::Param { binder, bounds, .. }, TyKind::Param { binder: own, bounds: own_bounds, .. })
                if binder.id == own.id && !same_bounds(bounds, own_bounds));
        if retyped
            || expected
                .iter()
                .any(|bound| !self.conforms_to(&forwarded.pack, bound))
        {
            let declared = match forwarded.pack.kind() {
                TyKind::Param { bounds, .. } if !bounds.is_empty() => bounds.join(" & "),
                _ => "AnyType".to_string(),
            };
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: format!(
                    "cannot unpack a pack of type '{declared}' into a call that expects a pack of \
                     type '{}'",
                    expected.join(" & ")
                ),
            });
        }
        self.record_at(argument.source_span()).ty = Some(forwarded.pack.clone());
        Ok(forwarded.pack.clone())
    }

    /// The compiler-private storage aggregate constructed from a whole pack
    /// that is still a parameter (`__RuntimeTuple(*args^)`, in `Tuple`'s own
    /// `__init__`): storage over that pack. A declared struct's construction
    /// from a forwarded pack selects its `__init__` (`infer_construction`).
    /// `None` for every other call.
    pub(super) fn infer_unbound_pack_construction(
        &self,
        name: &str,
        param_args: &[ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<Ty, TypeError>> {
        let [
            Expr {
                kind: ExprKind::Spread(spread),
                ..
            },
        ] = args
        else {
            return None;
        };
        let source = match &spread.kind {
            ExprKind::Transfer(inner) => inner,
            _ => spread,
        };
        let ExprKind::Identifier(binding) = &source.kind else {
            return None;
        };
        let Some(TyKind::VariadicPack(element)) = self.lookup(binding).map(Ty::kind) else {
            return None;
        };
        let pack = mojito_types::types::pack_spread(std::slice::from_ref(element))?.clone();
        let boundary = || {
            TypeError::SymbolicBoundary(format!(
                "'{name}' called with a spread of the unbound pack '{binding}'"
            ))
        };
        let constructed = match name {
            "__RuntimeTuple" => Ty::new(TyKind::Tuple(vec![pack])),
            // Any other callee binds the forwarded pack to its own collector
            // (`forwarded_pack_argument`, `bind_forwarded_pack`), a struct
            // through its declared `__init__` (`infer_construction`).
            _ => return None,
        };
        if !kwargs.is_empty() {
            return Some(Err(boundary()));
        }
        if param_args.is_empty() {
            return Some(Ok(constructed));
        }
        Some(
            self.applied_type(name, param_args)
                .map(|(ty, _)| ty)
                .and_then(|declared| {
                    if declared == constructed {
                        Ok(constructed)
                    } else {
                        Err(TypeError::TypeMismatch {
                            expected: declared.to_string(),
                            found: constructed.to_string(),
                            context: format!("spread of '{binding}'"),
                        })
                    }
                }),
        )
    }

    /// Close the pack elements a callee's type names (`Self.Ts[index]`)
    /// under a use's arguments: a value argument binds its parameter, a
    /// concrete pack its list, and a pack forwarded as a spread the caller's
    /// own pack. A type with no pack element is returned as it is. `scopes`
    /// pair declaration lists with their arguments; a later scope's binder
    /// shadows an earlier one's of the same spelling, the key the dependent
    /// type's value environment reads.
    pub(super) fn close_pack_elements(&self, ty: Ty, scopes: &[(&[ParamDecl], &[TyArg])]) -> Ty {
        let names_element = |ty: &Ty| {
            matches!(ty.kind(), TyKind::Dependent(dependent) if dependent.pack_element().is_some())
                || mojito_types::types::list_spread(ty).is_some()
        };
        if !mojito_types::types::mentions(&ty, &names_element) {
            return ty;
        }
        let values: HashMap<String, TyArg> = scopes
            .iter()
            .flat_map(|(decls, arguments)| decls.iter().zip(arguments.iter()))
            .filter(|(decl, _)| !decl.is_type_pack())
            .filter_map(|(decl, argument)| {
                let name = decl.spelling().to_string();
                match argument {
                    TyArg::Val(_) => Some((name, argument.clone())),
                    TyArg::Ty(ty)
                        if let TyKind::Param { binder, .. } = ty.kind()
                            && binder.name.starts_with('*') =>
                    {
                        self.pack_reference(&binder.name)
                            .map(|reference| (name, TyArg::expr(reference)))
                    }
                    // A pack bound to a list computed from other packs.
                    TyArg::Ty(ty) if let Some(list) = mojito_types::types::list_spread(ty) => {
                        Some((name, TyArg::expr(list.clone())))
                    }
                    TyArg::Ty(_) | TyArg::Origin(_) => None,
                }
            })
            .collect();
        self.resolve_dependent_ty(&ty, &DependentValues::named(&self.param_context, &values))
            .unwrap_or(ty)
    }

    /// The bounded type parameter an element of an unbound variadic pack, of
    /// a bound's raw-list member (`TypeList[Trait=AnyType, T._types]()[0]`),
    /// a reflected field type of a symbolic subject, or a type generator's
    /// application that is still a parameter (`G[Int]`) behaves as: the
    /// pack's declared bounds, the trait the member's declared list holds,
    /// or the traits the generator type's result names (a field type has
    /// none), plus every trait a `where` clause guarantees
    /// of the pack's elements or a `comptime if conforms_to` arm proves of
    /// this element. The dependent type stays the element's identity; this
    /// is what its capabilities are read from.
    pub(super) fn opaque_element(&self, ty: &Ty) -> Option<Ty> {
        let TyKind::Dependent(dependent) = ty.kind() else {
            return None;
        };
        let reflected = |node: &ParamExpr| {
            matches!(
                node.kind(),
                mojito_types::param_expr::ParamKind::Reflect { .. }
            )
        };
        let list = dependent.pack_element().map(|(list, _)| list);
        let pack = list.and_then(ParamExpr::as_decl_ref);
        let member_traits = list
            .and_then(|list| self.member_list_traits(list))
            .or_else(|| generator_result_traits(dependent.expr()));
        if pack.is_none()
            && member_traits.is_none()
            && !reflected(dependent.expr())
            && !list.is_some_and(reflected)
        {
            return None;
        }
        let pack_name = pack.map(|reference| reference.name.to_string());
        let declared = pack_name.as_deref().and_then(|pack| {
            self.lookup_tparam(&format!("*{pack}")).or_else(|| {
                ParamDecl::type_pack_list(&self.self_decls, pack).and_then(type_parameter)
            })
        });
        let mut bounds = match declared.as_ref().map(Ty::kind) {
            Some(TyKind::Param { bounds, .. }) => bounds.clone(),
            _ => member_traits.unwrap_or_default(),
        };
        let spelled = dependent.expr().to_string();
        for known in self.assumptions.borrow().iter().flatten() {
            let guaranteed = match known.kind() {
                ParamKind::Conforms {
                    subject,
                    trait_name,
                } if subject == dependent.expr() => Some(trait_name.clone()),
                _ => super::traits::binder_fact(known)
                    .filter(|(id, _)| pack.is_some_and(|reference| &reference.id == id))
                    .map(|(_, trait_name)| trait_name),
            };
            if let Some(guaranteed) = guaranteed
                && !bounds.contains(&guaranteed)
            {
                bounds.push(guaranteed);
            }
        }
        // Two packs may share a spelling (`Tuple.Ts`, `Bag.Ts`); a view's name
        // is its element's alone, so the owner qualifies the later one.
        let mut views = self.pack_element_views.borrow_mut();
        let name = match (views.get(&spelled), pack) {
            (Some(viewed), Some(reference)) if viewed != ty => {
                format!("{}.{spelled}", reference.id.owner)
            }
            _ => spelled,
        };
        views.insert(name.clone(), ty.clone());
        Some(
            TyKind::Param {
                binder: pack_element_view_binder(&name),
                bounds,
                callable_bound: None,
                trait_param: None,
            }
            .into(),
        )
    }

    /// Reject a type-argument list that spreads a pack beside other
    /// arguments (`Tuple[Int, *Self.Ts]`), as the pinned Mojo does.
    pub(super) fn reject_mixed_spread(name: &str, arguments: &[Ty]) -> Result<(), TypeError> {
        let spreads = arguments
            .iter()
            .any(|ty| mojito_types::types::pack_spread(std::slice::from_ref(ty)).is_some());
        if spreads && arguments.len() > 1 {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "a variadic pack spread must be the only argument it binds".to_string(),
            });
        }
        Ok(())
    }

    /// Give a type computed over bounded views of pack elements its
    /// dependent elements back: a view is how an element's capabilities are
    /// read, never a type a program's values have.
    pub(super) fn restore_pack_elements(&self, ty: Ty) -> Ty {
        let views = self.pack_element_views.borrow();
        if views.is_empty() {
            return ty;
        }
        let elements: TySubst = views
            .iter()
            .map(|(name, element)| (pack_element_view_binder(name).id, element.clone()))
            .collect();
        substitute(&ty, &elements)
    }

    /// Whether a nominal type has no checkable declaration here: unregistered
    /// (a discovery-round abstract scalar range). Its iteration and subscript
    /// contracts come from the family, not from method lookup.
    pub(super) fn is_abstract_struct(&self, name: &str) -> bool {
        !self.structs.contains_key(name)
    }

    /// The declared type of the visible binder (`Ts: TypeList[Tr,
    /// Ts.values]`) of the type pack whose list binder `pack` references:
    /// an open declaration's, innermost first, else the enclosing struct's.
    fn type_pack_declared(&self, pack: &ParamExpr) -> Option<Ty> {
        let list = pack.as_decl_ref()?;
        if *pack.meta() != mojito_types::param_expr::MetaTy::type_list() {
            return None;
        }
        let names_list = |ty: &Ty| {
            matches!(ty.kind(), TyKind::Struct(name, arguments)
                if name == LangItem::TypeList.linked()
                    && matches!(arguments.as_slice(), [_, named]
                        if named
                            .as_residual()
                            .and_then(ParamExpr::as_decl_ref)
                            .is_some_and(|named| named.id == list.id)))
        };
        self.param_scopes
            .borrow()
            .values
            .iter()
            .take(self.param_depth())
            .rev()
            .flat_map(HashMap::values)
            .filter(|visible| visible.as_decl_ref().is_some())
            .filter_map(|visible| visible.meta().as_value())
            .find(|ty| names_list(ty))
            .cloned()
            .or_else(|| {
                self.self_decls.iter().find_map(|decl| match decl {
                    ParamDecl::Value { ty, .. }
                        if decl
                            .pack_list_ref()
                            .is_some_and(|named| named.id == list.id) =>
                    {
                        Some(ty.clone())
                    }
                    _ => None,
                })
            })
    }

    /// Every `Param` operand of a compiled condition must name a parameter,
    /// binding, type, trait, or alias in scope: the constraint compiler
    /// reads any bare identifier as a parameter name.
    fn comptime_name_resolves(&self, name: &str) -> Result<(), TypeError> {
        let name = name.trim_start_matches('*');
        let known = self.lookup_tparam(name).is_some()
            || self.lookup(name).is_some()
            || self.comptimes.contains_key(name)
            || self.comptime_aliases.contains_key(name)
            || self.structs.contains_key(name)
            || self.traits.contains_key(name)
            || self.self_decls.iter().any(|decl| decl.name() == name)
            || self
                .enclosing_type_params
                .iter()
                .any(|parameter| parameter.name.trim_start_matches('*') == name);
        if known {
            Ok(())
        } else {
            Err(TypeError::UndefinedVariable(name.to_string()))
        }
    }

    /// Whether a condition reads a type-valued operand (`T == Int`,
    /// `Self.Ts[i] == T`) or a `TypeList` value (`tl.length == 2`,
    /// `tl.contains[Int]()`), so its diagnosis belongs to the constraint
    /// compiler rather than to value typing.
    fn condition_is_compile_time_shaped(&self, cond: &Expr) -> bool {
        let compile_time = |expr: &Expr| match &expr.kind {
            ExprKind::Member { object, .. } | ExprKind::MethodCall { object, .. } => {
                matches!(self.typelist_receiver(object), Ok(Some(_)))
            }
            ExprKind::Invoke { callee, .. } => {
                matches!(&callee.kind,
                ExprKind::Member { object, .. } | ExprKind::Index { object, .. }
                    if matches!(self.typelist_receiver(object), Ok(Some(_))))
                    || matches!(&callee.kind, ExprKind::Index { object, .. }
                    if matches!(&object.kind, ExprKind::Member { object, .. }
                        if matches!(self.typelist_receiver(object), Ok(Some(_)))))
            }
            _ => matches!(self.comptime_type_operand(expr), Ok(Some(_))),
        };
        match &cond.kind {
            ExprKind::Infix(_, left, right) => {
                self.condition_is_compile_time_shaped(left)
                    || self.condition_is_compile_time_shaped(right)
            }
            ExprKind::Compare { first, rest } => {
                compile_time(first) || rest.iter().any(|(_, operand)| compile_time(operand))
            }
            ExprKind::Prefix(_, inner) => self.condition_is_compile_time_shaped(inner),
            _ => compile_time(cond),
        }
    }

    /// The element a compile-time collection display lists: a dictionary
    /// display's keys, a set display's elements, a list display's elements
    /// (a fixed-size array of literals here) at their default type. `None`
    /// for any other value.
    fn display_listed_element(&self, value: &Expr) -> Option<Ty> {
        match self.infer(value).ok()?.kind() {
            dict if let Some((key, _)) = mojito_types::types::dict_elements(dict) => {
                Some(key.clone())
            }
            set if let Some(element) = mojito_types::types::set_element(set) => {
                Some(element.clone())
            }
            struct_ty
                if let Some((name, args)) = struct_ty.as_non_pointer_struct()
                    && (name == LangItem::List.linked() || name == LangItem::Array.linked())
                    && let Some(TyArg::Ty(element)) = args.first() =>
            {
                Some(default_literal(element))
            }
            _ => None,
        }
    }

    /// Substitute the defining expression of every function-local
    /// compile-time value binding named in `expr`.
    fn inline_local_comptime_values(&self, expr: &Expr) -> Expr {
        if self.local_comptime_values.iter().all(HashMap::is_empty)
            && !self.installs_any(interface::Table::ComptimeValues)
        {
            return expr.clone();
        }
        let lookup = |name: &str| self.local_comptime_value(name);
        substitute_identifiers(expr, &lookup)
    }

    /// The element traits of the raw list a bound's value member is declared
    /// as (`comptime _types: _MLIR.KGENParamListType[Copyable]` read as
    /// `T._types`); `None` when `list` reads no such member.
    fn member_list_traits(&self, list: &ParamExpr) -> Option<Vec<String>> {
        let mojito_types::param_expr::ParamKind::TypeMember {
            subject,
            name,
            args,
        } = list.kind()
        else {
            return None;
        };
        let mojito_types::param_expr::ParamKind::TypeShape(subject) = subject.kind() else {
            return None;
        };
        if !matches!(subject.kind(), TyKind::Param { .. }) {
            return None;
        }
        let bounds = self.refined_bound(subject)?;
        let declared = args
            .is_empty()
            .then(|| self.lookup_trait_assoc_value_ty(&bounds, name))
            .flatten()?;
        let TyKind::ParamList(element) = declared.kind() else {
            return None;
        };
        match element.kind() {
            TyKind::Trait(traits) => Some(traits.clone()),
            _ => None,
        }
    }
}

/// Whether `constraint` names no parameter: every operand, the list a pack
/// query asks of included, is a value or a concrete type.
fn constraint_is_closed(constraint: &GenericConstraint) -> bool {
    constraint
        .try_map(&|operand| {
            let closed = match operand {
                ConstraintOperand::Param(_)
                | ConstraintOperand::PackLength(_)
                | ConstraintOperand::Expr(_) => false,
                ConstraintOperand::Value(value) => value_is_closed(value),
                ConstraintOperand::Type(ty) => !mojito_types::types::is_symbolic(ty),
            };
            closed.then(|| operand.clone()).ok_or(())
        })
        .is_ok()
}

/// Whether a constant names no parameter: no residual expression, and no
/// symbolic type, an element of a type list included.
fn value_is_closed(value: &mojito_types::ct::CtValue) -> bool {
    use mojito_types::ct::CtValue;
    match value {
        CtValue::Expr(_) => false,
        CtValue::Type(ty) => !mojito_types::types::is_symbolic(ty),
        CtValue::Tuple(elements) => elements.iter().all(value_is_closed),
        _ => true,
    }
}

/// A struct's arguments as its declarations bind them: a variadic struct
/// applied element by element binds its lone pack to the whole list (see
/// [`positional_pack_binding`]); any other argument list binds position by
/// position as it is.
pub(super) fn positional_pack_arguments<'a>(
    decls: &[ParamDecl],
    arguments: &'a [TyArg],
) -> std::borrow::Cow<'a, [TyArg]> {
    // A type pack's visible binder is its zero-sized `TypeList`.
    let declared = |list: TyArg| {
        let mut declared = vec![list];
        if decls.len() == 2 {
            declared.push(TyArg::value(ParamDecl::type_list_value()));
        }
        std::borrow::Cow::Owned(declared)
    };
    match positional_pack_binding(decls, arguments) {
        Some((_, pack)) => declared(pack),
        None if ParamDecl::sole_type_pack(decls).is_some()
            && decls.len() == 2
            && (mojito_types::types::pack_spread_argument(arguments).is_some()
                || mojito_types::types::list_spread_argument(arguments).is_some()) =>
        {
            declared(arguments[0].clone())
        }
        None => std::borrow::Cow::Borrowed(arguments),
    }
}

/// The pack binding of a variadic struct applied element by element
/// (`Tuple[Int, String]`, whose arguments are its element types): the pack's
/// name and the list of those types. A pack bound whole — a list value, or a
/// spread of another pack — is its own argument already.
pub(super) fn positional_pack_binding(
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> Option<(String, TyArg)> {
    let list = ParamDecl::sole_type_pack(decls)?;
    if mojito_types::types::pack_spread_argument(arguments).is_some()
        || mojito_types::types::list_spread_argument(arguments).is_some()
    {
        return None;
    }
    arguments
        .iter()
        .map(|argument| match argument {
            TyArg::Ty(ty) => Some(ty.clone()),
            TyArg::Val(_) | TyArg::Origin(_) => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(|types| (list.spelling().to_string(), TyArg::type_list(types)))
}

/// The owner of a `comptime for`'s own binder, named by the loop's
/// iterable: each loop owns its binder.
pub(super) fn comptime_for_owner(iter: &Expr) -> String {
    let span = iter.source_span();
    format!(
        "{}{}:{}..{}",
        mojito_types::param_expr::COMPTIME_FOR_OWNER,
        super::overload_support::library_relative(span.source.as_deref().unwrap_or_default()),
        span.span.0,
        span.span.1
    )
}

/// The overload a compile-time call selects ([`Checker::called_application`]).
struct Selected<'a> {
    /// The name the call spells (`h`, `G.plus`).
    name: String,
    function: &'a ApplicableFunction,
    /// The struct instance a static method is called on (`G[1]` in
    /// `G[1].plus(n)`), or the type of a method's receiver.
    instance: Option<Ty>,
    /// The parameter expressions of its own compile-time arguments, then of
    /// a method's receiver, then of its runtime arguments.
    arguments: Vec<ParamExpr>,
    /// Its declared result under the parameters the call binds; `None` for
    /// one the call resolves where it stands.
    result: Option<Ty>,
    /// The conversion cost of its arguments at their slots
    /// ([`overload_support::conversion_count`]).
    conversions: usize,
    /// Whether the call raises.
    raises: bool,
    /// Whether the call check bound it ([`Checker::contract_selection`]),
    /// which accepted its `where` clauses.
    checked: bool,
}

/// A compile-time call as [`Checker::selection_at`] reads its spelling:
/// the name it applies, the instance a method is called on and its
/// receiver, and its arguments.
struct SpelledCall<'e> {
    name: String,
    instance: Option<Ty>,
    receiver: Option<ParamExpr>,
    param_args: &'e [ParamArg],
    args: &'e [Expr],
    kwargs: &'e [mojito_ast::ast::KwArg],
    /// The construction bracket of an initializer called by name
    /// (`S[2].__init__[3, 0]()`).
    explicit_initializer: Option<Vec<ParamArg>>,
}

/// An [`ApplicableFunction`]'s own compile-time parameters as its check
/// classifies them, and its result over them.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct AppliedSignature {
    decls: Vec<ParamDecl>,
    /// The result, unless it is `Self` or the instance an `__init__`
    /// constructs.
    result: Option<Ty>,
    /// A refined initializer's `out self` type
    /// ([`ApplicableFunction::refined_self`]).
    refined_self: Option<Ty>,
}

/// Whether a type holds an application of one of `symbols`
/// ([`ApplicableFunction::applies_any_of`]).
struct ApplicationSearch<'a> {
    symbols: &'a HashSet<String>,
    found: bool,
}

impl mojito_types::types::TyRewrite for ApplicationSearch<'_> {
    fn expr(
        &mut self,
        expr: &ParamExpr,
    ) -> Result<ParamExpr, mojito_types::param_expr::ParamError> {
        let mut nested = Vec::new();
        expr.visit(&mut |node| {
            self.found |= matches!(node.kind(), ParamKind::Apply { function, .. } if self.symbols.contains(function.as_str()));
            nested.extend(node.embedded_types().into_iter().cloned());
        });
        for ty in &nested {
            mojito_types::types::rewrite_ty(ty, self)?;
        }
        Ok(expr.clone())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ApplicableParameter {
    name: String,
    ty: SlotType,
    default: Option<Expr>,
    /// Whether it is a `ref` parameter, whose argument the application
    /// passes stored in compile-time memory, as the pin's does
    /// (`apply(bc, store_to_mem(s))`).
    by_reference: bool,
    /// Its declared convention, which its overload symbol spells when it
    /// is owned.
    convention: Option<ArgConvention>,
}

/// An [`ApplicableFunction`]'s positional collector (`*xs: Int`, `*xs:
/// *Ts`), which takes the run of positional arguments past the parameters
/// before it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ApplicableCollector {
    /// Its position among the runtime parameters.
    index: usize,
    name: String,
    /// The type of each argument it takes: one type, or a type pack
    /// (`*Ts`), which takes each argument at its own element.
    element: SlotType,
}

/// What an [`ApplicableFunction`]'s `self` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum SelfSlot {
    /// It has none: a module `def` or a static method.
    None,
    /// An `__init__`'s `out self`, the synthesized fieldwise one's
    /// included: its result, the instance a call constructs.
    Constructed,
    /// A method's `self`, which a call binds to its receiver, after its
    /// own compile-time parameters and before its runtime ones, as its MIR
    /// declaration orders them.
    Receiver {
        /// Whether it is a `ref self`, whose receiver the application
        /// passes stored in compile-time memory, as the pin's `a.method()`
        /// does (`apply(bc, store_to_mem(a))`).
        by_reference: bool,
    },
}

/// How an [`ApplicableFunction`] returns its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ResultConvention {
    /// By value.
    Value,
    /// By reference (`-> ref[...] Self.T`): a call is the application at
    /// the reference, read where a value stands (`load_from_mem`), as the
    /// pin applies `l[0]`.
    Reference,
}

/// The type of an [`ApplicableParameter`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
enum SlotType {
    /// An `index`, an `i1`, an `IntLiteral`, or a `StringLiteral`,
    /// a `String` parameter's included.
    Scalar(Ty),
    /// `Self`, the struct a call's instance or receiver resolves.
    Owner,
    /// Any other named type — a `DType`, a struct, a SIMD vector, its
    /// struct's own parameters, or one of the callable's own type
    /// parameters — as its signature classifies it
    /// ([`Checker::classify_applicable_signatures`]); `None` until it does,
    /// and one that resolves to no [`parameter_value_type`] takes no call.
    /// A trait default's wrapper spells none: its slot is its registered
    /// signature's type ([`Checker::list_default_wrapper`]).
    Declared(Option<Expr>, Option<Ty>),
}

impl SlotType {
    /// The type, `Self` resolved to `owner`.
    const fn resolved<'a>(&'a self, owner: Option<&'a Ty>) -> Option<&'a Ty> {
        match self {
            Self::Scalar(ty) => Some(ty),
            Self::Owner => owner,
            Self::Declared(_, ty) => ty.as_ref(),
        }
    }
}

/// Whether `ty` is a value a [`SlotType::Declared`] parameter takes, the
/// types a parameter expression holds: a scalar, a numeric literal, a
/// `StringLiteral`, a `DType`, a struct, a SIMD vector, or a thin function,
/// whose value is its symbol (`#kgen.func.symbol`). A reference, a pointer,
/// or an origin is no such value.
fn parameter_value_type(ty: &Ty) -> bool {
    ty.is_simd()
        || !ty.is_pointer()
            && matches!(
                ty.kind(),
                TyKind::None
                    | TyKind::Index
                    | TyKind::I1
                    | TyKind::Ui8
                    | TyKind::KgenDtype
                    | TyKind::KgenSimd { .. }
                    | TyKind::Struct(..)
                    | TyKind::Func(_)
            )
}

/// The signature of a `def` or a static method, as its declaration spells
/// it.
struct ApplicableShape<'a> {
    decorators: &'a [mojito_ast::ast::Decorator],
    type_params: &'a [mojito_ast::ast::TypeParam],
    params: &'a [mojito_ast::ast::FnParam],
    positional_only: Option<usize>,
    keyword_only: Option<usize>,
    raises: bool,
    /// The `->` result's annotation, the `None` expression when `->` is
    /// omitted: a `ref` result's referent when `reference` is set.
    ret: Expr,
    /// Whether the result is a `ref` result ([`ResultConvention::Reference`]).
    reference: bool,
    where_clauses: &'a [Expr],
    gate: Option<&'a String>,
}

impl ApplicableShape<'_> {
    /// The callable whose binders `owner` owns, named `symbol` unless its
    /// name is overloaded, when a compile-time call can apply it, whose
    /// `self` is `self_slot`.
    fn applicable(
        &self,
        owner: String,
        symbol: Option<String>,
        site: mojito_checked::checked::GenericSite,
        on_instance: bool,
        self_slot: SelfSlot,
    ) -> Option<ApplicableFunction> {
        let binders: Vec<String> = self
            .type_params
            .iter()
            .map(|binder| binder.name.clone())
            .collect();
        let slot = |annotation: &Expr| match annotation {
            _ if annotation.is_self_annotation() => Some(SlotType::Owner),
            _ if is_mlir_index_source(annotation) => Some(SlotType::Scalar(Ty::index())),
            _ if is_mlir_source(annotation, "i1") => Some(SlotType::Scalar(Ty::i1())),
            _ if is_mlir_source(annotation, "!kgen.dtype") => {
                Some(SlotType::Scalar(Ty::kgen_dtype()))
            }
            _ if declares_slot_type(annotation) => {
                Some(SlotType::Declared(Some(annotation.clone()), None))
            }
            _ => None,
        };
        let by_value = |param: &mojito_ast::ast::FnParam| {
            matches!(
                param.convention,
                None | Some(ArgConvention::Imm | ArgConvention::Var)
            )
        };
        // A `ref` parameter takes its argument stored in compile-time memory
        // ([`ApplicableParameter::by_reference`]); a `mut`, `out`, or
        // `deinit` one takes no compile-time value.
        let applicable_convention = |param: &mojito_ast::ast::FnParam| {
            by_value(param) || param.convention == Some(ArgConvention::Ref)
        };
        let variadic = self
            .params
            .iter()
            .position(|param| param.kind == mojito_ast::ast::ParamKind::Variadic);
        let collector = match variadic {
            Some(position) => {
                let param = &self.params[position];
                Some(ApplicableCollector {
                    index: mojito_ast::call::regular_marker_index(self.params, Some(position))?,
                    name: param.name.clone(),
                    element: slot(&param.ty).filter(|_| by_value(param))?,
                })
            }
            None => None,
        };
        // A keyword collector is no compile-time value, as the pin rejects
        // `**kwargs` in a type. A named result takes no argument: its type
        // is the application's result, as a `->` result's is.
        let params = self
            .params
            .iter()
            .filter(|param| {
                param.kind != mojito_ast::ast::ParamKind::Variadic
                    && !mojito_ast::ast::DeclaredParam::is_named_result(*param)
            })
            .map(|param| {
                let passed = param.kind == mojito_ast::ast::ParamKind::Regular
                    && applicable_convention(param);
                Some(ApplicableParameter {
                    name: param.name.clone(),
                    ty: slot(&param.ty).filter(|_| passed)?,
                    default: param.default.clone(),
                    by_reference: param.convention == Some(ArgConvention::Ref),
                    convention: param.convention,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let ret = match mojito_ast::ast::named_result(self.params) {
            Some(result) => &result.ty,
            None => &self.ret,
        };
        Some(ApplicableFunction {
            owner,
            site: Some(site),
            symbol,
            enclosing: Vec::new(),
            on_instance,
            self_slot,
            binders,
            signature: None,
            params,
            collector,
            positional_only: mojito_ast::call::regular_marker_index(
                self.params,
                self.positional_only,
            ),
            keyword_only: mojito_ast::call::effective_keyword_only_index(
                self.params,
                self.keyword_only,
                variadic,
            ),
            result: match &ret.kind {
                // A reference result is its referent's application, which
                // the call reads ([`ResultConvention::Reference`]).
                _ if self.reference && names_result_type(ret) => ret.clone(),
                _ if self.reference => return None,
                // A `comptime` member type of `Self` (`SIMD.eq`'s
                // `Self._Mask`), or a parametric one applied
                // (`SIMD.reduce_max`'s `Self._T[size_out]`), resolved in its
                // struct's member scope as the signature classifies. A
                // builtin's bare member is registered before its body folds
                // ([`Checker::register_signature_type_members`]); no other
                // callable's member is needed sooner.
                ExprKind::None => ret.clone(),
                _ if names_result_type(ret) => ret.clone(),
                _ if is_mlir_index_source(ret)
                    || is_mlir_source(ret, "!kgen.deferred")
                    || is_mlir_source(ret, "!kgen.string")
                    || is_mlir_source(ret, "!kgen.target") =>
                {
                    ret.clone()
                }
                _ => return None,
            },
            returns: if self.reference {
                ResultConvention::Reference
            } else {
                ResultConvention::Value
            },
            raises: self.raises,
            refined_self: None,
            implicit: self
                .decorators
                .iter()
                .any(|decorator| decorator.path.len() == 1 && decorator.path[0] == "implicit"),
            inline: mojito_checked::declaration::InlineLevel::of(self.decorators)
                .unwrap_or_default(),
            folded_body: None,
            assertions: BuiltinAssertions::None,
            where_clauses: self.where_clauses.to_vec(),
            gate: self.gate.cloned(),
            constraints: (self.where_clauses.is_empty() && self.gate.is_none()).then(Vec::new),
        })
    }
}

/// `folded`, a builtin body's value, as the value of the call
/// `application`: a struct value it builds is spelled as the call, which
/// the pin displays and the elaborator answers (`L(n) + L(1)` for the
/// `Self(...)` its `__add__` returns).
/// What a builtin body makes of a call ([`Checker::folded_builtin_call`]).
enum BuiltinFold {
    /// The body's value over the call's arguments.
    Folded(ParamExpr),
    /// No body, or a fold that does not stand for the call: the call stays
    /// its application.
    Applied,
    /// An argument or the instance binds no slot of the body: the call is
    /// no parameter expression.
    Unbound,
}

fn respelled_struct_value(
    context: &mojito_types::param_expr::ParamContext,
    folded: ParamExpr,
    application: &ParamExpr,
) -> ParamExpr {
    match folded.kind() {
        ParamKind::StructValue { fields, .. } => context.struct_value(fields, application),
        _ => folded,
    }
}

/// Whether a folded builtin method body still reads a struct parameter
/// its instance binds to anything but the parameter itself, by a reference
/// or by a pack query the replacement did not resolve: such a fold is no
/// value of the call, which stays its application.
fn reads_rebound_binder(folded: &ParamExpr, decls: &[ParamDecl], arguments: &[TyArg]) -> bool {
    let rebound: HashSet<&ParamId> = ParamDecl::aligned_pairs(decls, arguments)
        .filter(|(decl, argument)| match (argument, argument.as_residual()) {
            (_, Some(value)) => {
                !matches!(value.kind(), ParamKind::DeclRef(reference) if reference.id == *decl.id())
            }
            (TyArg::Ty(ty), _) => {
                !matches!(ty.kind(), TyKind::Param { binder, .. } if binder.id == *decl.id())
            }
            _ => true,
        })
        .map(|(decl, _)| decl.id())
        .collect();
    let mut reads = false;
    folded.visit(&mut |node| {
        reads |= matches!(
            node.kind(),
            ParamKind::DeclRef(reference) if rebound.contains(&reference.id)
        );
    });
    reads
}

/// The name a struct was declared under, whichever instance clone `name`
/// spells.
fn template_name(name: &str) -> &str {
    mojito_symbol::symbol::specialization_template(name).unwrap_or(name)
}

/// The spelling of a compile-time collection's type in the rejection of its
/// runtime read, as the pin spells it: a list display is a fixed-size
/// `Array[Int, Int(2)]`, a set `Set[Int]`, a dictionary `Dict[String, Int]`.
fn materialized_collection_spelling(ty: &Ty) -> String {
    fn scalar(element: &Ty) -> String {
        match ScalarKind::of(element.kind()) {
            Some(
                scalar @ (ScalarKind::Int
                | ScalarKind::Float64
                | ScalarKind::IntLiteral
                | ScalarKind::FloatLiteral
                | ScalarKind::StringLiteral),
            ) => scalar.materialized_name().to_string(),
            _ => match mojito_types::types::tuple_elements(element) {
                Some(elements) => format!(
                    "{}[{}]",
                    LangItem::Tuple.name(),
                    elements
                        .into_iter()
                        .map(scalar)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                None => mojito_types::types::unqualified_type_name(element),
            },
        }
    }
    if let Some((key, value)) = mojito_types::types::dict_elements(ty) {
        return format!(
            "{}[{}, {}]",
            LangItem::Dict.name(),
            scalar(key),
            scalar(value)
        );
    }
    if let Some(element) = mojito_types::types::list_element(ty) {
        return format!("{}[{}]", LangItem::List.name(), scalar(element));
    }
    if mojito_types::types::tuple_elements(ty).is_some() {
        return scalar(ty);
    }
    if let Some(element) = mojito_types::types::set_element(ty) {
        return format!("{}[{}]", LangItem::Set.name(), scalar(element));
    }
    if let Some((name, args)) = ty.kind().as_non_pointer_struct()
        && name == LangItem::Array.linked()
    {
        let mut arguments = args.iter();
        if let (Some(TyArg::Ty(element)), Some(length @ TyArg::Val(_))) =
            (arguments.next(), arguments.next())
        {
            return format!(
                "{}[{}, {}({length})]",
                LangItem::Array.name(),
                scalar(element),
                ScalarKind::Int.name()
            );
        }
    }
    mojito_types::types::unqualified_type_name(ty)
}

/// Clone `expr` with every identifier that `lookup` binds replaced by its
/// binding, recursing through the expression forms a compile-time condition
/// or iterable can take.
fn substitute_identifiers<'a>(expr: &Expr, lookup: &dyn Fn(&str) -> Option<&'a Expr>) -> Expr {
    let sub = |inner: &Expr| substitute_identifiers(inner, lookup);
    let sub_box = |inner: &Expr| Box::new(sub(inner));
    let kind = match &expr.kind {
        ExprKind::Identifier(name) => match lookup(name) {
            Some(bound) => return bound.clone(),
            None => return expr.clone(),
        },
        ExprKind::Prefix(op, inner) => ExprKind::Prefix(*op, sub_box(inner)),
        ExprKind::Infix(op, left, right) => ExprKind::Infix(*op, sub_box(left), sub_box(right)),
        ExprKind::Compare { first, rest } => ExprKind::Compare {
            first: sub_box(first),
            rest: rest
                .iter()
                .map(|(op, operand)| (*op, sub(operand)))
                .collect(),
        },
        ExprKind::Call {
            name,
            param_args,
            args,
            kwargs,
        } => ExprKind::Call {
            name: name.clone(),
            param_args: param_args.clone(),
            args: args.iter().map(sub).collect(),
            kwargs: kwargs
                .iter()
                .map(|kwarg| mojito_ast::ast::KwArg {
                    name: kwarg.name.clone(),
                    value: sub(&kwarg.value),
                })
                .collect(),
        },
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } => ExprKind::Invoke {
            callee: sub_box(callee),
            param_args: param_args.clone(),
            args: args.iter().map(sub).collect(),
            kwargs: kwargs
                .iter()
                .map(|kwarg| mojito_ast::ast::KwArg {
                    name: kwarg.name.clone(),
                    value: sub(&kwarg.value),
                })
                .collect(),
        },
        ExprKind::Member { object, field } => ExprKind::Member {
            object: sub_box(object),
            field: field.clone(),
        },
        ExprKind::MethodCall {
            object,
            method,
            args,
            kwargs,
        } => ExprKind::MethodCall {
            object: sub_box(object),
            method: method.clone(),
            args: args.iter().map(sub).collect(),
            kwargs: kwargs
                .iter()
                .map(|kwarg| mojito_ast::ast::KwArg {
                    name: kwarg.name.clone(),
                    value: sub(&kwarg.value),
                })
                .collect(),
        },
        ExprKind::Index { object, index } => ExprKind::Index {
            object: sub_box(object),
            index: sub_box(index),
        },
        ExprKind::TupleLit(elements) => ExprKind::TupleLit(elements.iter().map(sub).collect()),
        ExprKind::ListLit(elements) => ExprKind::ListLit(elements.iter().map(sub).collect()),
        _ => return expr.clone(),
    };
    // The rebuilt node is the occurrence it was rebuilt from, so a fact
    // recorded on it is that occurrence's.
    let mut rewritten = Expr::new(kind, expr.span);
    rewritten.source.clone_from(&expr.source);
    rewritten.syntax_id = expr.syntax_id;
    rewritten
}

/// The binder of a bounded pack-element view ([`Checker::opaque_element`]):
/// the view's qualified spelling is its whole identity, so
/// [`Checker::restore_pack_elements`] finds it again.
fn pack_element_view_binder(name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(&format!("$view:{name}"), 0),
        name: name.into(),
    }
}

/// Whether `iter` is a collection display of scalar `element`s a loop binder
/// takes (`Int`, `Bool`, `Float64`, `String`), which the elaborator evaluates per
/// instance when the check does not close it.
fn evaluated_display(iter: &Expr, element: &Ty) -> bool {
    let display = match &iter.kind {
        ExprKind::ListLit(items) => !items.is_empty(),
        ExprKind::BraceLit(entries) => !entries.is_empty(),
        _ => false,
    };
    display
        && (element.is_int()
            || element.is_float64()
            || element.kind().is_bool()
            || element
                .kind()
                .as_non_pointer_struct()
                .is_some_and(|(name, args)| {
                    args.is_empty() && mojito_types::types::is_stdlib_string_struct(name)
                }))
}

/// Whether a type `meta` holds names the declared parameter `binder` (a
/// `*vs: T` pack's element type naming `T`).
fn meta_names_binder(
    meta: &mojito_types::param_expr::MetaTy,
    binder: &mojito_types::param_expr::ParamRef,
) -> bool {
    use mojito_types::param_expr::MetaTy;
    match meta {
        MetaTy::Value(ty) => mojito_types::types::names_binder(ty, binder),
        MetaTy::Type => false,
        MetaTy::ParamList(element) => meta_names_binder(element, binder),
        MetaTy::Tuple(elements) | MetaTy::List(elements) | MetaTy::Set(elements) => elements
            .iter()
            .any(|element| meta_names_binder(element, binder)),
        MetaTy::Dict(entries) => entries
            .iter()
            .any(|(key, value)| meta_names_binder(key, binder) || meta_names_binder(value, binder)),
    }
}

/// Add to `read` the binder of `ty` when it is a bare type parameter.
/// Whether the binders `ty` reads are known: it is such a parameter, or
/// closed.
fn read_type_binder(ty: &Ty, read: &mut HashSet<mojito_types::param_expr::ParamId>) -> bool {
    match ty.kind() {
        TyKind::Param { binder, .. } => {
            read.insert(binder.id.clone());
            true
        }
        _ => !mojito_types::types::has_free_parameters(ty),
    }
}

/// Record `value` for `name` unless a different value is already recorded,
/// in which case the disagreement leaves `name` unrecorded.
fn record_agreed<V: PartialEq>(
    recorded: &mut declaration_table::DeclarationTable<V>,
    name: &str,
    value: V,
) {
    match recorded.get(name) {
        Some(known) if *known != value => {
            recorded.remove(name);
        }
        Some(_) => {}
        None => {
            recorded.insert(name.to_string(), value);
        }
    }
}

/// The conditional conformance gating `method`, when it is a synthesized
/// member ([`mojito_ast::ast::MethodProvenance::SynthesizedDefault`]).
pub(super) const fn synthesized_gate(method: &mojito_ast::ast::Method) -> Option<&String> {
    match &method.provenance {
        mojito_ast::ast::MethodProvenance::SynthesizedDefault(gate) => gate.as_ref(),
        mojito_ast::ast::MethodProvenance::Source => None,
    }
}

/// Every name `expr` reads, in source order.
pub(super) fn names_read(expr: &Expr) -> Vec<String> {
    struct Names(Vec<String>);
    impl mojito_ast::visit::Visitor for Names {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Identifier(name) = &expr.kind {
                self.0.push(name.clone());
            }
        }
    }
    let mut names = Names(Vec::new());
    mojito_ast::visit::walk_expr(&mut names, expr);
    names.0
}

/// Whether `expr` reads `__is_run_in_comptime_interpreter`, a run-time
/// value: a compile-time position reading it is the pin's "dynamic value"
/// rejection.
pub(super) fn reads_comptime_interpreter_query(expr: &Expr) -> bool {
    struct Query(bool);
    impl mojito_ast::visit::Visitor for Query {
        fn visit_expr(&mut self, expr: &Expr) {
            self.0 |= matches!(expr.kind, ExprKind::IsRunInComptimeInterpreter);
        }
    }
    let mut query = Query(false);
    mojito_ast::visit::walk_expr(&mut query, expr);
    query.0
}

/// Whether `ty` spells the MLIR builtin `__mlir_type.index`.
fn is_mlir_index_source(ty: &Expr) -> bool {
    is_mlir_source(ty, "index")
}

/// Whether `ty` spells `` __mlir_type.`name` ``.
fn is_mlir_source(ty: &Expr, mlir_name: &str) -> bool {
    mlir_type_name(ty) == Some(mlir_name)
}

/// The `name` of an `` __mlir_type.`name` `` spelling.
fn mlir_type_name(ty: &Expr) -> Option<&str> {
    match &ty.kind {
        ExprKind::Member { object, field } if object.identifier() == Some("__mlir_type") => {
            Some(field)
        }
        _ => None,
    }
}

/// Whether a compile-time callable's parameter annotation declares the
/// type its argument takes ([`SlotType::Declared`]): a name or its
/// application (`Int`, `List[Int]`), a pack spread (`*Ts`, `*Self.Ts`), a
/// member of `Self` or of another type (`Self.T`, `C.E`), a member's
/// application (`M.A[1, 2]`), or a function type (`def(Int) thin -> Int`),
/// whose argument is the function's symbol. An index into a sequence (`Self[0]`,
/// `M.A[1]`), `type_of(x)`, and any value are no declared type.
fn declares_slot_type(annotation: &Expr) -> bool {
    match &annotation.kind {
        ExprKind::Identifier(name) => name != "Self" && !annotation.is_sentinel(),
        ExprKind::Spread(operand) => operand.spread_pack_name().is_some(),
        ExprKind::Member { object, .. } => !object.is_sentinel(),
        ExprKind::Index { .. } | ExprKind::MultiIndex { .. } => annotation
            .bracket_operands()
            .is_some_and(|(object, args)| applies_name_or_member(object, &args)),
        ExprKind::FunctionType(_) => true,
        _ => false,
    }
}

/// Whether a compile-time callable's result annotation names the type its
/// application returns: `Self` or a name or its application (`Int`,
/// `List[Int]`), a pack spread, a member of `Self` (`Self._Mask`), or an
/// index into a sequence (`Self[0]`, `Self._T[n]`). Another type's member
/// (`C.E`) and its application are not resolved there.
fn names_result_type(ret: &Expr) -> bool {
    match &ret.kind {
        ExprKind::Identifier(_) => !ret.is_sentinel(),
        ExprKind::Spread(operand) => operand.spread_pack_name().is_some(),
        ExprKind::Member { object, .. } => object.is_self_annotation(),
        ExprKind::Index { .. } | ExprKind::MultiIndex { .. } => {
            ret.bracket_operands().is_some_and(|(object, args)| {
                applies_name(object) || matches!(args.as_slice(), [ParamArg::Value(_)])
            })
        }
        _ => false,
    }
}

/// Whether a bracket whose base is `object` applies a name other than
/// `Self` (`List[Int]`).
fn applies_name(object: &Expr) -> bool {
    object.identifier().is_some_and(|name| name != "Self")
}

/// Whether a bracket of `args` on `object` applies a name or a type's
/// member (`List[Int]`, `M.A[1, 2]`) rather than indexing a sequence: a
/// lone positional operand on any other base (`Self[0]`, `M.A[1]`) is an
/// index.
fn applies_name_or_member(object: &Expr, args: &[ParamArg]) -> bool {
    applies_name(object)
        || !matches!(args, [ParamArg::Value(_)])
            && matches!(&object.kind, ExprKind::Member { object: base, .. }
                if !base.is_self_annotation() && !base.is_sentinel())
}

/// Whether `value` is a scalar or a string attribute.
const fn is_scalar_attribute(value: &CtValue) -> bool {
    matches!(
        value,
        CtValue::Int(_)
            | CtValue::UInt(_)
            | CtValue::Index(_)
            | CtValue::Float(_)
            | CtValue::IntLiteral(_)
            | CtValue::FloatLiteral(_)
            | CtValue::Bool(_)
            | CtValue::Str(_)
    )
}

/// The predicate name a bracket application spells (`IsTriviallyCopyable`
/// in `IsTriviallyCopyable[T]`, which may parse as an index).
fn predicate_spelling(expr: &Expr) -> Option<&str> {
    expr.bracket_application().map(|(name, _)| name)
}

/// Whether two bound lists name the same traits, in any order.
fn same_bounds(left: &[String], right: &[String]) -> bool {
    left.len() == right.len() && left.iter().all(|bound| right.contains(bound))
}

/// The names `expr` reads as values: every name it spells but one under a
/// `type_of` operand, which reads only its operand's type.
fn value_names_read(expr: &Expr) -> Vec<String> {
    struct Names {
        values: Vec<(*const Expr, String)>,
        typed: HashSet<*const Expr>,
    }
    impl Names {
        fn type_operand(&mut self, operand: &Expr) {
            struct Identifiers<'n>(&'n mut HashSet<*const Expr>);
            impl mojito_ast::visit::Visitor for Identifiers<'_> {
                fn visit_expr(&mut self, expr: &Expr) {
                    if matches!(expr.kind, ExprKind::Identifier(_)) {
                        self.0.insert(std::ptr::from_ref(expr));
                    }
                }
            }
            mojito_ast::visit::walk_expr(&mut Identifiers(&mut self.typed), operand);
        }
    }
    impl mojito_ast::visit::Visitor for Names {
        fn visit_expr(&mut self, expr: &Expr) {
            match &expr.kind {
                ExprKind::Identifier(name) => {
                    self.values.push((std::ptr::from_ref(expr), name.clone()));
                }
                // An operand whose type or origin alone is read, never its
                // value.
                ExprKind::Call { name, args, .. }
                    if matches!(name.as_str(), "type_of" | "origin_of") =>
                {
                    for operand in args {
                        self.type_operand(operand);
                    }
                }
                _ => {}
            }
        }

        /// An annotation's spelled names (`T`, `M.T`, the head of `L[..]`)
        /// are type reads; its bracket operands and any value it evaluates
        /// stay value reads.
        fn visit_annotation(&mut self, annotation: &Expr) {
            match &annotation.kind {
                ExprKind::Identifier(_) if !annotation.is_sentinel() => {
                    self.typed.insert(std::ptr::from_ref(annotation));
                }
                ExprKind::Member { object, .. } => self.visit_annotation(object),
                ExprKind::Spread(operand) if operand.spread_pack_name().is_some() => {
                    self.visit_annotation(operand);
                }
                ExprKind::Index { .. } | ExprKind::MultiIndex { .. } => {
                    if let Some((object, args)) = annotation.bracket_operands()
                        && (matches!(args.as_slice(), [ParamArg::Value(_)])
                            || applies_name_or_member(object, &args))
                    {
                        self.visit_annotation(object);
                    }
                }
                _ => {}
            }
        }
    }
    let mut names = Names {
        values: Vec::new(),
        typed: HashSet::new(),
    };
    mojito_ast::visit::walk_expr(&mut names, expr);
    names
        .values
        .into_iter()
        .filter(|(identifier, _)| !names.typed.contains(identifier))
        .map(|(_, name)| name)
        .collect()
}

/// The names of the functions `expr` calls by name.
/// How a consumer of a compile-time operand words its rejection of a
/// run-time value the operand is ([`Checker::dynamic_value_consumer`]):
/// `name` for a read of a run-time local, `call` for a capturing closure's
/// call result. `None` carries the value on as one dynamic expression.
#[derive(Clone, Copy)]
struct ConsumerWording {
    name: Option<&'static str>,
    call: Option<&'static str>,
}

impl ConsumerWording {
    const NONE: Self = Self {
        name: None,
        call: None,
    };
    const OPERAND: Self = Self {
        name: None,
        call: Some("operator argument"),
    };
    const TRUTH_OPERAND: Self = Self {
        name: Some("operator argument"),
        call: Some("operator argument"),
    };
    const CALL_ARGUMENT: Self = Self {
        name: None,
        call: Some("call argument"),
    };
    const RECEIVER: Self = Self {
        name: None,
        call: Some("attribute base value"),
    };
    const TUPLE_ELEMENT: Self = Self {
        name: Some("'ref' argument"),
        call: Some("tuple element"),
    };
    const LIST_ELEMENT: Self = Self {
        name: Some("'ref' argument"),
        call: Some("collection literal"),
    };
    const CONDITION: Self = Self {
        name: Some("boolean condition"),
        call: Some("boolean condition"),
    };
    const BRANCH: Self = Self {
        name: Some("'if' expression value"),
        call: Some("'if' expression value"),
    };
}

fn callees_read(expr: &Expr) -> Vec<String> {
    struct Callees(Vec<String>);
    impl mojito_ast::visit::Visitor for Callees {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Call { name, .. } = &expr.kind {
                self.0.push(name.clone());
            }
        }
    }
    let mut callees = Callees(Vec::new());
    mojito_ast::visit::walk_expr(&mut callees, expr);
    callees.0
}

/// The `#pop.array<i, …>` attribute of type `!pop.array<n, index>`, as
/// [`mlir_attribute`] reads it: a [`CtValue::PopArray`] of `n` indices.
/// `None` for a body or type of another form; an element count other than
/// `n` is rejected as the pin's attribute parser rejects it.
fn index_array_attribute(body: &str, ty: &str) -> Option<Result<(CtValue, Ty), TypeError>> {
    let ty = mojito_types::types::mlir_type_named(ty)?;
    let TyKind::PopArray { size, element } = ty.kind() else {
        return None;
    };
    if !matches!(element.kind(), TyKind::Index) {
        return None;
    }
    let size = size.known()?;
    let elements = body.strip_prefix("#pop.array<")?.strip_suffix('>')?.trim();
    let indices = if elements.is_empty() {
        Vec::new()
    } else {
        elements
            .split(',')
            .map(|element| element.trim().parse().ok().map(CtValue::Index))
            .collect::<Option<Vec<_>>>()?
    };
    if u64::try_from(indices.len()).ok() != Some(size) {
        return Some(Err(TypeError::BadCall {
            func: "__mlir_attr".to_string(),
            reason: format!(
                "invalid MLIR attribute: array attribute type requires {size} elements but \
                 value has {}",
                indices.len()
            ),
        }));
    }
    let value = CtValue::PopArray {
        element: Ty::index(),
        elements: indices,
    };
    Some(Ok((value, ty)))
}

/// The constant `` `body : ty` `` spells and its type, for the typed
/// attributes the subset reads ([`mlir_attribute`]).
/// `` `#kgen.dtype.constant<mnemonic> : !kgen.dtype` ``, upstream's spelling
/// of a `DType` member's code: the dtype the mnemonic names, and an error
/// for a mnemonic no `DType` member has. `None` for any other attribute.
fn dtype_attribute(body: &str, ty: &str) -> Option<Result<(CtValue, Ty), TypeError>> {
    let mnemonic = body
        .strip_prefix("#kgen.dtype.constant<")?
        .strip_suffix('>')?
        .trim();
    if ty != "!kgen.dtype" {
        return None;
    }
    Some(
        mojito_ast::ast::Dtype::from_kgen_mnemonic(mnemonic)
            .map(|dtype| (CtValue::Dtype(dtype), Ty::kgen_dtype()))
            .ok_or_else(|| TypeError::Unsupported(format!("unknown DType mnemonic `{mnemonic}`"))),
    )
}

fn typed_mlir_attribute(body: &str, ty: &str) -> Option<(CtValue, Ty)> {
    if ty == "index" {
        return Some((CtValue::Index(body.parse().ok()?), Ty::index()));
    }
    if ty == "!kgen.target" {
        let target = body
            .strip_prefix("#kgen.target<")?
            .strip_suffix('>')
            .and_then(mojito_types::ct::KgenTarget::parse)?;
        return Some((
            CtValue::KgenTarget(Box::new(target)),
            TyKind::KgenTarget.into(),
        ));
    }
    let storage = mojito_types::types::mlir_type_named(ty).or_else(|| {
        let (width, dtype) = ty
            .strip_prefix("!kgen.simd<")?
            .strip_suffix('>')?
            .split_once(',')?;
        let dtype = mojito_ast::ast::Dtype::from_kgen_mnemonic(dtype.trim())?;
        Some(mojito_types::types::kgen_simd_ty(
            dtype,
            width.trim().parse().ok()?,
        ))
    })?;
    let (SimdDtype::Known(dtype), SimdWidth::Known(width)) =
        mojito_types::types::kgen_simd_slots(storage.kind())?
    else {
        return None;
    };
    let lanes = body
        .strip_prefix("#kgen.simd<")?
        .strip_suffix('>')?
        .split(',')
        .map(|lane| mojito_types::ct::CtLane::parse_attribute(lane, dtype))
        .collect::<Option<Vec<_>>>()?;
    (i64::try_from(lanes.len()).ok() == Some(width))
        .then_some((CtValue::Simd { dtype, lanes }, storage))
}

/// The construction `String(t"…")` a template-string `message` of a
/// `comptime assert` stands for: the conversion upstream applies before the
/// message converts to a `StringSpan`, spelled under identities derived
/// from the message's, with the template string a copy of the message.
fn written_string(message: &Expr) -> Expr {
    let template =
        super::initializer_list::spelled_node(message, 1, message.kind.clone(), message.span);
    super::initializer_list::spelled_node(
        message,
        0,
        ExprKind::Call {
            name: LangItem::String.linked().to_string(),
            param_args: Vec::new(),
            args: vec![template],
            kwargs: Vec::new(),
        },
        message.span,
    )
}

/// A compile-time test as the checker compiled it: the constraint the
/// assumptions read, and the `Bool` parameter value recorded for the MIR
/// branch.
struct CompiledCondition {
    constraint: GenericConstraint,
    value: ParamExpr,
}

/// What a run-time typing done only to evaluate an expression decided:
/// its type, the callee its call resolves to, and the contract the call
/// check bound it by ([`Checker::run_time_typing`]).
struct RunTimeTyping {
    ty: Ty,
    callee: Option<String>,
    contract: Option<mojito_checked::checked::CheckedCallContract>,
    /// The operator's call is its reflected dunder on the right operand.
    reflected: bool,
}

/// The traits a type generator's application that is still a parameter
/// (`G[Int]` over `G: __generator_type[T: AnyType] Copyable`) yields a type
/// of: its generator type's result. `None` for any other node.
fn generator_result_traits(expr: &ParamExpr) -> Option<Vec<String>> {
    let ParamKind::BindParams { generator, args } = expr.kind() else {
        return None;
    };
    let TyKind::Generator(ty) = generator.meta().as_value()?.kind() else {
        return None;
    };
    match ty.result.kind() {
        TyKind::Trait(traits) if args.iter().all(Option::is_some) => Some(traits.clone()),
        _ => None,
    }
}

/// Record `signature` and the declared types `params` of its runtime
/// parameters, its collector's element last, on `entry`
/// ([`Checker::classify_applicable_signatures`]).
fn classify_entry(
    entry: &mut ApplicableFunction,
    signature: AppliedSignature,
    params: Vec<Option<Ty>>,
) {
    // A value pack's implicit list binder is a slot too.
    entry.binders = signature
        .decls
        .iter()
        .map(|decl| decl.name().to_string())
        .collect();
    entry.signature = Some(signature);
    let slots = entry.params.iter_mut().map(|param| &mut param.ty).chain(
        entry
            .collector
            .as_mut()
            .map(|collector| &mut collector.element),
    );
    for (slot, ty) in slots.zip(params) {
        if let SlotType::Declared(_, declared) = slot {
            *declared = ty;
        }
    }
}

/// Whether the binder reference `value` is an origin binder's: its type is
/// an `Origin` value or an origin literal.
fn denotes_origin(value: &ParamExpr) -> bool {
    value.meta().as_value().is_some_and(|ty| {
        matches!(ty.kind(), TyKind::LitOrigin(_) | TyKind::LitOriginSet)
            || ty
                .kind()
                .as_non_pointer_struct()
                .is_some_and(|(name, _)| name == LangItem::Origin.linked())
    })
}

/// How many times the function body `body` spells each nested `def`'s
/// name, in its blocks but not inside another declaration, as the check
/// counts a scope's spellings when it names them.
fn nested_def_spellings(body: &[Stmt]) -> HashMap<String, usize> {
    struct Spellings {
        counts: HashMap<String, usize>,
        declaration: bool,
    }
    impl mojito_ast::visit::Visitor for Spellings {
        fn visit_stmt(&mut self, statement: &Stmt) {
            if let StmtKind::Def { name, .. } = &statement.kind {
                *self.counts.entry(name.clone()).or_default() += 1;
                self.declaration = true;
            }
        }
        fn enter_scope(&mut self, _names: &[&str]) -> bool {
            !std::mem::take(&mut self.declaration)
        }
    }
    let mut spellings = Spellings {
        counts: HashMap::new(),
        declaration: false,
    };
    mojito_ast::visit::walk_block(&mut spellings, body);
    spellings.counts
}

#[cfg(test)]
mod signature_spelling_tests {
    use super::super::expr_builders::{call, ident, index, int, member, multi_index, spread};
    use super::{declares_slot_type, mlir_type_name, names_result_type};

    #[test]
    fn an_mlir_type_spelling_names_its_builtin() {
        assert_eq!(
            mlir_type_name(&member(ident("__mlir_type"), "index")),
            Some("index")
        );
        assert_eq!(
            mlir_type_name(&index(ident("__mlir_type"), ident("x"))),
            None
        );
        assert_eq!(mlir_type_name(&member(ident("M"), "index")), None);
    }

    #[test]
    fn a_parameter_declares_a_named_or_member_type() {
        for annotation in [
            ident("Int"),
            index(ident("List"), ident("Int")),
            member(ident("Self"), "T"),
            member(ident("C"), "E"),
            multi_index(member(ident("M"), "A"), vec![int(1), int(2)]),
            spread(ident("Ts")),
            spread(member(ident("Self"), "Ts")),
        ] {
            assert!(declares_slot_type(&annotation), "{annotation:?}");
        }
        for annotation in [
            ident("Self"),
            index(ident("Self"), int(0)),
            index(member(ident("M"), "A"), int(1)),
            multi_index(member(ident("Self"), "T"), vec![int(1), int(2)]),
            call("type_of", vec![ident("x")]),
            int(3),
        ] {
            assert!(!declares_slot_type(&annotation), "{annotation:?}");
        }
    }

    #[test]
    fn a_result_names_a_type_or_an_index_into_one() {
        for ret in [
            ident("Self"),
            ident("Int"),
            index(ident("List"), ident("Int")),
            member(ident("Self"), "T"),
            index(ident("Self"), int(0)),
            index(member(ident("Self"), "_T"), ident("n")),
        ] {
            assert!(names_result_type(&ret), "{ret:?}");
        }
        for ret in [
            member(ident("C"), "E"),
            multi_index(member(ident("M"), "A"), vec![int(1), int(2)]),
            call("f", vec![]),
        ] {
            assert!(!names_result_type(&ret), "{ret:?}");
        }
    }
}
