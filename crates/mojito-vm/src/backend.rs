//! Execution-backend contract below the verified waist.
//!
//! The register VM is the executable semantic oracle. The prioritized native
//! backend is Pliron (a Rust-native, MLIR-inspired IR framework whose LLVM
//! dialect emits LLVM IR), then Cranelift; direct LLVM or MLIR lowering and
//! eBPF are not prioritized. Every implementation consumes the same elaborated
//! ops instead of reconstructing language semantics from source declarations.
//!
//! Dispatch is a static enum, not a trait object: each implemented backend is
//! one [`Backend`] variant, so adding a backend extends the enum and every
//! `match` below rather than introducing dynamic dispatch.

use crate::runtime::RuntimeError;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::pliron::context::Context;

pub use crate::machine::VmBackend;

/// A statically dispatched execution backend. The frontend hands it the
/// elaborator's finished `kgen.func` ops and it executes, capturing output.
pub enum Backend {
    Vm(Box<VmBackend>),
}

impl Backend {
    /// The engine the elaborator runs compile-time evaluation on, laying
    /// values out for `target`.
    #[must_use]
    pub fn compile_time(target: Option<mojito_native_core::target::NativeTarget>) -> Self {
        Self::Vm(Box::new(VmBackend::with_target(target)))
    }

    /// Evaluate the compile-time application of `name` in `program` to
    /// `args` under `fuel`, as upstream's elaborator runs a concrete
    /// function on its interpreter: the result frozen at the function's
    /// result type, a constant typed by its value alone or an attribute the
    /// function returned, and the fuel left.
    pub fn evaluate(
        &mut self,
        ctx: &Context,
        program: &ConcreteProgram,
        name: &str,
        args: &[ParamKey],
        fuel: usize,
    ) -> Result<(ParamKey, usize), RuntimeError> {
        match self {
            Self::Vm(vm) => vm.evaluate(ctx, program, name, args, fuel),
        }
    }

    /// Run the concrete `kgen.func` ops of `module` in `ctx`, once the rest
    /// of the pipeline has run over the elaborator's output: module
    /// initialization, then `main()`, each the instance `entries` maps its
    /// name to.
    pub fn run_module(
        &mut self,
        ctx: &Context,
        module: mojito_dialect::pliron::builtin::ops::ModuleOp,
        entries: &std::collections::HashMap<String, String>,
    ) -> Result<(), RuntimeError> {
        match self {
            Self::Vm(vm) => vm.run_module(ctx, module, entries),
        }
    }

    /// Load the `kgen.func` ops of `module` in `ctx`, a compile-time
    /// application's fragment as the elaborator built it, for
    /// [`Self::evaluate`] to run.
    ///
    /// # Errors
    ///
    /// A module the engine cannot load.
    pub fn load_fragment(
        &self,
        ctx: &Context,
        module: mojito_dialect::pliron::builtin::ops::ModuleOp,
    ) -> Result<ConcreteProgram, RuntimeError> {
        match self {
            Self::Vm(vm) => vm.load_fragment(ctx, module),
        }
    }

    /// Captured standard output.
    pub fn output(&self) -> String {
        match self {
            Self::Vm(vm) => vm.output(),
        }
    }

    /// Captured standard error.
    pub fn stderr(&self) -> String {
        match self {
            Self::Vm(vm) => vm.stderr(),
        }
    }

    /// Final top-level bindings, frozen as constants of the context the run
    /// read its module in, for the CLI `run` dump. Empty for backends with no
    /// global environment — a debugging nicety, not core semantics.
    pub fn bindings(&self) -> &[(String, ParamKey)] {
        match self {
            Self::Vm(vm) => vm.bindings(),
        }
    }
}

/// Which backend to execute with (`--backend=…`).
///
/// The register VM is the sole executor today. The other names are recognized
/// seams for future backends behind the verified waist and refuse construction
/// until implemented. Pliron is the prioritized native target, then Cranelift;
/// the `Llvm`, `Mlir`, and `Ebpf` seams are recognized names rather than
/// planned work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Vm,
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
            "llvm" => Ok(Self::Llvm),
            "mlir" => Ok(Self::Mlir),
            "pliron" => Ok(Self::Pliron),
            "cranelift" => Ok(Self::Cranelift),
            "ebpf" => Ok(Self::Ebpf),
            other => Err(format!(
                "unknown backend '{other}' (expected: vm, llvm, mlir, pliron, cranelift, ebpf)"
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
            Self::Vm => Ok(Backend::Vm(Box::new(VmBackend::with_target(target)))),
            Self::Llvm | Self::Mlir | Self::Pliron | Self::Cranelift | Self::Ebpf => {
                Err(format!("backend '{}' is not implemented yet", self.name()))
            }
        }
    }
}

/// A concrete fragment prepared for compile-time calls: its functions as the
/// VM loaded them from the elaborator's `kgen.func` ops, and the struct
/// instances it declares ([`VmBackend::load_fragment`]).
pub struct ConcreteProgram {
    loaded: Box<crate::machine::LoadedFragment>,
}

impl ConcreteProgram {
    /// The fragment `loaded` is.
    pub(crate) fn loaded_from(loaded: crate::machine::LoadedFragment) -> Self {
        Self {
            loaded: Box::new(loaded),
        }
    }

    /// Whether the fragment declares the struct instance `name`, whose
    /// values it thaws at that declaration's fields.
    pub fn declares_struct(&self, name: &str) -> bool {
        self.loaded.declares_struct(name)
    }

    /// The fragment's functions as the VM loaded them.
    pub(crate) fn loaded(&self) -> &crate::machine::LoadedFragment {
        &self.loaded
    }
}
