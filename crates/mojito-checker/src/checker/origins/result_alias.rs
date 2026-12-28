//! The call-result aliasing rule: the storage an assigned call constructs its
//! result in is one more access of that call. A movable result is built in a
//! temporary and moved over the target once the call returns, so `s =
//! takes(s.rstrip())` runs, as upstream's result-slot selection
//! (`isSafeToUseValueDestForDirectResult`) decides. A result that cannot be
//! moved is constructed in the target itself, which no argument may reach.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use exclusivity::{ArgumentAccess, ExclusivityCallee};
use mojito_types::origin::OriginPlace;

/// The target's storage an assigned call constructs its result in, its type
/// not being movable.
pub(in crate::checker) struct ResultSlot {
    call: SourceSpan,
    places: Vec<OriginPlace>,
}

impl Checker<'_> {
    /// Infer `value` against the type `expected` of the storage `places` it
    /// is assigned over. When that type cannot be moved, a call that is the
    /// value constructs its result there, and its exclusivity is judged with
    /// that access ([`Self::check_result_slot`]).
    pub(in crate::checker) fn infer_assigned(
        &self,
        value: &Expr,
        expected: AstType,
        places: impl FnOnce() -> Vec<OriginPlace>,
    ) -> Result<AstType, TypeError> {
        self.with_result_slot(value, expected, places, || {
            self.infer_in_context(value, expected, true)
        })
    }

    /// Run `infer`, the inference of `value`, with the storage `places` of
    /// type `assigned` as the slot a call that is the value constructs its
    /// result in ([`Self::infer_assigned`]).
    pub(in crate::checker) fn with_result_slot(
        &self,
        value: &Expr,
        assigned: AstType,
        places: impl FnOnce() -> Vec<OriginPlace>,
        infer: impl FnOnce() -> Result<AstType, TypeError>,
    ) -> Result<AstType, TypeError> {
        let slot = (!self.is_movable(assigned)).then(|| ResultSlot {
            call: value.source_span(),
            places: places(),
        });
        let enclosing = self.result_slot.replace(slot);
        let found = infer();
        self.result_slot.replace(enclosing);
        found
    }

    /// The storage an assignment to the variable `name` writes: a `ref`
    /// binding's referents, else the variable's own.
    pub(in crate::checker) fn assigned_places(&self, name: &str) -> Vec<OriginPlace> {
        match self.lookup_ref_binding(name) {
            Some(reference) => reference.origin.places().cloned().collect(),
            None => self
                .lookup_owner(name)
                .map(|root| OriginPlace {
                    root,
                    path: Vec::new(),
                })
                .into_iter()
                .collect(),
        }
    }

    /// Reject the call whose result slot an argument reaches (`b =
    /// rebuild(b)`, `b = Buf(b.view())` over a `b` that cannot be moved),
    /// naming the first such argument.
    pub(super) fn check_result_slot(
        &self,
        callee: &ExclusivityCallee<'_>,
        accesses: &[ArgumentAccess],
    ) -> Result<(), TypeError> {
        let slot = self.result_slot.borrow();
        let Some(slot) = slot.as_ref().filter(|slot| slot.call == *callee.call) else {
            return Ok(());
        };
        accesses
            .iter()
            .find_map(|access| {
                access
                    .paths()
                    .find(|(place, _)| {
                        slot.places
                            .iter()
                            .any(|target| self.may_alias(place, target))
                    })
                    .map(|(_, mutable)| TypeError::AliasingResultArgument {
                        parameter: access.name.clone(),
                        mutable: *mutable,
                        callee: callee.name.to_string(),
                        initializer: callee.initializer,
                    })
            })
            .map_or(Ok(()), Err)
    }

    /// Reject a `mut self` call whose read argument carries a borrow of the
    /// receiver's storage (`s += s.rstrip()`, whose view carries `s.<bytes>`),
    /// as current Mojo does. Place arguments are judged by the within-call
    /// exclusivity check instead.
    pub(in crate::checker) fn check_mutable_receiver_carried_aliases(
        &self,
        receiver: &Expr,
        method: &str,
        parameter_names: &[String],
        slots: &[mojito_ast::call::ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        use mojito_ast::call::ArgSlot;
        let receivers = self.designated_places(receiver);
        slots
            .iter()
            .enumerate()
            .find_map(|(index, slot)| {
                let argument = match slot {
                    ArgSlot::Positional(position) => &args[*position],
                    ArgSlot::Keyword(position) => &kwargs[*position].value,
                    ArgSlot::Default => return None,
                };
                if matches!(argument.kind, ExprKind::Transfer(_)) {
                    return None;
                }
                if !self
                    .carried_argument_origins(argument)
                    .iter()
                    .any(|origin| {
                        receivers
                            .iter()
                            .any(|receiver| origin_overlaps_place(origin, receiver))
                    })
                {
                    return None;
                }
                Some(TypeError::AliasingMutableReceiverArgument {
                    parameter: parameter_names
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| format!("arg{index}")),
                    callee: method.to_string(),
                })
            })
            .map_or(Ok(()), Err)
    }

    /// The origins an argument's value carries. A view returned by a method
    /// on an element place (`xs[1].rstrip()`) borrows the owned interior below
    /// that element; a loan-free value (`self.count`) carries none, whatever
    /// its place's binding carries.
    pub(in crate::checker) fn carried_argument_origins(
        &self,
        expression: &Expr,
    ) -> Vec<mojito_types::origin::Origin> {
        let checked = self.fact(&expression.source_span(), |facts| facts.ty.as_ref());
        if checked.is_some_and(|ty| {
            !ty.is_pointer()
                && !self.type_may_carry_loans(self.asked(&ty))
                && !self.type_contains_reference(self.asked(&ty))
        }) {
            return Vec::new();
        }
        self.aggregate_origins(expression)
    }
}

/// Whether `origin` names storage overlapping `place` (either is a prefix of
/// the other).
fn origin_overlaps_place(
    origin: &mojito_types::origin::Origin,
    place: &mojito_types::origin::OriginPlace,
) -> bool {
    use mojito_types::origin::Origin;
    match origin.uncast() {
        Origin::Place(borrowed) => {
            let (shorter, longer) = if borrowed.path.len() <= place.path.len() {
                (&borrowed.path, &place.path)
            } else {
                (&place.path, &borrowed.path)
            };
            borrowed.root == place.root && longer.starts_with(shorter)
        }
        Origin::Union(members) => members
            .iter()
            .any(|member| origin_overlaps_place(member, place)),
        _ => false,
    }
}
