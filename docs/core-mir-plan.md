# One Meaning Per Op, And A Core The Backends Implement: Staged Plan

**Status:** plan recorded 2026-11-29 at `403f3f4a9`. G1 (R2724) landed
2026-12-03: `mir/core.rs` holds the core and pending tables, and concrete
verification refuses an op in neither. Its census found two more non-core
ops in concrete MIR, then pending: `lit.ref.pack.create` (G8, R2832,
landed 2026-12-03: `lower-lit` makes it a `struct.create`) and
`consume.var` (R2830, landed 2026-12-03: `lower-lit` erases it). G2 through G7 (R2725–R2730) have landed, and G8
(R2731) in part, and G9 (R2732), G10 (R2733), and G11 (R2734). The
remaining tasks are on
[`docs/roadmap.md`](roadmap.md)'s `pmir` track, one entry per slice below
(R2725–R2738), chained by their Depends bullets.
This document is their design record. Update it as slices land.

**Scope rule (as in [`docs/call-application-plan.md`](call-application-plan.md)).**
A slice covers the shapes the corpus and the bundled library spell. If a
slice's new rule reaches a shape that no fixture or library body needs,
the checker rejects that shape explicitly, and `docs/non-goals.md` lists
it with a spelling that runs. The slice does not file it as a prerequisite,
and never adds a Depends bullet for such a shape. Each slice enforces its
rule sites-first. It puts the check in place, runs `scripts/smoke --suites`
once to list every site, and fixes or rejects them in the same task.

**Goal.** Each MIR op that reaches a backend means one thing, whatever
types its operands have. The concrete program holds only the *core* ops,
a closed list. For each core op, one table in `mojito-mir` states its
effects and its typing rule, and one function computes its value. The
verifier, the folding passes, and the VM read those, and Pliron lowers
each core op once. That is upstream's arrangement after `LowerLIT`:
the elaborator, its interpreter, and LLVM lowering see only KGEN, POP, and
HLCF ops, and an op's folder is its compile-time semantics.

## What Mojo does

- **One lowering takes the front end's ops away before elaboration.**
  `buildGenerateLibraryPipeline` runs `buildLowerLITPipeline` first:
  `LowerSemanticCF`, `CheckLifetimes`, then `LowerLIT`
  (`Mojo/lib/Compiler/Pipeline/Pipeline.cpp`). `buildElaborateModulePipeline`
  and `buildPostElaborationPipeline` come after that, so neither the
  elaborator nor any later pass meets a `lit` op.
- **`LowerLIT` maps each `lit` op to a KGEN or POP op.**
  - `LITLowerer::lowerLITOps` (`Mojo/lib/LowerLIT/LowerLIT.cpp:204`) erases
    `lit.ownership.*`. It turns `lit.call` into `kgen.call` (or
    `kgen.call_param`), `lit.call_indirect` into `kgen.call_indirect`, and
    `lit.load.consume` into a `lit.ref.load`.
  - `lowerLITTypes` (`LowerLIT.cpp:2426`) then rewrites the memory ops:
    - `lit.var.decl` becomes `pop.stack_allocation`;
    - `lit.ref.load` and `lit.ref.store` become `pop.load` and `pop.store`
      (`:2203`, `:2216`);
    - `lit.ref.struct.ger` becomes `kgen.struct.gep`;
    - `lit.ref.pack.create` and `lit.ref.pack.extract` become
      `kgen.struct.create` and `kgen.struct.extract`;
    - `lit.memcpy` becomes `pop.memcpy`.
- **Nothing else stands between a library body and the core.** A method
  call is a `kgen.call` whose first operand is the receiver. A subscript is
  the `__getitem__` call sema bound. `a + b` on `Int` is
  `SIMD.__add__`'s `pop.add`. `p + n` on a pointer is `pop.offset`.
  `Pointer.alloc` is a library body over `external_call`, which is
  `pop.external_call`. A `for` loop calls the iterable's `__iter__`.
  `Variant` is a library struct over `kgen.variant.*`, whose `__del__`
  names each alternative's destructor under a tag test.
- **The core is small and closed.** `KGENOps.td` declares 34 ops,
  `HLCFOps.td` 20, and `POPOps.td` 68 (`Mojo/include/Mojo/…`).
  `Mojo/lib/KGENToLLVM` (`LowerKGENToLLVM.cpp`, `LowerPOPToLLVM.cpp`,
  `LowerControlFlow.cpp`) lowers only those. Of the 60 ops in
  `LITOps.td`, none reaches it.
- **An op's folder is its compile-time semantics.** The interpreter's
  interface says operations "plug into the IR interpreter by defining an
  operation folder"
  (`Mojo/include/Mojo/Interpreter/InterpreterInterface.td`). So
  `POPOpsFolders.cpp` and `KGENOpsFolders.cpp` serve canonicalization,
  `SCCP`, and the elaborator's interpreter alike. Only ops that need
  memory or symbols implement `InterpreterDelegateOpInterface`.

## What Mojito does

The facts below are as of `403f3f4a9`. The concrete-MIR counts come from a
census of every instruction the elaborator and the post-elaboration
pipeline leave in 485 `assets/ok` fixtures (every fourth one; one failed
to compile), kept in `target/probes/plans/G/census.tsv`.

- **`MirInstr` has 87 variants and `MirTerm` has 14** (`mir/ir.rs:1887`,
  `:3663`). Both backends match all 87. The VM dispatches in
  `vm/exec.rs::exec_instr` (`:194`), and Pliron in
  `lower/instr.rs::lower_instr` (`:131`).
- **Concrete verification already rejects ten variants**
  (`verify/concrete.rs:332`): `value.rebind`, `comptime.assert`, the five
  lifetime markers `lower-lit` erases, named drops, and the two type
  constructions. Compile-time control flow is rejected too (`:289`). What
  it admits is everything else, with no list of its own.
- **`lower-lit` erases five markers and nothing more**
  (`analysis/lower_lit.rs`). It runs after drop elaboration and before the
  elaborator, where upstream's `LowerLIT` runs, but it maps no op to
  another.
- **Ops whose meaning depends on their operands or on a name.** Each
  count is (occurrences, fixtures) in the census.
  - **`call` to a name that is no function** (`call`, 20,414 in 483). The
    VM's `BUILTIN_CALLEES` (`vm/builtins.rs`) and Pliron's `lower_call`
    (`lower/calls.rs:14`) each implement twelve names by hand. Those that
    reach concrete MIR:
    - `external_call` (1,951 in 483);
    - `Pointer.alloc` (3,786 in 483) and `Pointer.alloc_aligned`
      (655 in 183);
    - `_mojito_abort` (1,511 in 483);
    - `_mojito_float_text` (95 in 76);
    - `max` (3 in 2).
  - **`call.method` with no resolved callee** (31,371 method calls in
    483). The VM's `INTRINSIC_METHODS` and the pointer-rule arms of
    `vm/invoke.rs::method_call` (`:148`) and Pliron's
    `lower_method_call` (`lower/methods.rs:49`) answer:
    - `unsafe_free` (7,520 in 483) and `free` (5 in 3);
    - `__len__` on pack storage (10 in 5);
    - `copy`, `__int__`, and the rounding dunders, which the sample did
      not reach.
  - **`call.method` itself.** Upstream has no method-call op. The VM
    boxes receivers, binds `self`, and applies result adapters itself
    (`invoke.rs`, `adapters.rs`). Pliron re-derives the receiver
    convention from the callee's signature (`methods.rs`).
  - **`binary` over a pointer** (5,430 in 160 of a 161-fixture sample).
    `pop.offset` lowers to `binary add` over pointer operands
    (`mir/lower_expr/mlir_op.rs:147`). The VM's `apply_binop`
    (`vm/values.rs:15`) and `runtime::apply_infix` (`runtime.rs:703`) also
    keep:
    - pointer subtraction and equality;
    - membership `in` over pack storage and `String`;
    - string concatenation;
    - mixed numeric promotion.
  - **`index.get`** (4,669 in 483). It is a `__getitem__` call (258 in
    166), or one of three intrinsics (4,411). In a 161-fixture sample,
    1,260 of the intrinsic reads were `TupleStorage` reads of a
    `!lit.ref.pack`, which is upstream's `kgen.struct.extract`.
    `index.multi` (12 in 4) and `index.multi_set` are `__getitem__` and
    `__setitem__` calls.
  - **`tuple.make`** (515 in 114) builds a `!kgen.struct` literal, which
    `struct.create` already builds for a named struct.
  - **`iter.init`, `iter.has_next`, and `iter.next`** (566 in 454 each)
    iterate compiler-private storage. Their checked source is the
    `builtin` protocol (`checker/iteration.rs:369`): an owned loop over a
    `VariadicList` (R32), a `VariadicPack`, and the abstract
    `List`/`Set`/`Dict`/range seams. The library declares `__iter__` for
    `VariadicList` and `ParameterList` (`builtin/variadics.mojo:587`,
    `:350`). Pliron spends 404 lines on them (`lower/iter.rs`).
  - **`pointer.take` and `pointer.destroy`** (470 in 187, and 2,100 in
    457). `uninit.make` (1 in 1), `uninit.take`, and `uninit.destroy`
    back `MaybeUninit`. Upstream's are library bodies over
    `__get_address_as_owned_value` (a `lit.load.consume`, then a
    `pop.load`) and a destructor call.
  - **`scalar.cast`** (4,189 in 471). It casts a lane, compares a value
    against zero into a `Bool`, or reads a pointer's address, depending
    on its operand. Upstream's are the inlined `SIMD.__init__`
    (`pop.cast`), `Bool.__init__` (`pop.cmp`), and `pop.pointer_to_index`.
  - **`variant.take` and `variant.replace` carry `checked`**, so each is a
    trapping op and an unchecked one. `variant.set` both destroys the old
    payload by tag, through its `destructors` list, and writes the new
    one. (G12 removed all three meanings.)
  - **`drop.*` with no destructor runs code chosen by the operand's type.**
    Every drop in concrete MIR is unnamed, because named ones are already
    calls (`mir/drop_calls.rs::lower_drops`). Of 20,794 `drop.var`s in the
    161-fixture sample, 20,789 run no code (`drop_runs_no_code`). The other
    5 drop a `Variant` storage by tag. All 9,516 `drop.reg`s drop a
    `!kgen.string`, which the predicate does not know is trivial. Pliron's
    `emit_drop` (`lower/drops.rs`, `lower/release.rs`: 834 lines) and the
    VM's drop-by-type each walk the type.
  - **`var.use copy` and `value.copy` with no constructor** (40,368 in 483,
    and 3,906 in 317). They copy "by type". The sample holds no such copy
    of a struct that records a `__copyinit__`. Nothing checks it.
- **Each pure op's value is computed by two hand-written functions.** One
  is the folder that `sccp` and `canonicalize` call
  (`MirInstr::folded_constant`, `mir/ir.rs:3368`, over
  `param_expr::fold::fold_infix`). The other is the VM's
  (`runtime::apply_infix`, `simd_binop`, `numeric_op`). `Pop`'s lanes are
  already one function each (`mlir::pop_int_lane`, `pop_float_lane`,
  `pop_bool_lane`), shared by the VM and Pliron's lane tables.
- **An op's effects are three private predicates**:
  `cse::free_of_effects` (`analysis/cse.rs:105`),
  `hoist_trivial_invariants::may_trap` (`:297`), and
  `copy_calls::writes_nothing` (`mir/copy_calls.rs:347`). R2072 is the one
  they disagree about today.
- **The scalar kinds are already library structs.** `Ty::int()` is
  `SIMD[DType.int, 1]` (`types.rs:1335`). `Ty::bool()` is
  `TyKind::Struct` of the `Bool` lang item (`:1315`). `ScalarKind`
  (`:919`) is a view over those applications, not a `TyKind` variant.
  `a + b` on `Int` inlines `SIMD.__add__`, whose body is
  `__mlir_op.pop.add` (`stdlib/std/simd.mojo:1023`). Below the type, what
  is left is `scalar.cast` (slice G11) and the VM's dynamically typed
  `Value::Int`/`Float64`/`Bool` (F).

## The target invariant

The concrete program holds only core ops. For each core op, the core
table gives its mnemonic, the upstream op it is, its effects, and its
operand and result typing. Each core op means one thing for every
operand type the table admits:

- `call` names a program function, and `call.indirect` calls a function
  value. An external symbol is `pop.external_call`. No call names a
  builtin, and no method call is left.
- `binary`, `unary`, `pop`, and the `simd.*` ops take lanes of one
  storage type and compute what one shared function computes.
- Struct literals are built by `struct.create` and read by
  `field.get` or `struct.extract`.
- A drop with no destructor runs no code, and a copy with no
  constructor is a bitwise copy. The verifier checks both against the
  type.
- The memory ops are as today: slots (`var.*`), places (`place.*`),
  references (`ref.*`), `pointer.convert`/`bitcast`, `atomic`, and the
  `array.*` ops.

`ConcreteMir::verified` is the only way to build a concrete program, and
it refuses every non-core op. So once a slice removes an op from the
core, no backend can receive it.

## Slices

Each slice moves Mojito toward upstream's core and lands on its own. They
are listed in dependency order. Every slice that adds or removes an op
bumps the MIR text schema.

### G1. The core table (R2724, landed)

- Add `mir/core.rs`, with one row per op concrete MIR may hold: the
  mnemonic, the upstream op, its effects (`pure`, `reads`, `writes`,
  `may_trap`, `calls`), and its operand typing.
- Ops that are not core yet but still reach concrete MIR go in a
  **pending** list. Each pending row names the slice that removes it.
  Concrete verification rejects any op that is neither core nor pending.
  It also rejects a pending meaning once its slice has landed, such as
  `binary` over a pointer.
- `cse::free_of_effects`, `hoist_trivial_invariants::may_trap`, and
  `copy_calls::writes_nothing` read the table's effects. This puts
  `struct.create` among the pure ops, which closes R2072.
- `docs/architecture.md` gets a short "Core MIR" section that points
  here.

### G2. `binary` and `unary` are lane ops (R2725, landed)

- `pop.offset` lowers to `Pop { op: PopOp::Offset }`, beside
  `PointerToIndex`, rather than to `binary add`
  (`lower_expr/mlir_op.rs:147`).
- The core typing of `binary` and `unary` is two operands of one scalar
  or SIMD storage type, or `Bool`. A `binary` over a pointer, a string, or
  pack storage fails concrete verification.
- The VM's pointer arms in `apply_binop` go. So do the membership, string,
  and mixed-promotion paths of `apply_infix` that no core `binary`
  reaches. Pliron's pointer arm in `lower/binops.rs` becomes the
  `pop.offset` arm.

### G3. `external_call` is an op (R2726, landed)

- `ExternalCall { dest, symbol, args }` is upstream's
  `pop.external_call`. The checker's FFI rule (`checker/ffi_calls.rs`)
  records the call as `MlirOpKind::ExternalCall`, and MIR lowering emits
  the op, its operands lowered as the call's arguments.
- The VM's `exec.rs` arm and its libc table (`vm/libc.rs`) are keyed by
  the op's symbol, and so is Pliron's `lower_external_call`
  (`lower/externs.rs`). Neither reads the callee's name off a `call`.
- `BUILTIN_CALLEES` lost `external_call`, and the core table has its row.
  Concrete verification checks its operand and result types against the
  callee's C prototype.

### G4. `Pointer`'s allocation members are library bodies (R2727, landed)

- `unsafe_dangling` and `unsafe_free` are declared as upstream declares
  them. `Pointer` has no `alloc` or `alloc_aligned`, as at the pin:
  `std.memory.memory` declares upstream's `_malloc` and `_free`, bodies
  over `external_call` to the runtime's `mjrt_alloc` and `mjrt_free`
  (`native-core/src/rt_abi.rs`), which `unsafe_alloc`, `alloc`, and
  `dealloc` call. The symbols and signatures are unchanged, so no ABI
  bump is needed.
- The elaborator lays out a generic struct instance from its
  declaration (`InstanceLayouts`, `native/mono.rs`), so `size_of[T]()`
  in `unsafe_alloc` folds at every element type (R1732).
- `free` is withdrawn, as the pin has none (R2444). `unsafe_free` takes
  upstream's signature (R2495).
- Deletes those names from `POINTER_RULE_MEMBERS`
  (`checker/method_calls/builtin_types.rs:14`) and the static rules
  (`statics.rs`, 7), from `BUILTIN_CALLEES` and `INTRINSIC_METHODS`,
  and from Pliron's `intercepted_call`, `lower_alloc_core`, and
  `lower_pointer_method` arms.
- The VM implements `mjrt_alloc` and `mjrt_free` in its external table
  over its arena.

### G5. Every `call` names a function (R2728, landed)

- `abort(message)` (`stdlib/std/os/os.mojo`) is a body over
  `external_call["mjrt_abort"]`, and the library's trap sites call it
  through `from std.os import abort`.
- `_write_float` (`builtin/_format_float.mojo`) calls the runtime's
  `mjrt_fmt_f64` through `external_call`; the callee table
  (`mojito_dialect::ffi`) gained the C `double` kind for it.
- The checker has no builtin `len`, `abs`, `min`, `max`, `input`, or
  `range`: a call binds the library function the prelude or an import
  names, and with no library linked the name is undefined, as at the pin.
  `input` is the library body upstream's `std/io/io.mojo` declares, over
  libc `read` rather than `_fdopen`, so native `input` raises `EOF` too.
- `BUILTIN_CALLEES`, the VM's `dispatch.rs` arms, and Pliron's builtin
  lowerings and `lower_call` name match are deleted. Concrete verification
  rejects a `call` whose callee is no program function
  (`verify/concrete.rs`), as upstream's `kgen.call` names a `kgen.func`.

### G6. Every method call names its method (R2729, landed)

- The elaborator resolves the method calls that remain unresolved:
  - `__len__` on a specialized pack's storage becomes the constant
    count;
  - `__floor__`, `__ceil__`, and `__trunc__` on a scalar become calls of
    `SIMD`'s declared members;
  - a pointer's `copy` and `__int__` become calls of `Pointer`'s
    declared members.
- `INTRINSIC_METHODS` is deleted. So are its arms in
  `vm/invoke.rs` (5), `frames.rs`, `exec.rs`, and Pliron's
  `lower/methods.rs` (2) and `builtins.rs`.

### G7. Concrete MIR holds no method call (R2730, landed)

- MIR's `call` has upstream's operand convention: a `call` of a function
  that declares a receiver, other than an initializer's `out self`, passes
  that receiver as operand 0 (`mir::passes_receiver`), and operand *i*
  binds the callee's body slot *i*. The callee's declaration gives each
  operand its convention; the call records none.
- When the elaborator names a method instance, it emits that `call`
  (`Specializer::method_call_as_call`). A by-address receiver stays the
  `ref.make` it is. A `result_adapter` over a witness returning a
  reference becomes the `call` of the reference, then its `ref.read` and a
  `value.copy`, past the call's error region.
- Drop lowering (`mir::lower_drops`) writes a destructor call as a
  receiver `call`, as upstream's destructor insertion leaves a plain call
  of `__del__`, and `canonicalize` devirtualizes a closure's method call
  into one, in both pipelines.
- `call.method` left the pending table, so concrete verification rejects
  one. The VM's method-call arm and continuation twin
  (`prepare_method_call`), its result adapters, its struct-operator
  dispatch, and Pliron's `MethodCall` lowering and `copy_reference_result`
  are gone; a receiver `call` enters by `receiver_call_arguments` and
  `lower_receiver_call`. The VM's `method_call` and `runtime_method_name`
  stayed for checked subscripts until G8.
- Before elaboration, `call.method` stays, because the elaborator needs
  its trait-requirement form to name the witness.
- `Specializer::builtin_dispatch_by_address` still leaves a method call
  unresolved for a builtin receiver; concrete verification rejects any it
  leaves, and none reaches concrete MIR today. It is a deletion candidate.
- `dead-argument-elimination` kept its receiver exclusion while
  subscripts passed their receiver outside the operand list, until G8.

### G8. Subscripts and tuple storage are calls and struct ops (R2731)

**Landed in part, 2026-12-03.** The subscript half landed: the elaborator
names every `index.get` with a call, `index.multi`, and `index.multi_set`
as the receiver `call` of its accessor's instance
(`Specializer::subscript_read_as_call`, `mir::subscript_read_call`,
`mir::subscript_store_call`), a reference result read as a value
becoming the call's `ref.read` and `value.copy`. `index.multi` and
`index.multi_set` left the pending table, and `index.get` stays pending
only as a storage read naming no accessor (`Meaning::Storage`). The VM's
`method_call`, `MethodInvocation`, `runtime_method_name`, and
`keyed_struct_member`, and Pliron's `lower_subscript_call`, are gone, and
`dead-argument-elimination` removes an unused receiver. R2731's census
(every 12th `assets/ok` fixture) found 1,156 `lit.ref.pack.create`, 1,046
`TupleStorage` reads, all of a `!lit.ref.pack`, 365 `tuple.make`, all
`Tuple`-typed owned collectors, and no `VariadicStorage` read. The pack
and its reads are R2832; `tuple.make` goes with the owned collector
(R2197). The design below is the original slice.

R2832 landed the pack half on 2026-12-03. MIR gained `struct.extract`
(`MirInstr::StructExtract`), upstream's `kgen.struct.extract`, a literal
struct's element at a constant `index` attribute that the elaborator
closes as it closes `array.get`'s. MIR lowering emits it for both
`kgen.struct.extract` and `lit.ref.pack.extract`, since the checker
records the two as one op, and `mono/spread.rs` emits it for a spread
pack's elements. `struct.create` builds a literal struct too: a `Tuple`
from its elements, a `!lit.ref.pack` from its element references. That
is how `lower-lit` lowers `lit.ref.pack.create`. `canonicalize` folds an
extract of a create. The pending `index.get` and `lit.ref.pack.create`
rows are gone, along with the VM's storage `index_value` arm and Pliron's
`lower/subscripts.rs`. Concrete verification now refuses any storage
`index.get` that remains.

- In concrete MIR:
  - `index.get` with a call, `index.multi`, and `index.multi_set` become
    the `call`s they record;
  - a `TupleStorage` read becomes `struct.extract` with a constant index;
  - a `VariadicStorage` read becomes a call of `VariadicList.__getitem__`;
  - `tuple.make` becomes `struct.create`;
  - `lit.ref.pack.create` becomes the `struct.create` of its elements'
    `!kgen.pointer`s, as `LowerLIT` lowers it.
- A `ComptimeList` read never reaches concrete MIR. Verification already
  rejects the value, so the op needs no rule.
- Deletes `index.get`, `index.multi`, `index.multi_set`, `tuple.make`,
  and `lit.ref.pack.create` from the pending list. Pliron's `lower/subscripts.rs` and the VM's three arms go.

### G9. `for` over compiler-private storage calls the library iterator (R2732, landed)

Landed 2026-12-03 as planned. A transfer of a type declaring no
`__iter__(var self)` iterates through its borrowed `__iter__`, as the
pin's does. The owned heterogeneous collector, the only `VariadicPack`
the checker still types as `TyKind::VariadicPack`, declares no
`__iter__`, so a loop over one is rejected, as upstream's is. The bundled
`List`, `Set`, and `Array` literal initializers take upstream's bodies
(`consume_elements`, a borrowed copy, and `_annihilate`).


- The checker's `builtin` iteration protocol
  (`checker/iteration.rs:369`, six producers) gives way to the declared
  `__iter__` and `__next__` of `VariadicList` and `ParameterList`. A
  homogeneous `*xs` still typed as the compiler's `VariadicPack` iterates
  as the `VariadicList` it binds. Owned iteration of a `VariadicList` then
  copies, as the pin's does (R32).
- The abstract-struct seams for `List`, `Set`, `Dict`, and range keep no
  intrinsic protocol. A checker without the linked library rejects them.
- Deletes `MirInstr::GetIter`, `HasNext`, and `Next` everywhere. They
  exist only for this protocol. Also deletes Pliron's `lower/iter.rs`
  (404 lines), the VM's `variadic_list_span`, and the three verifier and
  ownership arms.

### G10. Pointee ops are a load and a destructor call (R2733, landed)

- `lower-lit` rewrites `pointer.take` as upstream's `LowerLIT` rewrites
  `lit.load.consume`: a `pointer.convert` to a `!lit.ref`, then a
  `ref.read`.
- It rewrites `pointer.destroy` as that read plus the `call` of the
  `destructor` it names. Where it names none, the slice drops the
  instruction.
- Ownership and drop elaboration still read the two ops, and they run
  before `lower-lit`.
- The `uninit.*` ops leave with R2623. R2622 ported `MaybeUninit` to
  upstream's `!pop.array<1, T>` body, so nothing the bundled library
  spells reaches them. G15 waits for their removal.

### G11. Scalar conversions are pop ops (R2734, landed)

Landed 2026-12-03, narrower than planned. Only the truth test had a
producer left: every `scalar.cast` in a 50-fixture sample was a `Bool`
target, of an `Int`, a sized `Scalar`, or a symbolic `Scalar[dtype]`.
The lane casts and the pointer's address had none. So `lower-lit` writes
the test as the `@always_inline("builtin")` `SIMD.__bool__` body
upstream inlines (`mir::lower_scalar_truth`): `pop.cmp ne` of the
`_mlir_value` against `Self(0)`'s, then the `Bool`'s `struct.create`.
A literal's test is its folded `const`, and a `Bool`'s is the value
itself. A symbolic `Scalar[dtype]` is lowered by the elaborator on each
instance. `canonicalize` folds the `Bool` creation of a host comparison,
as it folded the cast. The planned arms below are as written.

- `lower-lit` rewrites each `scalar.cast` by its operand type:
  - a numeric lane becomes `simd.cast` (`pop.cast`);
  - a test for `Bool` becomes `binary ne` against zero (`pop.cmp`);
  - a pointer to `Int` becomes `Pop { PointerToIndex }`;
  - a literal stays `literal.materialize`, which is one op upstream.
- Deletes `scalar.cast` from the core. Its arms go from the VM's
  `exec.rs` (10 sites), Pliron's `variants.rs` (6), and the folders.
- Redesign C's conversion entry (R2709) decides whether the checker
  still emits the adjustment. This slice changes only what MIR holds
  below `lower-lit`.

### G12. Variant storage ops have one meaning (R2735, landed)

- The check moved into the library, where upstream's is:
  `Variant.unwrap` and `Variant.replace` test `isa` and `abort` with
  upstream's messages ("taking the wrong type!", "taking out the wrong
  type!") before the unchecked take. `variant.take` lost `checked`.
- `variant.set` and `variant.replace` are gone rather than rewritten.
  `Variant.set` is upstream's `self = Self(value^)`, `set(init_with=)`
  is `self = Self(init_with=...)`, and `unsafe_replace` is upstream's
  `self^.unsafe_unwrap[Tout]()` then `self = Self(value^)`. The replaced
  payload dies through the storage's drop, which is G13's.
- The `__VariantStorage` surface is `isa`, `unsafe_get`, the projection,
  and the unchecked `unwrap` of upstream's `_VariantStorage`.

### G13. A drop or copy by type runs no code (R2736, landed)

- After `name_lifecycle_calls`, the elaborator writes every drop still
  naming no destructor as the named drops of its parts
  (`mir/by_type_drops.rs::expand_by_type_drops`): a struct's fields,
  tuple or pack storage's elements, and `Variant` storage's active
  payload under a `variant.is` test per alternative, as upstream's
  `_DefaultVariantStorage.__deinit__` is. An instance whose
  `IsTriviallyDeinitable` row holds calls nothing, and a drop no part of
  which runs code is erased. `lower_drops` then writes the calls.
- `drop_runs_no_code` calls a `!kgen.string`, a `!kgen.generator`, a
  capture-free function value, `MaybeUninit`'s storage, and `Variant`
  storage of trivial alternatives trivial.
- `drop.var`, `drop.reg`, and `drop.place` left the core: concrete
  verification refuses one, and the VM's and Pliron's `drop.*` arms
  report a verifier bypass. Pliron's recursive by-type drop and its
  `release.rs` walker went; what remains destroys a released `Error` and
  an `uninit.destroy` payload (R2623).
- The core typing of a constructor-less `var.use copy` or `value.copy`
  requires a bit copy (`MirDeclarations::copy_runs_no_code`, upstream's
  `IsTriviallyCopyable`, extended to the compiler-private kinds). The
  identity alone (`copy_is_identity`) would refuse every trivially
  copyable memory-only struct, which upstream copies bit for bit. The
  one failing site outside `Variant` storage, a discarded reference
  result, now discards the reference, as upstream does.
- A copy of `Variant` storage whose alternatives' copies run code is the
  elaborator's tag switch (`mir::expand_by_type_copies`, R2835): each
  arm is a `variant.copy`, which copy-constructs the alternative's
  payload in place in fresh storage by the `__copyinit__` it names,
  upstream's `unsafe_write(copy=)` through `pop.variant.bitcast`. Neither
  backend copies a value by its type.

### G14. Each pure op's value is one function (R2737)

- The folder (`MirInstr::folded_constant`) and the VM's `binary`,
  `unary`, and `simd.*` arms call one evaluator per op, in
  `mojito_dialect::mlir` beside the `pop_*_lane` functions, as upstream's
  folder is its interpreter's semantics.
- `fold_infix` keeps only what parameter expressions need. The VM's
  `numeric_op` and `simd_binop` go.
- The core table names each op's evaluator, and a unit test runs every
  pure core op's evaluator against the VM arm on a lane grid.
- Landed for `binary`, `unary`, `simd.cast`, and `simd.make`
  (`mlir::{binary_lane, unary_lane, cast_lane, splat_lane}`,
  `mir::core::Evaluator`, `vm::evaluator_tests`). `fold_infix` serves the folder only for an
  operator over two numeric literals, the literal parameter expression,
  and computes a machine operand's dunder by the same evaluators. The
  VM's `numeric_op` is gone; `simd_binop` only splats.
- `simd.make`'s element is a lane scalar of the vector's dtype, which MIR
  verification requires as `pop.simd.splat`'s verifier does (R2836).

### G15. The core is closed (R2738)

- The pending list is empty and deleted. Concrete verification admits the
  core table's ops and nothing else.
- Each backend's dispatch keeps one arm for the non-core ops, which
  `ConcreteMir::verified` now makes unreachable. The arm reports a
  verifier bypass.
- `docs/architecture.md`'s "Core MIR" section lists the core ops and what
  F builds on.
- Landed: `PENDING_OPS`, `PendingOp`, `Meaning`, and `Standing` are gone,
  `mir::core::instruction_row` is an op's row, and the VM's `exec_instr`
  and Pliron's `lower_instr_body` name every op with no row in one arm
  reporting `mir::core::verifier_bypass`.

## What G leaves in place for F

F makes the VM interpret concrete MIR over byte-addressed memory. G does
not start it, and leaves it this ground:

- **Memory is still slots, places, and references.** `var.declare`,
  `var.store`, `var.use`, `place.*`, `ref.make`, `ref.read`, `ref.write`,
  and `MirPlace` projections stay core. These are what upstream lowers to
  `pop.stack_allocation`, `kgen.struct.gep`, and `pop.load`/`pop.store`.
  F's engine runs them with those byte semantics
  ([`docs/vm-memory-plan.md`](vm-memory-plan.md)). The MIR lowering
  itself rewrites the pre-elaboration passes, so
  [`docs/memory-lowering-plan.md`](memory-lowering-plan.md) stages it
  after F.
- **The VM's `Value` stays dynamically typed.** G only removes the
  meanings that depended on the dynamic type: pointer arithmetic, string
  `+`, membership, and drop and copy by type. F can then give each core
  op one byte-level implementation.
- **`field.get` stays by name.** Making it upstream's index-based
  `kgen.struct.extract` needs a layout, which F's memory model brings.

## Out of scope

- **A Pliron-dialect core.** The Stage A1 shadow core was rejected on
  overhead (`docs/non-goals.md`, "The Stage A1 canonical-text bridge"). G's
  core is a set of Rust `MirInstr` ops, enforced by verification.
- **Method calls before elaboration.** `call.method` stays in parametric
  MIR (G7).
- **What the checker emits.** Redesign C's entries (R2709–R2723) turn
  the checker's adjustments into checked nodes, and they keep `emit-mir`
  unchanged. G changes the MIR below lowering. Two of its slices, G11
  and G12, run after the matching C entries (R2709 and R2716) only by
  preference. Neither depends on the other.
- **Who evaluates a compile-time call** (Redesign D). G14 shares the
  evaluator of an op. It does not move an evaluation from the checker
  to the interpreter.
- **The VM's value model** (F).

## What would stop a slice

- **A site the new rule reaches that the corpus and library do not
  spell.** The checker rejects it (the scope rule). It is not filed.
- **Instance growth.** G7 and G8 turn ops into calls the inliner sees.
  If the `measure` ratchet moves, the slice files the growth as the batch
  runner already does, and does not keep the old op.
- **A runtime ABI change.** G4 and G5 call runtime symbols that already
  exist. If a slice finds it needs a new symbol or signature, that
  change joins the roadmap's shared `MJRT_ABI_VERSION` checkbox rather
  than bumping the ABI on its own.
