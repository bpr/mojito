# Implicit Operations Become Nodes: Staged Plan

**Status:** plan recorded 2026-11-29 at `403f3f4a9`, after Redesign C's
first half (R764–R769, R2567–R2579) and Redesign B (B1–B3) landed. C2a
(R2709), C2b (R2710), C2c (R2711), C2d (R2712), C2e (R2713), C2f
(R2714), C2g (R2715), C2h (R2716), C2i (R2717), C2j (R2718), C2k
(R2719), C2l (R2720), C2m (R2721), C2n (R2722), and C2o's first two
parts (S1 and S2, R2723) landed 2026-12-01, and S3 (R2782) and S4
(R2783) and S5 (R2784) 2026-12-03, so the plan has landed; the
slices were R2709–R2723 and R2782–R2784, one entry per slice below. This document is
their design record. Update it as slices land.

**Scope rule.** A slice covers the shapes the corpus and the bundled
library spell. If a rarer shape cannot yet be written as the slice's node,
the checker rejects it with an explicit error and `docs/non-goals.md`
lists it with a spelling that runs. The slice does not file it as a
prerequisite, and it never adds a Depends bullet for a shape no corpus
fixture or library function needs (the 2026-11-27 triage rule of
`docs/call-application-plan.md`).

**Goal.** Every implicit operation the check decides is an op in the
checked tree, as upstream's emitter makes each one an op when it decides
it. This covers a conversion, a copy, a borrow, a temporary's
materialization, a reference read, a builtin MLIR op, a variant op, a
call's selected callee, and a compile-time test. HIR and MIR lowering
dispatch on `CheckedOp` and read only the op's own fields. No later phase
reads a `SemanticAdjustment`, and the enum is deleted.

## What Mojo does

Upstream's emitter has no annotation layer. The parser's typed AST is
emitted straight to `lit`/`kgen`/`pop` ops, and every decision the check
makes is an op or an op's attribute when it is emitted. Paths below are
under the pin's `Mojo/lib/MojoParser/`.

- **A conversion is a call op.**
  - `IREmitter::emitImplicitConversionToType` (`ExprConversions.cpp:2499`)
    emits the selected `@implicit` constructor's call on the converted
    value. `classifyImplicitConversionImpl` (`ExprConversions.cpp:2184`)
    only decides that the conversion exists, and is kept "in lockstep"
    with the emitter.
  - A function bound to a `def(...)` bound is inflated to a closure
    struct at the conversion (`getInflatedClosureTarget`,
    `ExprConversions.cpp:1041`).
  - A truthiness test emits `__bool__`'s call (`IREmitter::emitScalarBool`,
    `IREmitter.cpp:1612`). An index normalizes through `__index__`'s call
    (`IREmitter::emitIndex`, `IREmitter.cpp:1902`). `rebind` is a
    `lit.rebind`-style op (`IREmitter::emitRebindOpIfNeeded`,
    `IREmitter.cpp:795`).
- **A copy is an op too.** `IREmitter::emitCopyOfValue`
  (`IREmitter.cpp:1064`) loads a register-passable value into a register
  (`emitPValueToSRValue`, `IREmitter.cpp:525`). Otherwise it emits the
  type's copy initializer into the destination.
- **A borrow is a value category.** `emitBValue`, `emitLValue`,
  `emitMRValue`, and `emitRefValue` (`IREmitter.cpp:402`, `468`, `649`,
  `764`) produce a reference or an address where the convention needs one.
  So whether an argument passes by value or by address is decided when
  the argument's op is emitted, not recorded beside it. A `^` is
  `emitTransfer` (`ExprNodes.h:767`).
- **A memory result is a slot.** A callee with a memory-only result takes
  a `ByRefResult` argument (`ASTDecl.cpp:183`). The caller emits the
  `__call_result_tmp__` slot at the call
  (`UncheckedCallEmission.cpp:1189`).
- **Address builtins and storage marks are ops a body spells.**
  - `__get_address_as_owned_value` and `__get_address_as_uninit_lvalue`
    are keyword builtins the parser emits as reference ops
    (`ExprNodes.cpp:5242–5310`, `ParserExprs.cpp:450`).
  - `lit.ownership.mark_initialized` is a `__mlir_op` the library writes
    (`stdlib/std/memory/maybe_uninit.mojo:236`).
  - Variant ops are `pop.variant.*` ops in `Variant`'s own body
    (`stdlib/std/utils/variant.mojo:363`).
- **Compile-time control is ops.** `hlcf.comptime.if`,
  `kgen.param.assert`, and parameter constants are ops whose attributes
  are parameter expressions.

## What Mojito does

Measured at `403f3f4a9`. The probe scripts are
`target/probes/plans/C2/{variants,families}.py`.

- **The facts sit on nodes; the operations do not.** C's first half put
  every fact the check decides on the emitted node it concerns
  (`NodeFacts`, `mojito-checked/src/checked.rs:6394`). But the seal
  (`emitted/seal.rs`) composes those facts back into
  `CheckedExpr::adjustments: Vec<SemanticAdjustment>`
  (`node_adjustments`, `checked.rs:6097`). Lowering then asks each node
  which adjustments it carries.
- **A node's op never changes.** It is set from its syntax when the node
  is allocated (`checker/emit.rs`, module docs). So a conversion of an
  operand is a fact on the operand's node, and a builtin op a call
  resolves to is a fact on the call's node (`NodeFacts::adjustment`, "the
  single per-span operation record", 130 checker writes).
- **`SemanticAdjustment` has 103 variants** (`checked.rs:708`). It is
  referenced about 475 times by variant name:
  - the checker, 176 (it builds them, and reads some back);
  - `mojito-checked`, about 100 (`node_adjustments`, the
    materialized-owner helpers, `rewrite_types.rs`, `closure_uses.rs`,
    the seal, the encoding);
  - MIR lowering, 198, mostly through 50 accessors in `mir/facts.rs`
    whose call sites span `calls.rs`, `call_results.rs`, `lower_stmt.rs`,
    and `lower_expr/{entry,ctrl,expr,expr_call,expr_method,expr_access,mlir_op}.rs`;
  - HIR, 4 (`hir.rs:642`, `1855`, `2137`).
- **The families,** with variant-name references and where most of them
  sit:

| Family | Variants | Refs | Heaviest files |
|---|---|---|---|
| Conversions | 17 | 66 | `checked.rs` 21, `mir/facts.rs` 18, `mir.rs` 7, `lower_expr/entry.rs` 7 |
| Borrows, copies, materialization, references | 16 | 93 | `checked.rs` 24, `mir/facts.rs` 17, `mir/calls.rs` 10, `checker/origins/actuals.rs` 7 |
| Register-passable passing | 4 | 21 | `checked.rs` 14, `mir/facts.rs` 4 |
| Pointer and uninitialized storage | 11 | 38 | `checker/operators.rs` 7, `lower_expr/expr_method.rs` 7 |
| Variant ops | 8 | 36 | `lower_expr/expr_call.rs` 16, `checker/inference.rs` 12 |
| Builtin MLIR ops | 16 | 51 | `lower_expr/mlir_op.rs` 16, `checker/method_calls/*` 25 |
| Call selection | 10 | 42 | `checked.rs` 18, `mir/facts.rs` 6, `mir.rs` 4 |
| Call shapes | 8 | 29 | `checked.rs` 8, `mir/facts.rs` 6, `mir/lower_stmt.rs` 4 |
| Constructions | 6 | 37 | `checked.rs` 8, `checker/inference.rs` 5, `lower_expr/expr_call.rs` 5 |
| Compile-time ops | 7 | 62 | `checked.rs` 17, `checker/comptime_validation.rs` 10, `mir.rs` 7 |

- **Accessor call counts measure MIR's reliance better than variant
  names do.** `reference_result` has 26 call sites, `aggregate_borrows`
  22, `instantiated_args` 15, `raise_conversion` 13, `call_capture_accesses`
  12, `call_anchors_arguments` 11, and `implicit_conversion`,
  `register_passable_read`, and `indirect_result` 10 each
  (`target/probes/plans/C2/accessors.txt`).
- **The materialized-temporary owner is spread over eight variants.**
  `MaterializeBorrowSource`, and the `materialized` field of
  `MaterializeLiteral`, `BorrowRefArguments`, `BorrowViewResult`,
  `ConstructCollection`, `ConstructArrayLiteral`, the then
  `ParamValue` (S3's `CheckedOp::ParamConstant`),
  `CallableCaptureAccesses`, and `PointerToPlace`. They are read through
  `materialized_borrow_owner` (19 call sites) and
  `materialized_borrow_mutability`.
- **One conversion is spread over up to ten records at one span.**
  `ImplicitConversion` names the constructor, then `ConversionResultType`,
  `ConversionRaises`, `ConversionInstantiatedArguments`,
  `ConversionSourceLiteral`, `ConversionMaterializesSource`,
  `ConversionIndirectResult`, `ConversionReadsSource`, and
  `BorrowConversionSource` each add one decision to it.
  `Flatten::expr_with_adjustments` (`lower_expr/entry.rs:190`) reassembles
  them in a fixed order.

## The target invariant

- `CheckedExpr` has no `adjustments` field, and `SemanticAdjustment` does
  not exist.
- Every implicit operation is a node whose op names its operand node:
  - a conversion;
  - a copy, a borrow, or a transfer;
  - a temporary's materialization;
  - a reference read;
  - a read or consumed argument's passing.
- Every operation a call or name resolves to is the node's op, with its
  decisions as the op's fields. That covers a builtin MLIR op, an address
  builtin, a variant op, a construction, and a compile-time test or
  constant.
- A call op carries its selected callee, its application, its
  conventions, its loans, and its result passing as fields. These are not
  facts beside it.
- HIR's children follow the new ops' operands (`HirExpr::children`
  already follows `CheckedOp::operands`). MIR lowering matches on the op.
- **Acceptance for every slice:** the MIR each slice's fixtures lower to
  is unchanged, byte for byte. Run `emit-mir` twice after the rebuild and
  compare the second runs, since the first run after a rebuild shifts
  syntax ids. A difference is a bug in the slice, unless it moves the
  output toward the pin, and then the slice records it.

## The two mechanisms

The slices use two mechanisms. The first slice of each kind builds its
mechanism.

1. **Wrapping (an operand's implicit operation).** The check records each
   operation it applies to an operand node as an `ImplicitOp`, in
   application order, innermost first, on the operand's emitted node
   (`EmittedExpr::implicit`).
   - The seal allocates one node per `ImplicitOp` after the operand's
     node, each naming the previous as its operand. It then maps the
     parent op's operand to the outermost of them, through the
     `NodeMap` the seal already uses (`NodeFacts::map_operands`).
   - The wrapper's `ty` is the operation's result type. The operand keeps
     its own type, so the `implicit_conversion_type` fact, an emit-site
     type, goes away.
   - The span index keeps naming the operand's node, so the check's own
     reads by occurrence are unchanged. A wrapper's location is its
     operand's.
   - This is upstream's order: the operand's op is emitted first, then
     the conversion's op on its value.
   - Built by R2709.
2. **Replacing (an occurrence that is a different operation).** The
   check records the op it decided the occurrence is,
   `NodeFacts::operation: Box<CheckedOp>`. The seal installs it as the
   node's op, with the syntax op's operands mapped onto it.
   - This is how the seal already substitutes a sugar by its spelled
     construction (`emitted.rs`, `substituted`).
   - `NodeFacts::adjustment` shrinks as each op slice moves its variants
     to `CheckedOp`. It goes with the last of them.
   - Built by R2717.

In both, the op a node holds is decided by the check and never re-derived.
The node's syntax op stays the emitter's allocation-time op. The rule in
`checker/emit.rs`'s module docs gains one sentence: the seal installs a
decided operation or wraps a decided implicit operation, and lowering
sees only the result.

## Slices

Each slice deletes its variants, and the `NodeFacts` fields that only
fed them. The new op is then the only way to say the old thing. Each
slice updates `docs/architecture.md`'s checked-handoff section and
`docs/symbol-map.md` for the ops it adds.

### C2a. Wrapping, and the simple conversions (R2709)

Landed 2026-12-01. `emit-mir` of 3460 of the corpus's 3461 fixtures is
byte-identical; in `implicit_conversion_own_parameters.mojo` the value
`rebind` of a temporary method receiver (`rebind[Self.E](Int(x)).copy()`),
which the receiver path used to drop, is now applied, as at the pin, and
its output is unchanged. As built:

- `CheckedOp::Implicit { op: ImplicitOp, operand }`, with the ops
  `Inflate`, `IndexOf`, `Materialize`, `Rebind`, and `Truthy`. The seal
  composes them from the facts on the operand's node (`implicit_ops`):
  the check records a materialization or an inflation as
  `NodeFacts::implicit_operation`, and keeps its truthiness, `rebind`,
  and index-normalization facts, rather than a separate
  `EmittedExpr::implicit` list.
- `ScalarCast` and `ConvertedArgument` had no producer left, so they
  went with no op.
- A wrapper held its operand's `binding_ty` until R3606 (2027-01-01), which
  left it on the declaration alone.
- A closed `comptime if` condition is read off the core
  (`CheckedTables::core`), and a literal's materialization is read at
  call setup where the literal lies.
- A `rebind` reads its operand's place retyped while its operand lowers
  (`Flatten::through_rebind`), as a value, a reference handle, and a
  borrowed read, and a value `rebind` of a fresh temporary is one.
- A lifted application under wrappers is lifted with them: its thunk
  returns the outermost one's value.

- Builds the wrapping mechanism.
- Deletes `MaterializeLiteral`, `ScalarCast`, `ConvertedArgument`,
  `Rebind`, `Truthiness`, `IndexNormalization`, and `InflateFunction`.
- Adds the ops `Materialize(literal target)`, `ScalarCast`, `Rebind`,
  `Truthy(call)`, `IndexOf(method)`, and `Inflate(ty, signature)`. A
  converted argument is just its operand's node, so `ConvertedArgument`
  needs no op.
- `MaterializeLiteral`'s `materialized` owner rides on the new op until
  C2c.
- Sites:
  - `entry.rs` `expr_with_adjustments`, `expr`, and `rebind_value`;
  - `ctrl.rs`'s condition lowering;
  - accessors in `facts.rs`: `rebind_target`, `is_truthiness_test`,
    `truthiness_call`, `index_normalization`, and
    `literal_materialization`;
  - the checker's 26 `truthiness_condition` writes and 3
    `rebind_assertion` writes;
  - `node_adjustments`.
- Fixtures: `indexer_normalization.mojo`, `collection_truthiness.mojo`,
  `and_or_left_operand_converts.mojo`, the 22 `rebind[` fixtures, and the
  `def(...)`-bound fixtures that inflate a function.

### C2b. `@implicit` constructor conversions (R2710)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- `ImplicitOp::Construct(Box<ImplicitConstruct>)`, the innermost of an
  operand's wrappers. The check records the conversion whole as
  `NodeFacts::implicit_conversion`, and an index normalization as its own
  `NodeFacts::index_normalization`, which seals as `ImplicitOp::IndexOf`.
  How the constructor takes its source is `ConversionSource::{Owned,
  Read, Borrow { mutable }}`. A materialization's conversion
  (`materialize_at`) records no type of its own and is typed by the
  struct its constructor names (`ImplicitConstruct::named`).
- MIR lowers the wrapper in `Flatten::construct_value`, reading its
  source's facts off the operand. The wrapper's handle answers what the
  converted node used to where a reader asks of its source: a setup read
  or reference (`defer_to_setup`, `setup_read`), a view result's lent
  arguments (`lends_to_view`'s callers), and an argument anchor
  (`anchor_temporary_argument`) look through it (`Node::unconverted`);
  an `and`/`or` arm's loans stop at it (`Node::converted`), and its own
  loans are its source's unless it borrows (`aggregate_borrows`).
- `is_index_normalization_symbol` had no reader left and went.

- Deletes `ImplicitConversion`, `ConversionResultType`,
  `ConversionRaises`, `ConversionInstantiatedArguments`,
  `ConversionSourceLiteral`, `ConversionMaterializesSource`,
  `ConversionIndirectResult`, `ConversionReadsSource`, and
  `BorrowConversionSource`, with the `NodeFacts` fields that feed them.
- Adds one op, `ImplicitConstruct`. Its fields are the constructor's
  `SymbolRef`, the result type, the struct arguments, what it raises,
  the source-literal parameter, the materialization, how it takes its
  source (read in place, borrowed, or owned), and whether its result is
  indirect.
- `apply_conversion` reads the op instead of ten records.
- `RaiseConversion` is not a wrapper: the raised error has no node. It
  moves with the call op in C2j.
- Sites:
  - `entry.rs` lines 222–476;
  - the accessors in `facts.rs`: `implicit_conversion`,
    `conversion_source_literal`, `conversion_materialization`,
    `conversion_reads_source`, and the `ConversionIndirectResult` arm of
    `indirect_result`;
  - `aggregate_borrows`'s `BorrowConversionSource` arm;
  - the checker's 14 `implicit_conversion` writes and their companion
    fields (`checker.rs`, `method_calls/selection.rs`,
    `origins/actuals.rs`, `operators.rs`, `indexing.rs`).
- Fixtures: the 68 `@implicit` fixtures, sampled, and the
  `StringSlice`/`StringSpan` view-conversion fixtures.

### C2c. Temporaries materialize as nodes (R2711)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- `ImplicitOp::MaterializeTemporary(MaterializedTemporary { owner,
  mutable })`. The check records the slot as
  `NodeFacts::materialized_temporary` (`Checker::materialize_borrow_owner`),
  apart from the occurrence's operation record, so the record no longer
  carries it and re-recording one no longer has to keep it. The lend is
  decided there: what the borrow needs, raised by a second borrow, except
  a view construction (mutable when any `ref` argument is), a parameter
  constant (immutable), and a literal, a display, a view result, a
  pointer, or a call with environment accesses (mutable).
- The seal wraps it directly over the value it holds: the operand, or a
  literal's materialization, under any conversion of it, as the
  conversion's source is what the slot holds. A literal not materialized
  at its own node holds nothing.
- The slot is no op MIR lowers on its own: the consumer that needs the
  place stores the value there. So MIR's handle of the slot's node is its
  operand's carrying the slot (`Node::new`, `Node::materialized`), and HIR
  gives the slot its operand's place; raw readers look through it
  (`CheckedTables::held`).
- A parameter constant's read recorded anew holds no slot until a borrow
  materializes it again (`Checker::record_param_read`), as the owner
  went with the parameter read that carried it (S3's
  `DecidedOp::ParamConstant`), and a read a slot
  holds is a place, not a value (`is_param_value_read`).
- A borrow of an occurrence that is another operation (a variant op) is
  still rejected, as before: one library probe relies on falling back
  from that rejection. A static call's result (`Self.__arch()`) is
  borrowed as any call's since C2j.

- Deletes `MaterializeBorrowSource`, and the `materialized` field of
  every other variant and op that carries one: `MaterializeLiteral`'s op,
  `BorrowRefArguments`, `BorrowViewResult`, `ConstructCollection`,
  `ConstructArrayLiteral`, the then `ParamValue`,
  `CallableCaptureAccesses`, and `PointerToPlace`.
- Adds `MaterializeTemporary { owner, mutable }`, a wrapper. It is
  upstream's temporary held in a slot for as long as its borrower lives.
- `materialized_borrow_owner` and `materialized_borrow_mutability` go.
  Their 19 MIR call sites (`calls.rs` 8, `lower_stmt.rs`, `entry.rs`,
  `facts.rs`, `call_results.rs`, `mir.rs`) and
  `Flatten::materialize_borrow_slot` dispatch on the node.
- The 21 `materialized:` sites in `checked.rs` and the 9 in
  `rewrite_types.rs` go.
- Fixtures: the `assign_*_view_temporary_*` fixtures, and
  `String("a").codepoints()`-shaped receivers.

### C2d. Copies, borrows, and transfers (R2712)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- `ImplicitOp::{LoadNoCopy, Copy, Borrow { mutable }}`, sealed in that
  order over a temporary's slot and under any conversion, from the facts
  the check already kept (`compile_time_load`, `copy_place_value_use`,
  `reference_value_use`). Each is a use of its operand where it lies
  (`ImplicitOp::is_use`): the node keeps its operand's category and
  place, HIR gives it its operand's place, and `CheckedTables::held`
  looks through all of them.
- MIR's handle of a use node is its operand's carrying the use
  (`Node::uses`), and an implicit operation's operand carries the uses
  over it, so every handle in an operand's chain answers
  `borrow_mutability`, `copies_place`, and `loads_without_copy` as every
  one answered the old adjustments.
- A copied consuming receiver is recorded on the receiver, not the call,
  and seals as the receiver's `Copy`. The receiver lowering applies it
  itself (`lower_receiver_value` over `Node::uncopied`).
- `CheckedOp::Transfer { value, verdict }`. The seal fills the verdict;
  `None` is a `^` bound to a read parameter or receiver. An explicit
  destructor's `^` receiver is recorded on the transfer
  (`destroyed_transfer`) and seals as `TransferVerdict::Destroy`, which
  `Node::destroyed_receiver` reads off the object, so no call carries it.
- The package format is `mojito-package 303`.

- Deletes `BorrowShared`, `BorrowMutable`, `CopyPlaceValue`,
  `CompileTimeLoad`, `ImplicitlyCopyConsumingReceiver`, `Transfer`, and
  `ExplicitDestroy`.
- Adds the wrappers `Copy`, `Borrow { mutable }`, and `LoadNoCopy`. The
  existing `CheckedOp::Transfer` gains its `TransferVerdict` as a field,
  and a `__del__` call gains its destroyed receiver.
- Sites:
  - `entry.rs`'s borrow arm;
  - accessors in `facts.rs`: `borrow_mutability`, `transfer_verdict`,
    `destroyed_receiver`, and `implicitly_copies_consuming_receiver`;
  - `loads_compile_time_result`;
  - `calls.rs`;
  - the checker's `reference_value_use` (11), `copy_place_value_use` (8),
    and `compile_time_load` (2) writes.
- Fixtures: `chained_comparison_operand_copy.mojo`,
  `augmented_store_copies_nothing.mojo`, and the `^`-transfer and
  ownership fixtures.

### C2e. Argument and result passing (R2713)

Landed 2026-12-01. As built:

- An argument's passing is a use wrapper of its own, not a field of
  C2d's `Borrow`: `Borrow { mutable }` is a reference its context keeps,
  which MIR reads as `borrow_mutability`, and a `mut` argument made a
  mutable `Borrow` would answer that question for every one of them. So
  `ImplicitOp::Retain` (a `mut`/`ref` argument, upstream's `emitLValue`),
  `ImplicitOp::Read { in_place, by_address }` (upstream's `emitBValue`),
  and `ImplicitOp::Consume { by_address }`, sealed from the facts the
  check kept (`argument_ops`) on every `read` argument, `mut`/`ref`
  argument, and `deinit` receiver, outside every conversion and `rebind`
  and under a truthiness test, whose `__bool__` takes its operand. Each
  is a use (`ImplicitOp::is_use`), so MIR's handle folds it onto its
  operand (`Node::uses`).
- A spelled sugar's construction is wrapped in the sugar's passing, so
  the checker no longer copies the sugar's by-value verdict onto the
  construction and `apply_spelled` no longer forwards the retained place.
- `ResultConvention::{Direct, Slot}` is the `result` field of `Call`,
  `Invoke`, `MethodCall`, `Prefix`, `Infix`, `Index`, `Slice`,
  `MultiIndex`, the displays, `Comprehension`, and `IfExpr`, set by
  `expression_node`. A conditional's and a non-`Bool` `and`/`or`'s is its
  merge: `Direct` when the check proved it register-passable. A `Bool`
  `and`/`or` keeps the callee-style judgment every other op takes (a
  slot for a raising node's non-`None` result), which no corpus program
  makes a slot.
- `emit-mir` of all 3461 corpus fixtures is byte-identical.
- `CheckedConst::from_node` reads a default through its use wrappers
  (`CheckedTables::held`): a negated literal's operand is now a `Read`.
- The package format is `mojito-package 304`.

- Deletes `RetainCallPlace`, `BorrowReadArgument`,
  `RegisterPassableRead`, `RegisterPassableConsume`,
  `RegisterPassableResult`, and `IndirectResult`.
- A read argument becomes a `Borrow` node (C2d) with a by-value or
  by-address field, which is upstream's value category. A retained
  `mut`/`ref` argument becomes a mutable `Borrow`, and a consumed `deinit`
  receiver a `Consume { by_address }` wrapper.
- `IndirectResult` and `RegisterPassableResult` become a `result` field
  (`Direct` or `Slot`) on the ops that produce a fresh result: the call
  ops, the operator and subscript ops, the display and comprehension
  ops, and `IfExpr`.
- Sites:
  - `register_passable_read` (10 call sites, `calls.rs` and `ctrl.rs`),
    `register_passable_consume`, `register_passable_result`,
    `unconverted_indirect_result`, `indirect_result` (10), `lends_to_view`,
    and `binds_temporary` in `facts.rs`;
  - `call_results.rs`;
  - the checker's `borrowed_read_call_place` (11) and `call_place_use`
    writes, which are of the consumer's `ValueUse` since R3607 (2027-01-01);
  - the `indirect_result` op filter in `node_adjustments`.
- Fixtures: the ownership fixtures with `read`/`mut` arguments of
  memory-only types, and the raising-call fixtures.

### C2f. Reference reads (R2714)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- `ImplicitOp::ReadReference { reference }`, the innermost wrapper over
  a call the check recorded a reference result for, now its own fact
  (`NodeFacts::reference_result`) rather than the occurrence's one
  operation record. It is a use (`ImplicitOp::is_use`): the referent
  where it lies. MIR's handle of it is its call's carrying the reference
  (`Node::read_reference`), and the consumer decides whether to keep the
  handle or load it, as upstream's emitter requests an lvalue's category
  of its consumer. So the `reference_result` call sites keep their
  questions, answered by the node.
- Where the old record was overwritten, the occurrence is another
  operation whose getter contract keeps the reference: an augmented
  subscript's accessor pair and an element call clear the fact.
  `AugmentedInPlace::place_reference` went, since the place keeps its own
  wrapper. The augmented-subscript snapshot restores the fact with the
  record.
- A reference result no longer needs an empty operation slot, so
  `record_reference_result` no longer rejects a call carrying another
  record.
- `CheckedOp::FieldRef { base, step }`, installed by
  `Seal::shape_expression` over the `Invoke` from
  `NodeFacts::reflected_field`, and read by `Node::field_ref`.
- The package format is `mojito-package 305`.

- Deletes `ReferenceResult` and `ReflectedField`.
- A call that returns a reference, read as a value, becomes a
  `ReadReference` wrapper over the call node, the explicit `ReadRef`
  that MIR emits today. A reference-valued context takes the call node
  itself.
- `reflect[T].field_ref[i](s)` becomes a `FieldRef(step)` op.
- Sites:
  - `reference_result` (26 call sites, across `calls.rs`, `mir.rs`,
    `facts.rs`, `lower_expr/{calls,entry,expr_access,expr_call}.rs`, and
    `lower_stmt.rs`);
  - `reference_result_value` in `entry.rs`;
  - `reflected_field`;
  - the checker's 16 `ReferenceResult` builders (`places.rs`,
    `method_calls/*`, `origins/*`).
- Fixtures: the `ref`-returning accessor fixtures, and the 34 `reflect[`
  fixtures, sampled.

### C2g. Pointer and uninitialized storage (R2715)

Landed 2026-12-01. Run output of all 3461 corpus fixtures is unchanged.
As built:

- `DecidedOp::Address(AddressOp)`, recorded by
  `Checker::record_address_op`, installs `CheckedOp::Address { op,
  operands, result }`. `DecidedOp::operands` now owns the choice of
  operands: a storage method's receiver comes first, before its
  arguments, since the receiver is the storage the op works on.
- `AddressOp::{MvalueAsLitRef { mutable }, LitRefAsMvalue}` are the two
  `!lit.ref` builtins. `OwnedValue` and `DestroyOwnedValue` are
  `__get_address_as_owned_value(k)` and its discard. `UninitLvalue` is
  `__get_address_as_uninit_lvalue(k)` as an assignment's place. The four
  `UninitStorage*` ops are `__UninitStorage[T]`'s construction and
  methods. MIR lowers them in `Flatten::address_expr`
  (`lower_expr/address_op.rs`); an assignment's uninit lvalue lowers in
  `Flatten::write_uninit_lvalue`.
- The address builtins are no longer spelled: neither the
  `unsafe_take_pointee` take nor the
  `Pointer[origin=MutUntrackedOrigin](_mlir_value=k)` receiver and place
  is built. `untracked_pointer_spelling`, the `pointee_initialization`
  fact, and the `litref_place` flag are gone.
- The ownership marks are `MlirOpKind::{MarkInitialized,
  MarkDestroyed}`, over the `__get_mvalue_as_litref(place)` call.
- MIR treats an address builtin as a call where the builtin's call was
  one: `Node::is_call`, a reference result's read, a call argument's
  anchor, and a `ref` binding's candidates.
- The MIR difference: the storage instructions take a `Pointer`, which
  lowering now builds from `k` with one `struct.create`. The spelled
  `Pointer.__init__(_mlir_value=k)` call inlined to a `pointer.convert`,
  a `field.get` of `_mlir_value`, and the same `struct.create`.
  Registers and inline-frame names renumber in every function that
  takes, destroys, or initializes a pointee (2057 fixtures). In 61
  functions, a temporary's `drop.var` also moves past the synthetic
  pointer binding, since no call boundary ends it first. Output on
  both backends is unchanged.
- The package format is `mojito-package 307`.

### C2h. Variant ops (R2716)

Landed 2026-12-01. `emit-mir` and run output of the 14 `Variant[`
fixtures, the `Variant`-using fixtures, and the `enum` and `union`
extension fixtures are byte-identical. As built:

- `DecidedOp::Variant(VariantOp)`, recorded by
  `Checker::record_variant_op`, installs `CheckedOp::Variant { op,
  operands, result }`. The eight adjustments are gone.
- `VariantOp::{Make, MakeInitWith}` are the storage constructions,
  `Tag` is `get_discriminant`, `Is` is `isa`, `Get` is `unsafe_get`,
  `Set`, `Take` (`unwrap`, `unsafe_unwrap`), and `Replace` are the
  mutating methods, and `Project` is the `storage[T]` or enum
  `storage[id]` subscript. Each carries the alternatives and index.
- `VariantOp::operands` takes a construction's payload, or its
  `init_with=` factory, and otherwise the storage, then any value. An
  invocation's storage is the object of its callee's member read, which
  the seal looks up, so the callee node is no longer sealed.
- A projection is a place: its `result` is `None`, `value_category`
  makes it `Place`, HIR's `checked_place` projects
  `HirPlaceProjectionKind::Variant`, and MIR's place builders read
  `Node::{variant_projection, variant_payload_place}`. `Get` stays a
  value read (`variant.get`), and a place where `unsafe_get` was one.
- MIR treats a variant op as the call or subscript it replaced: `is_call`
  and the fresh-value tests by `result`, a construction's loans and
  argument anchor and a `ref` binding's candidates as a call's, and a
  projection's object, borrow, chain, and anchor as a subscript's.
- `VariantOp::attributes` gives the capture and binder analyses what the
  spelled brackets did: a construction's alternatives, and each selected
  alternative or its symbolic index.
- The package format is `mojito-package 308`.

### C2i. Builtin MLIR ops, and the replacing mechanism (R2717)

Landed 2026-12-01. `emit-mir` of 3457 of the 3461 corpus fixtures is
byte-identical. As built:

- `NodeFacts::operation: Box<DecidedOp>` holds the op the check decided
  an occurrence is, without its operands; `DecidedOp::Mlir(MlirOpKind)`
  was its first variant, which C2g extended with `DecidedOp::Address`
  and C2h with `DecidedOp::Variant`.
  `Checker::record_mlir_op` records it as the occurrence's one operation
  record (it clears `adjustment`), and a later parameter read
  (`record_param_read`) replaces it, as the single slot's overwrite did.
- `Seal::shape_expression` installs it over the syntax op's operands
  (`decided_operands`: a call's arguments, a member read's object) and the
  syntax op's result convention (`DecidedOp::install`). An unexpected
  syntax op is unsealed.
- `CheckedOp::Mlir { op, operands, result }`. MIR lowers it in
  `Flatten::mlir_expr`; `Node::args` answers its operands, and an op with a
  result convention is a fresh temporary as the call was.
  `MlirOpKind::attributes` gives `closure_uses` and MIR's `named_by` the
  binders its attributes read, which the call's bracket arguments gave
  before.
- The call's callee and bracket arguments are no longer sealed, since the
  op holds its attributes.
- `SemanticAdjustment::SimdShuffle` had no builder (`v.slice` is library
  code) and went with its dead MIR reader.
- The MIR difference: a `v.dtype` or `v.length` read was a `Member`, a
  place category that did not bind a temporary. As the op, it binds one
  where a `read` argument takes it (`binds_temporary`), as a recorded
  parameter constant read does, so `scalar_uint_dtype`,
  `simd_dtype_alias`, `type_of_receiver`, and `type_of_receiver_instance`
  store it in a call-result slot. Their output on both backends is
  unchanged.
- The package format is `mojito-package 306`.

- Builds `NodeFacts::operation`.
- Deletes `MlirOp`, `MlirPointerOp`, `MlirAtomicOp`, `LlvmIntrinsic`,
  `KgenStructExtract`, `KgenStructLoadIndirect`, `KgenSourceLoc`,
  `PopSimdShuffle`, `SimdShuffle`, `PopArrayRepeat`, `PopArrayGet`,
  `PopArrayReplace`, `PopArrayGep`, `DtypeConstant`, `SimdLength`, and
  `ParamListAddress`.
- Adds `Mlir(MlirOpKind, operands)` with the attributes each one carries
  today. This is the op `__mlir_op.X` emits upstream.
- Sites:
  - `checker/method_calls/{mlir_op,pop_ops,pop_array_ops,llvm_intrinsic,pointer_ops,atomic_ops}.rs`
    (25);
  - `lower_expr/mlir_op.rs` (16);
  - `expr_call.rs` (3);
  - `facts.rs`'s `is_dtype_constant` and `simd_length`;
  - `indexing.rs`.
- Fixtures: the 41 `__mlir_op` fixtures, sampled, and the SIMD
  shuffle/insert fixtures.

### C2j. The call op carries its callee record (R2718)

Landed 2026-12-01. `emit-mir` of 3434 of the 3461 corpus fixtures is
byte-identical, and the other 27 differ only by one library owner number
(below). As built:

- `CheckedCallee` holds `target`, `contract`, `instantiated_args`,
  `param_decls`, `callable_contract`, `conventions`, `capture_accesses`,
  and `raise_conversion`, each `None` where the check decided nothing.
  The seal sets it from the facts (`node_callee`) as
  `selected: Option<Box<CheckedCallee>>`; the field is not named
  `callee` because `Invoke` already names its callee node so.
- The survey found the eight records on more ops than the three calls:
  an operator's dunder (`Infix`, `Prefix`), a subscript's accessor
  (`Index`, `Slice`, `MultiIndex`), a display's constructor (`ListLit`,
  `TupleLit`, `BraceLit`), and a function or bound method named as a
  value (`Identifier`, `Member`). Each is a call or a symbol reference
  upstream, so each carries the field too (`CheckedOp::callee`).
- `InstantiatedCallableContract` and `CallableCaptureAccesses` were
  written into the single `NodeFacts::adjustment` slot; they are facts of
  their own now (`instantiated_callable_contract`,
  `call_capture_accesses`). A type receiver's static call target
  (`type_receivers.rs`) is an `overload_target` fact.
- So a static call's result is no longer an "other operation" to
  `materialize_borrow_owner`: an overload probe of
  `StaticString(Self.__arch())` (`std/sys/info.mojo`) now mints the
  argument a temporary owner before falling back to the overload it
  selected before. The owner is never used, but every later library
  owner number moves up by one, which is the whole of the 27 fixtures'
  MIR difference.
- `CheckedProgram::retarget_call` retargets the op's callee
  (`CheckedCallee::retarget`).
- The package format is `mojito-package 309`.

- Deletes `ResolveCallable`, `SelectedCall`, `InstantiatedArguments`,
  `ParameterizedMethodCall`, `InstantiatedCallableContract`,
  `CallConventions`, `CallableCaptureAccesses`, and `RaiseConversion`.
- `CheckedOp::Call`, `MethodCall`, and `Invoke` gain one
  `callee: CheckedCallee` field, set by the seal. It holds the
  `SymbolRef`, the contract, the application in declaration order (B1's
  record), the parameter declarations, the conventions, the capture
  accesses, and the error conversion. This is upstream's
  `kgen.call @callee<…>` with its attributes.
- Sites:
  - `instantiated_args` (15 call sites);
  - `call_capture_accesses` (12);
  - `receiver_convention` and `argument_binding` (11);
  - `resolved_callable`;
  - `raise_conversion` (13);
  - `instantiated_callable_contract`;
  - the checker's `overload_target` (34), `selected_call` (34),
    `generic_instantiation` (13), and `method_instantiation` (5)
    writes, which stay facts that the seal folds into the field.
- Fixtures: the B-plan fixtures (`docs/call-application-plan.md`), and
  the raising-call fixtures.

### C2k. Call loans (R2719)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- `CheckedCallee` gains `borrowed_arguments`, `view_result` (the
  interior tags, present when the result is a borrowed view), and
  `interior_reference`, which `node_callee` folds from facts of the same
  names. `BorrowRefArguments` and `BorrowViewResult` were written into
  the single `NodeFacts::adjustment` slot; they are facts of their own
  now. A census found them beside another record only under a
  `ComptimeApplication`, which had wrapped them as its inner operation
  and lowering flattened, so nothing changed.
- The survey found an interior reference on one op that applies no
  callee, a variant projection: it is `VariantOp::Project::interior`,
  which the seal sets (`CheckedOp::with_projected_interior`), as the
  projected place's region.
- It found invalidations on ops that apply no callee too: a name
  assignment's value records the store's (a literal, a `^`, a
  conditional, a `field_ref`), and the variant storage ops `set`,
  `take`, and `replace` record theirs. So invalidations are the node's
  write effects, `EffectFacts::invalidations`, as an MLIR op reports what
  it writes through its memory effects, on whatever op the node is. A
  name assignment's invalidation belongs to its store, which C2m made
  the `Assign` op's own.
- The package format is `mojito-package 310`.

- Deletes `BorrowRefArguments`, `BorrowViewResult`, `InteriorReference`,
  and `InvalidateInteriors`.
- They become `CheckedCallee` fields: the arguments a view construction
  borrows, the result's interior tags, the interior reference, and the
  invalidations.
- Sites:
  - `call_anchors_arguments` (11 call sites);
  - `borrows_view_result`;
  - `reference_places` and `interior_references`;
  - `interior_invalidations`;
  - `aggregate_borrows_unmaterialized`, and `construction_origin_loans`
    in `facts.rs`;
  - the checker's `interior_reference` (6) and `interior_invalidations`
    (10) writes, and the 7 `BorrowViewResult` builders.
- Fixtures: `assign_interior_view_to_other_local.mojo`, and the
  `ownership_error` interior-invalidation fixtures.

### C2l. Operator and receiver rewrites (R2720)

Landed 2026-12-01. `emit-mir` of 3458 of the 3461 corpus fixtures is
byte-identical, the named fixtures among them; the other three each now
lower a spelling exactly as its plain spelling did (below). As built:

- `1 + m` is `CheckedOp::Reflected`, over an `Infix`'s fields, which the
  seal installs from `DecidedOp::Reflected(InfixOp)`
  (`Checker::record_reflected_operator`). It is not a `MethodCall` on
  `m`: upstream evaluates both operands before it resolves the call, so
  the left operand is evaluated first, which no `MethodCall` says. The
  decided op sits beside the operator's other records, as the flag did; a
  parameter read over it still replaces it.
- `CheckedOp::Compare` carries `links`, the dunder each link calls, which
  the seal sets from the `compare_links` fact, as an `Infix` carries its
  callee.
- `T.method(x, …)` and `S.gen[3](s)` are re-spelled by the seal from the
  `receiver_from_first_argument` flag, before any decided op is
  installed (`Seal::respelled`): the method call on `x`, and the `Invoke`
  of the member read `s.gen`. The type node is no longer an operand. The
  rewritten call's own operation record is the node's adjustment, with no
  wrapper.
- `holder.callback(1)` is the `Invoke` of the member read
  `holder.callback`, re-spelled from the `field_invocation` fact (the
  field's callable type). Its member read and `s.gen` have no syntax, so
  the seal allocates them (`SynthesizedMember`): a placeholder slot above
  every emitted one names each, sealed where the op's operand names it,
  after its object. MIR calls an `Invoke` of a value's field read through
  the field's place (`Flatten::field_invocation`).
- `objs[0](3)`, `a.b[i](x)`, and `grid[i, j](x)` are the check's spelled
  construction `(base[i])(args)` (`Checker::infer_element_call`), as the
  `__call__` element call already was `base[i].__call__(args)`: the call
  is the invocation of the subscript read, which lowered to the same MIR
  as the parenthesized spelling. `CheckedElementInvocation` and its MIR
  lowering are gone.
- An invocation's diagnostic names a subscripted callee by its base
  (`'xs[…]' has type Int and is not callable`), the parenthesized
  spelling included.
- The MIR differences: in `type_receiver_instance_call.mojo`,
  `Optional[Int].value(Optional[Int](9))` binds its reference result
  exactly as `Optional[Int](9).value()` does, since MIR read the type
  node as the call's object before. In `function_value_array_display.mojo`
  and `shadowed_local_callable_call.mojo`, `fns[0](5)` lowers exactly as
  `(fns[0])(5)` did, reading the element through the getter's reference
  with no `$call_ref` binding. Their output is unchanged on the VM.
- The package format is `mojito-package 311`.

- Deletes `ReceiverFromFirstArgument`, `ReflectedOperator`,
  `CompareLinks`, `FieldInvocation`, and `ElementInvocation`.
- Each becomes the op the check rewrote the syntax to, replacing:
  - `T.method(x, …)` is a `MethodCall` on `x`;
  - `1 + m` is `m.__radd__(1)` with its operands swapped;
  - `a < b < c` is a `Compare` chain of the selected dunders;
  - `holder.callback(1)` and `objs[0](3)` are indirect calls over the
    field or element read.
- Sites:
  - `compare_links`;
  - `element_invocation`;
  - `ctrl.rs`;
  - `expr_call.rs` and `expr_method.rs`;
  - `checker/method_calls/{type_receivers,statics}.rs`.
- Fixtures: `bound_operator_requirement_call.mojo`,
  `chained_comparison_operand_copy.mojo`, and the stored-closure field
  fixtures.

### C2m. Place-writing call shapes (R2721)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical with the five records moved. With the store
invalidations moved too, 2057 differ only in register and slot
numbering (below). As built:

- The seal sets each field from the facts the check keeps recording
  where it did, as C2j's callee: `For::protocol` and a comprehension
  clause's `protocol` from the iterable's `iteration_protocol`,
  `Destructure::elements` and `CheckedComprehensionUnpack::elements` from
  the value's `tuple_unpack_plan` (the statement's since R3610), and `AugAssign::inplace` from the
  place's `augmented_in_place` (a spelled place's construction's,
  `Seal::constructed_facts`).
- The getter and setter pair belongs to the lvalue, not the statement:
  the same record serves `x[i] += v`, a store through a mutable-reference
  getter (`x[i] = v`, a walrus, a destructuring leaf), and a value
  getter's write-back. So `Index`, `Slice`, and `MultiIndex` carry
  `lvalue: Option<Box<CheckedSubscriptLValue>>`, `Store` (the renamed
  `CheckedSubscriptStore`) or `WriteBack`, set by `expression_node` from
  the `subscript_store` and `subscript_write_back` facts, as upstream's
  `SubscriptDLValue` holds its accessors.
- The in-place dunder of `c[i] += v` left the pair for the statement's
  `inplace`, beside `counter += 2`'s, since upstream's `emitAugAssign`
  calls it on whichever lvalue it loaded.
- A name assignment's store invalidations, which C2k left on the value
  node, are recorded at the statement and sealed as
  `Assign::invalidations`; HIR's `Bind` carries them and `lower_bind`
  emits them after the value's own. On the value node a call value lost
  them (a spelled construction's node never held the sugar's effects)
  or emitted them a second time at its boundary, before the store. Each
  marker takes a register and is erased before execution, which is the
  whole of the numbering difference; no outcome changes.
- The package format is `mojito-package 312`.

- Deletes `AugmentedSubscript`, `SubscriptWriteBack`, `AugmentedInPlace`,
  `TupleUnpack`, and `Iterate`.
- Each becomes a statement or expression op holding its call pair or
  protocol:
  - `x[i] += v` holds its getter and setter calls;
  - `counter += 2` is the `__iadd__` call;
  - `a, b = t` holds its per-element accessors;
  - a `for` holds its iteration protocol.
- Sites:
  - `lower_stmt.rs`: `augmented_subscript`, `augmented_in_place_contract`,
    and `tuple_unpack_plan`;
  - `subscript_write_back` (`calls.rs`, `write_back.rs`);
  - `hir.rs:1855`;
  - `checker/statements.rs`.
- Fixtures: the 48 `] +=` fixtures, sampled, `tuple_unpack_call.mojo`,
  and `unpack_assign_call_over_viewed_local.mojo`.

### C2n. Constructions (R2722)

Landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- A display is the call of its constructor, so what it builds is an
  attribute of the op's callee, as C2j made the constructor's symbol one:
  `CheckedCallee::construction`, a `CheckedConstruction`, which the seal
  folds from the `construction` fact (`node_callee`). `Collection` holds
  a list, set, dict, or tuple display's or a comprehension's
  `CollectionConstruction` (target, constructor, marker, insertion
  method, dict literal); `ArrayLiteral` an `Array` literal's constructor.
  `CheckedOp::Comprehension` gained the `selected` callee it lacked.
- A type-parameter, pack-element, or reflected-type construction is the
  call of the initializer the type's witness provides, so it is the same
  attribute on the call's callee: `TypeParam`, `PackElement`, and `Type`.
  The op stays the call; MIR reads the callee (`checked_construction`,
  `type_param_construction`).
- The construction replaces no op: the display and call ops already are
  the constructor's call, and MIR lowers them unchanged. Replacing them by
  a `Call` op of the constructor would change MIR, which is Redesign G's.
- A spelled construction was never sealed as an adjustment: it is a
  checker-to-seal fact, `NodeFacts::spelled_construction`. The single
  adjustment slot made a later operation record (a parameter read, a
  decided op, a lifted display) replace it, so `spelled_construction`
  honors it only while the sugar's adjustment is empty or an unwrapped
  lift, and `record_decided_op`, `record_param_read`, and
  `record_construction` clear the facts the slot shared.
- `ComptimeDisplay` lost its `construction` field: the display's
  construction is its callee's.
- The package format is `mojito-package 313`.

- Deletes `SpelledConstruction`, `ConstructCollection`,
  `ConstructArrayLiteral`, `ConstructTypeParam`, `ConstructPackElement`,
  and `ConstructType`.
- A display, an initializer list, or a type-parameter construction is the
  construction's call op, replacing. This is upstream's display emitted
  as a constructor call. The seal already substitutes spelled
  constructions, so this deletes the adjustment that names them.
- Sites:
  - `checker/inference.rs` (5), `emit.rs` (3), `call_inference.rs`,
    `initializer_list.rs`, and `builtins.rs`;
  - `emitted/seal.rs` (2);
  - `expr_call.rs` (5), `ctrl.rs` (3), and `expr_method.rs`.
- Fixtures: the list, dict, and set display fixtures, and the
  `comptime for` over `field_types()` fixtures.

### C2o. Compile-time ops, and the enum's deletion (R2723, R2782–R2784)

C2o covers changes of different kinds, so it lands in five parts:

| Part | Content | Entry |
|---|---|---|
| S1 | Compile-time tests as op fields (`ComptimeConditional`, `ComptimeCondition`, `ComptimeIteration`) | R2723, landed |
| S2 | Instance assertions as `ImplicitOp::ParamAssert` (`InstanceAssertion`) | R2723, landed |
| S3 | `ParamValue` as upstream's `kgen.param.constant`, a `CheckedOp::ParamConstant` | R2782, landed |
| S4 | `ComptimeApplication` and `ComptimeDisplay` as ops, then the enum, `CheckedExpr::adjustments`, `NodeFacts::adjustment`, `node_adjustments`, and `Node::adjustments` go | R2783, landed |
| S5 | MIR types a wrapper by its own type, not its core's (`Node::ty`, `expr_op`) | R2784, landed |

The detailed plan for each of S3–S5 is its entry's plan file at the
repository root (`R2782-…-plan.md`, `R2783-…-plan.md`,
`R2784-…-plan.md`). Redesign D kept the lifted thunks (`docs/comptime-evaluator-plan.md`
§Out of scope), so S4 makes a lifted application an op and does not
remove the lift.

S1 and S2 landed 2026-12-01. `emit-mir` of all 3461 corpus fixtures is
byte-identical. As built:

- A compile-time test's `Bool` parameter value is the attribute of the op
  testing it, upstream's `i1` on `hlcf.comptime.if` and
  `kgen.param.assert`: `CheckedStmtOp::ComptimeIf::values` (one per
  branch), `CheckedMatchCase::condition_value` (a `comptime match`
  case's), `CheckedStmtOp::ComptimeAssert::value`, and
  `CheckedOp::IfExpr::comptime` (`None` for a run-time `hlcf.if`). The
  seal reads each from the written condition's `comptime_condition`
  fact, and the `IfExpr` one only where the `comptime_conditional` fact
  holds.
- The check records the whole condition's value alone, on the condition
  as written. The leaf records `check_ct_bool` made, and their propagation
  through a respelled condition's spellings
  (`record_condition_through_spellings`), had no reader once the seal
  read the written condition.
- `CheckedStmtOp::ComptimeFor::iteration` is the loop's iterator
  protocol, upstream's `hlcf.comptime.for` attributes, sealed from the
  written iterable's `comptime_iteration` fact. MIR's
  `request_applications` requests its `initial` where the walk reaches
  the core of the iterable's construction, the node that held it, so the
  lifted functions keep their order.
- HIR's `ComptimeIf` and `ComptimeAssert` carry the values, not the
  condition nodes, which MIR never lowered; `ComptimeFor` carries the
  iteration beside its iterable. `CheckedTables::comptime_arms_taken`
  reads the values.
- An instance assertion is `ImplicitOp::ParamAssert { value, message }`,
  wrapped innermost over the node, one per assertion in application
  order, as the pin's folded builtin body emits `kgen.param.assert` ahead
  of the op. It keeps its operand's value where it lies
  (`ImplicitOp::is_use`), so the node's category, place, and `held` are
  its operand's. MIR's `Node::new` folds it onto its operand's handle as
  it folds the other where-it-lies wrappers, and `expr_op` emits
  the `comptime.assert`s ahead of the op (`Node::assertions`), where the
  adjustment loop emitted them.
- The package format is `mojito-package 315`.

S3 landed 2026-12-03 (R2782). As built:

- A compile-time value read at run time is `CheckedOp::ParamConstant {
  value, literal_target, applications }`, upstream's
  `kgen.param.constant`. The check records `DecidedOp::ParamConstant` in
  the occurrence's `operation` slot (`Checker::record_param_read`,
  `infer_string_op`, `record_element_index`), and
  `SemanticAdjustment::ParamValue` is gone. A census before the change
  found 6919 such reads in the corpus and 1644 in the bundled library,
  none beside another decided op. `literal_target` went with R3605: the
  conversion is its use's `ImplicitOp::Materialize`, as a literal's is.
- The op has no value operand. `applications` are the outermost lifted
  applications under the syntax it replaced (`Seal::lifted_under`), kept
  as `TypeValue`'s are: reached by the walk, never lowered as values. A
  lifted parameter read's lift now wraps no operation record.
- Its category is `Value`. A field read off it reads its materialized
  temporary, as off a call's result (`Node::is_param_constant`), and a
  view or conversion borrowing it borrows its slot, the borrow's or a
  module constant's own (`Node::names_place`,
  `Flatten::param_constant_place`).
- MIR's binder discovery for a default or a lifted thunk reads the
  constant's value and type (`named_by`), not the names under the dropped
  syntax.
- The `emit-mir` sweep of the corpus differs in six functions, each a
  move toward the pin: a method default (`Box[n].get[m]`'s `x = Self.n +
  1`) binds only `n` from the start instead of binding `m` and removing
  it; a field of a memory-only constant (`Self.e.w`) is read from its
  materialized temporary; and a constant receiver's `ref` accessor result
  (`s.o.value()`) is the variadic pack's element reference itself. Every
  other difference is numbering.
- The package format is `mojito-package 321`.

S4 landed 2026-12-03 (R2783). As built:

- A lifted expression is sealed under `CheckedOp::ParamConstant { value:
  application, lifted: Some(expression), .. }`, upstream's
  `kgen.param.constant` of a `#pop.apply`. The check records the
  application as `NodeFacts::lifted_application`
  (`record_lifted_applications`), and `Seal::wrap` pushes the constant
  outermost, over the expression's implicit operations, since the thunk
  returns the outermost value (`lifted_node`). Every sealing path goes
  through `wrap`, a spelled sugar's hand-off included, so a sugar's lift
  no longer rides on its construction's core. `lifted` is the op's one
  value operand, so HIR builds the expression's tree and walks reach it.
- A local display binding's sequence is `CheckedStmtOp::Comptime`'s
  `display`, the alias op's attribute, recorded on the statement
  (`NodeFacts::comptime_display`) rather than on the display.
- A census before the change (1600 lifted nodes in the corpus, 62 display
  bindings) found no lift wrapping another record, and no checker read of
  the old `NodeFacts::adjustment` slot that ever saw one set, so the
  lift's inner `operation` and those reads went with no replacement.
- MIR's `Node::new` folds the lifted constant onto its operand's handle,
  as it folds `ParamAssert`, carrying the application
  (`Node::lifted_application`). `request_applications` requests a thunk at
  each lifted constant, for its operand, and `value_binder_node` reads a
  raw id's constant as its operand carrying the application
  (`node_binder_value` for a handle). An ordinary operand position still
  computes the lifted expression in place (R2826), and the check still
  lifts about 150 parameter reads it also compiled to a constant (R2827).
- `SemanticAdjustment`, `CheckedExpr::adjustments` and its encoding
  attribute, `NodeFacts::adjustment`, `node_adjustments`, and
  `Node::adjustments` are deleted.
- The `emit-mir` sweep of all 3505 corpus fixtures is byte-identical.
- The package format is `mojito-package 322`.

S5 landed 2026-12-03 (R2784). As built:

- `Node::ty` answers the node's own checked type: an implicit
  operation's result type, as upstream types each op by its result. A use
  folded onto its operand's handle (`Node::new`) keeps that operand's
  type, so a lifted constant's handle answers the constant's own type.
- `Flatten::expr_unconverted` is `Flatten::expr_op`, which lowers the
  node it is given. An implicit node reaching it is an explicit
  `Unsupported`, since its consumer (`expr_with_adjustments`) lowers it.
- A census over the corpus and the bundled library (an env-gated
  `#[track_caller]` log in `Node::ty` and the dispatcher) found 12 of the
  107 `Node::ty` sites ever asked of a type-changing wrapper, and two
  dispatcher callers ever given one. Only the `and`/`or` left operand and
  an augmented subscript's shared source meant the source. The tested
  left operand is `tested_source` (`lower_expr/ctrl.rs`), the value
  upstream's `emitAndOr` tests before converting it, lowered with its own
  operations; the shared source is the expression's core
  (`expr_without_call_value_adjustments`).
- The other facts a wrapper's handle read off its core answer its own
  op since R2828 (2026-12-04): its census found two callers whose answer
  changed, neither one's lowering, and one, the invalidation emitter,
  that means the core and names it.
- The `emit-mir` sweep of all 3505 corpus fixtures is byte-identical.

## Order

- The wrapping slices: C2a first, then C2b, C2c, C2d, and C2f. C2e
  follows C2d.
- The replacing slices: C2i first, then C2h. C2g and C2n follow C2i and
  C2c, since C2c first removes `PointerToPlace`'s and the displays'
  `materialized` fields.
- C2j depends on nothing. C2m follows it, C2k follows it and C2c, and C2l
  follows it and C2i.
- C2o is last, as the chain S1/S2 (R2723) → S3 (R2782) → S4 (R2783) →
  S5 (R2784).
- The two chains touch different lowering entry points (`entry.rs` and
  `calls.rs` for wrapping, `expr_call.rs` and `mlir_op.rs` for
  replacing), so they can interleave.

## Out of scope

- **MIR's ops.** Each slice keeps the MIR it emits. What a MIR op means,
  and any lowering to a smaller core, is Redesign G's.
- **Who evaluates a compile-time value** (Redesign D). C2o turns D's
  results into ops, and it does not change them.
- **`Variant`, the scalars, and the pointer types as library structs.**
  Upstream spells `pop.variant.*` in `Variant`'s body. Mojito's `Variant`
  is `TyKind::Variant`, with compiler-built methods. C2h makes those
  methods ops in the checked tree. Moving them into the library is
  E/G-scale, and is planned with G, beside the scalar kinds (`redesign.md`
  §12 step 4(b)).

## What would stop a slice

- **A shape the new op cannot express.** By the scope rule, the checker
  rejects it explicitly, and `docs/non-goals.md` lists it.
- **A MIR difference.** The acceptance is unchanged MIR. If wrapping
  changes the order MIR evaluates a conversion's source in, the slice
  restores the old order in lowering. It does not keep the adjustment.
- **A reader outside HIR and MIR.** The package encoding, `rewrite_types`,
  and `closure_uses` walk the adjustments today. Each slice moves them to
  the op in the same change, since a fact they lose is a failure the
  slice caused.
