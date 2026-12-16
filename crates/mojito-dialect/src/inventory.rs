//! The closed op registry: which dialect op stands for each MIR form, and
//! the named refusal for a form no op holds.
//!
//! [`instruction_family`] and [`terminator_family`] are exhaustive matches
//! over `MirInstr` and `MirTerm`, so a new MIR form does not compile until
//! the registry places it. Every form `elaborated_mir`'s own bodies hold
//! has an op; a form `elaborated_mir` never holds is refused by name as
//! such ([`refusal`]). [`registered_part`] cuts a body down to the forms
//! that have ops, the window a census and the tests round-trip.

use std::collections::{BTreeSet, HashSet};

use mojito_mir::mir::text::{instruction_mnemonic, terminator_mnemonic};
use mojito_mir::mir::verify::{instruction_operand_regs, instruction_result_regs};
use mojito_mir::mir::{
    MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirTerm, Reg,
    instruction_regions, instruction_regions_mut, terminator_regs,
};
use mojito_types::types::Ty;

/// Every op the dialects register, with its dialect, the MIR form it
/// stands for, and the entry that added it.
pub const DIALECT_OPS: &[DialectOp] = &[
    DialectOp {
        name: "builtin.module",
        form: "a program (`MirProgram`)",
        entry: "R3048",
    },
    DialectOp {
        name: "kgen.generator",
        form: "a function body and its declaration",
        entry: "R3048",
    },
    DialectOp {
        name: "kgen.extern_generator",
        form: "a function declaration without a body",
        entry: "R3048",
    },
    DialectOp {
        name: "hlcf.return",
        form: "`return`",
        entry: "R3048",
    },
    DialectOp {
        name: "lit.trait_decl",
        form: "a trait declaration",
        entry: "R3078",
    },
    DialectOp {
        name: "lit.fn",
        form: "a trait declaration's requirement",
        entry: "R3078",
    },
    DialectOp {
        name: "lit.struct_decl",
        form: "a struct declaration",
        entry: "R3077",
    },
    DialectOp {
        name: "lit.struct_field",
        form: "a struct declaration's field",
        entry: "R3077",
    },
    DialectOp {
        name: "lit.alias_decl",
        form: "a struct declaration's associated type or value",
        entry: "R3077",
    },
    DialectOp {
        name: "kgen.conformance",
        form: "a struct's synthesized conformance answer and witness table for one trait",
        entry: "R3077",
    },
    DialectOp {
        name: "kgen.witness",
        form: "one witness table entry",
        entry: "R3077",
    },
    DialectOp {
        name: "hlcf.if",
        form: "`if`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.if_elifcond_yield",
        form: "`if.elifcond.yield`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.yield",
        form: "`yield`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.loop",
        form: "`loop`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.break",
        form: "`break`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.continue",
        form: "`continue`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.match",
        form: "`match`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.match_next",
        form: "`match.next`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.match_complete",
        form: "`match.complete`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.comptime_if",
        form: "`comptime.if`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.comptime_yield",
        form: "`comptime.yield`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.comptime_for",
        form: "`comptime.for`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.comptime_for_break",
        form: "`comptime.for.break`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.comptime_for_continue",
        form: "`comptime.for.continue`",
        entry: "R3049",
    },
    DialectOp {
        name: "hlcf.unreachable",
        form: "`unreachable`",
        entry: "R3049",
    },
    DialectOp {
        name: "lit.try",
        form: "`try`",
        entry: "R3049",
    },
    DialectOp {
        name: "lit.try_yield",
        form: "`try.yield`",
        entry: "R3049",
    },
    DialectOp {
        name: "lit.try_raise",
        form: "`try.raise`",
        entry: "R3049",
    },
    DialectOp {
        name: "lit.error_return",
        form: "`error_return`",
        entry: "R3049",
    },
    DialectOp {
        name: "kgen.call",
        form: "`call`",
        entry: "R3052",
    },
    DialectOp {
        name: "kgen.call_indirect",
        form: "`call.indirect`",
        entry: "R3052",
    },
    DialectOp {
        name: "kgen.call_param",
        form: "`call.param`",
        entry: "R3087",
    },
    DialectOp {
        name: "mojito.call_method",
        form: "`call.method`",
        entry: "R3052",
    },
    DialectOp {
        name: "kgen.param_constant",
        form: "`const`",
        entry: "R3053",
    },
    DialectOp {
        name: "mojito.literal_materialize",
        form: "`literal.materialize`",
        entry: "R3053",
    },
    DialectOp {
        name: "mojito.store_to_mem",
        form: "`store_to_mem`",
        entry: "R3053",
    },
    DialectOp {
        name: "kgen.is_run_in_comptime_interpreter",
        form: "`is_run_in_comptime_interpreter`",
        entry: "R3053",
    },
    DialectOp {
        name: "kgen.source_loc",
        form: "`kgen.source_loc`",
        entry: "R3053",
    },
    DialectOp {
        name: "pop.stack_allocation",
        form: "`pop.stack_allocation`",
        entry: "R3054",
    },
    DialectOp {
        name: "pop.stack_alloc_lifetime_start",
        form: "`pop.stack_alloc.lifetime.start`",
        entry: "R3119",
    },
    DialectOp {
        name: "pop.stack_alloc_lifetime_end",
        form: "`pop.stack_alloc.lifetime.end`",
        entry: "R3119",
    },
    DialectOp {
        name: "pop.load",
        form: "`pop.load`",
        entry: "R3054",
    },
    DialectOp {
        name: "pop.store",
        form: "`pop.store`",
        entry: "R3054",
    },
    DialectOp {
        name: "kgen.struct_gep",
        form: "`kgen.struct.gep`",
        entry: "R3054",
    },
    DialectOp {
        name: "pop.array_gep",
        form: "`array.gep`",
        entry: "R3054",
    },
    DialectOp {
        name: "pop.pointer_bitcast",
        form: "`pointer.bitcast`",
        entry: "R3054",
    },
    DialectOp {
        name: "lit.ref_to_pointer",
        form: "`pointer.convert` from a reference to its pointer",
        entry: "R3054",
    },
    DialectOp {
        name: "mojito.pointer_convert",
        form: "any other `pointer.convert`",
        entry: "R3054",
    },
    DialectOp {
        name: "kgen.struct_create",
        form: "`struct.create`",
        entry: "R3055",
    },
    DialectOp {
        name: "kgen.struct_extract",
        form: "`struct.extract`",
        entry: "R3055",
    },
    DialectOp {
        name: "kgen.struct_concat",
        form: "`kgen.struct.concat`",
        entry: "R3055",
    },
    DialectOp {
        name: "kgen.struct_load_indirect",
        form: "`kgen.struct.load_indirect`",
        entry: "R3055",
    },
    DialectOp {
        name: "mojito.field_get",
        form: "`field.get`",
        entry: "R3055",
    },
    DialectOp {
        name: "mojito.closure_make",
        form: "`closure.make`",
        entry: "R3055",
    },
    DialectOp {
        name: "pop.add",
        form: "`binary +` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.sub",
        form: "`binary -` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.mul",
        form: "`binary *` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.div",
        form: "`binary /` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.floordiv",
        form: "`binary //` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.shl",
        form: "`binary <<` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.shr",
        form: "`binary >>` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.simd_and",
        form: "`binary &` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.simd_or",
        form: "`binary |` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.simd_xor",
        form: "`binary ^` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.cmp",
        form: "a compare `binary` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.neg",
        form: "`unary -` over lanes",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.rem",
        form: "`pop rem`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.abs",
        form: "`pop abs`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.round",
        form: "`pop round`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.floor",
        form: "`pop floor`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.ceil",
        form: "`pop ceil`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.trunc",
        form: "`pop trunc`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.fma",
        form: "`pop fma`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.max",
        form: "`pop max`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.min",
        form: "`pop min`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.string_size",
        form: "`pop string.size`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.string_address",
        form: "`pop string.address`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.dtype_to_ui8",
        form: "`pop dtype.to_ui8`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.dtype_from_ui8",
        form: "`pop dtype.from_ui8`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.pointer_to_index",
        form: "`pop pointer_to_index`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.offset",
        form: "`pop offset`",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.cast_to_builtin",
        form: "`builtin.cast` to a builtin type",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.cast_from_builtin",
        form: "`builtin.cast` from a builtin type",
        entry: "R3056",
    },
    DialectOp {
        name: "pop.select",
        form: "`select`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.add",
        form: "`binary +` over `index`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.sub",
        form: "`binary -` over `index`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.mul",
        form: "`binary *` over `index`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.divs",
        form: "`binary /` over `index`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.and",
        form: "`binary &` over `index`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.shrs",
        form: "`binary >>` over `index`",
        entry: "R3056",
    },
    DialectOp {
        name: "index.cmp",
        form: "a compare `binary` over `index`, or an unsigned `pop` compare",
        entry: "R3056",
    },
    DialectOp {
        name: "mojito.not",
        form: "`unary not`",
        entry: "R3056",
    },
    DialectOp {
        name: "mojito.operator_call",
        form: "a resolved `binary`",
        entry: "R3056",
    },
    DialectOp {
        name: "mojito.value_copy",
        form: "`value.copy`",
        entry: "R3057",
    },
    DialectOp {
        name: "mojito.value_move",
        form: "`value.move`",
        entry: "R3057",
    },
    DialectOp {
        name: "mojito.drop_reg",
        form: "`drop.reg`",
        entry: "R3057",
    },
    DialectOp {
        name: "pop.array_create",
        form: "`array.create`",
        entry: "R3059",
    },
    DialectOp {
        name: "pop.array_repeat",
        form: "`array.repeat`",
        entry: "R3059",
    },
    DialectOp {
        name: "pop.array_get",
        form: "`array.get`",
        entry: "R3059",
    },
    DialectOp {
        name: "pop.array_replace",
        form: "`array.replace`",
        entry: "R3059",
    },
    DialectOp {
        name: "kgen.rebind",
        form: "`value.rebind`",
        entry: "R3060",
    },
    DialectOp {
        name: "kgen.param_assert",
        form: "`comptime.assert`",
        entry: "R3060",
    },
    DialectOp {
        name: "pop.simd_splat",
        form: "`simd.make` of one element",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.cast",
        form: "`simd.cast`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.bitcast",
        form: "`simd.bitcast`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.simd_shuffle",
        form: "`simd.shuffle` of two operands",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.simd_select",
        form: "`simd.select`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.simd_extractelement",
        form: "`simd.extract`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.simd_insertelement",
        form: "`simd.insert`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.simd_reduce_and",
        form: "`simd.reduce and`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.simd_reduce_or",
        form: "`simd.reduce or`",
        entry: "R3061",
    },
    DialectOp {
        name: "pop.atomic_rmw",
        form: "`atomic rmw.*`",
        entry: "R3062",
    },
    DialectOp {
        name: "pop.atomic_cmpxchg",
        form: "`atomic cmpxchg` and `atomic cmpxchg.weak`",
        entry: "R3062",
    },
    DialectOp {
        name: "pop.fence",
        form: "`atomic fence`",
        entry: "R3062",
    },
    DialectOp {
        name: "pop.external_call",
        form: "`external_call`",
        entry: "R3062",
    },
    DialectOp {
        name: "pop.call_llvm_intrinsic",
        form: "`llvm.intrinsic`",
        entry: "R3062",
    },
];

/// One registered op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialectOp {
    /// The op's name, `dialect.mnemonic`.
    pub name: &'static str,
    /// The MIR form it stands for.
    pub form: &'static str,
    /// The roadmap entry that added it.
    pub entry: &'static str,
}

/// Whether an op stands for a MIR form, or the form is one
/// `elaborated_mir` never holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Stands for an op this crate registers ([`DIALECT_OPS`]).
    Registered,
    /// A form `lower-memory` or the pipeline before it removes, which
    /// `elaborated_mir`'s own bodies never hold (the note's §Census).
    Absent,
}

/// The family of `instruction`.
///
/// Every form `elaborated_mir`'s own bodies hold is registered: the
/// region instructions, the calls, the constants, the memory ops, the
/// aggregate ops, the scalar ops, the lifecycle ops, the storage
/// destroy, the array ops, the compile-time ops, the SIMD ops, the atomics, the
/// external calls, and the LLVM intrinsic calls.
pub const fn instruction_family(instruction: &MirInstr) -> Family {
    match instruction {
        MirInstr::If { .. }
        | MirInstr::Loop { .. }
        | MirInstr::Match { .. }
        | MirInstr::ComptimeIf { .. }
        | MirInstr::ComptimeFor { .. }
        | MirInstr::Try { .. }
        | MirInstr::Call { .. }
        | MirInstr::CallIndirect { .. }
        | MirInstr::MethodCall { .. }
        | MirInstr::CallParam { .. }
        | MirInstr::Const { .. }
        | MirInstr::MaterializeLiteral { .. }
        | MirInstr::SourceLoc { .. }
        | MirInstr::IsRunInComptimeInterpreter { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::StackAllocation { .. }
        | MirInstr::StackAllocLifetimeStart { .. }
        | MirInstr::StackAllocLifetimeEnd { .. }
        | MirInstr::PopLoad { .. }
        | MirInstr::PopStore { .. }
        | MirInstr::StructGep { .. }
        | MirInstr::ArrayGep { .. }
        | MirInstr::PointerBitcast { .. }
        | MirInstr::PointerConvert { .. }
        | MirInstr::MakeStruct { .. }
        | MirInstr::StructExtract { .. }
        | MirInstr::GetField { .. }
        | MirInstr::StructConcat { .. }
        | MirInstr::LoadIndirect { .. }
        | MirInstr::MakeClosure { .. }
        | MirInstr::UnOp { .. }
        | MirInstr::BinOp { .. }
        | MirInstr::Pop { .. }
        | MirInstr::BuiltinCast { .. }
        | MirInstr::Select { .. }
        | MirInstr::CopyValue { .. }
        | MirInstr::MoveValue { .. }
        | MirInstr::Drop { .. }
        | MirInstr::MakeArray { .. }
        | MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. }
        | MirInstr::Rebind { .. }
        | MirInstr::ComptimeAssert { .. }
        | MirInstr::MakeSimd { .. }
        | MirInstr::SimdCast { .. }
        | MirInstr::SimdBitcast { .. }
        | MirInstr::SimdShuffle { .. }
        | MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. }
        | MirInstr::Atomic { .. }
        | MirInstr::ExternalCall { .. }
        | MirInstr::CallLlvmIntrinsic { .. } => Family::Registered,
        MirInstr::EstablishLoans { .. }
        | MirInstr::InvalidateInteriors { .. }
        | MirInstr::MakeRef { .. }
        | MirInstr::ReadRef { .. }
        | MirInstr::WriteRef { .. }
        | MirInstr::KeepAlive { .. }
        | MirInstr::ParamListAddress { .. }
        | MirInstr::ScalarCast { .. }
        | MirInstr::UseVar { .. }
        | MirInstr::MovePlace { .. }
        | MirInstr::DefVar { .. }
        | MirInstr::DeclareVar { .. }
        | MirInstr::PointerStorageTake { .. }
        | MirInstr::PointerStorageDestroy { .. }
        | MirInstr::Store { .. }
        | MirInstr::StoreRef { .. }
        | MirInstr::LoadPlace { .. }
        | MirInstr::MakeTuple { .. }
        | MirInstr::MakeRefPack { .. }
        | MirInstr::ConcatRefPack { .. }
        | MirInstr::GlobalConstant { .. }
        | MirInstr::VariantBitcast { .. }
        | MirInstr::VariantDiscrGep { .. }
        | MirInstr::MakeVariant { .. }
        | MirInstr::VariantIs { .. }
        | MirInstr::VariantTag { .. }
        | MirInstr::VariantGet { .. }
        | MirInstr::VariantTake { .. }
        | MirInstr::VariantCopy { .. }
        | MirInstr::DropVar { .. }
        | MirInstr::ConsumeVar { .. }
        | MirInstr::DropPlace { .. }
        | MirInstr::MarkInitialized { .. }
        | MirInstr::MarkDestroyed { .. }
        | MirInstr::Index { .. }
        | MirInstr::MultiIndex { .. }
        | MirInstr::MultiSet { .. }
        | MirInstr::Unsupported(_) => Family::Absent,
    }
}

/// The family of `terminator`: every terminator is registered.
pub const fn terminator_family(terminator: &MirTerm) -> Family {
    match terminator {
        MirTerm::Return(_)
        | MirTerm::TryYield(_)
        | MirTerm::Yield(_)
        | MirTerm::ElifCond { .. }
        | MirTerm::Break { .. }
        | MirTerm::Continue { .. }
        | MirTerm::ComptimeYield(_)
        | MirTerm::ComptimeBreak(_)
        | MirTerm::ComptimeContinue(_)
        | MirTerm::MatchNext(_)
        | MirTerm::MatchComplete(_)
        | MirTerm::TryRaise { .. }
        | MirTerm::ErrorReturn
        | MirTerm::Unreachable => Family::Registered,
    }
}

/// Why `instruction` has no op: `elaborated_mir` never holds it.
pub fn instruction_refusal(instruction: &MirInstr) -> String {
    refusal(
        instruction_mnemonic(instruction),
        instruction_family(instruction),
    )
}

/// Why `terminator` has no op, as [`instruction_refusal`] says it.
pub fn terminator_refusal(terminator: &MirTerm) -> String {
    refusal(
        terminator_mnemonic(terminator),
        terminator_family(terminator),
    )
}

/// The named refusal of the MIR form `mnemonic` of `family`.
pub fn refusal(mnemonic: &str, family: Family) -> String {
    match family {
        Family::Absent => format!("`{mnemonic}` is never in `elaborated_mir`'s own bodies"),
        Family::Registered => format!("`{mnemonic}` has a dialect op"),
    }
}

/// The registered part of `function`, the body of `name`, or `None` when
/// it reads an untyped register nothing kept defines.
///
/// It is the body with every instruction whose family is not
/// [`Family::Registered`] removed, at every depth, and each register a
/// kept instruction or terminator reads that nothing kept defines made a
/// trailing entry register, typed from `reg_types` and passed by value.
/// Its declaration among `declarations` widens to match, a trailing
/// required by-value parameter per added entry register, as the body's
/// signature is its declaration's ([`mojito_mir::mir::Signature`]).
pub fn registered_part(
    name: &str,
    function: &MirFunction,
    declarations: &mut MirDeclarations,
) -> Option<MirFunction> {
    let mut part = function.clone();
    retain_registered(&mut part.body);
    let mut defined: HashSet<u32> = part.entry_regs.iter().map(|reg| reg.0).collect();
    let mut read = Vec::new();
    registers_of(&part.body, &mut defined, &mut read);
    let added: BTreeSet<u32> = read
        .into_iter()
        .map(|reg| reg.0)
        .filter(|reg| !defined.contains(reg))
        .collect();
    let added = added
        .into_iter()
        .map(|reg| Some((reg, function.reg_types.get(&reg)?.clone())))
        .collect::<Option<Vec<_>>>()?;
    if added.is_empty() {
        return Some(part);
    }
    let mut declaration = declarations
        .function(name)
        .cloned()
        .unwrap_or_else(|| undeclared(name));
    widen(&mut declaration, &added);
    let keyword_collector = declaration.kw_variadic.is_some();
    match declarations
        .functions
        .iter_mut()
        .find(|own| own.lowered_name == name)
    {
        Some(own) => *own = declaration,
        None => declarations.functions.push(declaration),
    }
    // The keyword collector binds the last slot, past the added ones.
    let at = part
        .entry_regs
        .len()
        .saturating_sub(usize::from(keyword_collector));
    part.entry_regs
        .splice(at..at, added.iter().map(|(reg, _)| Reg(*reg)));
    part.n_params = part.entry_regs.len();
    Some(part)
}

/// Remove from `block`, at every depth, each instruction no op stands for.
fn retain_registered(block: &mut MirBlock) {
    block
        .instrs
        .retain(|instruction| instruction_family(instruction) == Family::Registered);
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            retain_registered(region);
        }
    }
}

/// The registers `block`'s instructions define, into `defined`, and those
/// its instructions and terminators read, into `read`, at every depth.
fn registers_of(block: &MirBlock, defined: &mut HashSet<u32>, read: &mut Vec<Reg>) {
    let mut results = Vec::new();
    for instruction in &block.instrs {
        results.clear();
        instruction_result_regs(instruction, &mut results);
        defined.extend(results.iter().map(|reg| reg.0));
        instruction_operand_regs(instruction, read);
        for region in instruction_regions(instruction) {
            registers_of(region, defined, read);
        }
    }
    read.extend(terminator_regs(&block.term));
}

/// The declaration of the undeclared body `name`, the module
/// initializer's signature: no parameters, a `None` result, and no raise.
fn undeclared(name: &str) -> MirFunctionDeclaration {
    MirFunctionDeclaration::positional(name, [], Ty::none())
}

/// Widen `declaration` by a trailing required by-value parameter per
/// register of `added`, named `%r{n}` and typed as it is: each binds the
/// slot past every one it declared but the keyword collector, which
/// trails every argument, its positional collector pinned where it was.
fn widen(declaration: &mut MirFunctionDeclaration, added: &[(u32, Ty)]) {
    let layout = declaration.call_layout();
    declaration.variadic_index = declaration.variadic.as_ref().and(layout.variadic);
    for (reg, ty) in added {
        declaration.param_names.push(format!("%r{reg}"));
        declaration.param_types.push(ty.clone());
        declaration.defaults.push(None);
        declaration.required.push(true);
        declaration.param_conventions.push(None);
        declaration.ref_params.push(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_mir::mir::text::TERMINATOR_MNEMONICS;
    use mojito_mir::mir::{LoopLabel, Reg};

    #[test]
    fn every_registered_op_names_its_entry() {
        for op in DIALECT_OPS {
            assert!(op.entry.starts_with('R'), "{op:?}");
            assert!(op.name.contains('.'), "{op:?}");
        }
    }

    /// Each entry names an op a registered context holds, once.
    #[test]
    fn every_entry_is_a_registered_op() {
        let mut ctx = registered_context();
        let mut seen = HashSet::new();
        for op in DIALECT_OPS {
            assert!(seen.insert(op.name), "{} has two entries", op.name);
            assert!(
                is_registered_op(&mut ctx, op.name),
                "{} names no registered op",
                op.name
            );
        }
    }

    /// Each op a Mojito dialect registers has an entry, and each entry in
    /// a Mojito dialect is an op this crate declares. Pliron 0.20.0 lists
    /// no dialect's ops, so the candidates are the whole string literals of
    /// this crate's source, `DIALECT_OPS`'s own file left out, that name a
    /// registered op of a dialect in `DIALECTS`: every `#[pliron_op]`, and
    /// every macro that declares one, spells its name as such a literal.
    #[test]
    fn every_registered_op_has_an_entry() {
        let mut ctx = registered_context();
        let mut declared = BTreeSet::new();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for source in crate_sources(&src, &src.join("inventory.rs")) {
            for piece in source.split('"') {
                if in_mojito_dialect(piece) && is_registered_op(&mut ctx, piece) {
                    declared.insert(piece.to_string());
                }
            }
        }
        let entries: BTreeSet<_> = DIALECT_OPS
            .iter()
            .map(|op| op.name)
            .filter(|name| in_mojito_dialect(name))
            .map(str::to_string)
            .collect();
        let unlisted: Vec<_> = declared.difference(&entries).collect();
        assert!(
            unlisted.is_empty(),
            "registered without an entry: {unlisted:?}"
        );
        let unseen: Vec<_> = entries.difference(&declared).collect();
        assert!(
            unseen.is_empty(),
            "entries no op of this crate names: {unseen:?}"
        );
    }

    /// Each terminator mnemonic has exactly one family, and every one is
    /// registered.
    #[test]
    fn terminators_partition() {
        let terminators = [
            MirTerm::Return(None),
            MirTerm::TryYield(Vec::new()),
            MirTerm::Yield(Vec::new()),
            MirTerm::ElifCond {
                cond: Reg(0),
                values: Vec::new(),
            },
            MirTerm::Break {
                label: Some(LoopLabel(0)),
                values: Vec::new(),
            },
            MirTerm::Continue {
                label: None,
                values: Vec::new(),
            },
            MirTerm::ComptimeYield(Vec::new()),
            MirTerm::ComptimeBreak(Vec::new()),
            MirTerm::ComptimeContinue(Vec::new()),
            MirTerm::MatchNext(Vec::new()),
            MirTerm::MatchComplete(Vec::new()),
            MirTerm::TryRaise {
                label: mojito_mir::mir::TryLabel(0),
                handler: 0,
                values: Vec::new(),
            },
            MirTerm::ErrorReturn,
            MirTerm::Unreachable,
        ];
        let mnemonics: Vec<_> = terminators.iter().map(terminator_mnemonic).collect();
        assert_eq!(mnemonics, TERMINATOR_MNEMONICS);
        for terminator in &terminators {
            assert_eq!(terminator_family(terminator), Family::Registered);
        }
        assert_eq!(
            terminator_refusal(&MirTerm::Unreachable),
            "`unreachable` has a dialect op"
        );
    }

    #[test]
    fn refusals_name_their_form() {
        assert_eq!(
            refusal("atomic", Family::Registered),
            "`atomic` has a dialect op"
        );
        assert_eq!(
            refusal("var.use", Family::Absent),
            "`var.use` is never in `elaborated_mir`'s own bodies"
        );
        let unsupported = MirInstr::Unsupported("probe".into());
        assert_eq!(instruction_family(&unsupported), Family::Absent);
    }

    fn registered_context() -> pliron::context::Context {
        let mut ctx = pliron::context::Context::new();
        crate::register(&mut ctx).unwrap();
        ctx
    }

    /// Whether `name` is a registered op: a name with no op fails as
    /// unregistered before any op's own parser runs.
    fn is_registered_op(ctx: &mut pliron::context::Context, name: &str) -> bool {
        use pliron::operation::Operation;
        use pliron::parsable::parse_from_str;

        parse_from_str(Operation::top_level_parser(), ctx, name).map_or_else(
            |error| !error.to_string().contains("Unregistered"),
            |_| true,
        )
    }

    /// Whether `name` is `dialect.mnemonic` for a dialect in `DIALECTS`.
    fn in_mojito_dialect(name: &str) -> bool {
        name.split_once('.').is_some_and(|(dialect, mnemonic)| {
            crate::DIALECTS.contains(&dialect)
                && !mnemonic.is_empty()
                && mnemonic
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
        })
    }

    /// The text of every `.rs` file under `dir` but `skip`.
    fn crate_sources(dir: &std::path::Path, skip: &std::path::Path) -> Vec<String> {
        let mut sources = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources.extend(crate_sources(&path, skip));
            } else if path.extension().is_some_and(|ext| ext == "rs") && path != skip {
                sources.push(std::fs::read_to_string(&path).unwrap());
            }
        }
        sources
    }
}
