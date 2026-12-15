//! Stable vocabulary for Mojito textual MIR schema version 1.
//!
//! This module owns canonical spelling, disassembly, parsing, and verified
//! artifact loading. Artifact syntax may not derive from Rust `Debug` output,
//! and semantic verification policy stays in `crate::mir::verify` — this
//! module only maps its findings to artifact source locations.

use super::{Const, MirInstr, MirIntrinsicSubscript, MirProgram, MirTerm, Proj, UseMode};
use mojito_common::token::Span;
use mojito_types::types::Ty;
use mojito_types::types::{ScalarKind, TyKind};
use std::collections::BTreeMap;
use std::fmt;

/// A successfully decoded MIR artifact and its assembly-source locations.
#[derive(Debug)]
pub struct ParsedArtifact {
    pub program: MirProgram,
    pub source_map: ArtifactSourceMap,
    /// The schema minor version the artifact was written at.
    pub minor: u16,
}

/// Byte spans in the assembly source, keyed by stable artifact paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtifactSourceMap {
    entries: BTreeMap<String, Span>,
}

impl ArtifactSourceMap {
    pub fn span(&self, path: &str) -> Option<Span> {
        self.entries.get(path).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, Span)> {
        self.entries
            .iter()
            .map(|(path, span)| (path.as_str(), *span))
    }
}

/// One source-located artifact syntax or structural error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactDiagnostic {
    pub span: Span,
    pub message: String,
    pub context: Vec<String>,
}

/// All recoverable diagnostics produced while parsing one artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactReport {
    pub source_name: String,
    pub diagnostics: Vec<ArtifactDiagnostic>,
}

impl fmt::Display for ArtifactReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} artifact error(s) in {}",
            self.diagnostics.len(),
            self.source_name
        )
    }
}

impl std::error::Error for ArtifactReport {}

/// Parse a Mojito MIR artifact without running semantic MIR verification.
/// [`load_artifact`] composes this decoding with the canonical verifier.
pub fn parse_artifact(
    input: &[u8],
    source_name: impl Into<String>,
) -> Result<ParsedArtifact, ArtifactReport> {
    parse::artifact(input, source_name.into())
}

/// Parse and semantically verify a Mojito MIR artifact — the loading gate
/// artifact execution sits behind.
///
/// An artifact older than MIR 1.281 may keep the type or span of a
/// register its body no longer names, which the verifier now refuses; it
/// loses them first ([`crate::mir::retire_unnamed_registers`]). One older
/// than 1.284 may keep a signature copy its declaration does not give, such
/// as no result; each declared body takes its declaration's copy first
/// ([`crate::mir::SignatureCopy::declared`]).
pub fn load_artifact(
    input: &[u8],
    source_name: impl Into<String>,
) -> Result<ParsedArtifact, ArtifactReport> {
    let source_name = source_name.into();
    let mut parsed = parse_artifact(input, source_name.clone())?;
    if parsed.minor < 281 {
        for (_, function) in &mut parsed.program.functions {
            crate::mir::retire_unnamed_registers(function);
        }
    }
    if parsed.minor < 284 {
        let program = &mut parsed.program;
        for (name, function) in &mut program.functions {
            if let Some(copy) = program.declarations.function(name).and_then(|declaration| {
                crate::mir::SignatureCopy::declared(declaration, |slot| {
                    crate::mir::body_slot_ty(function, slot)
                })
            }) {
                copy.apply(function);
            }
        }
    }
    verify_artifact(&parsed, source_name)?;
    Ok(parsed)
}

/// Run the canonical MIR semantic verifier on a parsed artifact, reporting
/// every finding at its artifact source location.
///
/// Verification policy stays in `crate::mir::verify`; this entry maps each
/// finding to the most precise assembly span the artifact's source map
/// records (block, then function, then the artifact root) and names the
/// resolved artifact path in the diagnostic context.
pub fn verify_artifact(
    parsed: &ParsedArtifact,
    source_name: impl Into<String>,
) -> Result<(), ArtifactReport> {
    let mut findings = parsed.program.invariant_errors.clone();
    findings.extend(super::verify::verify(&parsed.program));
    if findings.is_empty() {
        return Ok(());
    }
    let diagnostics = findings
        .into_iter()
        .map(|message| {
            let candidates = finding_candidates(
                parsed
                    .program
                    .functions
                    .iter()
                    .map(|(name, _)| name.as_str()),
                &message,
            );
            let (path, span) = resolve_candidate_span(&parsed.source_map, &candidates);
            ArtifactDiagnostic {
                span,
                message,
                context: vec![path],
            }
        })
        .collect();
    Err(ArtifactReport {
        source_name: source_name.into(),
        diagnostics,
    })
}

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
pub const VERSION_MINOR: u16 = 284;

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
    "param_list.address",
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
        MirInstr::ParamListAddress { .. } => "param_list.address",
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

/// Candidate source-map paths for one verifier finding, most precise first
/// and always ending at the artifact root.
///
/// The canonical verifier locates findings textually with the prefix
/// `MIR function '<name>'` (see the module documentation of
/// `crate::mir::verify`; this is the only consumer of that spelling). The name is matched against the program's own function
/// identities — longest match wins — instead of re-parsing quote syntax, so
/// a name containing a quote cannot mislocate a finding.
fn finding_candidates<'a>(names: impl IntoIterator<Item = &'a str>, message: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(rest) = message.strip_prefix("MIR function '") {
        let matched = names
            .into_iter()
            .filter(|name| {
                rest.strip_prefix(*name)
                    .is_some_and(|after| after.starts_with('\''))
            })
            .max_by_key(|name| name.len());
        if let Some(name) = matched {
            candidates.push(format!("function/{name}"));
        }
    }
    candidates.push("artifact".to_string());
    candidates
}

/// The first candidate path the source map locates. A decoded artifact always
/// marks its root, so the terminal `artifact` candidate resolves; the empty
/// span only backstops a hand-built map.
fn resolve_candidate_span(source_map: &ArtifactSourceMap, candidates: &[String]) -> (String, Span) {
    for path in candidates {
        if let Some(span) = source_map.span(path) {
            return (path.clone(), span);
        }
    }
    ("artifact".to_string(), (0, 0))
}

pub mod package;
mod parse;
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

    #[test]
    fn finding_candidates_rank_function_then_artifact() {
        assert_eq!(
            finding_candidates(["main"], "MIR function 'main': invalid register r9"),
            ["function/main", "artifact"]
        );
        assert_eq!(
            finding_candidates(
                ["main"],
                "MIR function 'main' has 1 variable names for 2 slots"
            ),
            ["function/main", "artifact"]
        );
        assert_eq!(
            finding_candidates(["main"], "program-level finding"),
            ["artifact"]
        );
        // Unknown names never invent paths.
        assert_eq!(
            finding_candidates(["main"], "MIR function 'other': x"),
            ["artifact"]
        );
    }

    #[test]
    fn finding_candidates_match_quoted_names_longest_first() {
        assert_eq!(
            finding_candidates(["tricky", "tricky': 2"], "MIR function 'tricky': 2': x"),
            ["function/tricky': 2", "artifact"]
        );
    }

    #[test]
    fn candidate_resolution_falls_back_to_the_artifact_root() {
        let parsed = parse_artifact(
            b"mojito-mir 1.0\nartifact { features: [], files: [], structs: [], decls: [], functions: [] }",
            "empty.mir",
        )
        .expect("parse empty artifact");
        let candidates = ["function/missing".to_string(), "artifact".to_string()];
        let (path, span) = resolve_candidate_span(&parsed.source_map, &candidates);
        assert_eq!(path, "artifact");
        assert_eq!(span, parsed.source_map.span("artifact").unwrap());
    }
}
