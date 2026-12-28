//! Source validation of compile-time control flow (`validate_comptime_templates`):
//! a `comptime if` condition is typed as a compile-time `Bool`, every arm and
//! `comptime for` body is checked in its own scope with the declaration's
//! parameters symbolic, and function-local `comptime` bindings the elaborator
//! would otherwise consume are bound here. Extracted from `checker.rs`; see
//! `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{CaptureList, ParamArg};
use mojito_ast::call::SpreadBinding;
use mojito_ast::lang_items::{LangItem, STUBS_MODULE};
use mojito_dialect::kgen::param::type_value::resolve;
use mojito_dialect::kgen::param::{PayloadBinder, PayloadNode};
use mojito_dialect::kgen::types::{
    DTypeType, DeferredType, NoneType, ParamListType, ParamType, ParamTypeBody, SimdDtypeSlot,
    SimdWidthSlot, StringType, StructType as LiteralStructType, TargetType, TypeType,
};
use mojito_dialect::lit::types::{MetaType, OriginSetType, OriginType, TraitType};
use mojito_dialect::mojito::{IndexType, VariadicPackType};
use mojito_dialect::pop::types::{ArraySizeSlot, ArrayType};
use mojito_dialect::types::{PayloadDtype, PayloadTyArg};
use mojito_types::conformance::Conformance;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::types::{ConstraintOperand, GenericConstraint};
use pliron::builtin::types::IntegerType;

/// A local `comptime` binding of a display the elaborator evaluates per
/// instance (`comptime L = [n, n + 1]`).
#[derive(Debug, Clone)]
pub(in crate::checker) struct BoundDisplay {
    /// The display's own type, which a runtime read would materialize.
    ty: Ty,
    /// What the binding denotes in a type or a parameter argument: the
    /// application of the function the emitter lifts for the display to the
    /// binders in scope, a list of the display's elements.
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
/// ([`Checker::lifts_module_constant`]): a module constant's is, typed by its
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

/// A compile-time test as the checker compiled it: the constraint the
/// conformance and residual assumptions read, and the `Bool` parameter value
/// recorded for the branch, which is also upstream's branch assumption
/// ([`Checker::assume_arm`]).
#[derive(Clone)]
pub(super) struct CompiledCondition {
    pub(super) constraint: GenericConstraint,
    pub(super) value: ParamExpr,
}

/// A call argument that forwards a variadic pack whole (`*args`, `*args^`)
/// while the pack is still a parameter.
pub(super) struct ForwardedPack {
    /// The collector binding the spread names.
    pub(super) binding: String,
    /// The pack as its bounded binder (`*Ts` with its declared bounds).
    pub(super) pack: AstType,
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
/// struct, a struct's `__init__`, or a method taking `self` by value or by
/// `ref`. A call applies it as its call check bound it
/// ([`Checker::contract_selection`]): its signature is the one its
/// registration emitted, and this record keeps only what an application reads
/// beside the contract: where its binders and slots are owned, the symbol the
/// emitter names it by, the defaults a call omitting an argument applies, and
/// its folded builtin body. A package callable's entry is built from its
/// lowered declaration and its packaged fold
/// ([`ApplicableFunction::imported`]), as upstream reads an imported
/// function's signature off its declaration.
#[derive(Debug, Clone)]
pub(in crate::checker) struct ApplicableFunction {
    /// The owner of its builtin body's argument slots
    /// ([`super::annotations::builtin_body_binder`]): declaration-relative,
    /// its listed name and its position among that name's overloads
    /// ([`mojito_symbol::symbol::applicable_owner`]), and a nested `def`'s
    /// name.
    owner: String,
    /// The declaration it lists: a module `def`'s statement, a method's
    /// index among its struct's, or the struct itself for the synthesized
    /// fieldwise `__init__`. A source location is local to the check of
    /// its module, so a package callable's entry, whose declaration no
    /// later check registers, has none.
    site: Option<mojito_checked::checked::GenericSite>,
    /// The declaration it names: its plain name, or, when its name is
    /// overloaded, the symbol its registered signature spells, which its
    /// registration publishes ([`Checker::publish_def_symbol`]); `None` until
    /// it registers.
    symbol: Option<String>,
    /// The enclosing binders a nested `def`'s generator is applied to
    /// before its own arguments, in the elaborator's order
    /// ([`NestedScope::binders`]); empty for a module declaration.
    enclosing: Vec<ParamExpr>,
    /// Whether it is a static method or an `__init__` of a generic struct,
    /// which is applied to the instance it is called on, or constructs,
    /// before any other argument.
    on_instance: bool,
    /// What its `self` is, if it has one.
    self_slot: SelfSlot,
    /// The default each of its runtime parameters but its collector
    /// declares, in declared order: a call omitting the argument applies
    /// it at the parameter's type.
    defaults: Vec<Option<ListedDefault>>,
    /// Its positional collector's position among its runtime parameters,
    /// where a call passes the run of its collected arguments, flat, as
    /// the pin's application keeps them (`total(n, Int(1))`).
    collector: Option<usize>,
    /// The declared result's annotation, the `None` expression when `->`
    /// is omitted: for a reference result its referent, for a named `out`
    /// result the `out` parameter's type. Its builtin body folds at it; a
    /// package callable's, whose body is folded, is the `None` expression.
    result: Expr,
    /// How it returns its result.
    returns: ResultConvention,
    /// Whether it is declared `raises`, which no type or parameter argument
    /// may call.
    raises: bool,
    /// A refined initializer's `out self` annotation (`out self:
    /// Scalar[target_dtype]`), the instance its builtin body's fields are
    /// stored in.
    refined_self: Option<Expr>,
    /// The inline level its decorators name.
    pub(in crate::checker) inline: mojito_dialect::declaration::InlineLevel,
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
}

/// What a package keeps of a builtin callable's entry, by the symbol its
/// lowered declaration is named by, as upstream's package keeps a
/// builtin's folded body: the rest of an entry is its lowered
/// declaration's ([`ApplicableFunction::imported`]).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(in crate::checker) struct FoldedBuiltin {
    /// The owner of its folded body's argument slots
    /// ([`ApplicableFunction::owner`]).
    owner: String,
    /// Its folded body ([`ApplicableFunction::folded_body`]).
    folded_body: Option<FoldedBody>,
    /// Whether its fold drops a `comptime assert`
    /// ([`ApplicableFunction::assertions`]).
    assertions: BuiltinAssertions,
}

impl FoldedBuiltin {
    /// Whether its fold drops a `comptime assert`.
    pub(in crate::checker) fn asserts(&self) -> bool {
        self.assertions == BuiltinAssertions::Dropped
    }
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
    /// The declaration the elaborator runs ([`Self::symbol`]).
    pub(in crate::checker) fn symbol(&self) -> Option<&str> {
        self.symbol.as_deref()
    }

    /// The owner of its binders and argument slots: the key of its fold's
    /// demand ([`super::demand::Demand::Fold`]), which an entry has before
    /// its signature registers, as its symbol may not.
    pub(in crate::checker) fn owner(&self) -> &str {
        &self.owner
    }

    /// The declaration it lists, whose registered signature its fold reads
    /// ([`Checker::fold_builtin_bodies`]); `None` for a packaged entry.
    pub(in crate::checker) const fn site(&self) -> Option<&mojito_checked::checked::GenericSite> {
        self.site.as_ref()
    }

    /// Whether it lists a declaration of the module being checked.
    pub(in crate::checker) const fn is_local(&self) -> bool {
        self.site.is_some()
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
    pub(in crate::checker) const fn takes_self(&self) -> bool {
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

    /// What a package keeps of it, by its symbol: a builtin's folded body
    /// and whether its fold drops a `comptime assert`. `None` for any
    /// other callable, whose lowered declaration is all an importer reads.
    pub(in crate::checker) fn packaged(&self) -> Option<(String, FoldedBuiltin)> {
        (self.inline == mojito_dialect::declaration::InlineLevel::Builtin
            && (self.folded_body.is_some() || self.assertions == BuiltinAssertions::Dropped))
            .then(|| {
                Some((
                    self.symbol.clone()?,
                    FoldedBuiltin {
                        owner: self.owner.clone(),
                        folded_body: self.folded_body.clone(),
                        assertions: self.assertions,
                    },
                ))
            })
            .flatten()
    }

    /// The entry of the package callable `declaration`, with its builtin
    /// body's packaged `fold`: `method` names a struct method and whether
    /// its struct is generic, and is `None` for a module function. Its
    /// signature is its lowered declaration's, as upstream reads an
    /// imported function's. `None` for one no compile-time call can pass
    /// its arguments ([`ListedCallable::applicable`]).
    fn imported(
        declaration: &mojito_dialect::declaration::FunctionDeclaration,
        method: Option<(&str, bool)>,
        fold: Option<&FoldedBuiltin>,
    ) -> Option<Self> {
        let passed = |convention: Option<ArgConvention>, by_reference: bool| {
            matches!(
                convention,
                None | Some(ArgConvention::Imm | ArgConvention::Var)
            ) || (by_reference && convention == Some(ArgConvention::Ref))
        };
        if declaration.kw_variadic.is_some()
            || declaration
                .param_conventions
                .iter()
                .any(|convention| !passed(*convention, true))
            || (declaration.variadic.is_some() && !passed(declaration.variadic_convention, false))
        {
            return None;
        }
        let (on_instance, self_slot) = match method {
            Some(("__init__", generic))
                if !declaration.has_receiver
                    || declaration.receiver_convention == Some(ArgConvention::Out) =>
            {
                (generic, SelfSlot::Constructed)
            }
            Some((_, generic)) if declaration.has_receiver => {
                passed(declaration.receiver_convention, true).then_some(())?;
                (
                    generic,
                    SelfSlot::Receiver {
                        by_reference: declaration.receiver_convention == Some(ArgConvention::Ref),
                    },
                )
            }
            Some((_, generic)) => (generic, SelfSlot::None),
            None => (false, SelfSlot::None),
        };
        Some(Self {
            owner: fold.map_or_default(|fold| fold.owner.clone()),
            site: None,
            symbol: Some(declaration.lowered_name.clone()),
            enclosing: Vec::new(),
            on_instance,
            self_slot,
            defaults: declaration
                .defaults
                .iter()
                .map(|default| default.as_ref().and_then(ListedDefault::declared))
                .collect(),
            collector: declaration
                .variadic
                .as_ref()
                .and(declaration.variadic_index),
            result: Expr::from(ExprKind::None),
            returns: if declaration.returns_reference {
                ResultConvention::Reference
            } else {
                ResultConvention::Value
            },
            raises: declaration.raises,
            refined_self: None,
            inline: declaration.inline,
            folded_body: fold.and_then(|fold| fold.folded_body.clone()),
            assertions: fold.map_or(BuiltinAssertions::None, |fold| fold.assertions),
        })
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
    pub(super) method: Option<&'a mojito_ast::ast::Method>,
    /// Its parameters as it declares them; empty for a synthesized
    /// fieldwise `__init__`.
    pub(super) params: &'a [mojito_ast::ast::FnParam],
}

/// The pin's rejection of a `comptime` initializer that raises.
pub(super) fn raising_initializer() -> TypeError {
    TypeError::Unsupported("cannot call raising function in comptime initializer".to_string())
}

/// The argument slots of a callable whose binders `owner` owns
/// ([`Checker::registered_slots`]): its own compile-time binders
/// `decls` (those its application binds by position, every binder but an
/// origin, [`ParamDecl::instance_binders`]), then `receiver`, then the
/// runtime `params`, with `collector` (its position among them, its name,
/// and its element type) at its position, each slot declared as its own
/// binder ([`super::annotations::builtin_body_binder`]) and every type
/// over a declared binder read at that binder's slot.
pub(super) fn binder_slots(
    seam: &Seam<'_>,
    owner: &str,
    decls: &[ParamDecl],
    receiver: Option<(&str, Ty)>,
    params: Vec<(&str, Ty)>,
    collector: Option<(usize, &str, Ty)>,
) -> Result<Vec<ParamDecl>, String> {
    let binder =
        |slot: usize, name: &str| super::annotations::builtin_body_binder(owner, slot, name);
    let own: Vec<&ParamDecl> = ParamDecl::instance_binders(decls).collect();
    let mut subst = SolvedTypes::default();
    for (slot, decl) in own.iter().enumerate() {
        let ParamDecl::Type {
            id,
            bounds,
            callable_bound,
            ..
        } = decl
        else {
            continue;
        };
        let callable_bound = callable_bound
            .as_ref()
            .map(|bound| seam.handle(bound).map(|bound| bound.0))
            .transpose()?;
        let body = ParamTypeBody::Binder {
            binder: PayloadBinder::from_ref(&binder(slot, decl.name())),
            bounds: bounds.clone(),
            callable_bound,
            trait_param: None,
        };
        subst.bind(id.clone(), AstType(ParamType::get(seam.ctx(), body).into()));
    }
    let context = mojito_types::param_expr::ParamContext::shared();
    let mut values = mojito_types::param_expr::ParamBindings::new();
    for (slot, decl) in own.iter().enumerate() {
        if let ParamDecl::Value { id, name, ty, .. } = decl {
            values.bind(
                id.clone(),
                context.decl_ref(
                    binder(slot, name).id,
                    name.trim_start_matches('*'),
                    mojito_types::param_expr::MetaTy::value(subst.rebound(seam, ty)),
                ),
            );
        }
    }
    let slot_ty = |ty: &Ty| {
        let ty = subst.rebound(seam, ty);
        mojito_types::types::replace_parameters(&context, &ty, &values, 0).unwrap_or(ty)
    };
    let runtime = own.len() + usize::from(receiver.is_some());
    let mut slots: Vec<(&str, Option<Ty>, bool)> = own
        .iter()
        .map(|decl| match decl {
            ParamDecl::Value { name, ty, .. } => (name.as_str(), Some(ty.clone()), false),
            ParamDecl::Type { name, .. } | ParamDecl::Origin { name, .. } => {
                (name.as_str(), None, false)
            }
        })
        .chain(receiver.map(|(name, ty)| (name, Some(ty), false)))
        .chain(params.into_iter().map(|(name, ty)| (name, Some(ty), false)))
        .collect();
    if let Some((index, name, element)) = collector {
        slots.insert(runtime + index, (name, Some(element), true));
    }
    slots
        .into_iter()
        .enumerate()
        .map(|(slot, (name, ty, variadic))| {
            let id = binder(slot, name).id;
            if let Some(ty) = ty {
                let ty = slot_ty(&ty);
                return Ok(ParamDecl::Value {
                    id,
                    name: name.to_string(),
                    ty: if variadic {
                        seam.ty(AstType::param_list(seam.ctx(), seam.handle(&ty)?))?
                    } else {
                        ty
                    },
                    default: None,
                    callable_default: None,
                    infer_only: false,
                    keyword_only: false,
                    variadic,
                    constraints: Vec::new(),
                });
            }
            let mut decl = own[slot].clone();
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
            Ok(decl)
        })
        .collect()
}

/// A function read as a value whose type names it for its defaults
/// ([`Checker::shared_defaults`]).
#[derive(Debug, Clone)]
pub(in crate::checker) struct DeclaredDefaults {
    function: FuncSymbolRef,
    /// Its value type, naming no function for its defaults.
    ty: Ty,
    /// The default each parameter declares; `None` for a function no
    /// compile-time call can apply.
    values: Option<Vec<Option<ListedDefault>>>,
    /// How many bodies were open where it is declared, for a nested `def`.
    depth: Option<usize>,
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
    /// The binders in scope in the body, as the elaborator applies a nested
    /// body's generator: a method's struct's, then each enclosing
    /// declaration's `comptime for` indices and own binders, outermost
    /// first, origins erased and their `mut=` binders kept.
    binders: Vec<ParamDecl>,
    /// The origin `mut=` binders among [`Self::binders`], which a nested
    /// body's function value is not keyed on.
    mutability: HashSet<mojito_types::param_expr::ParamId>,
    /// How many times the body spells each nested `def`'s name.
    spellings: HashMap<String, usize>,
    /// The signatures of the nested `def`s bound so far in any block of
    /// the body, by name: a nested `def`'s identity is scoped to its
    /// enclosing function, though its name is looked up in its block.
    signatures: HashMap<String, Vec<TableType>>,
    /// The index binders of the body's own `comptime for` loops around
    /// the statement being checked, outermost first.
    loops: Vec<ParamDecl>,
    /// How many function bodies are open while this one is checked.
    depth: usize,
}

impl Checker<'_> {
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
        let declared = binders.unwrap_or_default();
        let mut binders: Vec<ParamDecl> = declared
            .iter()
            .filter(|decl| !matches!(decl, ParamDecl::Origin { .. }))
            .cloned()
            .collect();
        let mut seen = HashSet::new();
        binders.retain(|decl| seen.insert(decl.id().clone()));
        // A body a failed check left open is no longer being checked.
        let depth = self.function_bases.len();
        self.nested_scopes.retain(|scope| scope.depth <= depth);
        self.leave_nested_defaults();
        // The enclosing body's `mut=` binders stay its, past their erased
        // origins.
        let mutability = self
            .nested_scopes
            .last()
            .filter(|scope| scope.depth == depth)
            .map_or_default(|scope| scope.mutability.clone())
            .into_iter()
            .chain(ParamDecl::mutability_binders(&declared).map(|decl| decl.id().clone()))
            .collect();
        self.nested_scopes.push(NestedScope {
            symbol: symbol.filter(|_| applicable),
            applicable,
            binders,
            mutability,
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
        let ty = self.table_type(ty.clone())?;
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
            .any(|earlier| same_callable_signature(self.ctx, earlier, &ty))
        {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        declared.push(ty);
        Ok(())
    }

    /// Close the body [`Self::enter_nested_scope`] opened last.
    pub(super) fn leave_nested_scope(&mut self) {
        self.nested_scopes.pop();
        self.leave_nested_defaults();
    }

    /// The function whose defaults the type `ty` of a value of `function`
    /// names: the first one read of the same signature and equal defaults,
    /// else itself. Upstream's function type holds the default attributes,
    /// so two functions of equal defaults have one type. `nested` is the
    /// binding `function` is read by when it is a nested `def`.
    ///
    /// Defaults are equal when they are one constant, or, for two
    /// functions of one module or two methods of one struct, one spelling,
    /// whose names mean one thing there.
    pub(super) fn shared_defaults(
        &self,
        function: FuncSymbolRef,
        nested: Option<&str>,
        ty: &Ty,
    ) -> FuncSymbolRef {
        let listed = match nested {
            Some(name) => self
                .nested_application(name)
                .and_then(|listed| listed.first()),
            None => self.listed_callee(&function.symbol),
        };
        let read = DeclaredDefaults {
            function,
            ty: ty.clone(),
            values: listed.map(|listed| listed.defaults.clone()),
            depth: nested.map(|_| self.nested_scopes.len()),
        };
        let shared = self
            .declared_defaults
            .borrow()
            .iter()
            .find(|earlier| {
                earlier.function == read.function
                    || (earlier.ty == read.ty && self.declares_equal_defaults(earlier, &read))
            })
            .map(|earlier| earlier.function.clone());
        shared.unwrap_or_else(|| {
            let function = read.function.clone();
            self.declared_defaults.borrow_mut().push(read);
            function
        })
    }

    /// Whether `left` and `right` declare equal defaults
    /// ([`Self::shared_defaults`]).
    fn declares_equal_defaults(&self, left: &DeclaredDefaults, right: &DeclaredDefaults) -> bool {
        let owner = |function: &FuncSymbolRef| {
            mojito_symbol::symbol::split_method_symbol(&function.symbol)
                .map(|(owner, _)| owner.to_string())
        };
        let shares_names = left.depth.is_none()
            && right.depth.is_none()
            && owner(&left.function) == owner(&right.function)
            && left.function.arguments == right.function.arguments;
        let constant = |default: &ListedDefault| match default {
            ListedDefault::Declared(value) => Some(value.clone()),
            ListedDefault::Spelled(default) => spells_constant(default)
                .then(|| self.compile_dependent_ct_expr(default).ok())
                .flatten()
                .and_then(|value| value.as_constant().cloned()),
        };
        let equal = |left: &ListedDefault, right: &ListedDefault| {
            constant(left).is_some_and(|left| constant(right) == Some(left))
                || match (left, right) {
                    (ListedDefault::Spelled(left), ListedDefault::Spelled(right)) => {
                        shares_names && left.source == right.source && left == right
                    }
                    _ => false,
                }
        };
        let (Some(left), Some(right)) = (&left.values, &right.values) else {
            return false;
        };
        left.len() == right.len()
            && left.iter().zip(right).all(|pair| match pair {
                (Some(left), Some(right)) => equal(left, right),
                (left, right) => left.is_none() && right.is_none(),
            })
    }

    /// Forget the defaults of each nested `def` no open body declares.
    fn leave_nested_defaults(&self) {
        let open = self.nested_scopes.len();
        self.declared_defaults
            .borrow_mut()
            .retain(|declared| declared.depth.is_none_or(|depth| depth <= open));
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
                .filter(|decl| !parent.mutability.contains(decl.id()))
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

    /// List the nested `def` `stmt`, just bound in the body being checked, as
    /// a callable a compile-time call applies by name: the generator the
    /// elaborator runs under the symbol the emitter gives it, applied to the
    /// binders in scope where it is declared before its own arguments
    /// ([`ApplicableFunction::enclosing`]). Whether a call captures nothing is
    /// the call's question ([`Self::compile_time_callee`]).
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
                    decl.binder_meta(),
                ),
            })
            .collect();
        self.nested_applications
            .insert(binding, vec![declaration.function]);
    }

    /// List the wrapper of a trait default that struct `declaration`
    /// inherits, `shape`, its `method_index`-th member, as a callable a
    /// compile-time call applies under `Type.method`: its signature is the
    /// one its registration resolved from the trait's (`signature`), its
    /// defaults the trait member's, lowered to `lowered`, as upstream's
    /// `synthesizeDefaultTraitMethodWrapper` gives the wrapper the resolved
    /// trait function signature, so `a != b` over `Equatable`'s `__ne__`
    /// applies the struct's member and `k.near(K(0))` the member's default
    /// tolerance. A wrapper whose
    /// receiver or parameters take no compile-time value, that collects
    /// arguments, or that returns a reference is listed for no call.
    pub(super) fn list_default_wrapper(
        &mut self,
        declaration: &super::StructDeclaration<'_>,
        shape: &super::trait_defaults::DefaultShape,
        method_index: usize,
        lowered: &str,
        signature: &super::MethodSig,
    ) {
        let (method, params) = (shape.method.as_str(), &shape.params);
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
            || params.iter().any(|param| {
                param.kind != mojito_ast::ast::ParamKind::Regular || !passed(param.convention)
            })
        {
            return;
        }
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
            defaults: shape
                .defaults
                .iter()
                .map(|default| default.clone().map(ListedDefault::Spelled))
                .collect(),
            collector: None,
            result: Expr::from(ExprKind::None),
            returns: ResultConvention::Value,
            raises: signature.raises,
            refined_self: None,
            inline: mojito_dialect::declaration::InlineLevel::Automatic,
            folded_body: None,
            assertions: BuiltinAssertions::None,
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
    pub(super) fn nested_binding_symbol(&self, name: &str) -> Option<FuncSymbolRef> {
        let function = self.lookup(name).is_some_and(Ty::is_function);
        if !function || !self.compile_time_callee(name) {
            return None;
        }
        self.nested_symbols.get(&self.lookup_owner(name)?).cloned()
    }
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
pub(super) fn mlir_attribute(seam: &Seam<'_>, text: &str) -> Result<(CtValue, AstType), TypeError> {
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
            AstType(DeferredType::get(seam.ctx()).into()),
        ));
    };
    let (body, ty) = (text[..colon].trim(), text[colon + 1..].trim());
    if let Some(array) = index_array_attribute(seam, body, ty) {
        return array;
    }
    if let Some(dtype) = dtype_attribute(seam.ctx(), body, ty) {
        return dtype;
    }
    typed_mlir_attribute(seam, body, ty).ok_or_else(|| {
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
    seam: &Seam<'_>,
    text: &str,
) -> Result<(ParamExpr, Ty), TypeError> {
    let shape: String = text.split_whitespace().collect();
    if shape == "#kgen.param.expr<current_target>:!kgen.target" {
        let target = AstType(TargetType::get(seam.ctx()).into());
        return Ok((context.current_target(), held(seam.ty(target))?));
    }
    let (value, ty) = mlir_attribute(seam, text)?;
    let ty = held(seam.ty(ty))?;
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
                params,
                captures: None,
                raises,
                ret,
                ret_reference,
                body,
                ..
            } => {
                // A `def` without `->` returns `None`, as `-> None` does.
                let shape = ListedCallable {
                    decorators,
                    params,
                    raises: *raises,
                    ret: ret
                        .clone()
                        .filter(|ret| !ret.is_sentinel())
                        .unwrap_or_else(|| Expr::from(ExprKind::None)),
                    reference: ret_reference.is_some(),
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
                            params,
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
                            params: method.map_or(&[], |method| method.params.as_slice()),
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
                    let shape = ListedCallable {
                        decorators: &[],
                        params: &params,
                        raises: false,
                        ret: constructed.clone(),
                        reference: false,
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
                        let shape = ListedCallable {
                            decorators: &method.decorators,
                            params: &method.params,
                            raises: method.raises,
                            ret: constructed.clone(),
                            reference: false,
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
                    let shape = ListedCallable {
                        decorators: &method.decorators,
                        params: &method.params,
                        raises: method.raises,
                        ret,
                        reference: method.ret_reference.is_some(),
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

/// `symbol` without its overload qualifier
/// ([`mojito_symbol::symbol::overload_qualifier`]).
pub(super) fn overload_base(symbol: &str) -> &str {
    mojito_symbol::symbol::overload_qualifier(symbol).map_or(symbol, |qualifier| {
        &symbol[..symbol.len() - qualifier.len()]
    })
}

/// The name the callable `symbol` is listed under ([`listed_member`]), a
/// function's its base.
pub(super) fn listed_name(symbol: &str) -> String {
    let base = overload_base(symbol);
    mojito_symbol::symbol::split_method_symbol(base).map_or_else(|| base.to_string(), listed_member)
}

/// Whether `ty` is a bounded element view [`Checker::opaque_element`] built:
/// a type only the check reads capabilities through, never one a later phase
/// sees, since the checked expression keeps the dependent element.
pub(super) fn is_pack_element_view(ctx: &Context, ty: AstType) -> bool {
    ty.type_binder(ctx)
        .is_some_and(|binder| binder.owner.starts_with(PACK_ELEMENT_VIEW_OWNER))
}

/// The prefix of a bounded element view's binder owner, which the viewed
/// element's spelling completes.
const PACK_ELEMENT_VIEW_OWNER: &str = "$view:";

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

impl Checker<'_> {
    /// A `comptime if` condition must be a compile-time `Bool`: a generic
    /// constraint over the parameters in scope (`T == Int`, `n == 0`,
    /// `conforms_to(T, Copyable)`, a `TypeList` proposition, a predicate
    /// alias), or an ordinary `Bool` expression over compile-time bindings
    /// (a `comptime for` variable, a `Bool` parameter). It is typed, never
    /// evaluated: selection is the elaborator's. The whole condition is
    /// recorded on its span, for the seal to install as the attribute of the
    /// op testing it: a leaf the constraint compiler does not close — an
    /// application, a `Bool` binding — is its parameter expression compared
    /// with `True` ([`Self::evaluated_condition`]). What is recorded is the
    /// condition's `Bool` parameter value, the one `i1` attribute upstream's
    /// `hlcf.comptime.if` takes, composed leaf by leaf
    /// ([`Self::check_ct_bool`]). The compiled condition is returned for
    /// the assumptions it introduces.
    pub(super) fn check_comptime_condition(
        &self,
        cond: &Expr,
        test: ComptimeTest,
    ) -> Result<CompiledCondition, TypeError> {
        self.compile_comptime_condition(cond, test)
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
        self.record_at(cond.source_span()).comptime_condition = Some(condition.value.clone());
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
    ) -> Result<CompiledCondition, TypeError> {
        let condition = self.compile_comptime_condition(cond, ComptimeTest::Assert)?;
        let CompiledCondition { constraint, value } = &condition;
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
        Ok(condition)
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
            let (ctx, given) = (self.ctx, self.asked(&ty));
            let stringish = given.is_string_literal(ctx)
                || given.isa::<StringType>(ctx)
                || given.is_nominal_string(ctx)
                || given.non_pointer_struct(ctx).is_some_and(|applied| {
                    mojito_types::types::is_stdlib_string_span_struct(&applied.symbol)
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

    /// The application of the function the emitter lifts for a message
    /// `message` of type `ty` no other route compiles
    /// (`StaticString(_get_kgen_string ["a", "b"]())`): the message is a
    /// compile-time value whatever it constructs, as a local `comptime`
    /// binding's initializer is ([`Self::requested_binding`]). `None` when it
    /// reads a run-time value.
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
    /// proposition, `not` of one, a comparison or a bitwise operation of
    /// compile-time scalars, or a comparison of types.
    /// `and`/`or` and a nested conditional are run-time `hlcf.if`s, a call of
    /// an ordinary function a run-time value, so none of those is one.
    pub(super) fn parameter_valued_condition(&self, cond: &Expr) -> bool {
        match &cond.kind {
            ExprKind::Bool(_) => true,
            ExprKind::Prefix(PrefixOp::Not, inner) => self.parameter_valued_condition(inner),
            ExprKind::Identifier(_) | ExprKind::Member { .. } => self
                .parameter_value_ty(cond)
                .is_some_and(|ty| self.asked(ty).is_bool(self.ctx)),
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
            ExprKind::Infix(InfixOp::BitAnd | InfixOp::BitOr | InfixOp::BitXor, left, right) => {
                self.parameter_valued_scalar(left) && self.parameter_valued_scalar(right)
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

    /// What the run-time condition `cond` always is, when it is a parameter
    /// value the check closes (`not True`, `c > 5` of a `comptime c = 3`,
    /// `0`): upstream emits its test as that constant, so the arm it never
    /// takes is dead where `LowerSemanticCF` reads it. `None` for an open
    /// one, a literal, which is that constant already, and any run-time
    /// value.
    pub(super) fn constant_condition(&self, cond: &Expr) -> Option<bool> {
        if matches!(cond.kind, ExprKind::Bool(_)) || !self.crosses_to_runtime() {
            return None;
        }
        self.closed_truth(cond)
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
                    let (ctx, ty) = (self.ctx, self.asked(ty));
                    ty.is_bool(ctx)
                        || ty.is_int_literal(ctx)
                        || ty
                            .known_simd(ctx)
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

    /// The truth of `cond` where it is a closed parameter value: a chained
    /// comparison is the conjunction of its links, and a numeric scalar or
    /// a builtin's call what its `__bool__` or folded body says.
    fn closed_truth(&self, cond: &Expr) -> Option<bool> {
        match &cond.kind {
            ExprKind::Bool(value) => return Some(*value),
            ExprKind::Float(value) => return Some(!value.is_zero()),
            ExprKind::Prefix(PrefixOp::Not, inner) => {
                return self.closed_truth(inner).map(|value| !value);
            }
            ExprKind::Compare { first, rest } => {
                let operands = std::iter::once(&**first).chain(rest.iter().map(|(_, right)| right));
                return operands
                    .zip(rest)
                    .try_fold(true, |holds, (left, (op, right))| {
                        let link =
                            ExprKind::Infix(*op, Box::new(left.clone()), Box::new(right.clone()));
                        let link = self.closed_truth(&Expr::new(link, cond.span))?;
                        Some(holds && link)
                    });
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
                if !self.parameter_valued_condition(cond) =>
            {
                if self.reads_run_time_value(cond) || !self.probe(|| self.applies_builtin(cond)) {
                    return None;
                }
            }
            _ if self.parameter_valued_condition(cond) || self.parameter_valued_scalar(cond) => {}
            _ => return None,
        }
        self.probe(|| {
            let _position = self.comptime_position();
            let inlined = self.inline_local_comptime_values(cond);
            let condition = self.check_ct_bool(&inlined, ComptimeTest::If).ok()?;
            condition.value.as_bool()
        })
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
                        .map(|operand| self.asked(&operand))
                        .filter(|operand| operand.type_binder(self.ctx).is_none()) =>
            {
                let Some(trait_names) = self.conformance_traits(&args[1]) else {
                    return Err(TypeError::Unsupported(
                        "conforms_to takes a trait name, or a '&' conjunction of trait names, \
                         as its second argument"
                            .to_string(),
                    ));
                };
                let trait_names = trait_names?;
                // A closed type's conformance is a fact decided here. An open
                // one's (a symbolic struct, a reflected field type at a loop
                // index) is, where unknown, the conjunction of its conformance
                // propositions, which the elaborator decides once the type is
                // closed.
                let mut refuted = operand.reflects_no_conformance(self.ctx);
                let mut propositions = Vec::new();
                let mut values = Vec::new();
                for trait_name in &trait_names {
                    let unknown = match self.conformance(operand, trait_name) {
                        Conformance::Proven => continue,
                        Conformance::Refuted => None,
                        Conformance::Unknown => self.conformance_subject(operand),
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
                Ok(CompiledCondition {
                    constraint: self.fold_closed_constraint(constraint),
                    value,
                })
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
        let tested = self.asked(&ty);
        let integer =
            tested.is_int(self.ctx) || tested.is_uint(self.ctx) || tested.is_int_literal(self.ctx);
        let truth = |expression: ParamExpr| CompiledCondition {
            constraint: GenericConstraint::Eq(
                operand(expression.clone()),
                ConstraintOperand::Value(CtValue::Bool(true)),
            ),
            value: expression,
        };
        let condition = match tested {
            tested if tested.is_bool(self.ctx) => structural()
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
        Ok(CompiledCondition {
            constraint: self.fold_closed_constraint(condition.constraint),
            value: condition.value,
        })
    }

    /// The application of the function lifted for the `Bool(x)` conversion of
    /// the condition leaf `cond`, which the emitter lowers as the leaf's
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
                let shape = self.asked(&operand);
                let subject = if shape.type_binder(self.ctx).is_some() {
                    self.param_context.type_shape(operand)
                } else if let Some(expression) = shape.expression(self.ctx) {
                    held(self.seam.param(expression))?
                } else {
                    return Ok(());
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
        if matches!(&expr.kind, ExprKind::Identifier(name) if self.binds(name)) {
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
            checker: &'c Checker<'c>,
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
    /// A call of a module function is the application of that function to what
    /// its arguments denote ([`Self::called_application`]), wherever it is
    /// spelled: a signature, a field type, or a body. A call of a builtin
    /// function is its body's expression instead. Any other expression of a
    /// body is the application of the function the emitter lifts for it, named
    /// here, to the binders it reads (`NodeFacts::lifted_application`,
    /// [`Self::binders_read`]). Such an expression reads compile-time bindings
    /// alone. Source validation lifts one that names a binder or a local
    /// binding, and leaves a closed one to the elaborator.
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
        let (ctx, ty) = (self.ctx, self.asked(&ty.ok()?));
        let scalar = ty.is_numeric_literal(ctx)
            || ty.is_int(ctx)
            || ty.is_uint(ctx)
            || ty.is_float64(ctx)
            || ty.is_bool(ctx);
        // A struct-, sized-scalar-, or attribute-valued call is an
        // application the elaborator runs and materializes (an attribute
        // only where an op's attribute takes it), and so is any `String`
        // expression, which it freezes to a compile-time string, and any
        // `!kgen.string` expression; no other struct expression lifts. A
        // `None`-valued call is an application too (`_constrain[dtype]()`).
        let lifts = scalar
            || ty.is_simd(ctx)
            || ty.is_nominal_string(ctx)
            || ty.isa::<StringType>(ctx)
            || self.applies_to(ty) && (called.is_some() || self.calls_compile_time_callee(expr));
        if !lifts {
            return None;
        }
        let ty = if scalar { ty.default_literal(ctx) } else { ty };
        let ty = self.held_type(ty).ok()?;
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
    /// the parameter expression the check compiled it to when that applies a
    /// function (`add(list_length(L), 1)` for `len(L) + 1`, `lt(4, h(n))` for
    /// `h(n) > 4`): the emitter reads it wherever the expression's value is
    /// needed, as upstream reads sema's `kgen.param.constant`, and lifts
    /// nothing of its own. Arithmetic over binders alone (`n + 1`, a `comptime
    /// for` variable's `paramfor_next_value` among them) the emitter builds
    /// from the expression's node. A lifted function's application is recorded
    /// only where the function is lifted ([`Self::lifted_application`]): the
    /// emitter lifts it from the node that carries it.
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
        let scalar = self
            .value_type(expression)
            .is_some_and(|ty| ty.is_int(self.ctx) || ty.is_bool(self.ctx));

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
            return self.applied_call(&construction);
        }
        if let Some(construction) = self.type_of_construction(expr) {
            return self.called_application(&construction);
        }
        self.applied_call(expr)
    }

    /// Whether `expr` calls an `@always_inline("builtin")` callable, every
    /// argument of the call a parameter expression.
    pub(super) fn applies_builtin(&self, expr: &Expr) -> bool {
        let builtin = |function: &ApplicableFunction| {
            function.inline == mojito_dialect::declaration::InlineLevel::Builtin
        };
        self.selected_application_of(expr, &builtin).is_some()
    }

    /// The application of the operator dunder call `expr`
    /// ([`Self::called_application`]), and whether it is the kept
    /// application of an `@always_inline("builtin")` callable whose body
    /// did not fold over the call's arguments
    /// ([`Self::fold_builtin_bodies`]). `None` for a call no compile-time
    /// call applies.
    pub(super) fn operator_application(&self, expr: &Expr) -> Option<(ParamExpr, bool)> {
        self.selected_call_folding(self.selected_application(expr)?)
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
            return Some(self.is_reflected_operator(&span));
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

    /// The application of `expr`, a call of an `@always_inline("builtin")`
    /// callable whose body folded ([`Self::called_application`]): that
    /// body's expression over the call's arguments, as upstream's parser
    /// folds an inline-builtin call where it builds it
    /// (`foldInlineBuiltinFunction`), whatever position spells the call.
    /// `None` for any other expression.
    pub(super) fn folded_builtin_application(&self, expr: &Expr) -> Option<ParamExpr> {
        if !matches!(
            expr.kind,
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
        ) {
            return None;
        }
        let folded_builtin = |function: &ApplicableFunction| {
            function.inline == mojito_dialect::declaration::InlineLevel::Builtin
                && function.folded_body.is_some()
        };
        self.selected_call(self.selected_application_of(expr, &folded_builtin)?)
    }

    /// Whether `expr` calls an `@always_inline("builtin")` callable whose
    /// body folded and holds a `comptime assert`
    /// ([`Self::fold_builtin_bodies`]), every argument of the call a
    /// parameter expression.
    pub(super) fn applies_folded_builtin(&self, expr: &Expr) -> bool {
        let folded_builtin = |function: &ApplicableFunction| {
            function.inline == mojito_dialect::declaration::InlineLevel::Builtin
                && function.folded_body.is_some()
                && function.assertions == BuiltinAssertions::Dropped
        };
        self.selected_application_of(expr, &folded_builtin)
            .is_some()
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
        let slot = self.asked(ty);
        let applied = slot.non_pointer_struct(self.ctx);
        let owner = match &applied {
            Some(applied) => applied.symbol.as_str(),
            None if slot.is_simd(self.ctx) => LangItem::Simd.linked(),
            None => return Ok(None),
        };
        let Some(conversion) = self.implicit_conversion_constructor(source, ty)? else {
            return Ok(None);
        };
        let Some(function) = self
            .listed_callee(&conversion.target)
            .filter(|function| function.constructs())
        else {
            return Err(TypeError::Unsupported(format!(
                "a parameter argument converted by '{}' is not supported yet: its \
                 parameter type is not one a compile-time call applies",
                conversion.target
            )));
        };
        if conversion.error.is_some() {
            return Err(TypeError::BadCall {
                func: conversion.target,
                reason: "cannot call raising function in type parameter".to_string(),
            });
        }
        // The constructor's own parameters lead, as the conversion solved
        // them from the source (`length` of `Array[Self.T, _]`), each
        // origin's `mut=` binder at the value its origin's source gives it,
        // and the argument builds at its parameter's type under them
        // (`IntLiteral[4]` for `value: IntLiteral`).
        let Some((decls, own_arguments)) = conversion_own_arguments(&conversion) else {
            return Ok(None);
        };
        let own = (!own_arguments.is_empty())
            .then(|| {
                SolvedTypes::of_instance(&self.seam, &decls, &own_arguments)
                    .map(|subst| (subst, DependentValues::own(&decls, &own_arguments)))
            })
            .transpose()?;
        let resolve = |declared: &Ty| match &own {
            Some((subst, values)) => self
                .resolve_dependent_ty(&subst.rebound(&self.seam, declared), values)
                .ok(),
            None => Some(declared.clone()),
        };
        let Some(argument) = resolve(&conversion.parameter).as_ref().and_then(argument) else {
            return Ok(None);
        };
        // A `ref` source is passed as the compile-time memory holding it.
        let by_reference = conversion.source_borrow.is_some();
        let argument = if by_reference {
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
        let instance = match conversion.borrowed_origin.filter(|_| by_reference) {
            Some(id) => match self.structs.get(template_name(owner)) {
                Some(info) => {
                    let origin = mojito_types::origin::Origin::Static;
                    let immutable = mojito_types::origin::Mutability::Immutable;
                    self.instance_with_origin(
                        info.params.decls(),
                        &conversion.constructed,
                        (id, &origin),
                        |decl| self.origin_mutability_slot(decl, &origin, Some(&immutable)),
                    )?
                }
                None => ty.clone(),
            },
            None => ty.clone(),
        };
        let mut arguments = match &own {
            Some(_) => {
                let Some(own) = self.own_parameter_arguments(&decls, &own_arguments, resolve)
                else {
                    return Ok(None);
                };
                own
            }
            None => Vec::new(),
        };
        arguments.push(argument);
        Ok(self.selected_call(Selected {
            function,
            instance: Some(instance),
            arguments,
            result: None,
            raises: false,
        }))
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
                || Ok(self.applied_closed(element.clone(), ty)),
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
            || self.asked(ty).is_nominal_string(self.ctx)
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
        let (found, ty) = (self.asked(found), self.asked(ty));
        (found.is_simd_length(self.ctx) && ty.is_int(self.ctx)).then(|| {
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
        (self.selected_call(selected), raising)
    }

    /// [`applicable_declarations`] of `stmts`, each callable as
    /// [`Self::applicable_functions`] holds it, its symbol published and its
    /// body folded so far.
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

    /// The symbol `declaration`'s entry names once its signature has
    /// registered ([`Self::publish_def_symbol`]).
    pub(super) fn listed_symbol(&self, declaration: &ApplicableDeclaration<'_>) -> Option<String> {
        declaration.function.symbol.clone().or_else(|| {
            self.applicable_functions
                .get(&declaration.name)?
                .iter()
                .find(|function| {
                    function.site.is_some() && function.site == declaration.function.site
                })?
                .symbol
                .clone()
        })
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

    /// Name the entry listed for module `def` `statement` by `symbol`, the
    /// one its registered signature spells, as upstream names a declaration
    /// from its resolved signature.
    pub(super) fn publish_def_symbol(&mut self, statement: &Stmt, symbol: &str) {
        if let Some(entry) = self.listed_def_entry(statement) {
            entry.symbol = Some(symbol.to_string());
        }
    }

    /// [`Self::publish_def_symbol`] for method `m`, the `method`-th of
    /// struct `declaration`.
    pub(super) fn publish_method_symbol(
        &mut self,
        declaration: &super::StructDeclaration<'_>,
        method: usize,
        m: &mojito_ast::ast::Method,
        symbol: &str,
    ) {
        if let Some(entry) = self.listed_method_entry(declaration, method, m) {
            entry.symbol = Some(symbol.to_string());
        }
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

    /// The callable a compile-time call applies, the struct instance a
    /// static method is called on, or a method's receiver and its type,
    /// and the parameter expressions of its arguments: the call its check
    /// bound ([`Self::contract_selection`]). `Self(...)` in a struct's
    /// member is the construction of the instance `Self` is bound to, the
    /// struct over its own parameters, and a slice subscript is its
    /// receiver's `__getitem__` of the construction its slice literal is
    /// spelled as ([`Self::spelled_construction`]), selected inside an
    /// evaluation.
    fn selected_application(&self, expr: &Expr) -> Option<Selected<'_>> {
        self.selected_application_of(expr, &|_| true)
    }

    /// [`Self::selected_application`] of a call whose callee `admits`. The
    /// callee is asked before the arguments are built: a caller that wants
    /// builtin callables alone would otherwise build every other call's
    /// arguments for nothing, which costs a nest of calls time exponential
    /// in its depth.
    fn selected_application_of(
        &self,
        expr: &Expr,
        admits: &dyn Fn(&ApplicableFunction) -> bool,
    ) -> Option<Selected<'_>> {
        match &expr.kind {
            ExprKind::Index { index, .. } if index.is_slice_literal() => {
                self.evaluating(|| self.selection_at(expr, admits))
            }
            _ => self.selection_at(expr, admits),
        }
    }

    /// The application of `expr` ([`Self::called_application`]).
    pub(super) fn applied_call(&self, expr: &Expr) -> Option<ParamExpr> {
        self.selected_call(self.selected_application(expr)?)
    }

    /// [`Self::selected_application`]'s selection: the call's receiver and
    /// instance and its arguments as it spells them, applied as its check
    /// bound it.
    fn selection_at(
        &self,
        expr: &Expr,
        admits: &dyn Fn(&ApplicableFunction) -> bool,
    ) -> Option<Selected<'_>> {
        let slice_spelling: Vec<Expr>;
        let index_args: Vec<Expr>;
        let no_kwargs: Vec<mojito_ast::ast::KwArg> = Vec::new();
        let (instance, receiver, args, kwargs) = match &expr.kind {
            // A slice subscript (`c[:2]`) is `c.__getitem__` of the
            // initializer call its slice literal emits.
            ExprKind::Index { object, index } if index.is_slice_literal() => {
                let (_, instance, receiver) = self.applied_receiver(object, "__getitem__")?;
                self.run_time_type(expr)?;
                slice_spelling = vec![self.spelled_construction(index)?];
                (Some(instance), receiver, &slice_spelling, &no_kwargs)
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
                let (_, instance, receiver) = self.applied_receiver(object, method)?;
                // The pin's `Array` constant subscript is `__getitem_param__`,
                // which the bundled `Array` lacks.
                if self.instance_template(&instance).as_deref() == Some(LangItem::Array.linked()) {
                    return None;
                }
                index_args = match getter {
                    super::indexing::SubscriptGetter::Param => Vec::new(),
                    super::indexing::SubscriptGetter::Call => vec![(**index).clone()],
                };
                (Some(instance), receiver, &index_args, &no_kwargs)
            }
            // An initializer called by name (`S[2].__init__[3, 0]()`).
            ExprKind::Invoke {
                callee,
                args,
                kwargs,
                ..
            } if let ExprKind::Member { object, field } = &callee.kind
                && field == "__init__"
                && let Some(name) = match &object.kind {
                    ExprKind::Identifier(name) => Some(name.as_str()),
                    _ => object.bracket_application().map(|(name, _)| name),
                }
                && !self.binds(name)
                && self.structs.contains_key(name) =>
            {
                (None, None, args, kwargs)
            }
            ExprKind::Call {
                name, args, kwargs, ..
            } if name == "Self" && !self.binds("Self") => {
                self.self_struct_owner()?;
                (Some(self.self_type()?.clone()), None, args, kwargs)
            }
            // A local of the name shadows the module function, but a
            // nested `def` that captures nothing is applied as its generator.
            ExprKind::Call {
                name, args, kwargs, ..
            } if self.binding_scope(name).is_none_or(|scope| scope == 0)
                || self.nested_application(name).is_some() =>
            {
                (None, None, args, kwargs)
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } => {
                let (_, instance, receiver) = self.applied_receiver(object, method)?;
                (Some(instance), receiver, args, kwargs)
            }
            // A method given its own compile-time arguments (`S.t[n]()`,
            // `l.scaled[2]()`).
            ExprKind::Invoke {
                callee,
                args,
                kwargs,
                ..
            } => {
                let ExprKind::Member { object, field } = &callee.kind else {
                    return None;
                };
                let (_, instance, receiver) = self.applied_receiver(object, field)?;
                (Some(instance), receiver, args, kwargs)
            }
            _ => return None,
        };
        // A call the check bound is the application of its contract, as
        // upstream wraps the call it already bound in `#pop.apply`.
        let contract = self.checked_contract(expr)?;
        let function = self.listed_callee(&contract.target)?;
        if !admits(function) {
            return None;
        }
        // A literal receiver whose own dunder takes no operand was
        // materialized to its default type, whose dunder the check bound
        // (`10 % n` is `Int(10).__mod__(n)`), as `infer_operator_call` types it.
        let (instance, receiver) = match (instance, receiver) {
            (Some(literal), Some(receiver))
                if self.asked(&literal).is_numeric_literal(self.ctx)
                    && mojito_symbol::symbol::split_method_symbol(&contract.target)
                        .is_some_and(|(owner, _)| {
                            self.instance_template(&literal).as_deref() != Some(owner)
                        }) =>
            {
                let materialized = mojito_types::types::default_literal(&literal);
                let converted = self.applied_value(receiver, &materialized)?;
                (Some(materialized), Some(converted))
            }
            pair => pair,
        };
        self.contract_selection(
            &contract,
            instance.as_ref(),
            receiver.as_ref(),
            args,
            kwargs,
        )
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
        let function = self.listed_callee(&contract.target)?;
        let constructed = function.constructs().then(|| contract.result_ty.clone());
        let instance = constructed.as_ref().or(instance);
        if function.takes_self() != receiver.is_some()
            || (function.on_instance && instance.is_none())
        {
            return None;
        }
        // The application binds every binder but an origin, each origin's
        // `mut=` binder at the value the call solved it to, as upstream's
        // binds the whole list.
        let declared = &contract.param_decls;
        let (decls, own): (Vec<ParamDecl>, Vec<TyArg>) =
            ParamDecl::aligned_pairs(declared, &contract.instantiated_args)
                .filter(|(decl, _)| !decl.is_origin())
                .map(|(decl, argument)| (decl.clone(), argument.clone()))
                .unzip();
        if decls.len() != ParamDecl::instance_binders(declared).count() {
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
        let subst = SolvedTypes::of_instance(&self.seam, &decls, &own).ok()?;
        let values = DependentValues::own(&decls, &own);
        let resolve = |ty: &Ty| {
            self.resolve_dependent_ty(&subst.rebound(&self.seam, &at_owner(ty)), &values)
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
        let (slotted, run) = contract
            .arguments
            .split_at_checked(function.defaults.len())?;
        let mut applied_params = Vec::with_capacity(slotted.len());
        for (argument, default) in slotted.iter().zip(&function.defaults) {
            let ty = &argument.parameter_ty;
            let value = match supplied(argument.source) {
                Some(expression) => {
                    let compiled = self.compiled_call_argument(expression)?;
                    match self.display_application(expression, Some(ty)) {
                        Some(applied) => applied.ok()?,
                        None => self.applied_value(compiled, ty)?,
                    }
                }
                None => self.applied_default(default.as_ref()?, ty)?,
            };
            applied_params.push(if argument.requires_place {
                self.param_context.store_to_mem(&value).ok()?
            } else {
                value
            });
        }
        // The collector's run sits at its position, flat, each argument at
        // its own element's type: a collector typed by the callable's own
        // type pack (`*args: *Ts`) takes each at its element of the pack
        // the call bound.
        if !run.is_empty() && function.collector.is_none() {
            return None;
        }
        let applied_run = run
            .iter()
            .enumerate()
            .map(|(position, argument)| match argument.source {
                CheckedCallArgumentSource::Positional(index) => {
                    let ty = match self
                        .asked(&argument.parameter_ty)
                        .runtime_pack_elements(self.ctx)
                    {
                        Some(elements) => self.held_type(*elements.get(position)?).ok()?,
                        None => argument.parameter_ty.clone(),
                    };
                    self.applied_value(self.compiled_call_argument(args.get(index)?)?, &ty)
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let run_at = function.collector.unwrap_or(applied_params.len());
        let after = applied_params.split_off(run_at.min(applied_params.len()));
        arguments.extend(applied_params);
        arguments.extend(applied_run);
        arguments.extend(after);
        // The application's arguments live in compile-time memory, so a
        // result whose origin names a place of the call site (a slice's
        // `Span` of its receiver) names that memory's instead, as the pin's
        // application of a `store_to_mem` argument does.
        let result = mojito_types::types::map_origins(
            &contract.reference_result.as_ref().map_or_else(
                || contract.result_ty.clone(),
                |reference| reference.referent.clone(),
            ),
            &|origin| {
                if names_place(origin) {
                    mojito_types::origin::Origin::Static
                } else {
                    origin.clone()
                }
            },
        );
        Some(Selected {
            function,
            instance: instance.cloned(),
            arguments,
            result: Some(result),
            raises: contract.raises.is_some(),
        })
    }

    /// The entry whose symbol is `target`: listed under its struct for an
    /// initializer, under `Struct.method` for a method, and under its own
    /// name for a function, a capture-free nested `def` listed under its
    /// binding ([`Self::list_nested_application`]), or a package
    /// callable's ([`Self::imported_applicable`]).
    fn listed_callee(&self, target: &str) -> Option<&ApplicableFunction> {
        let base = overload_base(target);
        let member = mojito_symbol::symbol::split_method_symbol(base).map(listed_member);
        let named = |function: &&ApplicableFunction| function.symbol() == Some(target);
        member
            .into_iter()
            .chain(std::iter::once(base.to_string()))
            .find_map(|listed| self.applicable_functions.get(&listed)?.iter().find(named))
            .or_else(|| self.nested_applications.values().flatten().find(named))
            .or_else(|| self.imported_applicable(target))
    }

    /// Every overload a compile-time call spelling `name` may apply (`f`,
    /// `S.f`, `S` for its initializers): the module's own listed under it,
    /// else the package's callables of that family
    /// ([`Self::imported_applicable`]).
    pub(super) fn listed_overloads(&self, name: &str) -> Vec<&ApplicableFunction> {
        if let Some(own) = self.applicable_functions.get(name) {
            return own.iter().collect();
        }
        let Some((interfaces, _)) = self.installed.as_ref() else {
            return Vec::new();
        };
        let symbols = match self.imported_families.get(name) {
            Some(symbols) => symbols,
            None => self
                .imported_families
                .insert(name.to_string(), interfaces.family_symbols(name)),
        };
        symbols
            .iter()
            .filter_map(|symbol| self.imported_applicable(symbol))
            .collect()
    }

    /// The entry of the package callable `symbol`, built from its lowered
    /// declaration and its packaged fold on first use
    /// ([`ApplicableFunction::imported`]). `None` for a symbol the package
    /// does not declare, or a callable no compile-time call can pass its
    /// arguments.
    pub(super) fn imported_applicable(&self, symbol: &str) -> Option<&ApplicableFunction> {
        if let Some(entry) = self.imported_applicables.get(symbol) {
            return entry.as_ref();
        }
        let entry = self.installed.as_ref().and_then(|(interfaces, _)| {
            let declaration = interfaces.function_declaration(symbol)?;
            let method = mojito_symbol::symbol::split_method_symbol(overload_base(symbol))
                .and_then(|(owner, method)| {
                    Some((method, !self.structs.get(owner)?.params.decls().is_empty()))
                });
            ApplicableFunction::imported(declaration, method, self.folded_builtins.get(symbol))
        });
        self.imported_applicables
            .insert(symbol.to_string(), Box::new(entry))
            .as_ref()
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

    /// The type `expr` has as a run-time expression, which a compile-time
    /// binding of a call takes from the call's result, as upstream types
    /// `comptime L = f(x)` by `f`'s result type whatever `f(x)` folds to.
    /// `None` when that typing fails, or while it is under way.
    pub(super) fn run_time_result_type(&self, expr: &Expr) -> Option<Ty> {
        let span = expr.source_span();
        if !self.instance_inferences.borrow_mut().insert(span.clone()) {
            return None;
        }
        let typed = self.run_time_typing(expr);
        self.instance_inferences.borrow_mut().remove(&span);
        typed.ok().map(|typed| typed.ty)
    }

    /// The struct `expr`'s run-time construction builds, as its run-time
    /// typing infers it (`Box[Int]` for `Box(5)`). `None` while that typing
    /// is under way, which asks for no application of `expr` itself.
    fn run_time_type(&self, expr: &Expr) -> Option<Ty> {
        self.run_time_result_type(expr).filter(|ty| {
            let ty = self.asked(ty);
            ty.non_pointer_struct(self.ctx).is_some() || ty.is_numeric_literal(self.ctx)
        })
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
                contract: self.recorded_contract(expr),
                reflected: self.is_reflected_operator(&expr.source_span()),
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
        let instance = self.asked(ty);
        let applied = instance.non_pointer_struct(self.ctx)?;
        let name = applied.symbol.as_str();
        let instance_args = &self.seam.arguments(&applied.args).ok()?;
        let symbol = if list {
            self.literal_constructor(ty, mojito_symbol::symbol::is_list_literal_constructor)?
                .0
        } else {
            instance.tuple_elements(self.ctx)?;
            self.collector_constructor(name)?
        };
        let name = template_name(name).to_string();
        let function = self
            .listed_callee(&symbol)
            .filter(|function| function.constructs());
        let (Some(function), Some(info)) = (function, self.structs.get(name.as_str())) else {
            return Some(Err(TypeError::Unsupported(format!(
                "a display whose literal constructor '{symbol}' no compile-time call applies"
            ))));
        };
        // The constructor's registered signature: its own parameters, its
        // collector's element, and its marker parameters.
        let self_ty = self.self_instance_ty(&name);
        let signature = info.methods.get("__init__").and_then(|sigs| {
            sigs.iter()
                .find(|sig| method_lowered_name(&name, "__init__", sig, self_ty.as_ref()) == symbol)
        });
        let Some((signature, collected)) =
            signature.and_then(|sig| Some((sig, sig.variadic.as_ref()?)))
        else {
            return Some(Err(TypeError::Unsupported(format!(
                "a display whose literal constructor '{symbol}' takes no positional collector"
            ))));
        };
        if signature
            .names
            .iter()
            .any(|param| param != "__list_literal__")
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
        let declared = self.substitute_variadic_at(collected.ty(), info, instance_args);
        let element_types = match self.asked(&declared).runtime_pack_elements(self.ctx) {
            Some(elements) => match elements
                .into_iter()
                .map(|element| self.held_type(element))
                .collect::<Result<_, _>>()
            {
                Ok(elements) => elements,
                Err(error) => return Some(Err(error)),
            },
            None => vec![declared; count],
        };
        let length = instance.array_parts(self.ctx).map(|(_, length)| length);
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
            let mut arguments = Vec::with_capacity(own.len() + count + signature.params.len());
            for marker in &signature.params {
                let marker = self.substitute_at(marker.ty(), info, instance_args);
                let Some(marker) = self.applied_closed(CtValue::None, &marker) else {
                    return Ok(None);
                };
                arguments.push(marker);
            }
            let run_at = function.collector.unwrap_or(0).min(arguments.len());
            arguments.splice(run_at..run_at, run);
            arguments.splice(0..0, own);
            Ok(self.selected_call(Selected {
                function,
                instance: function.on_instance.then(|| ty.clone()),
                arguments,
                result: Some(ty.clone()),
                raises: function.raises,
            }))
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
        signature: &super::MethodSig,
        ty: &Ty,
    ) -> Option<Result<Vec<ParamExpr>, ()>> {
        // An origin's `mut=` binder, which an application binds, takes its
        // value from a place no display lends.
        if ParamDecl::mutability_binders(signature.declared.decls())
            .next()
            .is_some()
        {
            return None;
        }
        let decls: Vec<ParamDecl> = ParamDecl::argument_binders(signature.declared.decls())
            .cloned()
            .collect();
        if decls.is_empty() {
            return Some(Ok(Vec::new()));
        }
        let Some(bound) =
            self.refined_self_binding(name, &decls, signature.refined_self.as_ref()?.ty(), ty)
        else {
            return Some(Err(()));
        };
        let values = DependentValues::own(&decls, &bound.arguments);
        let resolve = |ty: &Ty| {
            self.resolve_dependent_ty(&bound.subst.rebound(&self.seam, ty), &values)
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
                self.ct_value_ty(value, self.asked(&Ty::none()))
                    .and_then(|ty| self.seam.ty(ty.default_literal(self.ctx)).ok())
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
        let function = self
            .listed_callee(function)
            .filter(|function| !function.constructs())?;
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
            Some(instance) if function.constructs() => Some(instance.clone()),
            _ => result,
        }
        .filter(|ty| {
            let ty = self.asked(ty);
            self.applies_to(ty)
                || ty.isa::<StringType>(self.ctx)
                || ty.storage_slots(self.ctx).is_some()
                || ty.isa::<ParamListType>(self.ctx)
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
            let reference = self
                .seam
                .reference_ty(&mojito_types::origin::RefTy {
                    referent: result,
                    origin: mojito_types::origin::Origin::Static,
                    mutability: mojito_types::origin::Mutability::Immutable,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                })
                .ok()?;
            let application = self.param_context.apply(
                function.symbol()?,
                &applied,
                mojito_types::param_expr::MetaTy::value(reference),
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
                function.inline == mojito_dialect::declaration::InlineLevel::Builtin,
            )),
            BuiltinFold::Unbound => None,
        }
    }

    /// Whether a compile-time call of the result type `ty` is an application
    /// the elaborator runs and materializes: a vector, a struct that is no
    /// pointer, `None`, a builtin scalar, or an attribute.
    fn applies_to(&self, ty: AstType) -> bool {
        let ctx = self.ctx;
        ty.is_simd(ctx)
            || ty.non_pointer_struct(ctx).is_some()
            || ty.isa::<NoneType>(ctx)
            || ty.isa::<IndexType>(ctx)
            || ty.isa::<IntegerType>(ctx)
            || ty.isa::<DTypeType>(ctx)
            || ty.isa::<DeferredType>(ctx)
            || ty.isa::<TargetType>(ctx)
    }

    /// The name the struct `instance` applies was declared under.
    fn instance_template(&self, instance: &Ty) -> Option<String> {
        self.asked(instance)
            .non_pointer_struct(self.ctx)
            .map(|applied| template_name(&applied.symbol).to_string())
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
                        !self.reads_rebound_binder(folded, decls, instance_args)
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
        let (ctx, received) = (self.ctx, self.asked(&instance));
        let owner = if received.is_int_literal(ctx) {
            LangItem::IntLiteral.linked().to_string()
        } else if received.is_float_literal(ctx) {
            LangItem::FloatLiteral.linked().to_string()
        } else if received.is_simd(ctx) {
            LangItem::Simd.linked().to_string()
        } else {
            self.instance_template(&instance)?
        };
        let name = format!("{owner}.{method}");
        self.listed_overloads(&name)
            .into_iter()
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

    /// The struct whose static method `method` a call on `object` names
    /// (`S.f(n)`, `G[n].f()`, `Self.f()`), with the instance `object`
    /// spells; `None` for a receiver that is a value, or a struct with no
    /// applicable `method`.
    pub(super) fn applied_owner(&self, object: &Expr, method: &str) -> Option<(String, Ty)> {
        let applicable = |owner: &str| {
            !self
                .listed_overloads(&format!("{owner}.{method}"))
                .is_empty()
        };
        let named = |name: &str, args: Vec<ParamArg>| {
            (self.binding_scope(name).is_none() && applicable(name))
                .then(|| self.applied_type(name, &args).ok().map(|(ty, _)| ty))
                .flatten()
        };
        let instance = match &object.kind {
            ExprKind::Identifier(name) if name == "Self" => {
                self.self_type().cloned().filter(|ty| {
                    self.instance_template(ty)
                        .is_some_and(|owner| applicable(&owner))
                })
            }
            ExprKind::Identifier(name) => named(name, Vec::new()),
            _ if let Some((name, args)) = object.bracket_application() => {
                named(name, args.into_owned())
            }
            _ => None,
        }?;
        self.instance_template(&instance)
            .map(|owner| (owner, instance))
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
                        argument.value_expr()?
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
                        let element = self.asked(ty).param_list_element(self.ctx)?;
                        let element = resolve(&self.held_type(element).ok()?)?;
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
    fn applied_default(&self, default: &ListedDefault, ty: &Ty) -> Option<ParamExpr> {
        let default = match default {
            ListedDefault::Spelled(default) => default,
            ListedDefault::Declared(value) => return self.applied_closed(value.clone(), ty),
        };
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
            // A lane attribute is a value of the `!kgen.simd` storage it
            // types (a `ref` argument's `x_is_mut`).
            closed @ CtValue::Simd { .. } if self.asked(ty).storage_slots(self.ctx).is_some() => {
                self.param_context.constant_as(closed.clone(), ty).ok()
            }
            closed => closed
                .clone()
                .materialize_as(ty)
                .and_then(|closed| self.param_context.constant(closed).ok()),
        };
        if let Some(argument) = argument.filter(|argument| argument.meta().is_value_of(ty)) {
            return Some(argument);
        }
        let source = self
            .ct_value_ty(&value, self.asked(ty))
            .and_then(|source| self.seam.ty(source).ok())
            .filter(|source| source != ty)?;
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
        if argument.meta().is_value_of(ty) {
            return Some(argument);
        }
        let source = argument
            .meta()
            .value_ty()
            .or_else(|| self.held_type(self.type_pack_list_ty(&argument)?).ok())
            .filter(|source| source != ty)?;
        self.implicit_parameter_application(&source, ty, |slot| {
            self.applied_residual(argument.clone(), slot)
        })
        .ok()
        .flatten()
    }

    /// The application of the function the emitter lifts for `expr`, an
    /// expression of a body of type `ty` that reads `names`: one function per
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
            // A binder the result's type names (an origin's `mut=` binder
            // its `Origin` value carries) is one the function is over.
            let result = self.asked(&ty);
            read.extend(
                binders
                    .iter()
                    .filter_map(ParamExpr::as_decl_ref)
                    .filter(|candidate| result.names_binder(self.ctx, &candidate.id))
                    .map(|candidate| candidate.id.clone()),
            );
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
                                    && self.meta_names_binder(kept.meta(), &candidate.id)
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
                    && known.application.meta().is_value_of(&ty)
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
            if let Some(type_parameter) = self.lookup_tparam(name) {
                read.insert(self.type_binder(self.asked(&type_parameter))?.id);
                continue;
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
                            typed |= !self.read_type_binder(embedded, &mut read);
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
                    if !self.read_type_binder(&subject, &mut read) {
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
    /// application it denotes (`NodeFacts::lifted_application`), which the
    /// seal makes the outermost parameter constant over the expression's
    /// own op and implicit operations, as upstream's `kgen.param.constant`
    /// of a `#pop.apply` ([`mojito_checked::checked::CheckedOp::ParamConstant`]'s
    /// `lifted`). An expression the check compiled to a parameter constant
    /// of the application's type is that one constant, as upstream emits
    /// it: a lift over it would return the constant it wraps. A module
    /// constant's lifted function still lifts, as every read of the
    /// constant names it, and so does an application of another type, the
    /// value of an implicit operation over the constant (a truthiness
    /// test's `Bool`).
    pub(super) fn record_lifted_applications(&self) {
        // A lifted application no node holds was built inside an
        // enclosing application, whose attribute already folds it.
        for (span, application) in self
            .lifted_expressions
            .borrow()
            .iter()
            .filter(|(span, _)| self.emitter.borrow().holds(span))
        {
            let constant = self
                .fact(span, |facts| facts.param_constant().map(|(value, _)| value))
                .is_some_and(|value| {
                    value.meta() == application.meta() && !names_module_constant(application)
                });
            if !constant {
                self.record_at(span.clone()).lifted_application =
                    Some(Box::new(application.clone()));
            }
        }
    }

    /// Whether `element` is a nominal `Tuple`, or a non-generic fieldwise
    /// struct, whose elements or fields are numbers, booleans, strings, or
    /// such aggregates: a parameter value a loop binder holds, which a
    /// backend materializes as a closed constant, or constructs where a
    /// string leaf makes it no constant.
    fn parameter_aggregate_element(&self, element: AstType) -> bool {
        let ctx = self.ctx;
        let leaf = |ty: AstType| {
            is_display_scalar(ctx, ty)
                || ty.is_string_literal(ctx)
                || ty.is_numeric_literal(ctx)
                || self.parameter_aggregate_element(ty)
        };
        if let Some(elements) = element.tuple_elements(ctx) {
            return !elements.is_empty() && elements.into_iter().all(leaf);
        }
        element.non_pointer_struct(ctx).is_some_and(|applied| {
            applied.args.is_empty()
                && self.structs.get(&applied.symbol).is_some_and(|info| {
                    info.fieldwise_init
                        && info.decls().is_empty()
                        && !info.fields.is_empty()
                        && info.fields.iter().all(|(_, ty)| leaf(ty.handle()))
                })
        })
    }

    /// Whether `iter` is a display the elaborator evaluates per instance
    /// when the check does not close it: a collection display of scalars
    /// ([`evaluated_display`]), or a list display of parameter aggregates
    /// ([`Self::parameter_aggregate_element`]).
    fn evaluated_display(&self, iter: &Expr, element: AstType) -> bool {
        evaluated_display(self.ctx, iter, element)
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

    /// Whether the typing of a module constant's initializer `value` lifts
    /// it as one compile-time application, which binds the constant
    /// ([`Self::requested_binding`]): a collection display or a dictionary
    /// or set constructor call ([`super::lifts_comptime_value`]), or, when
    /// the one builder does not fold it closed, a callable it applies
    /// ([`super::applies_callable`]), a module constant bound to an
    /// application it reads ([`Self::reads_applied_constant`]), or a builtin
    /// function it calls (`max(3, 4)`). A value with no run-time form
    /// ([`Self::binds_compile_time_only`]) lifts nothing. It asks the
    /// declarations registered where the constant is typed, so one spelling
    /// decides alike in the library and in an importer.
    pub(super) fn lifts_module_constant(&self, value: &Expr) -> bool {
        !self.binds_compile_time_only(value)
            && (super::lifts_comptime_value(value, self)
                || ((super::applies_callable(value, self)
                    || self.reads_applied_constant(value)
                    || self.calls_builtin_function(value))
                    && self.closed_module_constant(value).is_none()))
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
                    .is_ok_and(|built| built.meta().is_type()))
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
    /// (a type argument, a `comptime if` condition), as upstream's `comptime`
    /// alias does. A type alias records no statement binding, so the emitter
    /// gives it no runtime form. Returns `false` when the binding is not
    /// symbolic, or when the ordinary binding path still types its runtime
    /// reads. The rejection of a `comptime` declaration whose annotation names
    /// a value type and whose initializer is a type (`comptime x: Int = T`),
    /// as [`Self::type_value_mismatch`] reports it. `None` when the annotation
    /// admits a type or the initializer is not one.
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
        self.type_value_mismatch(self.asked(&operand), expected.handle())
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
        Some(self.metatype_conversion(self.value_type(&built)?, &bounds))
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
        Some(self.metatype_conversion(self.value_type(&built)?, bounds))
    }

    /// The rejection of the type `ty` bound where a value of `expected` is
    /// declared: upstream converts the type's metatype to `expected`, and a
    /// type binder's metatype (its trait bound) or a struct's
    /// (`AnyStruct[S]`) converts to no value type. `None` when `expected`
    /// is itself a type of types.
    pub(super) fn type_value_mismatch(&self, ty: AstType, expected: AstType) -> Option<TypeError> {
        if admits_type(self.ctx, expected) {
            return None;
        }
        let ty = self.opaque_element(ty).unwrap_or(ty);
        if ty.type_binder(self.ctx).is_none() && ty.is_equal_canon(self.ctx, expected) {
            return Some(TypeError::TypeAsInstance(self.spelled_type(ty)));
        }
        Some(TypeError::MetatypeConversion {
            found: self.spelled_type(self.metatype_of(ty)),
            expected: self.spelled_type(expected),
        })
    }

    /// `ty` as a diagnostic spells it.
    fn spelled_type(&self, ty: AstType) -> String {
        ty.display(self.printer()).to_string()
    }

    /// The metatype of the type `ty` read as a value, as upstream types the
    /// reference: a type binder's is its trait bound (`AnyType` when
    /// unbounded), any other type's its `AnyStruct`.
    pub(super) fn metatype_of(&self, ty: AstType) -> AstType {
        ty.type_binder_bounds(self.ctx).map_or_else(
            || AstType(MetaType::get(self.ctx, ty.0).into()),
            |bounds| self.binder_trait_type(&bounds),
        )
    }

    /// The trait type that is the metatype of a type binder bounded by
    /// `bounds`.
    pub(super) fn binder_trait_type(&self, bounds: &[String]) -> AstType {
        AstType(TraitType::get(self.ctx, self.binder_metatype_traits(bounds)).into())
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
            let found = self.member_value_type(value).map(|ty| self.asked(&ty));
            self.check_raw_list_annotation(name, annotation, found)?;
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
            && self
                .value_type(&generator)
                .is_some_and(|ty| ty.value_generator(self.ctx).is_some())
        {
            if let Some(annotation) = annotation {
                let expected = self
                    .resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?;
                let found = generator.meta().to_string();
                if !generator
                    .meta()
                    .is_generator_of(&MetaTy::value(expected.ty().clone()))
                {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.handle().display(self.printer()).to_string(),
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
            // An alias of a display binding (`comptime A = L`) is another name
            // of that binding: it denotes the same sequence, and the emitter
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
                    .resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?
                    .into_ty();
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
                let slot = self.asked(&expected);
                if &expected != found && !(slot.is_int(self.ctx) || slot.is_bool(self.ctx)) {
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
            // The binding is typed by its initializer, typed where a
            // compile-time position reads it (a call's result type), or by
            // its annotation, as upstream types an alias.
            let list_ty = if matches!(
                expression.meta(),
                mojito_types::param_expr::MetaTy::ParamList(_)
            ) {
                let found = {
                    let _position = self.comptime_position();
                    self.evaluating(|| self.infer(value)).ok()
                }
                .map(|ty| self.asked(&ty))
                .filter(|ty| ty.isa::<ParamListType>(self.ctx));
                self.check_raw_list_annotation(name, annotation, found)?
                    .map(|ty| self.held_type(ty).and_then(|ty| self.table_type(ty)))
                    .transpose()?
            } else {
                None
            };
            if let Some(scope) = self.local_comptime_parameters.last_mut() {
                scope.insert(name.to_string(), (level, expression));
            }
            if let (Some(ty), Some(scope)) = (list_ty, self.local_comptime_list_types.last_mut()) {
                scope.insert(name.to_string(), ty);
            }
            if raw_list {
                return Ok(true);
            }
        }
        if let Some((element, ty)) = self.evaluated_display_binding(value, annotation) {
            // The name is typed for the compile-time expressions that read
            // it, and its statement binding is the one a lifted function
            // binds the display to.
            self.declare_immutable(name, ty.clone())?;
            self.record_statement_binding(stmt, name);
            let display = self.record_display_binding(stmt, name, value, &element, ty)?;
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
        // A closed binding is the application it requests, else the constant
        // it builds to (`comptime s = "Lo"`). An annotation that holds it as a
        // constant of its own type (`comptime n: Int = 1`) binds that
        // constant, which the emitter reads off the initializer; any other
        // annotation converts it.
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
                        .applied_closed(closed.as_constant()?.clone(), expected.ty())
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
            .filter(|expected| expected.handle().non_pointer_struct(self.ctx).is_some())?;
        let compiled = self.compile_dependent_ct_expr(value).ok()?;
        self.converted_parameter_value(value, &compiled, expected.ty())
    }

    /// The conversion of a value of type `found` to the metatype of types
    /// bounded by `bounds`, which never succeeds.
    fn metatype_conversion(&self, found: AstType, bounds: &[String]) -> TypeError {
        TypeError::MetatypeConversion {
            found: self.spelled_type(found),
            expected: self.spelled_type(self.binder_trait_type(bounds)),
        }
    }

    /// Require a raw list binding's annotation, if any, to accept the
    /// list's type `found` (`comptime raw: _MLIR.KGENParamListType[Int] =
    /// ParameterList.of[4, 5].values`), and answer the binding's type: the
    /// annotation's where one is spelled, else `found`.
    fn check_raw_list_annotation(
        &self,
        name: &str,
        annotation: Option<&Expr>,
        found: Option<AstType>,
    ) -> Result<Option<AstType>, TypeError> {
        let (Some(annotation), Some(found)) = (annotation, found) else {
            return Ok(found);
        };
        let expected =
            self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)?;
        if self.coerces_by_origins(&self.held_type(found)?, expected.ty())
            || self.param_list_converts(found, expected.handle())
        {
            return Ok(Some(expected.handle()));
        }
        Err(TypeError::TypeMismatch {
            expected: self.spelled_type(expected.handle()),
            found: self.spelled_type(found),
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
        if self.coerces_by_origins(&found, expected.ty()) {
            return Ok(());
        }
        Err(TypeError::TypeMismatch {
            expected: expected.handle().display(self.printer()).to_string(),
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
        if !self.binds_compile_time_only(value) {
            return Ok(false);
        }
        if matches!(self.type_list_operand(value), Ok(Some(_))) {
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

    /// Whether a binder-free `comptime` initializer `value` is a value
    /// with no run-time form, which its binding keeps as written
    /// ([`Self::bind_compile_time_only_value`]): a type list, a reflection
    /// handle or list, a literal value's read, an attribute it builds, or
    /// a raw parameter list. A handle binds as written: a bad selection
    /// (`reflect[P].field["missing"]`) is reported where it is read, as
    /// the pin runs an unread binding.
    fn binds_compile_time_only(&self, value: &Expr) -> bool {
        matches!(self.type_list_operand(value), Ok(Some(_)))
            || super::reflection::spells_reflection_handle(value)
            || matches!(self.reflection_handle(value), Ok(Some(_)))
            || matches!(self.reflection_list(value), Ok(Some(_)))
            || self.reads_literal_value(value)
            || self.builds_attribute(value)
            || self.reads_raw_list(value)
    }

    /// The application a local `comptime` binding of a body denotes when its
    /// initializer applies a callable at a type no parameter expression spells
    /// (`comptime s = label(3)`, a `String`): the function the emitter lifts
    /// for it, at the initializer's own type, which the elaborator demands and
    /// runs once per instance. A module constant is one when its typing lifts
    /// it ([`Self::lifts_module_constant`]), and a local dictionary or set
    /// constructor call is one too ([`super::lifts_comptime_value`]). `None`
    /// for any other initializer.
    fn requested_binding(
        &self,
        value: &Expr,
        scope: ConstantScope<'_>,
    ) -> Result<Option<ParamExpr>, TypeError> {
        let (lifted, annotation) = match scope {
            ConstantScope::Module(annotation) => (self.lifts_module_constant(value), annotation),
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
            return Err(raising_initializer());
        }
        if !self.reads_compile_time_alone(value) {
            return Err(self.dynamic_value_error(value, "comptime initializer"));
        }
        // A raising operation anywhere in it (`{"a": 1}["a"]`) is the
        // pin's rejection too.
        let (ty, raised) = self.observing_raises(|| {
            let _position = self.comptime_position();
            match &expected {
                Some(expected) => self.infer_with_expected(value, expected.ty(), true),
                None => self.infer(value),
            }
        });
        if raised || matches!(ty, Err(TypeError::UnhandledRaise(_))) {
            return Err(raising_initializer());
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
            checker: &'c Checker<'c>,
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

    /// Whether `value` reads an element of a `comptime` binding of an
    /// application, local or module (`L[0]` over
    /// `comptime L = [mk(3), mk(4)]`). A slice subscript (`c[1:]`) is its
    /// getter's application ([`Self::selected_application`]).
    fn subscripts_application(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Index { object, index }
        if !index.is_slice_literal() && matches!(&object.kind, ExprKind::Identifier(name)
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

    /// Whether `value` reads a module constant bound to an application
    /// (`comptime Y = XS[1]` over `comptime XS = [1, twice(3)]`), which its
    /// read evaluates. A closed constant is an attribute, which applies
    /// nothing.
    fn reads_applied_constant(&self, value: &Expr) -> bool {
        names_read(value).iter().any(|name| {
            self.binding_scope(name) == Some(0)
                && self.module_constant_value(name).is_some_and(|expression| {
                    matches!(
                        expression.kind(),
                        mojito_types::param_expr::ParamKind::Apply { .. }
                    )
                })
        })
    }

    /// `application`, the function lifted for the module constant `name`'s
    /// initializer `value`, renamed by the constant: a body's facts carried
    /// from an earlier pass name it, and the emitter lifts it from the
    /// toplevel under that name. A function-local binding keeps its
    /// declaration's name. The application keeps its initializer's type: a
    /// display constant is its literal constructor's `Array`, or the
    /// collection its annotation names, as the pin's alias is that value, and
    /// a subscript, `len`, or a loop header reads it through that type's
    /// methods.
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
    /// sequence lists and the display's own type, once its construction is
    /// checked; `None` for any other binding, which the ordinary path types. A brace
    /// annotated with any type but a set or dictionary is that type's
    /// initializer list (`comptime t: Tuple[Int, Int] = {1, 2}`), and a list
    /// display annotated with a type that takes it but `Array` is that
    /// type's literal construction (`comptime v: SIMD[DType.int32, 2] =
    /// [1, 2]`, `comptime l: List[Int] = [1, 2]`), and a dictionary display
    /// annotated with any struct but `Dict` is that struct's
    /// `__dict_literal__` construction, so the ordinary path types all three
    /// too.
    fn evaluated_display_binding(
        &self,
        value: &Expr,
        annotation: Option<&Expr>,
    ) -> Option<(Ty, Ty)> {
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
                        ty.handle().set_element(self.ctx).is_none()
                            && ty.handle().dict_elements(self.ctx).is_none()
                    })
            }
            ExprKind::ListLit(_) => {
                annotated().is_some_and(|ty| self.list_literal_constructs(ty.ty()))
            }
            _ => false,
        };
        if constructs {
            return None;
        }
        let element = self.display_listed_element(value)?;
        if !self.evaluated_display(value, element) {
            return None;
        }
        let element = self.held_type(element).ok()?;
        let ty = self.infer(value).ok()?;
        self.has_fact(&value.source_span(), |facts| {
            facts.has_operation_record()
                || facts.construction.is_some()
                || facts.spelled_construction.is_some()
        })
        .then_some((element, ty))
    }

    /// Record the display the declared local `comptime` binding `name` of
    /// statement `stmt` holds for the emitter to lift, as the alias op's
    /// attribute (`CheckedStmtOp::Comptime`'s `display`). It is a compile-time
    /// value with no runtime form: a type or a parameter argument reads an
    /// element or the length as a parameter expression over its sequence, any
    /// other compile-time expression (a `comptime for`'s `L.__iter__()` among
    /// them) reads it in a function the elaborator runs, and
    /// `materialize[L]()` builds it where it is written.
    ///
    /// The sequence is the application of the function the emitter lifts for
    /// the display, named here by the binding, to every binder in scope: the
    /// pin keeps a read of the binding symbolic the same way, so `L[0]` is not
    /// the element the display spells.
    fn record_display_binding(
        &self,
        stmt: &Stmt,
        name: &str,
        value: &Expr,
        element: &Ty,
        ty: Ty,
    ) -> Result<BoundDisplay, TypeError> {
        let owner = self.lookup_owner(name).ok_or_else(|| {
            TypeError::InvariantViolation(format!("comptime binding '{name}' has no owner"))
        })?;
        let sequence = self.display_sequence(owner, element);
        self.record_at(stmt.source_span()).comptime_display = Some(Box::new(sequence.clone()));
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
                ParamDecl::Type { .. } => Some(self.param_context.decl_ref(
                    decl.id().clone(),
                    decl.spelling(),
                    decl.binder_meta(),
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
                .filter_map(|ty| self.type_binder(ty.handle()))
                .map(|binder| {
                    packs
                        .and_then(|packs| packs.get(binder.name.trim_start_matches('*')))
                        .cloned()
                        .unwrap_or_else(|| {
                            self.param_context
                                .decl_ref(binder.id, &binder.name, MetaTy::Type)
                        })
                })
                .collect();
            types.sort();
            binders.extend(types);
            // A value pack's list binder (`vs.values`), which its visible
            // binder's `ParameterList[T, vs.values]` type names.
            let mut lists: Vec<ParamExpr> = packs
                .into_iter()
                .flat_map(HashMap::values)
                .filter(|list| !list.meta().is_type_list())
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
                .filter(|value| value.as_decl_ref().is_some() && !self.denotes_origin(value))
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
                self.materialized_collection_spelling(self.asked(&display.ty)),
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
            && let Some(ty) = self.lookup(name).and_then(|ty| self.uncrossed(ty))
        {
            return Err(TypeError::ComptimeCrossing(
                self.materialized_collection_spelling(ty),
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
                let (ctx, asked) = (self.ctx, self.asked(ty));
                self.lookup(name) == Some(ty)
                    && (asked.list_element(ctx).is_some()
                        || asked.set_element(ctx).is_some()
                        || asked.dict_elements(ctx).is_some()
                        || !self.is_implicitly_copyable(asked))
            });
        match requested {
            Some(ty) => Err(TypeError::ComptimeCrossing(
                self.materialized_collection_spelling(self.asked(&ty)),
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
        self.uncrossed(ty).map_or(Ok(()), |ty| {
            Err(TypeError::ComptimeCrossing(
                self.materialized_collection_spelling(ty),
            ))
        })
    }

    /// The type a compile-time value of the type `ty` would materialize to,
    /// when no implicit copy crosses it to run time. `None` for a type an
    /// instantiation has yet to close.
    fn uncrossed(&self, ty: &Ty) -> Option<AstType> {
        let resolved = self.asked(ty).default_literal(self.ctx);
        (!resolved.is_symbolic(self.ctx) && !self.is_implicitly_copyable(resolved))
            .then_some(resolved)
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
                .filter(|ty| self.asked(ty).type_binder(self.ctx).is_some())?;
            (pack_ty, format!("Self.{pack}"), reference)
        } else {
            let reference = self
                .type_pack_in_scope(pack)
                .filter(|_| !self.binds(pack) || self.is_value_parameter(pack))?;
            (self.lookup_tparam(&starred)?, pack.to_string(), reference)
        };
        let pack_ty = self.asked(&pack_ty);
        Some(self.pack_element_type(pack_ty, index).and_then(|element| {
            if self.default_constructs(&element) {
                // A symbolic element is the template's construction,
                // which the elaborator resolves per instance; a closed
                // one is an ordinary construction of its type.
                if self.asked(&element).is_symbolic(self.ctx) && reference.as_decl_ref().is_some() {
                    self.record_default_construction(span, &spelled, &element)?;
                }
                Ok(element)
            } else {
                Err(self.not_default_constructible(&spelled, &element))
            }
        }))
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
        // expression is the application the emitter lifts, which the
        // elaborator evaluates.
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
                self.materialized_collection_spelling(self.asked(&display.ty)),
            ));
        }
        // The runtime value of a compile-time operand is its implicit copy,
        // as the pin materializes one: a collection or a struct that is
        // not `ImplicitlyCopyable` does not cross.
        if self.crosses_to_runtime()
            && let Some(ty) = self.uncrossed(&ty)
        {
            return Err(TypeError::ComptimeCrossing(
                self.materialized_collection_spelling(ty),
            ));
        }
        Ok(ty)
    }

    /// The parameter-list reference of the variadic pack a spread names: a
    /// pack of an enclosing `def` or method first, then the enclosing
    /// struct's own.
    pub(super) fn pack_reference(&self, pack: &str) -> Option<ParamExpr> {
        let bare = pack.trim_start_matches('*');
        self.type_pack_in_scope(bare)
            .or_else(|| pack_scope(&self.self_decls).remove(bare))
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
    pub(super) fn type_pack_list_ty(&self, pack: &ParamExpr) -> Option<AstType> {
        let trait_value = self.type_pack_trait(pack)?;
        let element = match (trait_value.as_value(), trait_value.as_residual()) {
            (_, Some(reference)) => resolve(self.ctx, self.seam.key(reference).ok()?),
            (Some(CtValue::Trait(set)), _) => {
                TraitType::get(self.ctx, self.canonical_trait_set(set)).into()
            }
            _ => return None,
        };
        Some(AstType::param_list(self.ctx, AstType(element)))
    }

    /// The `Trait` argument of the `TypeList` a type pack is: the first
    /// argument of its visible binder's declared `TypeList[Tr, Ts.values]`,
    /// with a trait-valued binder of the enclosing struct read as the
    /// instance binds it. `None` when `pack` names no type pack.
    pub(super) fn type_pack_trait(&self, pack: &ParamExpr) -> Option<TyArg> {
        let declared = self.type_pack_declared(pack)?;
        let trait_value = {
            let applied = declared.non_simd_struct(self.ctx)?;
            let argument = applied.args.first()?;
            self.seam
                .arguments(std::slice::from_ref(argument))
                .ok()?
                .pop()
                .filter(TyArg::is_value)?
        };
        let Some(trait_binder) = trait_value.as_residual().and_then(ParamExpr::as_decl_ref) else {
            return Some(trait_value);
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
            None => Some(trait_value),
            Some(value) if value.as_residual().is_some() || value.value_expr().is_some() => {
                Some(value)
            }
            Some(_) => None,
        }
    }

    /// The bundled `TypeList` a type pack is, as upstream's variadic type
    /// parameter is one: its visible binder's declared `TypeList[Tr,
    /// Ts.values]`, its `Trait` argument as [`Self::type_pack_trait`] reads
    /// it. `None` when `pack` names no type pack.
    pub(super) fn type_pack_type_list(&self, pack: &ParamExpr) -> Option<AstType> {
        let trait_value = self.type_pack_trait(pack)?;
        self.seam
            .applied(
                LangItem::TypeList.linked(),
                &[trait_value, TyArg::expr(pack.clone())],
            )
            .ok()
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
        self.associated_type_from_base(&self.held_type(type_list)?, "__getitem_param__", &[index])
    }

    /// The type pack an expression names by itself while it is still a
    /// parameter: a bare `Ts` of an enclosing `def` or method, or the
    /// enclosing struct's `Self.Ts`. The counterpart of
    /// [`Self::value_pack_named`].
    pub(super) fn type_pack_named(&self, expr: &Expr) -> Option<ParamExpr> {
        match &expr.kind {
            // A signature binds no local: there the name is the binder alone.
            ExprKind::Identifier(name) if !self.binds(name) || self.is_value_parameter(name) => {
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
        if self.binds(name) && !self.is_value_parameter(name) {
            return None;
        }
        self.value_pack_in_scope(name)
    }

    /// The raw parameter list a bare name denotes when it is no runtime
    /// binding and no pack: a `values: KGENParamList[T]` parameter, or a
    /// local `comptime raw = vs.values`.
    pub(super) fn raw_list_named(&self, name: &str) -> Option<ParamExpr> {
        if self.binds(name) || self.value_pack_in_scope(name).is_some() {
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
                Some(super::annotations::value_parameter_expr(decl, ty))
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
            } if name.trim_start_matches('*') == field && !decl.is_type_pack() => {
                super::annotations::pack_list_expr(&self.self_decls, decl)
            }
            _ => None,
        })
    }

    /// Record a query of a pack that is still a parameter, read as a runtime
    /// value at `span`: the constant the emitter carries and the elaborator
    /// folds.
    pub(super) fn record_pack_query_value(
        &self,
        span: SourceSpan,
        pack: &ParamExpr,
        query: mojito_types::param_expr::PackQuery,
    ) {
        if pack.as_decl_ref().is_some() {
            self.record_param_read(span, self.param_context.pack_query(pack, query), None);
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
            self.record_param_read(span, value, None);
        }
        Ok(())
    }

    /// The type of element `index` of a variadic pack that is still a
    /// parameter: [`Self::type_pack_element`] at an index that is a
    /// compile-time expression over the parameters and `comptime for`
    /// variables in scope.
    pub(super) fn pack_element_type(&self, pack: AstType, index: &Expr) -> Result<Ty, TypeError> {
        let binder = self.type_binder(pack).ok_or_else(|| {
            TypeError::InvariantViolation(format!(
                "'{}' is not a variadic pack parameter",
                self.spelled_type(pack)
            ))
        })?;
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

    /// Note the parameter name of a function's positional collector as the
    /// function is declared (`None` when it has no collector). Overloads of
    /// one name that disagree leave the name unrecorded.
    pub(super) fn record_positional_collector(&mut self, name: &str, collector: Option<&str>) {
        if let Some(parameter) = collector {
            record_agreed(&mut self.collector_names, name, parameter.to_string());
        }
    }

    /// A callee with no pack collector cannot take a forwarded pack: the
    /// binding's own diagnostics say why (no collector, or a homogeneous
    /// one).
    pub(super) fn reject_forwarded_pack(
        &self,
        callee: &str,
        args: &[Expr],
        (forwards, collector): (&[(usize, ForwardedPack)], Option<&Ty>),
        matched: &mojito_ast::call::CallSlots,
    ) -> Result<(), TypeError> {
        let Some(collector) = collector else {
            return Ok(());
        };
        let binding = Self::bind_spreads(callee, matched, forwards)?;
        let collector = self.type_handle(collector)?;
        for (position, forwarded) in forwards {
            self.bind_unpacked_pack(
                callee,
                &args[*position],
                (forwarded, binding),
                collector,
                None,
            )?;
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
        let element = self
            .asked(self.lookup(binding)?)
            .collector_pack_spread(self.ctx)?;
        let binder = element.type_binder(self.ctx)?;
        // The binder in scope carries the declared bounds; a pack reached
        // through a capture keeps the bounds its binding type has.
        let pack = self
            .lookup_tparam(&binder.name)
            .map_or(element, |pack| self.asked(&pack));
        Some(ForwardedPack {
            binding: binding.clone(),
            pack,
            transferred,
            owned: self
                .lookup_owner(binding)
                .is_some_and(|owner| self.owned_packs.contains(&owner)),
        })
    }

    /// The packs a call unpacks among its positional arguments (`*args`,
    /// `*args^`) that are still parameters, each with its position, checked
    /// only to have a positional collector to go to: upstream's parser lets
    /// an unpack sit anywhere among the operands and repeat, and the callee
    /// decides whether it takes them ([`Self::bind_spreads`]).
    pub(super) fn forwarded_pack_arguments(
        &self,
        callee: &str,
        args: &[Expr],
        has_collector: bool,
    ) -> Result<Vec<(usize, ForwardedPack)>, TypeError> {
        let forwards: Vec<(usize, ForwardedPack)> = args
            .iter()
            .enumerate()
            .filter_map(|(position, argument)| {
                self.forwarded_pack(argument)
                    .map(|forwarded| (position, forwarded))
            })
            .collect();
        if !forwards.is_empty() && !has_collector {
            return Err(mojito_ast::call::MatchError::SpreadOutsideVariadic.into_type_error(callee));
        }
        Ok(forwards)
    }

    /// How the unpacks `forwards` fill the callee's positional collector
    /// once `matched` bound the call's operands
    /// ([`mojito_ast::call::bind_spreads`]).
    pub(super) fn bind_spreads(
        callee: &str,
        matched: &mojito_ast::call::CallSlots,
        forwards: &[(usize, ForwardedPack)],
    ) -> Result<Option<SpreadBinding>, TypeError> {
        let positions: Vec<usize> = forwards.iter().map(|(position, _)| *position).collect();
        mojito_ast::call::bind_spreads(matched, &positions)
            .map_err(|error| error.into_type_error(callee))
    }

    /// The unpack among `forwards` at `position`, beside how the call's
    /// unpacks fill the collector, or `None` for a plain operand.
    pub(super) fn unpacked_at(
        forwards: &[(usize, ForwardedPack)],
        binding: Option<SpreadBinding>,
        position: usize,
    ) -> Option<(&ForwardedPack, Option<SpreadBinding>)> {
        forwards
            .iter()
            .find(|(at, _)| *at == position)
            .map(|(_, forwarded)| (forwarded, binding))
    }

    /// The error for a call concatenating an unpacked pack into a collector
    /// whose pack it already binds, to `bound` (an explicit bracket list, or
    /// a struct's pack its receiver binds): upstream converts no operand
    /// then, and an unpacked pack's open list never equals a resolved one.
    pub(super) fn concatenation_into_bound_pack(callee: &str, bound: &[Ty]) -> TypeError {
        let specified = bound
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        TypeError::BadCall {
            func: callee.to_string(),
            reason: format!(
                "element types of the concatenated pack do not match the specified element \
                 types '{specified}'; operands are not converted when a pack is unpacked"
            ),
        }
    }

    /// Reject a call concatenating into a pack its bracket binds: the
    /// explicit list stays in place of the concatenation's.
    pub(super) fn reject_concatenation_into_bracket(
        callee: &str,
        decls: &[ParamDecl],
        tyargs: &[TyArg],
    ) -> Result<(), TypeError> {
        ParamDecl::aligned_pairs(decls, tyargs)
            .find_map(|(decl, argument)| match decl {
                ParamDecl::Type { variadic: true, .. } => argument.type_list_elements(),
                _ => None,
            })
            .map_or(Ok(()), |bound| {
                Err(Self::concatenation_into_bound_pack(callee, &bound))
            })
    }

    /// Bind one unpack of a call to the callee's positional `collector`: the
    /// whole pack forwarded alone ([`Self::bind_forwarded_pack`]), or one
    /// segment of a concatenation ([`Self::bind_unpacked_segment`]).
    pub(super) fn bind_unpacked_pack(
        &self,
        callee: &str,
        argument: &Expr,
        (forwarded, binding): (&ForwardedPack, Option<SpreadBinding>),
        collector: AstType,
        collector_owned: Option<bool>,
    ) -> Result<AstType, TypeError> {
        if binding == Some(SpreadBinding::Concatenated) {
            self.bind_unpacked_segment(callee, argument, forwarded, collector, collector_owned)
        } else {
            self.bind_forwarded_pack(callee, argument, forwarded, collector, collector_owned)
        }
    }

    /// Bind an unpack among other operands of a callee's collector, one
    /// segment of the pack the callee gets, as upstream's
    /// `CallParamInf::inferForCall` binds it: the collector must be a pack
    /// (`*args: *Ts`) that is not owned, the unpack must agree with it in
    /// ownership ([`Self::check_unpacked_pack`]), and every bound the
    /// collector declares must hold of the unpacked pack, which then is
    /// upcast to the collector's trait. The spread is typed as the pack, the
    /// segment the callee's pack binding concatenates.
    pub(super) fn bind_unpacked_segment(
        &self,
        callee: &str,
        argument: &Expr,
        forwarded: &ForwardedPack,
        collector: AstType,
        collector_owned: Option<bool>,
    ) -> Result<AstType, TypeError> {
        let bad_call = |reason: String| TypeError::BadCall {
            func: callee.to_string(),
            reason,
        };
        let Some(expected) = collector.type_binder_bounds(self.ctx) else {
            return Err(bad_call(
                "cannot unpack a value into a variadic argument".to_string(),
            ));
        };
        if collector_owned == Some(true) {
            return Err(bad_call(
                "cannot concatenate an unpacked pack into an owned variadic pack".to_string(),
            ));
        }
        self.check_unpacked_pack(callee, forwarded, collector_owned)?;
        if expected
            .iter()
            .any(|bound| !self.conforms_to(forwarded.pack, bound))
        {
            return Err(bad_call(format!(
                "cannot unpack a pack of '{}' into a pack of '{}'",
                self.pack_bound(forwarded.pack),
                self.pack_bound(collector),
            )));
        }
        self.record_unpacked(argument, forwarded)
    }

    /// The bound of the pack `pack` as a diagnostic spells it.
    fn pack_bound(&self, pack: AstType) -> String {
        pack.type_binder_bounds(self.ctx)
            .filter(|bounds| !bounds.is_empty())
            .map_or_else(|| "AnyType".to_string(), |bounds| bounds.join(" & "))
    }

    /// Type the unpack `argument` as the pack `forwarded` it spreads, its
    /// answer, and record the binding its name reads, as any other read of a name
    /// does: a nested function reading an outer pack captures it.
    fn record_unpacked(
        &self,
        argument: &Expr,
        forwarded: &ForwardedPack,
    ) -> Result<AstType, TypeError> {
        self.check_capture_access(&forwarded.binding, false)?;
        self.record_at(argument.source_span()).ty = Some(self.held_type(forwarded.pack)?);
        if let ExprKind::Spread(spread) = &argument.kind {
            let source = match &spread.kind {
                ExprKind::Transfer(inner) => inner,
                _ => spread,
            };
            self.record_at(source.source_span()).binding = self.lookup_owner(&forwarded.binding);
        }
        Ok(forwarded.pack)
    }

    /// What an unpacked pack must share with the collector it goes to,
    /// whether it is forwarded whole or concatenated, as upstream's
    /// `CallParamInf::checkUnpackedPack` checks it: a read pack cannot be
    /// transferred, a collector known to be `var` or read
    /// (`collector_owned`) takes the same kind of pack, and an owned pack
    /// needs the `^`.
    fn check_unpacked_pack(
        &self,
        callee: &str,
        forwarded: &ForwardedPack,
        collector_owned: Option<bool>,
    ) -> Result<(), TypeError> {
        if !forwarded.owned && forwarded.transferred {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: format!(
                    "cannot transfer out of the read pack '{}'",
                    forwarded.binding
                ),
            });
        }
        // Upstream prints the ownership flags as the `Bool`s they are.
        let spelled = |owned: bool| if owned { "True" } else { "False" };
        if let Some(owned) = collector_owned.filter(|owned| *owned != forwarded.owned) {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: format!(
                    "cannot unpack a variadic pack into a call that requires a different \
                     ownership. Expected '{}', got '{}'",
                    spelled(owned),
                    spelled(forwarded.owned)
                ),
            });
        }
        if forwarded.owned && !forwarded.transferred {
            return Err(TypeError::ImplicitCopy {
                ty: format!(
                    "{}[{}]",
                    LangItem::VariadicPack.name(),
                    self.spelled_type(forwarded.pack)
                ),
                context: format!("argument to '{callee}'"),
                transferable: true,
                copyable: false,
            });
        }
        Ok(())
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
        collector: AstType,
        collector_owned: Option<bool>,
    ) -> Result<AstType, TypeError> {
        let Some(expected) = collector.type_binder_bounds(self.ctx) else {
            return Err(TypeError::TypeMismatch {
                expected: format!(
                    "{}[{}]",
                    LangItem::VariadicList.name(),
                    self.held_type(collector)?
                ),
                found: format!("a variadic pack ('{}')", forwarded.binding),
                context: format!("argument to '{callee}'"),
            });
        };
        self.check_unpacked_pack(callee, forwarded, collector_owned)?;
        // The collector is the forwarded pack itself retyped by a struct's
        // pack (`*b: *Self.Ts` on `V[*Ts]`): pack types are invariant in
        // their bounds.
        let retyped = self.type_binder(collector).map(|binder| binder.id)
            == self.type_binder(forwarded.pack).map(|binder| binder.id)
            && forwarded
                .pack
                .type_binder_bounds(self.ctx)
                .is_some_and(|own| !same_bounds(&expected, &own));
        if retyped
            || expected
                .iter()
                .any(|bound| !self.conforms_to(forwarded.pack, bound))
        {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: format!(
                    "cannot unpack a pack of type '{}' into a call that expects a pack of type \
                     '{}'",
                    self.pack_bound(forwarded.pack),
                    expected.join(" & ")
                ),
            });
        }
        self.record_unpacked(argument, forwarded)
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
        let pack = AstType(
            self.asked(self.lookup(binding)?)
                .dyn_cast::<VariadicPackType>(self.ctx)?
                .0,
        );
        if !pack.is_pack_spread(self.ctx) {
            return None;
        }
        let boundary = || {
            TypeError::SymbolicBoundary(format!(
                "'{name}' called with a spread of the unbound pack '{binding}'"
            ))
        };
        let constructed = match name {
            "__RuntimeTuple" => AstType(LiteralStructType::get(self.ctx, vec![pack.0]).into()),
            // Any other callee binds the forwarded pack to its own collector
            // (`forwarded_pack_argument`, `bind_forwarded_pack`), a struct
            // through its declared `__init__` (`infer_construction`).
            _ => return None,
        };
        if !kwargs.is_empty() {
            return Some(Err(boundary()));
        }
        if param_args.is_empty() {
            return Some(self.held_type(constructed));
        }
        Some(
            self.applied_type(name, param_args)
                .map(|(ty, _)| ty)
                .and_then(|declared| {
                    if self.asked(&declared).is_equal_canon(self.ctx, constructed) {
                        self.held_type(constructed)
                    } else {
                        Err(TypeError::TypeMismatch {
                            expected: declared.to_string(),
                            found: self.spelled_type(constructed),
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
        let ctx = self.ctx;
        let names_element =
            |ty: AstType| ty.pack_element(ctx).is_some() || ty.list_spread(ctx).is_some();
        if !self.asked(&ty).mentions(ctx, &names_element) {
            return ty;
        }
        let values: HashMap<String, ParamExpr> = scopes
            .iter()
            .flat_map(|(decls, arguments)| decls.iter().zip(arguments.iter()))
            .filter(|(decl, _)| !decl.is_type_pack())
            .filter_map(|(decl, argument)| {
                let name = decl.spelling().to_string();
                match argument {
                    TyArg::Val(value) => Some((name, value.clone())),
                    TyArg::Ty(ty) => {
                        let bound = self.asked(ty);
                        let list = match bound.pack_binder(ctx) {
                            Some(binder) => self.pack_reference(&binder.name)?,
                            // A pack bound to a list computed from other packs.
                            None => self.seam.param(bound.list_spread(ctx)?).ok()?,
                        };
                        Some((name, self.param_context.argument_node(list)))
                    }
                    TyArg::Origin(..) => None,
                }
            })
            .collect();
        self.resolve_dependent_ty(&ty, &DependentValues::named(&values))
            .unwrap_or(ty)
    }

    /// The bounded type parameter an element of an unbound variadic pack, of
    /// a bound's raw-list member (`TypeList[Trait=AnyType, T._types]()[0]`),
    /// a reflected field type of a symbolic subject, a type generator's
    /// application that is still a parameter (`G[Int]`), or any selection
    /// typed by a trait ([`MetaTy::Trait`], a `param_list.get` over a list
    /// typed `KGENParamList[Trait]`) behaves as: the pack's declared bounds,
    /// the trait the member's declared list holds, the traits the generator
    /// type's result names (a field type has none), or the selection's
    /// trait, plus every trait a `where` clause guarantees
    /// of the pack's elements or a `comptime if conforms_to` arm proves of
    /// this element. The dependent type stays the element's identity; this
    /// is what its capabilities are read from.
    pub(super) fn opaque_element(&self, ty: AstType) -> Option<AstType> {
        let element = self.seam.param(ty.expression(self.ctx)?).ok()?;
        let reflected = |node: &ParamExpr| {
            matches!(
                node.kind(),
                mojito_types::param_expr::ParamKind::Reflect { .. }
            )
        };
        let list = match element.kind() {
            ParamKind::ListGet { list, .. } => Some(list),
            _ => None,
        };
        let pack = list.and_then(ParamExpr::as_decl_ref);
        let member_traits = list
            .and_then(|list| self.member_list_traits(list))
            .or_else(|| self.generator_result_traits(&element))
            .or_else(|| element.meta().type_traits().map(<[String]>::to_vec));
        if pack.is_none()
            && member_traits.is_none()
            && !reflected(&element)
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
        let mut bounds = declared
            .and_then(|declared| self.asked(&declared).type_binder_bounds(self.ctx))
            .or(member_traits)
            .unwrap_or_default();
        let spelled = element.to_string();
        for known in self.assumptions.borrow().iter().flatten() {
            let guaranteed = match known.kind() {
                ParamKind::Conforms {
                    subject,
                    trait_name,
                } if *subject == element => Some(trait_name.clone()),
                _ => self
                    .binder_fact(known)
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
        let element = self.table_type(self.held_type(ty).ok()?).ok()?;
        let mut views = self.pack_element_views.borrow_mut();
        let name = match (views.get(&spelled), pack) {
            (Some(viewed), Some(reference)) if !viewed.handle().is_equal_canon(self.ctx, ty) => {
                format!("{}.{spelled}", reference.id.owner)
            }
            _ => spelled,
        };
        views.insert(name.clone(), element);
        Some(AstType(super::constraints::type_parameter_handle(
            self.ctx,
            &pack_element_view_binder(&name),
            bounds,
        )))
    }

    /// `ty` as its capabilities are read: a pack's element through its bounded
    /// view ([`Self::opaque_element`]), and any other type itself.
    pub(super) fn capable_type(&self, ty: Ty) -> Ty {
        self.opaque_element(self.asked(&ty))
            .and_then(|view| self.held_type(view).ok())
            .unwrap_or(ty)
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
        views
            .iter()
            .map(|(name, element)| (pack_element_view_binder(name).id, element.handle()))
            .collect::<SolvedTypes>()
            .rebound(&self.seam, &ty)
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
    fn type_pack_declared(&self, pack: &ParamExpr) -> Option<AstType> {
        let list = pack.as_decl_ref()?;
        if !pack.meta().is_type_list() {
            return None;
        }
        let names_list = |ty: &AstType| {
            ty.non_simd_struct(self.ctx).is_some_and(|applied| {
                applied.symbol == LangItem::TypeList.linked()
                    && matches!(applied.args.as_slice(), [_, PayloadTyArg::Val(named)]
                        if matches!(&named.get(self.ctx).node, PayloadNode::DeclRef(named)
                            if is_declared_by(named, &list.id)))
            })
        };
        self.param_scopes
            .borrow()
            .values
            .iter()
            .take(self.param_depth())
            .rev()
            .flat_map(HashMap::values)
            .filter(|visible| visible.as_decl_ref().is_some())
            .filter_map(|visible| self.value_type(visible))
            .find(names_list)
            .or_else(|| {
                self.self_decls.iter().find_map(|decl| match decl {
                    ParamDecl::Value { ty, .. }
                        if decl
                            .pack_list_ref()
                            .is_some_and(|named| named.id == list.id) =>
                    {
                        Some(self.asked(ty))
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
            || self.binds(name)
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
    fn display_listed_element(&self, value: &Expr) -> Option<AstType> {
        let ctx = self.ctx;
        let display = self.asked(&self.infer(value).ok()?);
        display
            .dict_elements(ctx)
            .map(|(key, _)| key)
            .or_else(|| display.set_element(ctx))
            .or_else(|| {
                display
                    .list_element(ctx)
                    .or_else(|| display.array_element(ctx))
                    .map(|element| element.default_literal(ctx))
            })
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
        let subject = self.asked(subject);
        subject.type_binder(self.ctx)?;
        let bounds = self.refined_bound(subject)?;
        let declared = args
            .is_empty()
            .then(|| self.lookup_trait_assoc_value_ty(&bounds, name))
            .flatten()?;
        self.asked(&declared)
            .param_list_element(self.ctx)?
            .dyn_cast::<TraitType>(self.ctx)
            .map(|composed| composed.0.clone())
    }

    /// The traits a type generator's application that is still a parameter
    /// (`G[Int]` over `G: __generator_type[T: AnyType] Copyable`) yields a type
    /// of: its generator type's result. `None` for any other node.
    fn generator_result_traits(&self, expr: &ParamExpr) -> Option<Vec<String>> {
        let ParamKind::BindParams { generator, args } = expr.kind() else {
            return None;
        };
        let body = self
            .value_type(generator)?
            .value_generator(self.ctx)
            .map(|generator| AstType(generator.body))?;
        body.dyn_cast::<TraitType>(self.ctx)
            .filter(|_| args.iter().all(Option::is_some))
            .map(|composed| composed.0.clone())
    }

    /// Whether the binder reference `value` is an origin binder's: its type is
    /// an `Origin` value or an origin literal.
    fn denotes_origin(&self, value: &ParamExpr) -> bool {
        self.value_type(value).is_some_and(|ty| {
            ty.isa::<OriginType>(self.ctx)
                || ty.isa::<OriginSetType>(self.ctx)
                || ty
                    .non_pointer_struct(self.ctx)
                    .is_some_and(|applied| applied.symbol == LangItem::Origin.linked())
        })
    }

    /// Whether a type `meta` holds names the declared parameter `binder` (a
    /// `*vs: T` pack's element type naming `T`).
    fn meta_names_binder(&self, meta: &MetaTy, binder: &ParamId) -> bool {
        match meta {
            MetaTy::Value(ty) => self.asked(ty).names_binder(self.ctx, binder),
            MetaTy::Type | MetaTy::Trait(_) => false,
            MetaTy::ParamList(element) => self.meta_names_binder(element, binder),
            MetaTy::Tuple(elements) | MetaTy::List(elements) => elements
                .iter()
                .any(|element| self.meta_names_binder(element, binder)),
        }
    }

    /// Add to `read` the binder of `ty` when it is a bare type parameter.
    /// Whether the binders `ty` reads are known: it is such a parameter, or
    /// closed.
    fn read_type_binder(&self, ty: &Ty, read: &mut HashSet<ParamId>) -> bool {
        let ty = self.asked(ty);
        match self.type_binder(ty) {
            Some(binder) => {
                read.insert(binder.id);
                true
            }
            None => !ty.is_symbolic(self.ctx),
        }
    }

    /// Whether a folded builtin method body still reads a struct parameter
    /// its instance binds to anything but the parameter itself, by a reference
    /// or by a pack query the replacement did not resolve: such a fold is no
    /// value of the call, which stays its application.
    fn reads_rebound_binder(
        &self,
        folded: &ParamExpr,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> bool {
        let rebound: HashSet<&ParamId> = ParamDecl::aligned_pairs(decls, arguments)
            .filter(|(decl, argument)| {
                let bound = match (argument, argument.as_residual()) {
                    (_, Some(value)) => value.as_decl_ref().map(|reference| reference.id.clone()),
                    (TyArg::Ty(ty), _) => self.type_binder(self.asked(ty)).map(|binder| binder.id),
                    _ => None,
                };
                bound.as_ref() != Some(decl.id())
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

    /// The spelling of a compile-time collection's type in the rejection of
    /// its runtime read, as the pin spells it: a list display is a fixed-size
    /// `Array[Int, Int(2)]`, a set `Set[Int]`, a dictionary `Dict[String,
    /// Int]`.
    fn materialized_collection_spelling(&self, ty: AstType) -> String {
        let ctx = self.ctx;
        let scalar = |element| self.collection_element_spelling(element);
        if let Some((key, value)) = ty.dict_elements(ctx) {
            return format!(
                "{}[{}, {}]",
                LangItem::Dict.name(),
                scalar(key),
                scalar(value)
            );
        }
        if let Some(element) = ty.list_element(ctx) {
            return format!("{}[{}]", LangItem::List.name(), scalar(element));
        }
        if ty.tuple_elements(ctx).is_some() {
            return scalar(ty);
        }
        if let Some(element) = ty.set_element(ctx) {
            return format!("{}[{}]", LangItem::Set.name(), scalar(element));
        }
        if let Some((element, length)) = ty.array_arguments(ctx) {
            return format!(
                "{}[{}, {}({})]",
                LangItem::Array.name(),
                scalar(element),
                ScalarKind::Int.name(),
                self.printer().source(length)
            );
        }
        ty.unqualified_name(self.printer())
    }

    /// The spelling of an element's type in a materialized collection's: a
    /// literal type as the type it materializes to.
    fn collection_element_spelling(&self, element: AstType) -> String {
        let ctx = self.ctx;
        let scalar = if element.is_int(ctx) || element.is_int_literal(ctx) {
            Some(ScalarKind::Int)
        } else if element.is_float64(ctx) || element.is_float_literal(ctx) {
            Some(ScalarKind::Float64)
        } else {
            element
                .is_string_literal(ctx)
                .then_some(ScalarKind::StringLiteral)
        };
        if let Some(scalar) = scalar {
            return scalar.materialized_name().to_string();
        }
        element.tuple_elements(ctx).map_or_else(
            || element.unqualified_name(self.printer()),
            |elements| {
                let elements: Vec<String> = elements
                    .into_iter()
                    .map(|element| self.collection_element_spelling(element))
                    .collect();
                format!("{}[{}]", LangItem::Tuple.name(), elements.join(", "))
            },
        )
    }
}

/// Whether a compile-time value declared of type `ty` may be a type: `ty`
/// is a type of types (a trait metatype, `AnyType`'s own type, a
/// trait-valued binder's dependent type, a pack's list, a generator).
fn admits_type(ctx: &Context, ty: AstType) -> bool {
    ty.isa::<TypeType>(ctx)
        || ty.isa::<TraitType>(ctx)
        || ty.metatype_traits(ctx).is_some()
        || ty.expression(ctx).is_some()
        || ty.isa::<ParamListType>(ctx)
        || ty.value_generator(ctx).is_some()
}

/// Whether `constraint` names no parameter: every operand, the list a pack
/// query asks of included, is a value or a concrete type.
fn constraint_is_closed(constraint: &GenericConstraint) -> bool {
    constraint
        .try_map(&|operand| {
            let closed = match operand {
                ConstraintOperand::Param(_)
                | ConstraintOperand::PackLength(_)
                | ConstraintOperand::Values(_)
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

/// The arguments of a struct whose pack a member type still names once its
/// instance's arguments are in it ([`Checker::substitute_at_instance`]): those
/// of a variadic struct applied element by element, as its declarations bind
/// them, and none of any other. A pack bound to a list is in the type already.
pub(super) fn elementwise_pack_arguments(decls: &[ParamDecl], arguments: &[TyArg]) -> Vec<TyArg> {
    positional_pack_binding(decls, arguments).map_or_else(Vec::new, |_| {
        positional_pack_arguments(decls, arguments).into_owned()
    })
}

/// The pack binding of a variadic struct applied element by element
/// (`Tuple[Int, String]`, whose arguments are its element types): the pack's
/// list binder and the list of those types. A pack bound whole — a list value, or a
/// spread of another pack — is its own argument already.
pub(super) fn positional_pack_binding(
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> Option<(ParamId, TyArg)> {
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
            TyArg::Val(_) | TyArg::Origin(..) => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(|types| (list.id().clone(), TyArg::type_list(types)))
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
    /// Whether the call raises.
    raises: bool,
}

/// The default a call omitting an argument applies
/// ([`ApplicableFunction::defaults`]).
#[derive(Debug, Clone)]
enum ListedDefault {
    /// A declaration of the module being checked, its default as it spells
    /// it, built where the call stands ([`Checker::applied_default`]).
    Spelled(Expr),
    /// A package callable's literal default, as its lowered declaration
    /// holds it before any conversion to the parameter type, which the
    /// call applies at that type as it applies the literal spelled.
    Declared(CtValue),
}

impl ListedDefault {
    /// The default a package callable's lowered declaration holds, when it
    /// is a literal or a conversion of one: a default its declaration
    /// evaluates as code is an application of that code, which no
    /// compile-time call applies.
    fn declared(default: &mojito_dialect::declaration::CheckedConst) -> Option<Self> {
        use mojito_dialect::declaration::CheckedConst;
        Some(Self::Declared(match default.unconverted() {
            CheckedConst::Int(value) => CtValue::IntLiteral(value.clone()),
            CheckedConst::Float(value) => CtValue::FloatLiteral(value.clone()),
            CheckedConst::Bool(value) => CtValue::Bool(*value),
            CheckedConst::String(value) => CtValue::Str(value.clone()),
            CheckedConst::None => CtValue::None,
            CheckedConst::Construct { .. } | CheckedConst::Evaluate { .. } => return None,
        }))
    }
}

/// What an [`ApplicableFunction`]'s `self` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelfSlot {
    /// It has none: a module `def` or a static method.
    None,
    /// An `__init__`'s `out self`, the synthesized fieldwise one's
    /// included: its result, the instance a call constructs.
    Constructed,
    /// A method's `self`, which a call binds to its receiver, after its own
    /// compile-time parameters and before its runtime ones, as its declaration
    /// orders them.
    Receiver {
        /// Whether it is a `ref self`, whose receiver the application
        /// passes stored in compile-time memory, as the pin's `a.method()`
        /// does (`apply(bc, store_to_mem(a))`).
        by_reference: bool,
    },
}

/// How an [`ApplicableFunction`] returns its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResultConvention {
    /// By value.
    Value,
    /// By reference (`-> ref[...] Self.T`): a call is the application at
    /// the reference, read where a value stands (`load_from_mem`), as the
    /// pin applies `l[0]`.
    Reference,
}

/// A callable's declaration as a listing reads it
/// ([`applicable_declarations`]): what its entry records beside its
/// registered signature.
struct ListedCallable<'a> {
    decorators: &'a [mojito_ast::ast::Decorator],
    params: &'a [mojito_ast::ast::FnParam],
    raises: bool,
    /// The `->` result's annotation, the `None` expression when `->` is
    /// omitted: a `ref` result's referent when `reference` is set.
    ret: Expr,
    /// Whether the result is a `ref` result ([`ResultConvention::Reference`]).
    reference: bool,
}

impl ListedCallable<'_> {
    /// The entry of the callable whose binders `owner` owns, named `symbol`
    /// unless its name is overloaded, whose `self` is `self_slot`, when a
    /// compile-time call can pass it its arguments: each runtime parameter
    /// and its positional collector taken by value or, for a parameter, by
    /// `ref`, stored in compile-time memory as the pin's application passes
    /// it (`apply(bc, store_to_mem(s))`). A `mut`, `out`, or `deinit`
    /// parameter, or a keyword collector, takes no compile-time value, as
    /// the pin rejects `**kwargs` in a type; a named result takes no
    /// argument, its type the application's result.
    fn applicable(
        &self,
        owner: String,
        symbol: Option<String>,
        site: mojito_checked::checked::GenericSite,
        on_instance: bool,
        self_slot: SelfSlot,
    ) -> Option<ApplicableFunction> {
        let by_value = |param: &mojito_ast::ast::FnParam| {
            matches!(
                param.convention,
                None | Some(ArgConvention::Imm | ArgConvention::Var)
            )
        };
        let variadic = self
            .params
            .iter()
            .position(|param| param.kind == mojito_ast::ast::ParamKind::Variadic);
        let collector = match variadic {
            Some(position) => {
                by_value(&self.params[position]).then_some(())?;
                Some(mojito_ast::call::regular_marker_index(
                    self.params,
                    Some(position),
                )?)
            }
            None => None,
        };
        let defaults = self
            .params
            .iter()
            .filter(|param| {
                param.kind != mojito_ast::ast::ParamKind::Variadic
                    && !mojito_ast::ast::DeclaredParam::is_named_result(*param)
            })
            .map(|param| {
                (param.kind == mojito_ast::ast::ParamKind::Regular
                    && (by_value(param) || param.convention == Some(ArgConvention::Ref)))
                .then(|| param.default.clone().map(ListedDefault::Spelled))
            })
            .collect::<Option<Vec<_>>>()?;
        let result = match mojito_ast::ast::named_result(self.params) {
            Some(result) => result.ty.clone(),
            None => self.ret.clone(),
        };
        Some(ApplicableFunction {
            owner,
            site: Some(site),
            symbol,
            enclosing: Vec::new(),
            on_instance,
            self_slot,
            defaults,
            collector,
            result,
            returns: if self.reference {
                ResultConvention::Reference
            } else {
                ResultConvention::Value
            },
            raises: self.raises,
            refined_self: None,
            inline: mojito_dialect::declaration::InlineLevel::of(self.decorators)
                .unwrap_or_default(),
            folded_body: None,
            assertions: BuiltinAssertions::None,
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

/// The name a struct was declared under, whichever instance clone `name`
/// spells.
/// The name a callable whose symbol's base is `owner.method` is listed
/// under: its struct's for an initializer, else `Struct.method`.
fn listed_member((owner, method): (&str, &str)) -> String {
    match (template_name(owner), method) {
        (owner, "__init__") => owner.to_string(),
        (owner, method) => format!("{owner}.{method}"),
    }
}

fn template_name(name: &str) -> &str {
    mojito_symbol::symbol::specialization_template(name).unwrap_or(name)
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
        id: ParamId::new(&format!("{PACK_ELEMENT_VIEW_OWNER}{name}"), 0),
        name: name.into(),
    }
}

/// Whether `iter` is a collection display of scalar `element`s a loop binder
/// takes (`Int`, `Bool`, `Float64`, `String`), which the elaborator evaluates per
/// instance when the check does not close it.
fn evaluated_display(ctx: &Context, iter: &Expr, element: AstType) -> bool {
    let display = match &iter.kind {
        ExprKind::ListLit(items) => !items.is_empty(),
        ExprKind::BraceLit(entries) => !entries.is_empty(),
        _ => false,
    };
    display && is_display_scalar(ctx, element)
}

/// Whether the type is `Int`, `Bool`, `Float64`, or `String`.
fn is_display_scalar(ctx: &Context, ty: AstType) -> bool {
    ty.is_int(ctx) || ty.is_float64(ctx) || ty.is_bool(ctx) || ty.is_nominal_string(ctx)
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

/// Whether `expr` is literals under operators, a constant wherever it is
/// written.
fn spells_constant(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::None => true,
        ExprKind::Prefix(_, operand) => spells_constant(operand),
        ExprKind::Infix(_, left, right) => spells_constant(left) && spells_constant(right),
        _ => false,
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

/// Whether `origin` names a place of the frame it is written in, under a
/// mutability cast or a projection, or as a member of a union.
fn names_place(origin: &mojito_types::origin::Origin) -> bool {
    match origin.uncast().projection_base() {
        mojito_types::origin::Origin::Place(_) => true,
        mojito_types::origin::Origin::Union(members) => members.iter().any(names_place),
        _ => false,
    }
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
fn index_array_attribute(
    seam: &Seam<'_>,
    body: &str,
    ty: &str,
) -> Option<Result<(CtValue, AstType), TypeError>> {
    let ctx = seam.ctx();
    let ty = seam
        .handle(&mojito_types::types::mlir_type_named(ty)?)
        .ok()?;
    let size = {
        let array = ty.dyn_cast::<ArrayType>(ctx)?;
        match &array.size {
            ArraySizeSlot::Known(size) if AstType(array.element).isa::<IndexType>(ctx) => *size,
            _ => return None,
        }
    };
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
fn dtype_attribute(
    ctx: &Context,
    body: &str,
    ty: &str,
) -> Option<Result<(CtValue, AstType), TypeError>> {
    let mnemonic = body
        .strip_prefix("#kgen.dtype.constant<")?
        .strip_suffix('>')?
        .trim();
    if ty != "!kgen.dtype" {
        return None;
    }
    Some(
        mojito_ast::ast::Dtype::from_kgen_mnemonic(mnemonic)
            .map(|dtype| (CtValue::Dtype(dtype), AstType(DTypeType::get(ctx).into())))
            .ok_or_else(|| TypeError::Unsupported(format!("unknown DType mnemonic `{mnemonic}`"))),
    )
}

fn typed_mlir_attribute(seam: &Seam<'_>, body: &str, ty: &str) -> Option<(CtValue, AstType)> {
    let ctx = seam.ctx();
    if ty == "index" {
        let index = AstType(IndexType::get(ctx).into());
        return Some((CtValue::Index(body.parse().ok()?), index));
    }
    if ty == "!kgen.target" {
        let target = body
            .strip_prefix("#kgen.target<")?
            .strip_suffix('>')
            .and_then(mojito_types::ct::KgenTarget::parse)?;
        return Some((
            CtValue::KgenTarget(Box::new(target)),
            AstType(TargetType::get(ctx).into()),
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
    let storage = seam.handle(&storage).ok()?;
    let slots = storage.storage_slots(ctx)?;
    let (SimdDtypeSlot::Known(PayloadDtype(dtype)), SimdWidthSlot::Known(width)) =
        (slots.dtype, slots.width)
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

/// What a run-time typing done only to evaluate an expression decided:
/// its type, the callee its call resolves to, and the contract the call
/// check bound it by ([`Checker::run_time_typing`]).
struct RunTimeTyping {
    ty: Ty,
    contract: Option<mojito_checked::checked::CheckedCallContract>,
    /// The operator's call is its reflected dunder on the right operand.
    reflected: bool,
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

/// The binders a compile-time application of `conversion`'s constructor
/// binds of its own list and their arguments: every own binder but an
/// origin ([`ParamDecl::instance_binders`]), the solved argument of each
/// argument binder and the value an origin's `mut=` binder takes from its
/// origin's source; none when the conversion solved none and the list
/// declares no `mut=` binder. `None` when a `mut=` binder's origin is not
/// bound.
fn conversion_own_arguments(
    conversion: &super::SelectedConversion,
) -> Option<(Vec<ParamDecl>, Vec<TyArg>)> {
    let decls = &conversion.own_decls;
    if conversion.own_arguments.is_empty() && ParamDecl::mutability_binders(decls).next().is_none()
    {
        return Some((Vec::new(), Vec::new()));
    }
    let mut solved = conversion.own_arguments.iter();
    ParamDecl::instance_binders(decls)
        .map(|decl| {
            let argument = if decl.is_origin_mutability_binder(decls) {
                conversion
                    .own_mutabilities
                    .iter()
                    .find(|(id, _)| id == decl.id())
                    .map(|(_, value)| TyArg::expr(value.clone()))
            } else {
                solved.next().cloned()
            };
            Some((decl.clone(), argument?))
        })
        .collect::<Option<Vec<_>>>()
        .map(|pairs| pairs.into_iter().unzip())
}

/// Whether `application` applies a module constant's lifted function
/// (`$comptime$NAME$module`), which names the constant at every read.
fn names_module_constant(application: &ParamExpr) -> bool {
    matches!(application.kind(),
    mojito_types::param_expr::ParamKind::Apply { function, .. }
        if matches!(
            mojito_symbol::symbol::lifted_owner(function),
            Some(mojito_symbol::symbol::LiftedOwner::Constant(_))
        ))
}
