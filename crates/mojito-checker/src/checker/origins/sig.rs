//! Origin syntax: interior/subtree origin spellings, the operands of a
//! `ref [...]` clause, and the origin slots of a view result. A clause's own
//! lowering is `clause.rs`'s.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::lit::origin::{OriginParamId, PayloadSeg, PayloadTag, root_and_path, union};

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

/// The `std.origin` declarations a reader of origin syntax takes origins
/// through; the checker implements it.
pub(in crate::checker) trait OriginDecls {
    /// The origin a use of a declared origin value names, and whether it is
    /// mutable ([`Checker::named_origin_value`]); `None` for an expression
    /// naming no origin value.
    fn value(&self, expr: &Expr) -> Option<(OriginKey, bool)>;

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
    pub(in crate::checker) path: Vec<PayloadSeg>,
    /// Whether the value's `mut` is the operand's own.
    pub(in crate::checker) follows_operand: bool,
}

/// Whether the `ref[...]` clause operand `expr` is the reference's address
/// space rather than one of its origins. Upstream classifies a
/// specifier's operands by type: an `AddressSpace` value — spelled through
/// the type (`AddressSpace.generic`, `AddressSpace(1)`, `.generic`), or a
/// binder `params` declares of type `AddressSpace` (`a`, `Self.a`) — is the
/// address space, in any position; every other operand is an origin.
fn is_address_space_operand(ctx: &Context, expr: &Expr, params: &DeclaredParams<'_>) -> bool {
    mojito_ast::ast::is_address_space_operand(expr, |name| {
        params.params().iter().any(|param| {
            param.is_value()
                && param.pog.name == name
                && AstType(param.value_type(ctx)).is_address_space(ctx)
        })
    })
}

/// The origin operands of the `ref[...]` clause `spec`, its address-space
/// operand ([`is_address_space_operand`]) dropped: `None` for a clause
/// naming no origin, whose origin infers as a bare `ref`'s does
/// (`ref[AddressSpace.generic] x`).
pub(in crate::checker) fn clause_origins<'s>(
    ctx: &Context,
    spec: Option<&'s [Expr]>,
    params: &TableParams,
) -> Option<std::borrow::Cow<'s, [Expr]>> {
    let spec = spec?;
    let params = params.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    let origins = if spec
        .iter()
        .any(|operand| is_address_space_operand(ctx, operand, &params))
    {
        std::borrow::Cow::Owned(
            spec.iter()
                .filter(|operand| !is_address_space_operand(ctx, operand, &params))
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
    ctx: &Context,
    spec: &'s [Expr],
    list: &TableParams,
    values: &dyn OriginDecls,
) -> Result<
    (
        std::borrow::Cow<'s, [Expr]>,
        mojito_types::types::AddressSpaceSlot,
    ),
    TypeError,
> {
    let params = list.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    let mut spaces = spec
        .iter()
        .filter(|operand| is_address_space_operand(ctx, operand, &params));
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
    let origins = clause_origins(ctx, Some(spec), list).unwrap_or_default();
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
                        let PayloadSeg::Interior(PayloadTag::Known(tag)) = segment else {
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

impl Checker<'_> {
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
        clauses: &SignatureClauses<'_>,
        self_convention: Option<ArgConvention>,
    ) -> Vec<ViewReturnOrigin> {
        // The capability the callee itself holds over an argument's place.
        let held = |convention| match convention {
            Some(ArgConvention::Mut) => OriginMutSlot::Known(true),
            Some(ArgConvention::Ref) => OriginMutSlot::unsolved(self.ctx),
            _ => OriginMutSlot::Known(false),
        };
        let conventions: Vec<_> = std::iter::once(self_convention)
            .chain(
                (clauses.params.iter())
                    .filter(|param| is_regular_argument(param))
                    .map(|param| param.convention),
            )
            .collect();
        let place_mutability = |origin| match root_and_path(self.ctx, origin).0.get(self.ctx) {
            OriginPayload::Implicit { index, .. } => {
                conventions.get(*index as usize).map(|own| held(*own))
            }
            _ => None,
        };
        // A binder the result names stands for the `ref` arguments whose
        // clause names it alone, as a call binds it.
        let mut bound = HashMap::<OriginParamId, Vec<OriginKey>>::new();
        let clause_of = |param: &FnParam| (param.convention, param.origin.clone());
        for (index, (convention, clause)) in (0..).zip(
            std::iter::once((self_convention, clauses.receiver.cloned())).chain(
                (clauses.params.iter())
                    .filter(|param| is_regular_argument(param))
                    .map(clause_of),
            ),
        ) {
            if convention == Some(ArgConvention::Ref)
                && let Some(operands) =
                    clause_origins(self.ctx, clause.as_deref(), clauses.declared)
                && let [operand] = &*operands
                && let Some(id) = origin_binder_name(operand)
                    .and_then(|name| origin_named(self.ctx, clauses.declared, name))
            {
                (bound.entry(id).or_default()).push(super::implicit_origin(self.ctx, index));
            }
        }
        let scope = ClauseScope::of_view_result(self.ctx, clauses, &held, self_convention);
        // A slot's argument as a contract. A struct's own origin binder
        // (`Self.origin`) names no place of the callee, so it is no view
        // slot.
        let contract = |expression: &Expr| -> Option<mojito_types::origin::RefSig> {
            if matches!(&expression.kind, ExprKind::Identifier(name) if name == "_" || name == "...")
                || expression.self_member().is_some()
            {
                return None;
            }
            let reference = self
                .lower_ref_clause(
                    std::slice::from_ref(expression),
                    AstType::none(self.ctx),
                    &scope,
                )
                .ok()?;
            let origin = reference.origin.origin;
            let origin = super::substitute_origin_params(self.ctx, origin, &|id| {
                (bound.get(&id)).map(|origins| union(self.ctx, origins.iter().copied()))
            });
            let mutability = (reference.origin.mutability(self.ctx))
                .filter(|mutability| !mutability.is_unsolved(self.ctx))
                .or_else(|| place_mutability(origin))
                .unwrap_or_else(|| OriginMutSlot::unsolved(self.ctx));
            let reference = RefType {
                origin: TypedOrigin::new(self.ctx, origin, mutability),
                ..reference
            };
            let record = self.seam.reference_record(&reference).ok()?;
            Some(mojito_types::origin::RefSig {
                origin: view_slot_origin(&record.origin),
                mutability: record.mutability,
                address_space: record.address_space,
            })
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
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let explicit: Vec<(usize, &DeclaredParam<'_>)> = explicit_params(&params).collect();
        let mut positional = explicit.iter();
        for argument in arguments.iter() {
            let ((position, param), expression) = match argument {
                mojito_ast::ast::ParamArg::Named { name, value } => {
                    let Some(param) = (explicit.iter()).find(|(_, param)| param.pog.name == *name)
                    else {
                        continue;
                    };
                    match value.as_ref() {
                        mojito_ast::ast::ParamArg::Value(expression) => (*param, expression),
                        mojito_ast::ast::ParamArg::Named { .. } => continue,
                    }
                }
                mojito_ast::ast::ParamArg::Value(expression) => {
                    let Some(param) = positional.next() else {
                        break;
                    };
                    (*param, expression)
                }
            };
            match origin_number(param) {
                Some(slot) if !param.is_origin_set(self.ctx) => {
                    if let Some(sig) = contract(expression) {
                        slots.push(ViewReturnOrigin {
                            slot: ViewReturnSlot::Struct(ResultOriginSlot {
                                path: path.clone(),
                                slot,
                            }),
                            sig,
                        });
                    }
                }
                None if !param.is_value() => {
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

/// The number of the `Origin` parameter `name` of `params`, which is no
/// `OriginSet` one.
pub(in crate::checker) fn origin_named(
    ctx: &Context,
    params: &TableParams,
    name: &str,
) -> Option<OriginParamId> {
    let params = params.generator(ctx);
    (DeclaredParams::new(ctx, &params).params().iter())
        .find(|param| param.is_origin() && param.pog.name == name && !param.is_origin_set(ctx))
        .and_then(origin_number)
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

/// The origin `origin` of a view result's slot by argument slot, its
/// receiver's the implicit origin 0 and its `i`-th regular argument's `i + 1`
/// ([`ClauseScope::of_view_result`]): a view result still names its arguments
/// by position ([`ViewReturnOrigin`], R3766).
fn view_slot_origin(origin: &mojito_types::origin::Origin) -> mojito_types::origin::SigOrigin {
    use mojito_types::origin::{Origin, SigOrigin};
    match origin {
        Origin::Implicit { depth: 0, index: 0 } => SigOrigin::Self_,
        Origin::Implicit { depth: 0, index } => SigOrigin::Param(*index as usize - 1),
        Origin::Static => SigOrigin::Static,
        Origin::Untracked { mutable } => SigOrigin::Untracked { mutable: *mutable },
        Origin::UnsafeAny { mutable } => SigOrigin::UnsafeAny { mutable: *mutable },
        Origin::Projected(base, path) => {
            SigOrigin::Projected(Box::new(view_slot_origin(base)), path.clone())
        }
        Origin::Union(members) => SigOrigin::union(members.iter().map(view_slot_origin)),
        other => SigOrigin::Bound(other.clone()),
    }
}
