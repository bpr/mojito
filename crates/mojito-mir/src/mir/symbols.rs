//! The symbol uses of MIR bodies ([`function_uses`]) and the rewrite of
//! the references an instruction holds ([`replace_symbol_uses`]), over
//! [`SymbolTable`]'s structural walk.

use crate::mir::{Const, MirBlock, MirFunction, MirInstr, instruction_regions_mut};
use mojito_types::symbol_ref::SymbolRef;

pub use mojito_ir::symbol_table::SymbolTable;

/// The symbols the body `function` names: in its instructions and
/// terminators, and in the types of its slots and registers. Its
/// signature is its declaration's, whose [`SymbolTable::uses`] name the rest.
pub fn function_uses<'t>(table: &mut SymbolTable<'t>, function: &MirFunction) -> Vec<&'t str> {
    let MirFunction {
        body: blocks,
        var_tys,
        reg_types,
        // Counts, local spellings, conventions, and locations name no
        // symbol.
        n_regs: _,
        n_vars: _,
        var_names: _,
        n_params: _,
        entry_regs: _,
        ref_bindings: _,
        error_slot: _,
        spans: _,
        // The function's own binders name no symbol.
        removed_params: _,
        callee_removed_params: _,
        callee_removed_args: _,
        removed_args: _,
        lowered_calls: _,
        fresh_splices: _,
    } = function;
    let mut uses = table.uses(blocks);
    function_list_uses(table, blocks, &mut uses);
    for ty in var_tys.values().chain(reg_types.values()) {
        uses.extend(table.type_uses(ty));
    }
    uses
}

/// Rewrite, through `replace`, every symbol reference an instruction of
/// `blocks`, in its regions too, holds itself.
///
/// Those are a call's callee, a selected method, operator, subscript, or
/// iterator target, a closure's function and its captures' constructors
/// and destructors, a function constant, a loop's preparation calls, a
/// lifecycle site's member (a variant payload's, a storage destroy's, and
/// a result adapter's included), and a slice bound read's constructors:
/// MLIR's `SymbolTable::replaceAllSymbolUses`
/// over the references an operation holds directly. One inside a
/// type, a compile-time value, or a declaration is not visited, so a
/// client that must reach every use of a symbol counts the references this
/// reaches against [`function_uses`].
pub fn replace_symbol_uses(block: &mut MirBlock, replace: &mut dyn FnMut(&mut SymbolRef)) {
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::Call { func, .. } => replace(&mut func.0),
            MirInstr::MakeClosure { function, .. } => replace(function),
            MirInstr::Const {
                k: Const::Function(function) | Const::FunctionInstance { function, .. },
                ..
            } => replace(function),
            MirInstr::BinOp {
                resolved: Some(target),
                ..
            }
            | MirInstr::CallIndirect {
                resolved: Some(target),
                ..
            } => replace(target),
            MirInstr::MethodCall {
                resolved,
                result_adapter,
                ..
            } => {
                resolved.iter_mut().for_each(&mut *replace);
                result_adapter
                    .iter_mut()
                    .filter_map(|adapter| adapter.constructor.as_mut())
                    .for_each(&mut *replace);
            }
            MirInstr::CallParam {
                callee,
                result_adapter,
                ..
            } => {
                replace(&mut callee.requirement);
                result_adapter
                    .iter_mut()
                    .filter_map(|adapter| adapter.constructor.as_mut())
                    .for_each(&mut *replace);
            }
            MirInstr::Index {
                call: Some(call), ..
            }
            | MirInstr::MultiIndex {
                call: Some(call), ..
            }
            | MirInstr::MultiSet { call, .. } => replace(&mut call.target),
            MirInstr::DropVar {
                destructor: Some(target),
                ..
            }
            | MirInstr::Drop {
                destructor: Some(target),
                ..
            }
            | MirInstr::DropPlace {
                destructor: Some(target),
                ..
            }
            | MirInstr::UseVar {
                constructor: Some(target),
                ..
            }
            | MirInstr::CopyValue {
                constructor: Some(target),
                ..
            }
            | MirInstr::MoveValue {
                constructor: Some(target),
                ..
            }
            | MirInstr::MakeVariant {
                constructor: Some(target),
                ..
            }
            | MirInstr::VariantCopy {
                constructor: Some(target),
                ..
            }
            | MirInstr::PointerStorageDestroy {
                destructor: Some(target),
                ..
            } => replace(target),
            _ => {}
        }
        for region in instruction_regions_mut(instruction) {
            replace_symbol_uses(region, replace);
        }
    }
}

/// The functions the closed constants of `block`, its regions
/// included, hold: a constant aggregate's leaf, and a static array of a
/// function type (a pack of callables' values, a `pop.global_constant`
/// over its `#pop.variadic_to_array`), holds each function's symbol,
/// upstream's `#kgen.symbol.constant` element, which a closed
/// compile-time value spells as its name.
fn function_list_uses<'t>(table: &SymbolTable<'t>, block: &MirBlock, uses: &mut Vec<&'t str>) {
    for instruction in &block.instrs {
        // A closed constant holding a function (a frozen
        // `OptionalReg` of one, a static array of them) names it as its
        // symbol constant.
        if let MirInstr::Const {
            k: Const::Value(value),
            ..
        }
        | MirInstr::GlobalConstant {
            value: Const::Value(value),
            ..
        } = &**instruction
        {
            uses.extend(table.closed_function_uses(value));
        }
        for region in crate::mir::instruction_regions(instruction) {
            function_list_uses(table, region, uses);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SymbolTable, function_uses};
    use crate::mir::{
        Const, FuncRef, MirBlock, MirFunction, MirHandler, MirInstr, MirTerm, Reg, TryLabel,
    };
    use mojito_types::param_expr::{ParamId, ParamRef};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{Ty, TyKind};
    use std::collections::HashSet;

    fn body(instrs: Vec<MirInstr>) -> MirFunction {
        MirFunction {
            body: MirBlock {
                instrs: crate::mir::unlocated(instrs),
                term: MirTerm::Return(None),
            },
            ..MirFunction::default()
        }
    }

    fn call(name: &str) -> MirInstr {
        MirInstr::Call {
            dest: Reg(0),
            func: FuncRef::named(name),
            raises: None,
            args: Vec::new(),
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        }
    }

    #[test]
    fn calls_closures_and_function_constants_are_uses() {
        let mut table = SymbolTable::new(["f", "g", "h", "unused"]);
        let function = body(vec![
            call("f"),
            MirInstr::MakeClosure {
                dest: Reg(1),
                function: SymbolRef::new("g".to_string()),
                captured: Vec::new(),
                captures: Vec::new(),
                arguments: Vec::new(),
            },
            MirInstr::Const {
                dest: Reg(2),
                k: Const::Function(SymbolRef::new("h".to_string())),
            },
            call("not_in_the_table"),
        ]);
        let uses: HashSet<_> = function_uses(&mut table, &function).into_iter().collect();
        assert_eq!(uses, HashSet::from(["f", "g", "h"]));
    }

    #[test]
    fn a_literal_local_or_binder_spelling_a_symbol_is_not_a_use() {
        let mut table = SymbolTable::new(["f", "h", "k"]);
        let mut function = body(vec![
            MirInstr::Const {
                dest: Reg(1),
                k: Const::Str("f".to_string()),
            },
            call("not_in_the_table"),
        ]);
        function.var_names.push("h".to_string());
        function.var_tys.insert(
            0,
            Ty::new(TyKind::Param {
                binder: ParamRef {
                    id: ParamId::new("k", 0),
                    name: "T".into(),
                },
                bounds: Vec::new(),
                callable_bound: None,
                trait_param: None,
            }),
        );
        assert_eq!(function_uses(&mut table, &function), Vec::<&str>::new());
    }

    #[test]
    fn a_struct_named_only_in_a_try_handler_register_type_is_a_use() {
        let mut table = SymbolTable::new(["Box", "Other"]);
        let mut function = body(vec![MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: Box::new(MirBlock {
                instrs: Vec::new(),
                term: MirTerm::TryYield(Vec::new()),
            }),
            handlers: vec![MirHandler {
                error: None,
                args: Vec::new(),
                block: MirBlock {
                    instrs: vec![
                        MirInstr::CallParam {
                            dest: Reg(0),
                            callee: Box::new(crate::mir::MirWitness {
                                ty: Ty::new(TyKind::Struct(SymbolRef::new("Box"), Vec::new())),
                                trait_name: "Defaultable".to_string(),
                                requirement: SymbolRef::new("__trait_dispatch.__init__$ov$"),
                            }),
                            recv: None,
                            raises: None,
                            reference_result: None,
                            result_adapter: None,
                            args: Vec::new(),
                            recv_writes: false,
                            receiver_convention: None,
                            capture_accesses: Vec::new(),
                            param_arg_regs: Vec::new(),
                            param_decls: Vec::new(),
                            instantiated_args: Vec::new(),
                            spread: None,
                        }
                        .into(),
                    ],
                    term: MirTerm::TryYield(Vec::new()),
                },
            }],
            else_args: Vec::new(),
            orelse: None,
            finally: None,
        }]);
        function.n_regs = 1;
        assert_eq!(function_uses(&mut table, &function), vec!["Box"]);
    }
}
