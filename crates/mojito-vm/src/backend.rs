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
use mojito_mir::mir::{LoweredMir, MirDeclarations, MirProgram};
use mojito_types::ct::CtValue;

pub use crate::machine::VmBackend;

/// A statically dispatched execution backend. The frontend hands it concrete
/// MIR and it executes, capturing output.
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
    /// result type, and the fuel left.
    pub fn evaluate(
        &mut self,
        program: &ConcreteProgram,
        name: &str,
        args: &[CtValue],
        fuel: usize,
    ) -> Result<(CtValue, usize), RuntimeError> {
        match self {
            Self::Vm(vm) => vm.evaluate(program, name, args, fuel),
        }
    }

    /// Run concrete MIR, the elaborator's verified output, after
    /// `lower-memory`: the production execution entry for source programs
    /// and artifacts alike.
    pub fn run_lowered(&mut self, program: LoweredMir) -> Result<(), RuntimeError> {
        match self {
            Self::Vm(vm) => vm.run_lowered(program),
        }
    }

    /// Run the concrete `kgen.func` ops of `module` in `ctx`, once the rest
    /// of the pipeline has run over the elaborator's output: module
    /// initialization, then `main()`, each the instance `entries` maps its
    /// name to.
    #[cfg(feature = "dialect")]
    pub fn run_module(
        &mut self,
        ctx: &mojito_dialect::pliron::context::Context,
        module: mojito_dialect::pliron::builtin::ops::ModuleOp,
        entries: &std::collections::HashMap<String, String>,
    ) -> Result<(), RuntimeError> {
        match self {
            Self::Vm(vm) => vm.run_module(ctx, module, entries),
        }
    }

    /// Load the `kgen.func` ops of `module` in `ctx`, a compile-time
    /// application's fragment as the elaborator built it, declared by
    /// `declarations`, for [`Self::evaluate`] to run.
    ///
    /// # Errors
    ///
    /// A module the engine cannot load.
    #[cfg(feature = "dialect")]
    pub fn load_fragment(
        &self,
        ctx: &mojito_dialect::pliron::context::Context,
        module: mojito_dialect::pliron::builtin::ops::ModuleOp,
        declarations: &MirDeclarations,
    ) -> Result<ConcreteProgram, RuntimeError> {
        match self {
            Self::Vm(vm) => vm.load_fragment(ctx, module, declarations),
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

    /// Final top-level bindings, frozen, for the CLI `run` dump. Empty for
    /// backends with no global environment — a debugging nicety, not core
    /// semantics.
    pub fn bindings(&self) -> Vec<(String, CtValue)> {
        match self {
            Self::Vm(vm) => vm.bindings(),
        }
    }
}

/// Which backend to execute with (`--backend=…`).
///
/// The register VM is the sole executor today. The other names are
/// recognized seams for future backends behind the verified-MIR waist and
/// refuse construction until implemented. Pliron is the prioritized native
/// target, then Cranelift; the `Llvm`, `Mlir`, and `Ebpf` seams are
/// recognized names rather than planned work.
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

/// A concrete fragment prepared for compile-time calls.
///
/// It holds the struct instances it declares, and its functions as the VM
/// loaded them, from its lowered concrete MIR the first time the VM runs
/// one, or from the elaborator's `kgen.func` ops
/// ([`VmBackend::load_fragment`]).
pub struct ConcreteProgram {
    structs: std::collections::HashSet<String>,
    form: Form,
}

impl ConcreteProgram {
    /// Prepare `mir`, whose structured control flow the VM loads as it
    /// stands.
    pub fn new(mir: &LoweredMir) -> Self {
        let mir: MirProgram = (**mir).clone();
        Self {
            structs: struct_names(&mir.declarations),
            form: Form::Mir(Box::new((mir, std::cell::OnceCell::new()))),
        }
    }

    /// The fragment whose functions are `loaded`, declared by
    /// `declarations`.
    #[cfg(feature = "dialect")]
    pub(crate) fn loaded_from(
        declarations: &MirDeclarations,
        loaded: crate::machine::LoadedFragment,
    ) -> Self {
        Self {
            structs: struct_names(declarations),
            form: Form::Loaded(Box::new(loaded)),
        }
    }

    /// Whether the fragment declares the struct instance `name`, whose
    /// values it thaws at that declaration's fields.
    pub fn declares_struct(&self, name: &str) -> bool {
        self.structs.contains(name)
    }

    /// The fragment's functions as the VM loaded them, loading its MIR by
    /// `load` the first time.
    pub(crate) fn loaded(
        &self,
        load: impl FnOnce(&MirProgram) -> crate::machine::LoadedFragment,
    ) -> &crate::machine::LoadedFragment {
        match &self.form {
            Form::Mir(mir) => mir.1.get_or_init(|| load(&mir.0)),
            #[cfg(feature = "dialect")]
            Form::Loaded(loaded) => loaded,
        }
    }
}

/// What a [`ConcreteProgram`] was prepared from.
enum Form {
    /// Lowered concrete MIR, and its load once the VM has run it.
    Mir(
        Box<(
            MirProgram,
            std::cell::OnceCell<crate::machine::LoadedFragment>,
        )>,
    ),
    /// The elaborator's `kgen.func` ops, already loaded.
    #[cfg(feature = "dialect")]
    Loaded(Box<crate::machine::LoadedFragment>),
}

/// The names of the struct instances `declarations` declares.
fn struct_names(declarations: &MirDeclarations) -> std::collections::HashSet<String> {
    declarations
        .structs
        .iter()
        .map(|declaration| declaration.name.clone())
        .collect()
}
