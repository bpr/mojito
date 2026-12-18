//! The core: the ops concrete MIR may hold, which every backend implements.
//!
//! Upstream's elaborator, its interpreter, and LLVM lowering see only the
//! KGEN, POP, and HLCF ops `LowerLIT` leaves (and `lit.try`, which
//! `LowerSemanticCF` keeps for the post-elaboration passes). Each row of
//! [`CORE_OPS`] is one op concrete MIR may hold: its mnemonic, the upstream
//! op it is, its effects, and its operand typing. Concrete verification
//! refuses an op with no row ([`instruction_row`]), or an operand its row's
//! typing refuses ([`lane_typing_violation`]), so a backend meeting an op
//! with no row reports a verifier bypass ([`verifier_bypass`]). The passes
//! that ask what an op does to memory read
//! [`effects`]. A pure op's row names the [`Evaluator`] that computes its
//! lanes, which the folder ([`MirInstr::folded_constant`]) and the VM both
//! call.
//!
//! Terminators are not rows: every `MirTerm` is HLCF's or `lit.try`'s.

use crate::mir::text::instruction_mnemonic;
use crate::mir::{Const, MirDeclarations, MirFunction, MirInstr, UseMode, lifetime_marker_values};
use mojito_ast::ast::InfixOp;
use mojito_types::ct::CtValue;
use mojito_types::mlir::PopOp;
use mojito_types::types::{Ty, TyKind, storage_ty, trivially_register_passable_leaf};
use std::collections::HashMap;
use std::hash::BuildHasher;

/// What an op may do besides computing its results from its operands, as
/// MLIR's `MemoryEffectOpInterface` and speculatability declare it.
///
/// [`Effects::PURE`] is none of them: the op reads only its operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects(u8);

impl Effects {
    /// Reads only its operands, and cannot trap.
    pub const PURE: Self = Self(0);
    /// Reads storage, or through a reference.
    pub const READS: Self = Self(1);
    /// Writes storage, or ends a slot's value.
    pub const WRITES: Self = Self(2);
    /// May trap on some operands, so it is not speculatable.
    pub const MAY_TRAP: Self = Self(4);
    /// Runs a callee, which may read, write, and trap.
    pub const CALLS: Self = Self(8);
    /// Allocates fresh storage, so two such ops are never one: MLIR's
    /// `MemAlloc`. An unused allocation is still dead.
    pub const ALLOCATES: Self = Self(16);
    /// Ends the lifetime of the value its storage holds, so no read
    /// before it holds after it: MLIR's `MemFree`.
    pub const FREES: Self = Self(32);
    /// Whatever an op may do: an op with no row, or one holding regions.
    pub const ANY: Self = Self(63);

    /// Both sets of effects.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every effect of `other` is one of these.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether the op reads nothing but its operands, writes nothing,
    /// calls nothing, allocates nothing, and frees nothing, so a
    /// dominating identical op computes its value. It may still trap: the
    /// dominating one traps first.
    pub const fn free_of_effects(self) -> bool {
        self.0
            & (Self::READS.0 | Self::WRITES.0 | Self::CALLS.0 | Self::ALLOCATES.0 | Self::FREES.0)
            == 0
    }

    /// Whether the op is free of effects and cannot trap, so it may run
    /// where the program would not run it: MLIR's `isPure`.
    pub const fn speculatable(self) -> bool {
        self.0 == 0
    }

    /// Whether a value read before the op still holds after it.
    pub const fn writes_nothing(self) -> bool {
        self.0 & (Self::WRITES.0 | Self::CALLS.0 | Self::FREES.0) == 0
    }
}

/// How an op's effects follow from its operands and attributes.
#[derive(Clone, Copy, Debug)]
pub enum EffectRule {
    /// The same effects for every instance.
    Fixed(Effects),
    /// `field.get`: pure of a value, a read through a reference.
    FieldRead,
    /// `binary` and `unary`: pure over built-in scalar or SIMD operands
    /// with no operator method, where a binary op other than the ones
    /// `binary_never_traps` lists may trap; a call otherwise.
    Operator,
    /// `pop`: pure, where a division or remainder may trap. `pop.offset`
    /// is pure address arithmetic, as upstream's GEP is: the access through
    /// its result checks the pointer.
    Pop,
    /// `llvm.intrinsic`: pure but trapping when declared without side
    /// effects, as MLIR reads `pop.call_llvm_intrinsic`'s
    /// `hasSideEffects`; anything otherwise.
    Intrinsic,
    /// `var.use`: a copy or a borrow reads the slot, and a move or forward
    /// also ends it. A copy naming its `__copyinit__` reads its source, which
    /// the constructor takes `read`.
    VarUse,
    /// An op that may name a constructor: these effects without one, and a
    /// call besides with one.
    Constructor(Effects),
    /// A lifetime marker: these effects on each allocation it names, and
    /// none when it names none, as upstream's `getEffects` adds one per
    /// operand.
    Markers(Effects),
}

/// What an op's operands and result must be in concrete MIR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typing {
    /// The shared structural verifier's rule for the op.
    Structural,
    /// Lanes of one scalar or SIMD storage type, or `Bool`.
    Lanes,
    /// A program function's operands in its call layout.
    Callee,
    /// The identity on a type whose copy is a bit copy, unless the op names
    /// its constructor.
    IdentityCopy,
}

/// The `mojito_types::mlir` evaluator that computes a pure op's lanes, the
/// one the folder ([`MirInstr::folded_constant`]) and the VM both call, as
/// upstream's folder is its interpreter's semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evaluator {
    /// [`mojito_types::mlir::binary_lane`].
    Binary,
    /// [`mojito_types::mlir::unary_lane`].
    Unary,
    /// [`mojito_types::mlir::cast_lane`].
    Cast,
    /// [`mojito_types::mlir::splat_lane`].
    Splat,
}

/// One op concrete MIR may hold.
#[derive(Clone, Copy, Debug)]
pub struct CoreOp {
    pub mnemonic: &'static str,
    /// The upstream op it is, after `LowerLIT`.
    pub upstream: &'static str,
    pub effects: EffectRule,
    pub typing: Typing,
    /// The evaluator computing its lanes, for a pure lane op.
    pub evaluator: Option<Evaluator>,
}

impl CoreOp {
    /// This row, its lanes computed by `evaluator`.
    const fn evaluated(self, evaluator: Evaluator) -> Self {
        Self {
            evaluator: Some(evaluator),
            ..self
        }
    }
}

/// The ops concrete MIR may hold, sorted by mnemonic.
pub static CORE_OPS: &[CoreOp] = &[
    core(
        "array.create",
        "pop.array.create",
        pure(),
        Typing::Structural,
    ),
    core("array.gep", "pop.array.gep", trapping(), Typing::Structural),
    core("array.get", "pop.array.get", trapping(), Typing::Structural),
    core(
        "array.repeat",
        "pop.array.repeat",
        pure(),
        Typing::Structural,
    ),
    core(
        "array.replace",
        "pop.array.replace",
        trapping(),
        Typing::Structural,
    ),
    core(
        "atomic",
        "pop.atomic.rmw, pop.atomic.cmpxchg, pop.fence, or an atomic pop.load or pop.store",
        fixed(Effects::READS.with(Effects::WRITES)),
        Typing::Structural,
    ),
    core(
        "binary",
        "the pop op of SIMD's operator body (pop.add, pop.cmp, ...)",
        EffectRule::Operator,
        Typing::Lanes,
    )
    .evaluated(Evaluator::Binary),
    core(
        "builtin.cast",
        "pop.cast_to_builtin or pop.cast_from_builtin",
        pure(),
        Typing::Structural,
    ),
    core("call", "kgen.call", fixed(Effects::ANY), Typing::Callee),
    core(
        "call.indirect",
        "kgen.call_indirect",
        fixed(Effects::ANY),
        Typing::Callee,
    ),
    core(
        "closure.make",
        "kgen.struct.create of the captured places' addresses",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core("const", "kgen.param.constant", pure(), Typing::Structural),
    core(
        "external_call",
        "pop.external_call",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    core(
        "field.get",
        "kgen.struct.extract, or a pop.load of a kgen.struct.gep",
        EffectRule::FieldRead,
        Typing::Structural,
    ),
    core("if", "hlcf.if", fixed(Effects::ANY), Typing::Structural),
    // Upstream's op declares no memory effects, so MLIR reads it as having
    // any: no pass erases, merges, or moves it.
    core(
        "is_run_in_comptime_interpreter",
        "kgen.is_run_in_comptime_interpreter",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    // Its value is its call-site chain, which the register's span holds
    // and an op's key omits, so it is not merged as a pure op is.
    core(
        "kgen.source_loc",
        "kgen.source_loc",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "kgen.struct.gep",
        "kgen.struct.gep",
        pure(),
        Typing::Structural,
    ),
    core(
        "literal.materialize",
        "kgen.param.constant of the literal at its scalar type",
        pure(),
        Typing::Structural,
    ),
    core(
        "llvm.intrinsic",
        "pop.call_llvm_intrinsic",
        EffectRule::Intrinsic,
        Typing::Structural,
    ),
    core("loop", "hlcf.loop", fixed(Effects::ANY), Typing::Structural),
    core(
        "match",
        "hlcf.match",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    core(
        "place.load",
        "pop.load of a kgen.struct.gep",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "place.move",
        "pop.load of a kgen.struct.gep, ending the place",
        fixed(Effects::READS.with(Effects::WRITES)),
        Typing::Structural,
    ),
    core(
        "place.store",
        "pop.store to a kgen.struct.gep",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "place.store_ref",
        "pop.store of an address",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "pointer.bitcast",
        "pop.pointer.bitcast",
        pure(),
        Typing::Structural,
    ),
    core(
        "pointer.convert",
        "lit.ref.to_pointer, or Pointer's kgen.struct.create and kgen.struct.extract",
        pure(),
        Typing::Structural,
    ),
    core(
        "pop",
        "the pop op it names",
        EffectRule::Pop,
        Typing::Structural,
    ),
    core(
        "pop.global_constant",
        "pop.global_constant",
        pure(),
        Typing::Structural,
    ),
    core(
        "pop.load",
        "pop.load",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "pop.stack_alloc.lifetime.end",
        "pop.stack_alloc.lifetime.end",
        EffectRule::Markers(Effects::FREES),
        Typing::Structural,
    ),
    core(
        "pop.stack_alloc.lifetime.start",
        "pop.stack_alloc.lifetime.start",
        EffectRule::Markers(Effects::ALLOCATES),
        Typing::Structural,
    ),
    core(
        "pop.stack_allocation",
        "pop.stack_allocation",
        fixed(Effects::ALLOCATES),
        Typing::Structural,
    ),
    core(
        "pop.store",
        "pop.store",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "pop.variant.bitcast",
        "pop.variant.bitcast",
        pure(),
        Typing::Structural,
    ),
    core(
        "pop.variant.discr_gep",
        "pop.variant.discr_gep",
        pure(),
        Typing::Structural,
    ),
    core(
        "ref.make",
        "the slot's pop.stack_allocation, or a kgen.struct.gep of it",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "ref.read",
        "pop.load",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "ref.write",
        "pop.store",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core("select", "pop.select", pure(), Typing::Structural),
    core("simd.bitcast", "pop.bitcast", pure(), Typing::Structural),
    core("simd.cast", "pop.cast", pure(), Typing::Structural).evaluated(Evaluator::Cast),
    core(
        "simd.extract",
        "pop.simd.extractelement",
        trapping(),
        Typing::Structural,
    ),
    core(
        "simd.insert",
        "pop.simd.insertelement",
        trapping(),
        Typing::Structural,
    ),
    core(
        "simd.make",
        "pop.simd.splat, or kgen.param.constant of the lanes",
        pure(),
        Typing::Structural,
    )
    .evaluated(Evaluator::Splat),
    core(
        "simd.reduce",
        "pop.simd.reduce_*",
        pure(),
        Typing::Structural,
    ),
    core("simd.select", "pop.simd.select", pure(), Typing::Structural),
    core(
        "simd.shuffle",
        "pop.simd.shuffle",
        trapping(),
        Typing::Structural,
    ),
    core(
        "store_to_mem",
        "#lit.store_to_mem, a compile-time evaluation's anchor",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "struct.create",
        "kgen.struct.create",
        pure(),
        Typing::Structural,
    ),
    core(
        "struct.extract",
        "kgen.struct.extract",
        pure(),
        Typing::Structural,
    ),
    core("try", "lit.try", fixed(Effects::ANY), Typing::Structural),
    core(
        "unary",
        "the pop op of SIMD's operator body (pop.neg, pop.xor, ...)",
        EffectRule::Operator,
        Typing::Lanes,
    )
    .evaluated(Evaluator::Unary),
    core(
        "unsupported",
        "none: an explicit later-phase boundary, which traps",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    core(
        "value.copy",
        "the value itself, or a kgen.call of its __copyinit__",
        EffectRule::Constructor(Effects::READS),
        Typing::IdentityCopy,
    ),
    core(
        "var.declare",
        "pop.stack_allocation",
        pure(),
        Typing::Structural,
    ),
    core(
        "var.store",
        "pop.store to the slot",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "var.use",
        "pop.load of the slot, or its address",
        EffectRule::VarUse,
        Typing::IdentityCopy,
    ),
    core(
        "variant.copy",
        "the payload's kgen.call of its __copyinit__ through pop.variant.bitcast",
        EffectRule::Constructor(Effects::READS),
        Typing::IdentityCopy,
    ),
    core(
        "variant.get",
        "kgen.variant.get",
        trapping(),
        Typing::Structural,
    ),
    core("variant.is", "kgen.variant.is", pure(), Typing::Structural),
    core(
        "variant.make",
        "kgen.variant.create",
        EffectRule::Constructor(Effects::PURE),
        Typing::Structural,
    ),
    core(
        "variant.tag",
        "pop.load of pop.variant.discr_gep",
        pure(),
        Typing::Structural,
    ),
    core(
        "variant.take",
        "the payload's pop.load through pop.variant.bitcast",
        fixed(Effects::READS.with(Effects::WRITES)),
        Typing::Structural,
    ),
];

/// The core row of `instruction`'s op, or `None`: an op concrete MIR may
/// not hold.
pub fn instruction_row(instruction: &MirInstr) -> Option<&'static CoreOp> {
    core_op(instruction_mnemonic(instruction))
}

/// What a backend reports when it meets `instruction`, an op with no core
/// row: concrete verification refuses every such op, so the program
/// reached the backend without passing it.
pub fn verifier_bypass(instruction: &MirInstr) -> String {
    format!(
        "`{}` is no core op, which concrete verification refuses: the program bypassed it",
        instruction_mnemonic(instruction)
    )
}

/// What of `instruction`'s operands its row's [`Typing::Lanes`] refuses.
///
/// That is an operand that is not lanes of a scalar or SIMD storage type,
/// or `Bool` ([`lane_type`]), or a `binary` whose two operands are lanes
/// of different storage types, described with its type. `None` when the
/// instruction is well typed, or its row types it otherwise.
pub fn lane_typing_violation<S: BuildHasher>(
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
pub fn copy_typing_violation(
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

/// Whether `ty` is lanes of one scalar or SIMD storage type, or `Bool`:
/// an operand [`Typing::Lanes`] admits.
pub fn lane_type(ty: &Ty) -> bool {
    *ty == Ty::bool()
        || ty.is_simd()
        || matches!(
            ty.kind(),
            TyKind::KgenSimd { .. } | TyKind::Index | TyKind::I1 | TyKind::Ui8
        )
}

/// The core row of `mnemonic`.
pub fn core_op(mnemonic: &str) -> Option<&'static CoreOp> {
    CORE_OPS
        .binary_search_by(|row| row.mnemonic.cmp(mnemonic))
        .ok()
        .map(|index| &CORE_OPS[index])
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
            MirInstr::UseVar {
                mode: UseMode::Move | UseMode::Forward,
                ..
            } => Effects::READS.with(Effects::WRITES),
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

const fn core(
    mnemonic: &'static str,
    upstream: &'static str,
    effects: EffectRule,
    typing: Typing,
) -> CoreOp {
    CoreOp {
        mnemonic,
        upstream,
        effects,
        typing,
        evaluator: None,
    }
}

const fn fixed(effects: Effects) -> EffectRule {
    EffectRule::Fixed(effects)
}

const fn pure() -> EffectRule {
    EffectRule::Fixed(Effects::PURE)
}

const fn trapping() -> EffectRule {
    EffectRule::Fixed(Effects::MAY_TRAP)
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

    #[test]
    fn core_rows_are_sorted_and_unique() {
        assert!(
            CORE_OPS
                .windows(2)
                .all(|pair| pair[0].mnemonic < pair[1].mnemonic),
            "CORE_OPS must be sorted by mnemonic, each once"
        );
    }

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
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: Vec::new(),
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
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
