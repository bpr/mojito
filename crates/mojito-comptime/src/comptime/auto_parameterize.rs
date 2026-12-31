//! Upstream's automatic parameterization (`addImplicitTypeParams`,
//! `MojoParser/Signatures.cpp`): each parameter an argument's struct type
//! leaves unbound, an omitted infer-only one no later parameter names
//! included, becomes an infer-only parameter of the declaration that takes
//! the argument.

use mojito_ast::ast::{
    ArgConvention, DeclaredParam, FnParam, OriginSpec, ParamArg, ParamKind, auto_binder_name,
    collector_origin_name, ref_binder_names,
};
use mojito_ast::call::Unbound;
use mojito_ast::lang_items::LangItem;
use mojito_ast::visit::MutVisitor;
use parameters::{Parameter, Role};

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

mod parameters;

/// Declare an infer-only binder for each parameter that an argument's struct
/// type leaves unbound, and bind the type to the binders, on a `def` (one
/// nested in a body too), a struct method, a trait requirement, and the
/// compile-time parameters of a struct type (`[t: T]`) of a struct, a
/// `def`, an alias, and a struct's or a trait's `comptime` member, as
/// upstream does on every parameter list.
///
/// A parameter is unbound when the struct is spelled bare (`x: List`, every
/// one of its parameters, a type pack as a pack binder), as `_` (`List[_]`,
/// `Pair[n=_]`), or under `...` (`Pair[Int, ...]`, each remaining
/// one, keyword-only ones included), and so is an infer-only parameter an
/// application omits that no later parameter names
/// (`VariadicPack[element_trait=Writable, False, *Ts]`'s `origin`, with
/// its `mut`). A pack struct's application binds its pack from the pack's
/// first positional argument on. A module alias over a partially bound struct
/// (`comptime I32 = SIMD[DType.int32, _]`, the prelude's `Scalar`)
/// spelled bare stands for its struct with its holes. A module alias with
/// compile-time parameters spelled bare (`comptime Lane[dt: DType] =
/// SIMD[dt, 1]`, `x: Lane`) leaves each one unbound, as a bare struct does.
/// A module alias of an unapplied struct (`comptime StringSlice =
/// StringSpan`) is that struct's generator, so its application is the
/// struct's. An unbound origin (`Span[Int, _]`, a bare `StringSpan`) takes
/// a binder of its own, after one for the `mut=` binder its type names
/// when the application leaves that unbound too, as upstream's `[mut_p:
/// Bool, origin_p: Origin[mut=mut_p], //]`.
/// The struct is the program's own or the `installed` package's, whose
/// declared parameters give each binder its type, with the struct's earlier
/// parameters read as their arguments. The binders follow the declaration's own infer-only
/// parameters, in argument order, as upstream inserts them, and the
/// rewritten application writes its infer-only arguments as leading
/// keywords, the order the bracket binds them in; the argument
/// solves each at each call, so the elaborator instantiates the declaration
/// per argument type. `$` keeps the binders unspellable in source.
///
/// An origin binder whose type leaves `Origin`'s `_mlir_origin` unbound
/// (`o: ImmOrigin`, `o: Origin[mut=m]`, a bare `o: Origin`, an argument's
/// `$origin_x`) is bound the same way, its implicit `_mlir_origin` binder,
/// after a bare one's `mut`, just ahead of it, as upstream's
/// `addImplicitTypeParams` parameterizes every parameter's type.
///
/// A positional collector (`*args: T`, `*args: *Ts`) declares the origin of
/// its elements' references, `$args.origin: Origin[mut=m]`, `m` whether it is
/// a `var` or `mut` one ([`collector_origin_name`]), as upstream leaves the
/// `origin` of its `VariadicList` or `VariadicPack` for
/// `addImplicitTypeParams`.
///
/// A `ref` argument whose clause names no origin (`ref x`, `ref[_] x`,
/// `ref[AddressSpace.generic] x`, `ref self`) declares the infer-only pair
/// `` $x_is_mut: __mlir_type.`!kgen.scalar<bool>` `` and `` $x_is_origin:
/// __mlir_type[`!lit.origin<`, $x_is_mut, `>`] `` beside its type's
/// binders, and its clause names `$x_is_origin`, as upstream's
/// `addImplicitTypeParams` declares the raw `x_is_mut` and `x_is_origin`.
pub(super) fn parameterize_unbound_arguments(
    program: &mut [Stmt],
    installed: Option<Imported<'_>>,
) {
    let mut declared = Declared::of(program, installed);
    mojito_ast::visit::walk_block_mut(&mut declared, program);
}

/// The struct declarations an argument type names, and the module aliases
/// over a partially bound struct.
struct Declared<'a> {
    /// Each of the program's own structs, with its parameters as declared.
    structs: HashMap<String, Vec<Parameter>>,
    /// Each module alias with compile-time parameters, with its parameters
    /// as declared.
    parametric_aliases: HashMap<String, Vec<Parameter>>,
    /// Every other name the program declares, which hides a package struct.
    others: HashSet<String>,
    /// Each module alias whose body applies a struct with a hole, as the
    /// struct and its arguments.
    partial_aliases: HashMap<String, (String, Vec<ParamArg>)>,
    /// Each module alias whose body names a struct unapplied (`comptime Q
    /// = P`), as the struct whose generator it is.
    generator_aliases: HashMap<String, String>,
    /// Each module alias whose body applies a struct with no hole
    /// (`comptime ImmOrigin = Origin[mut=False]`), as the struct and its
    /// arguments.
    applied_aliases: HashMap<String, (String, Vec<ParamArg>)>,
    installed: Option<Imported<'a>>,
}

impl<'a> Declared<'a> {
    fn of(program: &[Stmt], installed: Option<Imported<'a>>) -> Self {
        let mut declared = Self {
            structs: HashMap::new(),
            parametric_aliases: HashMap::new(),
            others: HashSet::new(),
            partial_aliases: HashMap::new(),
            generator_aliases: HashMap::new(),
            applied_aliases: HashMap::new(),
            installed,
        };
        for statement in program {
            match &statement.kind {
                StmtKind::Struct {
                    name, type_params, ..
                } => {
                    declared
                        .structs
                        .insert(name.clone(), Parameter::of_source(type_params));
                }
                StmtKind::Comptime {
                    name,
                    type_params,
                    value,
                    ..
                } => {
                    if let Some((applied, args)) = value.bracket_application()
                        && type_params.is_empty()
                    {
                        let aliases = if args.iter().any(|argument| hole(argument).is_some()) {
                            &mut declared.partial_aliases
                        } else {
                            &mut declared.applied_aliases
                        };
                        aliases.insert(name.clone(), (applied.to_string(), args.into_owned()));
                    }
                    if let ExprKind::Identifier(applied) = &value.kind
                        && type_params.is_empty()
                    {
                        declared
                            .generator_aliases
                            .insert(name.clone(), applied.clone());
                    }
                    if !type_params.is_empty() {
                        declared
                            .parametric_aliases
                            .insert(name.clone(), Parameter::of_source(type_params));
                    }
                    declared.others.insert(name.clone());
                }
                StmtKind::Trait { name, .. } | StmtKind::Def { name, .. } => {
                    declared.others.insert(name.clone());
                }
                _ => {}
            }
        }
        declared
    }

    /// The parameters struct or parametric module alias `name` declares:
    /// the program's own, or, unless another declaration of the program
    /// hides it, the `installed` package's (`ImmPointer`) as its check
    /// resolved them, each type spelled at `span`.
    fn parameters(&self, name: &str, span: Span) -> Option<Cow<'_, [Parameter]>> {
        if let Some(parameters) = self
            .structs
            .get(name)
            .or_else(|| self.parametric_aliases.get(name))
        {
            return Some(Cow::Borrowed(parameters));
        }
        if self.others.contains(name) {
            return None;
        }
        let Imported { ctx, interfaces } = self.installed?;
        interfaces
            .struct_parameters(ctx, name)
            .or_else(|| interfaces.parametric_alias_parameters(ctx, name))
            .map(|list| Cow::Owned(Parameter::of_checked(ctx, &list, span)))
    }

    /// The struct whose generator the alias `name` names: the program's own
    /// module alias, or, unless another declaration of the program hides
    /// it, the `installed` package's (`comptime StringSlice = StringSpan`).
    fn generator_alias(&self, name: &str) -> Option<String> {
        if let Some(applied) = self.generator_aliases.get(name) {
            return Some(applied.clone());
        }
        if self.structs.contains_key(name) || self.others.contains(name) {
            return None;
        }
        let Imported { ctx, interfaces } = self.installed?;
        interfaces.generator_alias(ctx, name).map(str::to_string)
    }

    /// The struct and arguments the partial alias `name` applies: the
    /// program's own module alias, or, unless another declaration of the
    /// program hides it, the `installed` package's
    /// (`comptime Scalar = SIMD[_, length=1]`).
    fn partial_alias(&self, name: &str) -> Option<(String, Vec<ParamArg>)> {
        if let Some(alias) = self.partial_aliases.get(name) {
            return Some(alias.clone());
        }
        if self.structs.contains_key(name) || self.others.contains(name) {
            return None;
        }
        // An alias with compile-time parameters of its own
        // (`comptime MutPointer[T, origin: MutOrigin, …] = Pointer[…]`)
        // binds them, as the program's own does ([`Self::parameters`]).
        let Imported { ctx, interfaces } = self.installed?;
        if interfaces.is_parametric_alias(ctx, name) {
            return None;
        }
        let (applied, args) = interfaces.alias_application(ctx, name)?;
        args.iter()
            .any(|argument| hole(argument).is_some())
            .then_some((applied, args))
    }

    /// The library `Origin` application origin binder `parameter`'s type
    /// spells, before its implicit binders are declared: its value type
    /// (`Origin[mut=e]`, `Origin[mut=m, _mlir_origin=r]`), a bare `Origin`,
    /// or an alias of `Origin` expanded, unapplied (`comptime O = Origin`)
    /// or applied with no hole (`ImmOrigin`, `Origin[mut=False]`). `None`
    /// for any other type.
    fn origin_spelling(&self, parameter: &TypeParam, span: Span) -> Option<Expr> {
        let origin = LangItem::Origin.linked();
        let is_origin =
            |annotation: &Expr| applied_name(annotation).is_some_and(|(name, _)| name == origin);
        if let Some(value_type) = &parameter.value_type {
            return is_origin(value_type).then(|| value_type.clone());
        }
        let name = parameter.lone_bound()?;
        let name = self
            .generator_alias(name)
            .unwrap_or_else(|| name.to_string());
        if name == origin {
            return Some(Expr::new(ExprKind::Identifier(name), span));
        }
        let (applied, args) = self.applied_alias(&name)?;
        (applied == origin)
            .then(|| mojito_ast::ast::named_subscript(&applied, &args, span))
            .flatten()
    }

    /// The struct and arguments the alias `name` applies with no hole: the
    /// program's own module alias, or, unless another declaration of the
    /// program hides it, the `installed` package's (`comptime ImmOrigin =
    /// Origin[mut=False]`).
    fn applied_alias(&self, name: &str) -> Option<(String, Vec<ParamArg>)> {
        if let Some(alias) = self.applied_aliases.get(name) {
            return Some(alias.clone());
        }
        if self.structs.contains_key(name) || self.others.contains(name) {
            return None;
        }
        let Imported { ctx, interfaces } = self.installed?;
        if interfaces.is_parametric_alias(ctx, name) {
            return None;
        }
        let (applied, args) = interfaces.alias_application(ctx, name)?;
        args.iter()
            .all(|argument| hole(argument).is_none())
            .then_some((applied, args))
    }

    /// Parameterize one declaration's compile-time parameters
    /// `type_params` and arguments `params`; `enclosing` holds the
    /// enclosing struct's parameters, which a bare name may also spell.
    fn parameterize(
        &self,
        type_params: &mut Vec<TypeParam>,
        params: &mut [FnParam],
        enclosing: &[TypeParam],
        span: Span,
    ) {
        self.parameterize_with_receiver(type_params, params, Receiver::default(), enclosing, span);
    }

    /// [`Self::parameterize`] with a method's receiver, argument 0: its
    /// custom annotation (`self: Pointer[U, _]` under
    /// `@__allow_legacy_custom_self_type`), parameterized first as
    /// upstream's `self.origin`, and a `ref self`'s clause.
    fn parameterize_with_receiver(
        &self,
        type_params: &mut Vec<TypeParam>,
        params: &mut [FnParam],
        receiver: Receiver<'_>,
        enclosing: &[TypeParam],
        span: Span,
    ) {
        let in_scope: HashSet<String> = type_params
            .iter()
            .chain(enclosing)
            .map(|parameter| parameter.name.trim_start_matches('*').to_string())
            .collect();
        let address_spaces: HashSet<String> = type_params
            .iter()
            .chain(enclosing)
            .filter(|parameter| {
                parameter.spelled_head().as_deref() == Some(LangItem::AddressSpace.linked())
            })
            .map(|parameter| parameter.name.clone())
            .collect();
        let mut binders = Vec::new();
        let mut implicit_origins = Vec::new();
        for (index, parameter) in type_params.iter_mut().enumerate() {
            if parameter.callable_bound.is_some() {
                continue;
            }
            let mut implicit = Vec::new();
            // An origin binder's implicit binders (`o.mut` of a bare
            // `Origin`, `o._mlir_origin` of every one) sit just ahead of
            // it, as upstream's do; any other parameter's join the
            // argument ones.
            if let Some(spelled) = self.origin_spelling(parameter, span) {
                if !receiver.binds_origins {
                    continue;
                }
                if let Some(bound) =
                    self.bind(&spelled, &parameter.name, &in_scope, &mut implicit, span)
                {
                    parameter.value_type = Some(bound);
                }
                implicit_origins.push((index, implicit));
                continue;
            }
            match (&mut parameter.value_type, parameter.bounds.as_slice()) {
                (Some(annotation), _) => {
                    self.rebind(annotation, &parameter.name, &in_scope, &mut implicit);
                }
                (
                    None,
                    [
                        spelled @ Expr {
                            kind: ExprKind::Identifier(_),
                            ..
                        },
                    ],
                ) => {
                    parameter.value_type =
                        self.bind(spelled, &parameter.name, &in_scope, &mut implicit, span);
                }
                _ => {}
            }
            binders.extend(implicit);
        }
        if let Some(annotation) = receiver.annotation {
            self.rebind(annotation, "self", &in_scope, &mut binders);
        }
        if let Some(clause) = receiver.clause {
            implicit_ref_pair(
                receiver.convention,
                clause,
                "self",
                &address_spaces,
                &mut binders,
                span,
            );
        }
        // A named `out` result is the declaration's result, not an
        // argument: its type is never parameterized.
        for parameter in params
            .iter_mut()
            .filter(|parameter| !parameter.is_named_result())
        {
            self.rebind(&mut parameter.ty, &parameter.name, &in_scope, &mut binders);
            if parameter.kind == ParamKind::Variadic {
                binders.push(collector_origin(parameter, span));
            }
            implicit_ref_pair(
                parameter.convention,
                &mut parameter.origin,
                &parameter.name,
                &address_spaces,
                &mut binders,
                span,
            );
        }
        let binders = self.with_implicit_origins(binders, &in_scope, span);
        place_implicit_origins(type_params, implicit_origins);
        let at = type_params
            .iter()
            .take_while(|parameter| parameter.infer_only)
            .count();
        type_params.splice(at..at, binders);
    }

    /// The argument binders `binders`, each origin binder among them
    /// preceded by the implicit binders its type leaves unbound (`$o_x:
    /// Origin[mut=$mut_x]` of an argument's struct gains its raw
    /// `_mlir_origin` binder), as the declaration's own origin binders are.
    fn with_implicit_origins(
        &self,
        binders: Vec<TypeParam>,
        in_scope: &HashSet<String>,
        span: Span,
    ) -> Vec<TypeParam> {
        let mut declared = Vec::with_capacity(binders.len());
        for mut binder in binders {
            if let Some(spelled) = self.origin_spelling(&binder, span)
                && let Some(bound) =
                    self.bind(&spelled, &binder.name, in_scope, &mut declared, span)
            {
                binder.value_type = Some(bound);
            }
            declared.push(binder);
        }
        declared
    }

    /// [`Self::bind`] in place: `annotation`, keeping its source, is
    /// replaced by its bound application when it leaves a parameter
    /// unbound.
    fn rebind(
        &self,
        annotation: &mut Expr,
        owner: &str,
        in_scope: &HashSet<String>,
        binders: &mut Vec<TypeParam>,
    ) {
        if let Some(mut bound) = self.bind(annotation, owner, in_scope, binders, annotation.span) {
            bound.source = annotation.source.take();
            *annotation = bound;
        }
    }

    /// The annotation `annotation`, the type of `owner`, applied with each
    /// parameter it leaves unbound bound to a binder pushed onto `binders`:
    /// a struct named bare (`List`) or applied (`Pair[Int, _]`). `None`
    /// when it leaves none unbound or names no struct.
    fn bind(
        &self,
        annotation: &Expr,
        owner: &str,
        in_scope: &HashSet<String>,
        binders: &mut Vec<TypeParam>,
        span: Span,
    ) -> Option<Expr> {
        let (name, args) = applied_name(annotation)?;
        if in_scope.contains(name) {
            return None;
        }
        let args = args.as_ref();
        let generator = self.generator_alias(name);
        let name = generator.as_deref().unwrap_or(name);
        let alias = self
            .partial_alias(name)
            .and_then(|(applied, alias_args)| Some((applied, fill_holes(&alias_args, args)?)));
        let (name, args) = alias
            .as_ref()
            .map_or((name, args), |(applied, alias_args)| {
                (applied.as_str(), alias_args.as_slice())
            });
        let declared = self.parameters(name, span)?;
        let declared = declared.as_ref();
        let slots = Slots::of(declared, args)?;
        // A binder copies its parameter's type: a type no annotation
        // spells (a package struct's callable bound) declares none, so the
        // annotation stays as written when it may need one (an unbound
        // parameter, or an infer-only sibling one reads).
        if declared.iter().zip(&slots.0).any(|(parameter, slot)| {
            !parameter.spells_type && (parameter.infer_only() || matches!(slot, Slot::Unbound))
        }) {
            return None;
        }
        // Every struct's unbound origin binds per call, as upstream's does,
        // and so does that of a parametric alias (`MutPointer[T, _]`). A
        // partial alias's hole still reaches the checker as `_` (R2441).
        let binds_origin = alias.is_none();
        let declared_binders = binders.len();
        let mut arguments: HashMap<String, ParamArg> = HashMap::new();
        let mut leading = Vec::new();
        let mut positional = Vec::new();
        let mut keyword = Vec::new();
        let mut in_order = true;
        let absent: HashSet<&str> = declared
            .iter()
            .zip(&slots.0)
            .filter(|(parameter, slot)| parameter.infer_only() && matches!(slot, Slot::Absent))
            .map(|(parameter, _)| parameter.name())
            .collect();
        for (parameter, slot) in declared.iter().zip(slots.0) {
            let argument = match slot {
                Slot::Absent => {
                    in_order &= parameter.infer_only();
                    continue;
                }
                Slot::Bound(argument) => argument,
                // A raw `_mlir_origin` binder is bound with the origin
                // naming it, after the `mut` binder its type reads.
                Slot::Unbound if matches!(parameter.role, Role::RawOrigin) => continue,
                // A pack's elements stay positional; a lone spread is the
                // pack a later binder's type reads.
                Slot::Pack(elements) => {
                    if let [
                        spread @ ParamArg::Value(Expr {
                            kind: ExprKind::Spread(_),
                            ..
                        }),
                    ] = elements.as_slice()
                    {
                        arguments.insert(
                            parameter.name().trim_start_matches('*').to_string(),
                            spread.clone(),
                        );
                    }
                    positional.extend(elements);
                    continue;
                }
                Slot::Unbound if parameter.is_origin_metadata() => {
                    // A mutability binder is bound with the origin whose
                    // `mut=` names it, and a partial alias spells no
                    // infer-only hole.
                    if matches!(parameter.role, Role::Mutability)
                        || (parameter.infer_only() && !binds_origin)
                    {
                        continue;
                    }
                    if binds_origin {
                        // An origin whose mutability names an infer-only
                        // sibling the application leaves unbound
                        // (`Origin[mut=mut]`) takes its own `Bool` binder
                        // first, as upstream's `[mut_p: Bool, origin_p:
                        // Origin[mut=mut_p], //]`.
                        if let Some(sibling) = parameter.mutability_sibling(declared)
                            && !arguments.contains_key(sibling.name())
                        {
                            let binder = auto_binder_name(sibling.name(), owner);
                            binders.push(binder_for(sibling, &binder, &arguments, span));
                            arguments.insert(sibling.name().to_string(), identifier(&binder, span));
                        }
                        // The raw origin the struct's implicit
                        // `_mlir_origin` binder holds is the argument's too.
                        if let Some(raw) = parameter.raw_origin_sibling(declared)
                            && !arguments.contains_key(raw.name())
                        {
                            let binder = auto_binder_name(raw.name(), owner);
                            binders.push(binder_for(raw, &binder, &arguments, span));
                            arguments.insert(raw.name().to_string(), identifier(&binder, span));
                        }
                        let binder = auto_binder_name(parameter.name(), owner);
                        binders.push(binder_for(parameter, &binder, &arguments, span));
                        identifier(&binder, span)
                    } else {
                        identifier("_", span)
                    }
                }
                // A type pack's binder is a pack its argument spreads.
                Slot::Unbound if let Some(pack) = parameter.name().strip_prefix('*') => {
                    let binder = auto_binder_name(pack, owner);
                    binders.push(binder_for(
                        parameter,
                        &format!("*{binder}"),
                        &arguments,
                        span,
                    ));
                    let pack = Expr::new(ExprKind::Identifier(binder), span);
                    ParamArg::Value(Expr::new(ExprKind::Spread(Box::new(pack)), span))
                }
                Slot::Unbound => {
                    // An omitted infer-only sibling its type reads (`mut` of
                    // `_mlir_origin: _LitOriginTypeOfMut[mut]`) is left
                    // undetermined with it, so it takes its binder first.
                    for sibling in declared.iter().filter(|sibling| {
                        absent.contains(sibling.name()) && parameter.reads(sibling.name())
                    }) {
                        if arguments.contains_key(sibling.name()) {
                            continue;
                        }
                        let binder = auto_binder_name(sibling.name(), owner);
                        binders.push(binder_for(sibling, &binder, &arguments, span));
                        let argument = identifier(&binder, span);
                        leading.push(ParamArg::Named {
                            name: sibling.name().to_string(),
                            value: Box::new(argument.clone()),
                        });
                        arguments.insert(sibling.name().to_string(), argument);
                    }
                    let binder = auto_binder_name(parameter.name(), owner);
                    binders.push(binder_for(parameter, &binder, &arguments, span));
                    identifier(&binder, span)
                }
            };
            arguments.insert(
                parameter.name().trim_start_matches('*').to_string(),
                argument.clone(),
            );
            let named = || ParamArg::Named {
                name: parameter.name().to_string(),
                value: Box::new(argument.clone()),
            };
            // Infer-only keywords lead, as the bracket binds them before
            // any positional argument.
            if parameter.infer_only() {
                leading.push(named());
            } else if parameter.keyword_only() || !in_order {
                keyword.push(named());
            } else {
                positional.push(argument);
            }
        }
        // A type that leaves only `_` origins unbound already takes any.
        if binders.len() == declared_binders {
            return None;
        }
        leading.extend(positional);
        leading.extend(keyword);
        mojito_ast::ast::named_subscript(name, &leading, span)
    }
}

/// Each declaration, a `def` nested in a body included, and each function
/// type, parameterized as it is visited.
impl MutVisitor for Declared<'_> {
    /// A function type's own `def[...]` list is a signature's too
    /// (`def[o: Origin](ref[o] Int)`, a callable conformance's contract).
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        let span = expr.span;
        if let ExprKind::FunctionType(callable) = &mut expr.kind {
            self.parameterize(&mut callable.type_params, &mut [], &[], span);
        }
    }

    fn visit_stmt_mut(&mut self, statement: &mut Stmt) {
        let span = statement.span;
        match &mut statement.kind {
            StmtKind::Def {
                type_params,
                params,
                ..
            } => self.parameterize(type_params, params, &[], span),
            StmtKind::Comptime { type_params, .. } => {
                self.parameterize(type_params, &mut [], &[], span);
            }
            StmtKind::Struct {
                name,
                type_params,
                associated,
                methods,
                ..
            } => {
                let receiver = Receiver {
                    binds_origins: name != LangItem::Pointer.linked(),
                    ..Receiver::default()
                };
                self.parameterize_with_receiver(type_params, &mut [], receiver, &[], span);
                let enclosing = type_params.clone();
                for member in associated.iter_mut() {
                    self.parameterize(&mut member.params, &mut [], &enclosing, span);
                }
                for method in methods.iter_mut() {
                    let custom = method.has_self
                        && method.self_convention != Some(mojito_ast::ast::ArgConvention::Out)
                        && mojito_ast::ast::allows_custom_self_type(&method.decorators);
                    let receiver = Receiver {
                        annotation: method.self_type.as_mut().filter(|_| custom),
                        convention: method.self_convention,
                        clause: method.has_self.then_some(&mut method.self_origin),
                        binds_origins: true,
                    };
                    self.parameterize_with_receiver(
                        &mut method.type_params,
                        &mut method.params,
                        receiver,
                        &enclosing,
                        span,
                    );
                }
            }
            StmtKind::Trait {
                methods,
                comptime_members,
                ..
            } => {
                for member in comptime_members.iter_mut() {
                    self.parameterize(&mut member.params, &mut [], &[], span);
                }
                for method in methods.iter_mut() {
                    let receiver = Receiver {
                        annotation: None,
                        convention: method.self_convention,
                        clause: Some(&mut method.self_origin),
                        binds_origins: true,
                    };
                    self.parameterize_with_receiver(
                        &mut method.type_params,
                        &mut method.params,
                        receiver,
                        &[],
                        span,
                    );
                }
            }
            _ => {}
        }
    }
}

/// A method's receiver, as [`Declared::parameterize_with_receiver`] reads
/// it, and whether the declaration's own origin binders declare their
/// implicit binders.
struct Receiver<'m> {
    /// The custom receiver annotation, parameterized first.
    annotation: Option<&'m mut Expr>,
    convention: Option<ArgConvention>,
    /// The receiver's `ref[...]` clause, `None` without a receiver.
    clause: Option<&'m mut Option<OriginSpec>>,
    /// `false` only for `Pointer`'s own list, whose four slots the
    /// compiler still fixes (R2501).
    binds_origins: bool,
}

impl Default for Receiver<'_> {
    fn default() -> Self {
        Self {
            annotation: None,
            convention: None,
            clause: None,
            binds_origins: true,
        }
    }
}

/// Declare the implicit pair of the argument `owner` when its convention is
/// `ref` and its clause names no origin: absent, `_`, or only an address
/// space (`ref[AddressSpace.generic]`, a parameter of `address_spaces`).
/// The clause then names `$owner_is_origin`, in place of its `_` or ahead
/// of its address space.
fn implicit_ref_pair(
    convention: Option<ArgConvention>,
    clause: &mut Option<OriginSpec>,
    owner: &str,
    address_spaces: &HashSet<String>,
    binders: &mut Vec<TypeParam>,
    span: Span,
) {
    if convention != Some(ArgConvention::Ref) {
        return;
    }
    let is_space = |operand: &Expr| {
        mojito_ast::ast::is_address_space_operand(operand, |name| address_spaces.contains(name))
    };
    let is_hole =
        |operand: &Expr| matches!(&operand.kind, ExprKind::Identifier(name) if name == "_");
    let operands = clause.get_or_insert_with(Vec::new);
    if !operands
        .iter()
        .all(|operand| is_hole(operand) || is_space(operand))
        || operands.iter().filter(|operand| is_hole(operand)).count() > 1
    {
        return;
    }
    let (mutability, origin) = ref_binder_names(owner);
    let named = |name: &str| Expr::new(ExprKind::Identifier(name.to_string()), span);
    match operands.iter_mut().find(|operand| is_hole(operand)) {
        Some(hole) => *hole = named(&origin),
        None => operands.insert(0, named(&origin)),
    }
    let binder = |name: &str, bounds: Vec<Expr>, value_type: Option<Expr>| TypeParam {
        name: name.to_string(),
        bounds,
        value_type,
        callable_bound: None,
        infer_only: true,
        keyword_only: false,
        default: None,
    };
    let origin_type = mojito_ast::ast::named_subscript(
        "__mlir_type",
        &[
            ParamArg::Value(named("!lit.origin<")),
            ParamArg::Value(named(&mutability)),
            ParamArg::Value(named(">")),
        ],
        span,
    );
    binders.push(binder(
        &mutability,
        Vec::new(),
        Some(mlir_source_type("!kgen.scalar<bool>", span)),
    ));
    binders.push(binder(&origin, Vec::new(), origin_type));
}

/// The implicit origin of the positional collector `parameter`, mutable for a
/// `var` or `mut` one, as upstream's `typeCheckVariadicList` and
/// `typeCheckVariadicPack` leave the `origin` of its `VariadicList` or
/// `VariadicPack` for `addImplicitTypeParams` to declare.
fn collector_origin(parameter: &FnParam, span: Span) -> TypeParam {
    let mutable = !matches!(parameter.convention, None | Some(ArgConvention::Imm));
    let mutability = ParamArg::Named {
        name: "mut".to_string(),
        value: Box::new(ParamArg::Value(Expr::new(ExprKind::Bool(mutable), span))),
    };
    TypeParam {
        name: collector_origin_name(&parameter.name),
        bounds: Vec::new(),
        value_type: mojito_ast::ast::named_subscript(
            LangItem::Origin.linked(),
            &[mutability],
            span,
        ),
        callable_bound: None,
        infer_only: true,
        keyword_only: false,
        default: None,
    }
}

/// What an application gives each declared parameter.
enum Slot {
    Absent,
    Bound(ParamArg),
    /// A type pack's positional arguments, from its first on.
    Pack(Vec<ParamArg>),
    Unbound,
}

struct Slots(Vec<Slot>);

impl Slots {
    /// Each of `declared`'s slots under the application `args`; `None` when
    /// it leaves none unbound or does not fit the declaration, or leaves a
    /// pack element (`_`) or an unfilled pack (`...`) unbound.
    ///
    /// An infer-only parameter the application omits is unbound too unless
    /// a later parameter names it, whose argument then determines it
    /// (`Span`'s `mut` under its origin, `VariadicPack`'s `element_trait`
    /// under `*Ts`), as upstream's `addImplicitTypeParams` parameterizes
    /// every parameter a type leaves undetermined.
    fn of(declared: &[Parameter], args: &[ParamArg]) -> Option<Self> {
        let mut slots: Vec<Slot> = declared
            .iter()
            .map(|parameter| {
                if args.is_empty() && !parameter.name().starts_with('$') {
                    Slot::Unbound
                } else {
                    Slot::Absent
                }
            })
            .collect();
        let mut positions = declared
            .iter()
            .enumerate()
            .filter(|(_, parameter)| !parameter.infer_only() && !parameter.keyword_only())
            .map(|(index, _)| index)
            .peekable();
        let is_pack = |index: usize| declared[index].name().starts_with('*');
        let mut pack = None;
        for argument in args {
            match argument {
                ParamArg::Named { name, value } => {
                    let index = declared
                        .iter()
                        .position(|parameter| parameter.name() == name)?;
                    slots[index] = match hole(value) {
                        Some(Unbound::Hole) => Slot::Unbound,
                        Some(Unbound::Rest) => return None,
                        None => Slot::Bound((**value).clone()),
                    };
                }
                positional @ ParamArg::Value(_) => match hole(positional) {
                    // `...` leaves every remaining parameter unbound, a
                    // keyword-only one (`Pointer`'s `address_space`) too.
                    Some(Unbound::Rest) => {
                        if positions.peek().is_some_and(|&index| is_pack(index)) {
                            return None;
                        }
                        let keywords = declared.iter().enumerate().filter(|(_, parameter)| {
                            parameter.keyword_only() && !parameter.infer_only()
                        });
                        for index in positions.by_ref().chain(keywords.map(|(index, _)| index)) {
                            if matches!(slots[index], Slot::Absent) {
                                slots[index] = Slot::Unbound;
                            }
                        }
                    }
                    Some(Unbound::Hole) => {
                        let index = positions.next().filter(|_| pack.is_none())?;
                        if is_pack(index) {
                            return None;
                        }
                        slots[index] = Slot::Unbound;
                    }
                    None => {
                        if let Some(Slot::Pack(elements)) = pack.map(|index| &mut slots[index]) {
                            elements.push(positional.clone());
                            continue;
                        }
                        let index = positions.next()?;
                        slots[index] = if is_pack(index) {
                            pack = Some(index);
                            Slot::Pack(vec![positional.clone()])
                        } else {
                            Slot::Bound(positional.clone())
                        };
                    }
                },
            }
        }
        if !args.is_empty() {
            for (index, parameter) in declared.iter().enumerate() {
                if parameter.infer_only()
                    && !parameter.name().starts_with('$')
                    && matches!(slots[index], Slot::Absent)
                    && !declared[index + 1..]
                        .iter()
                        .any(|later| later.reads(parameter.name()))
                {
                    slots[index] = Slot::Unbound;
                }
            }
        }
        slots
            .iter()
            .any(|slot| matches!(slot, Slot::Unbound))
            .then_some(Self(slots))
    }
}

/// A partial alias's arguments `alias_args` applied to `args`
/// (`comptime S = V[_, length=1]` spelled `S[_]` or `S[dt]`): each
/// positional argument fills the alias's next hole. `None` when `args`
/// spell a keyword or outnumber the holes.
fn fill_holes(alias_args: &[ParamArg], args: &[ParamArg]) -> Option<Vec<ParamArg>> {
    if args
        .iter()
        .any(|argument| matches!(argument, ParamArg::Named { .. }))
    {
        return None;
    }
    let mut applied = args.iter();
    let filled = alias_args
        .iter()
        .map(|argument| match hole(argument) {
            Some(Unbound::Hole) => applied.next().unwrap_or(argument).clone(),
            _ => argument.clone(),
        })
        .collect();
    applied.next().is_none().then_some(filled)
}

/// Insert each origin binder's `implicit` binders, `(index, binders)` in
/// parameter order, into `type_params`: after the declaration's own
/// infer-only parameters, though never after the binder at `index`, as
/// upstream inserts them (`[m: Bool, //, o: O, q: O]` declares `m`, `o`'s,
/// `q`'s, then `o` and `q`).
fn place_implicit_origins(
    type_params: &mut Vec<TypeParam>,
    implicit_origins: Vec<(usize, Vec<TypeParam>)>,
) {
    let boundary = type_params
        .iter()
        .take_while(|parameter| parameter.infer_only)
        .count();
    let mut at_boundary = Vec::new();
    for (index, implicit) in implicit_origins.into_iter().rev() {
        if index < boundary {
            type_params.splice(index..index, implicit);
        } else {
            at_boundary.splice(0..0, implicit);
        }
    }
    let boundary = type_params
        .iter()
        .take_while(|parameter| parameter.infer_only)
        .count();
    type_params.splice(boundary..boundary, at_boundary);
}

fn hole(argument: &ParamArg) -> Option<Unbound> {
    mojito_ast::call::unbound_marker(argument)
}

fn identifier(name: &str, span: Span) -> ParamArg {
    ParamArg::Value(Expr::new(ExprKind::Identifier(name.to_string()), span))
}

/// The infer-only binder `name` for the struct parameter `parameter`, its
/// type reading each earlier parameter as its argument in `arguments`.
fn binder_for(
    parameter: &Parameter,
    name: &str,
    arguments: &HashMap<String, ParamArg>,
    span: Span,
) -> TypeParam {
    let parameter = &parameter.spelled;
    let mut substitute = Substitute { arguments, span };
    let mut read = |annotation: &Expr| {
        let mut annotation = annotation.clone();
        mojito_ast::visit::walk_annotation_names_mut(
            &mut substitute,
            &mut annotation,
            &mut Substitute::at_name,
        );
        annotation
    };
    let value_type = parameter.value_type.as_ref().map(&mut read);
    let callable_bound = parameter.callable_bound.as_ref().map(&mut read);
    let bounds = parameter
        .bounds
        .iter()
        .map(|bound| {
            let ExprKind::Identifier(name) = &bound.kind else {
                return bound.clone();
            };
            match arguments.get(name) {
                Some(ParamArg::Value(Expr {
                    kind: ExprKind::Identifier(argument),
                    ..
                })) => Expr::new(ExprKind::Identifier(argument.clone()), bound.span),
                _ => bound.clone(),
            }
        })
        .collect();
    TypeParam {
        name: name.to_string(),
        bounds,
        value_type,
        callable_bound,
        infer_only: true,
        keyword_only: false,
        default: None,
    }
}

/// Reads each struct parameter a binder's type names as its argument.
struct Substitute<'a> {
    arguments: &'a HashMap<String, ParamArg>,
    span: Span,
}

impl Substitute<'_> {
    /// A name a binder's annotation spells as a type (`T`, `Self.T`), read
    /// as the argument of the parameter it names when that argument spells
    /// a type: a spread pack, a name, or a type spelling.
    fn at_name(&mut self, name: &mut Expr) {
        let parameter = match &name.kind {
            ExprKind::Identifier(parameter) => parameter.as_str(),
            _ => match name.self_member() {
                Some(parameter) => parameter,
                None => return,
            },
        };
        if let Some(ParamArg::Value(argument)) = self.arguments.get(parameter)
            && (matches!(argument.kind, ExprKind::Spread(_) | ExprKind::Identifier(_))
                || spells_type(argument))
        {
            let span = name.span;
            *name = argument.clone();
            name.span = span;
        }
    }
}

impl MutVisitor for Substitute<'_> {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        // A spread pack's operand has already read the argument pack's own
        // spread; the spread names that pack.
        if let ExprKind::Spread(operand) = &mut expr.kind
            && let ExprKind::Spread(pack) = &mut operand.kind
        {
            let pack = std::mem::replace(&mut **pack, Expr::new(ExprKind::None, self.span));
            **operand = pack;
            return;
        }
        let ExprKind::Identifier(name) = &expr.kind else {
            return;
        };
        if let Some(ParamArg::Value(value)) = self.arguments.get(name) {
            *expr = value.clone();
        }
    }
}

/// Whether an expression spells a type rather than a value: `Self` or a
/// name that is not lowercase, a bracket applying such a name (`S[Int]`),
/// or a member chain rooted at one (`M.Inner`, `Self.T`).
fn spells_type(expr: &Expr) -> bool {
    let type_name = |name: &str| {
        name.chars()
            .next()
            .is_some_and(|first| !first.is_lowercase())
    };
    match &expr.kind {
        ExprKind::Identifier(name) => name == "Self" || type_name(name),
        ExprKind::Member { object, .. } => spells_type(object),
        _ => expr
            .bracket_application()
            .is_some_and(|(name, _)| type_name(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::parameterize_unbound_arguments;
    use mojito::lexer::Lexer;
    use mojito::parser::Parser;
    use mojito_ast::ast::{Expr, ExprKind, ParamArg, Stmt, StmtKind};

    /// A stand-in for `VariadicPack`: two infer-only origin parameters, an
    /// infer-only trait its pack names, a positional `Bool`, and the pack.
    const PACK: &str = "struct VP[m: Bool, o: Origin[mut=m], t: type_of(AnyType), //, owned: Bool, *Ts: t]:\n    var n: Int\n\n";

    /// The binders and the first argument's annotation `def f` declares
    /// after parameterization of `source`.
    fn parameterized(source: &str) -> (Vec<String>, String) {
        let mut program = Parser::new(Lexer::new(source))
            .parse_program()
            .expect("the snippet parses");
        parameterize_unbound_arguments(&mut program, None);
        let (type_params, params) = program
            .iter()
            .find_map(|statement: &Stmt| match &statement.kind {
                StmtKind::Def {
                    name,
                    type_params,
                    params,
                    ..
                } if name == "f" => Some((type_params, params)),
                _ => None,
            })
            .expect("the snippet declares `f`");
        let binders = type_params
            .iter()
            .map(|parameter| parameter.name.clone())
            .collect();
        (binders, spelling(&params[0].ty))
    }

    fn spelling(expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Identifier(name) => name.clone(),
            ExprKind::Spread(operand) => format!("*{}", spelling(operand)),
            ExprKind::Bool(value) => (if *value { "True" } else { "False" }).to_string(),
            _ => expr.bracket_application().map_or_else(
                || format!("{:?}", expr.kind),
                |(name, args)| {
                    let args: Vec<String> = args.iter().map(argument_spelling).collect();
                    format!("{name}[{}]", args.join(", "))
                },
            ),
        }
    }

    fn argument_spelling(argument: &ParamArg) -> String {
        match argument {
            ParamArg::Value(value) => spelling(value),
            ParamArg::Named { name, value } => format!("{name}={}", argument_spelling(value)),
        }
    }

    fn assert_parameterized(source: &str, binders: &[&str], annotation: &str) {
        let (declared, spelled) = parameterized(source);
        assert_eq!(declared, binders, "binders of {source}");
        assert_eq!(spelled, annotation, "annotation of {source}");
    }

    #[test]
    fn an_omitted_infer_only_origin_of_a_pack_struct_is_a_binder() {
        assert_parameterized(
            &format!("{PACK}def f[*Ts: Writable](p: VP[t=Writable, False, *Ts]):\n    pass\n"),
            &["$m_p", "$o_p", "*Ts"],
            "VP[o=$o_p, t=Writable, False, *Ts]",
        );
    }

    #[test]
    fn a_bare_pack_struct_writes_its_infer_only_binders_first() {
        assert_parameterized(
            &format!("{PACK}def f(p: VP):\n    pass\n"),
            &["$m_p", "$o_p", "$t_p", "$owned_p", "*$Ts_p"],
            "VP[o=$o_p, t=$t_p, $owned_p, *$Ts_p]",
        );
    }

    #[test]
    fn an_omitted_infer_only_value_is_a_binder() {
        assert_parameterized(
            "struct K[n: Int, //, T: AnyType]:\n    var v: Int\n\ndef f(k: K[Int]):\n    pass\n",
            &["$n_k"],
            "K[n=$n_k, Int]",
        );
    }

    #[test]
    fn an_infer_only_parameter_a_later_one_names_stays_inferred() {
        let (binders, spelled) = parameterized(
            "struct S[m: Bool, //, T: AnyType, o: Origin[mut=m]]:\n    var v: Int\n\ndef f[o: ImmOrigin](s: S[Int, o]):\n    pass\n",
        );
        assert_eq!(
            (binders, spelled),
            (vec!["o".to_string()], "S[Int, o]".to_string())
        );
        let (binders, spelled) = parameterized(
            "struct PL[T: AnyType, //, *vs: T]:\n    var v: Int\n\ndef f(p: PL[1, 2]):\n    pass\n",
        );
        assert!(binders.is_empty(), "{binders:?}");
        assert!(spelled.starts_with("PL["), "{spelled}");
    }

    #[test]
    fn a_positional_collector_declares_the_origin_of_its_elements() {
        assert_parameterized(
            "def f[*Ts: Writable](*args: *Ts):\n    pass\n",
            &["$args.origin", "*Ts"],
            "*Ts",
        );
        assert_parameterized(
            "def f(var *xs: Int, var **options: Int):\n    pass\n",
            &["$xs.origin"],
            "Int",
        );
    }

    /// The binders `def f` declares and the clause of its first argument
    /// after parameterization of `source`.
    fn ref_clause(source: &str) -> (Vec<String>, Vec<String>) {
        let mut program = Parser::new(Lexer::new(source))
            .parse_program()
            .expect("the snippet parses");
        parameterize_unbound_arguments(&mut program, None);
        program
            .iter()
            .find_map(|statement: &Stmt| match &statement.kind {
                StmtKind::Def {
                    name,
                    type_params,
                    params,
                    ..
                } if name == "f" => Some((
                    type_params.iter().map(|p| p.name.clone()).collect(),
                    params[0]
                        .origin
                        .iter()
                        .flatten()
                        .map(|operand| match &operand.kind {
                            ExprKind::Identifier(name) => name.clone(),
                            _ => "<space>".to_string(),
                        })
                        .collect(),
                )),
                _ => None,
            })
            .expect("the snippet declares `f`")
    }

    #[test]
    fn a_ref_argument_naming_no_origin_declares_its_implicit_pair() {
        let pair = || vec!["$x_is_mut".to_string(), "$x_is_origin".to_string()];
        let origin = || vec!["$x_is_origin".to_string()];
        assert_eq!(
            ref_clause("def f(ref x: Int):\n    pass\n"),
            (pair(), origin())
        );
        assert_eq!(
            ref_clause("def f(ref[_] x: Int):\n    pass\n"),
            (pair(), origin())
        );
        assert_eq!(
            ref_clause("def f(ref[AddressSpace.generic] x: Int):\n    pass\n"),
            (
                pair(),
                vec!["$x_is_origin".to_string(), "<space>".to_string()]
            )
        );
        // The pair follows the declaration's own infer-only binders.
        let (binders, _) = ref_clause("def f[m: Bool, //, T: AnyType](ref x: T):\n    pass\n");
        assert_eq!(binders, ["m", "$x_is_mut", "$x_is_origin", "T"]);
    }

    #[test]
    fn a_ref_argument_naming_its_origin_declares_nothing() {
        let (binders, clause) =
            ref_clause("def f[m: Bool, //, o: Origin[mut=m]](ref[o] x: Int):\n    pass\n");
        assert_eq!(
            (binders, clause),
            (
                vec!["m".to_string(), "o".to_string()],
                vec!["o".to_string()]
            )
        );
        let (binders, clause) = ref_clause("def f(x: Int):\n    pass\n");
        assert!(binders.is_empty() && clause.is_empty());
    }

    /// A stand-in for `std.origin`: `Origin`'s header and an alias fixing
    /// its `mut`.
    const ORIGIN: &str = "struct L[m: Bool]:\n    var n: Int\n\nstruct Origin[mut: Bool, _mlir_origin: L[mut], //]:\n    var n: Int\n\ncomptime ImmOrigin = Origin[mut=False]\n\n";

    #[test]
    fn every_origin_binder_declares_its_implicit_binders_ahead_of_it() {
        let binders = |signature: &str| {
            parameterized(&format!("{ORIGIN}def f{signature}(x: Int):\n    pass\n")).0
        };
        assert_eq!(binders("[o: Origin]"), ["$mut_o", "$_mlir_origin_o", "o"]);
        assert_eq!(binders("[o: ImmOrigin]"), ["$_mlir_origin_o", "o"]);
        assert_eq!(
            binders("[m: Bool, //, o: Origin[mut=m]]"),
            ["m", "$_mlir_origin_o", "o"]
        );
        // An explicit `m` follows the infer-only binder whose type reads it,
        // which the check rejects, as upstream does.
        assert_eq!(
            binders("[m: Bool, o: Origin[mut=m]]"),
            ["$_mlir_origin_o", "m", "o"]
        );
    }

    #[test]
    fn a_hole_inside_a_pack_is_left_as_spelled() {
        let (binders, _) = parameterized(&format!(
            "{PACK}def f(p: VP[t=Writable, False, _]):\n    pass\n"
        ));
        assert!(binders.is_empty(), "{binders:?}");
    }
}
