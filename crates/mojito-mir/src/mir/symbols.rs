//! The rewrite of the references a MIR instruction holds
//! ([`replace_symbol_uses`]).

use crate::mir::{Const, MirBlock, MirInstr, instruction_regions_mut};
use mojito_types::symbol_ref::SymbolRef;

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
/// type, a compile-time value, or a declaration is not visited.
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
