# Bringing Pliron's Ecosystem Closer to MLIR's

**Status:** an assessment recorded 2026-12-24. Nothing here is scheduled. A
project taken up gets its own entry in [`docs/roadmap.md`](roadmap.md).

**Question.** Which projects would bring Pliron's ecosystem closer to parity
with MLIR's, chosen for what they also do for Mojito?

**Answer.** Testing tools and reusable passes. They are where Pliron has the
least, and Mojito has already written a version of most of them. Start with a
standalone FileCheck crate and a `pliron-opt` library, then propose CSE with a
memory-effects interface.

[`docs/pliron-future.md`](pliron-future.md) covers the related question of what
Mojito itself needs from Pliron.

## How this was checked

- Pliron 0.20.0 (released 2026-10-17) and `master` at `c5276ff` (#337), the
  pliron-org repositories, and the open issues, all read on 2026-12-24.
- "Not found" below means absent from `master`'s files and from the
  repositories I looked at. Someone may be building one elsewhere, so search
  again before starting.
- Line counts are of Mojito's files on 2026-12-24, comments included.

## What Pliron has

**In 0.20.0:** derive macros for ops, types, attributes, and formats;
interfaces; a pass manager and an analysis manager; pattern rewriting; dialect
conversion; cloning, across contexts too; structural equality and hashing;
mem2reg, DCE, SCCP, and simplify-cfg; liveness, dominance, the loop tree, and
control dependence.

**On `master`, not yet released:**

| Change | PR |
|---|---|
| Canonicalization pass and `CanonicalizeInterface` | #326 |
| `ParseListener`, for language servers | #324 |
| Function ops in `builtin` | #328 |
| Listing a dialect's ops, types, and attributes | #331 |
| DCE fix for a block argument queued twice | #332 |
| Op and block order analyses | #333, #334 |
| Dialect legality checker | #337 |

**In companion repositories (pliron-org):**

| Repository | Holds |
|---|---|
| `pliron-common-dialects` | `cf`, `index`, `ub`, and an `arith` with only `addi` |
| `pliron-tensor` | Tensor and memref dialects, bufferization |
| `plironnx` | ONNX |
| `pliron-llvm-intrinsics` | LLVM intrinsics |
| `pliron-mlir-interop` | Pliron to MLIR text, for `builtin` and LLVM; the other direction is a stated goal |
| `mlir-pliron-bench` | Benchmarks against MLIR |

## What is missing

| MLIR has | Pliron |
|---|---|
| `mlir-opt`, textual pass pipelines | `llvm-opt` only, for LLVM bitcode |
| FileCheck and lit tests | Not found |
| `mlir-reduce` | Not found |
| CSE, inliner, LICM, SROA, symbol DCE | Not found |
| `MemoryEffectOpInterface` | `SideEffects`, a yes or no answer for DCE |
| Dataflow framework | Not found; liveness and SCCP are separate code |
| ODS/TableGen: builders, type constraints, variadic groups, op docs | Derive macros, which do generate operand, result, and attribute accessors |
| Declarative rewrites (DRR, PDL) | Not found |
| `unrealized_conversion_cast` | Not present |
| Bytecode | Not present; expected from the maintainer |
| Multithreaded passes | Not present; `Context` is single-threaded by design (#224) |
| String symbol names, per-argument locations, uniqued locations, `index` | Not present; Mojito carries stand-ins |

## Projects, in order

### 1. `pliron-opt` and FileCheck

A library for building `mlir-opt`-style tools: named passes, textual
pipelines, and a runner for golden tests.

- **Mojito has:** `tests/filecheck/mod.rs` (442 lines), which handles `CHECK`,
  `-NEXT`, `-SAME`, `-NOT`, `-DAG`, `-LABEL`, `-COUNT`, and regex variables,
  and names nothing of Mojito's. Also `tests/dialect_pass_test.rs` (156 lines)
  and `mojito opt`.
- **Mojito gains:** less test code of its own, and pass tests that can move
  upstream along with a pass.
- **Work:** mostly extraction. The pipeline parser and the pass registry are
  the new design.
- **First step:** move FileCheck into its own crate and have Mojito's tests
  use it. It needs no change to Pliron.

### 2. Generic passes

| Pass | Mojito's file | Lines | What ties it to Mojito |
|---|---|---|---|
| CSE | `cse.rs` | 255 | `lit.try`, `RefType`, the copy ops, and the callee and trivial-type tables |
| Loop-invariant hoisting | `hoist_trivial_invariants.rs` | 288 | `hlcf` region ops, raise edges |
| Dead symbols | `eliminate_dead_symbols.rs` | 413 | `kgen` functions, struct and trait declarations |
| SROA | `sroa.rs` | 690 | `kgen.struct` and `pop` memory ops |
| Inliner | `inlining_utils.rs` | 1,866 | `hlcf` control flow, `kgen` calls |

The files are in `crates/mojito-dialect/src/transforms/`. Mojito's versions
follow upstream Mojo's passes, so a general version replaces the direct uses
of Mojito's ops with interfaces.

- **Mojito gains:** passes maintained and tested by more people, and room to
  drop its own copy where the general one is enough.
- **First step:** CSE, together with project 3. Each later pass needs an
  interface designed first: an inliner interface like MLIR's
  `DialectInlinerInterface`, and a destructurable-memory interface for SROA.

### 3. Memory-effects interface

CSE and hoisting need to know whether an op reads, writes, allocates, or
frees, which `SideEffects` does not say.

- **Mojito has:** `MemoryEffectsInterface` in
  `crates/mojito-dialect/src/effects.rs`, over the `Effects` of the same
  file.
- **First step:** propose it with CSE as its user, not alone. The maintainer
  prefers a concrete need to a general design.

### 4. Test-case reducer

The counterpart of `mlir-reduce`: given a module and a command that fails on
it, find a small module that still fails.

- **Mojito gains:** small reproductions of failures in large modules.
- **Work:** self-contained. It builds on project 1, and on Pliron's cloning
  and verifier. Mojito has no prototype.

### 5. Dataflow framework

The counterpart of MLIR's `DataFlowSolver`: lattices, transfer functions, and
sparse and dense analyses over regions.

- **Mojito gains:** a shared base for `check-lifetimes`, which would be a
  demanding first user.
- **Risk:** the design is harder than anything above, and a framework with one
  user is easy to get wrong. Porting Pliron's own liveness and SCCP to it would
  be the test.

### 6. Definition generator

The counterpart of ODS/TableGen. Issue #42 is open: the maintainer favors
declarative specifications through macros and does not plan TableGen soon.

- **Mojito's position:** roadmap R3291 waits for the Pliron release with
  bytecode, which may change what the derives write. On 2027-01-01 Mojito
  writes out 110 ops, 119 attributes, and 29 types, and registers their
  interfaces by `macro_rules!` tables.
- **What that count showed:** of the 264 places a verifier refuses an op, 180
  state what an ODS constraint states. So type and attribute constraints would
  help more than generated builders
  ([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md), "Definition
  generator").
- **First step:** a small extension of the derive macros, such as operand type
  constraints, discussed on #42.

## Smaller IR gaps

Mojito already works around each of these, so an upstream change would delete
code here. None has been proposed upstream.

| Gap | Mojito's stand-in | Roadmap |
|---|---|---|
| Symbol names are identifiers, not strings | `mojito_symbol` beside `sym_name` | R3158 |
| A block has one location for all its arguments | A fused location per block | R3158 |
| Locations are not uniqued | `#mojito.uniqued_loc` | R3223 |
| No builtin `index` type | `mojito.index` | R3109 |
| An inlined frame carries no line or linkage name | None; native debug information lacks both | R3163 |

Details are in [`docs/pliron-future.md`](pliron-future.md), "Pliron-side
work".

## Bigger bets

- **Cranelift dialect.** Native code without LLVM. Pliron's README says one is
  planned soon, so coordinate first. [`docs/non-goals.md`](non-goals.md) lists
  a Cranelift backend as not planned, and reopens it only for portability,
  build cost, or upstream risk.
- **Parallel passes.** The maintainer prefers splitting and merging contexts to
  sharing one between threads (#224). Cloning across contexts (#309) is a
  first step, and Mojito's per-function passes would be a good test.
- **Filling out `arith`.** Easy and useful to others, but Mojito gains little
  because it uses `pop`.

## Already covered

| Area | By |
|---|---|
| Bytecode | The maintainer; Mojito's R3288 waits on it |
| Language server | `montaglue/pliron-lsp` |
| Python bindings | A volunteer in #336, in a separate repository |
| MLIR export | `pliron-mlir-interop` |
| Tensors and ONNX | `pliron-tensor`, `plironnx` |
| IR inspection and graphs | `montaglue/pliron-inspect`, `AdvH039/pliron-graphviz` |
| Interpreter | `akkaze/plirun` |

An `unrealized_conversion_cast` is on hold instead: it was declined before for
want of a use case (#147), so the proposal waits for a lowering that fails
without it. Mojito has its own cast op meanwhile.

## Documentation

Tutorials are another gap. The `offside` example compiler on the owner's branch
of that name, with five chapters from parser to JIT, already goes some way to
filling it.

## Recommended order

1. FileCheck as a standalone crate, with Mojito's tests on it.
2. The `pliron-opt` library: pass registry, textual pipelines, golden runner.
3. CSE with the memory-effects interface, proposed upstream together.
4. The `offside` tutorial, whenever it is ready. It depends on nothing here.
5. The reducer, or the next pass from project 2, whichever Mojito needs first.
6. The definition generator, once the Pliron release with bytecode is out (R3291).

Mojito depends only on released Pliron versions, so it can use the standalone
crates once they are published, but keeps its own CSE until a Pliron release
carries the general one.
