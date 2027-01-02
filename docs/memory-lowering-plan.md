# MIR's Memory Ops Lower To Stack Allocations, GEPs, Loads, And Stores: Staged Plan

**Status:** plan recorded 2026-12-05 at `cda2677c8`, from R2865. M1
(R2866) landed 2026-12-05, and M2 (R2867) landed for the VM the same day,
its native half (R2875) too. M3 (R2868), M4 (R2869), and M5 (R2870)
landed the same day, and so did M6 (R2871). M7 (R2872) landed
2026-12-06 for the program bodies `lower-memory` lowers whole, its
remainder filed as R2879–R2881. M8 (R2873) landed the same day for
`remove-unused-params`, whose bodies now lower before elaboration, its
remainder, the inliner's lowered generic binding, filed as R2882. Of
M7's remainder, R2879, R2880, and R2881 landed 2026-12-06, and so did
R2882, its own remainder, the move of `lower-memory` before the pipeline
at both seams, filed as R2885 behind R2887 and R2888; all three landed
2026-12-06 too, closing M8. M9 (R2874) landed 2026-12-06, closing the
plan, its remainder filed as R2889 (landed 2026-12-06) and R2890. The tasks are on [`docs/roadmap.md`](roadmap.md)'s `pmir`
track, one entry per slice below (R2866–R2874), chained by their Depends
bullets. This document is their design record. Update it as slices land.

**Scope rule (as in [`docs/core-mir-plan.md`](core-mir-plan.md)).** A
slice covers the shapes the corpus and the bundled library spell. If a
slice meets a shape that no fixture or library body needs, the lowering
refuses it explicitly, and the slice does not file it as a prerequisite.
Each slice enforces its rule sites-first: it puts the check in place, runs
`scripts/smoke --suites` once to list every site, and fixes or rejects
them in the same task.

**Goal.** After `lower-lit`, MIR holds no variable slot and no place. Each
variable is a `pop.stack_allocation` whose result register is a
`!kgen.pointer`, and each place is a chain of address ops over it. Every
read and write is a `pop.load` or `pop.store`. The passes after
`lower-lit` (SROA, mem-to-reg, stack reuse, CSE, the inliner), the
elaborator, and both backends see those ops, as upstream's passes, its
elaborator, and its LLVM lowering see them after `LowerLIT`.

## What Mojo does

Upstream paths below are relative to the root of Modular's repository at
[`e6e596ce2c`](https://github.com/modular/modular/tree/e6e596ce2cdd94ae36b68ec604cba2e2927370a3),
the pin when this plan was written.

- **`LowerLIT` rewrites memory in its type phase.** `lowerLITTypes`
  (`Mojo/lib/LowerLIT/LowerLIT.cpp:2389`) is a walk that rebuilds each op
  over lowered types:

  | LIT op | Upstream result | Line |
  |---|---|---|
  | `lit.var.decl` | an in-place `pop.stack_allocation`, `count = 1`, `markedLifetimes` | `:2094` |
  | `lit.var.lifetime.start` / `.end` | `pop.stack_alloc.lifetime.*` | `:2112` |
  | `lit.ref.load` / `lit.ref.store` | `pop.load` / `pop.store` | `:2161`, `:2174` |
  | `lit.ref.struct.ger` | `kgen.struct.gep` by field index | `:2196` |
  | `lit.memcpy` | `pop.memcpy` of the element's size | `:2180` |
  | the ref casts | the operand itself | `:2126–2159` |
  | `lit.ref.pack.*` | `kgen.struct.*` | `:2266` |

  - A field GEP of a single-field struct returns its container (`:2196`).
    A register-passable struct with one field flattens to that field
    (`SingletonTypeHelper.h:41`).
- **Phase A erases the lifetime-only ops.** `lowerLITOps` (`:202`) erases
  `lit.ownership.*` and the `mark_*` ops, and turns `lit.load.consume` into
  a plain `lit.ref.load` (`:216`). A move is a load.
- **Types lose origins.** `!lit.ref<T, origin>` becomes `!kgen.pointer<T>`,
  and every origin becomes an empty struct (`:1729–1754`).
- **Variant and array addressing are library ops.** `pop.variant.bitcast`,
  `pop.variant.discr_gep`, `pop.array.gep`, and `pop.offset` are written by
  the library itself, not made by `LowerLIT`.
- **Op effects** (`POPOps.td`, `KGENOps.td:1339`): `pop.stack_allocation`
  allocates (`:1492`). `pop.load` reads (`:948`), and `pop.store` writes
  (`:1042`). The GEPs and `pop.offset` are pure.
- **The passes are custom and match these ops.**
  - SROA (`Mojo/lib/Transforms/SROA.cpp`) splits a count-1 struct
    allocation whose users are constant-index struct GEPs, loads, and
    stores (`:200`). It also splits a `!pop.array` (`:347`), splits a
    count-N allocation (`:540`), and folds a bitcast round trip so
    mem-to-reg can promote (`:595`).
  - Mem2Reg (`Mem2Reg.cpp`) promotes an allocation whose users are only
    non-volatile loads, stores *to* it, and lifetime ops (`:66`). It works
    on structured single-block regions. An allocation stored inside a
    region op becomes that op's extra results (`:551`).
  - StackReuse (`StackReuse.cpp`) treats a view (a GEP, an offset, a
    bitcast) as an alias of its allocation. It elides an allocation whose
    value always equals another live allocation's.
  - CSE is MLIR's own and reads op effects.
  - None of these use MLIR's generic mem-to-reg interfaces.
- **The order.** The passes run CheckLifetimes, then `LowerLIT`, then SROA,
  Mem2Reg, and Canonicalize before elaboration. Elaboration follows, then
  FirstOpt (SROA, Mem2Reg, StackReuse, CSE), then LateOpt, then LLVM
  (`Mojo/lib/Compiler/Pipeline/Pipeline.cpp:27–278`).
- **The interpreter.** `StackAllocationOp::interpret`
  (`POPDialect/POPOpsFolders.cpp:1832`) zero-fills. Lifetime ops are
  no-ops, and a frame's allocations are freed at return
  (`BytecodeInterpreter.cpp:404`).

## What Mojito does

Measured at `cda2677c8`.

- **`lower-lit` runs where upstream's does.**
  `crates/mojito-analysis/src/analysis/lower_lit.rs` runs after drop
  elaboration, both at the program seam and at the package seam (then
  `finish_package_drops`; since R3371 the dialects' copy runs at both
  seams, `lower_lit_pipeline`). It erases the lifetime-only markers, but it
  keeps `var.declare` and every slot op.
- **Before `lower-lit`.** The ownership and drop analyses are upstream's
  CheckLifetimes, and they stay on slots: `moves`, `loans`, `interior`,
  `register_loans`, `scan`, `store_drops`, `drop_values`, `copy_elision`.
- **After `lower-lit`, these consumers read slots:**
  - pre-elaboration `PIPELINE`:
    - `inline_parametric.rs` (75 sites), which binds arguments into callee
      slots;
    - `sroa.rs` (22) and `mem2reg.rs` (15), which carries `imm-arguments`
      and `lower-arg-conventions`;
    - `canonicalize.rs` (8), `unused_params.rs` (5), `cse.rs` (2);
  - the elaborator: `specializer.rs` (12), `spread.rs` (11),
    `substitute.rs` (3), `unroll.rs` (1);
  - post-elaboration: the same passes, plus `stack_reuse.rs` (16);
  - the VM: `machine/place.rs`, which already resolves a place "as
    upstream's `LowerLIT`", and `machine/load.rs`'s `Var*`, `Place*`, and
    `Ref*` ops;
  - Pliron: `lower/places.rs` `place_address`, `lower/vars.rs`, and the
    `var_slots` setup in `lower/instr.rs`.
- **Already lowered:**
  - `ref.read` and `ref.write` are `pop.load` and `pop.store` through an
    address register.
  - `array.gep` takes and returns a `!kgen.pointer`.
  - `TyKind::KgenPointer` exists (`crates/mojito-types/src/types.rs:1244`).
  - Both backends already give each slot one allocation and each place a
    constant byte offset.
- **Slot facts that must survive the lowering:**
  - Parameters are slots `0..n_params`, which is the call ABI.
  - `error_slot` and the raise edges are keyed by `VarId`.
  - The VM's compile-time `freeze_bindings` reads slots by `var_names`.
  - There are no DWARF locals, so debug correlation, which counts calls,
    is unaffected.
- **Test text.** About 3,666 slot-op occurrences across the
  `tests/mir_passes` cases (re-blessed with `UPDATE_EXPECT=1`), and 38
  in `tests/snapshots/mir`. The `elaborate-drops` cases come before
  `lower-lit` and keep slots.

## The target invariant

- **The lowered ops take upstream's names:**

  | Op | Typing and effect |
  |---|---|
  | `pop.stack_allocation` | `!kgen.pointer<T>`, an optional source name; allocates |
  | `kgen.struct.gep` | a field index; pure. A flattened single-field struct returns its container. |
  | `pop.load` | reads |
  | `pop.store` | writes |
  | `pop.variant.bitcast` | the payload's address; pure |
  | `pop.variant.discr_gep` | the tag's address; pure |

  `array.gep` and `pop.offset` stay as they are. `ref.read` and `ref.write`
  merge into `pop.load` and `pop.store`.
- **Parameters are entry registers.**
  - A by-address parameter (`ref`, `mut`, or a borrowed aggregate) is a
    `!kgen.pointer` register.
  - A by-value parameter the body keeps in memory gets a
    `pop.stack_allocation` and a `pop.store` of its register. Mem-to-reg
    removes the allocation when it can.
- **A lowered function has no slots.**
  - It has no `n_vars`, `var_tys`, `ref_bindings`, or `var_names`.
  - A source name moves onto its allocation.
  - `error_slot` and the raise edges name the error allocation's register.
- **A move is a plain `pop.load`, as at the pin.** The VM no longer
  poisons moved-from bytes. Its init mask still diagnoses a read of bytes
  that were never written.
  - Any `runtime_error` fixture or parity `undefined` row this changes is
    probed against the pin.
  - The pin's native code cannot detect a use after move.
- **Placement.**
  - An allocation sits where its `var.declare` sits. Carriers and
    parameters, which have no declare, get theirs at entry.
  - A backend may hoist a constant-size allocation to entry, as Pliron's
    `entry_alloca` does today.
  - A declaration inside a loop starts a fresh lifetime each iteration.
    The VM reuses one allocation per op site per frame.
- **Place guards.**
  - `Proj::Index`'s pack bounds check and `Proj::Variant`'s tag check
    become explicit checks before the GEP only where a corpus fixture
    needs them.
  - Upstream has neither guard at the op level, so otherwise they go.

## Slices

The lowering is a pass, `lower-memory`
(`crates/mojito-analysis/src/analysis/lower_memory.rs`). It starts just
before the backends, and each later slice moves it one pipeline segment
earlier, until it is part of `lower-lit`.

The same implementations of `sroa`, `mem-2-reg`, `canonicalize`, `cse`,
and the inliner run both before and after elaboration. So each pass's
lowered form is written beside its slot form. The slot form serves only
the segments before the lowering point, and M9 deletes it. Nothing ever
raises lowered MIR back to slots.

Every slice that adds or removes an op bumps the MIR text schema.

### M1. The lowered memory ops exist (R2866, landed)

- Add the six ops: `MirInstr` variants, core rows with effects and
  typing, text, the parser, verifier typing, and unit tests.
- The VM implements them from its `machine/access.rs` pieces, and Pliron
  from `abi.rs`'s `entry_alloca`, `load_from`, `store_to`, and `gep_byte`.
- Nothing emits them yet.
- As landed:
  - The variants are `StackAllocation { dest, name }`,
    `StructGep { dest, container, index }`, `PopLoad`, `PopStore`,
    `VariantBitcast { dest, variant, index }`, and
    `VariantDiscrGep { dest, variant }`, spelled by their upstream names
    in schema 1.262.
  - An allocation's effect is the new `Effects::ALLOCATES`, MLIR's
    `MemAlloc`: two allocations never merge, and an unused one is dead.
  - `MirDeclarations::struct_gep_fields` is the one statement of the
    fields a struct GEP indexes: a declared struct's, a literal struct's
    elements, or a `SIMD`'s storage field.
  - The VM gives each allocation op storage in its frame after the slots'
    and marks it as holding no value each time the op runs; Pliron
    hoists it to the entry as `value_storage`.
  - The tag `pop.variant.discr_gep` addresses is the layout's `ui32`
    (R1408 owns the pin's narrower tag).
  - `tests/artifact_exec_test.rs` runs the ops on the VM, from a frozen
    artifact (`vm_lowered_memory_ops.mlir`).

### M2. Concrete MIR is lowered before the backends (R2867)

- `lower-memory` runs last on both concrete paths (pipelines on and off)
  and on compile-time fragments (`verified_fragment`):
  - places become `kgen.struct.gep`, `pop.variant.bitcast`, and
    `array.gep` chains;
  - `var.*`, `place.*`, and `ref.*` become loads and stores;
  - parameters become entry registers, and slots become allocations.
- It moves the VM's `machine/place.rs` resolution into MIR.
- The slot ops leave the concrete core, so concrete verification refuses
  them.
- Deleted:
  - from the VM: `machine/place.rs`, the `Var*`, `Place*`, and `Ref*` ops,
    and slot binding;
  - from Pliron: `place_address`, `lower/vars.rs`, and the `var_slots`
    aliasing.
- Acceptance: run output is unchanged across the corpus (release sweep)
  on the VM, and `scripts/smoke` is clean on both backends.
- As landed (the VM half, R2867):
  - The pass is `mojito_mir::mir::lower_memory`
    (`crates/mojito-mir/src/mir/lower_memory.rs`), not in
    `mojito-analysis`: the specializer in `mojito-native`, which lowers
    each compile-time fragment, does not depend on `mojito-analysis`.
  - Its output is `LoweredMir`, which `verify::verify_lowered` admits: no
    slot table, one entry register per parameter, and no op that names a
    slot or a place.
  - It runs only before the VM: in `Compiler::execute`, in `run_artifact`,
    and on each compile-time fragment (`lowered_fragment`). The VM takes
    only `LoweredMir` (`Backend::run_lowered`, `ConcreteProgram::new`).
  - An allocation sits at its slot's one `var.declare` when every use of
    the slot follows it in that block, else at the entry.
  - A parameter is an entry register (`MirFunction::entry_regs`, schema
    1.263). A by-address one and `out self` hold the bound storage's
    address. A by-value one holds the operand, which the entry stores
    into an allocation of its own. `mir::parameter_bindings` says how a
    call binds each parameter, for the lowering and the VM alike.
  - An error slot is an `ErrorSlot`: a slot before the lowering, and the
    register holding its allocation's address after. A closure's captured
    places become `closure.make`'s `captured` addresses.
  - A load or store whose value's type is not the slot's but has its
    layout (a view at another origin parameter, a reference pack read as
    its pointers) goes through a `pop.pointer.bitcast` of the address. A
    reference made over storage in another address space is bitcast to
    the reference's space first, since MIR's reference types do not yet
    carry the space (R2434).
  - A move is a plain load: the VM no longer marks a moved-from slot as
    holding no value. The pack bounds check and the `Variant` tag check on
    a place are gone, as upstream has neither at the op level.
  - The VM's memory ops are `Op::Load`, `Op::Store`,
    `Op::StackAllocation`, and `Op::Gep`. `machine/place.rs`, the `Var*`,
    `Place*`, and `Ref*` ops, and slot binding are deleted.
- As landed (the native half, R2875):
  - Pliron's `compile` runs `lower_memory` on the concrete program and
    lowers only `LoweredMir`, as the VM does.
  - `FnLowering::bind_entry_registers` binds each entry register as
    `parameter_bindings` binds its parameter: a by-address one (and `out
    self`) to the incoming pointer, a by-value one to the incoming value,
    an aggregate's being its pointer, which `lower-memory`'s entry store
    copies into the parameter's own allocation. A parameter with no
    physical argument binds one-byte storage, as before.
  - A `pop.store` through an error address (the function's or a `try`'s
    error allocation, or a retyped view of one, `error_addresses`) stages
    the raise as an owned `MjError`, as a `var.store` into the slot did.
    A raise edge lands its error at its error address.
  - `closure.make` stores its `captured` addresses in the environment.
  - Deleted: `place_address`, `lower/vars.rs`, `var_slots`, the
    `place.load` aliasing (`collect_aliased_load_regs`), and the slot
    form's error staging.
  - The slot ops stay in the concrete core: the post-elaboration passes
    still run on slots until M6 moves `lower-memory` before them.

### M3. Upstream's SROA and Mem2Reg over the lowered ops (R2868, landed)

- Port `SROA.cpp` and `Mem2Reg.cpp` as the lowered forms of `sroa` and
  `mem-2-reg`:
  - struct-GEP splitting, `!pop.array` splitting, and bitcast round trips;
  - structured-region promotion, with region results.
- Each pass dispatches on the form of the body it is given.
- New `tests/mir_passes` cases in lowered form. No pipeline runs these
  forms yet.
- As landed:
  - A body is lowered when it keeps no slot and binds one entry register
    per parameter (`MirFunction::is_lowered`). `sroa` and `mem-2-reg` run
    their lowered forms (`analysis/sroa/lowered.rs`,
    `analysis/mem2reg/lowered.rs`) on such a body, over one use census
    (`analysis/pointer_uses.rs`), upstream's use lists.
  - `sroa` splits a struct allocation whose users are struct GEPs, loads,
    and stores of the struct, and a `!pop.array` allocation of at most 256
    elements whose users are loads, stores, and constant in-bounds
    `pop.array.gep`s with safe users. A whole store becomes per-part
    extractions (`field.get`, `struct.extract`, or `pop.array.get`). A
    whole load becomes per-part loads, an extraction of it the part's
    load, and `struct.create` or `pop.array.create` for any other user. A
    register-passable struct of one field stays whole, as upstream has
    flattened it to the field. A bitcast round trip on any other
    allocation folds into it. Every allocation holds one value, so
    upstream's count-N split has nothing to split.
  - `mem-2-reg` promotes an allocation whose users are loads and stores
    of its type, origins aside, through the slot form's `Promoter` walk,
    keyed by the allocation's register. A load's uses read the current
    value (`replaceAllUsesWith`), not a `value.copy`. Upstream has no type
    test, and neither does the lowered form.
  - The registered `lower-memory` pass (`mir::lower_program_memory`) lets
    `mojito opt` write a case in lowered form. `opt` verifies a program
    all of whose bodies are lowered with `verify_lowered` too.
  - A raise edge's error slot now reads back from text as an address.

### M4. Stack reuse and the effect-based passes over the lowered ops (R2869, landed)

- Port `StackReuse.cpp`'s potential-value analysis, with views as aliases,
  as the lowered form of `stack-reuse`. It subsumes R2074; R2073 landed
  after it (below).
- `cse`, `canonicalize`, `sccp`, `simplify-cf`, and
  `hoist-trivial-invariants` take the lowered ops through their core
  effects.
- As landed:
  - `stack-reuse` runs its lowered form (`analysis/stack_reuse/lowered.rs`)
    on a lowered body: `runAnalysis`, `scanRegion`, and `processRegion`
    over the use census, which now records `pop.offset` as a view. A load
    of an elided allocation reads the reused one through its view chain,
    cloned before the load. An allocation nothing loads is elided with its
    stores, as upstream's is.
  - Two allocations serve each other's loads only at one pointer type, and
    a stored or loaded register counts as a potential value only when it
    has one definition, since MIR is not SSA.
  - `optimizeReadOnlyMemory` landed later (R2073): MIR's
    `pop.global_constant` holds the array constant, and `canonicalize`
    folds a materialized table to one. R2074's shape, a
    `ref self` read of a copied local, is the lowered form's view case; its
    concrete-MIR probe closes when M6 runs the form (R2871).
  - A lowered body's entry registers are defined once, at its entry
    (`definition_counts`). So `cse` merges a GEP of one, `sccp` starts
    them overdefined, and `hoist-trivial-invariants` moves an instruction
    reading one out of a loop.
  - `cse` neither merges a `pop.stack_allocation` (MLIR's `MemAlloc`) nor
    counts one as a write. `canonicalize` erases an unused allocation or
    load as trivially dead, and `simplify-cf` reads no memory op.

### M5. The inliner and argument lowering over the lowered ops (R2870, landed)

- The inliner binds a lowered callee by substituting an argument for its
  entry register. An `out` result is the caller's allocation.
- `lower-arg-conventions` loads a register-passable by-address argument
  through its entry register.
- As landed:
  - A body is lowered and no slot-form body
    (`MirFunction::is_lowered_only`) when it also binds an entry register,
    raises through an address, or holds an allocation. A body with none of
    these is both forms at once, and either form's pass reads it.
  - `inline-parametric` and `automatic-inline` splice a lowered callee
    with the lowered form (`analysis/inline_parametric/lowered.rs`), and a
    slot-form callee with the slot form. Each entry register binds as
    `mir::parameter_bindings` passes its parameter: a by-value one to the
    operand, a by-address one to the operand's address (through a
    `pointer.convert` where the types differ), and an owned operand at a
    by-address parameter to a fresh caller allocation it is stored into.
    `out self` is a caller allocation, which the call's register loads
    past the body, on the normal path only. The callee's error allocation
    becomes the call's raise-edge storage, or the caller's own.
  - A call keeps its call when its callee is slot-form or has
    compile-time parameters, or when it passes a reference at a by-value
    parameter, which `lower-arg-conventions` loads first. It also stays
    when the callee raises a type the caller's storage does not hold.
    The lowered inline cost counts ops as `getNumOperations` does: views,
    casts, and region shells are free.
  - `lower-arg-conventions` leaves a lowered body's callee half alone:
    `lower-memory` already stores each by-value entry register into its
    allocation. The caller half loads a register-passable operand or
    receiver with `pop.load` and retires nothing.
  - A raise edge's error address is an operand of its instruction
    (`instruction_regs_mut`, `instruction_operand_regs`), as upstream's
    throwing call takes the error pointer as an operand. So `canonicalize`
    no longer erases an error allocation that only raise edges name.
  - The drop verifier's slot-end check skips a lowered-only body, since
    upstream's `CheckLifetimes` runs before `LowerLIT` and a lowered move
    is a plain load. `pop.load` and `pop.store` take a `Pointer` struct
    as its address, as upstream flattens `Pointer` to its address.
  - A returned reference merged by a `pop.select` takes the call's
    origin, as one merged by an `if` or a loop does.
  - `sroa` reassembles a load of a zero-length `!pop.array` with
    `pop.array.create`.
  - Run against the corpus with `lower-memory` first in both pipelines,
    every `assets/ok` fixture's run output matched the slot pipeline's.

### M6. The post-elaboration pipeline runs on lowered MIR (R2871)

- `lower-memory` moves to the start of `POST_ELABORATION_PIPELINE` and
  `MANDATORY_PIPELINE`, which now run M3–M5's forms.
- Acceptance: run output is unchanged across the corpus. A `measure`
  ratchet change is filed as the batch runner files one.
- As landed:
  - `LOWER_MEMORY` is a `BodiesPass`, a new pass kind that reads every
    body before it rewrites any, as upstream's `LowerLIT` is a module
    pass. It runs `mir::lower_functions_memory`, which reads each
    function's parameter bindings and then lowers each body
    `MirFunction::is_lowered_only` does not answer. So the lowering
    before each backend (`mir::lower_memory`) admits what the pipelines
    lowered, and still lowers each compile-time fragment.
  - The automatic inliner's nested pipeline already holds `stack-reuse`,
    so its lowered form runs on concrete MIR: R2074's probe, an inlined
    `ref self` accessor reading a field of a memory-only local copied
    from another, keeps one allocation.
  - `dead-argument-elimination`, a symbol pass after the pipeline, reads
    a lowered body: a parameter is used when something reads its entry
    register (`mir::read_entry_registers`), as upstream's pass asks
    `use_empty`, and `retire_parameters` removes a lowered parameter's
    entry register instead of renumbering slots.
  - Two types `LowerLIT` makes one (`types::lit_lowered_type`: origins
    erased, a `!lit.ref` a `!kgen.pointer`, a `!lit.ref.pack` the struct
    of its pointers) are one type to the lowered passes. `lower-memory`
    writes no bitcast between them, `pop.load` and `pop.store` verify
    across them, and `mem-2-reg` promotes across them. Without this, an
    `llvm_intrinsic` argument read through a `VariadicPack`'s stored pack
    stayed a load, and the pin's `immarg` rule refused 42 fixtures.
  - A `pointer.convert` is an address cast in the use census, as
    `LowerLIT` makes a reference cast its operand. `sroa` folds a
    round trip through one, and `stack-reuse` reads one as a view.
  - An entry register's type survives `retire_unnamed_storage`, as the
    entry defines it. The VM sizes a by-address parameter's storage from
    that type.
  - The lowered splice binds a concrete call's spread operand
    positionally, as both backends do. So an `@always_inline` callee
    taking `*messages` inlines, and its `call_location()` names the
    caller (`assets/runtime_error/debug_assert_safe_mode_fails.mojo`).
  - The lowered splice takes a callee that is both forms at once
    (`MirFunction::is_lowered`), as `mem-2-reg` can leave one with no
    allocation. So an `@inline(.always)` `caller_site()` still inlines and
    reports its caller (`assets/ok/reflection_source_location.mojo`).
  - It keeps a call whose operand is not the parameter's type as a load
    or store sees it (`verify::accessible_as`). The elaborator types
    every register and slot of a reflected field-name list's construction
    by the instance's bindings (`mono::array_display_construction`), so
    the `VariadicList` its list-literal initializer takes is the instance
    the parameter names and the call splices (R2876).
  - A lowered body has many more registers than its slot form had, so a
    walk over an instruction's reads skips its results with one pass
    (`mir::instruction_read_regs_mut`), and `cse` and
    `hoist-trivial-invariants` drop region arguments from an
    instruction's results through a set (`cse::defined_results`). Each
    scan was quadratic in an `if`'s result count, and the 256-case
    `union_many_cases` extension fixture timed out. `hlcf`'s condition
    propagation asks whether an arm reads the condition with an
    early-exit walk rather than a read count sized by the register count.

### M7. The elaborator runs on lowered MIR (R2872)

- `lower-memory` moves after the pre-elaboration `PIPELINE`, before
  elaboration.
- These emit lowered ops: `specializer.rs`'s spills, captures, and
  lifecycle calls; `spread.rs`'s collector reads; `substitute.rs` and
  `unroll.rs`; and the per-instance `lower_drops` and
  `lower_copies_and_moves`.
- As landed:
  - `Compiler::elaborated_mir` runs `analysis::lower_program_memory`
    after the pre-elaboration pipeline, whether that pipeline runs or
    not. It lowers each program body, `__toplevel__` included, through
    `mir::lower_parametric_functions_memory`.
  - That lowering keeps a body's slots when it would write an
    `unsupported` op the slot form did not hold, so a body keeps every
    slot or none. A pack element at a run-time index of a pack whose
    elements differ, or of one still open, is the one refusal left; no
    program's body spells one before the elaborator, which closes it.
  - A field of a struct applied to a type pack kept its slots too, until
    R2879 lowered it, and one applied to a spread of an open pack or to
    an argument over the struct's own binders, until R2883 did, and a
    pack element at a parameter index (a `comptime for` variable) or of a
    pack still open (`other[0]` on `Tuple[*Ts]`), until R2884 lowered it
    to a `kgen.struct.gep` at that index attribute, typed as the element
    the place records, as upstream's `lit.ref.pack.get` takes its index.
  - So did a move the elaborator names, a symbolic type's or one naming
    its `__moveinit__`, until R2881 lowered it to the slot's `pop.load`
    and a `value.move` of the register, which the elaborator calls
    through each instance's `__moveinit__` (`lower_copies_and_moves`) or,
    naming none, reads as the register (`forward_unnamed_moves`).
  - A body with `remove-unused-params` removals, or a caller of one,
    kept its slots too, until M8 lowered them (R2873).
  - So did a place step only the elaborator closes, until R2880 lowered
    each as upstream's `LowerLIT` does: a `rebind` step is a
    `kgen.rebind` (`value.rebind`) of the pointer, which the elaborator
    judges by its pointees as it judged the step; a `field_ref` at a
    parameter index (`Proj::FieldAt`) is a `kgen.struct.gep` whose index
    is that parameter, closed per instance; and a `Variant` step at a
    parameter index is a `pop.variant.bitcast` at it, its payload the
    type the place records.
  - A package's bodies keep their slots until M9 (R2874), and each
    instance of one is lowered by the concrete pipelines, as before.
  - A parametric body's drop elaboration survives the lowering: a
    `drop.var` of a register-passable value is a `pop.load` and a `drop`,
    and of a memory-only value a `pointer.destroy` through an untracked
    reference, which the instance's `lower_pointer_consumes` and
    `expand_by_type_drops` (now with an address target, reading fields
    through `kgen.struct.gep`) lower per type. A copy the elaborator
    names (a symbolic type's, or one naming its constructor) is a
    `pop.load` and a `value.copy`, which `lower_copies_and_moves` calls,
    lending the callee the address the value was loaded from.
  - A slot declared inside a `comptime for` body is allocated in that
    body's first iteration arm, so each unrolled iteration allocates its
    own, typed by its iteration. `unroll` treats a body's entry registers
    as defined at entry, not as an iteration's registers.
  - An instance of a lowered generator may pass a parameter differently
    than the generator did: a `T` taken by address is an `Int` passed by
    value. `lower-arg-conventions` rebinds such an entry register (a
    value entry stored to a fresh allocation, or an address entry
    loaded) before it walks the calls (`mir::rebind_entry_registers`),
    as upstream's `LowerArgConventions` rebinds an instance's arguments
    in `lowerFuncOp` (R3313).
  - What the elaborator writes into an instance of a lowered body is
    lowered ops (R2890): a value it spills to pass by address (a `deinit`
    receiver, a copy's source, a collector's element or array) lies in a
    `pop.stack_allocation` of its own (`mir::spill_to_allocation`), and a
    reference it reads (`spread.rs`'s collector reads, a reference
    result) is a `pop.load`. A body still in slot form gets slots there,
    which the concrete pipelines lower. A rebind the elaborator
    discharges between types `LowerLIT` still types apart leaves a
    `pop.pointer.bitcast` of the address the access reads through
    (`discharge_rebinds`), and a load through a `Pointer` stays as the
    generator wrote it, which `verify_lowered_memory` admits.
  - A generic callable held in a stack allocation resolves as one held in
    a slot does (`callable_of`), and the elaborator erases the
    allocation once its calls fold.

### M8. The pre-elaboration pipeline's passes on lowered MIR (R2873)

- `imm-arguments`, `remove-unused-params`, `inline-parametric`'s generic
  binding, and `eliminate-dead-symbols` take lowered MIR, beside the slot
  forms they replace.
- As landed:
  - A body's removals survive `lower-memory`, the pipeline's and the
    registered pass's alike: `removed_args` names parameters, which the
    entry registers bind in order. So the program bodies M7 kept in slot
    form for removals, about 4,000 across the corpus, now lower before
    elaboration, with no run output changed.
  - `remove-unused-params` reads a lowered body: a parameter is used when
    something reads its entry register (`mir::used_parameters`,
    `mir::read_entry_registers`), but for the entry's store into an
    allocation nothing else names, the spill `lower-memory` writes for a
    by-value parameter, which is dead. Retiring a lowered parameter
    (`mir::retire_parameters`) erases that spill
    (`mir::erase_retired_spills`), so the generator a direct call names
    (`without_removed_arguments`) holds no read of a removed parameter.
    `tests/mir_passes/remove-unused-params/lowered_unused_argument.mir`
    finds the slot form's removals.
  - The views without a callee's removed operands
    (`without_removed_argument_forwards` and the elaborator's
    `with_removed_argument_forwards_erased`) erase an allocation only
    `pop.store`s write through, with those stores, as `mem-2-reg` erases
    an allocation only stored to (`erase_store_only_allocations`), so
    `g`'s unused default `Q(11)` in
    `assets/ok/default_evaluated_at_compile_time.mojo` is evaluated no
    more. A destroy of the value reads the allocation, so a default whose
    destruction runs code still runs, as the slot form keeps it.
  - The parameter-use walk (`unread_parameters`) reads a memory op
    `lower-memory` writes by its layout alone, as it reads the slot op it
    replaces: an allocation, a struct or variant GEP, a load, a store, a
    `pointer.convert`, a destroy, and a `pointer.bitcast` that is a view
    (between types `LowerLIT` makes one, or between addresses of one
    struct at other arguments). Any other `pointer.bitcast` is read
    whole, as the library's `unsafe_bitcast` keeps `VariadicList`'s
    `elt_is_mutable`. A binder whose read takes a slot is read through the
    allocation carrying its name.
  - An erased struct instance lays out a pointer field whose pointee it
    removed as a pointer to `None`, while a register keeps the template's
    pointee: `verify::accessible_as` takes either as the other in one
    address space, for a load, a store, and a `kgen.struct.gep` result.
  - The lowered splice now keeps the call of a method of a parametric
    struct, which it bound none of the struct's parameters for.
  - `imm-arguments` needs no lowered form: `lower-memory` already spills
    each by-value parameter, which is the local it writes.
    `eliminate-dead-symbols` reads no slot.
  - Run before the pipeline, `lower-memory` changes 53 fixtures, each
    because a callee stays a call. R2882 (2026-12-06) bound the lowered
    splice's compile-time parameters, the callee's own and its struct's,
    through the slot form's `instantiated`, its entry registers bound as
    the generator takes its operands. A caller of both forms (no
    parameter, slot, or allocation) leaves its generic callees to the slot
    form, whose binding reads the parameters its `remove-unused-params`
    removed. Most of the 53 remained: their
    callee is a `std` body, which the package seam keeps in slot form, and
    the lowered splice takes only lowered callees.
  - Lowering each package body as the importer finishes it fails 581
    fixtures on its own, since a slot-form program body then splices no
    `std` callee either. So the package seam's lowering and the program's
    move landed together (R2885, 2026-12-06), after a lowered package body's storage
    destroy names its destructor (R2887) and the lowered splice takes a
    resolved method call (R2888, landed: it splices every call shape the
    slot form splices). A lowered `Tuple.__getitem_param__`
    instance no longer keeps a runtime pack's pointer (R2886's finding,
    gone at the corpus by 2026-12-06).
  - Landing R2885 took these, beside the move itself:
    - The lowered splice inlines the reduced generator a call names
      (`removed_args`) without the operands it dropped, as the slot form
      does, and retypes a reference callee's returned results.
    - `name_constructors` names a `value.move`'s `__moveinit__`.
    - The lowered `sroa` follows upstream's shape rules. An allocation
      only stored to is dead, for `mem-2-reg`, and a one-field struct
      splits. A struct whose part would name a parameter
      `remove-unused-params` removed, or an elaborated application that
      keeps its template's name (whose one declaration is right only up to
      pointer element types), folds only its round trips. A runtime pack,
      or a field list spreading a still-open pack, stays whole.
    - A `Tuple` of `!kgen.string`, `!kgen.deferred`, or `!kgen.target`
      elements is `RegisterPassable`, as the pin answers.
    - The elaborator spills a memory-only value a copy constructor reads
      from a register (a promoted parameter's) to a slot, whose reference
      the call passes.
    - The VM judges a `bool` vector operand held by its packed bytes
      alone, which is all a compile-time argument's image writes.
    - The elaborator's erasure of an unread generic allocation erases the
      `uninitmem` constant only that allocation's store read.

### M9. `lower-lit` lowers memory, as upstream's `LowerLIT` does (R2874)

- `lower-memory` becomes part of `lower-lit`, so the package seam lowers
  too.
- The slot forms of `sroa`, `mem-2-reg`, `stack-reuse`, and the inliner's
  binding are deleted.
- `tests/mir_passes`:
  - the harness runs `lower-lit` on a case written in slot form;
  - expectations are re-blessed with `UPDATE_EXPECT=1` and reviewed.
- Updates `docs/architecture.md`, `docs/symbol-map.md`, and this plan's
  status.
- As landed (R2874, 2026-12-06):
  - `lower-lit` (`analysis::lower_lit`) runs its op phase, then its type
    phase through `lower_parametric_functions_memory`;
    `Compiler::elaborated_mir` runs it through `lower_lit_program`, the
    package seam through `lower_lit_function` (both replaced by the
    dialects' `lower_lit_pipeline` in R3371). No corpus body keeps a
    slot past it.
  - The slot forms of `sroa`, `mem-2-reg`, `stack-reuse`, and the
    inliner are gone. Each pass's lowered form moved into its own file,
    and the inliner's splice is `inline_parametric/splice.rs`.
  - `imm-arguments` is gone: `lower-lit`'s entry spill is the callee
    half of `LowerArgConventions`, and `lower-arg-conventions` keeps the
    caller half.
  - `MirFunction::fresh_splices` and the slot form's cost walk went with
    the slot-form inliner. `inline_cost` prices the lowered body.
  - The splice erases what only computed a spliced call's compile-time
    arguments (`mir::erase_removed_operands`). A `copy=` source read in a
    lowered body (`RegisterTable::lowered`), and the elaborator's
    `copy_builtin_receivers`, read through a `pop.load`; MIR lowering
    keeps the `ref.read` copy elision reads.
  - Remainder: R2889 (a self-recursive forward in a lowered body, landed) and
    R2890 (the elaborator's own spills).

A slice that turns out larger than one session (M2 and M9 are the
likeliest) ends by filing its remainder as chained entries, as the
roadmap's Entry Style requires.

## Out of scope

- **The ownership analyses.** They run before `lower-lit` and stay on
  slots, as upstream's CheckLifetimes stays on LIT.
- **`pop.memcpy`.** It is added only if the lowering of `value.copy` needs
  it.
- **`optimizeReadOnlyMemory`.** That was R2073, landed after M4's port.

## What would stop a slice

- **A shape the corpus and the library do not spell.** The lowering
  refuses it, and nothing is filed (the scope rule).
- **Instance growth.** A ported pass may shrink or grow bodies
  differently. The slice files the `measure` change as the batch runner
  does. It does not keep the old pass.
- **A port that differs from upstream on a shape.** The difference is
  filed on `divergences` with its probe, and the slice does not copy the
  slot pass's behavior.
