//! Interior/aggregate origin recording and invalidation bookkeeping.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::lit::origin::{
    PayloadSeg, PayloadTag, append_origins, binder_projection, place_owner, places, step, stepped,
};
use mojito_dialect::lit::types::RefType;

/// Whose evaluation ends an interior recorded at an occurrence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::checker) enum EndedBy {
    /// The occurrence's own op, a fact of the node.
    Op,
    /// The consumer's write to the occurrence's place, a fact of the value's
    /// use ([`ValueUse::written`](mojito_checked::emitted::ValueUse::written)).
    Consumer,
}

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
                    origin.projection(self.ctx),
                    Some((_, PayloadSeg::Interior(PayloadTag::Known(tag)))) if tag == name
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
    /// interiors nested underneath it. `by` is who makes the mutation.
    pub(in crate::checker) fn record_interior_invalidation(
        &self,
        site: &SourceSpan,
        base: &Expr,
        by: EndedBy,
    ) {
        let Ok(origin) = self.place_origin(base) else {
            return;
        };
        let except = match &base.kind {
            ExprKind::Identifier(name) if self.ref_binding(name).is_some() => {
                self.lookup_owner(name)
            }
            _ => None,
        };
        self.record_aggregate_origin_invalidation_except(site, origin, except, by);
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
    ///
    /// The write is the place's consumer's.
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
            let origin = reference.origin.uncast(self.ctx);
            let named = places(self.ctx, origin);
            if !named.is_empty() || origin.union_members(self.ctx).is_some() {
                for origin in named {
                    self.record_origin_invalidation(site.clone(), origin, None, EndedBy::Consumer);
                }
                return;
            }
        }

        if self.place_reference_storage(place).is_some() {
            let origins = self.aggregate_origins(place);
            if !origins.is_empty() {
                for origin in origins {
                    self.record_aggregate_origin_invalidation(site, origin, EndedBy::Consumer);
                }
                return;
            }
        }

        self.record_interior_invalidation(site, place, EndedBy::Consumer);
    }

    pub(in crate::checker) fn record_aggregate_origin_invalidation(
        &self,
        site: &SourceSpan,
        origin: ParamKey,
        by: EndedBy,
    ) {
        self.record_aggregate_origin_invalidation_except(site, origin, None, by);
    }

    pub(in crate::checker) fn record_aggregate_origin_invalidation_except(
        &self,
        site: &SourceSpan,
        origin: ParamKey,
        except: Option<OwnerId>,
        by: EndedBy,
    ) {
        for place in places(self.ctx, origin) {
            self.record_origin_invalidation(site.clone(), place, except, by);
        }
    }

    pub(in crate::checker) fn record_origin_invalidation(
        &self,
        site: SourceSpan,
        base: ParamKey,
        except: Option<OwnerId>,
        by: EndedBy,
    ) {
        let fact = mojito_checked::checked::InteriorInvalidation {
            base,
            except,
            include_base_generation: false,
        };
        self.record_invalidation(site, fact, by);
    }

    /// Record once that `by` ends the interior `fact` names at `site`.
    pub(in crate::checker) fn record_invalidation(
        &self,
        site: SourceSpan,
        fact: mojito_checked::checked::InteriorInvalidation,
        by: EndedBy,
    ) {
        let (mut record, mut made);
        let ended = match by {
            EndedBy::Op => {
                record = self.record_at(site);
                &mut record.interior_invalidations
            }
            EndedBy::Consumer => {
                made = self.use_at(site);
                &mut made.written
            }
        }
        .get_or_insert_default();
        if !ended.contains(&fact) {
            ended.push(fact);
        }
    }

    pub(in crate::checker) fn record_owner_invalidation(
        &self,
        site: SourceSpan,
        owner: OwnerId,
        path: Vec<PayloadSeg>,
        by: EndedBy,
    ) {
        let base = stepped(self.ctx, self.owner_place(owner), path);
        self.record_origin_invalidation(site, base, None, by);
    }

    pub(super) fn lookup_aggregate_origins(&self, name: &str) -> Vec<ParamKey> {
        self.aggregate_origin_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or_default()
    }

    pub(in crate::checker) fn set_aggregate_origins(&mut self, name: &str, origins: Vec<ParamKey>) {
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
    ) -> HashMap<String, Vec<ParamKey>> {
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
        let Some(info) = self.structs.get(self.ctx, applied.symbol.as_str()) else {
            return HashMap::new();
        };
        let mut result: HashMap<String, Vec<ParamKey>> = HashMap::new();
        for (field, ty) in &info.fields {
            // A slot nested in a type argument is no direct field's.
            for (slot, origin, _) in slots.iter().filter(|(slot, _, _)| slot.path.is_empty()) {
                let slot = &slot.slot;
                let carries = super::field_carries_origin_param(self.ctx, *ty, slot)
                    || info
                        .field_origin_arguments
                        .get(field)
                        .is_some_and(|pairs| pairs.iter().any(|(_, enclosing)| enclosing == slot));
                if carries {
                    let origins = result.entry(field.clone()).or_default();
                    append_origins(self.ctx, origins, [origin.uncast(self.ctx)]);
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
        id: &ParamRef,
    ) -> bool {
        let Ok(ty) = self.infer(holder) else {
            return false;
        };
        let Some(applied) = ty.non_pointer_struct(self.ctx) else {
            return false;
        };
        let origins = applied.args.iter().filter_map(|argument| match argument {
            PayloadTyArg::Origin(origin) => Some(*origin),
            _ => None,
        });
        self.structs
            .get(self.ctx, applied.symbol.as_str())
            .and_then(|info| {
                let params = info.params.generator(self.ctx);
                (DeclaredParams::new(self.ctx, &params).origin_references())
                    .zip(origins)
                    .find(|(binder, _)| binder == id)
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
    ) -> Vec<(String, ParamKey)> {
        self.storage_origin_demand_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or_default()
    }

    pub(in crate::checker) fn set_storage_origin_demands(
        &mut self,
        name: &str,
        demands: Vec<(String, ParamKey)>,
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
    ) -> HashMap<String, Vec<ParamKey>> {
        self.aggregate_field_origin_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or_default()
    }

    pub(in crate::checker) fn set_aggregate_field_origins(
        &mut self,
        name: &str,
        fields: HashMap<String, Vec<ParamKey>>,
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
    ) -> HashMap<String, Vec<ParamKey>> {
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
                let Some(info) = self.structs.get(self.ctx, name) else {
                    return self.call_result_field_origins(expression);
                };
                let fields = info.fields.to_vec();
                let mut result = HashMap::new();
                if info.fieldwise_init {
                    for ((field_name, field_ty), argument) in fields.into_iter().zip(args) {
                        let origins = if self.type_may_carry_loans(field_ty) {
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
                    let origin_bearing = field_ty.isa::<RefType>(self.ctx)
                        || field_ty.pointer_lit_ref(self.ctx).is_some_and(|pointer| {
                            binder_projection(self.ctx, pointer.origin.uncast(self.ctx)).is_some()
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
                            .map(|reference| vec![reference.origin.uncast(self.ctx)])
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
