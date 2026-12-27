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
use mojito_dialect::hlcf::ops::ComptimeForSequence;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::param::value::spelled_value;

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
        let binders = self.region_binders_up_to(ctx, target, template)?;
        let bound = binders.is_some_and(|binders| {
            !binders.is_empty()
                && binders
                    .iter()
                    .all(|binder| iteration.values.contains_key(binder))
        });
        if !bound {
            return Ok(None);
        }
        if self.is_generic_function(ctx, target)? {
            let (bindings, arguments) = self.nested_bindings(ctx, target, iteration, false)?;
            *target = SymbolRef::new(self.nested_generator(ctx, target, bindings, &arguments));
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
    fn region_binders_up_to(
        &self,
        ctx: &Context,
        target: &str,
        template: &str,
    ) -> Result<Option<Vec<ParamRef>>, MonoError> {
        // A clone without unused arguments declares its generator's nested
        // bodies.
        let template = mojito_symbol::symbol::removed_argument_generator(template);
        let mut binders = Vec::new();
        let mut name = target;
        while let Some(callee) = self.struct_catalog.callee(ctx, name)? {
            let region = generator(ctx, callee.region_binders)?;
            let region = DeclaredParams::new(ctx, &region);
            binders.extend(region.params().iter().map(DeclaredParam::reference));
            let Some(enclosing) = callee.enclosing.as_deref() else {
                return Ok(None);
            };
            if enclosing == template {
                return Ok(Some(binders));
            }
            name = enclosing;
        }
        Ok(None)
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
        sequence: &ComptimeForSequence,
        bindings: &Bindings,
    ) -> Result<Vec<ParamKey>, MonoError> {
        let mut iterator = self.header_value(ctx, template, &sequence.initial, bindings)?;
        let mut iterators = Vec::new();
        // One set of bindings serves every step, its binder rebound to the
        // step's iterator.
        let mut stepping = bindings.clone();
        loop {
            stepping.values.insert(binder.clone(), iterator);
            let has_next = self.header_value(ctx, template, &sequence.has_next, &stepping)?;
            match has_next.get(ctx).node.as_constant() {
                Some(PayloadValue::Bool(false)) => {
                    iterators.push(iterator);
                    return Ok(iterators);
                }
                Some(PayloadValue::Bool(true)) => {}
                other => {
                    let gave = other.map_or_default(|other| spelled_value(ctx, other));
                    return Err(self.error(
                        Some(template),
                        format!("comptime for over `{binder}`: paramfor_has_next gave `{gave}`"),
                    ));
                }
            }
            self.spend_unroll_fuel(template)?;
            let next = self.header_value(ctx, template, &sequence.get_next_iter, &stepping)?;
            iterators.push(std::mem::replace(&mut iterator, next));
        }
    }

    /// Run an iteration's element application (`paramfor_next_value` over
    /// the iteration's iterator) once, so that every type and parameter
    /// of the iteration's clone reading the variable folds from
    /// its answer without substituting the instance again.
    pub(super) fn answer_element(
        &mut self,
        ctx: &Context,
        template: &str,
        element: ParamKey,
        iteration: &Bindings,
    ) -> Result<(), MonoError> {
        // An element the instance leaves open fails where the clone reads it.
        self.argument_value(ctx, template, element, iteration)
            .map(drop)
    }

    /// The value of a loop header's `expression` under the bindings, its
    /// applications run.
    fn header_value(
        &mut self,
        ctx: &Context,
        template: &str,
        expression: &ParamAttr,
        bindings: &Bindings,
    ) -> Result<ParamKey, MonoError> {
        self.evaluated(ctx, template, expression.0, bindings)?
            .and_then(|value| elaborated_constant(ctx, value))
            .ok_or_else(|| {
                self.error(
                    Some(template),
                    format!(
                        "comptime for header `{}` is not decided by the instance",
                        source(ctx, expression.0)
                    ),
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
