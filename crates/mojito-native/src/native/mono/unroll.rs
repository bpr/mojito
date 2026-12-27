//! The shared steps of a `comptime for` the elaborator unrolls, as
//! upstream's `processComptimeForOp` steps one: the trip of iterators the
//! protocol steps to, the exhausted one included, each step spending a unit
//! of compile-time fuel ([`Specializer::trip_elements`]); the element
//! application each iteration answers once
//! ([`Specializer::answer_element`]); and the instance a call or value of a
//! body nested in the loop's region names under one iteration's bindings
//! ([`Specializer::region_reference`]).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::ComptimeSequence;

impl Specializer<'_> {
    /// Name the instance `target` names under `iteration`, named by a
    /// direct call when `call`: `None` when it names no body nested in
    /// `template`'s region whose binders `iteration` binds, else whether
    /// it now names the instance of the generator without the body's
    /// unused arguments, whose call stops passing them.
    pub(super) fn region_reference(
        &mut self,
        ctx: &Context,
        template: &str,
        target: &mut SymbolRef,
        call: bool,
        iteration: &Bindings,
    ) -> Result<Option<bool>, MonoError> {
        let Some(generic) = self
            .region_binders_up_to(target, template)
            .filter(|binders| {
                !binders.is_empty()
                    && binders
                        .iter()
                        .all(|binder| iteration.values.contains_key(binder))
            })
            .and_then(|_| self.declarations.get(target.as_str()))
            .map(|declaration| declaration.argument_binders().next().is_some())
        else {
            return Ok(None);
        };
        if generic {
            let (bindings, arguments) = self.nested_bindings(ctx, target, iteration, false)?;
            *target = SymbolRef::new(self.nested_generator(ctx, target, bindings, &arguments)?);
            return Ok(Some(false));
        }
        let reduced = call
            && self
                .functions
                .get(target.as_str())
                .is_some_and(|header| !header.removed_args.is_empty());
        let (bindings, arguments) = self.nested_bindings(ctx, target, iteration, reduced)?;
        *target = SymbolRef::new(self.enqueue(ctx, target, bindings, arguments)?);
        Ok(Some(reduced))
    }

    /// The binders of the regions body `target` and each body it is nested
    /// in below `template` are declared in, when `template` encloses it: a
    /// body nested in a region body that was inlined into `template` is a
    /// generator over both regions' binders, as one nested in `template`'s
    /// own region is over that region's.
    fn region_binders_up_to(&self, target: &str, template: &str) -> Option<Vec<ParamRef>> {
        let mut binders = Vec::new();
        let mut link = self.declarations.get(target)?;
        loop {
            binders.extend(link.region_binders.iter().map(ParamDecl::binder));
            let enclosing = link.enclosing.as_deref()?;
            // A clone without unused arguments declares its generator's
            // nested bodies.
            if enclosing == mojito_symbol::symbol::removed_argument_generator(template) {
                return Some(binders);
            }
            link = self.declarations.get(enclosing)?;
        }
    }

    /// The iterators the loop binds under the bindings, in order, as
    /// upstream's `processComptimeForOp` steps them: from the iterable's
    /// `__iter__()`, each iterator `paramfor_has_next` accepts, and
    /// `paramfor_next_iter` gives the next, then the exhausted one, so the
    /// body is unrolled N+1 times and runs its stop arm on the last. The
    /// element is the body's own `paramfor_next_value` read.
    pub(super) fn trip_elements(
        &mut self,
        ctx: &Context,
        template: &str,
        binder: &ParamRef,
        source: &ComptimeSequence,
        bindings: &Bindings,
    ) -> Result<Vec<CtValue>, MonoError> {
        let mut iterator = self.evaluated(ctx, template, &source.initial, bindings)?;
        let mut iterators = Vec::new();
        // One set of bindings serves every step, its binder rebound to the
        // step's iterator.
        let mut stepping = bindings.clone();
        loop {
            stepping.bind_constant(binder.clone(), iterator.clone());
            match self.evaluated(ctx, template, &source.has_next, &stepping)? {
                CtValue::Bool(false) => {
                    iterators.push(iterator);
                    return Ok(iterators);
                }
                CtValue::Bool(true) => {}
                other => {
                    return Err(self.error(
                        Some(template),
                        format!("comptime for over `{binder}`: paramfor_has_next gave `{other}`"),
                    ));
                }
            }
            self.spend_unroll_fuel(template)?;
            let next = self.evaluated(ctx, template, &source.next_iter, &stepping)?;
            iterators.push(std::mem::replace(&mut iterator, next));
        }
    }

    /// Run an iteration's element application (`paramfor_next_value` over
    /// the iteration's iterator) once, so that every type and parameter
    /// expression of the iteration's clone reading the variable folds from
    /// its answer without substituting the instance again.
    pub(super) fn answer_element(
        &mut self,
        ctx: &Context,
        template: &str,
        element: &ParamExpr,
        iteration: &Bindings,
    ) -> Result<(), MonoError> {
        let outer = std::mem::take(&mut *self.applications.pending.borrow_mut());
        // Folding the element records its application as pending.
        let _ = eval_ct(ctx, element, iteration);
        let answered = self.answer_pending(ctx, template, iteration);
        self.applications.pending.borrow_mut().extend(outer);
        answered.map(drop)
    }

    /// The value of a loop header's expression under the bindings: the
    /// application it is, demanded and run, or its fold.
    fn evaluated(
        &mut self,
        ctx: &Context,
        template: &str,
        expression: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<CtValue, MonoError> {
        self.resolve_application(ctx, template, expression, bindings)?
            .map_or_else(|| eval_ct(ctx, expression, bindings).ok(), Some)
            .ok_or_else(|| {
                self.error(
                    Some(template),
                    format!("comptime for header `{expression}` is not decided by the instance"),
                )
            })
    }

    /// Spend one unit of compile-time fuel on one unrolled iteration.
    fn spend_unroll_fuel(&mut self, template: &str) -> Result<(), MonoError> {
        self.fuel = self.fuel.checked_sub(1).ok_or_else(|| {
            self.error(
                Some(template),
                "comptime for unrolling exceeded the compile-time fuel quota".to_string(),
            )
        })?;
        self.unroll_spent += 1;
        Ok(())
    }
}
