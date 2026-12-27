//! The elaborator's function values: a `kgen.param_constant` naming a
//! function, a `pop.global_constant` whose value holds function symbols,
//! and a `mojito.closure_make`, each naming the instance its symbol stands
//! for under the instance, as upstream's `processParamConstantOp`
//! (`Elaborator.cpp:649`) replaces each bound function symbol within a
//! value by its concrete function (`concretizeSymbolsWithin`, `:598`).
//!
//! Each is named by the shared specializer's code
//! ([`Specializer::name_constant`], and [`Specializer::name_callee`] for a
//! closure's callee), in this order at the one site: a body nested in a
//! `comptime for`'s region under the clone's iteration, then a body nested
//! in the instance's template under the instance, then a generic function's
//! value at its bracket's arguments, then a concrete body or a closed
//! value's symbols. A generic nested body names its generator under the
//! instance, where the pin's `#kgen.func.symbol` of a nested `def` leaves
//! its own binders open. Each instance a site names is a reference of the
//! instance, which is refused once that one is.
//!
//! Upstream has no nested body to name: its parser promotes a nested `def`
//! to a function of the module over its enclosing binders
//! (`promoteClosure`), whose value is its symbol's constant, not a closure
//! (R1431, R1947).
//!
//! [`Specializer::name_constant`]: crate::native::mono::Specializer::name_constant
//! [`Specializer::name_callee`]: crate::native::mono::Specializer::name_callee

use mojito_dialect::kgen::constant::{Constant, ParamConstantOp};
use mojito_dialect::mojito::aggregate::ClosureMakeOp;
use mojito_dialect::pliron::builtin::op_interfaces::OneResultInterface;
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::pliron::value::Value;
use mojito_dialect::pop::memory::GlobalConstantOp;

use super::{Construct, Instantiation};
use crate::native::mono::{Bindings, Closed, MonoError, NamedValue, Specializer};

impl Instantiation<'_, '_, '_, '_> {
    /// Set the closed `k` of `constant`, which names a function, as the
    /// value naming its instance under `bindings`, of its result's type.
    /// Whether it closed to a constant.
    pub(super) fn set_function_value(
        &mut self,
        constant: ParamConstantOp,
        k: &Constant,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let result = constant.get_result(self.ctx);
        let ty = result.get_type(self.ctx);
        let Some(k) = self.name_function_values(
            Some(result),
            "kgen.param_constant",
            |ctx, specializer, template| {
                specializer.name_constant(ctx, template, k, Some(ty), bindings)
            },
        )?
        else {
            return Ok(false);
        };
        constant.set_constant(self.ctx, k.retyped(self.ctx, ty));
        Ok(true)
    }

    /// The closed value `k` of a `pop.global_constant`, its function
    /// symbols naming their instances under `bindings`; `None` when it is
    /// refused.
    pub(super) fn name_global_value(
        &mut self,
        k: &Constant,
        bindings: &Bindings,
    ) -> Result<Option<Constant>, MonoError> {
        self.name_function_values(None, "pop.global_constant", |ctx, specializer, template| {
            specializer.name_constant(ctx, template, k, None, bindings)
        })
    }

    /// Name the instances the closed value of the `pop.global_constant`
    /// `global` names under `bindings` and set it back.
    pub(super) fn process_global_constant(
        &mut self,
        global: GlobalConstantOp,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let Some(k) = global.constant(self.ctx) else {
            return Ok(());
        };
        if let Some(k) = self.name_global_value(&k, bindings)? {
            let ty = global.get_result(self.ctx).get_type(self.ctx);
            let element = GlobalConstantOp::element(self.ctx, ty);
            global.set_constant(self.ctx, k.retyped(self.ctx, element));
        }
        Ok(())
    }

    /// Close the types of the `mojito.closure_make` `closure` under
    /// `bindings` and name its callee's instance: one a bracket binds at its
    /// arguments, which the closure then holds none of.
    pub(super) fn process_closure(
        &mut self,
        closure: ClosureMakeOp,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        self.process_attributes(closure.get_operation(), bindings)?;
        let Some(callee) = closure.callee(self.ctx) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "a `mojito.closure_make` without its callee".to_string(),
            );
            return Ok(());
        };
        let result = closure.get_result(self.ctx);
        if let Some(named) = self.name_function_values(
            Some(result),
            "mojito.closure_make",
            |ctx, specializer, template| specializer.name_callee(ctx, template, &callee, bindings),
        )? {
            closure.set_callee(self.ctx, named);
        }
        Ok(())
    }

    /// The function value of an `op` that `name` names by the shared
    /// specializer, given the instance's template, each instance it names
    /// recorded as a reference, and the body a call through `result` calls
    /// as its callable; `None` when a compile-time application its naming
    /// runs reaches a refused instance.
    fn name_function_values<T>(
        &mut self,
        result: Option<Value>,
        op: &str,
        name: impl Fn(&Context, &mut Specializer<'_>, &str) -> Result<Closed<NamedValue<T>>, MonoError>,
    ) -> Result<Option<T>, MonoError> {
        let template = self.template.clone();
        match self.answered(|ctx, specializer| name(ctx, specializer, &template))? {
            Ok(NamedValue {
                value,
                instances,
                callable,
            }) => {
                self.references.extend(instances);
                if let (Some(result), Some(callable)) = (result, callable) {
                    self.callables.insert(result, callable);
                }
                Ok(Some(value))
            }
            Err((construct, detail)) => {
                self.refuse(construct, format!("`{op}`: {detail}"));
                Ok(None)
            }
        }
    }
}
