//! Execution-backend contract below the verified-MIR waist.
//!
//! The register VM is the executable semantic oracle. The prioritized native
//! backend is Pliron (a Rust-native, MLIR-inspired IR framework whose LLVM
//! dialect emits LLVM IR), then Cranelift; direct LLVM or MLIR lowering and
//! eBPF are not prioritized.
//! Every implementation consumes the same checked program/MIR facts instead of
//! reconstructing language semantics from source declarations.
//!
//! Dispatch is a static enum, not a trait object: each implemented backend is
//! one [`Backend`] variant, so adding a backend extends the enum and every
//! `match` below rather than introducing dynamic dispatch.

use crate::runtime::RuntimeError;
use crate::runtime::Value;
use mojito_types::ct::CtValue;
use std::cell::Cell;

mod vm;
pub use crate::machine::VmBytesBackend;
pub use vm::{ConcreteProgram, VmBackend};

/// A statically dispatched execution backend. The frontend hands it concrete
/// MIR and it executes, capturing output.
pub enum Backend {
    Vm(Box<VmBackend>),
    /// The byte engine growing beside the VM (`docs/vm-memory-plan.md`),
    /// which replaces it when it runs everything the VM runs.
    VmBytes(Box<VmBytesBackend>),
}

impl Backend {
    /// The engine the elaborator runs compile-time evaluation on under the
    /// backend `kind`: the byte engine under `--backend=vm-bytes`, and the
    /// VM under every other, a native backend included, laying values out
    /// for `target`.
    #[must_use]
    pub fn compile_time(
        kind: BackendKind,
        target: Option<mojito_native_core::target::NativeTarget>,
    ) -> Self {
        match kind {
            BackendKind::VmBytes => Self::VmBytes(Box::new(VmBytesBackend::with_target(target))),
            _ => Self::Vm(Box::new(VmBackend::default().with_target(target))),
        }
    }

    /// Evaluate the compile-time application of `name` in `program` to
    /// `args` under `fuel`, as upstream's elaborator runs a concrete
    /// function on its interpreter: the result frozen at the function's
    /// result type, and the fuel left.
    pub fn evaluate(
        &mut self,
        program: &ConcreteProgram,
        name: &str,
        args: &[CtValue],
        fuel: usize,
    ) -> Result<(CtValue, usize), RuntimeError> {
        match self {
            Self::Vm(vm) => {
                let (value, remaining) = vm.call_concrete(program, name, args, fuel)?;
                Ok((
                    vm.freeze(program, value, program.result_ty(name))?,
                    remaining,
                ))
            }
            Self::VmBytes(engine) => engine.evaluate(program, name, args, fuel),
        }
    }

    /// Run concrete MIR, the elaborator's verified output: the production
    /// execution entry for source programs and artifacts alike.
    pub fn run_concrete(
        &mut self,
        program: mojito_mir::mir::ConcreteMir,
    ) -> Result<(), RuntimeError> {
        match self {
            Self::Vm(vm) => vm.run_concrete(program),
            Self::VmBytes(engine) => engine.run_concrete(program),
        }
    }

    /// Captured standard output.
    pub fn output(&self) -> String {
        match self {
            Self::Vm(vm) => vm.output(),
            Self::VmBytes(engine) => engine.output(),
        }
    }

    /// Captured standard error.
    pub fn stderr(&self) -> String {
        match self {
            Self::Vm(vm) => vm.stderr(),
            Self::VmBytes(engine) => engine.stderr(),
        }
    }

    /// Final top-level bindings, for the CLI `run` dump. Empty for backends with
    /// no global environment — a debugging nicety, not core semantics.
    pub fn bindings(&self) -> Vec<(String, Value)> {
        match self {
            Self::Vm(vm) => vm.bindings(),
            Self::VmBytes(_) => Vec::new(),
        }
    }
}

/// Which backend to execute with (`--backend=…`).
///
/// The register VM is the sole executor today. `VmBytes` selects the byte
/// engine growing beside it (`docs/vm-memory-plan.md`), which runs only the
/// ops its slices have landed. The other names are recognized seams for
/// future backends behind the verified-MIR waist and refuse construction
/// until implemented. Pliron is the prioritized native target,
/// then Cranelift; the `Llvm`, `Mlir`, and `Ebpf` seams are recognized names
/// rather than planned work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Vm,
    VmBytes,
    Llvm,
    Mlir,
    Pliron,
    Cranelift,
    Ebpf,
}

impl BackendKind {
    /// The `--backend=…` spelling of this backend.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Vm => "vm",
            Self::VmBytes => "vm-bytes",
            Self::Llvm => "llvm",
            Self::Mlir => "mlir",
            Self::Pliron => "pliron",
            Self::Cranelift => "cranelift",
            Self::Ebpf => "ebpf",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "vm" => Ok(Self::Vm),
            "vm-bytes" => Ok(Self::VmBytes),
            "llvm" => Ok(Self::Llvm),
            "mlir" => Ok(Self::Mlir),
            "pliron" => Ok(Self::Pliron),
            "cranelift" => Ok(Self::Cranelift),
            "ebpf" => Ok(Self::Ebpf),
            other => Err(format!(
                "unknown backend '{other}' (expected: vm, vm-bytes, llvm, mlir, pliron, cranelift, ebpf)"
            )),
        }
    }

    /// Parse a backend name and construct the selected backend for the
    /// host, like [`Self::parse`] followed by [`Self::instantiate`].
    pub fn make(s: &str) -> Result<Backend, String> {
        Self::parse(s)?.instantiate(mojito_native_core::target::NativeTarget::host())
    }

    /// Construct the selected backend, executing a program elaborated for
    /// `target`. Recognized-but-unimplemented backends refuse here rather
    /// than pretending to execute.
    pub fn instantiate(
        self,
        target: Option<mojito_native_core::target::NativeTarget>,
    ) -> Result<Backend, String> {
        match self {
            Self::Vm => Ok(Backend::Vm(Box::new(
                VmBackend::default().with_target(target),
            ))),
            Self::VmBytes => Ok(Backend::VmBytes(Box::new(VmBytesBackend::with_target(
                target,
            )))),
            Self::Llvm | Self::Mlir | Self::Pliron | Self::Cranelift | Self::Ebpf => {
                Err(format!("backend '{}' is not implemented yet", self.name()))
            }
        }
    }
}

/// The backend whose engine this thread's elaborations run compile-time
/// evaluation on ([`Backend::compile_time`]), until [`with_compile_time_backend`]
/// sets another.
#[must_use]
pub fn compile_time_backend() -> BackendKind {
    COMPILE_TIME_BACKEND.with(Cell::get)
}

/// Run `run` with this thread's elaborations evaluating on `kind`'s
/// compile-time engine, as the compilation selecting `kind` does.
pub fn with_compile_time_backend<R>(kind: BackendKind, run: impl FnOnce() -> R) -> R {
    let previous = COMPILE_TIME_BACKEND.with(|backend| backend.replace(kind));
    let result = run();
    COMPILE_TIME_BACKEND.with(|backend| backend.set(previous));
    result
}

thread_local! {
    static COMPILE_TIME_BACKEND: Cell<BackendKind> = const { Cell::new(BackendKind::Vm) };
}
