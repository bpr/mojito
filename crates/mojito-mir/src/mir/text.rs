//! Stable vocabulary for Mojito textual MIR schema version 1.
//!
//! This module owns canonical spelling and disassembly: MIR text is printed
//! and never read, a program's artifact being the dialects' module
//! (`docs/artifact-format.md`). The text may not derive from Rust `Debug`
//! output, and semantic verification policy stays in `crate::mir::verify`.

use super::{Const, MirInstr, MirIntrinsicSubscript, MirProgram, MirTerm, Proj, UseMode};
use mojito_types::types::Ty;
use mojito_types::types::{ScalarKind, TyKind};
use std::fmt;

/// A verified-MIR program could not be represented by schema version 1.0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisassembleError {
    findings: Vec<String>,
}

impl DisassembleError {
    pub fn findings(&self) -> &[String] {
        &self.findings
    }
}

impl fmt::Display for DisassembleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "cannot disassemble MIR: {}",
            self.findings.join("; ")
        )
    }
}

impl std::error::Error for DisassembleError {}

/// Print a verified MIR program in canonical Mojito MIR 1.0 text format.
///
/// Verification happens before emission, so an error never exposes partial
/// artifact text.
///
/// A program that imports a package is written with the package's
/// declarations joined to its own, as one artifact.
pub fn disassemble(program: &MirProgram) -> Result<String, DisassembleError> {
    printed(program, write::program)
}

/// [`disassemble`]'s `functions: [ … ]` section alone, its file ids those
/// of the whole artifact: what a pass over bodies changes, and nothing a
/// format bump does.
pub fn disassemble_functions(program: &MirProgram) -> Result<String, DisassembleError> {
    printed(program, write::functions_section)
}

pub const MAGIC: &str = "mojito-mir";
pub const VERSION_MAJOR: u16 = 1;
pub const VERSION_MINOR: u16 = 291;

/// Every mnemonic [`instruction_mnemonic`] returns, in `MirInstr` order.
pub const INSTRUCTION_MNEMONICS: &[&str] = &[
    "loans.establish",
    "interiors.invalidate",
    "ref.make",
    "ref.read",
    "value.copy",
    "value.move",
    "value.rebind",
    "ref.write",
    "closure.make",
    "lifetime.keep_alive",
    "const",
    "store_to_mem",
    "literal.materialize",
    "scalar.cast",
    "builtin.cast",
    "pointer.convert",
    "pointer.bitcast",
    "pop",
    "llvm.intrinsic",
    "external_call",
    "atomic",
    "is_run_in_comptime_interpreter",
    "kgen.source_loc",
    "var.use",
    "var.declare",
    "place.move",
    "var.store",
    "unary",
    "binary",
    "call",
    "call.indirect",
    "call.method",
    "call.param",
    "pointer.take",
    "pointer.destroy",
    "field.get",
    "index.get",
    "index.multi",
    "index.multi_set",
    "place.store",
    "place.store_ref",
    "place.load",
    "tuple.make",
    "struct.create",
    "array.create",
    "lit.ref.pack.create",
    "lit.ref.pack.concat",
    "kgen.struct.concat",
    "kgen.struct.load_indirect",
    "struct.extract",
    "array.repeat",
    "array.get",
    "array.replace",
    "array.gep",
    "pop.stack_allocation",
    "pop.stack_alloc.lifetime.start",
    "pop.stack_alloc.lifetime.end",
    "pop.global_constant",
    "kgen.struct.gep",
    "pop.load",
    "pop.store",
    "pop.variant.bitcast",
    "pop.variant.discr_gep",
    "variant.make",
    "variant.is",
    "variant.tag",
    "variant.get",
    "variant.take",
    "variant.copy",
    "simd.make",
    "simd.cast",
    "simd.bitcast",
    "simd.shuffle",
    "select",
    "simd.select",
    "simd.extract",
    "simd.insert",
    "simd.reduce",
    "try",
    "if",
    "loop",
    "comptime.if",
    "comptime.for",
    "comptime.assert",
    "match",
    "drop.reg",
    "drop.var",
    "consume.var",
    "drop.place",
    "ownership.mark_initialized",
    "ownership.mark_destroyed",
    "unsupported",
];

pub const TERMINATOR_MNEMONICS: &[&str] = &[
    "return",
    "try.yield",
    "yield",
    "if.elifcond.yield",
    "break",
    "continue",
    "comptime.yield",
    "comptime.for.break",
    "comptime.for.continue",
    "match.next",
    "match.complete",
    "try.raise",
    "error_return",
    "unreachable",
];

/// Canonical type-constructor spellings in `Ty` declaration order — the closed
/// type vocabulary of the format.
///
/// [`type_spelling`] is the authoritative per-constructor mapping (its
/// exhaustive match forces a spelling decision for every new constructor);
/// this inventory mirrors it for schema tests and generated capability tables.
pub const TYPE_SPELLINGS: &[&str] = &[
    ScalarKind::Int.name(),
    ScalarKind::UInt.name(),
    ScalarKind::Bool.name(),
    ScalarKind::StringLiteral.name(),
    ScalarKind::Float64.name(),
    "None",
    "Never",
    ScalarKind::IntLiteral.name(),
    ScalarKind::FloatLiteral.name(),
    "Infer",
    "func",
    "generic_func",
    "overload",
    "param",
    "assoc",
    "dependent_parameter",
    "Self",
    "struct_type",
    "simd",
    "comptime_list",
    "tuple",
    "pop_array",
    "runtime_pack",
    "variadic_pack",
    "variant",
    "pointer",
    "kgen_pointer",
    "ref",
];

pub const RESERVED_WORDS: &[&str] = &[
    "absent",
    "artifact",
    "blocks",
    "bool",
    "captures",
    "decls",
    "false",
    "features",
    "files",
    "fn",
    "functions",
    "locations",
    "none",
    "present",
    "registers",
    "struct",
    "structs",
    "true",
    "types",
    "vars",
];

pub fn version_header() -> String {
    format!("{MAGIC} {VERSION_MAJOR}.{VERSION_MINOR}")
}

pub const fn instruction_mnemonic(instruction: &MirInstr) -> &'static str {
    match instruction {
        MirInstr::EstablishLoans { .. } => "loans.establish",
        MirInstr::InvalidateInteriors { .. } => "interiors.invalidate",
        MirInstr::MakeRef { .. } => "ref.make",
        MirInstr::ReadRef { .. } => "ref.read",
        MirInstr::CopyValue { .. } => "value.copy",
        MirInstr::MoveValue { .. } => "value.move",
        MirInstr::Rebind { .. } => "value.rebind",
        MirInstr::WriteRef { .. } => "ref.write",
        MirInstr::MakeClosure { .. } => "closure.make",
        MirInstr::KeepAlive { .. } => "lifetime.keep_alive",
        MirInstr::Const { .. } => "const",
        MirInstr::StoreToMem { .. } => "store_to_mem",
        MirInstr::MaterializeLiteral { .. } => "literal.materialize",
        MirInstr::ScalarCast { .. } => "scalar.cast",
        MirInstr::BuiltinCast { .. } => "builtin.cast",
        MirInstr::PointerConvert { .. } => "pointer.convert",
        MirInstr::PointerBitcast { .. } => "pointer.bitcast",
        MirInstr::Pop { .. } => "pop",
        MirInstr::CallLlvmIntrinsic { .. } => "llvm.intrinsic",
        MirInstr::ExternalCall { .. } => "external_call",
        MirInstr::Atomic { .. } => "atomic",
        MirInstr::IsRunInComptimeInterpreter { .. } => "is_run_in_comptime_interpreter",
        MirInstr::SourceLoc { .. } => "kgen.source_loc",
        MirInstr::UseVar { .. } => "var.use",
        MirInstr::MovePlace { .. } => "place.move",
        MirInstr::DefVar { .. } => "var.store",
        MirInstr::UnOp { .. } => "unary",
        MirInstr::BinOp { .. } => "binary",
        MirInstr::Call { .. } => "call",
        MirInstr::CallIndirect { .. } => "call.indirect",
        MirInstr::MethodCall { .. } => "call.method",
        MirInstr::CallParam { .. } => "call.param",
        MirInstr::PointerStorageTake { .. } => "pointer.take",
        MirInstr::PointerStorageDestroy { .. } => "pointer.destroy",
        MirInstr::GetField { .. } => "field.get",
        MirInstr::Index { .. } => "index.get",
        MirInstr::MultiIndex { .. } => "index.multi",
        MirInstr::MultiSet { .. } => "index.multi_set",
        MirInstr::Store { .. } => "place.store",
        MirInstr::StoreRef { .. } => "place.store_ref",
        MirInstr::LoadPlace { .. } => "place.load",
        MirInstr::MakeTuple { .. } => "tuple.make",
        MirInstr::MakeStruct { .. } => "struct.create",
        MirInstr::MakeArray { .. } => "array.create",
        MirInstr::MakeRefPack { .. } => "lit.ref.pack.create",
        MirInstr::ConcatRefPack { .. } => "lit.ref.pack.concat",
        MirInstr::StructConcat { .. } => "kgen.struct.concat",
        MirInstr::LoadIndirect { .. } => "kgen.struct.load_indirect",
        MirInstr::StructExtract { .. } => "struct.extract",
        MirInstr::ArrayRepeat { .. } => "array.repeat",
        MirInstr::ArrayGet { .. } => "array.get",
        MirInstr::ArrayReplace { .. } => "array.replace",
        MirInstr::ArrayGep { .. } => "array.gep",
        MirInstr::StackAllocation { .. } => "pop.stack_allocation",
        MirInstr::StackAllocLifetimeStart { .. } => "pop.stack_alloc.lifetime.start",
        MirInstr::StackAllocLifetimeEnd { .. } => "pop.stack_alloc.lifetime.end",
        MirInstr::GlobalConstant { .. } => "pop.global_constant",
        MirInstr::StructGep { .. } => "kgen.struct.gep",
        MirInstr::PopLoad { .. } => "pop.load",
        MirInstr::PopStore { .. } => "pop.store",
        MirInstr::VariantBitcast { .. } => "pop.variant.bitcast",
        MirInstr::VariantDiscrGep { .. } => "pop.variant.discr_gep",
        MirInstr::MakeVariant { .. } => "variant.make",
        MirInstr::VariantIs { .. } => "variant.is",
        MirInstr::VariantTag { .. } => "variant.tag",
        MirInstr::VariantGet { .. } => "variant.get",
        MirInstr::VariantTake { .. } => "variant.take",
        MirInstr::VariantCopy { .. } => "variant.copy",
        MirInstr::MakeSimd { .. } => "simd.make",
        MirInstr::SimdCast { .. } => "simd.cast",
        MirInstr::SimdBitcast { .. } => "simd.bitcast",
        MirInstr::SimdShuffle { .. } => "simd.shuffle",
        MirInstr::Select { .. } => "select",
        MirInstr::SimdSelect { .. } => "simd.select",
        MirInstr::SimdExtract { .. } => "simd.extract",
        MirInstr::SimdInsert { .. } => "simd.insert",
        MirInstr::SimdReduce { .. } => "simd.reduce",
        MirInstr::Try { .. } => "try",
        MirInstr::If { .. } => "if",
        MirInstr::Loop { .. } => "loop",
        MirInstr::ComptimeIf { .. } => "comptime.if",
        MirInstr::ComptimeFor { .. } => "comptime.for",
        MirInstr::ComptimeAssert { .. } => "comptime.assert",
        MirInstr::Match { .. } => "match",
        MirInstr::Drop { .. } => "drop.reg",
        MirInstr::DeclareVar { .. } => "var.declare",
        MirInstr::DropVar { .. } => "drop.var",
        MirInstr::ConsumeVar { .. } => "consume.var",
        MirInstr::DropPlace { .. } => "drop.place",
        MirInstr::MarkInitialized { .. } => "ownership.mark_initialized",
        MirInstr::MarkDestroyed { .. } => "ownership.mark_destroyed",
        MirInstr::Unsupported(_) => "unsupported",
    }
}

pub const fn terminator_mnemonic(terminator: &MirTerm) -> &'static str {
    match terminator {
        MirTerm::Return(_) => "return",
        MirTerm::TryYield(_) => "try.yield",
        MirTerm::Yield(_) => "yield",
        MirTerm::ElifCond { .. } => "if.elifcond.yield",
        MirTerm::Break { .. } => "break",
        MirTerm::Continue { .. } => "continue",
        MirTerm::ComptimeYield(_) => "comptime.yield",
        MirTerm::ComptimeBreak(_) => "comptime.for.break",
        MirTerm::ComptimeContinue(_) => "comptime.for.continue",
        MirTerm::MatchNext(_) => "match.next",
        MirTerm::MatchComplete(_) => "match.complete",
        MirTerm::TryRaise { .. } => "try.raise",
        MirTerm::ErrorReturn => "error_return",
        MirTerm::Unreachable => "unreachable",
    }
}

pub const fn use_mode_spelling(mode: UseMode) -> &'static str {
    match mode {
        UseMode::Copy => "copy",
        UseMode::Move => "move",
        UseMode::BorrowShared => "borrow_shared",
        UseMode::BorrowMut => "borrow_mut",
        UseMode::Forward => "forward",
    }
}

pub const fn projection_spelling(projection: &Proj) -> &'static str {
    match projection {
        Proj::Field(_) => "field",
        Proj::Index(_) => "index",
        Proj::ConstIndex(_) => "const_index",
        Proj::Variant(_) => "variant",
        Proj::Rebind => "rebind",
        Proj::FieldAt(_) => "field_at",
    }
}

pub const fn intrinsic_subscript_spelling(intrinsic: MirIntrinsicSubscript) -> &'static str {
    match intrinsic {
        MirIntrinsicSubscript::TupleStorage => "tuple_storage",
        MirIntrinsicSubscript::VariadicStorage => "variadic_storage",
        MirIntrinsicSubscript::ComptimeList => "comptime_list",
    }
}

pub const fn constant_spelling(constant: &Const) -> &'static str {
    match constant {
        Const::Int(_) => "int",
        Const::Float(_) => "float",
        Const::IntLiteral(_) => "int_literal",
        Const::FloatLiteral(_) => "float_literal",
        Const::Bool(_) => "bool",
        Const::Str(_) => "string",
        Const::Function(_) => "function",
        Const::FunctionInstance { .. } => "function_instance",
        Const::Dtype(_) => "dtype",
        Const::None => "none",
        Const::Param(_) => "param",
        Const::Value(_) => "value",
        Const::UninitMem => "uninitmem",
    }
}

pub fn type_spelling(ty: &Ty) -> &'static str {
    match ty.kind() {
        kind if let Some(scalar) = ScalarKind::of(kind) => scalar.name(),
        TyKind::None => "None",
        TyKind::Never => "Never",
        TyKind::Infer => "Infer",
        TyKind::Func(_) => "func",
        TyKind::GenericFunc(_) => "generic_func",
        TyKind::Overload(_) => "overload",
        TyKind::Param { .. } => "param",
        TyKind::Assoc { .. } => "assoc",
        TyKind::Dependent(_) => "dependent_parameter",
        TyKind::SelfType => "Self",
        kind if kind.is_simd() => "simd",
        kind if kind.is_pointer() => "pointer",
        TyKind::Struct(_, _) => "struct_type",
        TyKind::KgenSimd { .. } => "kgen_simd",
        TyKind::KgenAddressSimd { .. } => "kgen_address_simd",
        TyKind::ComptimeList(_) => "comptime_list",
        TyKind::ParamList(_) => "param_list",
        TyKind::AnyTrait(_) => "any_trait",
        TyKind::AnyStruct(_) => "any_struct",
        TyKind::Trait(_) => "trait_type",
        TyKind::TypeType => "TypeType",
        TyKind::KgenString => "KgenString",
        TyKind::PopIntLiteral => "PopIntLiteral",
        TyKind::PopFloatLiteral => "PopFloatLiteral",
        TyKind::KgenDeferred => "KgenDeferred",
        TyKind::KgenTarget => "KgenTarget",
        TyKind::Index => "index",
        TyKind::I1 => "i1",
        TyKind::Ui8 => "ui8",
        TyKind::KgenDtype => "kgen_dtype",
        TyKind::Generator(_) => "generator",
        TyKind::Tuple(_) => "tuple",
        TyKind::PopArray { .. } => "pop_array",
        TyKind::LitOrigin(_) => "lit_origin",
        TyKind::LitOriginSet => "lit_origin_set",
        TyKind::RuntimePack(_) => "runtime_pack",
        TyKind::VariadicPack(_) => "variadic_pack",
        TyKind::Variant(_) => "variant",
        TyKind::KgenPointer { .. } => "kgen_pointer",
        TyKind::LitRefPack { .. } => "lit_ref_pack",
        TyKind::Ref(_) => "ref",
    }
}

pub fn is_bare_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first.is_ascii_alphabetic())
        && chars.all(|character| character == '_' || character.is_ascii_alphanumeric())
        && !RESERVED_WORDS.contains(&value)
}

pub fn quote(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character.is_control() => {
                use std::fmt::Write;
                write!(output, "\\u{{{:x}}}", character as u32)
                    .expect("writing to a String cannot fail");
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

pub mod package;
mod write;

/// Verify `program` as [`disassemble`] does and print it with `print`,
/// writing a program that imports a package with the package's
/// declarations joined to its own.
fn printed(
    program: &MirProgram,
    print: fn(&MirProgram) -> String,
) -> Result<String, DisassembleError> {
    if program.declarations.imported.is_some() {
        return printed(
            &MirProgram {
                functions: program.functions.clone(),
                declarations: program.declarations.materialized(),
                invariant_errors: program.invariant_errors.clone(),
            },
            print,
        );
    }
    let mut findings = program.invariant_errors.clone();
    findings.extend(super::verify::verify(program));
    findings.extend(write::schema_findings(program));
    findings.sort();
    findings.dedup();
    if !findings.is_empty() {
        return Err(DisassembleError { findings });
    }
    Ok(print(program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_and_quotes_are_canonical() {
        assert!(is_bare_identifier("alpha_2"));
        assert!(!is_bare_identifier("fn"));
        assert!(!is_bare_identifier("has.dot"));
        assert_eq!(quote("a\n\"\\\u{7}"), "\"a\\n\\\"\\\\\\u{7}\"");
    }
}
