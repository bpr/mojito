//! The core: the ops concrete MIR may hold, which every backend implements.
//!
//! Upstream's elaborator, its interpreter, and LLVM lowering see only the
//! KGEN, POP, and HLCF ops `LowerLIT` leaves (and `lit.try`, which
//! `LowerSemanticCF` keeps for the post-elaboration passes). Each row of
//! [`CORE_OPS`] is one op concrete MIR may hold: its mnemonic, the upstream
//! op it is, its effects, and its operand typing. Concrete verification
//! refuses an op with no row ([`instruction_row`]), or an operand its row's
//! typing refuses ([`lane_typing_violation`]), so a backend meeting an op
//! with no row reports a verifier bypass. The passes that ask what an op
//! does to memory read [`effects`]. A pure op's row names the [`Evaluator`]
//! that computes its lanes, which the dialects' folder (`crate::mir::fold`)
//! and the VM both call.
//!
//! Terminators are not rows: every `MirTerm` is HLCF's or `lit.try`'s.

use crate::mir::text::instruction_mnemonic;
use crate::mir::{Const, MirDeclarations, MirFunction, MirInstr, UseMode, lifetime_marker_values};
use mojito_ast::ast::InfixOp;
pub use mojito_ir::effects::{
    CORE_OPS, CoreOp, EffectRule, Effects, Evaluator, Typing, core_op, lane_type, var_use_effects,
};
use mojito_types::ct::CtValue;
use mojito_types::mlir::PopOp;
use mojito_types::types::{Ty, TyKind, storage_ty, trivially_register_passable_leaf};
use std::collections::HashMap;
use std::hash::BuildHasher;

/// The core row of `instruction`'s op, or `None`: an op concrete MIR may
/// not hold.
pub(crate) fn instruction_row(instruction: &MirInstr) -> Option<&'static CoreOp> {
    core_op(instruction_mnemonic(instruction))
}

/// What of `instruction`'s operands its row's [`Typing::Lanes`] refuses.
///
/// That is an operand that is not lanes of a scalar or SIMD storage type,
/// or `Bool` ([`lane_type`]), or a `binary` whose two operands are lanes
/// of different storage types, described with its type. `None` when the
/// instruction is well typed, or its row types it otherwise.
pub(crate) fn lane_typing_violation<S: BuildHasher>(
    instruction: &MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
) -> Option<String> {
    let Some(CoreOp {
        typing: Typing::Lanes,
        ..
    }) = instruction_row(instruction)
    else {
        return None;
    };
    let operands: &[crate::mir::Reg] = match instruction {
        MirInstr::BinOp { a, b, .. } => &[*a, *b],
        MirInstr::UnOp { a, .. } => std::slice::from_ref(a),
        _ => return None,
    };
    let types: Vec<&Ty> = operands
        .iter()
        .filter_map(|reg| reg_types.get(&reg.0))
        .collect();
    if let Some(ty) = types.iter().find(|ty| !lane_type(ty)) {
        return Some(format!("an operand of type {ty}, which is no lane type"));
    }
    match types.as_slice() {
        [left, right] if storage_ty(left) != storage_ty(right) => Some(format!(
            "operands of types {left} and {right}, which are lanes of different storage types"
        )),
        _ => None,
    }
}

/// What of `instruction`, an op of `function`, its row's
/// [`Typing::IdentityCopy`] refuses, described with its type.
///
/// That is a `var.use copy`, `value.copy`, or `variant.copy` naming no
/// constructor of a value or payload whose copy runs code
/// ([`MirDeclarations::copy_runs_no_code`]), as upstream calls the
/// `__copyinit__` of every value it does not copy bit for bit. `None` when
/// the copy is well typed, or its row types it otherwise.
pub(crate) fn copy_typing_violation(
    instruction: &MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Option<String> {
    let ty = match instruction {
        MirInstr::UseVar {
            var,
            mode: UseMode::Copy,
            constructor: None,
            ..
        } => function.var_tys.get(var)?,
        MirInstr::CopyValue {
            value,
            constructor: None,
            ..
        } => function.reg_types.get(&value.0)?,
        MirInstr::VariantCopy {
            variant,
            index,
            constructor: None,
            ..
        } => match function.reg_types.get(&variant.0)?.kind() {
            TyKind::Variant(alternatives) => crate::mir::variant_payload_ty(alternatives, index)?,
            _ => return None,
        },
        _ => return None,
    };
    (!declarations.copy_runs_no_code(ty))
        .then(|| format!("a value of type {ty}, whose copy runs code it names no constructor for"))
}

/// What `instruction` may do besides computing its results, by its row's
/// [`EffectRule`] over its operands' types; [`Effects::ANY`] for an op
/// with no row.
pub fn effects<S: BuildHasher>(instruction: &MirInstr, reg_types: &HashMap<u32, Ty, S>) -> Effects {
    let Some(row) = instruction_row(instruction) else {
        return Effects::ANY;
    };
    match row.effects {
        EffectRule::Fixed(effects) => effects,
        EffectRule::FieldRead => match instruction {
            MirInstr::GetField { base, .. }
                if reg_types
                    .get(&base.0)
                    .is_some_and(|ty| !matches!(ty.kind(), TyKind::Ref(_))) =>
            {
                Effects::PURE
            }
            _ => Effects::READS,
        },
        EffectRule::Operator => match instruction {
            MirInstr::BinOp {
                op,
                a,
                b,
                resolved: None,
                raises: None,
                ..
            } if built_in(&[*a, *b], reg_types) => {
                if binary_never_traps(*op) {
                    Effects::PURE
                } else {
                    Effects::MAY_TRAP
                }
            }
            MirInstr::UnOp {
                a, raises: None, ..
            } if built_in(&[*a], reg_types) => Effects::PURE,
            _ => Effects::ANY,
        },
        EffectRule::Pop => match instruction {
            MirInstr::Pop {
                op: PopOp::Div | PopOp::Rem,
                ..
            } => Effects::MAY_TRAP,
            _ => Effects::PURE,
        },
        EffectRule::Intrinsic => match instruction {
            MirInstr::CallLlvmIntrinsic {
                has_side_effect: Const::Value(CtValue::Bool(false)),
                ..
            } => Effects::MAY_TRAP,
            _ => Effects::ANY,
        },
        EffectRule::VarUse => match instruction {
            MirInstr::UseVar { mode, .. } => var_use_effects(*mode),
            _ => Effects::READS,
        },
        EffectRule::Constructor(effects) => {
            if constructor(instruction) {
                effects.with(Effects::CALLS)
            } else {
                effects
            }
        }
        EffectRule::Markers(effects) => {
            if lifetime_marker_values(instruction).is_some_and(<[_]>::is_empty) {
                Effects::PURE
            } else {
                effects
            }
        }
    }
}

/// Whether every one of `regs` has a built-in scalar or SIMD type, or is
/// lanes ([`lane_type`]: `Bool` is a declared struct of one `i1`), so an
/// operator over them is the backend's own arithmetic or comparison
/// rather than a call of an operator method.
fn built_in<S: BuildHasher>(regs: &[crate::mir::Reg], reg_types: &HashMap<u32, Ty, S>) -> bool {
    regs.iter().all(|reg| {
        reg_types
            .get(&reg.0)
            .is_some_and(|ty| lane_type(ty) || trivially_register_passable_leaf(ty.kind()))
    })
}

/// Whether a built-in binary `op` is defined on every operand: a division,
/// a remainder, and a membership test are not.
const fn binary_never_traps(op: InfixOp) -> bool {
    matches!(
        op,
        InfixOp::Add
            | InfixOp::Sub
            | InfixOp::Mul
            | InfixOp::Shl
            | InfixOp::Shr
            | InfixOp::BitAnd
            | InfixOp::BitOr
            | InfixOp::BitXor
            | InfixOp::Eq
            | InfixOp::Ne
            | InfixOp::Lt
            | InfixOp::Gt
            | InfixOp::Le
            | InfixOp::Ge
    )
}

/// Whether `instruction` names the constructor it runs.
const fn constructor(instruction: &MirInstr) -> bool {
    matches!(
        instruction,
        MirInstr::CopyValue {
            constructor: Some(_),
            ..
        } | MirInstr::MakeVariant {
            constructor: Some(_),
            ..
        } | MirInstr::VariantCopy {
            constructor: Some(_),
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(types: [Ty; 2]) -> (MirInstr, HashMap<u32, Ty>) {
        let instruction = MirInstr::BinOp {
            op: InfixOp::Add,
            dest: crate::mir::Reg(2),
            a: crate::mir::Reg(0),
            b: crate::mir::Reg(1),
            resolved: None,
            raises: None,
            refined_bound: None,
            fastmath: None,
        };
        let [left, right] = types;
        (instruction, HashMap::from([(0, left), (1, right)]))
    }

    #[test]
    fn binary_takes_lanes_of_one_storage_type() {
        for types in [
            [Ty::int(), Ty::int()],
            [Ty::int(), storage_ty(&Ty::int())],
            [Ty::bool(), Ty::bool()],
        ] {
            let (instruction, reg_types) = add(types);
            assert_eq!(lane_typing_violation(&instruction, &reg_types), None);
        }
    }

    #[test]
    fn an_operator_over_bool_is_pure() {
        let (instruction, reg_types) = add([Ty::bool(), Ty::bool()]);
        assert_eq!(effects(&instruction, &reg_types), Effects::PURE);
        let not = MirInstr::UnOp {
            op: mojito_ast::ast::PrefixOp::Not,
            dest: crate::mir::Reg(2),
            a: crate::mir::Reg(0),
            raises: None,
        };
        assert_eq!(effects(&not, &reg_types), Effects::PURE);
    }

    #[test]
    fn binary_over_a_pointer_or_mixed_lanes_is_refused() {
        let pointer = Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::GENERIC);
        for types in [
            [pointer, storage_ty(&Ty::int())],
            [Ty::int(), Ty::float64()],
        ] {
            let (instruction, reg_types) = add(types);
            assert!(lane_typing_violation(&instruction, &reg_types).is_some());
        }
    }

    fn copy_of(ty: Ty, constructor: Option<&str>) -> Option<String> {
        let instruction = MirInstr::CopyValue {
            dest: crate::mir::Reg(1),
            value: crate::mir::Reg(0),
            constructor: constructor.map(mojito_types::symbol_ref::SymbolRef::new),
        };
        let function = MirFunction {
            reg_types: HashMap::from([(0, ty.clone()), (1, ty)]),
            ..MirFunction::default()
        };
        copy_typing_violation(&instruction, &function, &MirDeclarations::default())
    }

    #[test]
    fn a_copy_naming_no_constructor_is_a_bit_copy() {
        let thin = TyKind::Func(Box::new(mojito_types::types::FuncTy {
            environment: mojito_types::origin::CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
            required: Vec::new(),
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: Vec::new(),
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
            defaults: None,
        }))
        .into();
        let lanes = TyKind::Tuple(vec![Ty::int(), Ty::new(TyKind::KgenString)]).into();
        for ty in [Ty::int(), Ty::new(TyKind::KgenString), thin, lanes] {
            assert_eq!(copy_of(ty, None), None);
        }
    }

    #[test]
    fn a_copy_that_runs_code_names_its_constructor() {
        let noisy = Ty::new(TyKind::Struct(
            mojito_types::symbol_ref::SymbolRef::new("Noisy"),
            Vec::new(),
        ));
        assert!(copy_of(noisy.clone(), None).is_some());
        assert!(copy_of(TyKind::Tuple(vec![noisy.clone()]).into(), None).is_some());
        assert_eq!(copy_of(noisy.clone(), Some("Noisy.__copyinit__")), None);
        assert!(copy_of(TyKind::Variant(vec![Ty::int(), noisy]).into(), None).is_some());
    }

    #[test]
    fn the_lowered_memory_ops_have_upstreams_effects() {
        let types = HashMap::new();
        let allocation = effects(
            &MirInstr::StackAllocation {
                dest: crate::mir::Reg(0),
                name: None,
            },
            &types,
        );
        assert!(!allocation.free_of_effects());
        assert!(allocation.writes_nothing());
        let load = MirInstr::PopLoad {
            dest: crate::mir::Reg(1),
            pointer: crate::mir::Reg(0),
        };
        assert!(effects(&load, &types).writes_nothing());
        assert!(!effects(&load, &types).free_of_effects());
        let store = MirInstr::PopStore {
            value: crate::mir::Reg(1),
            pointer: crate::mir::Reg(0),
        };
        assert!(!effects(&store, &types).writes_nothing());
        let start = effects(
            &MirInstr::StackAllocLifetimeStart {
                values: vec![crate::mir::Reg(0)],
            },
            &types,
        );
        assert!(!start.free_of_effects() && start.writes_nothing());
        let end = effects(
            &MirInstr::StackAllocLifetimeEnd {
                values: vec![crate::mir::Reg(0)],
            },
            &types,
        );
        assert!(!end.free_of_effects() && !end.writes_nothing());
        let empty = [
            MirInstr::StackAllocLifetimeStart { values: Vec::new() },
            MirInstr::StackAllocLifetimeEnd { values: Vec::new() },
        ];
        for marker in empty {
            assert!(effects(&marker, &types).free_of_effects());
        }
        let geps = [
            MirInstr::StructGep {
                dest: crate::mir::Reg(1),
                container: crate::mir::Reg(0),
                index: mojito_types::types::FieldIndex::Known(0),
            },
            MirInstr::VariantBitcast {
                dest: crate::mir::Reg(1),
                variant: crate::mir::Reg(0),
                index: mojito_types::types::VariantIndex::Known(0),
            },
            MirInstr::VariantDiscrGep {
                dest: crate::mir::Reg(1),
                variant: crate::mir::Reg(0),
            },
        ];
        for gep in geps {
            assert!(effects(&gep, &types).speculatable());
        }
    }

    #[test]
    fn pointer_offset_is_speculatable() {
        let offset = |op| MirInstr::Pop {
            dest: crate::mir::Reg(2),
            op,
            operands: vec![crate::mir::Reg(0), crate::mir::Reg(1)],
            fastmath: None,
        };
        let types = HashMap::new();
        let effects_of = |op| effects(&offset(op), &types);
        assert!(effects_of(PopOp::Offset).speculatable());
        assert!(!effects_of(PopOp::Div).speculatable());
        assert!(effects_of(PopOp::Max).speculatable());
    }

    #[test]
    fn struct_create_is_pure() {
        let instruction = MirInstr::MakeStruct {
            dest: crate::mir::Reg(0),
            fields: Vec::new(),
        };
        assert!(effects(&instruction, &HashMap::new()).speculatable());
    }
}
