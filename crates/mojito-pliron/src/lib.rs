//! Supported Pliron native backend below Mojito's verified-MIR waist.
//!
//! Compiles the checked scalar subset of verified, drop-elaborated MIR —
//! Int/UInt/Float64/Bool constants, every scalar operator and the builtin
//! conversions, keyword/default call binding, checked runtime traps through
//! `mjrt_trap`, blocks, branches, direct calls, recursion, and return — plus
//! strings, aggregates, and allocation (Stage 3) and Stage 4's exceptional
//! control flow and references: raising functions with tagged `{tag, ok,
//! err}` outcomes and explicit CFG edges, structural `try`/`except`/`else`/
//! `finally`, flag-guarded destruction consuming drop-elaborated MIR exactly
//! as emitted, references as verified place addresses, and test-lane
//! lifecycle-event tracing — to pliron's LLVM dialect and on to LLVM IR,
//! bitcode, objects, and host executables at `O0` or `release`. The CLI's
//! `run --backend pliron` executes the advertised subset through a temporary
//! executable; every unsupported construct fails with a contextual diagnostic
//! rather than falling back to the VM. The backend consumes `MirProgram`
//! facts exclusively; it imports no AST, HIR, or checker representation.
//! Pins, divergence policies, and design notes: `docs/notes/pliron-stage4.md`
//! (earlier stages: `pliron-stage1.md` through `pliron-stage3.md`).

use mojito_types::types::TyKind;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::op::Op;
use pliron::printable::Printable;

use std::path::Path;

use mojito_analysis::analysis::ConcretePipeline;
#[cfg(feature = "dialect")]
use mojito_common::token::LineIndex;
use mojito_common::token::SourceSpan;
use mojito_mir::mir::{
    ConcreteMir, LoweredMir, MirFunction, MirInstr, MirProgram, MirStructDeclaration, SourcePoint,
};
use mojito_native::native::mono::{MonoError, MonoErrorKind, SpecializedProgram};
use mojito_types::types::{Ty, TyArg};

pub use emit::link_object;
pub use mojito_native::native::target::{DebugInfo, EmitKind, NativeTarget, OptLevel};
pub use toolchain::{check_toolchain, set_runtime_override, toolchain_report};

pub mod capability;
pub mod inspect;
#[cfg(feature = "dialect")]
pub mod kgen_to_llvm;

mod artifact;
mod debug;
mod emit;
mod jit;
mod lower;
mod pipeline;
mod toolchain;

/// The concrete program as the elaborator over the dialects leaves it, a
/// module of `kgen.func` ops, with what the rest of its pipeline reads:
/// what the driver's `elaborate_generators` answers.
pub struct StagedProgram<'a> {
    /// The context holding `module`, its dialects registered.
    pub context: Context,
    /// The elaborator's module, before the passes of `pipeline`.
    pub module: ModuleOp,
    /// The instance each requested entry names.
    pub entries: HashMap<String, String>,
    /// The pipeline whose passes run over `module`, from the elaborated
    /// symbol passes on (`mojito_analysis::analysis::ELABORATED_SYMBOL_PASSES`).
    pub pipeline: ConcretePipeline,
    /// The symbols the compilation exports beside its entries.
    pub exports: &'a [String],
    /// Where a call site's span starts, which a `kgen.source_loc` reports.
    pub locate: &'a dyn Fn(&SourceSpan) -> Option<SourcePoint>,
}

/// Compile the call-graph closure of `options.entries` in a concrete
/// program to an LLVM-dialect module by the MIR-to-LLVM lowering.
///
/// It runs `lower-memory` last ([`mojito_mir::mir::lower_memory`]) and
/// lowers the resulting `LoweredMir`, as the VM does: entry registers,
/// stack allocations, GEPs, loads, and stores, never a slot or a place.
/// It verifies the constructed IR, runs the mem2reg/DCE cleanup pipeline,
/// and verifies again. `specialized` is the elaborator's output, which this backend never
/// elaborates again; every entry in `options.entries` must be one of its
/// entry roots. The supported-subset contract applies to the reachable set;
/// the first construct outside it fails compilation with a contextual
/// diagnostic.
///
/// # Panics
///
/// Panics if the verified MIR names a register or declaration absent from the
/// program it came from, which `mir::verify` rules out.
///
/// # Errors
///
/// A lowered program the lowered verifier refuses reports its findings as
/// invariant violations. [`NativeLowering::Dialects`] is refused by name:
/// it reads the elaborator's `kgen.func` ops ([`compile_staged`]).
pub fn compile(
    specialized: &SpecializedProgram,
    options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    check_invariants(&specialized.program)?;
    let lowered = lowered_memory(specialized.program.clone())?;
    let lowered = pipeline::timing("lower-to-llvm", || {
        lower_to_llvm(specialized, &lowered, options)
    })?;
    cleaned(lowered, specialized.entries.clone(), options)
}

/// Compile the concrete program `staged`, the elaborator's `kgen.func`
/// ops, to an LLVM-dialect module by the lowering through the dialects
/// ([`NativeLowering::Dialects`]).
///
/// The rest of the program's pipeline runs over the ops, and the whole of
/// it is lowered, or refused naming the first op no pass converts.
/// [`compile`]'s cleanup passes end it.
///
/// # Errors
///
/// What LLVM translation rejects is a failed instantiation, as the driver
/// reports it of the final concrete program. Every other refusal is as
/// [`compile`]'s. [`NativeLowering::Mir`] is refused by name.
pub fn compile_staged(
    staged: StagedProgram<'_>,
    options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    let entries = staged.entries.clone();
    let lowered = pipeline::timing("lower-to-llvm", || lower_staged_to_llvm(staged, options))?;
    cleaned(lowered, entries, options)
}

/// Lower `lowered`, [`mojito_mir::mir::lower_memory`]'s output over
/// `specialized`'s program, to a verified `llvm` dialect module.
///
/// [`compile`] does this between `lower-memory` and the cleanup passes, and
/// `scripts/bench-pliron-dialect` compares it with
/// [`lower_staged_to_llvm`].
///
/// # Errors
///
/// An entry the program does not hold, the first construct outside the
/// lowering's supported subset, and [`NativeLowering::Dialects`], which
/// lowers no program whose final passes have run.
pub fn lower_to_llvm(
    specialized: &SpecializedProgram,
    lowered: &LoweredMir,
    options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    if options.lowering != NativeLowering::Mir {
        return Err(unsupported(
            "lowering through the dialects of a program whose final passes have run",
        ));
    }
    lower_through_mir(
        lowered,
        &concrete_entries(&specialized.entries, options)?,
        options,
    )
}

/// Run the rest of the pipeline of `staged` over its `kgen.func` ops and
/// lower them to a verified `llvm` dialect module.
///
/// [`compile_staged`] does this before the cleanup passes, in two steps:
/// [`finish_staged_program`], then [`lower_finished_to_llvm`].
///
/// # Errors
///
/// As [`compile_staged`].
pub fn lower_staged_to_llvm(
    mut staged: StagedProgram<'_>,
    options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    refuse_from_mir(options)?;
    let entries = concrete_entries(&staged.entries, options)?;
    finish_through_dialects(&mut staged, options)?;
    lower_through_dialects(staged, &entries, options)
}

/// Run the rest of the pipeline of `staged` over its `kgen.func` ops, its
/// spans placed against `options.sources`.
///
/// It is the first step of [`lower_staged_to_llvm`], which
/// `scripts/bench-pliron-dialect` leaves out of the lowering it compares
/// with [`lower_to_llvm`], as the MIR path runs the same passes before
/// `lower-memory`.
///
/// # Errors
///
/// As [`compile_staged`], but for an entry the program does not hold.
pub fn finish_staged_program(
    staged: &mut StagedProgram<'_>,
    options: &CompileOptions,
) -> Result<(), PlironError> {
    refuse_from_mir(options)?;
    finish_through_dialects(staged, options)
}

/// Lower the `kgen.func` ops of `staged`, which [`finish_staged_program`]
/// has finished, to a verified `llvm` dialect module: the second step of
/// [`lower_staged_to_llvm`].
///
/// # Errors
///
/// As [`compile_staged`].
pub fn lower_finished_to_llvm(
    staged: StagedProgram<'_>,
    options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    refuse_from_mir(options)?;
    let entries = concrete_entries(&staged.entries, options)?;
    lower_through_dialects(staged, &entries, options)
}

/// Elaborate drop-elaborated MIR from `options.entries`, run the
/// post-elaboration pipeline over it, and compile it by `options.lowering`.
///
/// This is the entry for a root a caller requests by name (a scalar entry
/// under test), which the driver's cached concrete graph does not hold.
pub fn compile_mir(
    program: &MirProgram,
    options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    check_invariants(program)?;
    let pipeline = ConcretePipeline::Optimizing;
    match options.lowering {
        NativeLowering::Mir => {
            let specialized = mojito_native::native::mono::specialize(
                program,
                &options.entries,
                Some(&options.target),
            )
            .and_then(|concrete| {
                concrete.rewritten(&[], |program, roots| {
                    pipeline.run_before_final(program, roots)
                })
            })?
            .pruned(&[], mojito_analysis::analysis::eliminate_elaborated_symbols)?
            .rewritten(&[], |program, roots| pipeline.run_final(program, roots))?
            .pruned(&[], |program, roots| {
                pipeline.eliminate_symbols(program, roots);
            })?;
            compile(&specialized, options)
        }
        NativeLowering::Dialects => compile_mir_through_dialects(program, pipeline, options),
    }
}

/// Render the textual LLVM declarations of the runtime ABI contract table
/// (`mojito_native::native::rt_abi`): every exported data symbol and function,
/// in table order.
///
/// This is the declaration set generated code links against once it starts
/// calling the runtime (Stage 3); until then the backend tests pin it as the
/// mechanical LLVM-side rendering of the contract.
pub fn runtime_declarations() -> String {
    use mojito_native::native::rt_abi::{CAbiTy, RT_DATA_SYMBOLS, RT_SYMBOLS};

    #[allow(
        clippy::format_push_string,
        reason = "TODO: write! into the buffer instead"
    )]
    const fn llvm_ty(ty: CAbiTy) -> &'static str {
        match ty {
            CAbiTy::U32 => "i32",
            // LLVM integers are signless; U64 and I64 share i64.
            CAbiTy::U64 | CAbiTy::I64 => "i64",
            CAbiTy::F64 => "double",
            CAbiTy::PtrConstU8 | CAbiTy::PtrMutU8 => "ptr",
        }
    }

    use std::fmt::Write;

    let mut out = String::new();
    for (symbol, ty) in RT_DATA_SYMBOLS {
        let _ = writeln!(out, "@{symbol} = external global {}", llvm_ty(*ty));
    }
    for sig in RT_SYMBOLS {
        let ret = sig.ret.map_or("void", llvm_ty);
        let params: Vec<&str> = sig.params.iter().map(|(_, ty)| llvm_ty(*ty)).collect();
        let attrs = if sig.noreturn { " noreturn" } else { "" };
        let _ = writeln!(
            out,
            "declare {ret} @{}({}){attrs}",
            sig.symbol,
            params.join(", ")
        );
    }
    out
}

/// A program lowered to a verified `llvm` dialect module, by either
/// [`NativeLowering`], before the cleanup passes [`compile`] runs over it.
pub struct LoweredModule {
    context: Context,
    module: ModuleOp,
    functions: HashMap<String, FnMeta>,
    /// Whether the lowering declared `mjrt_unhandled_error`.
    unhandled_error_declared: bool,
}

/// A compiled LLVM-dialect module with its target, the MIR-name to
/// native-symbol map, and per-function debug facts. Canonical text is
/// rendered on demand by [`Self::plir_text`].
pub struct NativeModule {
    context: Context,
    module: ModuleOp,
    functions: HashMap<String, FnMeta>,
    entries: HashMap<String, String>,
    target: NativeTarget,
    exe_wrapper_added: bool,
    /// Whether body lowering declared `mjrt_unhandled_error` (the wrapper
    /// must not redeclare it).
    unhandled_error_declared: bool,
}

impl NativeModule {
    /// Canonical Pliron textual IR: the module cloned into a fresh context
    /// and printed, so the text depends only on the IR, not on the passes
    /// that built it. It includes the executable wrapper once
    /// [`Self::ensure_exe_wrapper`] has added it.
    pub fn plir_text(&self) -> Result<String, PlironError> {
        let fresh = &mut Context::new();
        let mut rewriter = pliron::irbuild::rewriter::IRRewriter::<
            pliron::irbuild::listener::DummyListener,
        >::default();
        let copy = pliron::irbuild::cloning::clone_operation_into_context(
            self.module.get_operation(),
            &self.context,
            fresh,
            &mut rewriter,
            &mut pliron::irbuild::cloning::IrMapping::new(),
        )
        .map_err(|error| PlironError {
            function: None,
            kind: PlironErrorKind::Emit(error.disp(&self.context).to_string()),
            location: None,
        })?;
        Ok(copy.disp(fresh).to_string())
    }

    /// Textual LLVM IR of the converted module.
    pub fn llvm_ir(&self, opt: OptLevel) -> Result<String, PlironError> {
        emit::llvm_ir(&self.context, self.module, &self.target, opt)
    }

    /// Write LLVM bitcode to `path`.
    pub fn write_bitcode(
        &self,
        path: &Path,
        opt: OptLevel,
        debug: DebugInfo,
    ) -> Result<(), PlironError> {
        emit::write_bitcode(&self.context, self.module, &self.target, path, opt, debug)
    }

    /// Write a relocatable object file to `path`, with its sidecar
    /// `<path>.link.tsv` manifest. The object contains the synthesized C
    /// `main` wrapper, so `link_object` (the CLI `link` verb) can turn it
    /// into an executable with nothing but the manifest and the runtime.
    pub fn write_object(
        &mut self,
        path: &Path,
        opt: OptLevel,
        debug: DebugInfo,
    ) -> Result<(), PlironError> {
        self.ensure_exe_wrapper()?;
        emit::write_object(&self.context, self.module, &self.target, path, opt, debug)
    }

    /// Link an executable at `path`. Requires a compiled zero-argument
    /// non-returning `main`; the synthesized C `main` wrapper checks in the
    /// linked `mojito-runtime` (referencing its version symbol), calls
    /// `__toplevel__` (when compiled), then `main`, then returns 0.
    pub fn write_executable(
        &mut self,
        path: &Path,
        opt: OptLevel,
        debug: DebugInfo,
    ) -> Result<(), PlironError> {
        self.ensure_exe_wrapper()?;
        emit::write_executable(&self.context, self.module, &self.target, path, opt, debug)
    }

    /// [`NativeModule::write_executable`] instrumented with `AddressSanitizer`
    /// (and its leak checking) — the sanitizer acceptance lane.
    pub fn write_executable_sanitized(
        &mut self,
        path: &Path,
        opt: OptLevel,
        debug: DebugInfo,
    ) -> Result<(), PlironError> {
        self.ensure_exe_wrapper()?;
        emit::write_executable_sanitized(&self.context, self.module, &self.target, path, opt, debug)
    }

    /// JIT-execute a compiled zero-argument value-returning MIR function and
    /// return its typed value. The differential harness's native side.
    pub fn jit_value(&self, entry: &str, opt: OptLevel) -> Result<JitValue, PlironError> {
        self.jit_value_with_symbols(entry, opt, &[])
    }

    /// [`NativeModule::jit_value`] with an explicit mapping from external
    /// symbols the module references (runtime-contract functions such as
    /// `mjrt_trap`) to in-process addresses. The differential harness passes
    /// the linked `mojito-runtime` exports so JIT resolution is deterministic.
    pub fn jit_value_with_symbols(
        &self,
        entry: &str,
        opt: OptLevel,
        symbols: &[(&str, u64)],
    ) -> Result<JitValue, PlironError> {
        if mojito_native::native::target::Triple::host() != Some(self.target.triple) {
            return Err(PlironError {
                function: None,
                kind: PlironErrorKind::Emit(format!(
                    "cannot JIT-execute target '{}' on this host",
                    self.target.triple.name()
                )),
                location: None,
            });
        }
        let concrete_entry = self.entries.get(entry).map_or(entry, String::as_str);
        let Some(meta) = self.functions.get(concrete_entry) else {
            return Err(PlironError {
                function: None,
                kind: PlironErrorKind::Emit(format!("function `{entry}` was not compiled")),
                location: None,
            });
        };
        if meta.outcome.is_some() {
            return Err(PlironError {
                function: Some(entry.to_string()),
                kind: PlironErrorKind::Emit(format!(
                    "cannot JIT-execute raising entry `{entry}` (tagged-outcome signature)"
                )),
                location: None,
            });
        }
        jit::run_value(
            &self.context,
            self.module,
            &self.target,
            &meta.mangled,
            meta.ret,
            opt,
            symbols,
        )
    }

    /// JIT-execute a compiled zero-argument `Int`-returning MIR function at
    /// `O0` and return its value.
    pub fn jit_i64(&self, entry: &str) -> Result<i64, PlironError> {
        match self.jit_value(entry, OptLevel::O0)? {
            JitValue::Int(value) => Ok(value),
            other => Err(PlironError {
                function: None,
                kind: PlironErrorKind::Emit(format!(
                    "entry `{entry}` returned {other:?}, not an Int"
                )),
                location: None,
            }),
        }
    }

    /// The native symbol a MIR function was mangled to, when compiled.
    pub fn mangled_name(&self, mir_name: &str) -> Option<&str> {
        let mir_name = self.entries.get(mir_name).map_or(mir_name, String::as_str);
        self.functions
            .get(mir_name)
            .map(|meta| meta.mangled.as_str())
    }

    /// Synthesize the executable's C `main` wrapper into the module (once;
    /// later calls are no-ops). `write_object` and the executable writers do
    /// this themselves; call it before `llvm_ir` or `write_bitcode` when the
    /// emitted artifact will be linked by hand, so the textual IR or bitcode
    /// resolves `main` exactly as `--emit exe` would. Requires a compiled
    /// zero-argument, non-returning `main` entry.
    pub fn ensure_exe_wrapper(&mut self) -> Result<(), PlironError> {
        if self.exe_wrapper_added {
            return Ok(());
        }
        let mut callees = Vec::new();
        let toplevel_name = self
            .entries
            .get("__toplevel__")
            .map_or("__toplevel__", String::as_str);
        if let Some(toplevel) = self.functions.get(toplevel_name) {
            callees.push((toplevel.mangled.clone(), toplevel.outcome));
        }
        let main_name = self.entries.get("main").map_or("main", String::as_str);
        let Some(main) = self.functions.get(main_name) else {
            return Err(PlironError {
                function: None,
                kind: PlironErrorKind::Emit(
                    "executable emission requires compiling entry `main`".to_string(),
                ),
                location: None,
            });
        };
        if main.n_params != 0 || main.returns_value {
            return Err(PlironError {
                function: Some("main".to_string()),
                kind: PlironErrorKind::Emit(
                    "executable emission requires a zero-argument, non-returning `main`"
                        .to_string(),
                ),
                location: None,
            });
        }
        callees.push((main.mangled.clone(), main.outcome));
        lower::synthesize_exe_wrapper(
            &mut self.context,
            self.module,
            &callees,
            self.unhandled_error_declared,
        )?;
        lower::stamp_target_attributes(&self.context, self.module, &self.target);
        verify_module(&self.context, self.module)?;
        self.exe_wrapper_added = true;
        Ok(())
    }
}

/// Per-compiled-function facts retained for emission and the JIT harness.
struct FnMeta {
    mangled: String,
    returns_value: bool,
    n_params: usize,
    ret: RetKind,
    /// The tagged-outcome storage layout and error-slot offset of a raising
    /// function (the executable wrapper reports a propagated error; the JIT
    /// refuses raising entries).
    outcome: Option<(mojito_native::native::layout::Layout, u64)>,
}

impl FnMeta {
    /// The facts of a function of `n_params` parameters, compiled to
    /// `signature`.
    fn of(signature: &lower::FnSignature, n_params: usize) -> Self {
        Self {
            mangled: signature.mangled.clone(),
            returns_value: signature.returns_value,
            n_params,
            ret: signature.ret,
            outcome: signature
                .outcome
                .as_ref()
                .map(|outcome| (outcome.layout, outcome.err_offset)),
        }
    }
}

/// A typed result of a JIT-executed entry, tagged by the entry's [`RetKind`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JitValue {
    Int(i64),
    UInt(u64),
    Float64(f64),
    Bool(bool),
}

/// The native return-value kind of a compiled function, derived from its
/// checked MIR return type. Drives the typed JIT harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetKind {
    /// `TyKind::None` — no return value.
    Void,
    /// `Int` — signed i64.
    I64,
    /// `UInt` — the i64 bits reinterpret as u64.
    U64,
    /// `Float64` — f64.
    F64,
    /// `Bool` — i1 (read as u8, low bit significant).
    Bool,
    /// A `Pointer` — an opaque pointer. Compiles; the value-comparing JIT
    /// harness refuses to read it (a raw address has no VM display analog).
    Ptr,
    /// A width-1 SIMD scalar alias (`Scalar[dtype]`): the
    /// native return is the lane type; the JIT reads it back as the VM's
    /// mathematical lane value (sign/zero-extended integer, f64 view of a
    /// `Float32`; a `Float16` return is refused).
    Sized(mojito_ast::ast::Dtype),
}

/// A checked runtime trap the native backend guards explicitly.
///
/// Trap blocks call the runtime's `mjrt_trap` with [`TrapCategory::code`]; the
/// runtime reports on stderr and exits with [`TrapCategory::exit_code`], so a
/// trapping native executable's exit status identifies the category. The
/// scalar categories map onto the VM's `RuntimeError::TypeError` message for
/// differential comparison; the runtime-service categories have no VM analog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapCategory {
    /// `//` or `%` with a zero divisor on Int/UInt.
    DivModZero,
    /// `mjrt_alloc` exhaustion or invalid alignment.
    AllocFailure,
    /// `mjrt_write_stdout` failure.
    StdoutFailure,
    /// An uncaught `raise` — `mjrt_unhandled_error` reports the message on
    /// stderr and exits with this category's code (no `try` lowering exists
    /// before Stage 4, so every runtime raise is dynamically unhandled).
    UnhandledError,
    /// `mjrt_read_line` stdin read failure (EOF is not a failure).
    StdinFailure,
    /// An uncatchable language-level `abort` with a separately reported
    /// dynamic message.
    Abort,
    PointerDangling,
    PointerUseAfterFree,
    PointerDoubleFree,
    UninitRead,
    VariantTagMismatch,
}

impl TrapCategory {
    const ALL: [Self; 11] = [
        Self::DivModZero,
        Self::AllocFailure,
        Self::StdoutFailure,
        Self::UnhandledError,
        Self::StdinFailure,
        Self::Abort,
        Self::PointerDangling,
        Self::PointerUseAfterFree,
        Self::PointerDoubleFree,
        Self::UninitRead,
        Self::VariantTagMismatch,
    ];

    /// Stable small code of this category (used in exit codes and manifests),
    /// in lockstep with the `rt_abi` trap constants.
    pub const fn code(self) -> u8 {
        use mojito_native::native::rt_abi;
        let code = match self {
            Self::DivModZero => rt_abi::TRAP_DIV_MOD_ZERO,
            Self::AllocFailure => rt_abi::TRAP_ALLOC_FAILURE,
            Self::StdoutFailure => rt_abi::TRAP_STDOUT_FAILURE,
            Self::UnhandledError => rt_abi::TRAP_UNHANDLED_ERROR,
            Self::StdinFailure => rt_abi::TRAP_STDIN_FAILURE,
            Self::Abort => rt_abi::TRAP_ABORT,
            Self::PointerDangling => rt_abi::TRAP_POINTER_DANGLING,
            Self::PointerUseAfterFree => rt_abi::TRAP_POINTER_USE_AFTER_FREE,
            Self::PointerDoubleFree => rt_abi::TRAP_POINTER_DOUBLE_FREE,
            Self::UninitRead => rt_abi::TRAP_UNINIT_READ,
            Self::VariantTagMismatch => rt_abi::TRAP_VARIANT_TAG_MISMATCH,
        };
        code as u8
    }

    /// The process exit status a native trap reports: `64 + code`.
    pub const fn exit_code(self) -> u8 {
        64 + self.code()
    }

    /// The category a trapping native process reported, if any.
    pub fn from_exit_code(code: i32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| i32::from(category.exit_code()) == code)
    }

    /// The runtime's stderr text for this category (`trap_message` in
    /// `crates/mojito-runtime`; the scalar categories reuse the VM's
    /// runtime-error text so both backends diagnose identically).
    pub const fn runtime_message(self) -> &'static str {
        match self {
            Self::DivModZero => "integer division or modulo by zero",
            Self::AllocFailure => "allocation failed",
            Self::StdoutFailure => "stdout write failed",
            Self::UnhandledError => "unhandled error",
            Self::StdinFailure => "stdin read failed",
            Self::Abort => "abort",
            Self::PointerDangling => "vm: dereference of dangling Pointer",
            Self::PointerUseAfterFree => "vm: use after Pointer deallocation",
            Self::PointerDoubleFree => "vm: double free of Pointer allocation",
            Self::UninitRead => "vm: read of uninitialized memory",
            Self::VariantTagMismatch => "Variant tag mismatch",
        }
    }

    /// The VM `RuntimeError::TypeError` message this trap mirrors, for the
    /// categories with a VM analog.
    pub fn vm_message(self) -> Option<&'static str> {
        matches!(
            self,
            Self::DivModZero
                | Self::PointerDangling
                | Self::PointerUseAfterFree
                | Self::PointerDoubleFree
                | Self::UninitRead
                | Self::VariantTagMismatch
        )
        .then(|| self.runtime_message())
    }

    /// The category whose VM message `message` carries, if any.
    pub fn from_vm_message(message: &str) -> Option<Self> {
        [
            Self::DivModZero,
            Self::PointerDangling,
            Self::PointerUseAfterFree,
            Self::PointerDoubleFree,
            Self::UninitRead,
            Self::VariantTagMismatch,
        ]
        .into_iter()
        .find(|category| {
            category
                .vm_message()
                .is_some_and(|text| message.contains(text))
        })
        .or_else(|| {
            message
                .contains("Variant holds '")
                .then_some(Self::VariantTagMismatch)
        })
    }
}

/// Options for a native compilation.
pub struct CompileOptions {
    /// MIR symbol names to compile from; the backend compiles the transitive
    /// call-graph closure of these entries and applies its supported-subset
    /// contract to that reachable set only. The CLI passes `main` (plus
    /// `__toplevel__` when present); the differential harness passes the
    /// pure scalar entry under test.
    pub entries: Vec<String>,
    /// `(source name, source text)` pairs used to convert MIR span byte
    /// offsets into line/column locations for diagnostics and IR locations.
    pub sources: Vec<(String, String)>,
    /// The checked native target. Its triple and pinned data-layout string
    /// stamp every emitted LLVM module; JIT execution requires the host.
    pub target: NativeTarget,
    /// Emit ordered lifecycle-event reports (`mjrt_trace`) at destructor
    /// dispatches, consumes, raises, and catches. Test-lane only: default
    /// emission never traces, and the trace writes to stderr so stdout byte
    /// parity is untouched.
    pub trace_lifecycle: bool,
    /// The lowering that takes the concrete program to the `llvm` dialect.
    pub lowering: NativeLowering,
}

/// The two lowerings of a concrete program to the `llvm` dialect
/// (`docs/notes/dialect-lowering.md`).
///
/// The default is the production path: [`Self::Dialects`] in a build with
/// the `dialect` feature, which `backend-pliron` turns on, and [`Self::Mir`]
/// in one without it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NativeLowering {
    /// The MIR-to-LLVM lowering (`lower/`) of the concrete MIR `mono`
    /// elaborates.
    #[cfg_attr(not(feature = "dialect"), default)]
    Mir,
    /// The lowering through the dialects: the elaborator's `kgen.func` ops,
    /// the rest of the pipeline run over them, lowered by upstream's
    /// `LowerToLLVMPipeline` (`kgen_to_llvm`), whole or refused naming the
    /// first op no pass converts. It needs the `dialect` feature.
    #[cfg_attr(feature = "dialect", default)]
    Dialects,
}

impl NativeLowering {
    /// The lowering `name` spells: `mir` or `dialects`.
    ///
    /// # Errors
    ///
    /// Any other name.
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "mir" => Ok(Self::Mir),
            "dialects" => Ok(Self::Dialects),
            other => Err(format!(
                "unknown native lowering '{other}' (expected mir or dialects)"
            )),
        }
    }
}

/// A native-compilation failure with enough context to act on: the MIR
/// function it arose in (unmangled), the failure kind, and the source span
/// when the instruction carried one.
#[derive(Debug)]
pub struct PlironError {
    pub function: Option<String>,
    pub kind: PlironErrorKind,
    pub location: Option<SourceSpan>,
}

impl PlironError {
    fn render_location(&self, sources: &[(String, String)]) -> Option<String> {
        let span = self.location.as_ref()?;
        let name = span.source.as_deref()?;
        let rendered = if let Some((_, text)) = sources.iter().find(|(n, _)| n == name)
            && let Some((line, column)) = mojito_common::token::line_column(text, span.span.0)
        {
            format!("{name}:{line}:{column}")
        } else {
            format!("{name}:{}..{}", span.span.0, span.span.1)
        };
        Some(rendered)
    }

    /// Render with line/column resolution against the compilation's sources.
    ///
    /// A failed instantiation reads as the driver prints one of the final
    /// concrete program (`MonoError`).
    #[allow(
        clippy::format_push_string,
        reason = "TODO: write! into the buffer instead"
    )]
    pub fn display_with_sources(&self, sources: &[(String, String)]) -> String {
        if let PlironErrorKind::Instantiation { construct } = &self.kind {
            let failed = MonoError {
                kind: MonoErrorKind::Instantiation,
                function: self.function.clone(),
                construct: construct.clone(),
            };
            return format!("Elaboration error: {failed}");
        }
        let mut out = String::from("pliron backend: ");
        if let Some(function) = &self.function {
            out.push_str(&format!("in `{function}`: "));
        }
        out.push_str(&self.kind.to_string());
        if let Some(loc) = self.render_location(sources) {
            out.push_str(&format!(" at {loc}"));
        }
        out
    }
}

impl fmt::Display for PlironError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_with_sources(&[]))
    }
}

impl std::error::Error for PlironError {}

impl From<MonoError> for PlironError {
    fn from(error: MonoError) -> Self {
        Self {
            function: error.function,
            kind: PlironErrorKind::Unsupported {
                construct: error.construct,
            },
            location: None,
        }
    }
}

/// The failure categories of the native backend.
#[derive(Debug)]
pub enum PlironErrorKind {
    /// A construct outside the advertised scalar subset.
    Unsupported { construct: String },
    /// A function instance LLVM translation rejects.
    Instantiation { construct: String },
    /// An integer literal that does not fit its materialization target.
    LiteralOutOfRange {
        literal: String,
        target: &'static str,
    },
    /// The producer handed over a program with MIR invariant errors.
    InvariantViolations(Vec<String>),
    /// The pliron verifier rejected constructed or converted IR.
    Verify(String),
    /// LLVM conversion, bitcode/object/executable emission, or JIT failure.
    Emit(String),
}

impl fmt::Display for PlironErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { construct } => {
                write!(f, "unsupported {construct}")
            }
            Self::Instantiation { construct } => f.write_str(construct),
            Self::LiteralOutOfRange { literal, target } => {
                write!(f, "integer literal {literal} does not fit {target}")
            }
            Self::InvariantViolations(errors) => {
                write!(f, "MIR invariant violations: {}", errors.join("; "))
            }
            Self::Verify(message) => write!(f, "IR verification failed: {message}"),
            Self::Emit(message) => write!(f, "emission failed: {message}"),
        }
    }
}

/// The transitive call-graph closure of `entries`: direct `MirInstr::Call`
/// edges (a constructor call names its `__init__`, a method call its
/// method), and lifecycle edges — every struct type a
/// reachable function mentions (transitively through declared field types)
/// contributes its compiled `__deinit__`/`__copyinit__`, because drops and
/// copies execute those bodies without any call instruction naming them.
/// Edges to names with no MIR function (builtins, unknowns) are left for body
/// lowering to reject with per-call context.
fn reachable_set<'p>(
    program: &'p MirProgram,
    entries: &[String],
) -> Result<HashSet<&'p str>, PlironError> {
    let functions: HashMap<&str, &MirFunction> = program
        .functions
        .iter()
        .map(|(name, function)| (name.as_str(), function))
        .collect();
    let structs: HashMap<&str, &MirStructDeclaration> = program
        .declarations
        .structs
        .iter()
        .map(|decl| (decl.name.as_str(), decl))
        .collect();
    let declarations: HashMap<&str, &mojito_mir::mir::MirFunctionDeclaration> = program
        .declarations
        .functions
        .iter()
        .map(|decl| (decl.lowered_name.as_str(), decl))
        .collect();
    let mut reachable = HashSet::new();
    let mut queue = VecDeque::new();
    for entry in entries {
        let Some((name, _)) = functions.get_key_value(entry.as_str()) else {
            return Err(PlironError {
                function: None,
                kind: PlironErrorKind::Unsupported {
                    construct: format!("entry function `{entry}` (not found in the MIR program)"),
                },
                location: None,
            });
        };
        if reachable.insert(*name) {
            queue.push_back(*name);
        }
    }
    let mut seen_structs: HashSet<&str> = HashSet::new();
    while let Some(name) = queue.pop_front() {
        let function = functions[name];
        // The signature is the declaration's, its receiver and collectors
        // typed by the body's entries.
        let declared = declarations.get(name).into_iter().flat_map(|declaration| {
            declaration
                .param_types
                .iter()
                .chain(std::iter::once(&declaration.ret_ty))
        });
        let mut discovered = Vec::new();
        for ty in declared
            .chain(function.var_tys.values())
            .chain(function.reg_types.values())
        {
            collect_struct_types(ty, &structs, &mut seen_structs, &mut discovered);
        }
        for struct_name in discovered {
            for method in ["__deinit__", "__copyinit__"] {
                let Some(lifecycle) = structs
                    .get(struct_name)
                    .and_then(|declaration| declaration.member(method))
                else {
                    continue;
                };
                if let Some((callee, _)) = functions.get_key_value(lifecycle)
                    && reachable.insert(*callee)
                {
                    queue.push_back(*callee);
                }
            }
        }
        // An omitted argument whose default is a recorded constructor
        // (`dir: Optional[String] = None`) calls it from the caller's
        // lowering: an edge no call instruction spells. A lowered default
        // function is called by the call that leaves the slot out.
        if let Some(declaration) = declarations.get(name) {
            for default in declaration.defaults.iter().flatten() {
                use mojito_checked::checked::CheckedConst;
                if let CheckedConst::Construct { target, .. } = default
                    && let Some((callee, _)) = functions.get_key_value(target.as_str())
                    && reachable.insert(*callee)
                {
                    queue.push_back(*callee);
                }
            }
        }
        visit_call_edges(&function.body, &functions, &mut reachable, &mut queue);
    }
    Ok(reachable)
}

/// Collect the call edges under `blocks` into the reachability worklist,
/// recursing into every region (call sites inside an arm, a loop body, or a
/// `try` part execute like any other).
fn visit_call_edges<'p>(
    block: &'p mojito_mir::mir::MirBlock,
    functions: &HashMap<&'p str, &'p MirFunction>,
    reachable: &mut HashSet<&'p str>,
    queue: &mut VecDeque<&'p str>,
) {
    for instr in &block.instrs {
        for region in mojito_mir::mir::instruction_regions(instr) {
            visit_call_edges(region, functions, reachable, queue);
        }
        if matches!(&instr.instr, MirInstr::Try { .. }) {
            continue;
        }
        let mut edges = CallEdges {
            functions,
            targets: Vec::new(),
        };
        edges.dispatch_edges(instr);
        edges.lifecycle_edges(instr);
        for callee in edges.targets {
            if reachable.insert(callee) {
                queue.push_back(callee);
            }
        }
    }
}

/// The callees one instruction reaches, gathered by [`visit_call_edges`].
struct CallEdges<'p, 'a> {
    functions: &'a HashMap<&'p str, &'p MirFunction>,
    targets: Vec<&'p str>,
}

impl<'p> CallEdges<'p, '_> {
    fn push_named(&mut self, name: &str) {
        if let Some((callee, _)) = self.functions.get_key_value(name) {
            self.targets.push(*callee);
        }
    }

    /// The edges of a call: the callee it names.
    fn dispatch_edges(&mut self, instr: &'p MirInstr) {
        if let MirInstr::Call { func, .. } = instr
            && let Some((callee, _)) = self.functions.get_key_value(func.0.as_str())
        {
            self.targets.push(*callee);
        }
    }

    /// The edges of an instruction that names its targets as symbols: a
    /// closure, a constant function, and the
    /// constructors and destructors a copy, a move, a store, or a destroy
    /// names.
    fn lifecycle_edges(&mut self, instr: &'p MirInstr) {
        match instr {
            // A retained callable names its lifted body on the
            // instruction; the per-target thunk calls it, so the body
            // must be declared and compiled even when every invocation
            // is indirect.
            MirInstr::MakeClosure {
                function: target, ..
            } => self.push_named(target),
            MirInstr::Const {
                k: mojito_mir::mir::Const::Function(function),
                ..
            } => {
                self.push_named(function);
            }
            // A closed constant holding a function (a frozen `OptionalReg`
            // of one, a static array of callables) stores its thunk.
            MirInstr::Const {
                k: mojito_mir::mir::Const::Value(value),
                ..
            }
            | MirInstr::GlobalConstant {
                value: mojito_mir::mir::Const::Value(value),
                ..
            } => {
                for function in value.func_symbols() {
                    self.push_named(&function.symbol);
                }
            }
            // A copy or a `^` transfer runs the constructor it names, and
            // a variant construction moves its payload by the constructor
            // it names.
            MirInstr::UseVar {
                mode: mojito_mir::mir::UseMode::Move | mojito_mir::mir::UseMode::Copy,
                constructor: Some(constructor),
                ..
            }
            | MirInstr::CopyValue {
                constructor: Some(constructor),
                ..
            }
            | MirInstr::MakeVariant {
                constructor: Some(constructor),
                ..
            }
            | MirInstr::VariantCopy {
                constructor: Some(constructor),
                ..
            } => self.push_named(constructor),
            _ => {}
        }
    }
}

/// Record every declared struct name `ty` mentions — transitively through
/// declared field types — that `seen` has not recorded yet, appending fresh
/// names to `discovered`.
fn collect_struct_types<'p>(
    ty: &'p Ty,
    structs: &HashMap<&'p str, &'p MirStructDeclaration>,
    seen: &mut HashSet<&'p str>,
    discovered: &mut Vec<&'p str>,
) {
    match ty.kind() {
        struct_ty if let Some((name, args)) = struct_ty.as_non_simd_struct() => {
            if let Some((key, decl)) = structs.get_key_value(name.as_str())
                && seen.insert(*key)
            {
                discovered.push(*key);
                for (_, field) in &decl.fields {
                    collect_struct_types(field, structs, seen, discovered);
                }
            }
            for arg in args {
                if let TyArg::Ty(inner) = arg {
                    collect_struct_types(inner, structs, seen, discovered);
                }
            }
        }
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) | TyKind::Variant(elements) => {
            for element in elements {
                collect_struct_types(element, structs, seen, discovered);
            }
        }
        pointer if let Some((element, _)) = pointer.pointer_layout() => {
            collect_struct_types(element, structs, seen, discovered);
        }
        TyKind::Ref(ref_ty) => collect_struct_types(&ref_ty.referent, structs, seen, discovered),
        _ => {}
    }
}

/// Run the pliron verifier over the whole module.
fn verify_module(context: &Context, module: ModuleOp) -> Result<(), PlironError> {
    pliron::op::verify_op(&module, context).map_err(|error| {
        if std::env::var_os("MOJITO_PLIRON_DUMP_ON_VERIFY_ERROR").is_some() {
            eprintln!("verify debug: {error:?}");
            eprintln!("{}", module.get_operation().disp(context));
        }
        PlironError {
            function: None,
            kind: PlironErrorKind::Verify(error.disp(context).to_string()),
            location: None,
        }
    })
}

/// Refuse a program whose producer recorded invariant errors.
fn check_invariants(program: &MirProgram) -> Result<(), PlironError> {
    if program.invariant_errors.is_empty() {
        return Ok(());
    }
    Err(PlironError {
        function: None,
        kind: PlironErrorKind::InvariantViolations(program.invariant_errors.clone()),
        location: None,
    })
}

/// Lower the call-graph closure of `concrete_entries` in `program` from
/// MIR ([`NativeLowering::Mir`]).
fn lower_through_mir(
    program: &MirProgram,
    concrete_entries: &[String],
    options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    let reachable = reachable_set(program, concrete_entries)?;

    let mut context = Context::new();
    let locator = lower::Locator::new(&context, &options.sources);
    let module = ModuleOp::new(&mut context, "mojito".try_into().expect("valid identifier"));
    let mut shared = lower::ModuleShared::new(module);
    let declarations: HashMap<String, mojito_mir::mir::MirFunctionDeclaration> = program
        .declarations
        .functions
        .iter()
        .map(|decl| (decl.lowered_name.clone(), decl.clone()))
        .collect();
    let struct_decls: HashMap<&str, &MirStructDeclaration> = program
        .declarations
        .structs
        .iter()
        .map(|decl| (decl.name.as_str(), decl))
        .collect();
    let struct_index = mojito_mir::mir::struct_field_index(&program.declarations);
    let layout = mojito_native::native::layout::LayoutCx {
        target: &options.target,
        structs: &struct_index,
    };

    let reachable_functions: Vec<(&str, &MirFunction)> = program
        .functions
        .iter()
        .filter(|(name, _)| reachable.contains(name.as_str()))
        .map(|(name, function)| (name.as_str(), function))
        .collect();
    // Declare every reachable function first (program order, so output is
    // deterministic and calls may reference any of them), then lower bodies.
    let mut signatures = HashMap::new();
    let mut functions = HashMap::new();
    let mut declared = Vec::new();
    for &(name, function) in &reachable_functions {
        let (func_op, signature) = lower::declare_function(
            &mut context,
            module,
            name,
            function,
            declarations.get(name),
            &layout,
            &program.declarations,
        )?;
        functions.insert(name.to_string(), FnMeta::of(&signature, function.n_params));
        signatures.insert(name.to_string(), signature);
        declared.push((name, function, func_op));
    }
    let env = lower::LowerEnv {
        signatures: &signatures,
        declarations: &declarations,
        struct_decls: &struct_decls,
        mir_declarations: &program.declarations,
        layout,
        locator: &locator,
        trace_lifecycle: options.trace_lifecycle,
    };
    for (name, function, func_op) in declared {
        lower::lower_body(&mut context, name, function, func_op, &env, &mut shared)?;
    }

    // Region lowering leaves unreachable blocks, the continuation of a
    // region op none of whose regions falls off; pliron's dominance
    // verifier does not tolerate value uses inside unreachable blocks, so
    // prune them before verifying.
    let mut rewriter =
        pliron::irbuild::rewriter::IRRewriter::<pliron::irbuild::listener::Recorder>::default();
    pliron::opts::simplify_cfg::remove_blocks_inside_op(
        module.get_operation(),
        &mut context,
        &mut rewriter,
    );

    pipeline::timing("verify-module", || verify_module(&context, module))?;

    Ok(LoweredModule {
        context,
        module,
        functions,
        unhandled_error_declared: shared.declared_rt("mjrt_unhandled_error"),
    })
}

/// Lower the whole of `staged` through the dialects
/// ([`NativeLowering::Dialects`]).
#[cfg(feature = "dialect")]
fn lower_through_dialects(
    staged: StagedProgram<'_>,
    concrete_entries: &[String],
    options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    kgen_to_llvm::lower_native(staged, concrete_entries, options)
}

/// Run the rest of the pipeline of `staged` over its ops
/// ([`kgen_to_llvm::finish_staged`]), its spans placed against
/// `options.sources`.
#[cfg(feature = "dialect")]
fn finish_through_dialects(
    staged: &mut StagedProgram<'_>,
    options: &CompileOptions,
) -> Result<(), PlironError> {
    let sources = SourceLines::new(&options.sources);
    kgen_to_llvm::finish_staged(staged, &|span| sources.point(span))
}

/// A build without the `dialect` feature has no lowering through the
/// dialects, so it refuses one by name.
#[cfg(not(feature = "dialect"))]
fn finish_through_dialects(
    _staged: &mut StagedProgram<'_>,
    _options: &CompileOptions,
) -> Result<(), PlironError> {
    Err(without_dialects())
}

/// A build without the `dialect` feature has no lowering through the
/// dialects, so it refuses one by name.
#[cfg(not(feature = "dialect"))]
fn lower_through_dialects(
    _staged: StagedProgram<'_>,
    _concrete_entries: &[String],
    _options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    Err(without_dialects())
}

/// [`compile_mir`] through the dialects: `program`'s generators elaborated
/// from `options.entries` ([`mojito_native::native::elaborate::elaborate`])
/// and compiled ([`compile_staged`]), its spans and call sites placed
/// against `options.sources`.
#[cfg(feature = "dialect")]
fn compile_mir_through_dialects(
    program: &MirProgram,
    pipeline: ConcretePipeline,
    options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    let sources = SourceLines::new(&options.sources);
    let locate = |span: &SourceSpan| sources.point(span);
    let mut context = Context::new();
    mojito_dialect::register(&mut context).map_err(|error| PlironError {
        function: None,
        kind: PlironErrorKind::Unsupported {
            construct: error.disp(&context).to_string(),
        },
        location: None,
    })?;
    let elaborated = mojito_native::native::elaborate::elaborate(
        &mut context,
        &locate,
        Some((
            &locate,
            mojito_dialect::lowering_detail::PlacementFor::Lowering,
        )),
        program,
        None,
        &options.entries,
        mojito_native::native::elaborate::ElaboratorOptions {
            target: Some(&options.target),
            optimize_interpreter: pipeline == ConcretePipeline::Mandatory,
        },
    )
    .and_then(mojito_native::native::elaborate::Elaborated::whole)?;
    let staged = StagedProgram {
        context,
        module: elaborated.module,
        entries: elaborated.entries,
        pipeline,
        exports: &[],
        locate: &locate,
    };
    compile_staged(staged, options)
}

/// A build without the `dialect` feature has no lowering through the
/// dialects, so it refuses one by name.
#[cfg(not(feature = "dialect"))]
fn compile_mir_through_dialects(
    _program: &MirProgram,
    _pipeline: ConcretePipeline,
    _options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    Err(without_dialects())
}

/// The refusal of a lowering through the dialects in a build without them.
#[cfg(not(feature = "dialect"))]
fn without_dialects() -> PlironError {
    unsupported("lowering through the dialects in a build without the `pliron-dialect` feature")
}

/// Run the cleanup passes over the module `lowered`, whose requested
/// entries name the instances `entries` maps them to, stamp it for the
/// target, and verify it.
fn cleaned(
    lowered: LoweredModule,
    entries: HashMap<String, String>,
    options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    let LoweredModule {
        mut context,
        module,
        functions,
        unhandled_error_declared,
    } = lowered;
    pipeline::timing("pliron-passes", || {
        pipeline::Pipeline::run_pliron_passes(&mut context, module)
    })?;
    lower::stamp_target_attributes(&context, module, &options.target);
    pipeline::timing("verify-cleaned-module", || verify_module(&context, module))?;

    pliron::builtin::given_names::erase_given_names(&context, module.get_operation());

    Ok(NativeModule {
        context,
        module,
        functions,
        entries,
        target: options.target.clone(),
        exe_wrapper_added: false,
        unhandled_error_declared,
    })
}

/// `program` through `lower-memory`, the form both lowerings read.
fn lowered_memory(program: ConcreteMir) -> Result<LoweredMir, PlironError> {
    pipeline::timing("lower-memory", || mojito_mir::mir::lower_memory(program)).map_err(
        |findings| PlironError {
            function: None,
            kind: PlironErrorKind::InvariantViolations(findings),
            location: None,
        },
    )
}

/// The symbol each of `options.entries` has, by the instance `entries`
/// maps it to.
fn concrete_entries(
    entries: &HashMap<String, String>,
    options: &CompileOptions,
) -> Result<Vec<String>, PlironError> {
    options
        .entries
        .iter()
        .map(|entry| {
            entries.get(entry).cloned().ok_or_else(|| {
                unsupported(&format!(
                    "entry function `{entry}` (not found in the MIR program)"
                ))
            })
        })
        .collect()
}

/// Refuse a lowering of the elaborator's `kgen.func` ops by `options` when
/// it names the lowering from MIR.
fn refuse_from_mir(options: &CompileOptions) -> Result<(), PlironError> {
    if options.lowering == NativeLowering::Dialects {
        Ok(())
    } else {
        Err(unsupported(
            "lowering from MIR of the elaborator's `kgen.func` ops",
        ))
    }
}

/// The refusal of `construct`, which no function or span places.
fn unsupported(construct: &str) -> PlironError {
    PlironError {
        function: None,
        kind: PlironErrorKind::Unsupported {
            construct: construct.to_string(),
        },
        location: None,
    }
}

/// The line index of each source text of a compile, by name.
///
/// It is where the lowering through the dialects places a span
/// ([`kgen_to_llvm::finish_staged`]), and an elaboration given it places
/// its generators by it as it imports them
/// (`mojito_native::native::elaborate::elaborate`).
#[cfg(feature = "dialect")]
pub struct SourceLines<'s>(Vec<(&'s str, LineIndex)>);

#[cfg(feature = "dialect")]
impl<'s> SourceLines<'s> {
    /// The index of `sources`, a compile's [`CompileOptions::sources`].
    pub fn new(sources: &'s [(String, String)]) -> Self {
        let indexed = sources
            .iter()
            .map(|(name, text)| (name.as_str(), LineIndex::new(text)));
        Self(indexed.collect())
    }

    /// Where `span` starts, `None` when no text of the compile holds it.
    pub fn point(&self, span: &SourceSpan) -> Option<SourcePoint> {
        let label = span.source.as_deref()?;
        let (_, lines) = self.0.iter().find(|(name, _)| *name == label)?;
        let (line, column) = lines.line_column(span.span.0);
        Some(SourcePoint {
            line: i64::try_from(line).ok()?,
            column: i64::try_from(column).ok()?,
            file: label.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_mir::mir::Reg;
    use mojito_types::symbol_ref::SymbolRef;

    /// "Invalid IR fails verification": a value-returning function whose body
    /// returns nothing is rejected by the pliron verifier as a
    /// [`PlironErrorKind::Verify`] diagnostic, never a panic.
    #[test]
    fn pliron_verify_rejects_invalid_ir() {
        use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
        use pliron::builtin::types::{IntegerType, Signedness};
        use pliron::op::Op;
        use pliron_llvm::ops::{FuncOp, ReturnOp};
        use pliron_llvm::types::FuncType;

        let mut context = Context::new();
        let module = ModuleOp::new(&mut context, "bad".try_into().expect("identifier"));
        let i64_ty = IntegerType::get(&context, 64, Signedness::Signless);
        let func_ty = FuncType::get(&context, i64_ty.into(), vec![], false);
        let func = FuncOp::new(&mut context, "f".try_into().expect("identifier"), func_ty);
        module.append_operation(&mut context, func.get_operation(), 0);
        let entry = func.get_or_create_entry_block(&mut context);
        let ret = ReturnOp::new(&mut context, None);
        ret.get_operation().insert_at_back(entry, &context);

        let error = verify_module(&context, module)
            .expect_err("a value-less return in an i64 function must fail verification");
        assert!(matches!(error.kind, PlironErrorKind::Verify(_)), "{error}");
        assert!(error.to_string().contains("verification failed"), "{error}");
    }

    /// Reachability follows constructor calls to their `__init__` overload and
    /// pulls the lifecycle methods (`__deinit__`/`__copyinit__`) of every
    /// struct type a reachable function mentions — those bodies run at drops
    /// and copies without any call instruction naming them.
    #[test]
    fn reachability_follows_constructor_and_lifecycle_edges() {
        use mojito_mir::mir::{FuncRef, MirDeclarations};

        fn test_function(param_types: Vec<Ty>, instrs: Vec<MirInstr>) -> MirFunction {
            let n_params = param_types.len();
            MirFunction {
                body: mojito_mir::mir::MirBlock {
                    instrs: mojito_mir::mir::unlocated(instrs),
                    term: mojito_mir::mir::MirTerm::Return(None),
                },
                n_regs: 8,
                n_vars: n_params,
                var_names: (0..n_params).map(|i| format!("v{i}")).collect(),
                n_params,
                ref_bindings: std::collections::BTreeSet::new(),
                var_tys: (0..).zip(param_types).collect(),
                error_slot: None,
                entry_regs: Vec::new(),
                spans: mojito_mir::mir::SpanTable::default(),
                reg_types: HashMap::new(),
                removed_params: Vec::new(),
                callee_removed_params: Vec::new(),
                callee_removed_args: Vec::new(),
                removed_args: Vec::new(),
                lowered_calls: Vec::new(),
                fresh_splices: Vec::new(),
            }
        }

        let point = Ty::new(TyKind::Struct(SymbolRef::new("Point"), Vec::new()));
        let init_symbol = mojito_symbol::symbol::method_symbol(
            "Point",
            "__init__",
            &mojito_symbol::symbol::SignatureKey::from_tys([&Ty::int()]),
        );
        let constructor_call = MirInstr::Call {
            dest: Reg(0),
            func: FuncRef(SymbolRef::new(init_symbol.as_str())),
            raises: None,
            args: vec![Reg(1)],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        };
        let program = MirProgram {
            functions: vec![
                (
                    "main".to_string(),
                    test_function(Vec::new(), vec![constructor_call]),
                ),
                (
                    init_symbol.clone(),
                    test_function(vec![point.clone(), Ty::int()], Vec::new()),
                ),
                (
                    "Point.__deinit__".to_string(),
                    test_function(vec![point.clone()], Vec::new()),
                ),
                (
                    "Point.__copyinit__".to_string(),
                    test_function(vec![point.clone(), point], Vec::new()),
                ),
                (
                    "unrelated".to_string(),
                    test_function(Vec::new(), Vec::new()),
                ),
            ],
            declarations: MirDeclarations {
                structs: vec![MirStructDeclaration {
                    name: "Point".to_string(),
                    module: String::new(),
                    fields: vec![("x".to_string(), Ty::int())],
                    param_decls: Vec::new(),
                    explicit_destructors: HashMap::new(),
                    provided_defaults: Vec::new(),
                    explicit_destroy: None,
                    conformances: Vec::new(),
                    declared: Vec::new(),
                    register_passable: false,
                    transparent_wrapper: false,
                    associated_types: Vec::new(),
                    parameterized_associated_types: Vec::new(),
                    associated_values: Vec::new(),
                    parameterized_associated_values: Vec::new(),
                    witness_tables: Vec::new(),
                    members: vec![
                        mojito_mir::mir::MirStructMember {
                            member: "__copyinit__".to_string(),
                            symbol: "Point.__copyinit__".to_string(),
                        },
                        mojito_mir::mir::MirStructMember {
                            member: "__deinit__".to_string(),
                            symbol: "Point.__deinit__".to_string(),
                        },
                    ],
                }],
                functions: Vec::new(),
                traits: Vec::new(),
                imported: None,
                collectors: mojito_mir::mir::variadics::CollectorParams::default(),
            },
            invariant_errors: Vec::new(),
        };

        let reachable = reachable_set(&program, &["main".to_string()])
            .expect("reachability over a well-formed program succeeds");
        assert!(reachable.contains("main"));
        assert!(
            reachable.contains(init_symbol.as_str()),
            "the constructor a call names is a call edge"
        );
        assert!(
            reachable.contains("Point.__deinit__"),
            "struct types reachable functions mention pull their destructor"
        );
        assert!(
            reachable.contains("Point.__copyinit__"),
            "struct types reachable functions mention pull their copy constructor"
        );
        assert!(!reachable.contains("unrelated"));
    }

    /// A program carrying producer invariant errors is refused up front.
    #[test]
    fn pliron_compile_refuses_invariant_errors() {
        let program = MirProgram {
            functions: Vec::new(),
            declarations: mojito_mir::mir::MirDeclarations::default(),
            invariant_errors: vec!["broken".to_string()],
        };
        let options = CompileOptions {
            entries: Vec::new(),
            sources: Vec::new(),
            target: NativeTarget::host().expect("supported host"),
            trace_lifecycle: false,
            lowering: NativeLowering::Mir,
        };
        let Err(error) = compile_mir(&program, &options) else {
            panic!("a program with invariant errors must be refused");
        };
        assert!(matches!(
            error.kind,
            PlironErrorKind::InvariantViolations(_)
        ));
    }
}
