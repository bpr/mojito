//! Iterator-protocol selection for `for`/comprehension iterables, including
//! loop-site resolution of parametric yielded references. Extracted from
//! `checker.rs`; see `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::lit::origin::{root_and_path, union};
use mojito_dialect::lit::types::RefType;
use mojito_symbol::symbol::TRAIT_DISPATCH;

/// The implicit `__iter__` calls a protocol selection found raising: each
/// operation's description and its error type.
pub(super) type IteratorRaises = Vec<(String, Ty)>;

/// One iterator-protocol method instantiated at the loop
/// ([`Checker::instantiate_iteration_method`]): its result, the reference
/// it returns by its `ref` result convention, the error it raises, and the
/// call's solved arguments over its whole declared list (empty when it
/// declares none).
pub(super) struct IterationMethod {
    pub(super) result: Ty,
    pub(super) reference: Option<mojito_types::origin::RefTy>,
    pub(super) error: Option<Ty>,
    pub(super) instantiated_args: Vec<TyArg>,
}

impl Checker<'_> {
    /// Select source ownership independently from the loop target convention.
    /// A top-level transfer is the source-language request for consuming
    /// `__iter__(var self)`; every other expression uses borrowed iteration.
    pub(super) const fn iteration_mode(iter: &Expr) -> mojito_checked::checked::IterationMode {
        if matches!(iter.kind, ExprKind::Transfer(_)) {
            mojito_checked::checked::IterationMode::Owned
        } else {
            mojito_checked::checked::IterationMode::Borrowed
        }
    }

    /// The complete protocol of one loop site, shared by `for` statements,
    /// comprehensions, and a template's instance: the iterable type's
    /// `__iter__`/`__next__` selection, its `__iter__` called on the
    /// iterable expression `iter` as an ordinary method call is, resolved
    /// against the place the loop borrows (`None` for a temporary) and that
    /// binding's mutability, with the target's binding plan attached. The `__iter__` raises the
    /// selection found are returned rather than demanded, since only a loop
    /// site checks them against its raising context.
    pub(super) fn loop_site_protocol(
        &self,
        iter: &Expr,
        iter_ty: &Ty,
        mode: mojito_checked::checked::IterationMode,
        binding: mojito_ast::ast::BindingMode,
        source: Option<&mojito_types::origin::Origin>,
        source_mutable: bool,
    ) -> Result<(mojito_checked::checked::IterationProtocol, IteratorRaises), TypeError> {
        let mut raises = Vec::new();
        // A transfer of a struct declaring no `__iter__(var self)` is
        // iterated through its borrowed `__iter__`, which the pin's call
        // binds to the transferred value (`for var v in xs^` over a
        // `VariadicList` copies each element).
        let mode = if mode == mojito_checked::checked::IterationMode::Owned
            && iter_ty.kind().as_non_pointer_struct().is_some()
            && !self.declares_consuming_iter(iter_ty)
        {
            mojito_checked::checked::IterationMode::Borrowed
        } else {
            mode
        };
        // A temporary source of a struct declaring `__iter__(var self)` is
        // consumed through it where its owned protocol applies, as the pin's
        // `__iter__` call on an rvalue selects the consuming overload
        // (`for ref x in make()` writes the owned elements); else it is
        // borrowed.
        let owned = source.is_none()
            && mode == mojito_checked::checked::IterationMode::Borrowed
            && !crate::checker::places::is_place_expr(iter)
            && self.declares_consuming_iter(iter_ty)
            && self
                .probe(|| {
                    self.iteration_protocol(
                        iter_ty,
                        Some(iter),
                        mojito_checked::checked::IterationMode::Owned,
                        &mut Vec::new(),
                    )
                })
                .is_ok();
        let mode = if owned {
            mojito_checked::checked::IterationMode::Owned
        } else {
            mode
        };
        let (mut yielded_ty, mut protocol) =
            match self.iteration_protocol(iter_ty, Some(iter), mode, &mut raises) {
                // A temporary takes `__iter__(var self)` where no borrowed
                // `__iter__` applies (`for x in map([1, 2], f)`), as the pin's
                // ordinary `__iter__` call on an rvalue resolves it.
                Err(error)
                    if source.is_none()
                        && mode == mojito_checked::checked::IterationMode::Borrowed =>
                {
                    raises.clear();
                    self.iteration_protocol(
                        iter_ty,
                        Some(iter),
                        mojito_checked::checked::IterationMode::Owned,
                        &mut raises,
                    )
                    .map_err(|_| error)?
                }
                selected => selected?,
            };
        let mode = protocol.mode;
        self.attach_borrowed_iteration_origin(source, iter_ty, mode, &mut protocol);
        self.resolve_iterator_origin(source, &mut protocol)?;
        protocol.iterator_ty = self.settle_member_mutabilities(protocol.iterator_ty);
        if let Some(resolved) =
            self.resolve_borrowed_iteration_reference(source_mutable, iter_ty, &mut protocol)?
        {
            yielded_ty = resolved;
        }
        if binding == mojito_ast::ast::BindingMode::Ref
            && Self::is_abstract_iteration_dispatch(&protocol)
        {
            return Err(TypeError::Unsupported(
                "`for ref` over a generic Iterable bound requires a reference-yielding iterator; the abstract Iterator.__next__ yields Element values — bind by value, or iterate the concrete collection"
                    .to_string(),
            ));
        }
        let reference = protocol.next.reference_result.as_ref();
        protocol.binding = Some(Box::new(self.iteration_binding_plan(
            binding,
            &yielded_ty,
            reference,
        )?));
        Ok((protocol, raises))
    }

    /// The source a loop site's protocol resolves against: the place `iter`
    /// names, if any, and whether that binding is mutable (a temporary is
    /// loop-owned, and so mutable). A reference that a call returns or a
    /// conditional selects is borrowed through its handle, at every origin
    /// it names.
    pub(super) fn iteration_source(
        &self,
        iter: &Expr,
    ) -> (Option<mojito_types::origin::Origin>, bool) {
        use mojito_types::origin::{Mutability, Origin};

        let owned_mutably = |origin: &Origin| {
            origin
                .places()
                .all(|place| self.owner_is_mutable(place.root))
        };
        if matches!(
            iter.kind,
            ExprKind::Call { .. }
                | ExprKind::MethodCall { .. }
                | ExprKind::Invoke { .. }
                | ExprKind::Index { .. }
                | ExprKind::MultiIndex { .. }
                | ExprKind::IfExpr { .. }
        ) && let Some(reference) =
            self.fact(&iter.source_span(), |facts| facts.reference_result.as_ref())
        {
            let mutable = match reference.mutability {
                Mutability::Mutable => true,
                Mutability::Immutable => false,
                Mutability::Param(_) | Mutability::Expr(_) => owned_mutably(&reference.origin),
            };
            self.record_at(iter.source_span()).reference_value_use = Some(mutable);
            return (Some(reference.origin), mutable);
        }
        let source = self.held_place_origin(iter).ok();
        let mutable = source.as_ref().is_none_or(owned_mutably);
        (source, mutable)
    }

    /// Combine a target convention with the exact checked `__next__` result:
    /// `yielded_ty`, and the `reference` it returns by its `ref` result
    /// convention, if any. This is the single matrix shared by statements
    /// and comprehensions.
    pub(super) fn iteration_binding_plan(
        &self,
        mode: mojito_ast::ast::BindingMode,
        yielded_ty: &Ty,
        reference: Option<&mojito_types::origin::RefTy>,
    ) -> Result<mojito_checked::checked::CheckedIterationBinding, TypeError> {
        use mojito_ast::ast::BindingMode;
        use mojito_checked::checked::{CheckedIterationBinding, IterationBindingAction};
        use mojito_types::origin::Mutability;

        if let Some(reference) = reference {
            return match mode {
                BindingMode::Immutable => {
                    let mut binding = reference.clone();
                    binding.mutability = Mutability::Immutable;
                    Ok(CheckedIterationBinding {
                        mode,
                        action: IterationBindingAction::BorrowReference,
                        yielded_ty: self.type_handle(yielded_ty)?,
                        binding_ty: self.type_handle(&Ty::lit_ref(binding))?,
                        mutable: false,
                    })
                }
                BindingMode::Var => {
                    if !self.is_implicitly_copyable(self.asked(&reference.referent)) {
                        return Err(TypeError::TraitNotSatisfied {
                            param: "loop item".to_string(),
                            ty: reference.referent.to_string(),
                            trait_name: "ImplicitlyCopyable".to_string(),
                            reason: self.trait_failure_reason(
                                self.asked(&reference.referent),
                                "ImplicitlyCopyable",
                            ),
                        });
                    }
                    Ok(CheckedIterationBinding {
                        mode,
                        action: IterationBindingAction::CopyReference,
                        yielded_ty: self.type_handle(yielded_ty)?,
                        binding_ty: self.type_handle(&reference.referent)?,
                        mutable: true,
                    })
                }
                BindingMode::Ref => Ok(CheckedIterationBinding {
                    mode,
                    action: IterationBindingAction::BorrowReference,
                    yielded_ty: self.type_handle(yielded_ty)?,
                    binding_ty: self.type_handle(yielded_ty)?,
                    mutable: reference.mutability == Mutability::Mutable,
                }),
            };
        }

        if !self.is_movable(self.asked(yielded_ty)) {
            return Err(TypeError::TraitNotSatisfied {
                param: "loop item".to_string(),
                ty: yielded_ty.to_string(),
                trait_name: "Movable".to_string(),
                reason: self.trait_failure_reason(self.asked(yielded_ty), "Movable"),
            });
        }
        if mode == BindingMode::Var {
            return Ok(CheckedIterationBinding {
                mode,
                action: IterationBindingAction::MoveValue,
                yielded_ty: self.type_handle(yielded_ty)?,
                binding_ty: self.type_handle(yielded_ty)?,
                mutable: true,
            });
        }

        // An immutable/`ref` target over an rvalue result holds the freshly
        // yielded value in the loop variable's own per-iteration storage,
        // which destroys it at the end of each iteration unless moved out,
        // so it must be droppable. An immutable target is upstream's bind
        // pattern: its name cannot be assigned, but a `^` moves the value
        // out; a `ref` target designates no origin to move from. Because
        // `__next__` already produced an owned value with no external
        // referent, the binding stores that value directly instead of an
        // alias — a synthetic reference into per-iteration storage would
        // dangle on early control-flow exits.
        // A `Copyable` element is droppable even without an explicit
        // `Deinitable` bound (its copies must be destroyed), so it also
        // qualifies; only a linear element with no implicit destructor is
        // rejected.
        if !self.is_deinitable(self.asked(yielded_ty)) && !self.is_copyable(self.asked(yielded_ty))
        {
            return Err(TypeError::TraitNotSatisfied {
                param: "loop item".to_string(),
                ty: yielded_ty.to_string(),
                trait_name: "Deinitable".to_string(),
                reason: self.trait_failure_reason(self.asked(yielded_ty), "Deinitable"),
            });
        }
        Ok(CheckedIterationBinding {
            mode,
            action: IterationBindingAction::BorrowValue,
            yielded_ty: self.type_handle(yielded_ty)?,
            binding_ty: self.type_handle(yielded_ty)?,
            mutable: mode == BindingMode::Ref,
        })
    }

    /// Attach the borrowed-source origin fact shared by `for` statements and
    /// comprehensions: the place the instantiated `__next__` reference names
    /// within the source, as upstream's loop loans the origin its yielded
    /// reference carries; else (an abstract element origin, or a by-value
    /// iterator) the source place at the granularity the selected iterator's
    /// declared yielded origin proves (its `_get_owned_interior`
    /// projection, or the whole place without one), for any registered
    /// conformer with a `prepare` `__iter__` (borrowed rather
    /// than copied; the loan keeps the source live while rejecting mutation
    /// during iteration). A temporary source has no place (`origin_place`
    /// errs) and keeps the owned value copy.
    pub(super) fn attach_borrowed_iteration_origin(
        &self,
        source: Option<&mojito_types::origin::Origin>,
        iter_ty: &Ty,
        source_mode: mojito_checked::checked::IterationMode,
        protocol: &mut mojito_checked::checked::IterationProtocol,
    ) {
        use mojito_types::origin::Origin;

        if source_mode != mojito_checked::checked::IterationMode::Borrowed {
            return;
        }
        if protocol.borrowed_origin.is_none()
            && self.declares_or_binds_methods(self.asked(iter_ty))
            && let Some(source) = source
        {
            let yielded = protocol
                .next
                .reference_result
                .as_ref()
                .map(|reference| &reference.origin);
            let attach = |source: &Origin| {
                let within = |place: &&mojito_types::origin::OriginPlace| {
                    source.places().any(|source| {
                        place.root == source.root && place.path.starts_with(&source.path)
                    })
                };
                yielded
                    .and_then(|origin| origin.places().find(within))
                    .map_or_else(
                        || source.clone().reprojected(&protocol.yield_interior),
                        |place| Origin::Place(place.clone()),
                    )
            };
            protocol.borrowed_origin = Some(match source.uncast() {
                Origin::Union(members) => Origin::union(members.iter().map(attach)),
                single => attach(single),
            });
        }
    }

    /// Whether a protocol advances through the `Iterator.__next__`
    /// requirement of a generic `Iterable`/`IterableOwned` bound. The abstract
    /// `Iterator.__next__` yields `Element` values (a concrete reference
    /// result is adapted to a lifecycle copy), so a reference-binding loop
    /// target has no handle to retain.
    pub(super) fn is_abstract_iteration_dispatch(
        protocol: &mojito_checked::checked::IterationProtocol,
    ) -> bool {
        mojito_symbol::symbol::is_trait_dispatch_symbol(&protocol.next.target)
    }

    /// Resolve a borrowed protocol's parametric yielded-reference facts at the
    /// loop site. A conformer's `__iter__(ref self)` iterator binds
    /// `origin_of(source)` when `__iter__` is instantiated
    /// ([`Self::struct_iteration_protocol`]); this resolves only what that
    /// leaves symbolic: a `Mutability::Param` yielded reference (a generic
    /// body's, or a temporary source's) takes the source's mutability (an
    /// owned temporary is loop-owned and therefore mutable), and an abstract
    /// origin takes the attached borrowed origin. An origin the iterable's own
    /// type names (`o` of `xs: Span[T, o]`) is the enclosing declaration's
    /// binder, and stays. Fixed `mut=True`/`mut=False` declarations are never
    /// touched. Returns the resolved yielded type when anything changed.
    pub(super) fn resolve_borrowed_iteration_reference(
        &self,
        source_mutable: bool,
        iter_ty: &Ty,
        protocol: &mut mojito_checked::checked::IterationProtocol,
    ) -> Result<Option<Ty>, TypeError> {
        use mojito_types::origin::{Mutability, Origin};

        if protocol.mode != mojito_checked::checked::IterationMode::Borrowed {
            return Ok(None);
        }
        let next = &mut protocol.next;
        let Some(reference) = next.reference_result.as_mut() else {
            return Ok(None);
        };
        let mut resolved = reference.mutability.known().is_none();
        if resolved {
            reference.mutability = if source_mutable {
                Mutability::Mutable
            } else {
                Mutability::Immutable
            };
        }
        if matches!(reference.origin, Origin::Param(_) | Origin::SelfParam)
            && !mojito_types::types::named_origins(iter_ty)
                .iter()
                .any(|origin| origin.uncast().projection_base() == &reference.origin)
            && let Some(borrowed) = protocol.borrowed_origin.clone()
        {
            reference.origin = borrowed;
            resolved = true;
        }
        if !resolved {
            return Ok(None);
        }
        let yielded = Ty::lit_ref(reference.clone());
        next.result_ty = self.type_handle(&yielded)?;
        Ok(Some(yielded))
    }

    /// Materialize a `StringLiteral` iterable as its nominal `String`
    /// temporary ([`Self::materialize_at`]), the conversion carrying the
    /// literal's text as its constructor's argument: current Mojo's literal
    /// iteration yields grapheme-cluster `StringSpan` views, so the literal
    /// takes the same owned-temporary path as any other unplaced String
    /// source. Seams without the linked stdlib struct keep the literal (and
    /// reject downstream).
    pub(super) fn convert_literal_iterable(&self, iter: &Expr, iter_ty: AstType) -> AstType {
        if !iter_ty.is_string_literal(self.ctx) {
            return iter_ty;
        }
        self.materialize_at(iter_ty, iter.source_span())
            .unwrap_or(iter_ty)
    }

    /// Resolve a loop's complete iterator protocol. In particular, owned
    /// iteration selects `__iter__(var self)` and never silently falls back to
    /// a borrowed `__iter__`. The selected symbols cross the checked boundary
    /// so later phases do not repeat overload selection. `receiver` is the
    /// iterable expression the loop calls `__iter__` on, when there is one.
    pub(super) fn iteration_protocol(
        &self,
        ty: &Ty,
        receiver: Option<&Expr>,
        mode: mojito_checked::checked::IterationMode,
        raises: &mut IteratorRaises,
    ) -> Result<(Ty, mojito_checked::checked::IterationProtocol), TypeError> {
        use mojito_checked::checked::{IterationMode, IterationProtocol};
        // Focused checker users may deliberately omit the implicit prelude,
        // where a collection is an abstract struct declaring no `__iter__`:
        // iterating one needs the linked library's declaration.
        if let Some((name, _)) = ty.kind().as_non_pointer_struct()
            && self.is_abstract_struct(name)
        {
            return Err(TypeError::Unsupported(format!(
                "iterating '{ty}' requires the linked standard library's '__iter__'"
            )));
        }
        match ty.kind() {
            struct_ty if let Some(_) = struct_ty.as_non_pointer_struct() => {
                self.struct_iteration_protocol(ty, receiver, mode, raises)
            }
            _ if self.asked(ty).is_type_parameter(self.ctx) => {
                let bounds = &self.refined_bound(self.asked(ty)).unwrap_or_default();
                let owned = mode == IterationMode::Owned;
                let required = if owned {
                    LangItem::IterableOwned
                } else {
                    LangItem::Iterable
                };
                if !bounds
                    .iter()
                    .any(|bound| self.is_or_refines(bound, required))
                    && self.lookup_trait_assoc_type(bounds, "Element").is_none()
                {
                    return Err(TypeError::TypeMismatch {
                        expected: format!("a type conforming to {}", required.name()),
                        found: ty.to_string(),
                        context: "for-loop iterable".to_string(),
                    });
                }
                if owned
                    && !bounds
                        .iter()
                        .any(|bound| self.is_or_refines(bound, LangItem::IterableOwned))
                {
                    return Err(TypeError::TraitNotSatisfied {
                        param: "T".to_string(),
                        ty: ty.to_string(),
                        trait_name: LangItem::IterableOwned.name().to_string(),
                        reason: Some(
                            "owned iteration requires an ownership-consuming iterator".to_string(),
                        ),
                    });
                }
                let element = ParamTypeBody::Assoc {
                    base: self.asked(ty).0,
                    name: "Element".to_string(),
                    args: Vec::new(),
                };
                let element = self.held_type(ParamType::get(self.ctx, element))?;
                let exhaustion = self.generic_iterator_exhaustion(bounds)?;
                let (iter, iter_bound) = self.generic_iter_requirement(ty, bounds, mode)?;
                let (iterator_ty, iter_arguments) = self.generic_iterator_ty(ty, &iter, receiver);
                let (next, next_bound) = self.generic_next_requirement(&iterator_ty)?;
                Ok((
                    element.clone(),
                    IterationProtocol {
                        mode,
                        binding: None,
                        borrowed_origin: None,
                        yield_interior: Vec::new(),
                        source_retained: true,
                        prepare: method_lowered_name(TRAIT_DISPATCH, "__iter__", &iter, None),
                        prepare_raises: None,
                        prepare_receiver: (!owned && self.memory_only(self.asked(ty)))
                            .then_some(mojito_types::origin::Mutability::Immutable),
                        prepare_refined_bound: self.recorded_selecting_bound(ty, iter_bound),
                        prepare_param_decls: declared_call_list(&iter, &iter_arguments),
                        prepare_instantiated_args: self.argument_handles(&iter_arguments)?,
                        next: Box::new(mojito_checked::checked::CheckedIteratorCall {
                            target: SymbolRef::new(method_lowered_name(
                                TRAIT_DISPATCH,
                                "__next__",
                                &next,
                                None,
                            )),
                            result_ty: self.type_handle(&element)?,
                            reference_result: None,
                            raises: Some(self.type_handle(&exhaustion)?),
                            result_adapter: Some(
                                mojito_dialect::value::CheckedResultAdapter::CopyIteratorReference,
                            ),
                            refined_bound: self.recorded_selecting_bound(&iterator_ty, next_bound),
                            param_decls: Vec::new(),
                            instantiated_args: Vec::new(),
                        }),
                        iterator_ty: self.type_handle(&iterator_ty)?,
                        exhaustion: self.type_handle(&exhaustion)?,
                    },
                ))
            }
            other => Err(TypeError::TypeMismatch {
                expected: if mode == IterationMode::Owned {
                    "a nominal collection or a type with __iter__(var self)"
                } else {
                    "a nominal collection or a type with borrowed __iter__"
                }
                .to_string(),
                found: other.to_string(),
                context: "for-loop iterable".to_string(),
            }),
        }
    }

    pub(super) fn struct_iteration_protocol(
        &self,
        c_ty: &Ty,
        receiver: Option<&Expr>,
        mode: mojito_checked::checked::IterationMode,
        raises: &mut IteratorRaises,
    ) -> Result<(Ty, mojito_checked::checked::IterationProtocol), TypeError> {
        use mojito_checked::checked::IterationMode;
        let no_method = |ty: &Ty, m: &str| TypeError::NoSuchMethod {
            object_type: ty.to_string(),
            method: m.to_string(),
        };
        let Some((cname, ctargs)) = c_ty.kind().as_non_pointer_struct() else {
            return Err(no_method(c_ty, "__iter__"));
        };
        let cinfo = self.structs.get(cname).ok_or_else(|| {
            TypeError::InvariantViolation(format!("struct '{cname}' was not registered"))
        })?;
        let candidates = cinfo
            .methods
            .get("__iter__")
            .ok_or_else(|| no_method(c_ty, "__iter__"))?;
        let convention_matched = candidates
            .iter()
            .filter(|sig| match mode {
                IterationMode::Owned => {
                    sig.self_convention == Some(mojito_ast::ast::ArgConvention::Var)
                }
                IterationMode::Borrowed => matches!(
                    sig.self_convention,
                    None | Some(
                        mojito_ast::ast::ArgConvention::Imm | mojito_ast::ast::ArgConvention::Ref
                    )
                ),
            })
            .collect::<Vec<_>>();
        let matching = convention_matched
            .iter()
            .filter_map(|sig| {
                self.instantiate_iteration_method(
                    cname,
                    (cinfo, ctargs),
                    sig,
                    receiver.map(|receiver| (c_ty, receiver)),
                )
                .map(|method| (*sig, method))
            })
            .collect::<Vec<_>>();
        let [
            (
                iter_sig,
                IterationMethod {
                    result: it_ty,
                    error: iter_error,
                    instantiated_args: iter_arguments,
                    ..
                },
            ),
        ] = matching.as_slice()
        else {
            if matching.len() > 1 {
                return Err(TypeError::BadCall {
                    func: format!("{cname}.__iter__"),
                    reason: "ambiguous iterator receiver convention".to_string(),
                });
            }
            // A declared owned `__iter__` whose `where` clause fails for this
            // specialization is the element-bound rejection: current Mojo
            // gates owned iteration on `Movable & Deinitable` elements.
            if mode == IterationMode::Owned && !convention_matched.is_empty() {
                return Err(TypeError::Unsupported(format!(
                    "owned iteration over '{c_ty}' is unavailable for this specialization: \
                     current Mojo requires 'Movable & Deinitable' elements, and the declared \
                     '__iter__(var self)' where clause is not satisfied"
                )));
            }
            return Err(TypeError::TypeMismatch {
                expected: match mode {
                    IterationMode::Owned => "an '__iter__(var self)' method",
                    IterationMode::Borrowed => "a borrowed '__iter__' method",
                }
                .to_string(),
                found: format!("{c_ty}.__iter__"),
                context: "for-loop iterator selection".to_string(),
            });
        };
        if let Some(error) = iter_error {
            raises.push((
                format!("implicit call to raising method '{cname}.__iter__'"),
                error.clone(),
            ));
        }
        // `__iter__`'s result binds the receiver's `origin_of(self)` before
        // `__next__` is instantiated on it, as an explicit `xs.__iter__()`
        // call's result does.
        let it_ty = receiver.map_or_else(
            || it_ty.clone(),
            |receiver| self.rebase_self_struct_result(it_ty.clone(), receiver),
        );
        let prepare_symbol = if candidates.len() > 1 {
            self.method_symbol(cname, "__iter__", iter_sig)
        } else {
            format!("{cname}.__iter__")
        };
        // The loop calls `__iter__` once, as upstream's `emitForStmt` does, so
        // its result must itself be a struct with `__next__`; current Mojo
        // terminates iteration only when that method raises the typed
        // `StopIteration`.
        let bad_iter = || TypeError::TypeMismatch {
            expected: "List or an iterator struct with __next__".to_string(),
            found: it_ty.to_string(),
            context: "__iter__ return type".to_string(),
        };
        let Some((iname, itargs)) = it_ty.kind().as_non_pointer_struct() else {
            return Err(bad_iter());
        };
        let iinfo = self.structs.get(iname).ok_or_else(bad_iter)?;
        // `__next__(mut self)` advances, so it must mutate `self`.
        let next_candidates = iinfo.methods.get("__next__").ok_or_else(bad_iter)?;
        let applicable_next = next_candidates
            .iter()
            .filter_map(|sig| {
                self.instantiate_iteration_method(iname, (iinfo, itargs), sig, None)
                    .map(|method| (sig, method))
            })
            .collect::<Vec<_>>();
        let [
            (
                next_sig,
                IterationMethod {
                    result: element,
                    reference: reference_result,
                    error: next_error,
                    instantiated_args: next_arguments,
                },
            ),
        ] = applicable_next.as_slice()
        else {
            return Err(no_method(&it_ty, "__next__"));
        };
        if !matches!(
            next_sig.self_convention,
            Some(mojito_ast::ast::ArgConvention::Mut)
        ) {
            return Err(TypeError::TypeMismatch {
                expected: "a 'mut self' __next__".to_string(),
                found: "read-only self".to_string(),
                context: "iterator '__next__'".to_string(),
            });
        }
        // Current Mojo removed the bounded `__has_next__` protocol, so a
        // nonraising `__next__` leaves the loop no way to stop.
        if !next_sig.raises {
            return Err(TypeError::IteratorProtocol(format!(
                "'{}' does not implement the '__has_next__' method",
                mojito_types::types::unqualified_type_name(&it_ty)
            )));
        }
        let next_symbol = if iinfo
            .methods
            .get("__next__")
            .is_some_and(|methods| methods.len() > 1)
        {
            self.method_symbol(iname, "__next__", next_sig)
        } else {
            format!("{iname}.__next__")
        };
        let checked_next = mojito_checked::checked::CheckedIteratorCall {
            target: SymbolRef::new(next_symbol),
            result_ty: self.type_handle(element)?,
            reference_result: reference_result.clone(),
            raises: self.optional_handle(next_error.as_ref())?,
            result_adapter: None,
            refined_bound: None,
            param_decls: declared_call_list(next_sig, next_arguments),
            instantiated_args: self.argument_handles(next_arguments)?,
        };
        // The declared interior projection of the yielded reference. It is
        // retained only while the instantiated origin is still the abstract
        // origin parameter, under any mutability cast (the loop site resolves
        // that to the source place and appends this granularity); a
        // projection applied onto a concrete origin already carries its
        // segments.
        let yield_interior = match (next_sig.ref_result(), reference_result) {
            (Some(declared), Some(reference))
                if matches!(
                    reference.origin.uncast(),
                    mojito_types::origin::Origin::Param(_)
                        | mojito_types::origin::Origin::SelfParam
                ) =>
            {
                match &declared.origin {
                    mojito_types::origin::Origin::Projected(_, path) => path.clone(),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        let exhaustion = next_error.clone().unwrap_or_else(Ty::error);
        self.require_owned_iteration_element(mode, element)?;
        Ok((
            element.clone(),
            mojito_checked::checked::IterationProtocol {
                mode,
                binding: None,
                borrowed_origin: None,
                yield_interior,
                source_retained: reference_result.is_some()
                    || struct_may_refer_elsewhere(self.ctx, iinfo),
                prepare: prepare_symbol,
                prepare_raises: self.optional_handle(iter_error.as_ref())?,
                prepare_receiver: match iter_sig.self_convention {
                    Some(
                        mojito_ast::ast::ArgConvention::Mut | mojito_ast::ast::ArgConvention::Ref,
                    ) => Some(mojito_types::origin::Mutability::Mutable),
                    None | Some(mojito_ast::ast::ArgConvention::Imm)
                        if self.memory_only(self.asked(c_ty)) =>
                    {
                        Some(mojito_types::origin::Mutability::Immutable)
                    }
                    _ => None,
                },
                prepare_refined_bound: None,
                prepare_param_decls: declared_call_list(iter_sig, iter_arguments),
                prepare_instantiated_args: self.argument_handles(iter_arguments)?,
                iterator_ty: self.type_handle(&it_ty)?,
                next: Box::new(checked_next),
                exhaustion: self.type_handle(&exhaustion)?,
            },
        ))
    }

    /// The parenthesized `@explicit_destroy` obligation of an element type,
    /// appended to residual-abandonment diagnostics so the rejection names
    /// what each abandoned element still requires; empty when undeclared.
    pub(super) fn residual_obligation_suffix(&self, ty: AstType) -> String {
        ty.non_pointer_struct(self.ctx)
            .and_then(|applied| self.structs.get(applied.symbol.as_str()))
            .and_then(|info| info.explicit_destroy_message.as_ref())
            .map_or_default(|message| format!(" ({message})"))
    }

    /// Enforce current Mojo's owned-iteration element bounds: the consuming
    /// loop implicitly destroys the current element on early exits and the
    /// exhausted iterator's residual elements on every exit, so the yielded
    /// element must be `Movable & Deinitable`. `Movable` is already demanded
    /// by `Iterator.Element` and the binding plan; only `Deinitable` needs a
    /// contextual check here.
    fn require_owned_iteration_element(
        &self,
        mode: mojito_checked::checked::IterationMode,
        element: &Ty,
    ) -> Result<(), TypeError> {
        if !matches!(mode, mojito_checked::checked::IterationMode::Owned)
            || self.is_deinitable(self.asked(element))
        {
            return Ok(());
        }
        let obligation = self.residual_obligation_suffix(self.asked(element));
        Err(TypeError::Unsupported(format!(
            "owned iteration requires 'Movable & Deinitable' elements; non-Deinitable \
             '{element}' cannot be consumed implicitly{obligation}"
        )))
    }

    /// Instantiate one nullary iterator-protocol method exactly as an ordinary
    /// method call would: its types substitute the whole receiver instance,
    /// origin tail included ([`Self::substitute_at_instance`]), as
    /// `resolve_struct_candidates` types a declared result. In particular, a
    /// method-level `where` clause may name
    /// either its own compile-time parameters or the receiver struct's
    /// parameters (`Self.T` is canonicalized to `T`). A declaration which is
    /// present by name but unavailable for this specialization is not a protocol
    /// implementation. `receiver` is the value the loop calls the method
    /// on, when it is a source expression: its place binds the receiver
    /// clause's origin binders (`ref[o] self`), as an ordinary method call's
    /// receiver does.
    pub(super) fn instantiate_iteration_method(
        &self,
        owner: &str,
        (info, receiver_arguments): (&StructInfo, &[TyArg]),
        signature: &MethodSig,
        receiver: Option<(&Ty, &Expr)>,
    ) -> Option<IterationMethod> {
        if !signature.has_self || !signature.arguments.is_empty() {
            return None;
        }
        let receiver_subst =
            SolvedTypes::of_instance(&self.seam, info.params.decls(), receiver_arguments).ok()?;
        let at_receiver = |ty: &TableType| receiver_subst.rebound_type(self.ctx, ty.handle());
        let receiver_variadic = signature.variadic.as_ref().map(at_receiver);
        let receiver_kw_variadic = signature.kw_variadic.as_ref().map(at_receiver);
        let receiver = receiver
            .map(|(ty, expression)| self.type_handle(ty).map(|ty| (ty, expression)))
            .transpose()
            .ok()?;
        let instantiated = self
            .instantiate_method_generics(
                &format!("{owner} iterator protocol"),
                signature,
                &[],
                receiver_variadic,
                receiver_kw_variadic,
                &[],
                &[],
                &[],
                receiver,
            )
            .ok()?;
        let MethodInstantiation {
            variadic,
            kw_variadic,
            subst: method_subst,
            arguments: method_arguments,
            declared,
            values: call_values,
            ..
        } = &instantiated;
        // Iterator dunders have no explicit runtime arguments. A variadic or
        // keyword-variadic declaration is not the exact protocol shape even
        // though an empty ordinary call could technically invoke it.
        if variadic.is_some() || kw_variadic.is_some() {
            return None;
        }
        if !self.method_constraints_apply(
            signature,
            method_arguments,
            info.params.decls(),
            receiver_arguments,
        ) {
            return None;
        }
        // A receiver's value parameter is not a type substitution, so a lane
        // it keys (`Scalar[Self.dtype]` on a range) closes only under its
        // value environment, exactly as an ordinary call's result does.
        let values = DependentValues::own(&info.decls(), &info.view_arguments(receiver_arguments));
        let instantiate = |ty: &Ty| {
            rewritten(&self.seam, ty, |ty| {
                let declared = self.substitute_at_instance(ty, info, receiver_arguments);
                let substituted =
                    method_subst.rebound_type(self.ctx, instantiated.bound_result(self, declared));
                Ok(self
                    .resolve_dependent_ty(substituted, &values)
                    .and_then(|closed| self.resolve_call_dependent_ty(closed, call_values))
                    .unwrap_or(substituted))
            })
        };
        let referent = instantiate(signature.result_ty());
        let mut semantic_arguments = receiver_arguments.to_vec();
        semantic_arguments.extend(method_arguments.iter().cloned());
        let reference_result = (signature
            .references_at(&self.seam, info.params.decls(), receiver_arguments)
            .ok()?)
        .receiver_result(self.ctx)
        .map(|reference| {
            instantiate_iterator_reference(
                &self.seam,
                &reference,
                referent.clone(),
                (info.params.decls(), &semantic_arguments),
                &info.instance_origin_bindings(&self.seam, receiver_arguments)?,
                signature.self_convention == Some(mojito_ast::ast::ArgConvention::Mut),
                &|origin| {
                    let slot = self.rooted_binder_mutability(self.origin_key(origin).ok()?)?;
                    self.held_mutability(&slot).ok()
                },
            )
        })
        .transpose()
        .ok()?;
        let result = reference_result.as_ref().map_or_else(
            || referent.clone(),
            |reference| Ty::lit_ref(reference.clone()),
        );
        Some(IterationMethod {
            result,
            reference: reference_result,
            error: signature.raises.then(|| match &signature.error {
                Some(error) => instantiate(error.ty()),
                None => Ty::error(),
            }),
            instantiated_args: super::generics::method_declared_arguments(
                signature,
                method_arguments,
                declared,
            )
            .unwrap_or_default(),
        })
    }

    /// The typed error a loop over a generic bound catches through the
    /// `Iterator.__next__` requirement: what a `__next__` requirement raises,
    /// read from the first of the bound's own traits (or a trait they refine,
    /// or the bounds of an associated iterator type they declare) that
    /// declares one, else from the bundled `std.iter.Iterator`.
    fn generic_iterator_exhaustion(&self, bounds: &[String]) -> Result<Ty, TypeError> {
        let next_error = |name: &str| {
            self.traits
                .get(name)?
                .methods
                .get("__next__")?
                .first()?
                .error
                .clone()
                .map(TableType::into_ty)
        };
        let mut pending: Vec<&str> = bounds.iter().map(String::as_str).collect();
        let mut visited: Vec<&str> = Vec::new();
        while let Some(name) = pending.pop() {
            if visited.contains(&name) {
                continue;
            }
            visited.push(name);
            if let Some(error) = next_error(name) {
                return Ok(error);
            }
            if let Some(info) = self.traits.get(name) {
                pending.extend(info.refines.iter().map(String::as_str));
                pending.extend(
                    info.comptime_members
                        .values()
                        .filter_map(|member| match member {
                            CtMemberReq::Type { bounds, .. } => Some(bounds),
                            CtMemberReq::Value(_) => None,
                        })
                        .flatten()
                        .map(String::as_str),
                );
            }
        }
        next_error(LangItem::Iterator.linked()).ok_or_else(|| {
            TypeError::Unsupported(
                "generic iteration requires the bundled 'std.iter' Iterator trait".to_string(),
            )
        })
    }

    /// Resolve a generic bound's borrowed iterator type at the loop site:
    /// `__iter__(ref self)` borrows the named source, so the requirement's
    /// `C.IteratorType[origin_of(self)]` reads `origin_of(xs)`. A conformer
    /// struct's iterator binds it when `__iter__` is instantiated
    /// ([`Self::struct_iteration_protocol`]), as an explicit call's result
    /// does. A temporary source keeps the abstract origin, as the yielded
    /// reference does. An associated application's `mut=` arguments are the
    /// caller's to settle beside the bound origins
    /// ([`Self::settle_member_mutabilities`]).
    fn resolve_iterator_origin(
        &self,
        source: Option<&mojito_types::origin::Origin>,
        protocol: &mut mojito_checked::checked::IterationProtocol,
    ) -> Result<(), TypeError> {
        use mojito_types::origin::Origin;

        let (mojito_checked::checked::IterationMode::Borrowed, Some(source)) =
            (protocol.mode, source)
        else {
            return Ok(());
        };
        let place = source.clone();
        let key = self.origin_key(source)?;
        let bound = crate::checker::origins::bind_self_origin_arguments(
            self.ctx,
            protocol.iterator_ty,
            key,
            key,
        );
        let Some(ParamType(ParamTypeBody::Assoc { base, name, args })) = bound
            .dyn_cast::<ParamType>(self.ctx)
            .map(|held| held.clone())
        else {
            return Ok(());
        };
        let resolve = |argument| match argument {
            PayloadTyArg::Origin { origin, kind } => {
                let resolved = match self.seam.origin(origin)? {
                    Origin::Param(_) => place.clone(),
                    Origin::Projected(base, path) if matches!(*base, Origin::Param(_)) => {
                        place.clone().reprojected(&path)
                    }
                    other => other,
                };
                Ok(PayloadTyArg::Origin {
                    origin: self.seam.origin_key(&resolved)?,
                    kind,
                })
            }
            other => Ok(other),
        };
        let args = held(args.into_iter().map(resolve).collect())?;
        let resolved = ParamTypeBody::Assoc { base, name, args };
        protocol.iterator_ty = AstType(ParamType::get(self.ctx, resolved).into());
        Ok(())
    }

    /// Whether the struct `ty` declares a consuming `__iter__(var self)`.
    fn declares_consuming_iter(&self, ty: &Ty) -> bool {
        ty.kind()
            .as_non_pointer_struct()
            .and_then(|(name, _)| self.structs.get(name))
            .and_then(|info| info.methods.get("__iter__"))
            .is_some_and(|candidates| {
                candidates.iter().any(|sig| {
                    sig.has_self && sig.self_convention == Some(mojito_ast::ast::ArgConvention::Var)
                })
            })
    }

    /// The iterator a generic iterable's loop holds, with the arguments its
    /// `__iter__` call binds: the requirement's result read at `ty`
    /// (`C.IteratorType[origin_of(self)]` under `Iterable`,
    /// `C.IteratorOwnedType` under `IterableOwned`). A requirement that
    /// declares binders of its own (`ref self`'s `self_is_mut`) binds them
    /// from `receiver` over its whole declared list, the implicit pair
    /// included, as an explicit `xs.__iter__()` call does.
    fn generic_iterator_ty(
        &self,
        ty: &Ty,
        iter: &MethodSig,
        receiver: Option<&Expr>,
    ) -> (Ty, Vec<TyArg>) {
        let subject = self.asked(ty);
        let declared = || {
            rewritten(&self.seam, iter.result_ty(), |ret| {
                Ok(self.resolve_assoc_ty(self.substitute_self(ret, subject)))
            })
        };
        let Some(receiver) = receiver.filter(|_| !iter.declared.decls().is_empty()) else {
            return (declared(), Vec::new());
        };
        let Ok(instantiated) = self.instantiate_method_generics(
            &format!("{ty}.__iter__"),
            iter,
            &[],
            None,
            None,
            &[],
            &[],
            &[],
            Some((subject, receiver)),
        ) else {
            return (declared(), Vec::new());
        };
        let result = rewritten(&self.seam, iter.result_ty(), |ret| {
            let result =
                instantiated.bound_result(self, self.substitute_self_members(ret, subject));
            let result = instantiated.subst.rebound_type(self.ctx, result);
            Ok(self.resolve_assoc_ty(self.close_method_values(result, &instantiated.values)))
        });
        let arguments = super::generics::method_declared_arguments(
            iter,
            &instantiated.arguments,
            &instantiated.declared,
        )
        .unwrap_or(instantiated.arguments);
        (result, arguments)
    }

    /// The `__iter__` requirement a loop over a generic iterable calls, with
    /// the bounds it was found through: the one its bounds declare at the
    /// loop's receiver convention, else the standard trait's (Mojito's
    /// `Element`-only iteration, R178).
    fn generic_iter_requirement(
        &self,
        ty: &Ty,
        bounds: &[String],
        mode: mojito_checked::checked::IterationMode,
    ) -> Result<(MethodSig, Vec<String>), TypeError> {
        use mojito_ast::ast::ArgConvention;
        use mojito_checked::checked::IterationMode;

        let standard = match mode {
            IterationMode::Owned => LangItem::IterableOwned,
            IterationMode::Borrowed => LangItem::Iterable,
        };
        self.unique_requirement(bounds, standard.linked(), "__iter__", |sig| match mode {
            IterationMode::Owned => sig.self_convention == Some(ArgConvention::Var),
            IterationMode::Borrowed => matches!(
                sig.self_convention,
                None | Some(ArgConvention::Imm | ArgConvention::Ref)
            ),
        })
        .ok_or_else(|| TypeError::TypeMismatch {
            expected: "a type whose bound declares __iter__".to_string(),
            found: ty.to_string(),
            context: "for-loop iterable".to_string(),
        })
    }

    /// The `__next__` requirement a loop over a generic iterable advances
    /// its iterator through, with the bounds it was found through: the one
    /// the iterator type's bounds declare, else the standard `Iterator`'s.
    fn generic_next_requirement(
        &self,
        iterator_ty: &Ty,
    ) -> Result<(MethodSig, Vec<String>), TypeError> {
        let bounds = self
            .refined_bound(self.asked(iterator_ty))
            .unwrap_or_default();
        self.unique_requirement(&bounds, LangItem::Iterator.linked(), "__next__", |_| true)
            .ok_or_else(|| TypeError::TypeMismatch {
                expected: "an iterator whose bound declares __next__".to_string(),
                found: iterator_ty.to_string(),
                context: "for-loop iterator".to_string(),
            })
    }

    /// The one nullary `method` requirement `bounds` declare that `accept`
    /// takes, else the `standard` trait's, beside the bounds it was found
    /// through.
    fn unique_requirement(
        &self,
        bounds: &[String],
        standard: &str,
        method: &str,
        accept: impl Fn(&MethodSig) -> bool,
    ) -> Option<(MethodSig, Vec<String>)> {
        let unique = |bounds: Vec<String>| {
            let mut found = self
                .lookup_trait_methods(&bounds, method)
                .into_iter()
                .filter(|sig| accept(sig));
            let first = found.next()?;
            found.next().is_none().then_some((first, bounds))
        };
        unique(bounds.to_vec()).or_else(|| unique(vec![standard.to_string()]))
    }

    /// The bound an iteration-protocol call through a trait bound records it
    /// selected its requirement through, `bound`: none when it is what the
    /// receiver type parameter `receiver` spells, as
    /// `Checker::recorded_refined_bound` records a call's downcast receiver.
    fn recorded_selecting_bound(&self, receiver: &Ty, bound: Vec<String>) -> Option<Vec<String>> {
        let spelled = self.asked(receiver).type_binder_bounds(self.ctx);
        (spelled.as_ref() != Some(&bound)).then_some(bound)
    }
}

/// Whether a value of the declared struct may refer to another place. Origin
/// arguments are erased from checked identity, so the declaration decides: an
/// `Origin`/`OriginSet` parameter, or a reference or pointer field.
fn struct_may_refer_elsewhere(ctx: &Context, info: &StructInfo) -> bool {
    info.params.decls().iter().any(ParamDecl::is_origin)
        || info
            .fields
            .iter()
            .any(|(_, ty)| ty.handle().is_pointer(ctx) || ty.handle().isa::<RefType>(ctx))
}

/// The reference `declared`, an iterator method's `ref` result over its own
/// receiver, is at an iterator whose origin arguments are `receiver_tail`.
///
/// # Errors
///
/// What [`Seam`] refuses.
fn instantiate_iterator_reference(
    seam: &Seam<'_>,
    declared: &RefType,
    referent: Ty,
    (decls, arguments): (&[ParamDecl], &[TyArg]),
    receiver_tail: &HashMap<mojito_types::origin::OriginParamId, OriginKey>,
    mutable_receiver: bool,
    rooted_mutability: &dyn Fn(
        &mojito_types::origin::Origin,
    ) -> Option<mojito_types::origin::Mutability>,
) -> Result<mojito_types::origin::RefTy, String> {
    use mojito_types::origin::{Mutability, RefTy};

    let origin = iterator_result_origin(seam.ctx(), declared.origin.origin, receiver_tail);
    let origin = seam.origin(origin)?;
    let declared = seam.reference_record(declared)?;
    let mutability = match &declared.mutability {
        Mutability::Immutable => Mutability::Immutable,
        Mutability::Mutable => Mutability::Mutable,
        Mutability::Param(binder) => iterator_mutability_argument(decls, arguments, binder)
            .or_else(|| rooted_mutability(&origin))
            .unwrap_or(Mutability::Immutable),
        Mutability::Expr(_) => match &origin {
            mojito_types::origin::Origin::Static => Mutability::Immutable,
            mojito_types::origin::Origin::Untracked { mutable: true }
            | mojito_types::origin::Origin::UnsafeAny { mutable: true } => Mutability::Mutable,
            mojito_types::origin::Origin::Untracked { mutable: false }
            | mojito_types::origin::Origin::UnsafeAny { mutable: false } => Mutability::Immutable,
            parameter @ mojito_types::origin::Origin::Param(_)
                if let Some(mutability) = rooted_mutability(parameter) =>
            {
                mutability
            }
            _ if mutable_receiver => Mutability::Mutable,
            _ => Mutability::Immutable,
        },
    };
    Ok(RefTy {
        referent,
        origin,
        mutability,
        address_space: declared.address_space,
    })
}

/// The origin `declared`, an iterator method's `ref` result's, is at an
/// iterator whose origin arguments are `receiver_tail`. A place the iterator
/// holds (`self.src[][0]`) is its `self`, which the loop resolves to the
/// source it borrows.
fn iterator_result_origin(
    ctx: &Context,
    declared: OriginKey,
    receiver_tail: &HashMap<mojito_types::origin::OriginParamId, OriginKey>,
) -> OriginKey {
    use crate::checker::origins::{instantiate_bound_origin, project_origin};

    if let OriginPayload::Union(members) = declared.get(ctx) {
        let members = members.iter();
        return union(
            ctx,
            members.map(|member| iterator_result_origin(ctx, *member, receiver_tail)),
        );
    }
    let (root, path) = root_and_path(ctx, declared);
    match root.get(ctx) {
        OriginPayload::SelfRef if !path.is_empty() => project_origin(ctx, root, &path),
        _ => instantiate_bound_origin(ctx, declared, receiver_tail),
    }
}

/// The mutability the iterator's `Bool` binder `binder`, of its list `decls`,
/// takes: its argument's, a `Bool` or a caller binder's read, else the only
/// closed `Bool` among `arguments`.
fn iterator_mutability_argument(
    decls: &[ParamDecl],
    arguments: &[TyArg],
    binder: &ParamRef,
) -> Option<mojito_types::origin::Mutability> {
    if let Some(mutability) = decls
        .iter()
        .position(|decl| *decl.id() == binder.id)
        .and_then(|index| arguments.get(index))
        .and_then(TyArg::as_expr)
        .and_then(mojito_types::origin::Mutability::of_mut_argument)
    {
        return Some(mutability);
    }
    let mut values = arguments.iter().filter_map(TyArg::as_bool);
    let only = values.next()?;
    values
        .next()
        .is_none()
        .then_some(mojito_types::origin::Mutability::of(only))
}

/// The declared compile-time parameter list an iterator-protocol call
/// carries beside its solved `arguments`: `signature`'s, when the call
/// solved it.
fn declared_call_list(signature: &MethodSig, arguments: &[TyArg]) -> Vec<ParamDecl> {
    if arguments.is_empty() {
        Vec::new()
    } else {
        signature.declared.decls().to_vec()
    }
}
