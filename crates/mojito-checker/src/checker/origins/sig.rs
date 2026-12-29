//! Origin-signature syntax: interior/subtree origin spellings,
//! origin-expression validation, and ref-signature lowering.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;

/// The origin `X` a raw-origin argument `X._mlir_origin` reads: upstream's
/// `!lit.origin` attribute the `Origin` value `X` holds, spelled as a value
/// (`origin_of(x)._mlir_origin`) or a type projection (`o._mlir_origin`).
pub(in crate::checker) fn raw_origin_argument(
    argument: &mojito_ast::ast::ParamArg,
) -> Option<mojito_ast::ast::ParamArg> {
    use mojito_ast::ast::ParamArg;
    /// The raw attribute an origin value holds, upstream's
    /// `Origin._mlir_origin`.
    const MLIR_ORIGIN_FIELD: &str = "_mlir_origin";
    match argument {
        ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) if field == MLIR_ORIGIN_FIELD => Some(ParamArg::Value((**object).clone())),
        _ => None,
    }
}

/// The `std.origin` declarations a signature lowering, which holds no
/// checker, reads origins through; the checker implements it.
pub(in crate::checker) trait OriginDecls {
    /// The origin a use of a declared origin value names, and whether it is
    /// mutable ([`Checker::named_origin_value`]); `None` for an expression
    /// naming no origin value.
    fn value(&self, expr: &Expr) -> Option<(mojito_types::origin::Origin, bool)>;

    /// The operand of an `Origin` conversion (`ImmOrigin(o)`), read
    /// through `Origin`'s declared `@implicit` initializer
    /// ([`Checker::origin_conversion`]), and whether its result is
    /// mutable; `None` for an expression that is no such conversion.
    fn conversion<'e>(&self, expr: &'e Expr) -> Option<Result<(&'e Expr, bool), TypeError>>;

    /// The projection a use of one of `Origin`'s declared projecting
    /// members spells ([`Checker::origin_projection`]); `None` for any
    /// other expression.
    fn projection<'e>(&self, expr: &'e Expr) -> Option<OriginProjection<'e>>;

    /// An application of an `Origin`-valued alias or member as the path
    /// below the operand it projects ([`Checker::applied_origin_projection`]);
    /// `None` for any other expression.
    fn application<'e>(&self, expr: &'e Expr) -> Option<OriginApplication<'e>>;

    /// The address space a `ref[...]` clause operand
    /// [`is_address_space_operand`] names ([`Checker::address_space_arg`]).
    fn address_space(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::types::AddressSpaceSlot, TypeError>;
}

/// A use of one of `std.origin`'s declared `Origin` comptime members whose
/// value projects the receiver's origin: `base._get_owned_interior[tag]`
/// (`#lit.interior.origin`), `base._get_element[index]`
/// (`#lit.origin.element`), or `base._subtree` (`#lit.origin.subtree`),
/// read through the declaration ([`Checker::origin_projection`]).
#[derive(Clone, Copy)]
pub(in crate::checker) struct OriginProjection<'e> {
    /// The origin the member is read on.
    pub(in crate::checker) base: &'e Expr,
    /// The projection the member takes.
    pub(in crate::checker) kind: ProjectionKind<'e>,
}

/// The projection an [`OriginProjection`] takes, with its bracket operand.
#[derive(Clone, Copy)]
pub(in crate::checker) enum ProjectionKind<'e> {
    /// `_get_owned_interior[tag]`: the `StringLiteral` tag operand
    /// (`"element"`, or a binder `name`).
    Interior(&'e Expr),
    /// `_get_element[index]`: the `Int` index operand (`0`, or a binder
    /// `idx`).
    Element(&'e Expr),
    /// `_subtree`.
    Subtree,
}

/// An application of an `Origin`-valued comptime alias or member
/// (`Elem[origin_of(l)]`, `List[T]._InteriorOrigin[o]`), read through its
/// declared value's `Origin[_mlir_origin=...]` type
/// ([`Checker::applied_origin_projection`]).
pub(in crate::checker) struct OriginApplication<'e> {
    /// The bracket operand the value's origin projects from.
    pub(in crate::checker) operand: &'e Expr,
    /// The closed path the value's origin takes below the operand's.
    pub(in crate::checker) path: Vec<mojito_types::origin::OriginSeg>,
    /// Whether the value's `mut` is the operand's own.
    pub(in crate::checker) follows_operand: bool,
}

/// Whether the `ref[...]` clause operand `expr` is the reference's address
/// space rather than one of its origins. Upstream classifies a
/// specifier's operands by type: an `AddressSpace` value — spelled through
/// the type (`AddressSpace.generic`, `AddressSpace(1)`, `.generic`), or a
/// binder `decls` declares of type `AddressSpace` (`a`, `Self.a`) — is the
/// address space, in any position; every other operand is an origin.
pub(in crate::checker) fn is_address_space_operand(expr: &Expr, decls: &[ParamDecl]) -> bool {
    mojito_ast::ast::is_address_space_operand(expr, |name| {
        decls.iter().any(|decl| {
            matches!(decl, ParamDecl::Value { name: declared, ty, .. }
                if declared == name && mojito_types::types::is_address_space(ty))
        })
    })
}

/// The origin operands of the `ref[...]` clause `spec`, its address-space
/// operand ([`is_address_space_operand`]) dropped: `None` for a clause
/// naming no origin, whose origin infers as a bare `ref`'s does
/// (`ref[AddressSpace.generic] x`).
pub(in crate::checker) fn clause_origins<'s>(
    spec: Option<&'s [Expr]>,
    decls: &[ParamDecl],
) -> Option<std::borrow::Cow<'s, [Expr]>> {
    let spec = spec?;
    let origins = if spec
        .iter()
        .any(|operand| is_address_space_operand(operand, decls))
    {
        std::borrow::Cow::Owned(
            spec.iter()
                .filter(|operand| !is_address_space_operand(operand, decls))
                .cloned()
                .collect(),
        )
    } else {
        std::borrow::Cow::Borrowed(spec)
    };
    (!origins.is_empty()).then_some(origins)
}

/// The `ref[...]` clause `spec` split by operand type: its origin operands
/// and the address space it names, `AddressSpace.generic` when it names
/// none. A second address-space operand is the pin's error.
pub(in crate::checker) fn split_ref_clause<'s>(
    spec: &'s [Expr],
    decls: &[ParamDecl],
    values: &dyn OriginDecls,
) -> Result<
    (
        std::borrow::Cow<'s, [Expr]>,
        mojito_types::types::AddressSpaceSlot,
    ),
    TypeError,
> {
    let mut spaces = spec
        .iter()
        .filter(|operand| is_address_space_operand(operand, decls));
    let address_space = match (spaces.next(), spaces.next()) {
        (None, _) => mojito_types::types::AddressSpaceSlot::GENERIC,
        (Some(operand), None) => values.address_space(operand)?,
        (Some(_), Some(_)) => {
            return Err(TypeError::Unsupported(
                "address space must be specified once; remove duplicate address space \
                 specifications"
                    .to_string(),
            ));
        }
    };
    let origins = clause_origins(Some(spec), decls).unwrap_or_default();
    Ok((origins, address_space))
}

/// Whether `argument` is a raw `!lit.origin` rather than an `Origin`
/// value: an `X._mlir_origin` read ([`raw_origin_argument`]) or a
/// bracketed `__mlir_attr[…]` attribute.
pub(in crate::checker) fn reads_raw_origin(argument: &mojito_ast::ast::ParamArg) -> bool {
    raw_origin_argument(argument).is_some()
        || matches!(argument, mojito_ast::ast::ParamArg::Value(expr)
            if expr.bracket_application().is_some_and(|(name, _)| name == "__mlir_attr"))
}

/// The type of an origin value of mutability `fixed` (`None` when it is
/// symbolic): the `Origin` struct's (`MutOrigin`, `ImmOrigin`), or the raw
/// `!lit.origin`'s (`LITMutOrigin`, `LITImmOrigin`) when `lit`.
pub(in crate::checker) fn origin_value_type(fixed: Option<bool>, lit: bool) -> String {
    match (fixed, lit) {
        (Some(fixed), true) => mojito_types::types::LitOriginMut::Known(fixed).to_string(),
        (None, true) => "LITOrigin".to_string(),
        (Some(true), false) => LangItem::MutOrigin.name().to_string(),
        (Some(false), false) => LangItem::ImmOrigin.name().to_string(),
        (None, false) => LangItem::Origin.name().to_string(),
    }
}

/// The tag a `ref[...]` contract's interior projection names: a string
/// literal closed, and a `StringLiteral` binder of `decls` by its index
/// ([`InteriorTag::Binder`](mojito_types::origin::InteriorTag::Binder)),
/// counted as [`origin_decl_mutability`] counts a `Bool` binder.
pub(in crate::checker) fn lower_sig_interior_tag(
    tag: &Expr,
    decls: &[ParamDecl],
) -> Result<mojito_types::origin::InteriorTag, TypeError> {
    use mojito_types::origin::InteriorTag;
    match &tag.kind {
        ExprKind::Str(text) => Ok(InteriorTag::Known(text.clone())),
        ExprKind::Identifier(name) => decls
            .iter()
            .filter(|decl| !decl.is_pack_list())
            .position(|decl| {
                matches!(decl, ParamDecl::Value { name: declared, ty, .. }
                    if declared == name && ty.is_string_literal())
            })
            .map(InteriorTag::Binder)
            .ok_or_else(|| TypeError::UndefinedVariable(name.clone())),
        _ => Err(TypeError::Unsupported(
            "an interior origin's tag must be a string literal or a 'StringLiteral' parameter"
                .to_string(),
        )),
    }
}

/// The element index a `ref[...]` contract's element projection names: an
/// integer literal closed, and an `Int` binder of `decls` by its index
/// ([`ElementIndex::Binder`](mojito_types::origin::ElementIndex::Binder)),
/// counted as [`lower_sig_interior_tag`] counts.
pub(in crate::checker) fn lower_sig_element_index(
    index: &Expr,
    decls: &[ParamDecl],
) -> Result<mojito_types::origin::ElementIndex, TypeError> {
    use mojito_types::origin::ElementIndex;
    match &index.kind {
        ExprKind::Int(literal) => literal
            .to_i64()
            .map(ElementIndex::Known)
            .ok_or_else(|| TypeError::Unsupported("an element index out of 'Int' range".into())),
        ExprKind::Identifier(name) => decls
            .iter()
            .filter(|decl| !decl.is_pack_list())
            .position(|decl| {
                matches!(decl, ParamDecl::Value { name: declared, ty, .. }
                    if declared == name && ty.is_int())
            })
            .map(ElementIndex::Binder)
            .ok_or_else(|| TypeError::UndefinedVariable(name.clone())),
        _ => Err(TypeError::Unsupported(
            "an element origin's index must be an integer literal or an 'Int' parameter"
                .to_string(),
        )),
    }
}

/// The one path segment a `ref[...]` contract's projection lowers to.
pub(in crate::checker) fn lower_sig_projection(
    kind: ProjectionKind<'_>,
    decls: &[ParamDecl],
) -> Result<mojito_types::origin::OriginSeg, TypeError> {
    use mojito_types::origin::OriginSeg;
    match kind {
        ProjectionKind::Interior(tag) => {
            lower_sig_interior_tag(tag, decls).map(OriginSeg::Interior)
        }
        ProjectionKind::Element(index) => {
            lower_sig_element_index(index, decls).map(OriginSeg::Element)
        }
        ProjectionKind::Subtree => Ok(OriginSeg::Subtree),
    }
}

/// The declared binder a contract's [`InteriorTag::Binder`]
/// (`mojito_types::origin::InteriorTag::Binder`) index names among
/// `decls`, counted as [`lower_sig_interior_tag`] counts.
pub(in crate::checker) fn sig_interior_tag_decl(
    decls: &[ParamDecl],
    index: usize,
) -> Option<&ParamDecl> {
    decls.iter().filter(|decl| !decl.is_pack_list()).nth(index)
}

/// A declaration's value result: its result annotation, or `None` for a
/// `ref` result, whose annotation is the referent of a reference rather than
/// the type of a returned value.
pub(in crate::checker) fn value_result<'a>(
    ret: Option<&'a Expr>,
    reference: Option<&mojito_ast::ast::OriginSpec>,
) -> Option<&'a Expr> {
    ret.filter(|_| reference.is_none())
}

/// The owned-interior tags a struct-typed return annotation projects on its
/// receiver origin, innermost first:
/// `StringSpan[origin_of(self)._get_owned_interior["bytes"]]` gives
/// `["bytes"]`, as does an `Origin`-valued application projecting it
/// (`Span[Self.T, Self._InteriorOrigin[origin_of(self)]]`), read through a
/// mutability conversion (`ImmOrigin(...)`) around either. A base under
/// `self` (`origin_of(self.items)`) widens to the receiver, as an abstract
/// signature's `origin_of` does. Any other return, or a projection over a
/// non-receiver base, gives no tags.
pub(in crate::checker) fn view_return_interior_tags(
    ret: Option<&Expr>,
    values: &dyn OriginDecls,
) -> Vec<String> {
    let Some((_, arguments)) = ret
        .and_then(Expr::bracket_application)
        .filter(|(name, _)| *name != "Self")
    else {
        return Vec::new();
    };
    arguments
        .iter()
        .find_map(|argument| {
            let mut expression = match argument {
                mojito_ast::ast::ParamArg::Value(expression) => expression,
                mojito_ast::ast::ParamArg::Named { value, .. } => match value.as_ref() {
                    mojito_ast::ast::ParamArg::Value(expression) => expression,
                    mojito_ast::ast::ParamArg::Named { .. } => return None,
                },
            };
            let mut tags = Vec::new();
            loop {
                if let Some(OriginProjection {
                    base,
                    kind: ProjectionKind::Interior(tag),
                }) = values.projection(expression)
                {
                    let ExprKind::Str(tag) = &tag.kind else {
                        return None;
                    };
                    tags.push(tag.clone());
                    expression = base;
                } else if let Some(application) = values.application(expression) {
                    for segment in application.path.iter().rev() {
                        let mojito_types::origin::OriginSeg::Interior(
                            mojito_types::origin::InteriorTag::Known(tag),
                        ) = segment
                        else {
                            return None;
                        };
                        tags.push(tag.clone());
                    }
                    expression = application.operand;
                } else if let Some(Ok((operand, _))) = values.conversion(expression) {
                    expression = operand;
                } else {
                    break;
                }
            }
            if tags.is_empty() {
                return None;
            }
            let ExprKind::Call { name, args, .. } = &expression.kind else {
                return None;
            };
            let [place] = args.as_slice() else {
                return None;
            };
            (name == "origin_of"
                && matches!(crate::checker::places::place_path(place), Some(("self", _))))
            .then(|| {
                tags.reverse();
                tags
            })
        })
        .unwrap_or_default()
}

/// The rejection of a projection below `._subtree`: subtree is terminal, as
/// it already designates its base and every descendant.
pub(in crate::checker) fn subtree_is_terminal_error() -> TypeError {
    TypeError::Unsupported(
        "'_subtree' is a terminal origin projection: nothing can be projected below it".to_string(),
    )
}

/// The operand of a call with one positional argument (`ImmOrigin(o)`,
/// `MyImm(o)`), which may convert an origin; `None` for any other
/// expression, an `origin_of` observation included.
pub(in crate::checker) fn conversion_operand(expression: &Expr) -> Option<&Expr> {
    match &expression.kind {
        ExprKind::Call {
            name, args, kwargs, ..
        } if kwargs.is_empty() && name != "origin_of" => match args.as_slice() {
            [operand] => Some(operand),
            _ => None,
        },
        _ => None,
    }
}

/// Upstream's `o.unsafe_mut_cast[m]()` (`Origin.unsafe_mut_cast`) in an
/// origin clause: the receiver, and the destination mutability argument.
/// The signature lowerings hold no checker, so they recognize the cast by
/// its spelling; the checker's own readers read it through the declaration
/// ([`Checker::origin_method_cast`]).
pub(in crate::checker) fn origin_mut_cast_syntax(
    expression: &Expr,
) -> Option<(&Expr, &mojito_ast::ast::ParamArg)> {
    let ExprKind::Invoke {
        callee,
        param_args,
        args,
        kwargs,
    } = &expression.kind
    else {
        return None;
    };
    let ExprKind::Member { object, field } = &callee.kind else {
        return None;
    };
    let [destination] = param_args.as_slice() else {
        return None;
    };
    let destination = match destination {
        mojito_ast::ast::ParamArg::Named { name, value } if name == "dest_mut" => value.as_ref(),
        mojito_ast::ast::ParamArg::Named { .. } => return None,
        positional @ mojito_ast::ast::ParamArg::Value(_) => positional,
    };
    (field == "unsafe_mut_cast" && args.is_empty() && kwargs.is_empty())
        .then_some((object.as_ref(), destination))
}

pub(in crate::checker) fn validate_origin_expr(
    expr: &Expr,
    origin_params: &HashSet<&str>,
    value_params: &HashSet<&str>,
    values: &dyn OriginDecls,
) -> Result<(), TypeError> {
    if let Some(conversion) = values.conversion(expr) {
        return validate_origin_expr(conversion?.0, origin_params, value_params, values);
    }
    if let Some((receiver, _)) = origin_mut_cast_syntax(expr) {
        return validate_origin_expr(receiver, origin_params, value_params, values);
    }
    if let Some(projection) = values.projection(expr) {
        return validate_origin_expr(projection.base, origin_params, value_params, values);
    }
    if let Some(application) = values.application(expr) {
        return validate_origin_expr(application.operand, origin_params, value_params, values);
    }
    match &expr.kind {
        ExprKind::Identifier(name)
            if name == "_"
                || name == "self"
                || origin_params.contains(name.as_str())
                || value_params.contains(name.as_str()) =>
        {
            Ok(())
        }
        _ if values.value(expr).is_some() => Ok(()),
        ExprKind::Call {
            name,
            args,
            kwargs,
            param_args,
        } if name == "origin_of" && kwargs.is_empty() && param_args.is_empty() => {
            if args.is_empty() {
                return Err(TypeError::Unsupported(
                    "origin_of requires at least one parameter place".to_string(),
                ));
            }
            for argument in args {
                let Some((root, _)) = place_path(argument) else {
                    return Err(TypeError::Unsupported(
                        "origin_of requires parameter places".to_string(),
                    ));
                };
                if root != "self" && !value_params.contains(root) {
                    return Err(TypeError::UndefinedVariable(root.to_string()));
                }
            }
            Ok(())
        }
        // Upstream's qualified struct-binder spelling: `ref [Self.o]` names
        // the enclosing origin parameter exactly like the bare binder.
        ExprKind::Member { object, field }
            if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                && origin_params.contains(field.as_str()) =>
        {
            Ok(())
        }
        ExprKind::Member { .. } | ExprKind::Index { .. } => {
            let Some((root, _)) = place_path(expr) else {
                return Err(TypeError::Unsupported("invalid origin place".to_string()));
            };
            if root == "self" || value_params.contains(root) {
                Ok(())
            } else {
                Err(TypeError::UndefinedVariable(root.to_string()))
            }
        }
        ExprKind::Identifier(name) => Err(TypeError::UndefinedVariable(name.clone())),
        _ => Err(TypeError::Unsupported(
            "origin clauses must name origins or parameter places".to_string(),
        )),
    }
}

/// The pin's rejection for a bare struct-parameter reference in a member
/// origin clause.
pub(in crate::checker) fn unqualified_struct_binder(name: &str) -> TypeError {
    TypeError::Unsupported(format!(
        "unqualified access to struct parameter '{name}'; use 'Self.{name}' instead"
    ))
}

/// Whether a delegated-call receiver path (`self.a.b`) roots at `self`.
pub(in crate::checker) fn receiver_rooted_at_self(object: &Expr) -> bool {
    let mut root = object;
    while let ExprKind::Member { object, .. } = &root.kind {
        root = object;
    }
    matches!(&root.kind, ExprKind::Identifier(name) if name == "self")
}

/// The origin-parameter binder an origin-clause expression names: the bare
/// binder (`o`) or upstream's qualified struct-binder spelling (`Self.o`).
pub(in crate::checker) fn origin_binder_name(expression: &Expr) -> Option<&str> {
    match &expression.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
            Some(field)
        }
        _ => None,
    }
}

pub(in crate::checker) fn lower_ref_param_sigs(
    decls: &[ParamDecl],
    params: &[&FnParam],
    struct_params: usize,
    values: &dyn OriginDecls,
) -> Result<Vec<Option<mojito_types::origin::RefSig>>, TypeError> {
    params
        .iter()
        .map(|param| {
            lower_ref_convention_sig(
                param.convention,
                param.origin.as_ref(),
                decls,
                params,
                struct_params,
                values,
            )
        })
        .collect()
}

/// The `ref` contract of one argument passed by `convention`: its clause
/// `origin` lowered, a bare `ref` inferring its origin and mutability in
/// `AddressSpace.generic`, and `None` for any other convention. The
/// receiver's is lowered the same way, as upstream types argument 0, its
/// clause's binders read beside the method's regular `params`. A clause
/// projecting an interior at a binder's tag
/// (`ref[o._get_owned_interior[name]] x`) is upstream's use of a
/// parametric tag, which it rejects.
pub(in crate::checker) fn lower_ref_convention_sig(
    convention: Option<ArgConvention>,
    origin: Option<&mojito_ast::ast::OriginSpec>,
    decls: &[ParamDecl],
    params: &[&FnParam],
    struct_params: usize,
    values: &dyn OriginDecls,
) -> Result<Option<mojito_types::origin::RefSig>, TypeError> {
    if convention != Some(ArgConvention::Ref) {
        return Ok(None);
    }
    match origin {
        Some(spec) => {
            let sig = lower_ref_sig(spec, decls, params, struct_params, values)?;
            if sig_origin_has_parametric_tag(&sig.origin) {
                return Err(TypeError::ParametricInteriorTag);
            }
            Ok(Some(sig))
        }
        None => Ok(Some(mojito_types::origin::RefSig {
            origin: mojito_types::origin::SigOrigin::Infer,
            mutability: mojito_types::origin::Mutability::unsolved(),
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })),
    }
}

impl Checker<'_> {
    /// `signature`, lowered over `decls`, with each interior tag naming a
    /// declared `StringLiteral` binder
    /// ([`InteriorTag::Binder`](mojito_types::origin::InteriorTag::Binder))
    /// read as the body reads that binder, so a body's reference at
    /// `base_origin._get_owned_interior[name]` is the contract's own
    /// origin, as upstream's body and signature name one `name`.
    pub(in crate::checker) fn body_interior_tags(
        &self,
        signature: mojito_types::origin::RefSig,
        decls: &[ParamDecl],
    ) -> mojito_types::origin::RefSig {
        super::bind_ref_sig_operands(signature, &|index| {
            let binder = sig_interior_tag_decl(decls, index)?;
            let read = Expr::new(
                ExprKind::Identifier(binder.name().to_string()),
                mojito_common::token::DUMMY_SPAN,
            );
            self.fold_ct_expr(&read).ok()
        })
    }

    /// Reject a result that names the origin of a value with no memory to
    /// borrow, as upstream does: every `origin_of(p)` in the result's
    /// `reference` convention and annotation (`ret`, else the named `out`
    /// result's) judges its root `p`
    /// — a parameter of `params`, typed by `param_tys`, or the `receiver` —
    /// by convention and type. A `ref` place always has memory. Any other
    /// may not name a type that is, or might expand to, `RegisterPassable`,
    /// and a read trivially register-passable one has no memory origin at
    /// all. A root the
    /// signature cannot resolve is left to origin lowering.
    pub(in crate::checker) fn check_result_origins(
        &self,
        ret: Option<&Expr>,
        reference: Option<&mojito_ast::ast::OriginSpec>,
        params: &[FnParam],
        param_tys: &[Ty],
        receiver: Option<(Option<ArgConvention>, &Ty)>,
    ) -> Result<(), TypeError> {
        use super::traits::RegisterPassability;
        let Some(annotation) =
            ret.or_else(|| mojito_ast::ast::named_result(params).map(|result| &result.ty))
        else {
            return Ok(());
        };
        let mut roots = Vec::new();
        for expression in reference.into_iter().flatten() {
            clause_roots(expression, params, self, &mut roots);
        }
        result_origin_roots(annotation, self, &mut roots);
        for root in roots {
            let (convention, ty) = if root == "self" {
                match receiver {
                    Some(receiver) => receiver,
                    None => continue,
                }
            } else {
                match params.iter().position(|param| param.name == root) {
                    Some(index) if index < param_tys.len() => {
                        (params[index].convention, &param_tys[index])
                    }
                    _ => continue,
                }
            };
            if matches!(convention, Some(ArgConvention::Ref | ArgConvention::Out)) {
                continue;
            }
            let read = matches!(convention, None | Some(ArgConvention::Imm));
            let place = root.to_string();
            match self.register_passability(self.asked(ty)) {
                RegisterPassability::Excluded => {}
                RegisterPassability::Possible => {
                    return Err(TypeError::ReturnedOriginRegisterPassable { place, ty: None });
                }
                RegisterPassability::Proven
                    if read && self.is_trivial_register_passable(self.asked(ty)) =>
                {
                    return Err(TypeError::NoMemoryOrigin {
                        ty: ty.to_string(),
                        context: "origin specifier".into(),
                    });
                }
                RegisterPassability::Proven => {
                    return Err(TypeError::ReturnedOriginRegisterPassable {
                        place,
                        ty: Some(ty.to_string()),
                    });
                }
            }
        }
        Ok(())
    }

    /// The origin slots a struct-typed or associated-application return
    /// annotation binds to the callee's places (`-> P[origin_of(xs)]`,
    /// `-> Wrap[origin_of(self.xs)]`, `-> C.IteratorType[origin_of(items)]`),
    /// one [`ViewReturnOrigin`] per resolvable slot. Each slot's argument
    /// lowers like a `ref [...]` clause; its mutability is the callee's own
    /// capability over the named place — a `mut` parameter or `mut self`
    /// writes, a read parameter or receiver does not — so a call site can
    /// judge a write through the result's pointer field as upstream does. A
    /// placeholder slot, or one naming what the signature cannot lower, is
    /// left symbolic.
    pub(in crate::checker) fn view_return_origins(
        &self,
        ret: Option<&Expr>,
        decls: &[ParamDecl],
        params: &[&FnParam],
        struct_params: usize,
        self_convention: Option<ArgConvention>,
        self_ref: Option<&mojito_types::origin::RefSig>,
    ) -> Vec<ViewReturnOrigin> {
        use mojito_types::origin::{Mutability, SigOrigin};
        // The capability the callee itself holds over the place a lowered
        // origin names.
        let place_mutability = |origin: &SigOrigin| -> Option<Mutability> {
            let mut base = origin;
            while let SigOrigin::Projected(inner, _) = base {
                base = inner;
            }
            let convention = match base {
                SigOrigin::Self_ => self_convention,
                SigOrigin::Param(index) => params.get(*index)?.convention,
                _ => return None,
            };
            Some(match convention {
                Some(ArgConvention::Mut) => Mutability::Mutable,
                Some(ArgConvention::Ref) => Mutability::unsolved(),
                _ => Mutability::Immutable,
            })
        };
        // A binder the result names stands for the `ref` parameters bound
        // through it, as a call binds it.
        let ref_params =
            lower_ref_param_sigs(decls, params, struct_params, self).unwrap_or_default();
        // A slot's argument as a contract. A struct's own origin binder
        // (`Self.origin`) names no place of the callee, so it is no view
        // slot.
        let contract = |expression: &Expr| -> Option<mojito_types::origin::RefSig> {
            if matches!(&expression.kind, ExprKind::Identifier(name) if name == "_" || name == "...")
                || expression.self_member().is_some()
            {
                return None;
            }
            let spec: mojito_ast::ast::OriginSpec = vec![expression.clone()];
            let sig = lower_ref_sig(&spec, decls, params, struct_params, self).ok()?;
            let mut sig =
                bind_ref_binders_with_receiver(self_ref, &ref_params, Some(&sig), &|_| true).1?;
            if sig.mutability.is_unsolved()
                && let Some(mutability) = place_mutability(&sig.origin)
            {
                sig.mutability = mutability;
            }
            Some(sig)
        };
        // An associated application (`-> C.IteratorType[origin_of(items)]`):
        // each explicit origin argument, which a free call binds before the
        // member resolves (`check_member_view_return` rejects the rest).
        if let Some((object, arguments)) = ret.and_then(Expr::bracket_operands)
            && let ExprKind::Member { object: base, .. } = &object.kind
            && !matches!(&base.kind, ExprKind::Identifier(name) if name == "Self")
        {
            return arguments
                .iter()
                .enumerate()
                .filter_map(|(position, argument)| match argument {
                    mojito_ast::ast::ParamArg::Value(expression)
                        if crate::checker::type_resolution::syntactic_origin_argument(argument) =>
                    {
                        contract(expression).map(|sig| ViewReturnOrigin {
                            slot: ViewReturnSlot::Member(position),
                            sig,
                        })
                    }
                    _ => None,
                })
                .collect();
        }
        let mut slots = Vec::new();
        if let Some(ret) = ret {
            self.struct_view_return_slots(ret, &contract, &mut Vec::new(), &mut slots);
        }
        slots
    }

    /// The origin slots of the struct application `ty` and of every struct
    /// application nested in its type arguments
    /// (`-> List[RefBox[origin_of(source)]]`), each at its
    /// [`ResultOriginSlot`] path below the result, as
    /// upstream's call substitutes its argument origins throughout the
    /// result type.
    fn struct_view_return_slots(
        &self,
        ty: &Expr,
        contract: &dyn Fn(&Expr) -> Option<mojito_types::origin::RefSig>,
        path: &mut Vec<usize>,
        slots: &mut Vec<ViewReturnOrigin>,
    ) {
        let Some((name, arguments)) = ty.bracket_application().filter(|(name, _)| *name != "Self")
        else {
            return;
        };
        let Some(info) = self.structs.get(name) else {
            return;
        };
        let explicit: Vec<&ParamDecl> = info.explicit_params().collect();
        let mut positional = explicit.iter();
        for argument in arguments.iter() {
            let (decl, expression) = match argument {
                mojito_ast::ast::ParamArg::Named { name, value } => {
                    let Some(decl) = explicit.iter().find(|decl| decl.name() == name) else {
                        continue;
                    };
                    match value.as_ref() {
                        mojito_ast::ast::ParamArg::Value(expression) => (*decl, expression),
                        mojito_ast::ast::ParamArg::Named { .. } => continue,
                    }
                }
                mojito_ast::ast::ParamArg::Value(expression) => {
                    let Some(decl) = positional.next() else {
                        break;
                    };
                    (*decl, expression)
                }
            };
            match decl {
                ParamDecl::Origin { origin, .. } if !is_origin_set(decl) => {
                    if let Some(sig) = contract(expression) {
                        slots.push(ViewReturnOrigin {
                            slot: ViewReturnSlot::Struct(ResultOriginSlot {
                                path: path.clone(),
                                slot: *origin,
                            }),
                            sig,
                        });
                    }
                }
                ParamDecl::Type { .. } => {
                    let Some(position) = info
                        .params
                        .decls()
                        .iter()
                        .position(|candidate| candidate.id() == decl.id())
                    else {
                        continue;
                    };
                    path.push(position);
                    self.struct_view_return_slots(expression, contract, path, slots);
                    path.pop();
                }
                _ => {}
            }
        }
    }
}

/// Reject a result that is itself an associated application over an
/// argument's place the call cannot bind at the member's arguments, before
/// the member resolves ([`ViewReturnSlot::Member`]): a concrete base's member
/// over a parameter's origin (`-> List[Int].IteratorType[origin_of(xs)]`,
/// which resolves at the declaration), and a method's member over a
/// non-receiver argument's origin or, over an abstract base, a receiver
/// field's (`-> Self.C.IteratorType[origin_of(self.items)]`). Only a
/// top-level result is judged. The pin binds each; no program the corpus or
/// the library holds spells one, so each names a free-function spelling that
/// runs (`docs/non-goals.md`).
pub(in crate::checker) fn check_member_view_return(
    ctx: &Context,
    contract: &[ViewReturnOrigin],
    ret: AstType,
    method: bool,
) -> Result<(), TypeError> {
    use mojito_types::origin::SigOrigin;
    // Whether `origin` roots at a parameter, and whether at a projection of
    // the receiver.
    fn roots(origin: &SigOrigin) -> (bool, bool) {
        match origin {
            SigOrigin::Param(_) => (true, false),
            SigOrigin::Projected(base, path) => match base.as_ref() {
                SigOrigin::Self_ => (false, !path.is_empty()),
                base => roots(base),
            },
            SigOrigin::Union(members) => members.iter().map(roots).fold(
                (false, false),
                |(param, field), (member_param, member_field)| {
                    (param || member_param, field || member_field)
                },
            ),
            _ => (false, false),
        }
    }
    let (param, field) = contract
        .iter()
        .filter(|origin| matches!(origin.slot, ViewReturnSlot::Member(_)))
        .map(|origin| roots(&origin.sig.origin))
        .fold(
            (false, false),
            |(param, field), (member_param, member_field)| {
                (param || member_param, field || member_field)
            },
        );
    let member = ret.is_associated(ctx);
    let message = if method && param {
        "a method result type that is an associated member over an argument's origin \
         (`-> C.IteratorType[origin_of(other)]`); declare a free function generic over the \
         base instead: `def f[C: Iterable](ref xs: C) -> C.IteratorType[origin_of(xs)]`"
    } else if method && field && member {
        "a method result type that is an associated member over a receiver field's origin \
         (`-> Self.C.IteratorType[origin_of(self.items)]`); declare a free function over the \
         receiver instead: `def view[C: Iterable](ref h: Holder[C]) -> \
         C.IteratorType[origin_of(h.items)]`"
    } else if param && !member {
        "a result type that is a concrete base's associated member over a parameter's origin \
         (`-> List[Int].IteratorType[origin_of(xs)]`); declare the function generic over the \
         base instead: `def f[C: Iterable](ref xs: C) -> C.IteratorType[origin_of(xs)]`"
    } else {
        return Ok(());
    };
    Err(TypeError::Unsupported(message.to_string()))
}

/// The name of a callable's `read` heterogeneous collector (`*args: *Ts`),
/// the one collector whose `VariadicPack` type carries the callable's
/// implicit pack origin.
pub(in crate::checker) fn pack_collector(params: &[FnParam]) -> Option<&str> {
    params
        .iter()
        .find(|param| {
            param.kind == mojito_ast::ast::ParamKind::Variadic
                && matches!(param.convention, None | Some(ArgConvention::Imm))
                && matches!(&param.ty.kind, ExprKind::Spread(_))
        })
        .map(|param| param.name.as_str())
}

/// Whether an origin-clause member names `collector`'s pack origin, as
/// upstream spells it: `args.origin` or `type_of(args).origin`.
pub(in crate::checker) fn names_pack_origin(member: &Expr, collector: &str) -> bool {
    let ExprKind::Member { object, field } = &member.kind else {
        return false;
    };
    let names_collector = |expression: &Expr| matches!(&expression.kind, ExprKind::Identifier(name) if name == collector);
    field == "origin"
        && match &object.kind {
            ExprKind::Identifier(_) => names_collector(object),
            ExprKind::Call {
                name,
                args,
                kwargs,
                param_args,
            } => {
                name == "type_of"
                    && kwargs.is_empty()
                    && param_args.is_empty()
                    && matches!(args.as_slice(), [argument] if names_collector(argument))
            }
            _ => false,
        }
}

/// The [`RefSig`](mojito_types::origin::RefSig) a `ref [spec]` clause
/// declares, its binders read from the classified list `decls` (the
/// enclosing struct's first `struct_params` origin ids, then the callable's).
pub(in crate::checker) fn lower_ref_sig(
    spec: &mojito_ast::ast::OriginSpec,
    decls: &[ParamDecl],
    params: &[&FnParam],
    struct_params: usize,
    values: &dyn OriginDecls,
) -> Result<mojito_types::origin::RefSig, TypeError> {
    use mojito_types::origin::{Mutability, Origin, RefSig, SigOrigin};
    let (spec, address_space) = split_ref_clause(spec, decls, values)?;
    let mut members = Vec::new();
    let mut mutability = Mutability::unsolved();
    let mut cast = None;
    for expression in spec.iter() {
        // A mutability cast (`ImmOrigin(o)`, `o.unsafe_mut_cast[m]()`)
        // wraps one member; unwrap it and pin the whole signature's
        // capability, the outermost cast's, after the member lowers
        // normally.
        let mut expression = expression;
        let mut outermost = None;
        loop {
            if let Some(conversion) = values.conversion(expression) {
                let (operand, mutable) = conversion?;
                outermost.get_or_insert_with(|| Mutability::of(mutable));
                expression = operand;
            } else if let Some((receiver, destination)) = origin_mut_cast_syntax(expression) {
                if outermost.is_none() {
                    outermost = Some(cast_sig_mutability(destination, decls)?);
                }
                expression = receiver;
            } else {
                break;
            }
        }
        if outermost.is_some() {
            cast = outermost;
        }
        if let Some(OriginProjection {
            base: base_expression,
            kind,
        }) = values.projection(expression)
        {
            let segment = lower_sig_projection(kind, decls)?;
            let base =
                lower_sig_origin_expression(base_expression, decls, params, struct_params, values)?;
            // A projection off a named origin parameter carries that
            // parameter's declared mutability, exactly like the bare binder
            // (either spelling: `o` or `Self.o`).
            if let Some(base_name) = origin_binder_name(base_expression)
                && let Some((decl, _)) = origin_decl(decls, base_name)
            {
                mutability = origin_decl_mutability(decl, decls);
            }
            members.push(SigOrigin::Projected(Box::new(base), vec![segment]));
            continue;
        }
        // An `Origin`-valued application lowers as the origin its value
        // projects from its operand, at the operand binder's mutability
        // when its value's `mut` is that binder's.
        if let Some(application) = values.application(expression) {
            if application.follows_operand
                && let Some(base_name) = origin_binder_name(application.operand)
                && let Some((decl, _)) = origin_decl(decls, base_name)
            {
                mutability = origin_decl_mutability(decl, decls);
            }
            members.push(lower_sig_origin_expression(
                expression,
                decls,
                params,
                struct_params,
                values,
            )?);
            continue;
        }
        match &expression.kind {
            ExprKind::Identifier(name) if name == "_" => members.push(SigOrigin::Infer),
            ExprKind::Identifier(name) if name == "self" => members.push(SigOrigin::Self_),
            _ if let Some((origin, mutable)) = values.value(expression).filter(|_| {
                origin_binder_name(expression).is_none_or(|name| origin_decl(decls, name).is_none())
            }) =>
            {
                members.push(match origin {
                    Origin::Static => SigOrigin::Static,
                    Origin::Untracked { mutable } => SigOrigin::Untracked { mutable },
                    Origin::UnsafeAny { mutable } => SigOrigin::UnsafeAny { mutable },
                    other => SigOrigin::Bound(other),
                });
                mutability = Mutability::of(mutable);
            }
            ExprKind::Identifier(name) => {
                if let Some(index) = params.iter().position(|param| param.name == *name) {
                    members.push(SigOrigin::Param(index));
                    continue;
                }
                // The pin requires the qualified spelling for struct origin
                // parameters referenced from member clauses.
                let (decl, origin_id) = origin_decl(decls, name)
                    .ok_or_else(|| TypeError::UndefinedVariable(name.clone()))?;
                if !name.starts_with("__") && (origin_id.0 as usize) < struct_params {
                    return Err(unqualified_struct_binder(name));
                }
                mutability = origin_decl_mutability(decl, decls);
                // The callable's own binder names itself, as upstream's
                // contract does; a call binds it from the `ref` arguments
                // whose clauses name it ([`bind_ref_binders`]).
                if (origin_id.0 as usize) >= struct_params {
                    members.push(SigOrigin::Bound(Origin::Param(origin_id)));
                    continue;
                }
                let first_member = members.len();
                for (index, param) in params.iter().enumerate() {
                    if clause_origins(param.origin.as_deref(), decls).is_some_and(|origin| {
                        matches!(&*origin, [expression] if origin_binder_name(expression) == Some(name.as_str()))
                    }) {
                        members.push(SigOrigin::Param(index));
                    }
                }
                // An enclosing struct Origin can be carried by reference-valued
                // fields even when no ordinary method parameter binds it. Keep
                // that checked semantic binder directly in the method contract
                // instead of collapsing it to an empty inferred union.
                if members.len() == first_member {
                    members.push(SigOrigin::Bound(Origin::Param(origin_id)));
                }
            }
            ExprKind::Call { name, args, .. } if name == "origin_of" => {
                for argument in args {
                    let (root, path) = place_path(argument).ok_or_else(|| {
                        TypeError::Unsupported("origin_of requires parameter places".to_string())
                    })?;
                    let base = if root == "self" {
                        SigOrigin::Self_
                    } else {
                        let index = params
                            .iter()
                            .position(|param| param.name == root)
                            .ok_or_else(|| TypeError::UndefinedVariable(root.to_string()))?;
                        SigOrigin::Param(index)
                    };
                    members.push(project_sig_origin(base, &path));
                }
            }
            // Upstream's qualified struct-binder spelling: `ref [Self.o]` names
            // the enclosing origin parameter exactly like the bare binder.
            ExprKind::Member { object, field }
                if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                    && let Some((decl, origin_id)) = origin_decl(decls, field) =>
            {
                mutability = origin_decl_mutability(decl, decls);
                let first_member = members.len();
                for (index, param) in params.iter().enumerate() {
                    if clause_origins(param.origin.as_deref(), decls).is_some_and(|origin| {
                        matches!(&*origin, [expression] if origin_binder_name(expression) == Some(field.as_str()))
                    }) {
                        members.push(SigOrigin::Param(index));
                    }
                }
                if members.len() == first_member {
                    members.push(SigOrigin::Bound(mojito_types::origin::Origin::Param(
                        origin_id,
                    )));
                }
            }
            ExprKind::Member { .. } | ExprKind::Index { .. } => {
                let (root, path) = place_path(expression)
                    .ok_or_else(|| TypeError::Unsupported("invalid origin place".to_string()))?;
                let base = if root == "self" {
                    SigOrigin::Self_
                } else {
                    let index = params
                        .iter()
                        .position(|param| param.name == root)
                        .ok_or_else(|| TypeError::UndefinedVariable(root.to_string()))?;
                    SigOrigin::Param(index)
                };
                members.push(project_sig_origin(base, &path));
            }
            _ => {
                return Err(TypeError::Unsupported(
                    "unsupported origin contract".to_string(),
                ));
            }
        }
    }
    members.sort_by_key(|member| match member {
        SigOrigin::Self_ => 0,
        SigOrigin::Param(i) => i + 1,
        _ => usize::MAX,
    });
    members.dedup();
    let origin = match members.as_slice() {
        [] => SigOrigin::Infer,
        [single] => single.clone(),
        _ => SigOrigin::union(members),
    };
    if let Some(cast) = cast {
        mutability = cast;
    }
    Ok(RefSig {
        origin,
        mutability,
        address_space,
    })
}

/// The `Origin` binder `name` declares in the classified list `decls`
/// (never an `OriginSet` one), with the
/// [`OriginParamId`](mojito_types::origin::OriginParamId) it was classified
/// at.
pub(in crate::checker) fn origin_decl<'a>(
    decls: &'a [ParamDecl],
    name: &str,
) -> Option<(&'a ParamDecl, mojito_types::origin::OriginParamId)> {
    decls.iter().find_map(|decl| match decl {
        ParamDecl::Origin { origin, .. } if decl.name() == name && !is_origin_set(decl) => {
            Some((decl, *origin))
        }
        _ => None,
    })
}

/// The declared mutability of `decl`, an origin binder of `decls`, as a
/// signature reads it: a closed one, a sibling `Bool` binder, and anything
/// else unsolved.
pub(in crate::checker) fn origin_decl_mutability(
    decl: &ParamDecl,
    decls: &[ParamDecl],
) -> mojito_types::origin::Mutability {
    use mojito_types::origin::Mutability;
    use mojito_types::types::OriginMutability;
    match decl {
        ParamDecl::Origin {
            mutability: OriginMutability::Fixed(mutable),
            ..
        } => Mutability::of(*mutable),
        ParamDecl::Origin {
            mutability: OriginMutability::Binder(binder),
            ..
        } if decls.iter().any(|sibling| *sibling.id() == binder.id) => {
            Mutability::param(binder.clone())
        }
        _ => Mutability::unsolved(),
    }
}

/// The contract-level origin a named origin binder denotes: a callable's
/// own binder (declared at or past `struct_params`) itself; an enclosing
/// struct's, the value parameter(s) carrying it, else the checked semantic
/// binder itself (one bound only by reference-valued fields).
pub(in crate::checker) fn sig_origin_for_binder(
    name: &str,
    decls: &[ParamDecl],
    params: &[&FnParam],
    struct_params: usize,
) -> Option<mojito_types::origin::SigOrigin> {
    use mojito_types::origin::SigOrigin;
    let (_, origin_id) = origin_decl(decls, name)?;
    if (origin_id.0 as usize) >= struct_params {
        return Some(SigOrigin::Bound(mojito_types::origin::Origin::Param(
            origin_id,
        )));
    }
    let members = params
        .iter()
        .enumerate()
        .filter_map(|(index, parameter)| {
            parameter
                .origin
                .as_ref()
                .is_some_and(|origin| {
                    matches!(origin.as_slice(), [expression] if origin_binder_name(expression) == Some(name))
                })
                .then_some(SigOrigin::Param(index))
        })
        .collect::<Vec<_>>();
    Some(match members.as_slice() {
        [] => SigOrigin::Bound(mojito_types::origin::Origin::Param(origin_id)),
        [single] => single.clone(),
        _ => SigOrigin::union(members),
    })
}

/// The root of every `origin_of(...)` place a result annotation names, in
/// source order: in the operands of every bracket along the annotation's
/// member and subscript chain, at any depth. A function type's own origins
/// are its contract's, not the result's.
fn result_origin_roots<'a>(
    annotation: &'a Expr,
    values: &dyn OriginDecls,
    roots: &mut Vec<&'a str>,
) {
    match &annotation.kind {
        ExprKind::Member { object, .. } => result_origin_roots(object, values, roots),
        ExprKind::Index { object, index } => {
            result_origin_roots(object, values, roots);
            if !matches!(index.kind, ExprKind::EmptySubscript) {
                origin_roots(index, values, roots);
            }
        }
        ExprKind::MultiIndex { object, args } => {
            let operands = args
                .iter()
                .map(SubscriptArg::value)
                .map(|value| (!value.is_slice_literal()).then_some(value))
                .collect::<Option<Vec<_>>>();
            if let Some(operands) = operands {
                result_origin_roots(object, values, roots);
                for operand in operands {
                    origin_roots(operand, values, roots);
                }
            }
        }
        _ => {}
    }
}

/// The `origin_of(...)` place roots of one origin expression, under its
/// mutability casts and interior projections.
fn origin_roots<'a>(expression: &'a Expr, values: &dyn OriginDecls, roots: &mut Vec<&'a str>) {
    let expression = origin_operand(expression, values);
    if let ExprKind::Call { name, args, .. } = &expression.kind
        && name == "origin_of"
    {
        roots.extend(
            args.iter()
                .filter_map(|argument| place_path(argument).map(|(root, _)| root)),
        );
    }
}

/// An origin expression under its mutability casts, conversions, and
/// interior projections.
fn origin_operand<'a>(expression: &'a Expr, values: &dyn OriginDecls) -> &'a Expr {
    let mut expression = expression;
    loop {
        if let Some(operand) = conversion_operand(expression) {
            expression = operand;
        } else if let Some((receiver, _)) = origin_mut_cast_syntax(expression) {
            expression = receiver;
        } else if let Some(projection) = values.projection(expression) {
            expression = projection.base;
        } else if let Some(application) = values.application(expression) {
            expression = application.operand;
        } else {
            return expression;
        }
    }
}

/// The place roots one `ref [...]` clause operand names: its
/// `origin_of(...)` places, or the place it names bare (`ref [x]`,
/// `ref [self.f]`), as upstream reads a bare place as that place's origin.
/// An operand naming a declared origin value or binder (`o`, `Self.o`) or
/// a pack's origin (`args.origin`) names no place.
fn clause_roots<'a>(
    expression: &'a Expr,
    params: &[FnParam],
    values: &dyn OriginDecls,
    roots: &mut Vec<&'a str>,
) {
    let operand = origin_operand(expression, values);
    let names_origin = matches!(
        &operand.kind,
        ExprKind::Member { object, .. }
            if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
    ) || params
        .iter()
        .any(|param| names_pack_origin(operand, &param.name));
    match &operand.kind {
        ExprKind::Identifier(_) | ExprKind::Member { .. } | ExprKind::Index { .. }
            if !names_origin && values.value(operand).is_none() =>
        {
            roots.extend(place_path(operand).map(|(root, _)| root));
        }
        _ => origin_roots(expression, values, roots),
    }
}

/// The capability `o.unsafe_mut_cast[destination]()` pins a `ref` clause
/// to: a `Bool` literal's, or the `Bool` binder of `decls` the destination
/// names (`m`, `Self.mut`).
fn cast_sig_mutability(
    destination: &mojito_ast::ast::ParamArg,
    decls: &[ParamDecl],
) -> Result<mojito_types::origin::Mutability, TypeError> {
    use mojito_ast::ast::ParamArg;
    use mojito_types::origin::Mutability;
    let name = match destination {
        ParamArg::Value(Expr {
            kind: ExprKind::Bool(mutable),
            ..
        }) => return Ok(Mutability::of(*mutable)),
        ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) => Some(name.as_str()),
        ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
            Some(field.as_str())
        }
        _ => None,
    };
    name.and_then(|name| {
        decls
            .iter()
            .find(|decl| matches!(decl, ParamDecl::Value { .. }) && decl.name() == name)
    })
    .map(|decl| Mutability::param(decl.binder()))
    .ok_or_else(|| {
        TypeError::Unsupported(
            "an 'unsafe_mut_cast' in a reference origin clause whose mutability is neither \
             a Bool literal nor a Bool binder in scope"
                .to_string(),
        )
    })
}

/// Whether a contract origin projects an interior at a tag a binder
/// decides.
fn sig_origin_has_parametric_tag(origin: &mojito_types::origin::SigOrigin) -> bool {
    use mojito_types::origin::{OriginSeg, SigOrigin};
    match origin {
        SigOrigin::Projected(base, path) => {
            path.iter()
                .any(|segment| matches!(segment, OriginSeg::Interior(tag) if tag.known().is_none()))
                || sig_origin_has_parametric_tag(base)
        }
        SigOrigin::Union(members) => members.iter().any(sig_origin_has_parametric_tag),
        _ => false,
    }
}

/// The implicit origin a signature gives an argument it does not declare
/// `ref`, as upstream's `hasImplicitOrigin` decides it.
#[derive(Debug, Clone)]
pub(in crate::checker) struct ImplicitOrigin {
    /// Its position among the signature's implicit origins.
    index: u32,
    /// Whether a `!lit.ref` over it is mutable: every convention's but
    /// `read`'s.
    mutability: mojito_types::origin::Mutability,
    /// Whether the argument is typed over it: every one but a
    /// register-passable `read` one whose destructor runs code, which is
    /// typed by its value.
    typed: bool,
}

/// The implicit origin of each argument of a signature that has one.
#[derive(Debug, Default)]
pub(in crate::checker) struct ImplicitOrigins {
    receiver: Option<ImplicitOrigin>,
    regular: Vec<Option<ImplicitOrigin>>,
    /// How many the signature declares, its collectors' among them.
    count: u32,
}

impl Checker<'_> {
    /// The implicit origins of a signature taking `receiver`, then each of
    /// `regular`, with its positional collector before the `collector`-th,
    /// each argument its convention and declared type.
    pub(in crate::checker) fn implicit_origins(
        &self,
        receiver: Option<(Option<ArgConvention>, AstType)>,
        regular: impl IntoIterator<Item = (Option<ArgConvention>, AstType)>,
        collector: Option<usize>,
    ) -> ImplicitOrigins {
        use mojito_types::origin::Mutability;
        let mut next = 0;
        let mut declare = |(convention, ty): (Option<ArgConvention>, AstType)| {
            let (mutability, typed) = match convention {
                Some(ArgConvention::Mut) => (Mutability::Mutable, true),
                Some(ArgConvention::Var | ArgConvention::Deinit) if self.memory_only(ty) => {
                    (Mutability::Mutable, true)
                }
                None | Some(ArgConvention::Imm) if !self.borrowed_in_register(ty) => {
                    (Mutability::Immutable, self.memory_only(ty))
                }
                _ => return None,
            };
            let index = next;
            next += 1;
            Some(ImplicitOrigin {
                index,
                mutability,
                typed,
            })
        };
        let receiver = receiver.and_then(&mut declare);
        let regular = regular
            .into_iter()
            .enumerate()
            .map(|(position, argument)| {
                if collector == Some(position) {
                    // A collector takes its pack's address.
                    declare((Some(ArgConvention::Mut), argument.1));
                }
                declare(argument)
            })
            .collect();
        ImplicitOrigins {
            receiver,
            regular,
            count: next,
        }
    }
}

impl ImplicitOrigins {
    /// These, with one more for each bare `ref` argument of `contracts`,
    /// after every other: a function type's names no binder, so its origin
    /// and its mutability are what each call lends.
    pub(in crate::checker) fn with_bare_references(
        mut self,
        contracts: &[Option<mojito_types::origin::RefSig>],
    ) -> Self {
        for (origin, contract) in self.regular.iter_mut().zip(contracts) {
            if contract
                .as_ref()
                .is_some_and(|contract| contract.origin == mojito_types::origin::SigOrigin::Infer)
            {
                *origin = Some(ImplicitOrigin {
                    index: self.count,
                    mutability: mojito_types::origin::Mutability::unsolved(),
                    typed: true,
                });
                self.count += 1;
            }
        }
        self
    }
}

impl ImplicitOrigins {
    /// The `!lit.ref` types of the method `sig` where its implicit origins
    /// are these: which arguments pass by address may differ from where it
    /// was declared, so each implicit origin its types name is renumbered to
    /// the same argument's here.
    pub(in crate::checker) fn redeclared(
        &self,
        sig: &MethodSig,
        self_ty: &Ty,
    ) -> Result<ReferenceTypes, TypeError> {
        use mojito_types::origin::RefTy;
        let declared = sig.references();
        let receiver = sig.has_self.then_some(CalleeArgument::Receiver);
        let own = |argument: CalleeArgument| match argument {
            CalleeArgument::Receiver => self.receiver.as_ref(),
            CalleeArgument::Regular(at) => self.regular.get(at)?.as_ref(),
        };
        let value = |argument: CalleeArgument| match argument {
            CalleeArgument::Receiver => self_ty,
            CalleeArgument::Regular(at) => sig.value_ty(at),
        };
        let renumbered = |reference: &RefTy| {
            let missing = std::cell::Cell::new(None);
            let origin = reference.origin.map_implicit(&|index| {
                let Some(owner) = declared.owner(index) else {
                    return index;
                };
                own(owner).map_or_else(
                    || {
                        missing.set(Some(owner));
                        index
                    },
                    |origin| origin.index,
                )
            });
            missing.get().map_or_else(
                || {
                    Ok(RefTy {
                        origin,
                        ..reference.clone()
                    })
                },
                |owner| {
                    Err(TypeError::NoMemoryOrigin {
                        ty: value(owner).to_string(),
                        context: "origin specifier".into(),
                    })
                },
            )
        };
        let argument = |argument: CalleeArgument| {
            let clause = match argument {
                CalleeArgument::Receiver => sig.receiver_clause(),
                CalleeArgument::Regular(at) => sig.ref_clause(at),
            };
            clause.map_or_else(
                || {
                    Ok(own(argument).filter(|origin| origin.typed).map(|origin| {
                        let referent = match argument {
                            CalleeArgument::Receiver => Ty::self_type(),
                            CalleeArgument::Regular(at) => sig.value_ty(at).clone(),
                        };
                        RefTy::implicit(referent, origin.index, origin.mutability.clone())
                    }))
                },
                |reference| renumbered(reference).map(Some),
            )
        };
        Ok(ReferenceTypes {
            arguments: (receiver.into_iter())
                .chain((0..sig.arguments.len()).map(CalleeArgument::Regular))
                .map(argument)
                .collect::<Result<_, _>>()?,
            result: sig.ref_result().map(renumbered).transpose()?,
            implicit_origins: self.count,
        })
    }
}

/// The `ref` clauses of a method being declared, lowered, which
/// [`Checker::reference_types`] types its arguments and its result by.
#[derive(Debug, Default)]
pub(in crate::checker) struct LoweredClauses {
    /// The receiver's. `None` for one that is no `ref`.
    pub receiver: Option<mojito_types::origin::RefSig>,
    /// Each regular argument's. `None` for one that is no `ref`.
    pub params: Vec<Option<mojito_types::origin::RefSig>>,
    pub result: Option<mojito_types::origin::RefSig>,
}

/// The arguments and the result of a signature its `!lit.ref` types are read
/// from ([`Checker::reference_types`]).
pub(in crate::checker) struct ReferenceContracts<'s> {
    /// The receiver's `ref` contract and its type, when it takes one.
    pub receiver: Option<(Option<&'s mojito_types::origin::RefSig>, &'s Ty)>,
    /// Each regular argument's `ref` contract, `None` for one that is no
    /// `ref`.
    pub regular: &'s [Option<mojito_types::origin::RefSig>],
    /// Each regular argument's enclosing struct's origin binder its clause
    /// names (`ref [Self.origin] list`).
    pub binders: &'s [Option<(
        mojito_types::origin::OriginParamId,
        mojito_types::origin::Mutability,
    )>],
    /// Each regular argument's type.
    pub referents: &'s [Ty],
    /// The `ref` result's contract and its type.
    pub result: Option<(&'s mojito_types::origin::RefSig, &'s Ty)>,
    /// The parameters the declaration declares itself.
    pub decls: &'s [ParamDecl],
    pub implicit: ImplicitOrigins,
}

/// The `!lit.ref` types a signature gives its arguments and its result.
#[derive(Debug)]
pub(in crate::checker) struct ReferenceTypes {
    /// The receiver's first when the signature takes one, then each regular
    /// argument's, `None` for one typed by its value.
    pub arguments: Vec<Option<mojito_types::origin::RefTy>>,
    /// The `ref` result's; `None` for a result returned as its value.
    pub result: Option<mojito_types::origin::RefTy>,
    /// How many implicit origins the signature declares.
    pub implicit_origins: u32,
}

impl ReferenceTypes {
    /// The declared type of each argument of the value types `referents`, a
    /// receiver's first when the signature takes one.
    pub(in crate::checker) fn declared_arguments(
        &self,
        referents: impl IntoIterator<Item = Ty>,
    ) -> Vec<Ty> {
        referents
            .into_iter()
            .zip(&self.arguments)
            .map(|(ty, reference)| reference.clone().map_or(ty, Ty::lit_ref))
            .collect()
    }
}

impl Checker<'_> {
    /// The `!lit.ref` type of each argument a declaration takes by address,
    /// and of its `ref` result, as upstream types them.
    ///
    /// A `ref` argument whose clause names an enclosing struct's origin
    /// binder is typed over that binder; any other clause's origin, the
    /// result's among them, is the binder or origin it names, an argument it
    /// names that argument's own origin, and its mutability the clause's.
    /// Any other argument is typed over its implicit origin, and is `None`
    /// when it is typed by its value.
    pub(in crate::checker) fn reference_types(
        &self,
        contracts: &ReferenceContracts<'_>,
    ) -> Result<ReferenceTypes, TypeError> {
        let scope = ReferenceScope {
            checker: self,
            contracts,
        };
        let implicit = &contracts.implicit;
        let receiver = contracts
            .receiver
            .map(|(signature, ty)| scope.argument(signature, ty, None, implicit.receiver.as_ref()));
        let regular = contracts
            .regular
            .iter()
            .zip(contracts.referents)
            .enumerate()
            .map(|(index, (signature, referent))| {
                scope.argument(
                    signature.as_ref(),
                    referent,
                    contracts.binders.get(index).and_then(Option::as_ref),
                    implicit.regular.get(index).and_then(Option::as_ref),
                )
            });
        Ok(ReferenceTypes {
            arguments: receiver
                .into_iter()
                .chain(regular)
                .collect::<Result<_, _>>()?,
            result: contracts
                .result
                .map(|(signature, ty)| scope.reference(signature, ty))
                .transpose()?,
            implicit_origins: implicit.count,
        })
    }
}

impl ImplicitOrigin {
    /// The origin itself, of the signature that declares it.
    const fn origin(&self) -> mojito_types::origin::Origin {
        mojito_types::origin::Origin::Implicit {
            depth: 0,
            index: self.index,
        }
    }
}

impl ImplicitOrigins {
    /// The mutability of the implicit origin at `index`.
    fn mutability(&self, index: u32) -> Option<mojito_types::origin::Mutability> {
        self.receiver
            .iter()
            .chain(self.regular.iter().flatten())
            .find(|origin| origin.index == index)
            .map(|origin| origin.mutability.clone())
    }
}

/// The scope a signature's `ref` clauses name one another in
/// ([`Checker::reference_types`]).
struct ReferenceScope<'s, 'c> {
    checker: &'s Checker<'c>,
    contracts: &'s ReferenceContracts<'s>,
}

impl ReferenceScope<'_, '_> {
    /// The type of an argument of type `referent`: a `ref` one's over
    /// `binder`, or as its clause `signature` says, any other one's over its
    /// `implicit` origin when it is typed over it.
    fn argument(
        &self,
        signature: Option<&mojito_types::origin::RefSig>,
        referent: &Ty,
        binder: Option<&(
            mojito_types::origin::OriginParamId,
            mojito_types::origin::Mutability,
        )>,
        implicit: Option<&ImplicitOrigin>,
    ) -> Result<Option<mojito_types::origin::RefTy>, TypeError> {
        use mojito_types::origin::{Origin, RefTy, SigOrigin};
        let bare = signature.is_some_and(|signature| signature.origin == SigOrigin::Infer);
        let Some(signature) = signature.filter(|_| !bare || implicit.is_none()) else {
            return Ok(implicit.filter(|origin| origin.typed).map(|origin| {
                RefTy::implicit(referent.clone(), origin.index, origin.mutability.clone())
            }));
        };
        let Some((id, mutability)) = binder else {
            return self.reference(signature, referent).map(Some);
        };
        Ok(Some(RefTy {
            referent: referent.clone(),
            origin: Origin::Param(*id),
            mutability: mutability.clone(),
            address_space: signature.address_space.clone(),
        }))
    }

    /// The `!lit.ref` to `referent` the clause `signature` spells.
    fn reference(
        &self,
        signature: &mojito_types::origin::RefSig,
        referent: &Ty,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        let origin = self.origin(&signature.origin, 0)?;
        let mutability = self.clause_mutability(signature, &origin)?;
        Ok(mojito_types::origin::RefTy {
            referent: referent.clone(),
            origin,
            mutability,
            address_space: signature.address_space.clone(),
        })
    }

    /// The origin a clause origin `origin` names in the declaration's
    /// binder scope.
    fn origin(
        &self,
        origin: &mojito_types::origin::SigOrigin,
        depth: usize,
    ) -> Result<mojito_types::origin::Origin, TypeError> {
        use mojito_types::origin::{Origin, SigOrigin};
        let ReferenceContracts {
            receiver,
            regular,
            binders,
            referents,
            implicit,
            ..
        } = self.contracts;
        let named = |signature: Option<&mojito_types::origin::RefSig>,
                     implicit: Option<&ImplicitOrigin>,
                     referent: Option<&Ty>| {
            match (signature, implicit, referent) {
                (Some(signature), Some(implicit), _) if signature.origin == SigOrigin::Infer => {
                    Ok(implicit.origin())
                }
                (Some(signature), ..) if depth <= regular.len() => {
                    self.origin(&signature.origin, depth + 1)
                }
                (None, Some(implicit), _) => Ok(implicit.origin()),
                (None, None, Some(ty)) => Err(TypeError::NoMemoryOrigin {
                    ty: ty.to_string(),
                    context: "origin specifier".into(),
                }),
                _ => Err(TypeError::InvariantViolation(format!(
                    "a 'ref' clause names an argument of no origin ({origin:?})"
                ))),
            }
        };
        Ok(match origin {
            SigOrigin::Bound(origin) => origin.clone(),
            SigOrigin::Static => Origin::Static,
            SigOrigin::Untracked { mutable } => Origin::Untracked { mutable: *mutable },
            SigOrigin::UnsafeAny { mutable } => Origin::UnsafeAny { mutable: *mutable },
            SigOrigin::Projected(base, path) => self.origin(base, depth)?.reprojected(path),
            SigOrigin::Union(members) => Origin::union(
                members
                    .iter()
                    .map(|member| self.origin(member, depth))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            SigOrigin::Param(index) => match binders.get(*index).and_then(Option::as_ref) {
                Some((id, _)) => Origin::Param(*id),
                None => named(
                    regular.get(*index).and_then(Option::as_ref),
                    implicit.regular.get(*index).and_then(Option::as_ref),
                    referents.get(*index),
                )?,
            },
            // A function type takes no receiver, so a clause's `self` is
            // the enclosing method's.
            SigOrigin::Self_ if receiver.is_none() => Origin::SelfParam,
            SigOrigin::Infer if depth == 0 => Origin::Unbound,
            SigOrigin::Self_ => named(
                receiver.and_then(|(signature, _)| signature),
                implicit.receiver.as_ref(),
                receiver.map(|(_, ty)| ty),
            )?,
            SigOrigin::Infer | SigOrigin::Carried(_) => {
                return Err(TypeError::InvariantViolation(format!(
                    "a declaration's 'ref' clause names no origin ({origin:?})"
                )));
            }
        })
    }

    /// The mutability the clause `signature` gives its reference, its
    /// `origin` lowered: a fixed one, the `Bool` binder it names, else the
    /// one its origin decides ([`Self::origin_mutability`]).
    fn clause_mutability(
        &self,
        signature: &mojito_types::origin::RefSig,
        origin: &mojito_types::origin::Origin,
    ) -> Result<mojito_types::origin::Mutability, TypeError> {
        if !signature.mutability.is_unsolved() {
            return Ok(signature.mutability.clone());
        }
        self.origin_mutability(origin).ok_or_else(|| {
            TypeError::InvariantViolation(format!(
                "a 'ref' clause's origin {origin:?} decides no mutability"
            ))
        })
    }

    /// The mutability `origin` decides: an origin binder's `mut=`, an
    /// implicit origin's, a projection's base's, the `and` of a union's
    /// members' ([`Mutability::and`](mojito_types::origin::Mutability::and)),
    /// a static or untracked origin's own, and that of the place an enclosing body declares.
    fn origin_mutability(
        &self,
        origin: &mojito_types::origin::Origin,
    ) -> Option<mojito_types::origin::Mutability> {
        use mojito_types::origin::Origin;
        match origin {
            Origin::Param(id) => ParamDecl::origin_mutability(self.contracts.decls, *id)
                .or_else(|| self.checker.bound_origin_mutability(origin)),
            Origin::Implicit { index, .. } => self.contracts.implicit.mutability(*index),
            Origin::Unbound => Some(mojito_types::origin::Mutability::unsolved()),
            Origin::Projected(base, _) => self.origin_mutability(base),
            Origin::Union(members) => {
                let mut members = members.iter().map(|member| self.origin_mutability(member));
                let first = members.next()??;
                members.try_fold(first, |union, member| union.and(&member?))
            }
            other => self.checker.bound_origin_mutability(other),
        }
    }
}
