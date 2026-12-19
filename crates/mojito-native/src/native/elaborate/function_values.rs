//! The elaborator's function values: a `kgen.param_constant` naming a
//! function, a `pop.global_constant` whose value holds function symbols,
//! and a `mojito.closure_make`, each naming the instance its symbol stands
//! for under the instance, as upstream's `processParamConstantOp`
//! (`Elaborator.cpp:649`) replaces each bound function symbol within a
//! value by its concrete function (`concretizeSymbolsWithin`, `:598`).
//!
//! Each is named by the shared specializer's code
//! ([`Specializer::name_value`]), in this order at the one site: a body
//! nested in a `comptime for`'s region under the clone's iteration, then a
//! body nested in the instance's template under the instance, then a
//! generic function's value at its bracket's arguments, then a concrete
//! body or a closed value's symbols. A generic nested body names its
//! generator under the instance, where the pin's `#kgen.func.symbol` of a
//! nested `def` leaves its own binders open. Each instance a site names is
//! a reference of the instance, which is refused once that one is.
//!
//! Upstream has no nested body to name: its parser promotes a nested `def`
//! to a function of the module over its enclosing binders
//! (`promoteClosure`), whose value is its symbol's constant, not a closure
//! (R1431, R1947).
//!
//! [`Specializer::name_value`]: crate::native::mono::Specializer::name_value

use std::collections::HashMap;

use mojito_dialect::kgen::call::FuncSymbolAttr;
use mojito_dialect::kgen::constant::{Constant, ParamConstantOp, export_constant, import_constant};
use mojito_dialect::mojito::aggregate::ClosureMakeOp;
use mojito_dialect::pliron::builtin::op_interfaces::OneResultInterface;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::pliron::value::Value;
use mojito_dialect::pop::memory::GlobalConstantOp;
use mojito_dialect::types::{export_ty_args, export_type};
use mojito_mir::mir::{Const, MirInstr, Reg};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::Ty;

use super::{Construct, Instantiation};
use crate::native::mono::{Bindings, MonoError, NamedValue};

impl Instantiation<'_, '_, '_, '_> {
    /// Set the closed `k` of `constant`, which names a function, as the
    /// value naming its instance under `bindings`, its result retyped by
    /// it. Whether it closed to a constant.
    pub(super) fn set_function_value(
        &mut self,
        constant: ParamConstantOp,
        k: Const,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let result = constant.get_result(self.ctx);
        let instruction = MirInstr::Const { dest: Reg(0), k };
        let Some(MirInstr::Const { k, .. }) =
            self.name_function_values(&instruction, Some(result), bindings, "kgen.param_constant")?
        else {
            return Ok(false);
        };
        match import_constant(self.ctx, &k, result.get_type(self.ctx)) {
            Ok(closed) => {
                let retyped = closed.value.ty(self.ctx);
                constant.set_constant(self.ctx, closed);
                result.set_type(self.ctx, retyped);
                Ok(true)
            }
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(
                    Construct::ParameterConstant,
                    format!("`kgen.param_constant` naming `{k:?}`: {detail}"),
                );
                Ok(false)
            }
        }
    }

    /// The closed value `k` of a `pop.global_constant`, its function
    /// symbols naming their instances under `bindings`; `None` when it is
    /// refused.
    pub(super) fn name_global_value(
        &mut self,
        k: Const,
        bindings: &Bindings,
    ) -> Result<Option<Const>, MonoError> {
        let instruction = MirInstr::GlobalConstant {
            dest: Reg(0),
            value: k,
        };
        Ok(
            match self.name_function_values(&instruction, None, bindings, "pop.global_constant")? {
                Some(MirInstr::GlobalConstant { value, .. }) => Some(value),
                _ => None,
            },
        )
    }

    /// Name the instances the closed value of the `pop.global_constant`
    /// `global` names under `bindings` and set it back.
    pub(super) fn process_global_constant(
        &mut self,
        global: GlobalConstantOp,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let Some(k) = global
            .constant(self.ctx)
            .and_then(|constant| export_global(self, &constant))
        else {
            return Ok(());
        };
        let Some(k) = self.name_global_value(k, bindings)? else {
            return Ok(());
        };
        let ty = global.get_result(self.ctx).get_type(self.ctx);
        match GlobalConstantOp::import_value(self.ctx, &k, ty) {
            Ok(value) => global.set_constant(self.ctx, value),
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`pop.global_constant` naming `{k:?}`: {detail}"),
                );
            }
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
        let arguments = match export_ty_args(self.ctx, self.params, &callee.arguments) {
            Ok(arguments) => arguments,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        let instruction = MirInstr::MakeClosure {
            dest: Reg(0),
            function: SymbolRef::new(&callee.symbol),
            captures: Vec::new(),
            captured: Vec::new(),
            arguments,
        };
        let result = closure.get_result(self.ctx);
        if let Some(MirInstr::MakeClosure {
            function,
            arguments,
            ..
        }) =
            self.name_function_values(&instruction, Some(result), bindings, "mojito.closure_make")?
        {
            closure.set_callee(
                self.ctx,
                FuncSymbolAttr {
                    symbol: function.to_string(),
                    arguments: if arguments.is_empty() {
                        Vec::new()
                    } else {
                        callee.arguments
                    },
                    signature: callee.signature,
                },
            );
        }
        Ok(())
    }

    /// `instruction`, the function value an `op` stands for, its result
    /// typed by `result`'s closed type, with each instance it names under
    /// `bindings` named ([`Specializer::name_value`]) and recorded as a
    /// reference, and the body a call through `result` calls recorded as
    /// its callable; `None` when a compile-time application its naming runs
    /// reaches a refused instance.
    ///
    /// [`Specializer::name_value`]: crate::native::mono::Specializer::name_value
    fn name_function_values(
        &mut self,
        instruction: &MirInstr,
        result: Option<Value>,
        bindings: &Bindings,
        op: &str,
    ) -> Result<Option<MirInstr>, MonoError> {
        let reg_types: HashMap<u32, Ty> = result
            .and_then(|result| export_type(self.ctx, self.params, result.get_type(self.ctx)).ok())
            .map_or_default(|ty| HashMap::from([(0, ty)]));
        let template = self.template.clone();
        match self.answered(|specializer| {
            specializer.name_value(&template, instruction, &reg_types, bindings)
        })? {
            Ok(NamedValue {
                instruction,
                instances,
                callable,
            }) => {
                self.references.extend(instances);
                if let (Some(result), Some(callable)) = (result, callable) {
                    self.callables.insert(result, callable);
                }
                Ok(Some(instruction))
            }
            Err((construct, detail)) => {
                self.refuse(construct, format!("`{op}`: {detail}"));
                Ok(None)
            }
        }
    }
}

/// The value `constant` holds, exported under the instance's context.
fn export_global(
    instantiation: &Instantiation<'_, '_, '_, '_>,
    constant: &Constant,
) -> Option<Const> {
    export_constant(instantiation.ctx, instantiation.params, constant).ok()
}
