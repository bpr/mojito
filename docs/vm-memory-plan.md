# The VM Interprets Concrete MIR Over Byte-Addressed Memory: Staged Plan

**Status:** plan recorded 2026-12-05 at `f5c4873b6`. every slice has
landed: F1 (R2855) through F7 (R2861), the cut-over F8 (R2862), F9
(R2863), and F10 (R2864).
The tasks are on [`docs/roadmap.md`](roadmap.md)'s `mojo-shape` track,
one entry per slice below (R2855–R2864), chained by their Depends bullets.
[`docs/memory-lowering-plan.md`](memory-lowering-plan.md) (R2866–R2874,
`pmir`) stages the MIR memory-op lowering this plan leaves out. This
document is their design record. Update it as slices land.

**Scope rule (as in [`docs/core-mir-plan.md`](core-mir-plan.md)).** A
slice covers the shapes the corpus and the bundled library spell. If a
slice meets a shape no fixture or library body needs, the engine refuses
it with an explicit `RuntimeError::Unsupported`, and the slice does not
file it as a prerequisite. A slice that finds a type `LayoutCx` refuses
handles it in that slice. The layout is the native backend's contract, so
the fix goes in `mojito_dialect::layout`, never in a VM-only representation.

**Goal.** The VM runs concrete MIR the way upstream's elaborator runs a
concrete function: over an emulated byte address space, at the native
data layout. A register holds the bytes of its MIR type's layout, and
memory is bytes. Struct, variant, string, and closure values have the
forms [`docs/native-abi.md`](native-abi.md) gives them. `CtValue` appears
in two places only: constants the program holds, and compile-time
evaluation's crossing (`call_concrete`'s arguments and result). The VM
and Pliron then compute one layout, so a VM-only misbehavior can no
longer come from the VM's representation.

## What Mojo does

- **The elaborator interprets concrete IR.** `IREvaluator::evaluateApplyLike`
  demands the callee, evaluates the concrete function on the
  `BytecodeInterpreter`, and writes the result back as an attribute
  ([`docs/notes/ctfe-request-path.md`](notes/ctfe-request-path.md),
  §Upstream).
- **The interpreter keeps an emulated address space.** It compiles each
  function to `FunctionIRBytecode`, evaluates an op through its interpreter
  hook or its folder, and keeps an emulated address space for loads and
  stores. It needs no JIT ([`docs/pliron-future.md`](pliron-future.md),
  "The compile-time interpreter is a bytecode VM"). Meta-code "supports
  ~arbitrary logic, including malloc".
- **It runs the ops after `LowerLIT`.** These are `pop.stack_allocation`,
  `kgen.struct.gep`, `pop.load`, `pop.store`, and `kgen.struct.create` /
  `extract`, at the layout LLVM lowering also uses. A parameter-domain
  pointer is a memory handle (`#interp.memory_handle<…>`, R1647), and the
  value it holds is materialized out as bytes.
- **Run time is native code.** `mojo run` compiles. No interpreter runs a
  program, so no second value model exists.

## What Mojito does

Measured at `f5c4873b6`. Paths are under `crates/mojito-vm/src/` unless
written in full.

- **`Value` is dynamically typed** (`runtime.rs:18`, 21 variants):
  - host scalars (`Int`, `UInt`, `Float64`, `Bool`);
  - `Str`;
  - `Struct { name, fields: Vec<(String, Value)> }`;
  - `Simd { dtype, lanes }`;
  - `Tuple`, also used for `!pop.array` and literal structs;
  - `Variant { alternatives: Vec<Ty>, index, value }`;
  - `Pointer { allocation, offset }`, with the offset in elements;
  - `Ref` and `PlacePointer`, a frame slot plus `RefProjection`s;
  - `Function`, `Closure`, `Dtype`, `Attribute(CtValue)` and
    `ComptimeList`;
  - `Moved`, `Uninit`, and `ByteView`.

  `Clone` deep-copies, which is how the VM gets value semantics. About 900
  `Value::` sites, most in `runtime.rs` (2,498 lines), `backend/vm.rs`
  (2,910), `exec.rs` (1,869), `views.rs` (1,475), and `references.rs`
  (1,053).
- **The heap holds one `Value` per element** (`HeapAllocation.slots`,
  `backend/vm.rs:1862`), and `mjrt_alloc` divides a byte size by the
  pointee stride (`libc.rs:658`).
- **References are frame-slot handles.** Projections name fields
  (`RefProjection::Field(String)`). Heap elements are reached through an
  interned `pointer_roots` frame, and compile-time memory through
  `COMPTIME_MEMORY_FRAME`.
- **Hard-coded library walks.** A projection that crosses into heap
  storage walks `List`'s `_storage._alloc._ptr` by lang item
  (`references.rs:500`, `:574`, `:997`). `String`'s field names and cap
  flags are redefined locally (`values.rs:522`) instead of being read from
  `rt_abi`.
- **Bitcasts go through a side system.** A cast that the layout does not
  make plain interns a `ByteView`. It encodes the covered values to bytes
  with `LayoutCx`, splices, and decodes back (`views.rs:188–470`). Bytes it
  cannot decode are kept in the `retained` side table.
- **Calls are resolved by name.** A call is looked up with `prog.index_of`,
  a linear scan (R583). `field.get` finds its field by string
  (`get_field`, `backend/vm.rs:2037`). A one-field struct is "held" as its
  field and boxed at boundaries (`register_field`).
- **libc buffers are one slot per byte.** Each byte is a
  `Value::Simd{UInt8}` (`views.rs:312–371`, `backend/vm.rs:317`).
- **Compile-time evaluation thaws and freezes `Value`.**
  - `call_concrete` (`backend/vm.rs:469`) thaws `CtValue` arguments
    (`adapters.rs:91`) and freezes the result (`backend/vm.rs:530`, `:864`).
  - A pointer freezes as `CtValue::Pointer` with one entry per element
    slot.
  - A nominal `String` freezes as its text (R2613).
  - Run-time `Const::Value` is thawed the same way (`exec.rs:518`).
- **Already shaped for F:**
  - `mojito-vm` uses `LayoutCx` (`mojito_dialect::layout`) for
    strides and byte views.
  - `RegionCursor` (then `backend/vm/regions.rs`) moves a frame through its
    `hlcf`/`lit.try` regions without touching values.
  - The pure core ops' lane evaluators are shared
    (`mojito_dialect::mlir::{binary_lane, unary_lane, cast_lane,
    splat_lane}`, G14).
  - Concrete verification admits only `mir/core.rs`'s ops (G15).
  - `pointer_address` already encodes an address as
    `allocation << 32 | offset` (`runtime.rs:748`).
- **The cost.** About 14 open roadmap entries are VM-only misbehaviors of
  this model. F9 re-probes them: R1682, R89, R2140, R2624, R2457, R2378,
  R2437, R583, R2619, R2620, R241, R2212, R2613, and R2225.

## The target invariant

- **An address is `allocation_id << 32 | byte_offset`.** Id 0 is null.
  Ids are never reused, so a stale address always names a dead allocation.
- **An allocation holds:**
  - its bytes;
  - a per-byte init mask;
  - its kind;
  - a liveness flag.

  The kinds are:
  - `Stack`: one per frame, holding its slots' `pop.stack_allocation`s
    at offsets fixed when the function loads, as a native frame holds
    them, freed when the frame exits;
  - `Heap`: `mjrt_alloc` and `mjrt_free`;
  - `Constant`: read-only interned literal text and materialized constants;
  - `Comptime`: `store_to_mem`, never freed;
  - `Code`: one per function, whose address a function value holds and
    whose bytes cannot be read.
- **Every diagnostic the VM gives today stays.** A typed scalar read of an
  uninitialized byte is `UninitRead`. A move-out clears the slot's init
  bits, as the `Moved` tombstone did. Use after free, double free, a
  dangling stack address, and out-of-bounds access each trap with today's
  category.
- **A register holds the bytes of its MIR type's layout,** with an init
  mask when the type is an aggregate.
  - An instruction reads a register through its static type, and nothing
    dispatches on a runtime tag.
  - A zero-sized register holds nothing. Its meaning (a `StringLiteral`'s
    text, a literal's value) comes from its type, as it does natively.
  - A type `LayoutCx` refuses (a type, a trait, `!kgen.deferred`,
    `ComptimeList`, a generator) is held in the frame's attribute table,
    as upstream's interpreter holds attributes. Holding one is legal only
    under compile-time evaluation.
- **A loaded function is upstream's `FunctionIRBytecode`.** When the
  engine loads a function it fixes:
  - each register's offset in the frame's register block;
  - each call's callee index;
  - each `field.get`'s, `struct.extract`'s, and place projection's byte
    offset.

  The offsets come from `LayoutCx`, mirroring Pliron's `place_address`
  (`crates/mojito-pliron/src/lower/places.rs:16`).
- **Values have the native ABI's forms:**
  - `MjString` (24/8) in its inline, owned, and static forms;
  - `MjStrDesc` for `!kgen.string`;
  - a `u32` variant tag, with the payload at `variant_layout`'s
    `payload_offset`;
  - closures as `{invoke, env}`, with an env record of one pointer per
    capture;
  - a 1-byte `Bool`.

  The constants come from `mojito_native_core::rt_abi` and are not
  redefined.
- **`mjrt_*` and the libc allowlist are emulated over the address space.**
  Their signatures are checked against `rt_abi::RT_SYMBOLS`.
  - The VM does not link `mojito-runtime`: that crate's traps `exit` the
    process and its allocator is process-global.
  - A buffer is a byte slice of an allocation.
- **One materializer.** One function in `mojito-dialect` turns a
  `CtValue` at a type into a byte image plus relocations: addresses of
  other images, interned text, and function symbols.
  - The VM uses it for constants and for compile-time arguments.
  - Pliron stores its image too (F10).
  - Freezing stays type-directed. It reads typed bytes and walks the
    allocation behind each pointer into `CtValue::Pointer`.

## Slices

The engine was built in `crates/mojito-vm/src/machine/`, beside the
`Value` VM, and selected by a temporary `--backend=vm-bytes`
(`BackendKind`). Until the cut-over (F8):

- the current VM is the oracle;
- there is no bridge code between the two engines;
- an op the engine does not run yet is
  `RuntimeError::Unsupported("vm-bytes: <op>")`.

Each slice's acceptance was a count from `scripts/sweep-vm-bytes`
(deleted with the old VM at F8), recorded in its landed note.

### F1. Engine skeleton and the differential sweep (R2855)

- Covers the address space, the allocation table, loaded functions,
  register blocks, and frames.
- `RegionCursor` moves to a module both engines share.
- Covers `call` by callee index; `const` of scalars; `binary`, `unary`,
  `pop`, and `select` over scalars through the shared lane evaluators; and
  return.
- `BackendKind::VmBytes` and its `--backend=vm-bytes` spelling.
- `scripts/sweep-vm-bytes`:
  - runs every runnable fixture on both engines with a release binary;
  - compares stdout, stderr, and exit status;
  - prints match, mismatch, and unsupported counts and each engine's wall
    time, using the one-line progress display;
  - writes the mismatch list under `target/probes/`.

**Landed (R2855, 2026-12-05).**

- `crates/mojito-vm/src/machine/` holds the engine, `VmBytesBackend`:
  `memory.rs` the allocation table, `load.rs` the loaded functions,
  `lanes.rs` the lane codec, and `mod.rs` the frames and driver.
- The table holds the `Stack` and `Code` kinds. `Heap` joins with F2's
  `mjrt_alloc`, `Constant` with F5's materializer, and `Comptime` with
  F7's `store_to_mem`, each with the op that makes one.
- A frame's parameters are `Stack` allocations holding the call's operand
  bytes, freed when the frame exits. Each function's code is a zero-sized
  `Code` allocation.
- A register whose type `LayoutCx` refuses has no slot, and an op naming
  one loads as a refusal.
- `RegionCursor` is `crates/mojito-vm/src/machine/regions.rs`, walking the
  blocks and region ops the loader lays out and reading registers
  through `RegisterFile`: the VM's `[Value]`, the engine's register
  block.
- A constant into a zero-sized register (a literal, a `StringLiteral`) is
  no op, as the type carries its value, and `#interp.uninitmem` leaves
  its register unwritten. `pop.dtype.to_ui8` and `pop.dtype.from_ui8`
  copy the one-byte code.
- `tests/snapshots/mir/vm_bytes_scalar_ops.mir` runs a call, a loop's
  region transfers, and `binary`, `unary`, and `pop` on both engines
  (`tests/artifact_exec_test.rs`).
- The sweep at landing, over 2118 runnable fixtures: 2 match, 0
  mismatch, 2099 unsupported, and 17 the VM itself fails
  (`oracle-fails`: 16 compile errors and `union_many_cases.mojo`'s
  timeout under load). A program's first refusal is almost always a struct
  constant (2078, 2027 of them the `RawFileDescriptor` that `print`
  reaches), which F5's materializer runs; the rest are `var.*` (13, F2),
  `struct.create` (7, F3), and `external_call` (1, F5). The 2 matches
  print nothing and run only F1's ops.

### F2. Variables, references, places, and pointers (R2856)

- `var.declare` is a stack allocation. `var.store` and `var.use` are a
  store and a load. A move-out clears the slot's init bits.
- `ref.make` is an address. `ref.read` and `ref.write` are a load and a
  store.
- `place.*` computes a projection's address at the loaded offsets.
- Also covered: `store_to_mem`, `array.gep`, `pointer.convert`,
  `pointer.bitcast`, `pop.offset`, `pop.pointer_to_index`, `atomic`, and
  the heap through `mjrt_alloc`, `mjrt_free`, `mjrt_pointer_status`, and
  `mjrt_dealloc`.
- A bitcast is a reinterpretation of bytes, so no view system exists.
- A call passing an address: a method's receiver, a `mut`, `ref`, or
  by-address argument, and an initializer's `out self` storage. F1 runs
  only calls whose operands each pass by value, one per parameter.

**Landed (R2856, 2026-12-05).**

- `machine/place.rs` loads a place as a base slot (its storage, or the
  address it stores) and byte steps: field and constant-element offsets
  from `LayoutCx`, a pointer subscript's load and stride, a pack
  subscript's bounds guard and stride, and a `Variant` payload's tag
  guard. The rule is Pliron's `place_address`, the recorded place of a
  `ref` binding included; loading therefore decodes each region right
  after its op, in program order, as Pliron lowers it. `machine/access.rs` runs the memory ops over the
  address space.
- A frame's variable slots share one `Stack` allocation laid out at load,
  as a native frame holds its `pop.stack_allocation`s; it is freed when
  the frame exits. `var.declare` clears its slot's init bits, and a move
  (`var.use` move or forward, `place.move`) clears them after the load.
- A call binds each parameter slot by the callee's convention
  (`load::Binding`): the operand's bytes copied into the slot, the
  caller's storage a `mut`, `ref`, or by-address operand addresses
  (`mir::address_parameters`), or an initializer's fresh `out self`
  storage, whose bytes the call returns. A value register handed to a
  by-address slot (an owned memory-only operand, as `__moveinit__`'s
  `deinit take` receives) is copied in, as Pliron passes the register's
  storage. A `var.use` naming its `__copyinit__` or `__moveinit__` is that
  call over `out self` and the slot, and a move clears the slot when the
  call returns. A `Never` result register is never written.
- A borrowing `var.use` into a reference register is the slot's address;
  into a register of the slot's own type (a function value) it is a load.
- `store_to_mem` makes a `Comptime` allocation; `mjrt_alloc` and
  `mjrt_free` make and end `Heap` ones, a zero-sized one and null freeing
  nothing. `pointer.convert`, `pointer.bitcast`, and
  `pop.pointer_to_index` copy the 8-byte address; `pop.offset` and
  `array.gep` advance it within its allocation's offset word, so an
  out-of-bounds address traps when accessed. `atomic` runs `load`,
  `store`, `rmw` (by the lane evaluators), `cmpxchg`, and `fence`.
- `mjrt_pointer_status` and `mjrt_dealloc` are not run: no library body
  spells them (the scope rule).
- A load of a lane or address value checks every byte holds one
  (`vm: read of uninitialized memory`); an aggregate load copies the
  bytes, as a register carries no init mask until F3.
- `tests/snapshots/mir/vm_bytes_memory_ops.mir` runs a `mut` argument, a
  reference read and write, an offset heap pointer, an initializer's
  `out self` with field stores, and a read after `mjrt_free` on both
  engines (`tests/artifact_exec_test.rs`).
- Over every runnable fixture, no `var.*`, `place.*`, `ref.*`, pointer,
  `atomic`, or `mjrt_alloc`/`mjrt_free` op, and no direct `call`, loads
  as a refusal. The sweep at landing, over 2118 runnable fixtures: 3 match, 0
  mismatch, 2099 unsupported, and 16 the VM itself fails, the first
  refusals all constants (2077), `struct.create` (10), `array.create`
  (8), and `field.get` (1). Every program
  still stops at an op of a later slice before it reaches an F2 op (the
  `RawFileDescriptor` constant `print` reaches, F5), so F2's ops run at
  run time only in the snapshot until F5 lands.

### F3. Aggregates (R2857)

- `struct.create` and `struct.extract` are covered. `field.get` reads at a
  loaded offset, so no field name survives loading.
- `array.create`, `array.repeat`, `array.get`, and `array.replace` are
  covered.
- `value.copy` is a byte copy that carries the init mask, or a call when
  its row names a constructor.
- `variant.*` is covered at `variant_layout`.
- Tuples, `RuntimePack`, and `LitRefPack` are covered at their C-struct
  layouts.

**Landed (R2857, 2026-12-05).**

- A register carries an init mask (`machine/registers.rs` `Block`). It
  starts set, and only an op whose result may hold no value in some byte
  writes it: an aggregate's construction, extraction, copy, or load, a
  transfer, a call's result, and `#interp.uninitmem`, which now marks its
  register. A register has one defining op, so a lane or address result's
  mask stays set. A store, a call operand, and a return carry the mask
  (`memory::Held`), so an aggregate keeps the bytes it holds no value in
  through memory, and F2's unchecked aggregate load is now a masked one.
- `struct.create`, `array.create`, and `array.repeat` load as
  `Op::Assemble`: each part at its `LayoutCx` offset, every other byte
  (padding) holding no value. The field types come from the struct's
  declaration, a `SIMD`'s storage, or a literal struct's or pack's
  elements (`literal_struct_elements`, `RuntimePack`).
- `field.get` of a value, `struct.extract`, `array.get`, and
  `variant.take` load as `Op::Extract` of the part's byte range; a scalar
  part's every byte must hold a value. `field.get` through a reference is
  `ref.read` at the field's offset. `array.replace` is a copy and a part
  written over it.
- `value.copy` naming no constructor is a byte copy carrying the mask.
  One naming a constructor, and a `variant.make` or `variant.copy` naming
  one, is a call of it over `out self` and the source register's bytes;
  for a `Variant`, the call's result is the payload, after the tag is
  written. A `variant.make` constructor the program does not define moves
  bit for bit, as Pliron's `move_reg_into` does.
- `variant.is`, `variant.tag`, and `variant.get` read the `u32` tag as a
  typed scalar; `variant.get`'s mismatch names both alternatives' types,
  in the VM's words.
- `tests/snapshots/mir/vm_bytes_aggregate_ops.mir` runs every F3 op on
  both engines (`tests/artifact_exec_test.rs`), with a tag mismatch on
  both and, on the byte engine, the typed read of an array element built
  of `#interp.uninitmem`; the VM's `Value::Uninit` reads as a value
  there. Post-elaboration passes fold a constructor-naming `value.copy`
  into a call and drop a dead `variant.tag`, so neither reaches the
  engine in the snapshot.
- Over every runnable fixture, no `struct.*`, `field.get`, `array.*`,
  `value.copy`, or `variant.*` op loads as a refusal. The two
  `struct.extract`s of `Atomic.compare_exchange` did, as their index
  closed as an `IntLiteral`, which the VM also refused; MIR lowering now
  closes a spelled `N:index` attribute as the `index` it names.
- The sweep at landing, over 2118 runnable fixtures: 4 match, 0
  mismatch, 2098 unsupported, and 16 the VM itself fails, the first
  refusals all constants (2087, F5), `builtin.cast` (10), and
  `simd.cast` (1), both F4.

### F4. SIMD and the remaining scalar ops (R2858)

- `simd.*` (make, cast, bitcast, shuffle, select, extract, insert,
  reduce) through the shared evaluators.
- `builtin.cast`, `llvm.intrinsic`, `is_run_in_comptime_interpreter`,
  `kgen.source_loc`, and `param_list.address` are covered.
- A bool vector packs one bit per lane, as `docs/native-abi.md` lays it
  out.

**Landed (R2858, 2026-12-05).**

- `machine/vector.rs` loads and runs the lane ops over the register
  block, each lane through an evaluator the VM shares: `simd.make` by
  `splat_lane`, one element splatted to every lane; `simd.cast` by
  `cast_lane`; `simd.select`, `simd.extract`, `simd.insert`, and
  `simd.shuffle` (a known mask over the sources laid end to end) by lane;
  and `simd.reduce` by `SimdReduction`. A lane index past the vector traps
  with the VM's message.
- A `bool` vector packs one bit per lane (`machine/lanes.rs`, F1), so
  `simd.bitcast` copies the operand's bits, its lanes' total width, and
  clears the rest of the result.
- `llvm.intrinsic` runs through `mojito_dialect::llvm_intrinsic::evaluate`,
  the lane-level evaluator the VM's `runtime::llvm_intrinsic` now calls
  too; a literal struct result (`vector.deinterleave2`'s) is written
  element by element at its C offsets, and a `NoneType` one not at all.
- `builtin.cast` is a byte copy, as `index` and `Int`, `i1` and
  `!kgen.scalar<bool>`, and `ui8` and `!kgen.scalar<ui8>` share a layout.
  `is_run_in_comptime_interpreter` answers `False` (`Op::InComptimeInterpreter`),
  as no compile-time evaluation runs on the engine until F7.
- Not run: `param_list.address`, whose 22 fixtures address
  `!kgen.string` elements, an image of interned text, which F5's
  materializer writes; and `kgen.source_loc`, which the driver resolves
  to constants at run time, so only a compile-time application (F7)
  holds one, its file an interned `!kgen.string` too. Each loads as a
  refusal, filed on R2859 and R2861.
- `tests/snapshots/mir/vm_bytes_simd_ops.mir` runs every F4 op on both
  engines (`tests/artifact_exec_test.rs`), with a lane index past the
  vector trapping alike on both.
- Over every runnable fixture, no `simd.*`, `llvm.intrinsic`,
  `builtin.cast`, or `is_run_in_comptime_interpreter` op loads as a
  refusal. The sweep at landing, over 2118 runnable fixtures: 5 match, 0
  mismatch, 2097 unsupported, and 16 the VM itself fails, the first
  refusals all constants (F5).

### F5. Strings, constants, and function values (R2859)

- The shared materializer goes in `mojito-native-core` (in
  `mojito-dialect` since R3561), ported from
  Pliron's `store_parameter_value`
  (`crates/mojito-pliron/src/lower/consts.rs:420`).
- `const` of every `CtValue` goes through it.
- A `StringLiteral`'s text is interned once into a constant allocation,
  with a trailing NUL. `pop.string.size` and `pop.string.address` read its
  `MjStrDesc`.
- `param_list.address` is a constant allocation of its elements' images,
  written once by the materializer (the corpus's are `!kgen.string`
  enum case names).
- `closure.make` builds `{invoke, env}`, and `call.indirect` calls through
  it.
- `external_call` covers the full libc allowlist and `mjrt_*`. The
  `_DirentLinux` and `stat` images are written at their library layouts.
- stdout and stderr are captured as `Backend::output()` and `stderr()`
  return them today.

**Landed (R2859, 2026-12-05).**

- `materialize` (now `mojito_dialect::materialize`) is the one materializer:
  `materialize` and `materialize_array` turn a closed `CtValue` at a type
  into an `Image`, its bytes at the native layout with an init mask
  (padding and a frozen allocation's unwritten slot hold no value), and
  `Relocation`s to interned text, a function's code, fresh memory written
  from a nested image (a frozen pointer's allocation, which the program
  owns and may free), or compile-time memory (`StoreToMem`). It covers
  Pliron's `store_parameter_value` shapes: lanes (a `bool` vector packed),
  `!kgen.dtype`, `!kgen.string` as an `MjStrDesc`, a nominal `String` as
  its static form (`cap` 0), a bare function as `{invoke, null}`,
  pointers, `Variant`s, tuples, packs, `!pop.array`s, and structs by
  their declared fields, a one-field struct holding its field's value. A
  top-level pointer to frozen bytes addresses them interned, as Pliron's
  constant global does.
- The engine's `const` goes through it when the lane encoder does not
  cover the value (`Op::Materialize`, `machine/constants.rs`); the
  `Constant` allocation kind is read-only. Each text is interned once
  with a trailing NUL. `pop.string.size` and `pop.string.address` read a
  `!kgen.string` register's `len` and `data` words, or a string literal's
  text from its type.
- `param_list.address` is a `Constant` allocation of the elements'
  image, written the first time it runs (`Op::ConstantAddress`).
- `closure.make` is `{invoke, env}`: `invoke` the function's `Code`
  address, `env` a `Stack` record of one address per captured place (each
  taken as `ref.make` takes it), freed with the frame, null when nothing is
  captured. `call.indirect` calls the function `invoke` addresses, binding
  its `out self`, then each `env` address, then each operand, as the callee
  binds them.
- `external_call` runs the libc allowlist and `mjrt_fmt_f64` and
  `mjrt_abort` over the address space (`machine/host.rs`), checked when it
  loads against `rt_abi::RT_SYMBOLS` (each operand's and the result's
  size) or the allowlist row (arity). Descriptors 1 and 2 append to the
  captured output and error. `readdir` rewrites one 280-byte
  `struct dirent` record per stream, and `__xstat`/`__lxstat` write
  glibc's `struct stat` fields, which `_CStat` declares in order.
- Running the corpus showed three rules of earlier slices too strict for
  native code, each now Pliron's:
  - An extraction (`field.get` of a value, `struct.extract`,
    `array.get`, `variant.take`, `variant.get`) carries the init mask
    instead of trapping (F3's rule), and an op computing over a byte
    holding no value leaves its result holding none, as LLVM's poison
    propagates (`poisoned`, `machine/mod.rs`). Optimized MIR computes
    speculatively: `range`'s `Optional` payload is extracted before the
    loop tests it, and a raising call's result is added to before the raise
    is tested. An integer division by an undefined divisor, an access
    through an undefined address, and an undefined heap or host operand
    trap, so the F3 snapshot's uninitialized element still traps, at its
    division.
  - A load or store of a `bool` vector moves its packed bytes, the store
    size of `<n x i1>`, leaving the rest of its layout's bytes as they are
    (`load::moved`; `pointer_byte_view_kept_bytes.mojo`).
  - A reference handed to a by-value aggregate parameter binds the
    referent's bytes, as Pliron passes the referent's address
    (`Operand::Referent`; `nested_operands_type_once.mojo`'s tuple
    `__deinit__` chain).
- Two fixtures where the engine is right and the current VM is not:
  `parameter_value_consuming_receiver.mojo` prints `EBOGUS.` as the pin
  does, where the VM prints `EBOG` and three NULs; and
  `assets/runtime_error/pointer_to_place_offset_traps.mojo` reads the
  neighboring stack slot, as the pin does, where the VM traps (R2212,
  re-probed by F9).
- Over every runnable fixture, no op loads as a refusal. The sweep at
  landing, over 2118 runnable fixtures: 1947 match; 148 refuse at a raising function's `lit.error_return` (F6);
  6 mismatch, the two above and four `assets/runtime_error` traps whose
  category or context differs from the VM's (F6, R2860's probes); and the
  VM itself fails 17, one of them `union_many_cases.mojo` passing the
  sweep's 120-second limit under load (70 seconds alone, on each engine).

### F6. Raising, traps, and diagnostics (R2860)

- `try`, the raising outcome, and the uncaught-error report, read from
  the error's `MjString`.
- Each trap category on `assets/runtime_error`, and the parity manifest's
  `error-differential` and `undefined` rows, with the same categories as
  the current VM.
- Acceptance: the sweep shows no unexplained mismatch across `ok`,
  `runtime_error`, and `ownership_ok` (see "What would stop a slice").

**Landed (R2860, 2026-12-05).**

- A call's raise edge loads as `load::Edge`: its flag register, and the
  caller's error slot with its size. A raising function's error slot
  loads as `load::ErrorSlot`, with the `Report` its error reads as when
  it leaves the program.
- `lit.error_return` reads the error slot's bytes, with their init mask,
  and frees the frame. The caller's `Continuation` holds the edge's
  `Raise`: the flag's register, and the address of the error slot it
  writes. The raise sets the flag, writes the error into that slot, and
  leaves the call's destination holding no value, as upstream's throwing
  call returns its flag. A storage the call consumed holds no value
  whether the call returns or raises. `try.raise` and the `except`
  region run on the shared cursor, as before.
- An error that reaches the base frame, or a call with no raise edge,
  ends the program as `RuntimeError::Raised`, displayed `unhandled
  error: <message>`, as `mjrt_unhandled_error` prints it:
  - an `Error`'s message is its `_error` `String`, read in the inline,
    owned, or static form `rt_abi`'s `MJ_STRING_*` constants describe;
  - a field-less struct (`StopIteration`) reads as `Name()`, as Pliron's
    `store_error_into` writes it;
  - a struct with fields is the refusal `vm-bytes: an unhandled error,
    an error of type … with fields`. No fixture leaves one uncaught, and
    Pliron rejects it too (the scope rule).
- `RegisterFile::holds_true` is fallible. The byte engine's `if` and
  elif condition on a `Bool` holding no value traps as
  `vm: read of uninitialized memory`, as a branch on poison is undefined
  natively. The VM's `[Value]` registers never fail it. No corpus
  fixture branches on one.
- Trap categories. Every trap on `assets/runtime_error` and on the parity
  manifest's `error-differential` and `undefined` rows reports the VM's
  category, with three exceptions:
  - The VM prefixes a trap under `ref.read` with its own reference handle
    (`vm: ReadRef rN received Ref { frame, slot, projection }: `). The
    engine holds an address, so it has no such context.
    `scripts/sweep-vm-bytes` drops that prefix and compares the category
    (`allocation_use_after_dealloc.mojo`, `pointer_dangling.mojo`,
    `pointer_use_after_free.mojo`).
  - `simd_element_list_too_few.mojo` reads `elems[2]` of a two-element
    array. The engine reads the eight bytes after the array, in its
    frame's next slot, which holds no value yet, and traps as an
    uninitialized read. Natively the read takes the neighboring stack
    slot (the pin hangs). The VM reports a dangling pointer because its
    element slots end. The engine is right, and the fixture's `# expect:`
    changes at the cut-over (R2862).
  - `pointer_to_place_offset_traps.mojo` (R2212, F5's note).
- `tests/snapshots/mir/vm_bytes_raise_ops.mir` runs a raise across a
  call into a `try` whose handler reads the error's field, and an
  uncaught `Stop()`, on both engines. On the byte engine it also runs a
  branch on `#interp.uninitmem` (`tests/artifact_exec_test.rs`).
- The sweep at landing, over 2118 runnable fixtures: 2095 match, 0
  unsupported, 6 mismatch, and 17 the VM itself fails (the 16 compile
  errors and `union_many_cases.mojo` under load). The mismatches are the
  three explained above, and `parameter_value_consuming_receiver.mojo`
  and `pointer_to_place_offset_traps.mojo` from F5. With the prefix
  dropped, `runtime_error` sweeps to 35 matches and 2 mismatches.

### F7. Compile-time evaluation on the engine (R2861)

- `call_concrete` thaws its arguments through the materializer. A `ref`
  argument's `StoreToMem` becomes a `Comptime` allocation.
- It freezes its result from typed bytes.
- The attribute table, fuel, and the evaluation-gated behaviors
  (atomics, intrinsics, `is_run_in_comptime_interpreter`, which F4 answers
  `False`), and `kgen.source_loc`, which only a compile-time application
  holds, answered with the pin's parameter-context placeholder.
- The elaborator's VM follows the backend switch, so `--backend=vm-bytes`
  runs compile-time evaluation on the engine too.
- Acceptance: the sweep matches with both phases on the engine, and
  `emit-mir` is unchanged across the corpus.
- R2613 is re-probed. A `String` frozen from its bytes may now keep the
  pin's representation.

**Landed (R2861, 2026-12-05).**

- `Backend::evaluate` runs a compile-time application on either engine,
  and `Backend::compile_time` picks the one the elaborator holds from
  `backend::compile_time_backend`, the per-thread kind `Compiler`
  installs around elaboration (`with_compile_time_backend`). So
  `--backend=vm-bytes` runs, and `emit-mir --backend=vm-bytes`
  elaborates, both phases on the engine.
- `VmBytesBackend::evaluate` (`machine/comptime.rs`), upstream's
  `evaluateApplyLike`:
  - loads the fragment's MIR as the elaborator verified it, once per
    fragment (`ConcreteProgram::loaded`). The VM's `Prog::new` rewrites
    a fragment's places (`Proj::Rebind`), so `ConcreteProgram` builds
    its `Prog` lazily, only for the VM;
  - thaws each argument through the materializer: a by-value one into
    its parameter slot, a by-address or `ref` one into fresh `Comptime`
    memory;
  - freezes the result from its typed bytes (`Freezer`), a `ref` result
    as its referent's `StoreToMem`, and a pointer as the slots of the
    allocation it addresses, `None` where a slot holds no value.
- The freezer reads what the bytes say, not what the VM's `Value`s
  carried:
  - a struct is named by its static type, as upstream types the
    attribute by the function's result. The VM names it by the
    instance it built. The two differ only by an erased argument's
    placeholder, and no swept program's output changes with it;
  - a pointer into `Comptime` memory is the reference to its pointee,
    unless it addresses an element of a `!pop.array` the allocation
    holds, whose elements it walks;
  - an erased (zero-sized) pointee reads at the type its allocation was
    made for, recorded when `mjrt_alloc` or `store_to_mem` made it
    (`record_held`);
  - a `String` freezes as its text, as on the VM, so R2613 still
    reproduces (`3 5 32`, as natively);
  - a `bool` vector reads only its packed bytes.
- A register of a type with no native layout (`!kgen.target`,
  `!kgen.deferred`) holds its value in the frame's attribute table
  (`Op::Attribute`), and a call into one carries it back. Only
  evaluation holds one; at run time it is a refusal.
- The elaborator's fuel (`CTFE_FUEL`) burns per frame, op, and block
  transfer. `gated` answers `is_run_in_comptime_interpreter`
  (`True` under evaluation) and refuses what the pin's interpreter
  refuses: atomics, an intrinsic LLVM cannot fold, and a float-to-integer
  cast out of range. A checked scalar load of a byte holding no value
  does not trap under evaluation: the interpreter carries poison, which
  an `out self` initializer of a `bool` vector reads.
- `kgen.source_loc` loads as the materialized
  `SourcePoint::parameter_context()`, the pin's parameter-context placeholder.
  `literal.materialize` loads as the materialized literal.
- The materializer writes a `Tuple` at a `!lit.ref.pack` (each element
  in fresh memory) and at a `VariadicList` (the `Span` over an array of
  each element's address), which compile-time arguments to a `*xs`
  collector spell.
- Census: under a temporary differential (both engines evaluating every
  application of every fixture's `emit-mir`), no application the VM
  runs fails on the engine. Every other difference is a struct's name;
  besides those, `max_or_inf[bool]` and `nan[float64]` freeze as a
  scalar where the VM keeps a one-lane `Simd`, and a `StringSpan` over a
  `String` in two `type_error` fixtures holds its whole text where the
  VM holds its first byte.
- `emit-mir` is unchanged: it prints the artifact's MIR, which holds no
  compile-time result.
- The sweep with both phases on the engine, over 2118 runnable fixtures:
  2098 match, 0 unsupported, 3 mismatch, and 17 the VM itself fails. The
  mismatches are F6's three where the engine is right
  (`parameter_value_consuming_receiver.mojo`,
  `pointer_to_place_offset_traps.mojo`, `simd_element_list_too_few.mojo`).

### F8. The cut-over (R2862)

- The engine becomes `VmBackend`, and `BackendKind::VmBytes` goes.
- Deleted:
  - `Value`, `SimdLanes`, and `RefProjection`;
  - the current engine's `backend/vm/` modules (`references`, `views`,
    `values`, `places`, `adapters`, and the rest);
  - `crossing.rs`'s `Value` forms;
  - `Backend::evaluate`'s VM arm and the per-thread engine choice
    (`backend::compile_time_backend`), as the engine is the one VM.
- A test that asserted on a `Value` reads the frozen `CtValue` instead.
- Docs:
  - `docs/architecture.md` Stage 8;
  - `docs/native-abi.md`, which says the VM now implements the layout and
    corrects the stale ABI version;
  - `docs/symbol-map.md`, `docs/features.md`, and `redesign.md`.
- Gate: every sweep mismatch left is one where the engine matches native
  and the pin, recorded in F1–F7's landed notes. If total wall time
  regresses by more than 25%, a performance entry is filed and lands
  before the cut-over.

**Landed (R2862, 2026-12-05).**

- The engine is `VmBackend` (`crates/mojito-vm/src/machine/`), the one
  VM for programs and compile-time applications alike.
  `BackendKind::VmBytes`, `backend::compile_time_backend`, the `Value`
  interpreter's `backend/vm/` modules, `Value`, `SimdLanes`,
  `RefProjection`, and `crossing.rs`'s `Value` forms are deleted, with
  `scripts/sweep-vm-bytes`.
- What the old VM gave beyond running a program moved onto the engine:
  - `Backend::bindings` freezes the snippet `__toplevel__` frame's named
    slots (`freeze_bindings`), which the driver exports, so evaluator
    tests read `CtValue`s;
  - the lifecycle log traces an error slot's store and an `except`'s
    catch (`load::Trace`);
  - a test's standard input override feeds fd 0 (`Host::set_input`).
- Three rules changed, each found by snippet-mode tests the corpus never
  reached:
  - a reference operand at a by-value parameter of another size, or a
    `!lit.ref` register at a non-reference, non-address parameter, passes
    its referent's bytes, as `lower-arg-conventions` loads it natively
    (`Operand::Referent`);
  - only a one-lane or address load is checked: a vector's load carries
    its undefined lanes as poison, as LLVM's `load` does, so an `out self`
    initializer can insert its lanes one at a time;
  - `simd.insert` defines only the lane it writes, and padding past a
    vector's lanes (a packed `bool` vector's) never poisons it.
- Gate: a release differential of the old VM against the new over all
  2118 runnable fixtures. Old 1946 s, new 1870 s, so no performance entry.
  The differences are:
  - `parameter_value_consuming_receiver.mojo` and
    `simd_element_list_too_few.mojo`, F6's, where the engine matches
    native and the pin. The latter's `# expect:` and `vm-category` now
    name the uninitialized read;
  - three pointer-lifetime traps that lose the old VM's
    `ReadRef rN received …:` prefix;
  - `pointer_to_place_offset_traps.mojo`, which no longer traps. It is
    replaced by `assets/ok/pointer_to_place_offset_steps.mojo`, which
    prints the pin's output: a pointer to one local steps by its
    pointee's size, and a field's address is its root's plus its layout
    offset. That closes R2212 and R2437. R2437's tuple-element probe is
    wrong at the pin, which prints `-1`, not `8`.

### F9. Close what F ends (R2863)

- Re-probe each VM-only entry listed under "What Mojito does" on the
  engine. Delete the ones that no longer reproduce, and refile any
  remainder by cause.
- Those entries depend on this slice, so none is fixed on the current
  engine first.
- Landed (2026-12-05). R1682, R89, R2140, R2624, R2457, R2378, R2619,
  R2620, R241, and R1214 print the pin's output on the engine, and R583's
  by-name lookup is gone: the loader resolves each call's callee index
  once. Those entries are deleted.
- Two remain, both compile-time freezes the engine kept: R2613 (a
  `String` freezes as its text) and R2225 (a `!kgen.dtype` freezes as a
  Mojito `Dtype`, so a code with no member fails elaboration). R2182's VM
  probes wait on R2181.

### F10. Pliron materializes constants with the shared materializer (R2864)

- `consts.rs` stores the materializer's image and relocations, and its own
  `store_parameter_value` walk goes.
- Acceptance: `scripts/smoke` passes natively.
- Landed (2026-12-05).
  - Pliron interns an image as a private constant global, `mjconst_<n>`
    (`ModuleShared::intern_image`). Each address that names a symbol sits
    in the global's initializer: interned text, a function value's
    `invoke` thunk, or a `#lit.store_to_mem` referent's compile-time
    memory, a private `mjcomptime_<n>` global.
  - An aggregate constant copies its image into fresh storage, and each
    address into a frozen pointer's memory, a fresh allocation the
    nested image writes, is stored over it (`store_image`). A pointer
    register holds the address its image's one relocation names.
  - A parameter list is the address of its elements' image
    (`materialize_array`), so the three per-kind list globals
    (`mjplist_`, `mjklist_`, `mjflist_`) and Pliron's own lane encoder go.

## Out of scope

- **Lowering the memory ops in MIR.** Upstream's `LowerLIT` turns
  `lit.var.decl` into `pop.stack_allocation` and the ref and place ops
  into `kgen.struct.gep`, `pop.load`, and `pop.store`. Doing that to
  Mojito's `var.*`, `place.*`, and `ref.*` rewrites SROA, `mem-2-reg`,
  `stack-reuse`, CSE, and the verifier, all of which `lower-lit` runs
  before. F's engine already gives those ops the byte semantics their
  lowering has, so the lowering is mechanical for the VM.
  [`docs/memory-lowering-plan.md`](memory-lowering-plan.md) stages it.
- **Pliron changes beyond F10.** Pliron already lowers at this layout.
- **A runtime ABI change.** If a slice needs a new `mjrt_*` symbol or
  signature, the change joins the roadmap's shared `MJRT_ABI_VERSION`
  checkbox.
- **Running a program natively instead of on the VM.** The VM stays the
  executable oracle and the compile-time evaluator.

## What would stop a slice

- **A shape the corpus and the library do not spell.** The engine refuses
  it, and nothing is filed (the scope rule).
- **A type with no layout outside compile-time evaluation.** That is a
  gap in `mojito_dialect::layout`'s contract, which Pliron shares. The slice
  extends the layout. If the extension is more than the slice can land,
  the slice files it as one entry that the slice depends on.
- **A divergence the old VM hid.** When the engine and the current VM
  disagree and the engine matches native and the pin, the engine is
  right. The slice records the fixture in its landed note and does not
  copy the old VM's behavior.
