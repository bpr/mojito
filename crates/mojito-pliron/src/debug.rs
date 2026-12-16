//! Source-level LLVM debug information (Stage 6, S6.3).
//!
//! Debug information comes from op locations, as MLIR's LLVM translation
//! emits it for the pin: pliron-llvm's conversion
//! (`ToLLVMOptions::debug_info`) gives each function with a located op a
//! `DISubprogram` and every instruction a `!dbg` from the location of the
//! op it converts from, line 0 for an op without one. An op's location is
//! its MIR op's ([`crate::lower::Locator::locate`]): code a plain
//! `@always_inline` or automatically inlined callee brought keeps its own
//! line, scoped to an inlined subprogram named by the callee, `inlinedAt`
//! the call, and a `nodebug` callee's code is located at the call. The
//! level is the pin's `-g1`: line tables and inlined frames only.

use std::path::Path;

use pliron_llvm::metadata_conversions::to_llvm_ir::{
    DebugInfoOptions, DwarfEmissionKind, DwarfSourceLanguage,
};

use super::DebugInfo;

/// The conversion's debug data options at `level`: none, or the line
/// tables of a DWARF 5 compile unit, the pinned toolchain's default.
pub fn debug_options(level: DebugInfo) -> Option<DebugInfoOptions<'static>> {
    match level {
        DebugInfo::None => None,
        DebugInfo::Lines => Some(DebugInfoOptions {
            emission_kind: DwarfEmissionKind::LineTablesOnly,
            language: DwarfSourceLanguage::C,
            producer: "mojito".to_string(),
            optimized: false,
            directory: String::new(),
            dwarf_version: 5,
            source_text: pliron::utils::table::HMap::default(),
        }),
    }
}

/// The name a source label embeds as its `DIFile`: relative labels verbatim,
/// but an absolute label degrades to its file name — emitted artifacts must
/// stay byte-identical across build directories (the reproducibility
/// contract), and an absolute path baked into DWARF would break that.
/// Debuggers resolve the file through their source search paths instead.
pub fn dwarf_file_label(label: &str) -> &str {
    let path = Path::new(label);
    if !path.is_absolute() {
        return label;
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(label)
}

#[cfg(test)]
mod tests {
    use super::dwarf_file_label;

    #[test]
    fn pliron_dwarf_labels_never_embed_absolute_paths() {
        assert_eq!(
            dwarf_file_label("examples/mandel.mojo"),
            "examples/mandel.mojo"
        );
        assert_eq!(dwarf_file_label("-"), "-");
        assert_eq!(dwarf_file_label("/tmp/build/prog.mojo"), "prog.mojo");
        assert_eq!(dwarf_file_label("/"), "/");
    }
}
