//! Interior/aggregate origin recording and invalidation bookkeeping.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::lit::origin::{
    PayloadSeg, PayloadTag, append_origins, binder_projection, owner_origin, place_owner, places,
    step, stepped, uncast,
};
use mojito_dialect::lit::types::RefType;

impl Checker<'_> {
    /// Record that evaluating `expression` as a reference produces a fresh
    /// generation in the named interior region owned by `base`.
    pub(in crate::checker) fn record_interior_reference(
        &self,
        site: SourceSpan,
        base: &Expr,
        name: &str,
    ) {
        if self.has_fact(&site, |facts| {
            facts.interior_reference.is_some_and(|origin| {
                matches!(
                    origin.get(self.ctx),
                    OriginPayload::Interior { tag: PayloadTag::Known(tag), .. } if tag == name
                )
            })
        }) {
            // Inference is intentionally repeatable. Do not project the fact
            // through itself when the same checked expression is revisited.
            return;
        }
        if let Ok(origin) = self.place_origin(base)
            && place_owner(self.ctx, origin).is_some()
        {
            let interior = PayloadSeg::Interior(PayloadTag::Known(name.to_string()));
            self.record_at(site).interior_reference = Some(step(self.ctx, origin, interior));
        }
    }

    /// Record a mutation of `base`. Existing generations rooted below this
    /// path become stale. If `base` is itself a local reference, mutations
    /// through that handle preserve its own generation while still invalidating
    /// interiors nested underneath it.
    pub(in crate::checker) fn record_interior_invalidation(&self, site: &SourceSpan, base: &Expr) {
        let Ok(origin) = self.place_origin(base) else {
            return;
        };
        let except = match &base.kind {
            ExprKind::Identifier(name) if self.ref_binding(name).is_some() => {
                self.lookup_owner(name)
            }
            _ => None,
        };
        self.record_aggregate_origin_invalidation_except(site, origin, except);
    }

    /// Record the storage generation replaced by a checked place write. Index
    /// and Variant-payload targets are places too: replacing one preserves a
    /// reference to that exact generation, but invalidates references into
    /// interiors nested below it. Two handle-bearing place forms need their
    /// semantic referent rather than their syntactic storage path:
    ///
    /// * `pointer[0]` replaces the origin-bearing pointer's proven source place;
    /// * assigning through a reference-valued place (a `ref` binding)
    ///   replaces the place(s) whose handles it retains.
    pub(in crate::checker) fn record_place_write_invalidation(
        &self,
        site: &SourceSpan,
        place: &Expr,
    ) {
        let pointer_object = match &place.kind {
            ExprKind::Index { object, .. } => Some(object.as_ref()),
            _ => None,
        };
        if let Some(reference) = pointer_object
            .and_then(|object| self.infer(object).ok())
            .and_then(|ty| ty.pointer_lit_ref(self.ctx))
        {
            let origin = uncast(self.ctx, reference.origin.origin);
            let named = places(self.ctx, origin);
            if !named.is_empty() || matches!(origin.get(self.ctx), OriginPayload::Union(_)) {
                for origin in named {
                    self.record_origin_invalidation(site.clone(), origin, None);
                }
                return;
            }
        }

        if self.place_reference_storage(place).is_some() {
            let origins = self.aggregate_origins(place);
            if !origins.is_empty() {
                for origin in origins {
                    self.record_aggregate_origin_invalidation(site, origin);
                }
                return;
            }
        }

        self.record_interior_invalidation(site, place);
    }

    pub(in crate::checker) fn record_aggregate_origin_invalidation(
        &self,
        site: &SourceSpan,
        origin: OriginKey,
    ) {
        self.record_aggregate_origin_invalidation_except(site, origin, None);
    }

    pub(in crate::checker) fn record_aggregate_origin_invalidation_except(
        &self,
        site: &SourceSpan,
        origin: OriginKey,
        except: Option<OwnerId>,
    ) {
        for place in places(self.ctx, origin) {
            self.record_origin_invalidation(site.clone(), place, except);
        }
    }

    pub(in crate::checker) fn record_origin_invalidation(
        &self,
        site: SourceSpan,
        base: OriginKey,
        except: Option<OwnerId>,
    ) {
        let fact = mojito_checked::checked::InteriorInvalidation {
            base,
            except,
            include_base_generation: false,
        };
        let mut record = self.record_at(site);
        let values = record.interior_invalidations.get_or_insert_default();
        if !values.contains(&fact) {
            values.push(fact);
        }
    }

    pub(in crate::checker) fn record_owner_invalidation(
        &self,
        site: SourceSpan,
        owner: OwnerId,
        path: Vec<PayloadSeg>,
    ) {
        let base = stepped(self.ctx, owner_origin(self.ctx, owner), path);
        self.record_origin_invalidation(site, base, None);
    }

    pub(in crate::checker) fn lookup_aggregate_origins(&self, name: &str) -> Vec<OriginKey> {
        let mut origins = self.lookup_scoped_aggregate_origins(name);
        // Merge origins a callee's store transferred into this binding.
        if let Some(owner) = self.lookup_owner(name)
            && let Some(transferred) = self.transferred_origins.borrow().get(&owner)
        {
            append_origins(self.ctx, &mut origins, transferred.iter().copied());
        }
        origins
    }

    pub(super) fn lookup_scoped_aggregate_origins(&self, name: &str) -> Vec<OriginKey> {
        self.aggregate_origin_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or_default()
    }

    pub(in crate::checker) fn set_aggregate_origins(
        &mut self,
        name: &str,
        origins: Vec<OriginKey>,
    ) {
        let Some(scope) = self.binding_scope(name) else {
            return;
        };
        if origins.is_empty() {
            self.aggregate_origin_scopes[scope].remove(name);
        } else {
            self.aggregate_origin_scopes[scope].insert(name.to_string(), origins);
        }
    }

    /// Origins retained by each direct field of a view-returning call's
    /// result, from the slots its return contract bound at this call
    /// (`call_result_origins`): a field carrying a bound slot — a
    /// `Pointer[T, Self.o]`/`ref[Self.o]` field, or a struct-typed field whose
    /// origin application forwards it — retains that slot's origin. Empty for
    /// a call that recorded nothing.
    pub(in crate::checker) fn call_result_field_origins(
        &self,
        expression: &Expr,
    ) -> HashMap<String, Vec<OriginKey>> {
        let recorded = self
            .call_result_origins
            .borrow()
            .get(&expression.source_span())
            .cloned();
        let Some(slots) = recorded else {
            return HashMap::new();
        };
        let Ok(inferred) = self.infer(expression) else {
            return HashMap::new();
        };
        let Some(applied) = inferred.non_pointer_struct(self.ctx) else {
            return HashMap::new();
        };
        let Some(info) = self.structs.get(applied.symbol.as_str()) else {
            return HashMap::new();
        };
        let mut result: HashMap<String, Vec<OriginKey>> = HashMap::new();
        for (field, ty) in &info.fields {
            // A slot nested in a type argument is no direct field's.
            for (slot, origin, _) in slots.iter().filter(|(slot, _, _)| slot.path.is_empty()) {
                let slot = slot.slot;
                let carries = super::field_carries_origin_param(self.ctx, ty.handle(), slot)
                    || info.field_origin_arguments.get(field).is_some_and(|pairs| {
                        pairs.iter().any(|(_, enclosing)| *enclosing == slot.0)
                    });
                if carries {
                    let origins = result.entry(field.clone()).or_default();
                    append_origins(self.ctx, origins, [uncast(self.ctx, *origin)]);
                }
            }
        }
        result
    }

    /// Whether the struct value `holder` designates holds an `ImmOrigin(...)`
    /// cast in its origin slot `id`, as its type records: the slot's `mut`
    /// is `False`, so a pointer field over it does not write.
    pub(in crate::checker) fn holder_slot_is_immutable_cast(
        &self,
        holder: &Expr,
        id: OriginParamId,
    ) -> bool {
        let Ok(ty) = self.infer(holder) else {
            return false;
        };
        let Some(applied) = ty.non_pointer_struct(self.ctx) else {
            return false;
        };
        let origins = applied.args.iter().filter_map(|argument| match argument {
            PayloadTyArg::Origin { origin, .. } => Some(*origin),
            _ => None,
        });
        self.structs
            .get(applied.symbol.as_str())
            .and_then(|info| {
                let params = info.params.generator(self.ctx);
                (DeclaredParams::new(self.ctx, &params).origin_numbers())
                    .zip(origins)
                    .find(|(binder, _)| *binder == id.0)
            })
            .and_then(|(_, origin)| cast_parts(self.ctx, origin))
            .is_some_and(|(_, mutability)| mutability == OriginMutSlot::Known(false))
    }

    /// The explicit origin demands recorded for an annotated local binding
    /// (empty for an un-annotated one or one whose annotation names no
    /// origin), so a reassignment is judged like the declaration.
    pub(in crate::checker) fn lookup_storage_origin_demands(
        &self,
        name: &str,
    ) -> Vec<(String, OriginKey)> {
        self.storage_origin_demand_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or_default()
    }

    pub(in crate::checker) fn set_storage_origin_demands(
        &mut self,
        name: &str,
        demands: Vec<(String, OriginKey)>,
    ) {
        let Some(scope) = self.binding_scope(name) else {
            return;
        };
        if demands.is_empty() {
            self.storage_origin_demand_scopes[scope].remove(name);
        } else {
            self.storage_origin_demand_scopes[scope].insert(name.to_string(), demands);
        }
    }

    pub(in crate::checker) fn lookup_aggregate_field_origins(
        &self,
        name: &str,
    ) -> HashMap<String, Vec<OriginKey>> {
        self.aggregate_field_origin_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or_default()
    }

    pub(in crate::checker) fn set_aggregate_field_origins(
        &mut self,
        name: &str,
        fields: HashMap<String, Vec<OriginKey>>,
    ) {
        let Some(scope) = self.binding_scope(name) else {
            return;
        };
        if fields.is_empty() {
            self.aggregate_field_origin_scopes[scope].remove(name);
        } else {
            self.aggregate_field_origin_scopes[scope].insert(name.to_string(), fields);
        }
    }

    /// Origins retained by each direct field of an aggregate value. The flat
    /// aggregate origin set remains useful for lifetime extension, but it
    /// cannot identify the referent of `pair.right` when `pair` also retains a
    /// distinct `left` origin.
    pub(in crate::checker) fn aggregate_field_origins(
        &self,
        expression: &Expr,
    ) -> HashMap<String, Vec<OriginKey>> {
        match &expression.kind {
            ExprKind::Identifier(name) => self.lookup_aggregate_field_origins(name),
            ExprKind::Transfer(inner) | ExprKind::Named { value: inner, .. } => {
                self.aggregate_field_origins(inner)
            }
            ExprKind::IfExpr {
                then_branch,
                else_branch,
                ..
            } => {
                let mut result = self.aggregate_field_origins(then_branch);
                for (field, origins) in self.aggregate_field_origins(else_branch) {
                    append_origins(self.ctx, result.entry(field).or_default(), origins);
                }
                result
            }
            ExprKind::MethodCall { .. } | ExprKind::Invoke { .. } => {
                self.call_result_field_origins(expression)
            }
            ExprKind::Call {
                name, args, kwargs, ..
            } => {
                let Some(info) = self.structs.get(name) else {
                    return self.call_result_field_origins(expression);
                };
                let fields = info.fields.to_vec();
                let mut result = HashMap::new();
                if info.fieldwise_init {
                    for ((field_name, field_ty), argument) in fields.into_iter().zip(args) {
                        let origins = if self.type_may_carry_loans(field_ty.handle()) {
                            self.aggregate_origins(argument)
                        } else {
                            Vec::new()
                        };
                        if !origins.is_empty() {
                            result.insert(field_name, origins);
                        }
                    }
                    return result;
                }

                // A conventional handwritten initializer commonly forwards a
                // same-named ref parameter into each reference field. Preserve
                // that field identity at the call site too; arbitrary computed
                // initializer data flow remains represented by the flat,
                // conservative aggregate origin set.
                let Some(signature) = info.methods.get("__init__").and_then(|signatures| {
                    signatures
                        .iter()
                        .find(|signature| signature.arguments.len() >= args.len())
                }) else {
                    return result;
                };
                for (field_name, field_ty) in fields {
                    // A `ref[o]` field, or upstream's `Pointer[T, Self.o]`
                    // storage of a forwarded `ref[Self.o]` parameter.
                    let origin_bearing = field_ty.handle().isa::<RefType>(self.ctx)
                        || field_ty
                            .handle()
                            .pointer_lit_ref(self.ctx)
                            .is_some_and(|pointer| {
                                binder_projection(self.ctx, pointer.origin.origin).is_some()
                            });
                    if !origin_bearing {
                        continue;
                    }
                    let Some(index) = signature
                        .names
                        .iter()
                        .position(|parameter| parameter == &field_name)
                    else {
                        continue;
                    };
                    let argument = args.get(index).or_else(|| {
                        kwargs
                            .iter()
                            .find(|argument| argument.name == field_name)
                            .map(|argument| &argument.value)
                    });
                    if let Some(argument) = argument {
                        let origins = self
                            .reference_actual(argument)
                            .ok()
                            .map(|reference| vec![reference.origin.origin])
                            .or_else(|| {
                                (signature.conventions.get(index)
                                    == Some(&Some(ArgConvention::Ref)))
                                .then(|| {
                                    self.place_origin(argument)
                                        .ok()
                                        .into_iter()
                                        .collect::<Vec<_>>()
                                })
                            })
                            .unwrap_or_default();
                        if !origins.is_empty() {
                            result.insert(field_name, origins);
                        }
                    }
                }
                result
            }
            _ => HashMap::new(),
        }
    }
}
