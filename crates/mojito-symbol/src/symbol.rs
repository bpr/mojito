//! Canonical overload identity and lowered-symbol formatting.
//!
//! This module is the **single owner** of the `$ov$` signature-qualified name
//! scheme that overload resolution lowers to. The checker records a resolved
//! callee per call span, the names each overloaded `def`/method, and the VM
//! looks both up — all three must agree on the exact spelling, so none of them
//! may assemble or inspect these strings directly. A new hand-built overload
//! symbol elsewhere in `src/` is a bug (`tests/symbol_test.rs` scans for it).
//!
//! An overload signature is represented as typed data (`SignatureKey`, a list of
//! `TypeKey`s) before it is ever formatted. A `TypeKey` is built only from a
//! resolved type ([`TypeKey::of`]), which [`type_key`](crate::type_key) spells: the
//! declaration's
//! registered signature names its definition, and the winning signature names
//! the callee a call selects, so both spell one key. No key is spelled from an
//! annotation's syntax.

use mojito_ast::lang_items::{LangItem, LangMethod};
use std::collections::{HashMap, HashSet};

use mojito_ast::ast::{AnnotatedParam, ArgConvention, FnParam, Method, ParamKind, Stmt, StmtKind};
use sha2::{Digest, Sha256};

use crate::type_key::{KeyForm, KeyMode, hex_digest, sanitize, type_key};

/// The receiver of a method symbol selected through a trait bound, which the
/// concrete type replaces at run time (`__trait_dispatch.copy$ov$`).
pub const TRAIT_DISPATCH: &str = "__trait_dispatch";

/// The synthetic module initializer, whose slots are the module's bindings,
/// and under whose name the check names the closures declared at module
/// scope.
pub const MODULE_INITIALIZER: &str = "__toplevel__";

/// One declaration visible to phase-neutral runtime/backend dispatch.
#[derive(Debug, Clone, Copy)]
pub struct CallableCandidate<'a> {
    pub name: &'a str,
    pub n_params: usize,
}

/// What callable resolution asks of a symbol table, name by name, as
/// upstream finds an overload set by looking its name up.
pub trait CallableLookup {
    /// Whether a function is named exactly `name`.
    fn contains(&self, name: &str) -> bool;

    /// The `base$ov$…` overloads of `base`, with their runtime arities.
    fn overloads(&self, base: &str) -> impl Iterator<Item = CallableCandidate<'_>>;
}

/// Resolve a source callable name, preserving an exact declaration and using
/// arity only when precisely one overload is viable.
pub fn resolve_callable_symbol(table: &impl CallableLookup, name: &str, argc: usize) -> String {
    if table.contains(name) {
        return name.to_string();
    }
    let expected_params = if name.contains('.') { argc + 1 } else { argc };
    let mut matches = table
        .overloads(name)
        .filter(|candidate| candidate.n_params == expected_params);
    let Some(first) = matches.next() else {
        return name.to_string();
    };
    if matches.next().is_none() {
        return first.name.to_string();
    }
    // Several same-arity overloads: an unresolved dunder dispatch (a
    // `T: Equatable` body's `a == b` erased to the runtime receiver) is the
    // trait requirement's call, whose parameters are all `Self`; that
    // overload answers when it exists (`String.__eq__$ov$Self` beside
    // `String.__eq__$ov$StringSpan`).
    let self_shaped = format!("{name}{OV_SEP}{}", vec!["Self"; argc].join("$"));
    if table.contains(&self_shaped) {
        return self_shaped;
    }
    name.to_string()
}

/// Resolve a checker-selected own method against a concrete receiver's
/// template.
///
/// The selected symbol answers when the table holds it, else the
/// receiver's `{receiver}.{method}` by arity. A call through a bound is no
/// own selection: its member is the receiver's witness.
pub fn resolve_method_symbol(
    table: &impl CallableLookup,
    receiver_type: &str,
    method: &str,
    resolved: Option<&str>,
    argc: usize,
) -> String {
    if let Some(selected) = resolved.filter(|selected| table.contains(selected)) {
        return selected.to_string();
    }
    resolve_callable_symbol(table, &format!("{receiver_type}.{method}"), argc)
}

/// The entries of one member of a struct's member table, as callable
/// resolution looks them up.
///
/// Each is keyed by the method spelling it instantiates (`__eq__$ov$Self`)
/// and named `{struct}.{key}`, so the exact, arity, and `Self`-shaped rules
/// of [`resolve_callable_symbol`] select among a member's overloads as they
/// would among the struct's own methods.
pub struct MemberCandidates<'a> {
    owner: String,
    /// Each entry's `{struct}.{key}` name, symbol, and runtime arity.
    entries: Vec<(String, &'a str, usize)>,
}

impl<'a> MemberCandidates<'a> {
    /// The candidates of struct `owner`'s table entries, each a key, its
    /// instance's symbol, and that instance's runtime arity.
    pub fn new(owner: &str, entries: impl IntoIterator<Item = (&'a str, &'a str, usize)>) -> Self {
        Self {
            owner: owner.to_string(),
            entries: entries
                .into_iter()
                .map(|(key, symbol, n_params)| (format!("{owner}.{key}"), symbol, n_params))
                .collect(),
        }
    }

    /// The symbol of the instance a dispatch of `method` with `argc`
    /// arguments besides the receiver runs: the one entry under the key
    /// [`resolve_callable_symbol`] selects. `None` when no key is selected,
    /// or when several instances share it.
    pub fn resolve(&self, method: &str, argc: usize) -> Option<&'a str> {
        let selected = resolve_callable_symbol(self, &format!("{}.{method}", self.owner), argc);
        let mut instances = self
            .entries
            .iter()
            .filter(|(name, _, _)| *name == selected)
            .map(|(_, symbol, _)| *symbol);
        let symbol = instances.next()?;
        instances.next().is_none().then_some(symbol)
    }
}

impl CallableLookup for MemberCandidates<'_> {
    fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|(known, _, _)| known == name)
    }

    fn overloads(&self, base: &str) -> impl Iterator<Item = CallableCandidate<'_>> {
        self.entries
            .iter()
            .filter(move |(name, _, _)| is_overload_of(name, base))
            .map(|(name, _, n_params)| CallableCandidate {
                name,
                n_params: *n_params,
            })
    }
}

/// A method symbol split at its receiver separator (`Box` and
/// `__init__$y22:SIMD[DType.float32, 2]`): the last `.` outside brackets, so a
/// clone's baked type arguments (`DType.float32`) never split it.
pub fn split_method_symbol(symbol: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut separator = None;
    for (index, ch) in symbol.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => separator = Some(index),
            _ => {}
        }
    }
    separator.map(|index| (&symbol[..index], &symbol[index + 1..]))
}

/// The source name of the requirement the dispatch symbol `requirement`
/// names: its method part without the overload suffix.
pub fn requirement_method(requirement: &str) -> &str {
    split_method_symbol(requirement)
        .map_or(requirement, |(_, method)| method)
        .split(OV_SEP)
        .next()
        .unwrap_or_default()
}

/// The generator `template` names with its unused arguments removed, the
/// clone a direct call instantiates: upstream's `_REMOVED_ARG` suffix,
/// sanitized as an instance spelling is.
pub fn removed_argument_symbol(template: &str) -> String {
    format!("{template}{REMOVED_ARG_SUFFIX}")
}

/// The generator `symbol` is a clone of without its unused arguments
/// ([`removed_argument_symbol`]), a clone of a clone included; `symbol`
/// itself when it is none.
pub fn removed_argument_generator(symbol: &str) -> &str {
    let mut generator = symbol;
    while let Some(base) = generator.strip_suffix(REMOVED_ARG_SUFFIX) {
        generator = base;
    }
    generator
}

/// The canonical mangled spelling of one parameter type. Only this module can
/// construct one, so every signature part obeys the same sanitization rules.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TypeKey(String);

impl TypeKey {
    /// The mangled spelling. Two keys compare equal exactly when the
    /// declaration and call-resolution sides agree on the type, which is what
    /// makes a checker-recorded parameter type matchable against the
    /// declaration annotation it came from.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Mangle the type `ty` of the form `form`, a declaration's registered
    /// parameter or the one a call selected, so checker-recorded callees name
    /// real functions. The enclosing struct's type
    /// `receiver`, however spelled, keys as `Self`, so a method's same-arity
    /// `self`-typed overload keys as `$ov$Self`, as the bare `Self` annotation
    /// does.
    pub fn of<F: KeyForm>(form: &F, ty: &F::Ty, receiver: Option<&F::Ty>) -> Self {
        Self(sanitize(&type_key(form, ty, receiver, KeyMode::Overload)))
    }
}

/// An overload signature as typed data: the ordered parameter type keys.
/// Format it only through [`function_symbol`]/[`method_symbol`] (or the
/// `lowered_*` helpers below).
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SignatureKey {
    types: Vec<TypeKey>,
    /// The homogeneous keyword-variadic collector type, kept outside the
    /// positional sequence so `def f(x: T)` and `def f(var **x: T)` cannot
    /// collide after lowering.
    kw_variadic: Option<TypeKey>,
    /// Keyword-only parameter names. Overloads whose parameter types agree
    /// may still differ by keyword-only names (`s[byte=i]` vs
    /// `s[codepoint=i]`), so the names are part of callable identity; the
    /// suffix stays empty for signatures without keyword-only parameters,
    /// leaving every existing symbol unchanged.
    keywords: Vec<String>,
    /// Indexes of the regular parameters taken `var` (owned). Current Mojo
    /// overloads a free function on a read versus an owned parameter of the
    /// same type, so ownership is part of that callable's identity.
    owned: Vec<usize>,
    /// The explicit compile-time parameter names of an overload that takes
    /// no run-time parameter. Such overloads differ only in what a call
    /// binds in brackets (`bit_width_of[type: AnyType]()` beside
    /// `bit_width_of[dtype: DType]()`), so their binders are their identity;
    /// the suffix stays empty for every other signature.
    parameters: Vec<String>,
    /// Indexes of the explicit compile-time parameters that are packs
    /// (`*mask: SIMDLength`). Overloads may differ only there
    /// (`shuffle[*mask: SIMDLength](self, other: Self)` beside
    /// `shuffle[mask: Array[SIMDLength, Self.length]](self, other: Self)`), so a pack is part of
    /// identity whatever the run-time parameters; the suffix stays empty for
    /// a signature without one.
    packs: Vec<usize>,
    /// The custom receiver type of a method under
    /// `@__allow_legacy_custom_self_type` (`self: Box[Int]`). Its
    /// overloads may differ by the receiver's type alone, so that type is
    /// part of identity; the suffix stays empty for a `Self` receiver.
    receiver: Option<TypeKey>,
    /// Whether this is a trait default's wrapper beside a conformer's own
    /// member of its parameter shape, one that does not satisfy the
    /// default: the two differ in their result or effects alone, which
    /// identity spells for the generated one (`$gen`); the suffix stays
    /// empty for every other signature.
    generated: bool,
}

impl SignatureKey {
    /// The signature of the parameter types `tys` of the form `form`, the
    /// enclosing struct's type `receiver` keyed as `Self` ([`TypeKey::of`]).
    /// A callable without an enclosing struct has no `receiver`: a free
    /// function, and an abstract trait dispatch, whose parameters already
    /// carry the abstract `Self`.
    pub fn of<'a, F: KeyForm>(
        form: &F,
        tys: impl IntoIterator<Item = &'a F::Ty>,
        receiver: Option<&F::Ty>,
    ) -> Self
    where
        F::Ty: 'a,
    {
        Self {
            types: tys
                .into_iter()
                .map(|ty| TypeKey::of(form, ty, receiver))
                .collect(),
            kw_variadic: None,
            keywords: Vec::new(),
            owned: Vec::new(),
            parameters: Vec::new(),
            packs: Vec::new(),
            receiver: None,
            generated: false,
        }
    }

    /// The signature of one parameter, of the enclosing type `Self`, which
    /// every form keys alike.
    pub fn of_self() -> Self {
        Self {
            types: vec![TypeKey("Self".to_string())],
            ..Self::default()
        }
    }

    /// Attach which regular parameters are owned (`var`) to a free function's
    /// identity, from the per-parameter conventions in declaration order. The
    /// suffix stays empty when no parameter is owned.
    #[must_use]
    pub fn with_owned_params(mut self, conventions: &[Option<ArgConvention>]) -> Self {
        self.owned = conventions
            .iter()
            .enumerate()
            .filter(|(_, convention)| matches!(convention, Some(ArgConvention::Var)))
            .map(|(index, _)| index)
            .collect();
        self
    }

    /// Attach the homogeneous keyword-variadic collector to callable identity.
    #[must_use]
    pub fn with_kw_variadic<F: KeyForm>(mut self, form: &F, ty: Option<&F::Ty>) -> Self {
        self.kw_variadic = ty.map(|ty| TypeKey::of(form, ty, None));
        self
    }

    /// Attach a method's custom receiver type (see [`SignatureKey`]'s
    /// `receiver`), canonicalized as its parameters are.
    #[must_use]
    pub fn with_custom_receiver<F: KeyForm>(
        mut self,
        form: &F,
        ty: Option<&F::Ty>,
        self_ty: Option<&F::Ty>,
    ) -> Self {
        self.receiver = ty.map(|ty| TypeKey::of(form, ty, self_ty));
        self
    }

    /// Mark this signature a trait default's wrapper beside a same-shape
    /// own member (see [`SignatureKey`]'s `generated`).
    #[must_use]
    pub const fn with_generated(mut self, generated: bool) -> Self {
        self.generated = generated;
        self
    }

    /// Attach the keyword-only parameter names to this signature's identity.
    #[must_use]
    pub fn with_keyword_names(mut self, names: Vec<String>) -> Self {
        self.keywords = names;
        self
    }

    /// Attach the explicit compile-time parameter names `names`, spelled as
    /// declared (a pack's with its leading `*`): which are packs, and every
    /// name when this signature has no run-time parameter (see
    /// [`SignatureKey`]'s `parameters` and `packs`).
    #[must_use]
    pub fn with_parameter_names<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let names: Vec<&str> = names.into_iter().collect();
        self.packs = names
            .iter()
            .enumerate()
            .filter(|(_, name)| name.starts_with('*'))
            .map(|(index, _)| index)
            .collect();
        if self.types.is_empty() && self.kw_variadic.is_none() {
            self.parameters = names
                .iter()
                .map(|name| name.trim_start_matches('*').to_string())
                .collect();
        }
        self
    }

    fn suffix(&self) -> String {
        let parts = self
            .types
            .iter()
            .map(|k| k.0.as_str())
            .collect::<Vec<_>>()
            .join("$");
        let mut suffix = format!("{OV_SEP}{parts}");
        if let Some(keyword_variadic) = &self.kw_variadic {
            suffix.push_str(KEYWORD_COLLECTOR_TAG);
            suffix.push_str(&keyword_variadic.0);
        }
        if !self.keywords.is_empty() {
            suffix.push_str("$kw$");
            suffix.push_str(&self.keywords.join("$"));
        }
        for index in &self.owned {
            suffix.push_str("$var");
            suffix.push_str(&index.to_string());
        }
        if !self.parameters.is_empty() {
            suffix.push_str("$ct$");
            suffix.push_str(&self.parameters.join("$"));
        }
        for index in &self.packs {
            suffix.push_str("$ctv");
            suffix.push_str(&index.to_string());
        }
        if let Some(receiver) = &self.receiver {
            suffix.push_str("$self$");
            suffix.push_str(&receiver.0);
        }
        if self.generated {
            suffix.push_str("$gen");
        }
        suffix
    }

    fn with_receiver(&self, convention: Option<ArgConvention>) -> Self {
        let receiver = match convention {
            None | Some(ArgConvention::Imm) => "SelfRead",
            Some(ArgConvention::Mut) => "SelfMut",
            Some(ArgConvention::Var) => "SelfVar",
            Some(ArgConvention::Out) => "SelfOut",
            Some(ArgConvention::Ref) => "SelfRef",
            Some(ArgConvention::Deinit) => "SelfDeinit",
        };
        let mut parts = vec![TypeKey(receiver.to_string())];
        parts.extend(self.types.iter().cloned());
        Self {
            types: parts,
            kw_variadic: self.kw_variadic.clone(),
            keywords: self.keywords.clone(),
            owned: self.owned.clone(),
            parameters: self.parameters.clone(),
            packs: self.packs.clone(),
            receiver: self.receiver.clone(),
            generated: self.generated,
        }
    }
}

/// The template a struct symbol names: a backend-monomorphized instance
/// (`List$mono$…`) names the struct it instantiates.
pub fn struct_template(name: &str) -> &str {
    name.split_once("$mono$")
        .map_or(name, |(template, _)| template)
}

/// Whether the struct symbol `name` is the bundled `nominal` struct, by its
/// bare or module-qualified spelling, a backend-monomorphized instance
/// included.
pub fn is_nominal_instance(name: &str, nominal: &str) -> bool {
    let template = struct_template(name);
    template
        .strip_suffix(nominal)
        .is_some_and(|module| module.is_empty() || module.ends_with('$'))
}

/// The name the struct of the linked name `linked` is declared by, without its
/// module or a specialization suffix (`Name$...`).
pub fn unqualified_struct_name(linked: &str) -> &str {
    let base = linked
        .strip_prefix("__module$")
        .map_or(linked, |rest| rest.rsplit('$').next().unwrap_or(rest));
    base.split('$').next().unwrap_or(base)
}

/// Whether `name` is the bundled nominal `String` struct — the linked
/// qualified identity, or the bare name in unlinked/focused contexts.
pub fn is_stdlib_string_struct(name: &str) -> bool {
    name == LangItem::String.name() || name == LangItem::String.linked()
}

/// Whether `name` is the bundled `StringSpan` view struct, whose
/// `StringLiteral` constructor the backends replace with a literal bridge.
pub fn is_stdlib_string_span_struct(name: &str) -> bool {
    name == LangItem::StringSpan.linked()
}

/// The lowered symbol of an overloaded free function: `pick$ov$Int`.
pub fn function_symbol(base: &str, sig: &SignatureKey) -> String {
    format!("{base}{}", sig.suffix())
}

/// Whether `symbol` names `VariadicList`'s `@implicit` constructor
/// ([`LangMethod::VariadicListInit`]), which a call building the list its
/// callee's homogeneous `*xs` takes names, as upstream's does.
pub fn is_variadic_list_constructor(symbol: &str) -> bool {
    let constructor = LangMethod::VariadicListInit;
    split_method_symbol(symbol).is_some_and(|(owner, method)| {
        owner == constructor.owner().linked() && method == constructor.member()
    })
}

/// Whether a constructor declaration is its struct's list-literal
/// initializer, the one a collection display (`[a, b]`) selects: variadic,
/// with a `__list_literal__` keyword.
pub fn is_list_literal_constructor(param_names: &[String], variadic: bool) -> bool {
    variadic && param_names.iter().any(|name| name == "__list_literal__")
}

/// Whether a constructor declaration is its struct's set-literal
/// initializer, the one a set display (`{a, b}`) selects: variadic, with a
/// `__set_literal__` keyword.
pub fn is_set_literal_constructor(param_names: &[String], variadic: bool) -> bool {
    variadic && param_names.iter().any(|name| name == "__set_literal__")
}

/// Whether a constructor declaration is its struct's dict-literal
/// initializer, the one a dictionary display (`{k: v}`) selects:
/// non-variadic, with a `__dict_literal__` keyword.
pub fn is_dict_literal_constructor(param_names: &[String], variadic: bool) -> bool {
    !variadic && param_names.iter().any(|name| name == "__dict_literal__")
}

/// Whether a constructor declaration is one a slice literal (`[a:b:c]`)
/// may call for a parameter of its struct's type: not variadic, with a
/// `__slice_literal__` keyword after the three operand parameters.
pub fn is_slice_literal_constructor(param_names: &[String], variadic: bool) -> bool {
    !variadic
        && param_names
            .iter()
            .position(|name| name == "__slice_literal__")
            .is_some_and(|marker| marker >= 3)
}

/// Whether `symbol` is a single-parameter constructor whose parameter is the
/// nominal `String` (`StringSpan.__init__$ov$String`): the shape of an
/// `@implicit` view constructor borrowing a String.
pub fn single_nominal_string_ctor(symbol: &str) -> bool {
    symbol.ends_with(".__init__$ov$String")
}

/// The lowered symbol of an overloaded struct method (including `__init__` and
/// the other lifecycle methods): `Box.value$ov$Int`.
pub fn method_symbol(type_name: &str, method: &str, sig: &SignatureKey) -> String {
    format!("{type_name}.{method}{}", sig.suffix())
}

/// Methods whose callable identity includes the receiver convention.
///
/// Current Mojo overloads them purely on the receiver (borrowed vs owned
/// `__iter__`, `ref` vs `deinit` `unsafe_assume_init`) with identical explicit
/// parameters, so the convention participates in registration and symbol
/// mangling. A `$`-suffixed spelling keeps its source method's rule.
pub fn receiver_overloaded_method(method: &str) -> bool {
    matches!(
        method.split('$').next().unwrap_or(method),
        "__iter__" | "__len__" | "unsafe_assume_init"
    )
}

/// Convention-qualified symbol for a receiver-overloaded method (see
/// [`receiver_overloaded_method`]): identical explicit parameters are
/// disambiguated by the receiver convention.
pub fn receiver_method_symbol(
    type_name: &str,
    method: &str,
    convention: Option<ArgConvention>,
    sig: &SignatureKey,
) -> String {
    method_symbol(type_name, method, &sig.with_receiver(convention))
}

/// Callable identity for a static overload sharing its explicit parameter
/// shape with an instance method (current Tuple's two `__len__` spellings).
pub fn static_method_symbol(type_name: &str, method: &str, sig: &SignatureKey) -> String {
    // Static methods have no source receiver convention. `SelfOut` is an
    // identity-only discriminator which cannot collide with a real static or
    // instance `__len__` declaration.
    method_symbol(
        type_name,
        method,
        &sig.with_receiver(Some(ArgConvention::Out)),
    )
}

/// Convention-qualified symbol for `__iter__` overloads.
///
/// Current Mojo permits borrowed and owned `__iter__` methods with identical
/// explicit parameters; receiver convention is therefore part of this method's
/// callable identity.
pub fn iterator_method_symbol(
    type_name: &str,
    convention: Option<ArgConvention>,
    sig: &SignatureKey,
) -> String {
    receiver_method_symbol(type_name, "__iter__", convention, sig)
}

/// Whether a selected method symbol dispatches through a trait bound: its
/// receiver is the abstract `__trait_dispatch`, and a concrete receiver's
/// witness table records the member answering it.
pub fn is_trait_dispatch_symbol(symbol: &str) -> bool {
    split_method_symbol(symbol).is_some_and(|(receiver, _)| receiver == TRAIT_DISPATCH)
}

/// Whether `symbol` dispatches to a requirement collecting `**kwargs`: a
/// dispatch symbol spells its requirement's whole signature.
pub fn dispatches_keyword_collector(symbol: &str) -> bool {
    is_trait_dispatch_symbol(symbol) && symbol.contains(KEYWORD_COLLECTOR_TAG)
}

/// Respell a method symbol under another receiver, preserving the method
/// and signature suffix.
///
/// It spells an instance's member names (`List.grow` as
/// `List$mono$TInt.grow`).
///
/// Keeping this parsing here preserves this module's ownership of the overload
/// encoding.
pub fn retarget_method_symbol(symbol: &str, type_name: &str) -> Option<String> {
    let (_, method_and_signature) = split_method_symbol(symbol)?;
    Some(format!("{type_name}.{method_and_signature}"))
}

/// The overload set a lowered function declaration belongs to, by the
/// source name a lookup finds it under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverloadFamily<'a> {
    /// A free function `name`.
    Free(&'a str),
    /// A method or trait requirement `Type.method`.
    Method(&'a str),
}

/// The overload set the function lowered as `lowered_name` belongs to: the
/// name before its signature qualifier, a free function's or a
/// `Type.method`. A lifted function belongs to none.
pub fn overload_family(lowered_name: &str) -> Option<OverloadFamily<'_>> {
    if lifted_owner(lowered_name).is_some() {
        return None;
    }
    let base = lowered_name
        .split_once(OV_SEP)
        .map_or(lowered_name, |(base, _)| base);
    Some(if split_method_symbol(base).is_some() {
        OverloadFamily::Method(base)
    } else {
        OverloadFamily::Free(base)
    })
}

/// The overloaded declarations of a program, scanned from its top level: which
/// free-function names and `Type.method` names have more than one definition
/// (and at which arities).
///
/// A trait's requirements count under `Trait.method`, so an overloaded
/// requirement owns its binders under the symbol the check spells from its
/// typed signature.
///
/// Definitions of non-overloaded names keep their plain source name, so
/// lowering consults this before qualifying anything.
///
/// Its encoding is sorted, so equal sets encode the same bytes.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OverloadSets {
    #[serde(serialize_with = "sorted_arities")]
    functions: HashMap<String, HashSet<usize>>,
    #[serde(serialize_with = "sorted_names")]
    all_functions: HashSet<String>,
    #[serde(serialize_with = "sorted_arities")]
    methods: HashMap<String, HashSet<usize>>,
}

/// What lowering a program asks of its overload sets, name by name.
///
/// [`OverloadSets`] answers from its own maps; an importer's program
/// answers from its own sets first and from the declaration of its package
/// that owns the name on a miss, as upstream resolves a name's overload set
/// from the declarations a lookup finds.
pub trait OverloadLookup {
    /// Whether free function `name` is overloaded and defines arity `arity`.
    fn function_is_overloaded(&self, name: &str, arity: usize) -> bool;

    /// Whether `name` denotes any linked free-function declaration. The
    /// emitter uses this to distinguish a function value from a non-local
    /// runtime name.
    fn is_function(&self, name: &str) -> bool;

    /// Whether method `source_name` (`Type.method`) is overloaded and defines
    /// arity `arity` (`self` excluded, matching the declared parameter list).
    fn method_is_overloaded(&self, source_name: &str, arity: usize) -> bool;
}

impl OverloadSets {
    pub fn scan(program: &[Stmt]) -> Self {
        let mut sets = Self::default();
        sets.scan_more(program);
        sets
    }

    /// Add the declarations of `program`, which declares none of the names
    /// already here: an importer's own statements over its package.
    pub fn scan_more(&mut self, program: &[Stmt]) {
        let mut functions: HashMap<String, Vec<usize>> = HashMap::new();
        let mut methods: HashMap<String, Vec<usize>> = HashMap::new();
        for stmt in program {
            match &stmt.kind {
                StmtKind::Def { name, params, .. } => {
                    functions
                        .entry(name.clone())
                        .or_default()
                        .push(params.len());
                }
                StmtKind::Struct {
                    name, methods: ms, ..
                } => {
                    for method in ms {
                        let method_name = lifecycle_method_name(method);
                        methods
                            .entry(format!("{name}.{method_name}"))
                            .or_default()
                            .push(method.params.len());
                    }
                }
                StmtKind::Trait {
                    name, methods: ms, ..
                } => {
                    for method in ms {
                        methods
                            .entry(format!("{name}.{}", method.name))
                            .or_default()
                            .push(method.params.len());
                    }
                }
                _ => {}
            }
        }
        self.all_functions.extend(functions.keys().cloned());
        self.functions.extend(keep_overloaded(functions));
        self.methods.extend(keep_overloaded(methods));
    }

    /// Record every declaration of method `source_name` (`Type.method`) by
    /// its arity, the struct's spelled ones and those its check synthesizes
    /// alike: the name is overloaded when it is declared more than once.
    pub fn declare_method(&mut self, source_name: &str, arities: Vec<usize>) {
        if let Some((name, arities)) =
            keep_overloaded(HashMap::from([(source_name.to_string(), arities)]))
                .into_iter()
                .next()
        {
            self.methods.insert(name, arities);
        }
    }

    /// The sets the declarations `members` imply, each a function's
    /// overload family and source arity: what [`Self::scan`] finds of a
    /// program.
    pub fn declared<'a>(members: impl IntoIterator<Item = (OverloadFamily<'a>, usize)>) -> Self {
        let mut functions: HashMap<String, Vec<usize>> = HashMap::new();
        let mut methods: HashMap<String, Vec<usize>> = HashMap::new();
        for (family, arity) in members {
            let (counts, name) = match family {
                OverloadFamily::Free(name) => (&mut functions, name),
                OverloadFamily::Method(name) => (&mut methods, name),
            };
            counts.entry(name.to_string()).or_default().push(arity);
        }
        Self {
            all_functions: functions.keys().cloned().collect(),
            functions: keep_overloaded(functions),
            methods: keep_overloaded(methods),
        }
    }

    /// The first name, sorted, whose facts here differ from `other`'s;
    /// `None` when the two agree.
    pub fn differing_name(&self, other: &Self) -> Option<String> {
        fn differing<V: PartialEq>(
            left: &HashMap<String, V>,
            right: &HashMap<String, V>,
        ) -> impl Iterator<Item = String> {
            let names: std::collections::BTreeSet<&String> =
                left.keys().chain(right.keys()).collect();
            names
                .into_iter()
                .filter(|name| left.get(*name) != right.get(*name))
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
        }
        differing(&self.functions, &other.functions)
            .chain(
                self.all_functions
                    .symmetric_difference(&other.all_functions)
                    .cloned(),
            )
            .chain(differing(&self.methods, &other.methods))
            .min()
    }
}

impl OverloadLookup for OverloadSets {
    fn function_is_overloaded(&self, name: &str, arity: usize) -> bool {
        self.functions
            .get(name)
            .is_some_and(|arities| arities.contains(&arity))
    }

    fn is_function(&self, name: &str) -> bool {
        self.all_functions.contains(name)
    }

    fn method_is_overloaded(&self, source_name: &str, arity: usize) -> bool {
        self.methods
            .get(source_name)
            .is_some_and(|arities| arities.contains(&arity))
    }
}

/// The name a method is *registered and counted* under.
///
/// Current Mojo spells the copy constructor as an `__init__` overload with an
/// `out self, copy: Self` shape, which the whole pipeline models as
/// `__copyinit__`.
pub fn lifecycle_method_name(m: &Method) -> &str {
    lifecycle_name(LifecycleShape::of(m))
}

/// The signature facts of a struct method that decide whether it is a
/// lifecycle constructor.
#[derive(Debug)]
pub struct LifecycleShape<'a, P = FnParam> {
    pub name: &'a str,
    pub has_self: bool,
    pub self_convention: Option<ArgConvention>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub params: &'a [P],
    /// Whether the method declares a result type.
    pub returns: bool,
}

impl<P> Clone for LifecycleShape<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for LifecycleShape<'_, P> {}

impl<'a> LifecycleShape<'a> {
    pub fn of(m: &'a Method) -> Self {
        Self {
            name: &m.name,
            has_self: m.has_self,
            self_convention: m.self_convention,
            positional_only: m.positional_only,
            keyword_only: m.keyword_only,
            params: &m.params,
            returns: m.ret.is_some(),
        }
    }
}

/// [`lifecycle_method_name`] over any method's declared shape.
pub fn lifecycle_name<P: AnnotatedParam>(shape: LifecycleShape<'_, P>) -> &str {
    if is_mojo_copy_constructor(&shape) {
        "__copyinit__"
    } else if is_mojo_move_constructor(&shape) {
        "__moveinit__"
    } else {
        shape.name
    }
}

/// The binder owner of overloaded declaration `name`, its `ordinal`-th
/// in source order (a function among the module's same-named `def`s, a
/// method or trait requirement by its index in its declaration).
///
/// The owner is relative to the declaration and fixed before its signature
/// is typed, as upstream names a generator's parameters by their
/// declaration; the symbol the typed signature spells names the
/// declaration, never its binders. No lowered symbol spells it.
pub fn declaration_owner(name: &str, ordinal: usize) -> String {
    format!("{name}{DECLARATION_OWNER_SEP}{ordinal}")
}

/// The declaration name a [`declaration_owner`] spells, or `None` when
/// `owner` is not one.
pub fn declaration_owner_name(owner: &str) -> Option<&str> {
    let (name, ordinal) = owner.rsplit_once(DECLARATION_OWNER_SEP)?;
    (!ordinal.is_empty() && ordinal.bytes().all(|byte| byte.is_ascii_digit())).then_some(name)
}

/// Whether the binder owned by `owner` is one of `symbol`'s own.
///
/// It is when `owner` is the symbol itself (a non-overloaded declaration's
/// name) or the [`declaration_owner`] of the overload base `symbol`
/// qualifies. A declaration's binder list holds its own and its struct's,
/// so the base selects its own among them. A generator's clone without
/// its unused arguments ([`removed_argument_symbol`]) owns the generator's.
pub fn owns_binder(symbol: &str, owner: &str) -> bool {
    let symbol = removed_argument_generator(symbol);
    owner == symbol
        || declaration_owner_name(owner).is_some_and(|name| {
            overload_qualifier(symbol)
                .is_some_and(|qualifier| &symbol[..symbol.len() - qualifier.len()] == name)
        })
}

/// The binder owner of a compile-time-applicable callable's entry.
///
/// The entry is the `ordinal`-th listed under `listed`, the name a call
/// spells, so the owner is relative to its declaration; no lowered symbol
/// spells it.
pub fn applicable_owner(listed: &str, ordinal: usize) -> String {
    format!("{listed}@applicable{ordinal}")
}

/// The lifted name of a nested `def` (`inner` declared inside `outer`).
pub fn nested_lifted_name(outer: &str, inner: &str) -> String {
    format!("{outer}${inner}")
}

/// A same-spelled nested declaration's lifted name.
///
/// `ordinal` counts the declarations of the same spelling its enclosing
/// body makes before it, which the check knows; block shadowing and
/// synthesized syntax follow the one scheme.
pub fn nested_lifted_declaration_name(outer: &str, inner: &str, ordinal: usize) -> String {
    format!("{outer}${inner}$decl{ordinal}")
}

/// The storage struct of the capture-list closure lifted as `lifted`, one
/// field per capture, as upstream's `ClosureEmitter` names `fn::__storage`.
pub fn closure_storage_name(lifted: &str) -> String {
    format!("{lifted}$__storage")
}

/// The check-time storage struct of the closure the node `syntax` declares.
///
/// It names the struct while the check types the closure, before its lift
/// names it ([`closure_storage_name`]), as upstream's `emitClosure` nests
/// the struct in the closure's declaration. Unique within one checked
/// program.
pub fn nested_closure_storage_name(syntax: mojito_common::token::SyntaxId) -> String {
    closure_storage_name(&format!("$closure${}", syntax.0))
}

/// The check-time symbol of the nested `def` or lambda the node `syntax`
/// declares.
///
/// It names the body while the check types a reference to it, before its
/// lift names it ([`nested_lifted_name`]), as upstream's emitter refers to
/// the nested op's own symbol until `liftClosure` renames every use.
/// Unique within one checked program.
pub fn nested_check_name(syntax: mojito_common::token::SyntaxId) -> String {
    format!("{NESTED_CHECK_PREFIX}{}", syntax.0)
}

/// Whether `symbol` is a [`nested_check_name`].
///
/// The prefix starts it: a function called `nested` lifts
/// `$comptime$nested$c0`.
pub fn is_nested_check_name(symbol: &str) -> bool {
    symbol.starts_with(NESTED_CHECK_PREFIX)
}

/// The method of its storage struct a closure's body is.
///
/// The closure is lifted as `lifted` and declared `source`; its storage is
/// [`closure_storage_name`], as upstream's `liftClosureIntoMethod` nests the
/// body in `fn::__storage`.
pub fn closure_method_name(lifted: &str, source: &str) -> String {
    format!("{}.{source}", closure_storage_name(lifted))
}

/// Whether struct `name` is a closure's storage ([`closure_storage_name`]).
pub fn is_closure_storage_name(name: &str) -> bool {
    name.ends_with("$__storage")
}

/// The struct a function whose signature is spelled `spelling` inflates to at a
/// `def(...)` bound.
///
/// As upstream's `inflated$<signature>|<hash>`, it is one declaration per
/// signature, parameterized by the callee it calls ([`INFLATED_CALLEE`]).
/// `mojito_dialect::mangling::inflated_function_name` spells a signature.
pub fn inflated_function_name(spelling: &str) -> String {
    let digest = Sha256::digest(spelling.as_bytes());
    format!("{INFLATED_PREFIX}{}", hex_digest(&digest[..8]))
}

/// Whether struct `name` is a function's inflated type
/// ([`inflated_function_name`]).
pub fn is_inflated_function_name(name: &str) -> bool {
    name.starts_with(INFLATED_PREFIX)
}

/// The value parameter of an inflated function type that names its callee,
/// upstream's `#__CALL__#`, which is also the type's `__call__` witness.
pub const INFLATED_CALLEE: &str = "__CALL__";

/// The traits an inflated function type conforms to, as at the pin: it
/// has no field, so it is trivially register-passable and copyable.
pub const INFLATED_FUNCTION_CONFORMANCES: [&str; 5] = [
    "Movable",
    "Copyable",
    "ImplicitlyCopyable",
    LangItem::RegisterPassable.linked(),
    LangItem::TrivialRegisterPassable.linked(),
];

/// Whose a lifted compile-time function is, as its name says
/// ([`lifted_owner`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiftedOwner<'a> {
    /// A module constant's initializer: `$comptime$<constant>$module`.
    Constant(&'a str),
    /// An evaluated parameter default: `$default$<owner>$<parameter>`.
    Default { owner: &'a str, parameter: &'a str },
    /// A function the check lifts from the body of the function `owner`,
    /// numbered within it, the same in every compilation
    /// (`$comptime$<function>$c<k>`).
    Numbered(&'a str),
}

/// The lifted function of the module constant `constant`'s initializer.
pub fn lifted_constant_name(constant: &str) -> String {
    format!("$comptime${constant}$module")
}

/// The `index`th function the check lifts from the body of `function`: a
/// compile-time expression or a local display binding.
pub fn lifted_check_name(function: &str, index: usize) -> String {
    format!("$comptime${function}$c{index}")
}

/// The function an evaluated default of `owner`'s `parameter` lowers to.
pub fn lifted_default_name(owner: &str, parameter: &str) -> String {
    format!("$default${owner}${parameter}")
}

/// Whose the lifted function `name` is, or `None` when `name` names no
/// lifted function.
pub fn lifted_owner(name: &str) -> Option<LiftedOwner<'_>> {
    let name = removed_argument_generator(name);
    if let Some(rest) = name.strip_prefix("$default$") {
        let (owner, parameter) = rest.rsplit_once('$')?;
        return Some(LiftedOwner::Default { owner, parameter });
    }
    let (owner, tail) = name
        .strip_prefix("$comptime$")?
        .rsplit_once('$')
        .filter(|(owner, _)| !owner.is_empty())?;
    Some(match (owner, tail) {
        (constant, "module") => LiftedOwner::Constant(constant),
        (owner, _) => LiftedOwner::Numbered(owner),
    })
}

/// A deliberate **poison name** for an overloaded call the checker recorded no
/// target for (only reachable off the checked path).
///
/// It can never name a real function, so the VM reports it instead of guessing
/// among overloads.
pub fn unresolved_overload_marker(name: &str, argc: usize) -> String {
    format!("{name}#{argc}")
}

/// Whether `symbol` is a signature-qualified overload of source name `base`
/// (used by the VM's arity fallback to enumerate an overload set).
pub fn is_overload_of(symbol: &str, base: &str) -> bool {
    symbol
        .strip_prefix(base)
        .is_some_and(|rest| rest.starts_with(OV_SEP))
}

/// The signature qualifier of an overload symbol (`$ov$T$Int` in
/// `First.pick$ov$T$Int`), or `None` when `symbol` names no overload.
///
/// It names one declaration of an overloaded method whatever receiver
/// spelling the symbol carries, so a per-call clone request and the
/// template it selects compare on it.
pub fn overload_qualifier(symbol: &str) -> Option<&str> {
    symbol.find(OV_SEP).map(|start| &symbol[start..])
}

/// The lowered symbol of `type_name`'s `method` whose overload qualifier is
/// `qualifier` ([`overload_qualifier`]), or of its only declaration when
/// `qualifier` is `None`.
pub fn qualified_method_symbol(type_name: &str, method: &str, qualifier: Option<&str>) -> String {
    format!("{type_name}.{method}{}", qualifier.unwrap_or_default())
}

/// The method name and overload qualifier of `type_name`'s method whose
/// lowered symbol is `symbol` ([`qualified_method_symbol`]'s inverse), or
/// `None` when `symbol` is not one of `type_name`'s methods.
pub fn method_of_symbol<'s>(
    type_name: &str,
    symbol: &'s str,
) -> Option<(&'s str, Option<&'s str>)> {
    let rest = symbol.strip_prefix(type_name)?.strip_prefix('.')?;
    let qualifier = overload_qualifier(rest);
    let method = &rest[..rest.len() - qualifier.map_or(0, str::len)];
    (!method.is_empty() && !method.contains('.')).then_some((method, qualifier))
}

/// If `symbol` is a signature-qualified `__init__` overload (`Type.__init__$ov$…`),
/// the struct it constructs.
pub fn init_overload_struct(symbol: &str) -> Option<&str> {
    let (struct_name, rest) = symbol.rsplit_once(".__init__")?;
    rest.starts_with(OV_SEP).then_some(struct_name)
}

/// The struct a constructor symbol builds, and the lifecycle name it runs.
///
/// A bare `__init__` and its signature-qualified overload both answer here.
///
/// The copy and move constructors answer here too: a construction that names
/// one builds its receiver the same way.
pub fn lifecycle_constructor(symbol: &str) -> Option<(&str, &str)> {
    ["__init__", "__copyinit__", "__moveinit__"]
        .iter()
        .find_map(|lifecycle| {
            crate::symbol_ref::member_owner(symbol, lifecycle)
                .map(|struct_name| (struct_name, *lifecycle))
        })
}

/// Whether the member `method` is an initializer: `__init__`, or the copy
/// or move constructor, each an `__init__` overload upstream, whose
/// declaration restates its struct's parameters ahead of its own.
pub fn is_initializer_member(method: &str) -> bool {
    matches!(method, "__init__" | "__copyinit__" | "__moveinit__")
}

/// Whether `symbol` names a lifecycle initializer, whose receiver is `out self`.
///
/// Recognizes `Type.__init__`, `Type.__copyinit__`, and `Type.__moveinit__`,
/// bare or with a `$`-mangled overload or specialization suffix, but not a
/// function lifted from one ([`lifted_owner`]), which has no receiver.
pub fn is_initializer_symbol(symbol: &str) -> bool {
    lifted_owner(symbol).is_none() && lifecycle_constructor(symbol).is_some()
}

/// What precedes the element type of a `**kwargs` collector in a signature
/// suffix.
const KEYWORD_COLLECTOR_TAG: &str = "$kwv$";

/// What starts a [`nested_check_name`].
const NESTED_CHECK_PREFIX: &str = "$nested$";

/// The suffix [`removed_argument_symbol`] spells.
const REMOVED_ARG_SUFFIX: &str = "$REMOVED$ARG";

/// The separator that marks a signature-qualified overload symbol.
///
/// `pick$ov$Int`, `Box.__init__$ov$String`. The native monomorphizer reads it
/// to tell such an overload from a per-instantiation clone.
pub const OV_SEP: &str = "$ov$";

/// The separator between a [`declaration_owner`]'s declaration name and
/// its ordinal: `pick@decl1`, `Box.get@decl0`.
pub const DECLARATION_OWNER_SEP: &str = "@decl";

fn sorted_arities<S: serde::Serializer>(
    map: &HashMap<String, HashSet<usize>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(
        &map.iter()
            .map(|(name, arities)| {
                (
                    name,
                    arities.iter().collect::<std::collections::BTreeSet<_>>(),
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>(),
        serializer,
    )
}

fn sorted_names<S: serde::Serializer>(
    names: &HashSet<String>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(
        &names.iter().collect::<std::collections::BTreeSet<_>>(),
        serializer,
    )
}

fn keep_overloaded(counts: HashMap<String, Vec<usize>>) -> HashMap<String, HashSet<usize>> {
    counts
        .into_iter()
        .filter_map(|(name, arities)| {
            if arities.len() > 1 {
                Some((name, arities.into_iter().collect()))
            } else {
                None
            }
        })
        .collect()
}

fn is_mojo_move_constructor<P: AnnotatedParam>(m: &LifecycleShape<'_, P>) -> bool {
    matches!(m.name, "__init__" | "__moveinit__")
        && m.has_self
        && matches!(m.self_convention, Some(ArgConvention::Out))
        && m.positional_only.is_none()
        && m.keyword_only == Some(0)
        && m.params.len() == 1
        && m.params[0].name() == "move"
        && !m.params[0].has_default()
        && m.params[0].kind() == ParamKind::Regular
        // Current Mojo requires the consuming `deinit move: Self` convention;
        // the bare `move: Self` shape is rejected by the checker.
        && matches!(m.params[0].convention(), Some(ArgConvention::Deinit))
        && m.params[0].annotation().is_self_annotation()
        && !m.returns
}

fn is_mojo_copy_constructor<P: AnnotatedParam>(m: &LifecycleShape<'_, P>) -> bool {
    matches!(m.name, "__init__" | "__copyinit__")
        && m.has_self
        && matches!(m.self_convention, Some(ArgConvention::Out))
        && m.positional_only.is_none()
        && m.keyword_only == Some(0)
        && m.params.len() == 1
        && m.params[0].name() == "copy"
        && !m.params[0].has_default()
        && m.params[0].kind() == ParamKind::Regular
        && m.params[0].convention().is_none()
        && m.params[0].annotation().is_self_annotation()
        && !m.returns
}

/// The abstract `__call__` symbol of a callable contract of the form `form`
/// over the positional types `parameters`, a collector's last, and the
/// `**kwargs` collector's `keywords`.
///
/// The VM retargets this symbol to a nominal receiver's runtime type; ordinary
/// function and closure values ignore it. Keeping the signature here avoids
/// falling back to arity when a callable struct overloads `__call__` on
/// parameter type.
pub fn contract_symbol<'a, F: KeyForm>(
    form: &F,
    parameters: impl IntoIterator<Item = &'a F::Ty>,
    keywords: Option<&F::Ty>,
) -> String
where
    F::Ty: 'a,
{
    let mut signature = SignatureKey::of(form, parameters, None);
    signature.kw_variadic = keywords.map(|ty| TypeKey::of(form, ty, None));
    method_symbol(TRAIT_DISPATCH, "__call__", &signature)
}

/// Whether `symbol` dispatches a `__call__` requirement through a bound.
///
/// A `def(...)` bound's one requirement spells it, as a declared trait's
/// `__call__` requirement does, so a user tries the exact witness first.
pub fn is_callable_contract_dispatch(symbol: &str) -> bool {
    split_method_symbol(symbol).is_some_and(|(receiver, method)| {
        receiver == TRAIT_DISPATCH && (method == "__call__" || is_overload_of(method, "__call__"))
    })
}

/// The prefix of an inflated function type's name
/// ([`inflated_function_name`]).
const INFLATED_PREFIX: &str = "$inflated$";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_key::KeyNode;

    /// A form whose types are structs without arguments, and whose types,
    /// values, and expressions are each held as their text.
    struct NameForm;

    impl KeyForm for NameForm {
        type Ty = &'static str;
        type Value = &'static str;
        type Expr = &'static str;

        fn node(&self, ty: &Self::Ty) -> KeyNode<Self> {
            KeyNode::Struct {
                name: (*ty).to_string(),
                arguments: Vec::new(),
            }
        }

        fn is_receiver(&self, receiver: &Self::Ty, ty: &Self::Ty) -> bool {
            receiver == ty
        }

        fn value_text(&self, value: &Self::Value) -> String {
            (*value).to_string()
        }

        fn erased_value_text(&self, value: &Self::Value) -> String {
            (*value).to_string()
        }

        fn expression_text(&self, expression: &Self::Expr) -> String {
            (*expression).to_string()
        }

        fn value_binder(&self, _: &Self::Expr) -> Option<(String, Self::Ty)> {
            None
        }

        fn is_closed_application(&self, _: &Self::Expr) -> bool {
            false
        }
    }

    fn signature(tys: &[&'static str]) -> SignatureKey {
        SignatureKey::of(&NameForm, tys, None)
    }

    #[test]
    fn a_parameter_of_self_keys_as_the_receiver_does() {
        let of_self = SignatureKey::of_self();
        assert_eq!(of_self, SignatureKey::of(&NameForm, [&"S"], Some(&"S")));
        let copy = of_self.with_keyword_names(vec!["copy".to_string()]);
        assert_eq!(
            method_symbol(TRAIT_DISPATCH, "__init__", &copy),
            "__trait_dispatch.__init__$ov$Self$kw$copy"
        );
    }

    #[test]
    fn nested_check_name_is_keyed_by_syntax_and_no_lifted_name() {
        let first = nested_check_name(mojito_common::token::SyntaxId(7));
        assert_eq!(first, "$nested$7");
        assert_ne!(first, nested_check_name(mojito_common::token::SyntaxId(8)));
        assert!(!is_closure_storage_name(&first));
        assert!(is_nested_check_name(&first));
        assert!(!is_nested_check_name("$comptime$nested$c0"));
    }

    #[test]
    fn a_generated_default_wrapper_names_apart_from_its_same_shape_member() {
        let own = signature(&["Int"]);
        let wrapper = own.clone().with_generated(true);
        assert_eq!(method_symbol("S", "f", &own), "S.f$ov$Int");
        assert_eq!(method_symbol("S", "f", &wrapper), "S.f$ov$Int$gen");
        assert_eq!(
            method_of_symbol("S", &method_symbol("S", "f", &wrapper)),
            Some(("f", Some("$ov$Int$gen")))
        );
    }

    #[test]
    fn declaration_owner_names_its_declaration_and_owns_its_overloads_binders() {
        let name = "__module$std$math$max";
        let owner = declaration_owner(name, 3);
        assert_eq!(declaration_owner_name(&owner), Some(name));
        assert_eq!(declaration_owner_name(name), None);
        assert!(owns_binder(&format!("{name}$ov$T$Comparable"), &owner));
        assert!(owns_binder(name, name));
        assert!(!owns_binder(name, &owner));
        assert!(!owns_binder("S$Int.get$ov$T", "S.get@decl1"));
        assert!(owns_binder("S.get$ov$T", "S.get@decl1"));
    }

    #[test]
    fn a_method_symbol_splits_back_into_its_method_and_qualifier() {
        for (method, qualifier) in [
            ("pop", None),
            ("pop", Some("$ov$")),
            ("__init__", Some("$ov$dtype$DType.float32")),
        ] {
            let symbol = qualified_method_symbol("List", method, qualifier);
            assert_eq!(method_of_symbol("List", &symbol), Some((method, qualifier)));
        }
        assert_eq!(method_of_symbol("Lis", "List.pop"), None);
        assert_eq!(method_of_symbol("Dict", "List.pop$ov$"), None);
        assert_eq!(method_of_symbol("List", "List."), None);
    }

    #[test]
    fn a_parameter_pack_is_part_of_an_overload_symbol() {
        let symbol = |names: &[&str]| {
            method_symbol(
                "SIMD",
                "shuffle",
                &signature(&["Int"]).with_parameter_names(names.iter().copied()),
            )
        };
        assert_eq!(symbol(&["*mask"]), "SIMD.shuffle$ov$Int$ctv0");
        assert_eq!(symbol(&["mask"]), "SIMD.shuffle$ov$Int");
        assert_eq!(
            method_symbol(
                "SIMD",
                "shuffle",
                &signature(&[]).with_parameter_names(["*mask"]),
            ),
            "SIMD.shuffle$ov$$ct$mask$ctv0"
        );
    }

    #[test]
    fn a_function_the_check_lifts_is_owned_by_its_declaration() {
        let name = lifted_check_name("S.g$ov$Int", 0);
        assert_eq!(name, "$comptime$S.g$ov$Int$c0");
        assert_eq!(
            lifted_owner(&name),
            Some(LiftedOwner::Numbered("S.g$ov$Int"))
        );
        assert_eq!(lifted_owner("$comptime$$7"), None);
    }

    #[test]
    fn a_constructor_symbol_names_the_struct_it_builds() {
        assert_eq!(
            lifecycle_constructor("E2.__init__$ov$Int$Int"),
            Some(("E2", "__init__"))
        );
        assert_eq!(
            lifecycle_constructor("Box.__copyinit__"),
            Some(("Box", "__copyinit__"))
        );
        assert_eq!(lifecycle_constructor("Box.__init__x"), None);
        assert_eq!(lifecycle_constructor("Box.pop"), None);
    }

    #[test]
    fn a_function_lifted_from_an_initializer_is_no_initializer() {
        assert!(is_initializer_symbol("Box.__init__"));
        assert!(is_initializer_symbol("Box.__init__$ov$Int"));
        assert!(!is_initializer_symbol(&lifted_default_name(
            "Box.__init__",
            "scale"
        )));
        assert!(!is_initializer_symbol(&lifted_check_name(
            "Box.__init__",
            0
        )));
    }
}
