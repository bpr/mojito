//! Register-VM backend and Mojito's sole runtime.
//!
//! The VM executes verified, drop-elaborated [`MirProgram`]s over per-call
//! register and variable frames. Language-level validation belongs to the
//! checker and ownership analysis; this module implements the checked call ABI,
//! places, structured control flow, exceptions, destruction, and runtime
//! primitives. See `docs/features.md` for the supported language surface.

use crate::runtime::RuntimeError;
use crate::runtime::{
    RefProjection, Value, apply_infix, apply_prefix, builtin_abs, builtin_input, builtin_min_max,
    simd_from_values, value_as_index,
};
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use calls::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use mojito_checked::checked::CheckedConst;
use mojito_common::timing;
use mojito_hir::hir::VarId;
use mojito_mir::mir::{
    ConcreteMir, Const, MirBlock, MirFunction, MirInstr, MirIntrinsicSubscript, MirPlace,
    MirProgram, MirResultAdapter, MirSubscriptArg, MirTerm, Proj, Raises, Reg,
};
use mojito_native_core::target::NativeTarget;
use mojito_types::ct::CtValue;
use mojito_types::ct::ScalarConversion;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::Ty;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use places::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A verified concrete fragment prepared for compile-time calls, its struct
/// and signature registries built once for every call into it.
pub struct ConcreteProgram(Prog);

impl ConcreteProgram {
    /// Prepare `mir`, whose structured control flow the VM runs as it
    /// stands.
    pub fn new(mir: &ConcreteMir) -> Self {
        let mir: MirProgram = (**mir).clone();
        Self(Prog::new(mir))
    }

    /// The result type of the function `name`, which a value
    /// [`VmBackend::call_concrete`] returned freezes at: an initializer's
    /// is the struct its `out self` receiver constructs.
    pub fn result_ty(&self, name: &str) -> Option<&Ty> {
        let index = self.0.index_of(name)?;
        let function = &self.0.mir.functions[index].1;
        match self.0.constructed(name, &function.param_types) {
            Some(_) => function.param_types.first(),
            None => function.ret_ty.as_ref(),
        }
    }

    /// Whether the fragment declares the struct instance `name`, whose
    /// values it thaws at that declaration's fields.
    pub fn declares_struct(&self, name: &str) -> bool {
        self.0.structs.contains_key(name)
    }
}

#[derive(Default)]
pub struct VmBackend {
    output: String,
    /// Captured standard error: what the program wrote to fd 2, which the
    /// caller writes to the process's stderr after the run.
    stderr: String,
    /// The final top-level (`__toplevel__`) variable values, by name — the global
    /// bindings, captured after execution for the CLI `run` dump and tests.
    bindings: Vec<(String, Value)>,
    /// Provenance-bearing allocations. Pointer copies retain an allocation id;
    /// freeing invalidates every alias and allocation bounds are never confused
    /// with adjacent allocations.
    heap: Vec<HeapAllocation>,
    /// Whether the program defines any `__copyinit__` / `__moveinit__`. When false,
    /// a value copy/move is the default (a raw deep `Clone` / a slot transfer) — the
    /// common fast path, keeping non-lifecycle programs unchanged. When true, a
    /// struct copy/move routes through its lifecycle method (`clone_value`/
    /// `move_value`), giving a pointer-owning type correct value semantics.
    has_copyinit: bool,
    has_moveinit: bool,
    /// Optional compile-time execution budget. Runtime VM execution leaves this
    /// `None`; VM-backed CTFE sets it and every function/block/instruction burns
    /// from it so compile-time execution cannot hang the compiler.
    ctfe_fuel: Option<usize>,
    frames: Vec<Frame>,
    next_frame_id: u64,
    /// Test-only ordered lifecycle-event log: destructor dispatches,
    /// consumes, raises, and catches, in execution order. `None` (the
    /// default) records nothing; the native backend's trace lane compares
    /// against this sequence.
    lifecycle_log: Option<Vec<String>>,
    /// Test-only `input()` source override. `None` (the default) reads process
    /// stdin unchanged; `Some` serves `input()` lines from the buffer and
    /// appends prompts to `output` so differential harnesses can feed the VM
    /// and a native executable identical bytes.
    input_override: Option<std::io::Cursor<Vec<u8>>>,
    /// Host state of the `external_call` libc table: descriptors, directory
    /// streams, `errno`, and the environment overlay (see `libc.rs`).
    host: libc::HostState,
    /// The never-freed element allocation behind each distinct closed
    /// parameter list, by element type and spelling — the VM's counterpart
    /// to the native backend's constant globals, which
    /// `MirInstr::ParamListAddress` addresses.
    static_param_lists: HashMap<String, u64>,
    /// Compile-time memory: the never-destroyed storage behind each
    /// [`MirInstr::StoreToMem`] — upstream's `store_to_mem`, a borrowed
    /// parameter-domain value — addressed by a [`Value::Ref`] rooted at
    /// [`COMPTIME_MEMORY_FRAME`].
    comptime_memory: Vec<Value>,
    /// The heap pointers references into a container's owned interior are
    /// rooted at, interned by allocation and offset and addressed by a
    /// [`Value::Ref`] rooted at [`POINTER_ROOT_FRAME`]: such a reference
    /// designates the heap element, so it outlives the slot (a temporary
    /// `Span`) that held the pointer reaching it.
    pointer_roots: Vec<Value>,
    pointer_root_slots: HashMap<(u64, i64), usize>,
    /// The synthetic allocation id each place a place pointer addresses
    /// takes when its integer address is read ([`VmBackend::place_address`]),
    /// by frame, slot, and the projection up to its element index.
    place_allocations: RefCell<HashMap<references::HandleParts, u64>>,
    /// The place each synthetic allocation id addresses, by id less
    /// `PLACE_ALLOCATION_BASE`: the inverse of `place_allocations`, which
    /// [`VmBackend::decode_address`] decodes an integer address through.
    place_addresses: RefCell<Vec<PlaceAddress>>,
    /// The slot of [`POINTER_ROOT_FRAME`] holding each byte view a
    /// `pop.pointer.bitcast` made ([`VmBackend::view_root`]), interned so a
    /// bitcast in a loop reuses its root.
    view_root_slots: HashMap<views::ViewKey, usize>,
    /// The struct table and field layouts of the program running, which a
    /// byte view lays its storage out by ([`VmBackend::configure`]).
    layout: Option<views::ProgramLayout>,
    /// The bytes byte views wrote that no held value keeps, by the storage
    /// element holding them: the padding and lossily decoded bytes the
    /// pin's memory keeps ([`VmBackend::view_write`]).
    retained: HashMap<views::StorageRoot, Vec<views::RetainedBytes>>,
    /// The target whose layout scales an element offset into the byte
    /// address `pop.pointer_to_index` reads ([`VmBackend::element_stride`]):
    /// the compilation's, which every layout query was folded for.
    target: Option<NativeTarget>,
}

/// The reserved frame id of compile-time memory. Frame ids count up from zero,
/// so no live frame ever takes it.
pub(super) const COMPTIME_MEMORY_FRAME: u64 = u64::MAX;

/// The reserved frame id of the interned heap pointers
/// ([`VmBackend::pointer_root`]), beside [`COMPTIME_MEMORY_FRAME`].
pub(super) const POINTER_ROOT_FRAME: u64 = u64::MAX - 1;

/// The first synthetic allocation id of a place's address
/// ([`VmBackend::place_address`]): above every heap allocation id, and
/// below the bit `runtime::pointer_address` would shift out of the sign.
const PLACE_ALLOCATION_BASE: u64 = 1 << 30;

impl VmBackend {
    /// A VM laying out for the host, as a compilation without a target
    /// does.
    pub fn new() -> Self {
        Self::default().with_target(NativeTarget::host())
    }

    /// This VM laying out for `target` ([`VmBackend::element_stride`]).
    #[must_use]
    pub fn with_target(mut self, target: Option<NativeTarget>) -> Self {
        self.target = target;
        self
    }

    /// Enable the test-only ordered lifecycle-event log.
    pub fn enable_lifecycle_log(&mut self) {
        self.lifecycle_log = Some(Vec::new());
    }

    /// The recorded lifecycle events, in execution order.
    pub fn lifecycle_log(&self) -> Option<&[String]> {
        self.lifecycle_log.as_deref()
    }

    /// Serve `input()` from `bytes` instead of process stdin (test-only).
    /// Prompts are appended to the captured output, matching a native
    /// executable that writes prompts to stdout.
    pub fn set_input_override(&mut self, bytes: Vec<u8>) {
        self.input_override = Some(std::io::Cursor::new(bytes));
    }

    pub(super) fn record_lifecycle(&mut self, event: String) {
        if let Some(log) = self.lifecycle_log.as_mut() {
            log.push(event);
        }
    }

    /// Configure this VM for running `prog`: its lifecycle paths and the
    /// layout its byte views read storage by.
    fn configure(&mut self, prog: &Prog) {
        // A program with no lifecycle copy/move methods uses the default (raw clone /
        // slot transfer) path everywhere — so non-lifecycle programs are unchanged.
        self.has_copyinit = prog.owns_member("__copyinit__");
        self.has_moveinit = prog.owns_member("__moveinit__");
        self.layout = Some(views::ProgramLayout {
            structs: Rc::clone(&prog.structs),
            fields: Rc::clone(&prog.layout_structs),
        });
    }

    fn burn_ctfe(&mut self) -> Result<(), RuntimeError> {
        if let Some(fuel) = &mut self.ctfe_fuel {
            *fuel = fuel.checked_sub(1).ok_or_else(|| {
                RuntimeError::Unsupported(
                    "compile-time execution exceeded the VM CTFE fuel quota".to_string(),
                )
            })?;
        }
        Ok(())
    }

    /// Allocate `n` uninitialized slots of `element` values in the heap
    /// arena, returning a pointer to the base. A negative/absurd count is a
    /// runtime error. `element` is the type upstream's allocation result
    /// `!kgen.pointer<T>` carries, which an integer address inside the
    /// allocation decodes against ([`VmBackend::decode_address`]); `None`
    /// is opaque storage.
    fn heap_alloc(
        &mut self,
        n: i64,
        alignment: i64,
        element: Option<&Ty>,
    ) -> Result<Value, RuntimeError> {
        self.heap_reserve(n, alignment, element, false)
    }

    /// Reserve storage of zero-size `element` values: one slot every
    /// index addresses, as every element of a field-less type is one
    /// value at one address, which a take or destroy leaves in place, as
    /// native code touches no memory for it.
    fn heap_alloc_zero_sized(
        &mut self,
        alignment: i64,
        element: &Ty,
    ) -> Result<Value, RuntimeError> {
        self.heap_reserve(1, alignment, Some(element), true)
    }

    fn heap_reserve(
        &mut self,
        n: i64,
        alignment: i64,
        element: Option<&Ty>,
        zero_sized: bool,
    ) -> Result<Value, RuntimeError> {
        if n < 0 {
            return Err(RuntimeError::TypeError(
                "vm: Pointer allocation count must be non-negative".to_string(),
            ));
        }
        if alignment <= 0 || !(alignment as u64).is_power_of_two() {
            return Err(RuntimeError::TypeError(
                "vm: Pointer allocation alignment must be a positive power of two".to_string(),
            ));
        }
        self.heap.push(HeapAllocation {
            slots: vec![Value::Moved; n as usize],
            never_written: vec![true; n as usize],
            alignment: alignment as usize,
            live: true,
            element: element.map(crate::runtime::bitcast_form),
            zero_sized,
        });
        Ok(Value::Pointer {
            allocation: self.heap.len() as u64,
            offset: 0,
        })
    }

    /// Resolve `base + offset` to an arena index, bounds-checking against the arena
    /// (a truly out-of-arena access errors rather than panicking; an in-arena but
    /// past-allocation access is permitted — `Pointer` is unchecked).
    fn heap_index(
        &self,
        allocation: u64,
        base: i64,
        offset: i64,
    ) -> Result<(usize, usize), RuntimeError> {
        if allocation == 0 {
            return Err(RuntimeError::TypeError(
                "vm: dereference of dangling Pointer".to_string(),
            ));
        }
        let allocation_index = usize::try_from(allocation - 1)
            .map_err(|_| RuntimeError::TypeError("vm: invalid Pointer provenance".to_string()))?;
        let region = self
            .heap
            .get(allocation_index)
            .ok_or_else(|| RuntimeError::TypeError("vm: invalid Pointer provenance".to_string()))?;
        if !region.live {
            return Err(RuntimeError::TypeError(
                "vm: use after Pointer deallocation".to_string(),
            ));
        }
        let i = base
            .checked_add(offset)
            .ok_or_else(|| RuntimeError::TypeError("vm: Pointer offset overflow".to_string()))?;
        if region.zero_sized {
            return Ok((allocation_index, 0));
        }
        if i < 0 || i as usize >= region.slots.len() {
            return Err(RuntimeError::TypeError(
                "vm: Pointer access out of bounds".to_string(),
            ));
        }
        Ok((allocation_index, i as usize))
    }

    /// The `length` bytes at `pointer`, read out of the heap arena. Every
    /// byte slot holds a width-1 integer `Simd` value (the representation of
    /// `Byte`), so anything else is a corrupt buffer.
    fn heap_bytes(&self, pointer: &Value, length: i64) -> Result<Vec<u8>, RuntimeError> {
        let Value::Pointer { allocation, offset } = pointer else {
            return Err(RuntimeError::TypeError(
                "vm: byte read requires a Pointer".to_string(),
            ));
        };
        let mut bytes = Vec::with_capacity(length.max(0) as usize);
        for index in 0..length {
            let (arena, slot) = self.heap_index(*allocation, *offset, index)?;
            match self.heap[arena].slots.get(slot) {
                Some(Value::Simd {
                    lanes: crate::runtime::SimdLanes::Int(lanes),
                    ..
                }) if lanes.len() == 1 => bytes.push(lanes[0] as u8),
                other => {
                    return Err(RuntimeError::TypeError(format!(
                        "vm: byte buffer slot is {other:?}, not a byte"
                    )));
                }
            }
        }
        Ok(bytes)
    }

    fn heap_free(&mut self, allocation: u64, offset: i64) -> Result<(), RuntimeError> {
        if allocation == 0 || offset != 0 {
            return Err(RuntimeError::TypeError(
                "vm: free requires a live allocation-base pointer".to_string(),
            ));
        }
        let region = self
            .heap
            .get_mut((allocation - 1) as usize)
            .ok_or_else(|| RuntimeError::TypeError("vm: invalid Pointer provenance".to_string()))?;
        if !region.live {
            return Err(RuntimeError::TypeError(
                "vm: double free of Pointer allocation".to_string(),
            ));
        }
        region.live = false;
        region.slots = Vec::new();
        region.never_written = Vec::new();
        let freed = (allocation - 1) as usize;
        self.forget_storage(
            |root| matches!(root, views::StorageRoot::Heap(region, _) if region == freed),
        );
        Ok(())
    }

    /// Read one initialized heap slot. `Moved` is the VM's raw-storage
    /// tombstone: allocation starts uninitialized and take/destroy restore that
    /// state until an explicit pointer store initializes the slot again. A
    /// slot has three states: never written (a read traps, a take yields the
    /// tombstone, a destroy is a no-op — `unsafe_uninit_length` storage),
    /// taken (read, take, and destroy all trap), and initialized.
    fn heap_read(&self, allocation: u64, base: i64, offset: i64) -> Result<Value, RuntimeError> {
        let (region, slot) = self.heap_index(allocation, base, offset)?;
        match &self.heap[region].slots[slot] {
            Value::Moved => Err(RuntimeError::TypeError(
                "vm: read of uninitialized Pointer storage".to_string(),
            )),
            value => Ok(value.clone()),
        }
    }

    /// Every heap-slot store: the one place the never-written mark is kept
    /// in step with the slot. Storing [`Value::Undef`] or the tombstone (a
    /// container's reallocation forwarding a never-written slot) re-marks
    /// the slot.
    fn heap_store(&mut self, region: usize, slot: usize, value: Value) {
        let never_written = matches!(value, Value::Moved | Value::Undef);
        if never_written && self.heap[region].zero_sized {
            return;
        }
        self.forget_written(views::StorageRoot::Heap(region, slot), &[]);
        self.heap[region].never_written[slot] = never_written;
        let held = &mut self.heap[region].slots[slot];
        *held = if never_written {
            Value::Moved
        } else {
            crate::runtime::keep_held(held, value)
        };
    }

    /// Move one initialized raw-storage value out, leaving an uninitialized
    /// tombstone. This intentionally bypasses `__moveinit__`: ownership of the
    /// existing value is transferred rather than constructing another value.
    /// A never-written slot yields [`Value::Undef`] (so `_realloc` forwards
    /// the state to the new storage, and a read of the taken value traps)
    /// and becomes a taken slot.
    fn heap_take(
        &mut self,
        allocation: u64,
        base: i64,
        offset: i64,
    ) -> Result<Value, RuntimeError> {
        let (region, slot) = self.heap_index(allocation, base, offset)?;
        if self.heap[region].zero_sized {
            return Ok(if self.heap[region].never_written[slot] {
                Value::Undef
            } else {
                self.heap[region].slots[slot].clone()
            });
        }
        if std::mem::replace(&mut self.heap[region].never_written[slot], false) {
            return Ok(Value::Undef);
        }
        let value = std::mem::replace(&mut self.heap[region].slots[slot], Value::Moved);
        if matches!(value, Value::Moved) {
            Err(RuntimeError::TypeError(
                "vm: take or destroy of uninitialized Pointer storage".to_string(),
            ))
        } else {
            Ok(value)
        }
    }

    /// Destroy one slot of `element` values in place by `destructor`, the
    /// `__deinit__` the storage destroy names ([`Self::drop_named`]); a
    /// never-written slot has nothing to destroy.
    fn heap_destroy(
        &mut self,
        prog: &Prog,
        allocation: u64,
        base: i64,
        offset: i64,
        element: Option<&Ty>,
        destructor: Option<&str>,
    ) -> Result<(), RuntimeError> {
        let (region, slot) = self.heap_index(allocation, base, offset)?;
        if self.heap[region].zero_sized && self.heap[region].never_written[slot] {
            return Ok(());
        }
        if std::mem::replace(&mut self.heap[region].never_written[slot], false) {
            return Ok(());
        }
        let value = self.heap_take(allocation, base, offset)?;
        self.drop_named(prog, value, element, destructor)
    }

    /// Move the payload out of a consumed inline uninit-storage value
    /// (`MaybeUninit`'s field). Upstream leaves this undefined behavior;
    /// the VM traps deterministically, mirroring the heap arena's tombstones.
    pub(super) fn uninit_storage_payload(
        storage: Value,
        operation: &str,
    ) -> Result<Value, RuntimeError> {
        match storage {
            Value::UninitStorage(Some(payload)) => Ok(*payload),
            Value::UninitStorage(None) => Err(RuntimeError::TypeError(format!(
                "vm: {operation} of uninitialized MaybeUninit storage"
            ))),
            other => Err(RuntimeError::TypeError(format!(
                "vm: {operation} requires inline uninit storage, found {}",
                crate::runtime::type_name(&other)
            ))),
        }
    }

    /// Execute a function for its return value only.
    fn call_function(
        &mut self,
        prog: &Prog,
        fidx: usize,
        args: Vec<Value>,
    ) -> Result<Value, RuntimeError> {
        Ok(self.call_frame(prog, fidx, args)?.0)
    }

    /// Call a struct dunder `Type.method(args…)` (`args[0]` is the receiver). The
    /// checker has already verified the method exists and its argument types, so a
    /// missing method here is a compiler bug (reported cleanly rather than a panic).
    fn call_dunder(
        &mut self,
        prog: &Prog,
        sname: &str,
        method: &str,
        args: Vec<Value>,
    ) -> Result<Value, RuntimeError> {
        self.call_resolved_dunder(prog, sname, method, args, None)
    }

    fn call_resolved_dunder(
        &mut self,
        prog: &Prog,
        sname: &str,
        method: &str,
        args: Vec<Value>,
        resolved: Option<&str>,
    ) -> Result<Value, RuntimeError> {
        let argc = args.len().saturating_sub(1);
        // A member the backends reach from a value's type is the instance
        // the struct's member table names.
        let idx = match resolved {
            Some(resolved) => prog.index_of(resolved),
            None => prog.struct_member(sname, method, argc),
        };
        let Some(idx) = idx else {
            return Err(RuntimeError::Unsupported(format!(
                "vm: struct '{sname}' has no method '{method}'"
            )));
        };
        self.call_function(prog, idx, args)
    }
}

impl VmBackend {
    /// Run concrete MIR, entering through `main()` when present.
    /// [`ConcreteMir`] is built only by concrete verification, so this entry
    /// verifies nothing again: the drop schedule and every instantiation are
    /// already final. Its structured control flow runs as it stands, each
    /// frame's region cursor stepping the region ops.
    pub fn run_concrete(&mut self, mir: ConcreteMir) -> Result<(), RuntimeError> {
        let mir: MirProgram = mir.into_program();
        if !mir.invariant_errors.is_empty() {
            return Err(RuntimeError::Unsupported(format!(
                "invalid MIR program: {}",
                mir.invariant_errors.join("; ")
            )));
        }
        let prog = {
            let _registry = timing::span("registry_build");
            Prog::new(mir)
        };
        let _run = timing::span("execute");
        self.run_prog(&prog)
    }

    /// Call `name` in a prepared concrete fragment for its result, under
    /// `fuel`: the elaborator's compile-time evaluation. The remaining fuel
    /// comes back with the value, which [`Self::freeze`] turns into a
    /// compile-time value while this VM still owns its heap.
    pub fn call_concrete(
        &mut self,
        program: &ConcreteProgram,
        name: &str,
        args: &[CtValue],
        fuel: usize,
    ) -> Result<(Value, usize), RuntimeError> {
        let prog = &program.0;
        self.configure(prog);
        let index = prog
            .index_of(name)
            .ok_or_else(|| RuntimeError::UndefinedVariable(name.to_string()))?;
        let param_types = &prog.mir.functions[index].1.param_types;
        // An initializer's `out self` is its result, not an argument: it
        // enters as the skeleton a construction builds.
        let constructed = prog.constructed(name, param_types);
        let declared = &param_types[usize::from(constructed.is_some())..];
        if args.len() != declared.len() {
            return Err(RuntimeError::ArityMismatch {
                name: name.to_string(),
                expected: declared.len(),
                got: args.len(),
            });
        }
        // A `ref` parameter takes the reference the application spells
        // (`store_to_mem`), never a value.
        let references = &prog.mir.functions[index].1.ref_params;
        let offset = usize::from(constructed.is_some());
        if let Some(slot) = args.iter().enumerate().position(|(slot, value)| {
            references.get(slot + offset).copied().unwrap_or(false)
                && !matches!(value, CtValue::StoreToMem(_))
        }) {
            return Err(RuntimeError::Unsupported(format!(
                "compile-time application of '{name}' passes a value to its reference \
                 parameter {slot}"
            )));
        }
        let args = args
            .iter()
            .zip(declared)
            .map(|(value, ty)| self.thaw(prog, value, Some(ty)))
            .collect::<Result<Vec<_>, _>>()?;
        self.ctfe_fuel = Some(fuel);
        let result = match constructed {
            Some(Constructed::Struct(constructed)) => {
                self.construct_bound(prog, constructed, name, args)
            }
            Some(Constructed::Value(skeleton)) => {
                self.construct_entered(prog, skeleton, name, args)
            }
            None => self.call_function(prog, index, args),
        };
        let remaining = self.ctfe_fuel.take().unwrap_or(0);
        Ok((result?, remaining))
    }

    /// Freeze a result of the static type `ty`, when known, which
    /// `program` ran, while this VM owns its heap. Pointer leaves retain allocation contents and
    /// uninitialized slots; strings retain their text. A held struct
    /// ([`StructDef::register_field`]) freezes as the struct it is, so the
    /// compile-time value stays nominal.
    pub fn freeze(
        &self,
        program: &ConcreteProgram,
        value: Value,
        ty: Option<&Ty>,
    ) -> Result<CtValue, RuntimeError> {
        self.freeze_value(&program.0, value, ty, &mut HashSet::new())
    }

    /// Captured standard output.
    pub fn output(&self) -> String {
        self.output.clone()
    }

    /// Captured standard error.
    pub fn stderr(&self) -> String {
        self.stderr.clone()
    }

    /// Final top-level bindings, for the CLI `run` dump.
    pub fn bindings(&self) -> Vec<(String, Value)> {
        self.bindings.clone()
    }

    /// The slot of [`POINTER_ROOT_FRAME`] holding the heap pointer
    /// `allocation`+`offset`, interned on first use.
    pub(super) fn pointer_root(&mut self, allocation: u64, offset: i64) -> usize {
        *self
            .pointer_root_slots
            .entry((allocation, offset))
            .or_insert_with(|| {
                self.pointer_roots
                    .push(Value::Pointer { allocation, offset });
                self.pointer_roots.len() - 1
            })
    }

    /// The integer address of the place pointer `(frame, slot, projection)`
    /// to a `pointee` element: upstream's `pop.pointer_to_index` of the one
    /// `!kgen.pointer` value it is. A pointer into an interned heap element
    /// takes that heap pointer's address; any other place takes a synthetic
    /// allocation, unique to its storage and disjoint from the heap's, and
    /// a trailing element index is its offset, so pointers into one array
    /// keep their byte distance.
    ///
    /// The synthetic allocation records `pointee` as its element type, which
    /// [`VmBackend::decode_address`] decodes against. A place and its
    /// pointee (`[..]` and `[.., Deref]`), and a place and an element index
    /// into it (`[..]` and `[.., Index(i)]`), share one allocation, so the
    /// pointer that mints it first fixes its element type and tail.
    ///
    /// A pointer into a byte view's root ([`VmBackend::view_root`]) takes
    /// the address of the view's storage plus the byte it views.
    pub(super) fn place_address(
        &self,
        frame: u64,
        slot: usize,
        projection: &[RefProjection],
        pointee: &Ty,
    ) -> Result<i64, RuntimeError> {
        if let Some(view) = self.view_at(frame, slot) {
            return self.view_address(&self.view_projection(view, projection)?);
        }
        let stride = self.layout_size(pointee)?;
        let (base, index) = match projection.split_last() {
            Some((RefProjection::Index(index), base)) => (base, *index as i64),
            Some((RefProjection::Deref, base)) => (base, 0),
            _ => (projection, 0),
        };
        if frame == POINTER_ROOT_FRAME
            && base.is_empty()
            && let Some(Value::Pointer { allocation, offset }) = self.pointer_roots.get(slot)
        {
            return Ok(crate::runtime::pointer_address(
                *allocation,
                offset.wrapping_add(index),
                stride,
            ));
        }
        let mut allocations = self.place_allocations.borrow_mut();
        let next = allocations.len() as u64;
        let allocation = *allocations
            .entry((frame, slot, base.to_vec()))
            .or_insert_with(|| {
                self.place_addresses.borrow_mut().push(PlaceAddress {
                    frame,
                    slot,
                    base: base.to_vec(),
                    tail: match projection.last() {
                        Some(RefProjection::Index(_)) => PlaceTail::Index,
                        Some(RefProjection::Deref) => PlaceTail::Deref,
                        _ => PlaceTail::Whole,
                    },
                    element: crate::runtime::bitcast_form(pointee),
                });
                PLACE_ALLOCATION_BASE + next
            });
        Ok(crate::runtime::pointer_address(allocation, index, stride))
    }

    /// What the integer address `address` names to a `pointee` access:
    /// upstream's `pop.index_to_pointer`, the inverse of
    /// [`VmBackend::place_address`] and `runtime::pointer_address`. The
    /// high word names a heap allocation, a place's synthetic allocation,
    /// or none (a raw address, at which the VM holds no storage), and the
    /// low word a byte distance into it.
    ///
    /// The distance names an element of the storage's recorded element
    /// type and a byte within it, and the result is the pointer
    /// `pop.pointer.bitcast` gives of that element's pointer: the element
    /// pointer itself when the byte is 0 and `pointee` is a
    /// [`Retype::Plain`] retype of the element, and otherwise a byte view
    /// of the element at the byte ([`VmBackend::intern_view`]), as native
    /// code reads the bytes at any address. A place whose tail is not an
    /// element index holds one element, so its whole distance is the byte.
    ///
    /// Storage of no recorded or laid-out element type (opaque heap
    /// storage, an unknown heap id, allocation 0) decodes at `pointee`'s own
    /// stride, and a place id naming no place the VM minted is
    /// [`Decoded::Raw`].
    fn decode_address(&self, address: i64, pointee: &Ty) -> Decoded {
        let allocation = (address as u64) >> 32;
        let distance = i64::from(address as u32);
        let storage = if allocation < PLACE_ALLOCATION_BASE {
            AddressedStorage::Heap(allocation)
        } else {
            match usize::try_from(allocation - PLACE_ALLOCATION_BASE)
                .ok()
                .and_then(|index| self.place_addresses.borrow().get(index).cloned())
            {
                Some(place) => AddressedStorage::Place(place),
                None => return Decoded::Raw,
            }
        };
        let held = match &storage {
            AddressedStorage::Heap(allocation) => allocation
                .checked_sub(1)
                .and_then(|index| self.heap.get(usize::try_from(index).ok()?))
                .and_then(|region| region.element.clone()),
            AddressedStorage::Place(place) => Some(place.element.clone()),
        };
        if let Some(decoded) =
            held.and_then(|held| self.decode_in(&storage, held, distance, pointee))
        {
            return decoded;
        }
        match self.layout_size(pointee) {
            Ok(0) => storage.element(0),
            Ok(stride) if distance % stride == 0 => storage.element(distance / stride),
            _ => None,
        }
        .map_or(Decoded::Raw, Decoded::Pointer)
    }

    /// [`VmBackend::decode_address`] of a `pointee` access `distance` bytes
    /// into `storage` of `held` elements, or `None` when either type has
    /// no byte layout to decode against.
    fn decode_in(
        &self,
        storage: &AddressedStorage,
        held: Ty,
        distance: i64,
        pointee: &Ty,
    ) -> Option<Decoded> {
        let size = self.layout_size(&held).ok().filter(|size| *size > 0)?;
        let (index, byte) = match storage {
            AddressedStorage::Place(place) if !matches!(place.tail, PlaceTail::Index) => {
                (0, distance)
            }
            _ => (distance / size, distance % size),
        };
        let element = storage.element(index)?;
        let view = crate::runtime::bitcast_form(pointee);
        if byte == 0
            && crate::runtime::pointee_retype(&held, &view) == crate::runtime::Retype::Plain
        {
            return Some(Decoded::Pointer(element));
        }
        self.layout_size(&view)
            .ok()
            .filter(|size| *size > 0)
            .map(|_| {
                Decoded::View(crate::runtime::ByteView {
                    storage: element,
                    held,
                    view,
                    byte,
                })
            })
    }

    /// The value a typed access at `ty` reads from memory holding `value`:
    /// an integer held under a `Pointer` or `!kgen.pointer` access decodes to the pointer whose
    /// address it is ([`VmBackend::decode_held_address`]), as upstream's
    /// `Pointer(unsafe_from_address=)` reads an `Int` as a pointer, and any
    /// other value reads as `runtime::read_at` reads it. An integer naming no
    /// storage the VM holds stays the integer: upstream holds a pointer's
    /// address as plain bits (an inline `String`'s text overwrites its
    /// pointer word), and the VM refuses such a pointer only where a
    /// reference is formed from it (`pointer.convert`).
    fn read_typed(
        &mut self,
        prog: &Prog,
        value: Value,
        ty: Option<&Ty>,
    ) -> Result<Value, RuntimeError> {
        let address = match value {
            Value::Int(address) => Some(address),
            Value::UInt(address) => Some(address as i64),
            _ => None,
        };
        let pointee = ty
            .filter(|ty| !matches!(ty.kind(), mojito_types::types::TyKind::Ref(_)))
            .and_then(crate::runtime::address_pointee);
        match address.zip(pointee) {
            Some((address, pointee)) => Ok(self
                .decode_held_address(prog, address, pointee, ty)?
                .unwrap_or(value)),
            _ => crate::runtime::read_at(value, ty),
        }
    }

    /// The pointer of type `ty` to `pointee` whose integer address is
    /// `address` ([`VmBackend::decode_address`]), a byte view's interned
    /// root included, or `None` when it names no storage the VM holds.
    fn decode_held_address(
        &mut self,
        prog: &Prog,
        address: i64,
        pointee: &Ty,
        ty: Option<&Ty>,
    ) -> Result<Option<Value>, RuntimeError> {
        match self.decode_address(address, pointee) {
            Decoded::Pointer(pointer) => Ok(Some(address_as(&prog.structs, pointer, ty))),
            Decoded::View(view) => self.intern_view(&prog.structs, view, ty).map(Some),
            Decoded::Raw => Ok(None),
        }
    }

    /// The byte stride of a `pointee` element under the VM's target
    /// layout: the distance upstream's `pop.offset` moves a
    /// `!kgen.pointer<pointee>` per element, which scales the VM's element
    /// offsets into the byte addresses `pop.pointer_to_index` reads.
    fn element_stride(&self, prog: &Prog, pointee: &Ty) -> Result<i64, RuntimeError> {
        let target = self.target.as_ref().ok_or_else(|| {
            RuntimeError::Unsupported(
                "vm: a pointer's integer address needs a native target's layout".to_string(),
            )
        })?;
        mojito_native_core::layout::LayoutCx {
            target,
            structs: &prog.layout_structs,
        }
        .layout_of(pointee)
        .map(|layout| layout.size as i64)
        .map_err(|error| {
            RuntimeError::Unsupported(format!(
                "vm: the integer address of a `{pointee}` pointer: {error}"
            ))
        })
    }

    /// Move `value` into compile-time memory, which is never destroyed, and
    /// return the immutable reference to it: upstream's `store_to_mem`.
    pub(super) fn store_to_comptime_memory(&mut self, value: Value) -> Value {
        self.comptime_memory.push(value);
        Value::Ref {
            frame: COMPTIME_MEMORY_FRAME,
            slot: self.comptime_memory.len() - 1,
            projection: Vec::new(),
        }
    }

    fn freeze_value(
        &self,
        prog: &Prog,
        value: Value,
        ty: Option<&Ty>,
        active: &mut HashSet<u64>,
    ) -> Result<CtValue, RuntimeError> {
        use mojito_types::types::TyKind;
        // A literal is the empty struct whose number or text its type
        // carries.
        if let Some(ty) = ty.filter(|ty| ty.is_numeric_literal() || ty.is_string_literal()) {
            return crate::crossing::literal_vm_to_ct(ty)
                .ok_or_else(|| crate::runtime::literal_type_error(Some(ty)));
        }
        // A `Bool` freezes as the compile-time `Bool` its held
        // `!kgen.scalar<bool>` field is, a one-lane vector or not.
        if ty.is_some_and(|ty| ty.is_bool()) {
            return match prog.unboxed(value, ty) {
                lane @ Value::Simd { .. } => match crate::runtime::simd_parts(&lane) {
                    Some((_, crate::runtime::SimdLanes::Bool(bits))) if bits.len() == 1 => {
                        Ok(CtValue::Bool(bits[0]))
                    }
                    _ => crate::crossing::vm_to_ct(lane),
                },
                value => crate::crossing::vm_to_ct(value),
            };
        }
        // A pointer freezes as the address its held `!kgen.pointer` field
        // is, at the pointee its own type reads.
        let value = if ty.is_some_and(|ty| ty.kind().is_pointer_layout()) {
            prog.unboxed(value, ty)
        } else {
            prog.boxed(value, ty)
        };
        if let Some(text) = self.nominal_string_text(&value) {
            return Ok(CtValue::Str(text));
        }
        match value {
            // A reference a pointer's getter returns into the heap is held
            // as the element's heap pointer (`heap_reference_result`): a
            // value of a type that is no pointer, or of a reference type, is
            // the frozen reference to that element.
            pointer @ Value::Pointer { .. }
                if ty.is_some_and(|ty| {
                    matches!(ty.kind(), TyKind::Ref(_))
                        || !(ty.kind().is_pointer_layout()
                            || matches!(ty.kind(), TyKind::KgenPointer { .. }))
                }) =>
            {
                let referent_ty = match ty.map(Ty::kind) {
                    Some(TyKind::Ref(reference)) => Some(&reference.referent),
                    _ => ty,
                };
                let roots = self.pointer_roots.clone();
                let referent =
                    self.read_reference(&pointer, FrameId(POINTER_ROOT_FRAME), &roots)?;
                Ok(CtValue::StoreToMem(Box::new(self.freeze_value(
                    prog,
                    referent,
                    referent_ty,
                    active,
                )?)))
            }
            Value::Pointer { allocation, offset } => {
                let memory = if allocation == 0 {
                    None
                } else {
                    let region = usize::try_from(allocation - 1)
                        .ok()
                        .and_then(|index| self.heap.get(index))
                        .filter(|region| region.live)
                        .ok_or_else(|| {
                            RuntimeError::Unsupported(
                                "cannot freeze a pointer to a dead or invalid allocation"
                                    .to_string(),
                            )
                        })?;
                    if !active.insert(allocation) {
                        return Err(RuntimeError::Unsupported(
                            "cannot freeze cyclic pointer memory".to_string(),
                        ));
                    }
                    let element = ty
                        .and_then(|ty| ty.kind().address_parts())
                        .map(|(element, _)| element);
                    let slots = region
                        .slots
                        .iter()
                        .zip(&region.never_written)
                        .map(|(slot, never)| {
                            if *never || matches!(slot, Value::Moved) {
                                Ok(None)
                            } else {
                                self.freeze_value(prog, slot.clone(), element, active)
                                    .map(Some)
                            }
                        })
                        .collect::<Result<Vec<_>, RuntimeError>>()?;
                    active.remove(&allocation);
                    Some(slots)
                };
                Ok(CtValue::Pointer { memory, offset })
            }
            Value::Struct { name, fields } => {
                let declared = prog.structs.get(&name).map(|definition| &definition.fields);
                let field_ty = |field: &str| {
                    declared.and_then(|declared| {
                        declared
                            .iter()
                            .find(|(name, _)| name == field)
                            .map(|(_, ty)| ty)
                    })
                };
                if let [(storage, Value::Tuple(elements))] = fields.as_slice()
                    && storage == "storage"
                    && crate::crossing::is_nominal_tuple(&name)
                {
                    let types = match field_ty(storage).map(Ty::kind) {
                        Some(TyKind::Tuple(types)) => types.as_slice(),
                        _ => &[],
                    };
                    return elements
                        .iter()
                        .enumerate()
                        .map(|(at, value)| {
                            self.freeze_value(prog, value.clone(), types.get(at), active)
                        })
                        .collect::<Result<Vec<_>, _>>()
                        .map(CtValue::Tuple);
                }
                let fields = fields
                    .into_iter()
                    .map(|(field, value)| {
                        let frozen = self.freeze_value(prog, value, field_ty(&field), active)?;
                        Ok((field, frozen))
                    })
                    .collect::<Result<Vec<_>, RuntimeError>>()?;
                Ok(CtValue::Struct {
                    name: SymbolRef::new(name),
                    fields,
                })
            }
            // A `!pop.array` freezes as the `#pop.array` attribute of its type.
            Value::Tuple(elements)
                if let Some(TyKind::PopArray { element, .. }) = ty.map(Ty::kind) =>
            {
                elements
                    .into_iter()
                    .map(|value| self.freeze_value(prog, value, Some(element), active))
                    .collect::<Result<Vec<_>, _>>()
                    .map(|elements| CtValue::PopArray {
                        element: element.clone(),
                        elements,
                    })
            }
            Value::Tuple(elements) => {
                let types = match ty.map(Ty::kind) {
                    Some(TyKind::Tuple(types) | TyKind::RuntimePack(types)) => types.as_slice(),
                    _ => &[],
                };
                elements
                    .into_iter()
                    .enumerate()
                    .map(|(at, value)| self.freeze_value(prog, value, types.get(at), active))
                    .collect::<Result<Vec<_>, _>>()
                    .map(CtValue::Tuple)
            }
            Value::Variant {
                alternatives,
                index,
                value,
            } => {
                let payload = match *value {
                    Value::None => None,
                    value => Some(Box::new(self.freeze_value(
                        prog,
                        value,
                        alternatives.get(index),
                        active,
                    )?)),
                };
                Ok(CtValue::Variant {
                    alternatives,
                    index,
                    payload,
                })
            }
            Value::ComptimeList(elements) => {
                let element = match ty.map(Ty::kind) {
                    Some(TyKind::ComptimeList(element)) => Some(element),
                    _ => None,
                };
                elements
                    .into_iter()
                    .map(|value| self.freeze_value(prog, value, element, active))
                    .collect::<Result<Vec<_>, _>>()
                    .map(CtValue::List)
            }
            // A reference into compile-time memory or the heap, which a
            // compile-time call's reference result designates (`l[0]`), is
            // the frozen reference to its referent: the elaborator's heap
            // is compile-time memory, as the pin's interpreter's is.
            Value::Ref {
                frame: frame @ (COMPTIME_MEMORY_FRAME | POINTER_ROOT_FRAME),
                ..
            }
            | Value::PlacePointer {
                frame: frame @ (COMPTIME_MEMORY_FRAME | POINTER_ROOT_FRAME),
                ..
            } => {
                let roots = if frame == COMPTIME_MEMORY_FRAME {
                    &self.comptime_memory
                } else {
                    &self.pointer_roots
                };
                let referent = self.read_reference(&value, FrameId(frame), roots)?;
                let referent_ty = match ty.map(Ty::kind) {
                    Some(TyKind::Ref(reference)) => Some(&reference.referent),
                    _ => ty.and_then(Ty::pointer_element),
                };
                Ok(CtValue::StoreToMem(Box::new(self.freeze_value(
                    prog,
                    referent,
                    referent_ty,
                    active,
                )?)))
            }
            Value::Ref { .. } | Value::PlacePointer { .. } => Err(RuntimeError::Unsupported(
                "cannot freeze a reference to run-time storage".to_string(),
            )),
            // The VM holds an `index` as an `Int`; its type says which it is.
            Value::Int(n) if ty.is_some_and(|ty| matches!(ty.kind(), TyKind::Index)) => {
                Ok(CtValue::Index(n))
            }
            value => crate::crossing::vm_to_ct(value),
        }
    }

    /// The text of a nominal stdlib `String` value whose bytes live in this
    /// VM's heap, or `None` for any other value.
    pub fn nominal_string_text(&self, value: &Value) -> Option<String> {
        if !matches!(value, Value::Struct { name, .. }
            if mojito_symbol::symbol::is_stdlib_string_struct(name))
        {
            return None;
        }
        match self.string_struct_literal(value) {
            Ok(Value::Str(text)) => Some(text),
            _ => None,
        }
    }
}

impl VmBackend {
    fn run_prog(&mut self, prog: &Prog) -> Result<(), RuntimeError> {
        self.configure(prog);
        // Run module initialization, then `main()`. Capture the top-level frame's
        // user variables (skipping synthetic `$…` temporaries) as the global
        // bindings.
        if let Some(top) = prog.index_of("__toplevel__") {
            let (_, vars) = self.call_frame(prog, top, Vec::new())?;
            let function = &prog.mir.functions[top].1;
            self.bindings = function
                .var_names
                .iter()
                .zip(vars)
                .enumerate()
                .filter(|(_, (name, _))| !name.starts_with('$'))
                .map(|(slot, (name, value))| {
                    let ty = function.var_tys.get(&(slot as VarId));
                    (name.clone(), prog.boxed(value, ty))
                })
                .collect();
        }
        if let Some(main) = prog.index_of("main") {
            self.call_function(prog, main, Vec::new())
                .map_err(|error| self.unhandled(error))?;
        }
        Ok(())
    }

    /// An error escaping `main`, reported by its message: an unhandled
    /// `Error` struct propagates as its text, which `unhandled error:`
    /// prints as the native runtime's `mjrt_unhandled_error` does.
    fn unhandled(&self, error: RuntimeError) -> RuntimeError {
        match error {
            RuntimeError::Raised(value) => {
                RuntimeError::Raised(self.error_text(&value).map_or(value, Value::Str))
            }
            other => other,
        }
    }
}

/// A `Variant` operation's alternative. Concrete MIR holds only known ones.
pub(super) fn known_variant_index(
    index: &mojito_types::types::VariantIndex,
) -> Result<usize, RuntimeError> {
    index.known().ok_or_else(|| {
        RuntimeError::Unsupported(format!(
            "concrete MIR carries no symbolic Variant alternative `{index}`"
        ))
    })
}

/// A symbolic field step reached execution: concrete MIR holds none.
pub(super) fn symbolic_field_step() -> RuntimeError {
    RuntimeError::Unsupported("concrete MIR carries no symbolic field step".to_string())
}

/// The whole program the VM executes: the lowered MIR plus the struct and
/// function-signature registries. Immutable during execution, so it threads as
/// `&Prog` beside the mutable output.
struct Prog {
    mir: MirProgram,
    structs: Rc<HashMap<String, StructDef>>,
    sigs: HashMap<String, FnSig>,
    /// Per function, the error slots of its `try`s: a store into one is a
    /// raise's, staging the error as the raise stages it
    /// ([`VmBackend::stage_error`]), and a raise edge writing one is the
    /// `try` catching the error.
    error_slots: Vec<HashSet<VarId>>,
    /// Per function, the registers its calls pass as a reference to the
    /// value a parameter or receiver takes ([`mojito_mir::mir::addressed_registers`]):
    /// a call binds such an operand as the reference it is.
    addressed: Vec<HashSet<u32>>,
    /// Per function, whether each parameter slot holds its caller's address
    /// by its convention ([`mojito_mir::mir::address_parameters`]).
    address_params: Vec<Vec<bool>>,
    /// Every struct's field types, which [`VmBackend::element_stride`]
    /// lays a pointee out over.
    layout_structs: Rc<mojito_native_core::layout::StructFieldIndex>,
}

/// What an initializer's `out self` receiver enters as ([`Prog::constructed`]).
enum Constructed<'s> {
    /// A declared struct's skeleton, built by [`VmBackend::construct_bound`].
    Struct(&'s str),
    /// The unwritten storage of a receiver the VM holds as a value.
    Value(Value),
}

/// A static type with its reference layers removed: a place or parameter
/// handle describes the same instance as the value behind it.
fn peel_references(ty: &mojito_types::types::Ty) -> &mojito_types::types::Ty {
    let mut ty = ty;
    while let mojito_types::types::TyKind::Ref(reference) = ty.kind() {
        ty = &reference.referent;
    }
    ty
}

/// The struct `ty` is and the field it is held as, among `structs`.
fn held_field<'s>(structs: &'s HashMap<String, StructDef>, ty: &Ty) -> Option<(&'s str, &'s str)> {
    let (name, _) = ty.kind().as_non_simd_struct()?;
    let (name, declaration) = structs.get_key_value(name.as_str())?;
    Some((name.as_str(), declaration.register_field.as_deref()?))
}

/// Whether a field step on a value of `ty` is the value itself: `ty` is a
/// held struct, or a `SIMD` whose instance holds it as its one
/// `_mlir_value` field ([`simd_instance`]).
fn field_is_whole(structs: &HashMap<String, StructDef>, ty: &Ty) -> bool {
    simd_instance(structs, ty).is_some_and(|(_, declaration)| declaration.register_field.is_some())
        || held_field(structs, ty).is_some()
}

/// The declared instance a closed `SIMD` type `ty` is, among `structs`
/// ([`mojito_symbol::symbol::member_table_name`]).
fn simd_instance<'s>(
    structs: &'s HashMap<String, StructDef>,
    ty: &Ty,
) -> Option<(&'s str, &'s StructDef)> {
    if !ty.is_simd() {
        return None;
    }
    let name = mojito_symbol::symbol::member_table_name(ty)?;
    structs
        .get_key_value(name.as_ref())
        .map(|(name, declaration)| (name.as_str(), declaration))
}

/// Whether a value of `ty` is a pointer value: a `Pointer`, its
/// `!kgen.pointer`, or a struct held as its pointer field
/// ([`StructDef::register_field`]). A frame or compile-time address such a
/// value holds is a [`Value::PlacePointer`]; a reference
/// holds it as a [`Value::Ref`] ([`address_as`]).
fn pointer_valued(structs: &HashMap<String, StructDef>, ty: &Ty) -> bool {
    use mojito_types::types::TyKind;
    let is_pointer =
        |ty: &Ty| ty.is_pointer_layout() || matches!(ty.kind(), TyKind::KgenPointer { .. });
    is_pointer(ty)
        || held_field(structs, ty).is_some_and(|(name, field)| {
            structs[name]
                .fields
                .iter()
                .any(|(declared, ty)| declared == field && is_pointer(ty))
        })
}

/// `value` as the destination type `ty` holds it: a frame or compile-time
/// handle in a pointer-valued destination ([`pointer_valued`]) is a place
/// pointer, and one in a reference destination is a reference, as
/// upstream's `lit.ref.to_pointer` and `lit.ref.from_pointer` retype one
/// address between `!kgen.pointer` and `!lit.ref`. A conversion between two
/// references is the identity.
/// The pointee a `Pointer.__int__` receiver of type `receiver` addresses.
fn receiver_pointee(receiver: Option<&Ty>) -> Result<&Ty, RuntimeError> {
    receiver
        .map(peel_references)
        .and_then(crate::runtime::address_pointee)
        .ok_or_else(|| {
            RuntimeError::TypeError(format!(
                "Pointer.__int__ reads a receiver of no pointer type ({})",
                receiver.map_or_else(|| "untyped".to_string(), ToString::to_string)
            ))
        })
}

/// The type of a byte (`UInt8`), which a byte buffer holds.
fn byte_ty() -> Ty {
    mojito_types::types::canonical_simd_ty(mojito_ast::ast::Dtype::UInt8, 1)
}

fn address_as(structs: &HashMap<String, StructDef>, value: Value, ty: Option<&Ty>) -> Value {
    match (value, ty) {
        (
            Value::Ref {
                frame,
                slot,
                projection,
            },
            Some(ty),
        ) if pointer_valued(structs, ty) => Value::PlacePointer {
            frame,
            slot,
            projection,
        },
        (
            Value::PlacePointer {
                frame,
                slot,
                projection,
            },
            Some(ty),
        ) if mojito_mir::mir::verify::reference_record(ty).is_some() => Value::Ref {
            frame,
            slot,
            projection,
        },
        (value, _) => value,
    }
}

/// Lower every field step whose base is a held struct to [`Proj::Rebind`]:
/// the held field is the struct's whole storage, as upstream's
/// `LowerKGENToLLVM` makes a one-element struct's `struct_gep` the
/// struct's own address.
fn hold_register_fields(structs: &HashMap<String, StructDef>, block: &mut MirBlock) {
    for instruction in &mut block.instrs {
        for place in mojito_mir::mir::verify::instruction_places_mut(instruction) {
            for position in 0..place.proj.len() {
                let base = match position {
                    0 => mojito_mir::mir::verify::place_base_ty(place),
                    _ => place.projection_tys.get(position - 1),
                };
                if matches!(place.proj[position], Proj::Field(_))
                    && base.is_some_and(|base| field_is_whole(structs, peel_references(base)))
                {
                    place.proj[position] = Proj::Rebind;
                }
            }
        }
        for region in mojito_mir::mir::instruction_regions_mut(instruction) {
            hold_register_fields(structs, region);
        }
    }
}

impl Prog {
    fn new(mir: MirProgram) -> Self {
        let error_slots = mir
            .functions
            .iter()
            .map(|(_, function)| {
                mojito_mir::mir::nested_instructions(&function.body)
                    .into_iter()
                    .filter_map(|instruction| match instruction {
                        MirInstr::Try { error, .. } => *error,
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        let addressed = mir
            .functions
            .iter()
            .map(|(_, function)| mojito_mir::mir::addressed_registers(function, &mir.declarations))
            .collect();
        let address_params = mir
            .functions
            .iter()
            .map(|(_, function)| mojito_mir::mir::address_parameters(function, &mir.declarations))
            .collect();
        let structs = build_structs(&mir.declarations);
        let mut mir = mir;
        for (_, function) in &mut mir.functions {
            hold_register_fields(&structs, &mut function.body);
        }
        Self {
            structs: Rc::new(structs),
            sigs: build_sigs(&mir.declarations),
            layout_structs: Rc::new(mojito_mir::mir::struct_field_index(&mir.declarations)),
            mir,
            error_slots,
            addressed,
            address_params,
        }
    }

    /// Whether `place` of `function` holds a reference by its binding
    /// ([`mojito_mir::mir::place_holds_reference`]): its root's `ref`
    /// binding, whose load and store go through it.
    fn holds_reference(&self, function: usize, place: &MirPlace) -> bool {
        mojito_mir::mir::place_holds_reference(
            place,
            self.mir.functions[function].1.binds_reference(place.root),
        )
    }

    /// Whether slot `var` of `function` holds an address a read goes
    /// through, by declaration: a slot that binds one
    /// ([`mojito_mir::mir::MirFunction::binds_address`]), or a parameter its
    /// convention passes by address ([`mojito_mir::mir::address_parameters`]).
    fn holds_address(&self, function: usize, var: VarId) -> bool {
        self.mir.functions[function].1.binds_address(var)
            || self.address_params[function]
                .get(var as usize)
                .copied()
                .unwrap_or(false)
    }

    /// Whether `function`'s calls pass `register` as a reference to the
    /// value its parameter or receiver takes.
    fn addressed(&self, function: usize, register: Reg) -> bool {
        self.addressed[function].contains(&register.0)
    }

    /// Whether `place` of `function` is the whole of a slot whose own type
    /// is a pointer value ([`pointer_valued`]), which designates the slot
    /// itself, as upstream's pointer local is a value only a `!lit.ref`
    /// addresses. A `mut`/`ref` parameter's slot holds a reference, and a
    /// place that reads through its root designates the pointee. Only a
    /// heap pointer needs asking: the VM also holds a reference to a heap
    /// element as its `Value::Pointer` (`heap_reference_result`).
    fn pointer_slot(&self, function: usize, place: &MirPlace) -> bool {
        let function = &self.mir.functions[function].1;
        place.is_whole_root()
            && place.through != Some(place.root)
            && !function
                .ref_params
                .get(place.root as usize)
                .copied()
                .unwrap_or(false)
            && function
                .var_tys
                .get(&place.root)
                .is_some_and(|ty| pointer_valued(&self.structs, ty))
    }

    /// The struct a value of `ty` is and the field it is held as, when
    /// `ty` is a struct held as its one field ([`StructDef::register_field`]).
    fn held_field(&self, ty: Option<&Ty>) -> Option<(&str, &str)> {
        held_field(&self.structs, ty?)
    }

    /// Whether a field read of a value of `ty` is the value itself
    /// ([`field_is_whole`]).
    fn field_is_whole(&self, ty: Option<&Ty>) -> bool {
        ty.is_some_and(|ty| field_is_whole(&self.structs, ty))
    }

    /// `value`, a value of `ty`, as the [`Value::Struct`] the VM's
    /// runtime-shape dispatch reads, where `ty` is a held struct: the
    /// operand of a builtin, a method receiver, or a frozen result. Any
    /// other value, a boxed one included, is returned as it is.
    fn boxed(&self, value: Value, ty: Option<&Ty>) -> Value {
        match self.held_field(ty) {
            Some((name, _))
                if matches!(&value, Value::Struct { name: held, .. }
                    if mojito_types::types::struct_template(held)
                        == mojito_types::types::struct_template(name)) =>
            {
                value
            }
            Some((name, field)) => Value::Struct {
                name: name.to_string(),
                fields: vec![(field.to_string(), value)],
            },
            None => value,
        }
    }

    /// `value`, a value of `ty`, as the field it is held as where `ty` is a
    /// held struct and `value` is its box: [`Self::boxed`]'s inverse, which
    /// a frame's entry and a call's result apply. A box of another instance
    /// of the template unboxes too: an erased instance (`_REMOVED_ARG`)
    /// takes every instance agreeing on its kept arguments.
    fn unboxed(&self, value: Value, ty: Option<&Ty>) -> Value {
        use mojito_types::types::struct_template;
        match (self.held_field(ty), value) {
            (
                Some((name, _)),
                Value::Struct {
                    name: held,
                    mut fields,
                },
            ) if struct_template(&held) == struct_template(name) && fields.len() == 1 => {
                fields.pop().map_or(Value::None, |(_, value)| value)
            }
            (_, value) => value,
        }
    }

    fn index_of(&self, name: &str) -> Option<usize> {
        self.mir.functions.iter().position(|(n, _)| n == name)
    }

    /// What the `__init__` `name`, whose parameters are `param_types`,
    /// constructs: its `out self` receiver's struct, or the unwritten
    /// storage a receiver the VM holds as a value rather than a declared
    /// struct (a `SIMD`, a `Pointer`) enters as. `None` for any other
    /// function.
    fn constructed<'s>(&'s self, name: &'s str, param_types: &'s [Ty]) -> Option<Constructed<'s>> {
        let receiver = param_types.first();
        let declared = receiver
            .and_then(|ty| ty.kind().as_non_simd_struct())
            .map(|(receiver, _)| receiver.as_str());
        if let Some((constructed, member)) = self.lifecycle_constructor(name, declared) {
            return (member == "__init__").then_some(Constructed::Struct(constructed));
        }
        let receiver = receiver.filter(|ty| mojito_types::types::nominal_parts(ty).is_some())?;
        let initializes = mojito_symbol::symbol::lifecycle_constructor(name)
            .is_some_and(|(_, member)| member == "__init__")
            && self
                .sigs
                .get(name)
                .is_some_and(|signature| signature.has_receiver);
        // A pointer receiver enters as the unwritten `_mlir_value` address
        // the VM holds it as.
        initializes
            .then(|| {
                if receiver.is_pointer_layout() {
                    Some(Value::None)
                } else {
                    VmBackend::uninitialized_value(self, receiver)
                }
            })
            .flatten()
            .map(Constructed::Value)
    }

    /// Whether the function `name` is one the compiler synthesized, whose
    /// lifecycle events the trace leaves out.
    fn synthesized(&self, name: &str) -> bool {
        self.mir
            .declarations
            .function(name)
            .is_some_and(mojito_mir::mir::MirFunctionDeclaration::is_synthesized)
    }

    /// The struct a lifecycle constructor `symbol` builds and the lifecycle
    /// name it runs, when the program declares that struct and the symbol's
    /// declaration takes a receiver: a `def` nested in a constructor is
    /// lifted under the constructor's name but builds nothing. An `__init__`
    /// or a called `__copyinit__` builds its call's result type, `constructed`, when that is a declared
    /// struct: an owner-less instance (`Box.__init__$mono`) names no struct
    /// the program declares, so the symbol's own struct is only the fallback.
    fn lifecycle_constructor<'s>(
        &self,
        symbol: &'s str,
        constructed: Option<&'s str>,
    ) -> Option<(&'s str, &'s str)> {
        let (parsed, member) = mojito_symbol::symbol::lifecycle_constructor(symbol)?;
        let struct_name = constructed
            .filter(|name| {
                matches!(member, "__init__" | "__copyinit__" | "__moveinit__")
                    && self.structs.contains_key(*name)
            })
            .unwrap_or(parsed);
        (self.structs.contains_key(struct_name)
            && self
                .sigs
                .get(symbol)
                .is_none_or(|signature| signature.has_receiver))
        .then_some((struct_name, member))
    }

    /// The declared struct a value of type `ty` is, through references.
    fn declared_struct<'t>(&self, ty: Option<&'t mojito_types::types::Ty>) -> Option<&'t str> {
        peel_references(ty?)
            .kind()
            .as_non_simd_struct()
            .map(|(name, _)| name)
            .filter(|name| self.structs.contains_key(name.as_str()))
            .map(SymbolRef::as_str)
    }

    /// The declared field-less struct a value of the numeric literal type
    /// `ty` is: `IntLiteral` or `FloatLiteral`, read at its value.
    fn declared_literal_struct<'t>(
        &self,
        ty: Option<&'t mojito_types::types::Ty>,
    ) -> Option<&'t str> {
        match ty?.kind() {
            mojito_types::types::TyKind::Struct(name, _)
                if ty?.is_numeric_literal() && self.structs.contains_key(name.as_str()) =>
            {
                Some(name.as_str())
            }
            _ => None,
        }
    }

    /// The function index of the member `method` the struct `name` runs for
    /// a dispatch with `argc` arguments besides the receiver, from its
    /// declaration's member table: the one instance under the key callable
    /// resolution selects among the member's overloads.
    fn struct_member(&self, name: &str, method: &str, argc: usize) -> Option<usize> {
        let candidates = mojito_symbol::symbol::MemberCandidates::new(
            name,
            self.structs
                .get(name)?
                .members
                .iter()
                .filter(|(key, _)| key.split('$').next() == Some(method))
                .filter_map(|(key, symbol)| {
                    let index = self.index_of(symbol)?;
                    Some((
                        key.as_str(),
                        symbol.as_str(),
                        self.mir.functions[index].1.n_params,
                    ))
                }),
        );
        self.index_of(candidates.resolve(method, argc)?)
    }

    /// The function index of the one instance the struct `name`'s member
    /// table records under the method spelling of the selected symbol
    /// `selected` (`__eq__$ov$Self` for `__trait_dispatch.__eq__$ov$Self`),
    /// as a conformance's witness table answers a requirement.
    fn keyed_struct_member(&self, name: &str, selected: &str) -> Option<usize> {
        let (_, key) = mojito_symbol::symbol::split_method_symbol(selected)?;
        let mut instances = self
            .structs
            .get(name)?
            .members
            .iter()
            .filter(|(known, _)| known == key);
        match (instances.next(), instances.next()) {
            (Some((_, symbol)), None) => self.index_of(symbol),
            _ => None,
        }
    }

    /// Whether any struct owns the lifecycle member `member` (e.g.
    /// `__copyinit__`) — used to decide whether copy/move needs the
    /// lifecycle-method path at all.
    fn owns_member(&self, member: &str) -> bool {
        self.structs
            .values()
            .any(|declaration| declaration.members.iter().any(|(name, _)| name == member))
    }

    /// The function index of the lifecycle member `member` (`__deinit__`,
    /// `__copyinit__`, `__moveinit__`) the struct `name` owns, from its
    /// declaration's member table.
    pub(super) fn lifecycle_member(&self, name: &str, member: &str) -> Option<usize> {
        let (_, symbol) = self
            .structs
            .get(name)?
            .members
            .iter()
            .find(|(known, _)| known == member)?;
        self.index_of(symbol)
    }

    /// Resolve a selected method signature against the receiver's concrete
    /// runtime type. Bounded generic calls carry an abstract checker symbol;
    /// retargeting its suffix preserves overload selection even when every
    /// overload has the same positional arity (for example `**kwargs` methods).
    /// A selected instance of the receiver's own struct runs as named, one
    /// spelled for its template too: a method generator that removed its
    /// struct's parameters names no owner instance. Any
    /// other member the receiver's type reaches is the one its struct's
    /// member table names, as a conformance's witness table answers a
    /// requirement: under the selected method spelling, else by callable
    /// resolution among the member's entries. A selected instance of
    /// another owner runs as named when the table names none. `None` when
    /// nothing does: a dispatch never composes `{struct}.{method}`.
    fn runtime_method_name(
        &self,
        receiver_type: &str,
        method: &str,
        resolved: Option<&str>,
        argc: usize,
    ) -> Option<String> {
        let defined = resolved.filter(|selected| self.index_of(selected).is_some());
        if let Some(selected) = defined.filter(|selected| {
            mojito_symbol::symbol::split_method_symbol(selected).is_some_and(|(owner, _)| {
                owner == receiver_type
                    || owner == mojito_types::types::struct_template(receiver_type)
            })
        }) {
            return Some(selected.to_string());
        }
        resolved
            .and_then(|selected| self.keyed_struct_member(receiver_type, selected))
            .or_else(|| self.struct_member(receiver_type, method, argc))
            .map(|index| self.mir.functions[index].0.clone())
            .or_else(|| defined.map(str::to_string))
    }
}

struct CallerFrame<'a> {
    id: FrameId,
    /// The caller's function (its compile-time bindings resolve by name).
    function: usize,
    registers: &'a mut [Value],
    variables: &'a mut Vec<Value>,
}

/// Executing-frame storage that must remain reachable while adapting an
/// abstract call result. A concrete reference result may point into either the
/// caller or the just-completed iterator frame while its lifecycle copy runs.
struct ResultAdapterFrames<'a> {
    current: FrameId,
    current_variables: &'a mut Vec<Value>,
    returned: Option<(FrameId, &'a mut Vec<Value>)>,
}

/// The adaptation a method or iterator call applies to its result: the
/// checked kind, and the `__copyinit__` the adapter's copy names.
#[derive(Clone, Copy)]
struct ResultAdapter<'a> {
    kind: mojito_checked::checked::CheckedResultAdapter,
    constructor: Option<&'a str>,
    /// The static type of the call's result, which a copy of it runs by.
    ty: Option<&'a Ty>,
}

/// Take the single argument of a one-arg built-in (the checker guarantees arity;
/// a mismatch is a defensive clean error, never a panic).
fn arg1(name: &str, args: Vec<Value>) -> Result<Value, RuntimeError> {
    let mut args = args;
    if args.len() != 1 {
        return Err(RuntimeError::ArityMismatch {
            name: name.to_string(),
            expected: 1,
            got: args.len(),
        });
    }
    Ok(args.pop().expect("arity checked above"))
}

/// A free function's calling signature (the MIR doesn't keep it), for matching
/// a call's positional operands to parameter slots — filling defaults and
/// collecting a trailing `*args`. Covers only the *regular* parameters;
/// `variadic` is either the homogeneous element type or an explicit
/// `TyKind::RuntimePack` sequence for a specialized heterogeneous collector.
struct FnSig {
    param_names: Vec<String>,
    param_types: Vec<Ty>,
    /// Declared default per regular parameter (`None` = no default, or a
    /// default MIR could not lower — using such a slot errors). A
    /// `CheckedConst::Construct` default is materialized at bind time by running
    /// its converting constructor, an `Evaluate` one by running its default
    /// function (see `bind_for_call`); scalars fold directly.
    defaults: Vec<Option<CheckedConst>>,
    required: Vec<bool>,
    variadic: Option<Ty>,
    /// Where the collected `*args` list belongs among source parameters. For a
    /// signature like `def f(a, *xs, b)`, this is `Some(1)`.
    variadic_index: Option<usize>,
    kw_variadic: Option<Ty>,
    kw_variadic_index: Option<usize>,
    /// Whether the callable takes a receiver (a method or a lifecycle
    /// constructor), as opposed to a free or nested `def`.
    has_receiver: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FrameId(u64);

/// A struct type's runtime shape, gathered from the program AST (the MIR doesn't
/// keep field layout): field names + types (for `struct.create` coercion).
struct StructDef {
    fields: Vec<(String, Ty)>,
    /// The lifecycle members the struct owns, with their symbols.
    members: Vec<(String, String)>,
    /// The one field a value of the struct is held as
    /// ([`mojito_mir::mir::MirDeclarations::register_field`]: one field and
    /// an unconditional `RegisterPassable` or `TrivialRegisterPassable`
    /// declaration, lifecycle members or not), but for a
    /// reference field: a reference is a [`Value::Ref`], which a frame slot
    /// holds only as a reference alias to the VM, so a struct holding one
    /// stays boxed. A struct held as its pointer field is a pointer value
    /// ([`pointer_valued`]).
    register_field: Option<String>,
}

fn ct_value_as_runtime(value: CtValue) -> Option<Value> {
    Some(match value {
        CtValue::Int(value) | CtValue::Index(value) => Value::Int(value),
        CtValue::UInt(value) => Value::UInt(value),
        CtValue::Simd { dtype, lanes } => {
            use mojito_types::ct::CtLane;
            let lanes = match lanes.first()? {
                CtLane::Float(_) => crate::runtime::SimdLanes::Float(
                    lanes
                        .iter()
                        .map(|lane| match lane {
                            CtLane::Float(bits) => Some(f64::from_bits(*bits)),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?,
                ),
                CtLane::Bool(_) => crate::runtime::SimdLanes::Bool(
                    lanes
                        .iter()
                        .map(|lane| match lane {
                            CtLane::Bool(value) => Some(*value),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?,
                ),
                CtLane::Int(_) => crate::runtime::SimdLanes::Int(
                    lanes
                        .iter()
                        .map(|lane| match lane {
                            CtLane::Int(value) => Some(*value),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?,
                ),
            };
            Value::Simd { dtype, lanes }
        }
        CtValue::Float(bits) => Value::Float64(f64::from_bits(bits)),
        CtValue::IntLiteral(_) | CtValue::FloatLiteral(_) => {
            crate::crossing::literal_ct_to_vm(&value)?
        }
        CtValue::Bool(value) => Value::Bool(value),
        CtValue::None => Value::None,
        CtValue::Str(value) => Value::Str(value),
        // A specialization is named by the elaborator; concrete MIR holds
        // only its instance's bare symbol.
        CtValue::FuncSymbol(function) if function.is_bare() => {
            Value::Function(function.symbol.into_string())
        }
        CtValue::Tuple(values) | CtValue::PopArray {
            elements: values, ..
        } => Value::Tuple(
            values
                .into_iter()
                .map(ct_value_as_runtime)
                .collect::<Option<Vec<_>>>()?,
        ),
        CtValue::List(values) => Value::ComptimeList(
            values
                .into_iter()
                .map(ct_value_as_runtime)
                .collect::<Option<Vec<_>>>()?,
        ),
        CtValue::Dtype(dtype) => Value::Dtype(dtype),
        value @ (CtValue::MlirAttr(_)
        | CtValue::KgenString(_)
        | CtValue::PopIntLiteral(_)
        | CtValue::PopFloatLiteral(_)
        | CtValue::KgenTarget(_)
        | CtValue::Generator(_)) => Value::Attribute(value),
        // A `DType` is held as its one `!kgen.dtype` field.
        CtValue::Struct { .. } if let Some(dtype) = mojito_types::types::dtype_of_value(&value) => {
            Value::Dtype(dtype)
        }
        CtValue::Struct { name, fields } => Value::Struct {
            name: name.into_string(),
            fields: fields
                .into_iter()
                .map(|(field, value)| Some((field, ct_value_as_runtime(value)?)))
                .collect::<Option<Vec<_>>>()?,
        },
        CtValue::Variant {
            alternatives,
            index,
            payload,
        } => Value::Variant {
            value: Box::new(match payload {
                Some(payload) => {
                    crate::crossing::thawed_payload(
                        alternatives.get(index),
                        ct_value_as_runtime(*payload)?,
                    )
                }
                None => Value::None,
            }),
            alternatives,
            index,
        },
        CtValue::Pointer { .. }
        | CtValue::StoreToMem(_)
        | CtValue::Dict { .. }
        | CtValue::Set { .. }
        | CtValue::Type(_)
        | CtValue::Trait(_)
        // No unresolved expression or unnamed specialization becomes a
        // runtime value.
        | CtValue::FuncSymbol(_)
        | CtValue::RemovedArg => return None,
    })
}

/// Take the two arguments of a two-arg built-in (`min`/`max`).
fn arg2(name: &str, args: Vec<Value>) -> Result<(Value, Value), RuntimeError> {
    if args.len() != 2 {
        return Err(RuntimeError::ArityMismatch {
            name: name.to_string(),
            expected: 2,
            got: args.len(),
        });
    }
    let mut it = args.into_iter();
    Ok((
        it.next().expect("arity checked above"),
        it.next().expect("arity checked above"),
    ))
}

struct Frame {
    id: FrameId,
    function: usize,
    registers: Vec<Value>,
    variables: Vec<Value>,
    cursor: RegionCursor,
    continuation: Option<ReturnContinuation>,
}

/// The frame an instruction executes in: its function and its id.
#[derive(Clone, Copy)]
struct FrameScope {
    function: usize,
    id: FrameId,
}

struct MethodInvocation<'a> {
    receiver: Value,
    /// The receiver operand's static type, which names a held struct's
    /// method table ([`Prog::boxed`]).
    receiver_ty: Option<&'a Ty>,
    method: &'a str,
    resolved_name: Option<&'a str>,
    result_adapter: Option<ResultAdapter<'a>>,
    arguments: Vec<Value>,
    /// The receiver operand as the call passes it: the reference a
    /// by-address receiver is, which the method binds as its `self`.
    /// `None` for a receiver passed by value.
    receiver_operand: Option<Value>,
}

/// Check that each `mut`/`ref` parameter of `function` binds a reference,
/// as upstream's callee binds the `!lit.ref` its call passes: `arguments`
/// are the frame's parameter values, the receiver first for a method. The
/// verifier holds checked MIR to this, so a failure is a broken call.
fn check_reference_arguments(
    function: &MirFunction,
    name: &str,
    arguments: &[Value],
) -> Result<(), RuntimeError> {
    function
        .ref_params
        .iter()
        .zip(arguments)
        .position(|(&reference, value)| {
            reference && !matches!(value, Value::Ref { .. } | Value::Pointer { .. })
        })
        .map_or(Ok(()), |parameter| {
            Err(RuntimeError::Unsupported(format!(
                "vm: the mut/ref argument {parameter} to '{name}' must be a reference"
            )))
        })
}

/// The trap of reading [`Value::Undef`], the value a take moved out of
/// never-written raw storage.
fn undef_read() -> RuntimeError {
    RuntimeError::TypeError(
        "vm: read of an uninitialized value taken from Pointer storage".to_string(),
    )
}

#[derive(Default)]
struct HeapAllocation {
    slots: Vec<Value>,
    /// True for a slot no store has ever initialized — distinct from the
    /// `Moved` tombstone a take or destroy leaves. `unsafe_uninit_length`
    /// storage lives here: reading traps, taking yields a tombstone, and
    /// destroying is a no-op, while a taken slot still traps on both.
    never_written: Vec<bool>,
    #[allow(dead_code)]
    alignment: usize,
    live: bool,
    /// The type of each slot's value, in its `runtime::bitcast_form`:
    /// what an integer address into the allocation decodes against. A
    /// free keeps it.
    element: Option<Ty>,
    /// Storage of zero-size elements: its one slot stands for every index
    /// ([`VmBackend::heap_alloc_zero_sized`]).
    zero_sized: bool,
}

struct ReturnContinuation {
    dest: Reg,
    /// The raise edge of the call: a `raise` leaving the child sets its
    /// flag and error in the caller, which goes on to its error region.
    raises: Option<Raises>,
    /// The checked adaptation of a method call's result, applied when the
    /// child returns, while its frame's variables are still at hand.
    result_adapter: Option<ContinuationAdapter>,
}

/// A method call's [`MirResultAdapter`] together with whether the method
/// its call selected returns a reference, which decides whether the
/// adaptation reads its result.
struct ContinuationAdapter {
    adapter: MirResultAdapter,
    returns_reference: bool,
}

/// Build the VM registry from declaration metadata carried by MIR. Every
/// instance of a template is held or none is: each has the template's
/// unconditional register-passability, and an erased instance
/// (`B$mono$V$REMOVED$ARG`) lays out as every instance agreeing on its
/// kept arguments.
fn build_structs(declarations: &mojito_mir::mir::MirDeclarations) -> HashMap<String, StructDef> {
    let mut structs: HashMap<String, StructDef> = declarations
        .structs
        .iter()
        .map(|declaration| {
            (
                declaration.name.clone(),
                StructDef {
                    fields: declaration.fields.clone(),
                    members: declaration
                        .members
                        .iter()
                        .map(|entry| (entry.member.clone(), entry.symbol.clone()))
                        .collect(),
                    register_field: declarations
                        .register_field(&declaration.name)
                        .map(|(field, _)| field.clone()),
                },
            )
        })
        .collect();
    let mut held: HashMap<&str, (bool, bool)> = HashMap::new();
    for (name, declaration) in &structs {
        let agreement = held
            .entry(mojito_types::types::struct_template(name))
            .or_insert((false, false));
        if declaration.register_field.is_some() {
            agreement.0 = true;
        } else {
            agreement.1 = true;
        }
    }
    let mixed: HashSet<String> = held
        .into_iter()
        .filter(|(_, (some, none))| *some && *none)
        .map(|(template, _)| template.to_string())
        .collect();
    for (name, declaration) in &mut structs {
        if mixed.contains(mojito_types::types::struct_template(name)) {
            declaration.register_field = None;
        }
    }
    structs
}

/// Build the VM calling registry from declaration metadata carried by MIR.
fn build_sigs(declarations: &mojito_mir::mir::MirDeclarations) -> HashMap<String, FnSig> {
    declarations
        .functions
        .iter()
        .map(|declaration| {
            (
                declaration.lowered_name.clone(),
                FnSig {
                    param_names: declaration.param_names.clone(),
                    param_types: declaration.param_types.clone(),
                    defaults: declaration.defaults.clone(),
                    required: declaration.required.clone(),
                    variadic: declaration.variadic.clone(),
                    variadic_index: declaration.variadic_index,
                    kw_variadic: declaration.kw_variadic.clone(),
                    kw_variadic_index: declaration.kw_variadic_index,
                    has_receiver: declaration.has_receiver,
                },
            )
        })
        .collect()
}

fn navigate_reference_mut<'a>(
    mut value: &'a mut Value,
    projection: &[RefProjection],
) -> Result<&'a mut Value, RuntimeError> {
    for segment in projection {
        value = match segment {
            RefProjection::Field(name) => match value {
                Value::Struct { fields, .. } => fields
                    .iter_mut()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value)
                    .ok_or_else(|| RuntimeError::TypeError(format!("no field '{name}'")))?,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "invalid reference field".to_string(),
                    ));
                }
            },
            RefProjection::Index(index) => match value {
                // Public Tuple's checked dependent accessor returns a handle
                // into its compiler-private runtime-pack field. Cross-frame
                // writes (the accessor frame returning to its caller) must be
                // able to follow that typed pack projection just as local
                // `write_reference_projection` already does.
                Value::Tuple(items) => items.get_mut(*index).ok_or_else(|| {
                    RuntimeError::TypeError("reference index out of bounds".to_string())
                })?,
                _ => {
                    return Err(RuntimeError::TypeError(
                        "mutable index reference did not cross a nominal collection's pointer \
                         storage or private runtime pack"
                            .to_string(),
                    ));
                }
            },
            RefProjection::Deref => {
                return Err(RuntimeError::TypeError(
                    "vm: a dereference reached no place pointer".to_string(),
                ));
            }
            RefProjection::Variant(expected) => match value {
                Value::Variant {
                    index,
                    value,
                    alternatives,
                } if index == expected => value.as_mut(),
                Value::Variant {
                    index,
                    alternatives,
                    ..
                } => {
                    return Err(RuntimeError::TypeError(format!(
                        "Variant holds '{}', not '{}'",
                        alternatives
                            .get(*index)
                            .map_or_else(|| "<invalid>".to_string(), ToString::to_string),
                        alternatives
                            .get(*expected)
                            .map_or_else(|| "<invalid>".to_string(), ToString::to_string)
                    )));
                }
                _ => {
                    return Err(RuntimeError::TypeError(
                        "invalid mutable Variant reference projection".to_string(),
                    ));
                }
            },
            // References into inline uninit storage come only from
            // `unsafe_assume_init(ref self)`, which asserts initialization —
            // an uninitialized payload traps rather than lazily initializing.
            RefProjection::UninitPayload => match value {
                Value::UninitStorage(Some(payload)) => payload.as_mut(),
                Value::UninitStorage(None) => {
                    return Err(RuntimeError::TypeError(
                        "vm: read of uninitialized MaybeUninit storage".to_string(),
                    ));
                }
                _ => {
                    return Err(RuntimeError::TypeError(
                        "payload projection on a non-uninit-storage value".to_string(),
                    ));
                }
            },
        };
    }
    Ok(value)
}

struct ReferencePointerBoundary<'a> {
    allocation: u64,
    offset: i64,
    index: usize,
    suffix: &'a [RefProjection],
}

/// Read a struct field by name.
fn get_field(base: &Value, field: &str) -> Result<Value, RuntimeError> {
    match base {
        Value::Struct { fields, .. } => fields
            .iter()
            .find(|(f, _)| f == field)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| RuntimeError::TypeError(format!("no field '{field}'"))),
        other => Err(RuntimeError::TypeError(format!(
            "field access on non-struct {}",
            crate::runtime::type_name(other)
        ))),
    }
}

/// Store through a flattened reference whose final projection is the payload
/// of inline uninit storage: the write initializes-or-overwrites the payload
/// raw — no destructor runs and no initialization is required (`unsafe_write`
/// leaks a previous payload by design). Interior (non-final) payload steps
/// keep the ordinary navigator's initialized-payload requirement.
fn write_uninit_payload(
    root: &mut Value,
    projection: &[RefProjection],
    value: Value,
) -> Result<bool, RuntimeError> {
    let Some((RefProjection::UninitPayload, prefix)) = projection.split_last() else {
        return Ok(false);
    };
    let parent = navigate_reference_mut(root, prefix)?;
    let Value::UninitStorage(payload) = parent else {
        return Ok(false);
    };
    *payload = Some(Box::new(value));
    Ok(true)
}

/// Index internal tuple-pack storage. Nominal collections route through
/// their checked `__getitem__` implementation before reaching here.
fn index_value(base: &Value, idx: i64) -> Result<Value, RuntimeError> {
    match base {
        Value::Tuple(items) => {
            let i = crate::runtime::bounds_check(idx, items.len(), "tuple index")?;
            Ok(items[i].clone())
        }
        other => Err(RuntimeError::TypeError(format!(
            "cannot index {}",
            crate::runtime::type_name(other)
        ))),
    }
}

/// Whether a branch condition register holds `True`.
fn is_true(v: &Value) -> bool {
    matches!(v, Value::Bool(true))
        || matches!(v, Value::Simd { dtype: mojito_ast::ast::Dtype::Bool, lanes: crate::runtime::SimdLanes::Bool(values) } if values == &[true])
}

/// The error for a parametric instruction, terminator, or constant the VM
/// met: concrete verification rejects every one before a program runs, so
/// meeting `what` here is a compiler invariant violation.
fn parametric_instruction(what: &str) -> RuntimeError {
    RuntimeError::Unsupported(format!("concrete MIR carries no {what}"))
}

/// Materialize a MIR constant into a runtime value. A parameter constant is
/// a verifier finding on concrete MIR, never a runtime read.
fn const_value(k: &Const) -> Result<Value, RuntimeError> {
    Ok(match k {
        Const::Int(n) => Value::Int(*n),
        Const::Float(x) => Value::Float64(*x),
        Const::IntLiteral(value) => crate::crossing::ct_to_vm(&CtValue::IntLiteral(value.clone()))?,
        Const::FloatLiteral(value) => {
            crate::crossing::ct_to_vm(&CtValue::FloatLiteral(value.clone()))?
        }
        Const::Bool(b) => Value::Bool(*b),
        Const::Str(s) => Value::Str(s.clone()),
        Const::Function(name) => Value::Function(name.to_string()),
        Const::Dtype(dtype) => Value::Dtype(*dtype),
        Const::None => Value::None,
        Const::UninitMem => Value::UninitStorage(None),
        Const::Value(value) => ct_value_as_runtime(value.clone()).ok_or_else(|| {
            RuntimeError::Unsupported(format!(
                "no runtime value for the parameter value `{value}`"
            ))
        })?,
        Const::Param(expr) => {
            return Err(parametric_instruction(&format!(
                "the parameter constant `{expr}`"
            )));
        }
        Const::FunctionInstance { function, .. } => {
            return Err(parametric_instruction(&format!(
                "the unelaborated instance of `{function}`"
            )));
        }
    })
}

mod calls;

mod exec;

mod frames;

mod references;

mod places;

mod regions;
use regions::{RegionCursor, Transfer};

/// The place a synthetic allocation id addresses
/// ([`VmBackend::place_address`]): its frame, slot, and projection up to
/// the element its address's offset counts, and that element's type in its
/// `runtime::bitcast_form`.
#[derive(Debug, Clone)]
struct PlaceAddress {
    frame: u64,
    slot: usize,
    base: Vec<RefProjection>,
    tail: PlaceTail,
    element: Ty,
}

/// How the place an allocation id was first minted from ends past its
/// base: an element index its address's offset is, the base's pointee, or
/// the base itself.
#[derive(Debug, Clone, Copy)]
enum PlaceTail {
    Index,
    Deref,
    Whole,
}

/// The storage an integer address's high word names
/// ([`VmBackend::decode_address`]): a heap allocation, allocation 0 and
/// unknown ids included, or a minted place.
enum AddressedStorage {
    Heap(u64),
    Place(PlaceAddress),
}

impl AddressedStorage {
    /// The pointer to element `index` of the storage, or `None` past a
    /// place that holds one element.
    fn element(&self, index: i64) -> Option<Value> {
        match self {
            Self::Heap(allocation) => Some(Value::Pointer {
                allocation: *allocation,
                offset: index,
            }),
            Self::Place(place) => {
                let mut projection = place.base.clone();
                match (place.tail, index) {
                    (PlaceTail::Index, index) => {
                        projection.push(RefProjection::Index(usize::try_from(index).ok()?));
                    }
                    (PlaceTail::Deref, 0) => projection.push(RefProjection::Deref),
                    (PlaceTail::Whole, 0) => {}
                    _ => return None,
                }
                Some(Value::PlacePointer {
                    frame: place.frame,
                    slot: place.slot,
                    projection,
                })
            }
        }
    }
}

/// What an integer address names to a typed access
/// ([`VmBackend::decode_address`]).
#[derive(Debug, PartialEq)]
enum Decoded {
    /// A typed pointer to the storage element.
    Pointer(Value),
    /// Bytes of storage of another layout, which a pointer reaches through
    /// an interned view root.
    View(crate::runtime::ByteView),
    /// No storage the VM holds.
    Raw,
}

#[cfg(test)]
mod held_struct_tests {
    use super::*;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::TyKind;

    /// A program declaring `L(trait_name)` of `fields` `Int` fields, and
    /// `make() -> L` building one from sevens.
    fn program(trait_name: &str, fields: usize) -> Prog {
        let declaration = mojito_mir::mir::MirStructDeclaration {
            name: "L".into(),
            module: String::new(),
            fields: (0..fields)
                .map(|at| (format!("f{at}"), Ty::int()))
                .collect(),
            fieldwise_init: true,
            param_decls: Vec::new(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: Vec::new(),
            declared: vec![mojito_checked::checked::StructConformance {
                trait_name: trait_name.into(),
                conditions: vec![mojito_types::types::GenericConstraint::Bool(true)],
            }],
            register_passable: trait_name == "TrivialRegisterPassable",
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            witness_tables: Vec::new(),
            members: Vec::new(),
        };
        let built = Reg(fields as u32);
        let mut instrs: Vec<MirInstr> = (0..fields as u32)
            .map(|at| MirInstr::Const {
                dest: Reg(at),
                k: Const::Int(7),
            })
            .collect();
        instrs.push(MirInstr::MakeStruct {
            dest: built,
            fields: (0..fields as u32).map(Reg).collect(),
        });
        let mut reg_types: HashMap<u32, Ty> =
            (0..fields as u32).map(|at| (at, Ty::int())).collect();
        reg_types.insert(built.0, struct_ty());
        let make = MirFunction {
            body: MirBlock {
                instrs,
                term: MirTerm::Return(Some(built)),
            },
            n_regs: built.0 + 1,
            ret_ty: Some(struct_ty()),
            reg_types,
            ..MirFunction::default()
        };
        Prog::new(MirProgram {
            functions: vec![("make".to_string(), make)],
            declarations: mojito_mir::mir::MirDeclarations {
                structs: vec![declaration],
                ..mojito_mir::mir::MirDeclarations::default()
            },
            invariant_errors: Vec::new(),
        })
    }

    fn struct_ty() -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new("L"), Vec::new()))
    }

    #[test]
    fn held_one_field_struct_is_its_field() {
        let prog = program("TrivialRegisterPassable", 1);
        let mut vm = VmBackend::default();
        let value = vm.call_function(&prog, 0, Vec::new()).expect("make");
        assert_eq!(value, Value::Int(7));
        let frozen = vm
            .freeze_value(&prog, value, Some(&struct_ty()), &mut HashSet::new())
            .expect("freeze");
        assert_eq!(
            frozen,
            CtValue::Struct {
                name: SymbolRef::new("L"),
                fields: vec![("f0".into(), CtValue::Int(7))],
            }
        );
        assert_eq!(
            vm.thaw(&prog, &frozen, Some(&struct_ty())).expect("thaw"),
            Value::Int(7)
        );
    }

    #[test]
    fn boxed_struct_stays_a_struct() {
        for (trait_name, fields) in [("TrivialRegisterPassable", 2), ("Copyable", 1)] {
            let prog = program(trait_name, fields);
            let value = VmBackend::default()
                .call_function(&prog, 0, Vec::new())
                .expect("make");
            assert!(
                matches!(&value, Value::Struct { name, fields: built } if name == "L" && built.len() == fields),
                "{trait_name}: {value:?}"
            );
        }
    }
}

#[cfg(test)]
mod pointer_storage_tests {
    use super::*;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::TyKind;

    fn empty_program() -> Prog {
        Prog {
            mir: MirProgram {
                functions: Vec::new(),
                declarations: mojito_mir::mir::MirDeclarations::default(),
                invariant_errors: Vec::new(),
            },
            structs: Rc::default(),
            sigs: HashMap::new(),
            error_slots: Vec::new(),
            addressed: Vec::new(),
            address_params: Vec::new(),
            layout_structs: Rc::default(),
        }
    }

    /// Freeze `value` with no static type, as a program with no held
    /// struct does.
    fn freeze(vm: &VmBackend, value: Value) -> Result<CtValue, RuntimeError> {
        vm.freeze_value(&empty_program(), value, None, &mut HashSet::new())
    }

    #[test]
    fn integer_address_decodes_to_the_pointer_it_was_read_from() {
        let mut vm = VmBackend::new();
        let prog = empty_program();
        vm.configure(&prog);
        let int = Ty::int();
        let decode = |vm: &VmBackend, address| vm.decode_address(address, &int);
        let place = vm.place_address(3, 2, &[], &int).unwrap();
        assert_eq!(
            decode(&vm, place),
            Decoded::Pointer(Value::PlacePointer {
                frame: 3,
                slot: 2,
                projection: Vec::new()
            })
        );
        let element = vm
            .place_address(3, 4, &[RefProjection::Index(2)], &int)
            .unwrap();
        assert_eq!(
            decode(&vm, element),
            Decoded::Pointer(Value::PlacePointer {
                frame: 3,
                slot: 4,
                projection: vec![RefProjection::Index(2)]
            })
        );
        let Value::Pointer { allocation, .. } =
            vm.heap_alloc(3, 8, Some(&int)).expect("allocation")
        else {
            unreachable!("heap allocator returns a pointer")
        };
        assert_eq!(
            decode(&vm, crate::runtime::pointer_address(allocation, 1, 8)),
            Decoded::Pointer(Value::Pointer {
                allocation,
                offset: 1
            })
        );
        assert_eq!(
            decode(&vm, 4096),
            Decoded::Pointer(Value::Pointer {
                allocation: 0,
                offset: 512
            })
        );
        assert_eq!(crate::runtime::pointer_address(0, 512, 8), 4096);
        assert_eq!(decode(&vm, 4097), Decoded::Raw);
    }

    #[test]
    fn integer_address_inside_an_element_decodes_to_a_byte_view() {
        let mut vm = VmBackend::new();
        let prog = empty_program();
        vm.configure(&prog);
        let (int, byte) = (Ty::int(), byte_ty());
        let uint32 = mojito_types::types::canonical_simd_ty(mojito_ast::ast::Dtype::UInt32, 1);
        let Value::Pointer { allocation, .. } =
            vm.heap_alloc(2, 8, Some(&int)).expect("allocation")
        else {
            unreachable!("heap allocator returns a pointer")
        };
        let base = crate::runtime::pointer_address(allocation, 0, 8);
        let view = |offset, held: &Ty, view: &Ty, byte| {
            Decoded::View(crate::runtime::ByteView {
                storage: Value::Pointer { allocation, offset },
                held: held.clone(),
                view: view.clone(),
                byte,
            })
        };
        assert_eq!(vm.decode_address(base + 1, &byte), view(0, &int, &byte, 1));
        assert_eq!(
            vm.decode_address(base + 8, &uint32),
            view(1, &int, &uint32, 0)
        );
    }

    #[test]
    fn integer_address_of_no_storage_is_raw() {
        let mut vm = VmBackend::new();
        let prog = empty_program();
        vm.configure(&prog);
        let int = Ty::int();
        let place = vm.place_address(3, 2, &[], &int).unwrap();
        assert_eq!(vm.decode_address(place + (1 << 32), &int), Decoded::Raw);
    }

    #[test]
    fn undecodable_integer_read_as_a_pointer_stays_its_bits() {
        let mut vm = VmBackend::new();
        let prog = empty_program();
        vm.configure(&prog);
        let pointer = Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::GENERIC);
        let text = 0x6867_6665_6463_6261;
        assert_eq!(
            vm.read_typed(&prog, Value::Int(text), Some(&pointer))
                .unwrap(),
            Value::Int(text)
        );
    }

    #[test]
    fn frozen_pointer_round_trip_preserves_holes_offsets_and_independence() {
        let mut vm = VmBackend::default();
        let source = vm.heap_alloc(3, 8, None).expect("allocation");
        let Value::Pointer { allocation, .. } = source else {
            unreachable!("heap allocator returns a pointer")
        };
        vm.heap_store(allocation as usize - 1, 1, Value::Int(7));
        let frozen = freeze(
            &vm,
            Value::Pointer {
                allocation,
                offset: 1,
            },
        )
        .expect("freeze");
        assert_eq!(
            frozen,
            CtValue::Pointer {
                memory: Some(vec![None, Some(CtValue::Int(7)), None]),
                offset: 1
            }
        );
        let ty = Ty::pointer(
            Ty::int(),
            mojito_types::origin::Origin::Untracked { mutable: true },
            &mojito_types::origin::Mutability::Mutable,
            mojito_types::types::AddressSpaceSlot::GENERIC,
        );
        let first = vm.thaw(&empty_program(), &frozen, Some(&ty)).expect("thaw");
        let second = vm
            .thaw(&empty_program(), &frozen, Some(&ty))
            .expect("thaw again");
        assert_ne!(first, second);
        assert_ne!(first, source);
        let Value::Pointer {
            allocation: first_id,
            offset,
        } = first
        else {
            unreachable!("heap allocator returns a pointer")
        };
        assert_eq!(offset, 1);
        assert_eq!(
            vm.heap_read(first_id, offset, 0).expect("initialized"),
            Value::Int(7)
        );
        assert!(vm.heap_read(first_id, 0, 0).is_err());
        assert!(vm.heap_read(first_id, 0, 2).is_err());
        vm.heap_store(first_id as usize - 1, 1, Value::Int(9));
        assert_eq!(freeze(&vm, second).expect("independent allocation"), frozen);
        vm.heap_free(allocation, 0).expect("free source");
        assert!(freeze(&vm, source).is_err());
        let copy = vm
            .thaw(&empty_program(), &frozen, Some(&ty))
            .expect("survives source");
        assert_eq!(freeze(&vm, copy).expect("freeze copy"), frozen);
    }

    #[test]
    fn frozen_comptime_reference_round_trips_with_projection() {
        let mut vm = VmBackend::default();
        let pair = Value::Struct {
            name: "Pair".to_string(),
            fields: vec![
                ("a".to_string(), Value::Int(1)),
                ("b".to_string(), Value::Int(2)),
            ],
        };
        let Value::Ref { frame, slot, .. } = vm.store_to_comptime_memory(pair) else {
            unreachable!("compile-time memory returns a handle")
        };
        let field = Value::Ref {
            frame,
            slot,
            projection: vec![crate::runtime::RefProjection::Field("b".to_string())],
        };
        let frozen = freeze(&vm, field).expect("freeze");
        assert_eq!(frozen, CtValue::StoreToMem(Box::new(CtValue::Int(2))));
        let ty = Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
            referent: Ty::int(),
            origin: mojito_types::origin::Origin::Static,
            mutability: mojito_types::origin::Mutability::Immutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }));
        let thawed = vm.thaw(&empty_program(), &frozen, Some(&ty)).expect("thaw");
        assert!(matches!(
            thawed,
            Value::Ref { frame: COMPTIME_MEMORY_FRAME, ref projection, .. } if projection.is_empty()
        ));
        assert_eq!(
            vm.read_reference(&thawed, FrameId(0), &[]).expect("read"),
            Value::Int(2)
        );
        assert_eq!(freeze(&vm, thawed).expect("freeze again"), frozen);
    }

    #[test]
    fn freezing_a_reference_to_frame_storage_is_rejected() {
        let vm = VmBackend::default();
        let error = freeze(
            &vm,
            Value::Ref {
                frame: 0,
                slot: 0,
                projection: Vec::new(),
            },
        )
        .expect_err("a frame reference has no compile-time form");
        assert!(error.to_string().contains("run-time storage"), "{error}");
    }

    #[test]
    fn frozen_pointer_distinguishes_dangling_and_empty_and_rejects_cycles() {
        let mut vm = VmBackend::default();
        assert_eq!(
            freeze(
                &vm,
                Value::Pointer {
                    allocation: 0,
                    offset: 0
                }
            )
            .expect("dangling"),
            CtValue::Pointer {
                memory: None,
                offset: 0
            }
        );
        let empty = vm.heap_alloc(0, 8, None).expect("empty allocation");
        assert_eq!(
            freeze(&vm, empty).expect("empty"),
            CtValue::Pointer {
                memory: Some(vec![]),
                offset: 0
            }
        );
        let cycle = vm.heap_alloc(1, 8, None).expect("allocation");
        let Value::Pointer { allocation, .. } = cycle else {
            unreachable!("heap allocator returns a pointer")
        };
        vm.heap_store(allocation as usize - 1, 0, cycle.clone());
        assert!(
            freeze(&vm, cycle)
                .expect_err("cycle")
                .to_string()
                .contains("cyclic pointer memory")
        );
    }

    #[test]
    fn take_and_destroy_restore_uninitialized_heap_storage() {
        let mut vm = VmBackend::default();
        let Value::Pointer { allocation, offset } = vm.heap_alloc(1, 8, None).expect("allocation")
        else {
            panic!("allocation did not return a pointer");
        };

        assert!(vm.heap_read(allocation, offset, 0).is_err());
        let (region, slot) = vm.heap_index(allocation, offset, 0).expect("slot");
        vm.heap_store(region, slot, Value::Int(7));
        assert_eq!(
            vm.heap_take(allocation, offset, 0)
                .expect("initialized take"),
            Value::Int(7)
        );
        assert!(vm.heap_take(allocation, offset, 0).is_err());

        vm.heap_store(
            region,
            slot,
            Value::Tuple(vec![Value::Int(1), Value::Int(2)]),
        );
        vm.heap_destroy(&empty_program(), allocation, offset, 0, None, None)
            .expect("initialized destroy");
        assert!(vm.heap_read(allocation, offset, 0).is_err());
    }

    #[test]
    fn never_written_heap_storage_is_destroyable_and_forwards_on_take() {
        let mut vm = VmBackend::default();
        let Value::Pointer { allocation, offset } = vm.heap_alloc(2, 8, None).expect("allocation")
        else {
            panic!("allocation did not return a pointer");
        };
        // Never written: a read traps, a destroy is a no-op, a take yields
        // `Undef` once and leaves a taken slot that traps thereafter.
        assert!(vm.heap_read(allocation, offset, 0).is_err());
        vm.heap_destroy(&empty_program(), allocation, offset, 0, None, None)
            .expect("destroying a never-written slot is a no-op");
        assert!(
            vm.heap_destroy(&empty_program(), allocation, offset, 0, None, None)
                .is_err()
        );
        assert!(matches!(
            vm.heap_take(allocation, offset, 1)
                .expect("take forwards the never-written state"),
            Value::Undef
        ));
        assert!(vm.heap_take(allocation, offset, 1).is_err());
        // Storing `Undef` re-marks the slot; storing a value clears it.
        let (region, slot) = vm.heap_index(allocation, offset, 1).expect("slot");
        vm.heap_store(region, slot, Value::Undef);
        vm.heap_destroy(&empty_program(), allocation, offset, 1, None, None)
            .expect("a forwarded never-written slot destroys as a no-op");
        vm.heap_store(region, slot, Value::Int(3));
        assert_eq!(
            vm.heap_read(allocation, offset, 1).expect("read"),
            Value::Int(3)
        );
        assert_eq!(
            vm.heap_take(allocation, offset, 1).expect("take"),
            Value::Int(3)
        );
        assert!(vm.heap_take(allocation, offset, 1).is_err());
    }

    #[test]
    fn uninit_storage_payload_take_and_traps() {
        assert_eq!(
            VmBackend::uninit_storage_payload(
                Value::UninitStorage(Some(Box::new(Value::Int(7)))),
                "take"
            )
            .expect("initialized take"),
            Value::Int(7)
        );
        let uninitialized = VmBackend::uninit_storage_payload(Value::UninitStorage(None), "take");
        assert!(
            uninitialized
                .as_ref()
                .is_err_and(|error| error.to_string().contains("uninitialized MaybeUninit")),
            "expected uninitialized trap, got {uninitialized:?}"
        );
        assert!(VmBackend::uninit_storage_payload(Value::Int(1), "take").is_err());
    }

    #[test]
    fn uninit_payload_store_initializes_and_overwrites_without_drop() {
        let place = |root_ty: Ty| {
            let mut place = MirPlace::root(0, Some(root_ty));
            place.project(Proj::UninitPayload, Ty::int());
            place
        };
        let storage_ty = Ty::new(TyKind::Struct(
            SymbolRef::new(mojito_types::types::UNINIT_STORAGE_TYPE_NAME),
            vec![mojito_types::types::TyArg::Ty(Ty::int())],
        ));
        let mut vars = vec![Value::UninitStorage(None)];

        // Reading the payload of uninitialized storage traps.
        assert!(load_place(&mut vars, &[], &place(storage_ty.clone())).is_err());

        // A final payload store initializes the slot...
        store_place(&mut vars, &[], &place(storage_ty.clone()), Value::Int(1))
            .expect("initializing store");
        assert_eq!(
            load_place(&mut vars, &[], &place(storage_ty.clone())).expect("initialized read"),
            Value::Int(1)
        );
        // ...and a second store overwrites raw, without touching the old payload.
        store_place(&mut vars, &[], &place(storage_ty), Value::Int(2)).expect("raw overwrite");
        assert_eq!(vars[0], Value::UninitStorage(Some(Box::new(Value::Int(2)))));
    }

    #[test]
    fn uninit_storage_drops_as_a_leaky_no_op() {
        // Discarding storage that still holds a payload must not run any
        // destructor: upstream MaybeUninit leaks by design.
        let mut vm = VmBackend::default();
        vm.drop_value(
            &empty_program(),
            Value::UninitStorage(Some(Box::new(Value::Str("leaked".to_string())))),
            None,
        )
        .expect("no-op drop");
        vm.drop_value(&empty_program(), Value::UninitStorage(None), None)
            .expect("no-op drop of uninitialized storage");
    }
}

#[cfg(test)]
mod input_override_tests {
    use super::*;

    #[test]
    fn input_override_serves_lines_and_echoes_prompts_to_output() {
        let mut vm = VmBackend::default();
        vm.set_input_override(b"World\r\n".to_vec());

        let first = vm
            .input_from_override(Value::Str("Name: ".to_string()))
            .expect("first injected line");
        assert_eq!(first, Value::Str("World".to_string()));

        // The buffer is exhausted: EOF raises, the same as builtin_input on
        // closed stdin and as upstream's `input()`.
        let second = vm
            .input_from_override(Value::Str("Again: ".to_string()))
            .expect_err("EOF raises");
        assert!(
            matches!(&second, RuntimeError::Raised(Value::Str(message)) if message == "EOF"),
            "{second:?}"
        );

        // Prompts land in the captured output byte-for-byte (no newline),
        // matching a native executable writing prompts to stdout.
        assert_eq!(vm.output(), "Name: Again: ");
    }

    #[test]
    fn input_override_rejects_a_non_string_prompt() {
        let mut vm = VmBackend::default();
        vm.set_input_override(Vec::new());
        assert!(vm.input_from_override(Value::Int(3)).is_err());
    }
}

mod adapters;
mod dispatch;
use dispatch::CallTypes;
mod invoke;
mod libc;
mod values;
mod views;
