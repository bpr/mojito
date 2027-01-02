# Pliron as Mojito's Required Compiler IR Framework

## Decision

**NO, as measured on 2026-09-30.** The plan was a conditional GO for option
A, implemented as a gated migration rather than a rewrite. The condition
failed: the Stage A1 vertical slice passes and converts the whole decision
corpus, but its shadow exceeds the compile-time budget on the predeclared
stress row, 1.62 times against a limit of 1.20
([`docs/notes/pliron-a1.md`](notes/pliron-a1.md),
[`docs/non-goals.md`](non-goals.md)). The rest of this document is the plan
as it stood, kept for the conditions that would reopen it.

**Reopened, 2026-11-09 and 2026-12-11.** The investigation reopened once
the architecture was largely Mojo-shaped
([`docs/pliron-future.md`](pliron-future.md), "Direction"), and the
condition that failed no longer holds: with one `operation_hash` in place
of the per-compile canonical-text round trip, A1's focused lane passes
(Gate ×64 1.09, `stdlib_heavy` 1.02;
[`docs/notes/pliron-a1.md`](notes/pliron-a1.md), "Focused lane rerun"). The
NO above stands for this plan as written, which starts below
`CheckedProgram` at concrete MIR; the reopened work starts instead with
step 2 of `docs/pliron-future.md`, upstream-shaped dialects over generic
MIR ([`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md)), and this plan's
stages return as that document's step 5.

**Scheduled, 2026-12-17 (R3218).** Steps 2 and 3 of that document built the
dialects and a lowering from them to LLVM. Stages A2 to A7 below
`CheckedProgram` are replaced by W1 to W5 ("Staged migration"), which add the
parametric layer A2 to A7 lacked and use upstream's dialects in place of
`mojito.semantic`, `mojito.core`, and `mojito.abi`. Their slices are the
roadmap's `waist` track (W1 to W3), `waist-w4a` to `waist-w4d` (W4), and
`waist-w5` (W5). W6 to W10, filed by R3287 (2026-12-24), go on above `lit`, in
`waist-w6a` to `waist-w10b`. The three questions that plan had to answer:

| Question | Answer |
|---|---|
| Which stage ends the import from MIR? | **W1.** At R3250 (W1.26) the elaborator hands the lowering `kgen.func` ops and no concrete body is imported. Generators are still imported, once per template, until W4 builds them from the checked program. |
| Is exit criterion 3 of `docs/notes/dialect-lowering.md` judged before that? | **No.** R3251 (W1.27) recorded it after: 1.60 to 1.65 in time, under in heap, and the whole paths under in both. The owner made it a measurement, not a gate (2026-12-18); R3328 (landed: placing for the lowering at 0.048) is an optimization, and R3329 found the rest not worth fixing. |
| Which stages need a Pliron bytecode, step 4? | **W5 alone.** Step 4 therefore runs after W4. |

Pliron is capable enough to become Mojito's required IR framework
below `CheckedProgram` for Mojito's current, CPU-first scope. It is not an MLIR
replacement in ecosystem breadth, optimizer inventory, target coverage, tooling,
or organizational maturity, and it cannot give Mojito Mojo's heterogeneous
compiler stack merely by occupying the same architectural position.

The target architecture is upstream's pipeline below a kept `CheckedProgram`:

```text
source -> parse/link/elaborate/check -> CheckedProgram
                                      |
                                      v
              kgen.generator holding lit, hlcf, kgen, and pop ops
                                      |
                  ownership, drop elaboration, lower-lit
                                      |
                                      v
                 kgen.generator holding no lit ownership op
                                      |
                       pre-elaboration pipeline
                                      |
                       elaborator (region clone) <--> register VM
                                      |               (compile time)
                                      v
                    concrete kgen.func: hlcf, kgen, pop
                                      |
                      post-elaboration pipeline
                          /                        \
                 register VM (run)        LowerToLLVMPipeline
                                                    |
                                                    v
                                          Pliron LLVM dialect
                                                    |
                                                    v
                                     LLVM IR / object / executable
```

`CheckedProgram` remains the language-semantic handoff until W9. Pliron becomes
the required representation framework below that boundary. The register VM remains
the executable oracle, but it eventually loads verified `kgen.func` ops rather
than a parallel Rust MIR object model. Ownership and drop elaboration remain
Mojito passes; moving their IR storage into Pliron does not move their language
policy into Pliron.

The current textual `.mir` contract is preserved through migration and then
versioned into the canonical textual form of the dialects. Existing artifacts
continue to load through a compatibility parser. This stage is not
Mojo's reported parser-direct-to-MLIR frontend: Mojito retains its AST,
`CheckedProgram`, and explicit semantic checks, which are useful correctness
boundaries and are not what W1 to W5 are for. W6 to W10 close that part of the
distance to Mojo, all but the statement tree, whose plan is W10.12.

## What “like Mojo” does and does not mean

Public Modular material says Mojo is built around MLIR, lowers through layered
dialects, exposes MLIR types/attributes/operations/regions to source programs,
and uses LLVM-level and other MLIR code-generation backends. It also reports a
parser-direct-to-MLIR architecture. Those facts establish MLIR as both Mojo's
compiler substrate and an exposed language extension surface.

For Mojito, tight coupling should mean:

- all post-check IR is Pliron-owned operations, regions, blocks, SSA values,
  attributes, types, symbols, locations, and interfaces;
- Mojito optimizations and analyses are Pliron passes with normal invalidation;
- language-specific levels are explicit dialects with total verified lowering;
- the VM, native lowering, printer, inspector, and future backends consume the
  same Pliron IR rather than parallel representations;
- native LLVM translation is only the final target-specific portion.

It should not initially mean:

- exposing arbitrary Pliron syntax in Mojo source;
- removing `CheckedProgram`, the VM, or source-level semantic checks;
- depending on LLVM for checking, VM execution, `.mir` parsing, or IR tests;
- claiming MLIR's accelerator ecosystem, transform dialect, bufferization,
  affine/polyhedral stack, vector lowering, or target breadth within this
  plan — GPU is a stretch goal pursued on its own schedule, not something
  this pivot delivers;
- reproducing every MLIR abstraction before Mojito has a concrete consumer.

## Evidence and evaluated pins

This assessment was written against the crates.io pin of its day:

- `pliron = 0.17.0`, released 2026-08-07;
- `pliron-llvm = 0.17.0`;
- `llvm-sys = 221.0.1`, requiring LLVM 22 (locally 22.1.8);
- Rust 1.96.1; Apache-2.0 licensing.

The repository has since moved to a git pin, and the A1 slice was built on
it (2026-09-27):

- `pliron` and `pliron-llvm` at `477e6b0edb18b29df4cf7b90f0f468dc8a872f22`;
- `llvm-sys = 231`, requiring LLVM 23.1 (locally 23.1.0);
- Rust 1.96.1.

Since 2026-10-17 the dependency is the crates.io release `pliron`/`pliron-llvm`
`0.20.0` (same `llvm-sys 231`); a git pin is for testing an unreleased fix
only.

The 2026-08-18 Stage 0 audit records 609 upstream commits, active maintenance,
frequent breaking 0.x releases, a strong single-maintainer concentration, no
changelog, and incomplete generated documentation for `pliron-llvm`. Before the
first migration stage, refresh this pin record against upstream head and run a
0.17-to-current upgrade rehearsal. Do not begin the cutover on an unevaluated
moving branch.

Current evidence is materially stronger than a toy demonstration:

- Pliron provides extensible operations, types, attributes, interfaces,
  canonical parsing/printing, regions, blocks, block arguments, SSA def-use,
  verification, diagnostics/locations, rewrite infrastructure, dialect
  conversion, dominance/liveness, mem2reg, DCE, pass composition, and analysis
  invalidation.
- `pliron-llvm` provides an incomplete but practical LLVM dialect, conversion
  to LLVM IR, bitcode export, and ORC LLJIT integration. Its own `llvm-opt`
  tests compile bzip2 and Lua.
- Mojito already lowers substantial verified MIR directly to the LLVM dialect,
  runs mem2reg/DCE, emits LLVM IR/bitcode/objects/executables, and differentially
  checks semantics against the VM.
- Pliron's Kaleidoscope example is useful tutorial evidence, not a maturity
  argument by itself.
- CUDA Oxide is the most relevant external architecture: Rust MIR lowers to a
  custom Pliron MIR dialect, then to LLVM/NVVM and PTX. It is active but labels
  itself experimental/alpha; it validates architectural feasibility, not
  production stability.
- CubeCL is a production-oriented multi-backend project, but its present public
  architecture is not evidence that its main compiler is centered on Pliron.
  `pliron-spirv` and contributor overlap show ecosystem interest only.

## Pliron versus MLIR

| Dimension | Pliron 0.17 | MLIR | Consequence for Mojito |
|---|---|---|---|
| Core IR | Rust-native operations, attributes, types, regions, blocks, SSA, interfaces | Mature C++ implementation of the same broad extensible model | Pliron is sufficient for Mojito's post-check IR shape. |
| Definitions | Rust proc macros and declarative definitions | ODS/TableGen, generated builders/verifiers/docs, declarative rewrites | Pliron is pleasant for Rust integration but has less generation and tooling depth; `docs/pliron-future.md` §Defining the dialects lists the gaps. |
| Conversion | Pattern/rewrite and dialect conversion exist | Full/partial/analysis conversion, legality targets, type conversion and materialization | Mojito must add a strict legality layer and likely upstream it. |
| Passes/analysis | Composable passes, cached analyses, invalidation, dominance and liveness | Large mature pass/analysis ecosystem, instrumentation, threading, reproducer tooling | Framework fit is good; ready-made optimization leverage is much smaller. |
| Dialects | Core/builtin, LLVM, and a small external ecosystem | Extensive standard and target dialect catalog | Mojito must own `mojito.*` and most progressive lowering levels. |
| Layout/target modeling | No MLIR-equivalent general data-layout framework in the audited release | DLTI and type/op/dialect data-layout interfaces | Keep `native::layout` authoritative initially; upstream only generic hooks with proven need. |
| Diagnostics/tools | Located errors and canonical text; limited surrounding tools | Mature diagnostics, `mlir-opt`, bytecode, LSP/editor support, pass pipelines and reproducers | Mojito must build inspection, pass-pipeline, and reducer quality itself. |
| Native code | Through `pliron-llvm` and native LLVM libraries | Through LLVM dialect/export and the LLVM stack | Neither is a pure-Rust machine-code toolchain. |
| Stability | Active 0.x project, breaking monthly minors, concentrated maintenance | Large LLVM project with scheduled releases and broad maintainership | Required use demands an adapter boundary, exact pins, upgrade rehearsals, and fork budget. |
| Heterogeneous scope | Promising custom-dialect substrate; limited standard target stack | Proven CPU/GPU/accelerator compiler ecosystem | Pliron fits Mojito's current CPU scope, not Mojo's full hardware ambition today. |

The central distinction is important: `pliron` core is a Rust IR framework and
can remain usable in VM-only builds without LLVM. `pliron-llvm` depends on
`llvm-sys` and native LLVM 22. It reduces C++ API/binding friction; it does not
remove LLVM libraries, LLVM version coupling, platform packaging, or link-time
cost. Runnable native code still requires installed or distributed LLVM
components (or an external tool such as Clang for the current executable path).

## Comparison with direct LLVM and Melior

| Choice | Engineering friction | Extensibility/middle end | Native dependency | Maturity | Long-term fit |
|---|---|---|---|---|---|
| Pliron + `pliron-llvm` | Idiomatic Rust for IR and passes; LLVM isolated late | Strong framework, small ecosystem; Mojito owns most dialects/passes | LLVM still required for native output | Young, concentrated maintenance | Best fit if Mojito accepts framework ownership and contributes upstream. |
| MLIR via Melior | Rust wrapper plus MLIR C API, CMake/package/version friction | Full MLIR concepts and dialect ecosystem where exposed | MLIR and LLVM native libraries | MLIR mature; binding surface adds its own churn | Best if accelerator ecosystem becomes more important than Rust-native development. |
| LLVM via Inkwell | Direct and comparatively simple CPU code generation | No natural multi-level language IR; custom middle end remains Mojito's | LLVM native libraries | LLVM mature; binding/version coupling remains | Best shortest path to CPU code, poor match for the requested architectural role. |
| Cranelift | Excellent Rust integration and straightforward machine code | Backend, not a multi-level extensible IR framework | No LLVM | Mature CPU backend | Strong fallback for dependable CPU codegen, not a substitute for MLIR's role. |

## Capability fit

| Mojito family | Pliron representation | Required Mojito work |
|---|---|---|
| Functions/modules/symbols | module/function-like ops, regions, symbol attributes | Define visibility, linkage, declaration/body and symbol-table invariants. |
| CFG/terminators | blocks, block arguments, successors, branch/return ops | Normalize structured `Try`; verify successor signatures and cleanup state. |
| Registers/SSA | SSA results and block arguments | Eliminate register-number maps; preserve stable debug IDs only as attributes. |
| Variables/places | explicit slot/address ops plus typed projection ops | Keep place identity until ownership/drop passes finish; lower later to addresses/GEPs. |
| Scalar/literal ops | `pop` and `kgen` ops, then LLVM scalar ops | Preserve exact literal and wrapping/trapping semantics before target lowering. |
| Struct/tuple/variant | nominal Mojito types and aggregate ops | Keep nominal identity and lifecycle interfaces; the type converter of `lower-kgen-to-llvm` gives the layout. |
| Calls/generics | symbol calls plus explicit application attributes | The elaborator clones generator regions (W1); call binding remains pre-IR policy. |
| Methods/traits | checked exact symbol plus receiver metadata | No dynamic language re-resolution; devirtualization/retargeting is explicit conversion. |
| References/pointers | distinct checked reference/place types, later ABI pointers | Origins remain analysis attributes until verification; erase only at ABI lowering. |
| Ownership/moves | use/copy/move/consume/drop ops and ownership interfaces | Port analyses and drop elaboration; do not encode these initially as LLVM memory ops. |
| Exceptions/`try` | structured `lit.try` regions | `lower-control-flow` lowers them to an explicit outcome CFG; preserve `finally` precedence. |
| Closures/callables | environment types, closure construction and indirect-call ops | Closure conversion and thunk generation in Mojito passes. |
| Iteration/collections | semantic protocol/call/subscript ops | Specialize/devirtualize, then lower through ordinary calls/runtime operations. |
| SIMD | target-independent shaped/vector type and semantic ops | Scalar fallback first; vector lowering needs a Mojito dialect or upstream vector support. |
| Runtime ABI | `llvm` calls, outcomes, strings and allocation types, written by `lower-kgen-to-llvm` | Keep `native::{layout,rt_abi,target,mangle}` as normative Rust policy exposed to passes. |
| Debug/source provenance | Pliron locations plus stable source/node attributes | Define lossless round-trip rules and test every conversion. |

## Dialect design

The dialects are upstream's, in `crates/mojito-dialect`, with a `mojito`
dialect for each MIR form no upstream op names
([`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md), §Gaps). They take the
place of the three this plan first drew:

| First drawn | Now | Why |
|---|---|---|
| `mojito.semantic` | `lit`, beside `hlcf`, `kgen`, and `pop` | Upstream's parser output mixes the four. W3 and W4 add the ownership ops `lit` still lacks. |
| missing: the parametric layer | `kgen`: `kgen.generator`, parameter-expression attributes, and `hlcf.comptime` ops | It is what A2 to A7 lacked. |
| `mojito.core` | a concrete `kgen.func` holding `hlcf`, `kgen`, and `pop` ops | Upstream has no separate concrete dialect. It stays structured, where `mojito.core` was a CFG. |
| `mojito.abi` | none | Upstream goes from `kgen` and `pop` to `llvm` directly. Step 3's passes do, by `mojito_dialect::layout`. |

A stage is defined by which ops are legal in it, not by a dialect of its own:
no ownership op after `lower-lit`, no `kgen.generator` after elaboration, and
only `llvm` at the end. The check between stages says so, as upstream's
conversion targets do.

Avoid a dialect per frontend phase. Add a level only when it gives a verifier,
analysis, optimization, or multiple lowering paths a stable contract.

## Staged migration

### Stage A0 — refresh and harden Pliron

- Re-audit current upstream and pin one release/revision.
- Add an internal `ir_framework` adapter module so proc macros, context/pointer
  types, pass APIs, and diagnostic conversion do not leak through all compiler
  modules.
- Prototype strict conversion legality, type conversion, pass-pipeline parsing,
  canonical round trips, and crash-free invalid-IR diagnostics.
- Upstream legality/round-trip fixes where generally useful.
- Exit: one upgrade rehearsal, no broad fork, Linux LLVM and core-only gates
  reproducible, and a written two-person-or-bus-factor maintenance response.
- Roll back to option B if this requires a broad fork or upstream churn consumes
  more maintenance than the native backend itself.

### Stage A1 — shadow `mojito.core` dialect (done; rejected, then reopened)

- Define types, attributes, locations, function/module, scalar, CFG, call,
  variable/place, and lifecycle operations with verifiers and textual syntax.
- Carry the landed canonical parameter attributes
  (`docs/notes/param-expr-attributes.md`) on instantiated `mojito.core` types:
  `#[pliron_attr]` wrappers over a `uniqued_any` payload, with independent
  tests for symbolic construction, substitution, identity, cross-context
  cloning, and canonical text. A1's executable core is monomorphic, so it
  holds no unresolved generic body.
- Translate current verified MIR to `mojito.core` and back in tests only.
- Run byte/semantic differential checks: old MIR → VM versus MIR → core → MIR → VM.
- Measure construction time, verification time, memory, and text size.
- Exit: all canonical MIR fixtures round-trip semantically, every malformed op
  fails diagnostically, and overhead stays under an agreed budget (initially
  20% compile time and 30% peak memory on the corpus).
- This stage lands with Pliron optional.
- **Result, 2026-09-27.** The vertical slice is built and passes
  ([`docs/notes/pliron-a1.md`](notes/pliron-a1.md)). A passing slice is not
  this stage's exit.
- **Result, 2026-09-30.** All 893 inputs of the decision corpus convert.
  The overhead budget fails: Gate ×64 compiles 1.62 times as slowly and
  `stdlib_heavy` 1.45 times, and the canonical text round trip is 79 to 85%
  of the added time. Peak memory is unchanged. The stage's exit is not
  met.
- The slice took the adapter route: core is exported to verified MIR, and
  both backends run that. It says nothing about the speed of a VM that walks
  core operations.

### Stages W1 to W10

A2 to A7 planned one switch to a monomorphic core. W1 to W5 replace them,
from the back of the pipeline to the front. W6 to W10 close what W4 leaves
above `lit` (R3287, planned 2026-12-24).

| Stage | What it does | Replaces | Needs bytecode |
|---|---|---|---|
| W1 | The post-elaboration passes, the elaborator, and the VM's loader run on `kgen.func` | A2, A4, A5, and part of A6 | no |
| W2 | The pre-elaboration pipeline runs on `kgen.generator` | the rest of A6, and the missing parametric layer | no |
| W3 | Ownership, drop elaboration, and `lower-lit` run on `lit` | A3 | no |
| W4 | The checked program lowers straight to `lit`, and MIR is retired | A7 | no |
| W5 | Packages hold a `lit.package` | none | **yes** |
| W6 | The passes, the elaborator, the VM, and the LLVM lowering read dialect types, not `Ty` | none | no |
| W7 | The check types with the dialects' types, and `Ty` is deleted | none | no |
| W8 | A body is final when its check ends | none | no |
| W9 | The check emits: bodies, statements, then expressions | none | from W9.18 on |
| W10 | Declarations are ops, resolved on demand | none | yes, after W9 |

#### Decisions

1. **The seam moves up from the back.**
   - The last pass is ported first, and the import moves above each one as it
     lands. The dialect path stays whole after every slice, so its object
     files can be compared with the MIR path's.
   - Starting behind the elaborator would leave the path broken until the
     last pass landed.
   - The seam is a place in both concrete pipelines, the optimizing one and
     `MANDATORY_PIPELINE`, which runs with the pre-elaboration passes off.
2. **Ported passes live in `crates/mojito-dialect/src/transforms/`**, beside
   `reconcile_unrealized_casts`. That needs no new crate edge. One pass serves
   `kgen.generator` and `kgen.func`, as upstream nests one set of function
   passes on `GeneratorOp` before elaboration and on `FuncOp` after it
   (`lib/Compiler/Pipeline/Pipeline.cpp`).
3. **Each ported pass has two oracles.** Its cases under `tests/mir_passes`
   hold for import, pass, and export, and its output over the chosen fixtures
   exports to the MIR pass's.
4. **The elaborator clones generator regions**, as upstream's does
   (`lib/Elaborator/Elaborator.cpp`: a new `kgen.func`, then `cloneInto`, then
   a rewrite of the parameter uses).
   - Having `mono` emit ops through the import's builders is rejected. It
     would move the import and not end it.
   - Importing earlier saves nothing by itself. `trait_defaults` ×16 has 1,271
     generators (54,200 instructions, 171 ms to import), 1,905 raw instances
     (178,802, 191 ms), and 430 final functions (162,565).
   - What `mono` decides without reading a body is shared by both.
5. **Exit criterion 3 is a measurement, not a gate** (the owner's decision,
   2026-12-18). Its limits, 1.20 in time and 1.30 in heap, were chosen, not
   derived. R3251 (W1.27) records it, and a cost it finds is an optimization
   entry, never a Depends of a structural slice. Only a slowdown of several
   times stops a stage. Step 3 closes on its other criteria.
6. **Two new crate edges, approved by the owner on 2026-12-17**, as `AGENTS.md`
   asks of a new one: `mojito-native` to `mojito-dialect` (R3241, W1.17) and
   `mojito-vm` to `mojito-dialect` (R3252, W1.28). Both point up the crate list,
   so the DAG allows them. Both were optional, behind a `dialect` feature,
   until R3256 (W1.32) made them required (2026-12-19).
7. **R3256 (W1.32) is the commitment point**, where A4 was, approved by the
   owner on 2026-12-18. It made `pliron` a required dependency, and never
   LLVM, when it landed on 2026-12-19. Until then MIR was the waist.
8. **Nothing found in the code stands in the way of starting.** All 2,086
   `assets/ok` fixtures that elaborate already import from the elaborator's
   raw output, and 2,084 of them round-trip (2026-12-17).
9. **A new crate, `mojito-emit`, holds the emitter** (R3277, W4.2), as
   upstream's `IREmitter` is a library apart from the dialects it builds.
   It sits directly above `mojito-dialect` and depends on `mojito-ast`,
   `mojito-checked`, `mojito-common`, `mojito-symbol`,
   `mojito-types`, `mojito-dialect`, and `pliron`, every edge pointing up the crate list, and never on `mojito-mir`, so the rule
   that it builds no MIR instruction is Cargo's. The root depends on it.
10. **The check moves above the dialects** (W7), as upstream's `MojoParser`
    is built on them. `mojito-checked` and `mojito-hir` move with the checker,
    since a checked fact must hold a dialect's type. No crate from the dialects
    to the backends depends on the checker, so there is no cycle.
    - Defining the types in `mojito-types`, on `pliron` alone, would avoid the
      move. It is rejected, since it puts the dialects' types outside the
      dialects.
    - **The owner approved these edges on 2026-12-25**, as decision 6's were:
      `mojito-dialect` to `mojito-native-core` (W6.24), `mojito-checker` to
      `mojito-dialect` and `pliron` (W7.1), `mojito-checked` to
      `mojito-dialect` (W7.2), `mojito-comptime` to `mojito-dialect` (W7.19),
      and `mojito-checker` to `mojito-emit` (W9.1f).
11. **The seam still moves up from the back** in W6 and W7. W6 ends the exports
    before W7 touches the checker. Starting with the checker would leave every
    reader below converting back.
    - `mojito-ir`'s modules move into the dialects before any is ported
      (W6.2). They read each other in cycles, and a crate below the dialects
      cannot read what has moved above it.
    - The rules are ported before the passes and verifiers that ask them
      (W6.9 to W6.14, then W6.15 to W6.18), or each asker would export again.
12. **Two copies of the folds and of the type predicates exist** from W6.5 to
    W7.21, the check's over `Ty` and the dialects'. A fix goes in both, and
    each port is compared with the original over the corpus. W7.21 deleted the
    old copy on 2026-12-29, and one form is left of each.
    - What names no form of a parameter is shared, not copied: the integer
      domains (`param_expr::domain`), the scalar arithmetic
      (`param_expr::fold`), and the walk that compares two nodes
      (`param_expr::order::compare`), which each form opens for itself.
13. **A checked node becomes final before it becomes an op.** W9.9 to W9.16 make
    every expression final while nodes remain, a family at a time. Emitting a
    family at a time is rejected: an emitted call's ops would come before
    those of an operand not yet emitted, which changes evaluation order.
14. **W6 to W10 record their cost and are not gated on it**, as in decision 5.

"Goldens" in the tables are the cases under `tests/mir_passes`. Every slice
that moves the import also leaves the object files unchanged: byte-identical
at `O0` from both native paths over the chosen fixtures.

#### W1: the elaborator hands the lowering `kgen.func` ops

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W1.1 | R3225 (landed 2026-12-17) | Small programs' fixed cost: export each type once and of a declaration what the lowering reads, then the next costs a profile named. | The sampled fixtures sum to 1.13 less the import, of at most 1.15. | none |
| W1.2 | R3226 (landed 2026-12-17) | The seam: split `concrete_mir`, add the `transforms` registry and golden harness, and port `eliminate-dead-symbols`, the source-location resolution, and the translation check. | Import above the last `eliminate-dead-symbols`. The two source-location fixtures round-trip. | none |
| W1.2b | R3292 (landed 2026-12-17) | `dead-argument-elimination`, with upstream's one survey of the call graph. | New goldens after upstream's. Import above it. | W1.2 |
| W1.3 | R3227 (landed 2026-12-17) | `cse`. | 9 goldens. Import above the last `cse`. | W1.2b |
| W1.4 | R3228 (landed 2026-12-17) | `canonicalize`'s folds of single ops. | 36 of 73 goldens. The 37 that need a region fold are listed by name. | W1.3 |
| W1.5 | R3229 (landed 2026-12-17) | `canonicalize`'s folds of regions. | All 73 goldens. Import above the last `canonicalize`. | W1.4 |
| W1.6 | R3230 (landed 2026-12-17) | `sccp`. | 22 goldens. Import above `sccp`. | W1.5 |
| W1.7 | R3231 (landed 2026-12-17) | `mem-2-reg`. | 36 goldens. Import above the last `mem-2-reg`. | W1.6 |
| W1.8 | R3232 (landed 2026-12-17) | `sroa`. | 25 goldens. Import directly behind `automatic-inline`. | W1.7 |
| W1.9 | R3233 (landed 2026-12-17) | `simplify-cf` and `hoist-trivial-invariants`. | 13 and 4 goldens. | W1.8 |
| W1.10 | R3234 (landed 2026-12-17) | `stack-reuse`. | 12 goldens. | W1.8 |
| W1.11 | R3235 (landed 2026-12-17) | The inliner's cost over a `kgen.func`, sharing its pricing rule with MIR's. | Each function of 14 fixtures costs what it costs on MIR. 12 of the 13 `automatic-inline` goldens import and price alike; the 13th is generic. | W1.2 |
| W1.11b | R3303 (landed 2026-12-17) | The call graph's bottom-up walk, upstream's `inlineRegion` for a straight-line callee, and `automatic-inline` with its nested pipeline. MIR's concrete splice takes direct calls only. Landed as the shared walk (`mir::call_graph`), `inline_region`, and `automatic-inline` over `kgen.func`; MIR's concrete splice also settles registers before each nested pass. | Every golden but those whose splice needs a region, an early return, or an error edge, which are listed by name. 8 of the 12 goldens match, and 4 are listed for W1.12. | W1.11 |
| W1.12 | R3236 (landed 2026-12-17) | Its splice of regions, early returns, and raising callees. Landed as upstream's whole `inlineRegion` in `inlining_utils` (nested clones, every return a break, the unreachable fall-off) with MIR's raise rule (error region in place, else the flag carried); MIR's automatic splice keeps a raising callee's call that has no edge, as the dialects' does. | Every `automatic-inline` golden is spliced alike, 7 new ones included, with no list left. | W1.11b |
| W1.13 | R3237 (landed 2026-12-17) | `always-inline`, the import above the inliner, and the heap record. Landed as `automatic-inline` at upstream's `-O0` on both copies, MIR's mandatory splice made upstream's, and each `kgen.call` imported for the lowering keeping its own site. | The 7 new `always-inline` goldens and the 21 `automatic-inline` ones match through the dialects. Import above it. Machine code unchanged over 303 programs; 37 differed in DWARF line rows, which R3311 fixed in `with` and `try` bodies and left to R3161 elsewhere. The ×16 heap is recorded. | W1.12 |
| W1.14 | R3238 (landed 2026-12-18) | `lower-arg-conventions` and the symbol passes before it. `lower-memory` is shown to change nothing there. Landed as `lower-arg-conventions` over `kgen.func`, picking by MIR's rule, with the import directly behind `lower-memory`. `lower-memory` does change bodies there, by its entry-register rebind, which W1.14c ports. The 1 `eliminate-dead-symbols` golden is the run over generators, which W2.2 owns. | The 13 `lower-arg-conventions` goldens, rewritten on `!kgen.simd` lanes as concrete programs. Machine code unchanged over the sampled programs. | W1.13 |
| W1.14b | R3312 (landed 2026-12-18) | `eliminate-duplicate-functions`. Landed as the pass over `kgen.func`, comparing bodies by `region_eq` and rewriting the references MIR's `replace_symbol_uses` reaches; the import does not move. | 2 goldens, rewritten on `!kgen.simd` lanes, and a recursive pair. | none |
| W1.14c | R3313 (landed 2026-12-18) | `lower-memory`'s entry-register rebind, behind `lower-arg-conventions` in both copies. Landed as `lower-arg-conventions`' callee half, upstream's `lowerFuncOp` (`applyPointerTransform`, `applyValueTransform`), not `LowerCallingConventions`, which never retypes an argument; it runs before the caller half in both copies and in each compile-time fragment. Both copies of `eliminate-duplicate-functions` compare bodies up to the numbering of their values, as MLIR's region equivalence does. | Import directly behind the elaborator's `lower-memory`. Machine code unchanged over the sampled programs. | W1.14b |
| W1.15 | R3239 (landed 2026-12-18) | An op for `ScalarCast`, upstream's `pop.cast`, which a symbolic `Scalar` test keeps in 4 library bodies. Landed instead as upstream's inlined `SIMD.__bool__` (`pop.cmp ne` against `Self(0)`, the zero a `literal.materialize` at the symbolic storage), which `lower-lit` writes, so no library body keeps the op and it needs none. | The 4 bodies round-trip. | none |
| W1.16 | R3240 (landed 2026-12-18) | Import a package body into a built module on demand. Landed as `import::GeneratorModule`, whose `materialize` imports a package body at the module's end on first reach, carrying the package's declaration. The 15 were `_REMOVED_ARG` clones read without the declaration their finish registered; with it, all 2,451 bodies of `hello_world`'s package import beside their reach, verify, and export to the same text. | The 15 bodies that fail alone import beside their callees, or each is explained. | W1.15 |
| W1.17 | R3241 (landed 2026-12-18) | The elaborator's scaffold: worklist, instance keys, region clone, direct calls. Every other construct is refused by name. Adds the edge `mojito-native -> mojito-dialect`. Landed as `native::elaborate` behind `mojito-native`'s `dialect` feature, sharing `mono`'s worklist, keys, names, and call binding through `mono/seam.rs`; a refused instance is dropped with its callers, and a census sees past it. | Programs with no parameters match `mono`. A census of refusals corrects W1.18 to W1.25. Every accepted instance of the corpus exports to `mono`'s text, and the census below is written. | W1.16 |
| W1.18 | R3242 (landed 2026-12-18) | Parametric instances, and parameter uses in types, attributes, and constants. Moves the elaboration onto `mono`'s deep stack. Landed as upstream's `processOp` dispatch over each cloned op: every value type, a `kgen.param_constant` (retyped by its value), a `kgen.param_assert` (erased when it holds, the instance's `constraint failed` when not), a call's facts, a lane mask, a `pointer_convert` re-picked, and every other attribute, each closed by `mono`'s own code through `mono/seam.rs`. A closing that would run an application holds it (`Specializer::holding_applications`) and the use is refused for W1.22; nothing runs. The build, `Context` included, runs on `mono::on_elaborator_stack`. Straight-line asserts moved here from W1.20. | The instances of generic functions over scalars match `mono`, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.17 |
| W1.19 | R3243 (landed 2026-12-18) | Struct instances and their lifecycle members. Landed as: each accepted instance seeds `mono`'s struct discovery with its value types, and the module declares `mono`'s struct instances in place of its templates (`GeneratorModule::declare_structs`); the lifecycle members a body demands are demanded from the summary `mono` takes; each `mojito.value_copy`, `value_move`, and `drop_reg` becomes the call of the member `mono` names, a forward, or an erasure (`transforms::lifecycle_calls`), and a `kgen.variant_create` names its constructor; a call of an instance passing its result in a slot passes one (`lower_arg_conventions::pass_result_slot`). An array index, a variant index, and a source location's inline count close at the instance too. `mono` now trims its register count after retiring a forwarded register. | `collections_many` has no such refusal, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.18 |
| W1.19b | R3315 (landed 2026-12-18) | A reflected name list read whole at an `Array`: build the list-literal initializer's call in place of the constant. Landed as: `mono` builds the construction (`Specializer::construct_constant`, over `array_display_construction`) over registers past the instance's own, binds each of its calls through `bind_direct_call` and demands its instance, and the elaborator imports its ops in the constant's place once the walk ends (`GeneratorModule::import_ops`). | No `reflected-name-list` refusal is left, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.19 |
| W1.20 | R3244 (landed 2026-12-18) | Compile-time control flow, closed or symbolic. Landed for `comptime if` as upstream's `processComptimeIfOp`: the walk decides each one it reaches by `mono`'s own test (`Specializer::decide_comptime_if`), walks the taken arm, and splices it where the op stood (`replace_with_region`); an arm that leaves ends the block, whose dead tail's assertions are decided first, as `mono`'s `tail_asserts` judges them. A condition only running decides is refused for W1.22. Every `comptime for` steps its iterator by running applications, so it moved to W1.20b. | The probe instances of symbolic `comptime if`s match `mono`, no `comptime if` is refused but for an application, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.18 |
| W1.20b | R3317 (landed 2026-12-18) | `comptime for`, unrolled as `processComptimeForOp` and folded as `simplifyParamForLoop`: each iteration's clone walked under its bindings, its registers named as `mono` mints them. Landed in `native/elaborate/unroll.rs`: the header's iterators step on `mono`'s trip (`Specializer::comptime_for_iterators`), each iteration clones the body into a loop under the outer `PARAM_FOR_OUTER` loop with its `has_next` arm taken and its exits retargeted, and its values, constructions, and results are named in `mono`'s order (`export::defined_values`). No corpus loop unrolls yet: every header reaches a W1.21 construct, so each is refused as `application-refused` until R3245. | No `comptime-for` refusal is left, and every accepted instance of the corpus exports to `mono`'s text. | W1.20, W1.22 |
| W1.21 | R3245 (landed 2026-12-18) | `rebind`, judged and erased as upstream's `processRebindOp` does, by `mono`'s rules (`discharge_rebinds`). Landed as `mojito_dialect::transforms::rebinds`, which the elaborator runs once an instance's walk ends, before its own constructions are minted: every rebind judged in body order by `Specializer::rebind_types_agree` (a mismatch fails the run with `rebind_mismatch`), an address or reference whose pointees `LowerLIT` types apart bitcast, every other rebind an alias, a chain root only its rebinds read retyped to the type it is read at (a `kgen.param_constant` root's value and a retyped entry argument's `kgen.func` type with it, as the import of `mono`'s output types them), and a retyped `kgen.struct_create` passing each element reference as its pointer. A rebind of a shared constant and a retyped root a `pop.load` reads are refused by name, owned by `none`; no corpus program reaches either. `pop.select` over structs is an ordinary op, and `call-param-register`, which no corpus program reaches, is owned by `none`. The rest of the slice is split by the point in `mono`'s pipeline where each mechanism mints its registers: W1.21b, W1.21c, W1.21d. | No `rebind` refusal is left, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.19 |
| W1.21b | R3320 (landed 2026-12-18) | Witness and method calls with a receiver, and operators on structs: `witness_calls_as_method_calls`, then `rewrite_blocks`' `MethodCall`, `BinOp`, and `UnOp` arms. Landed in `native/elaborate/method_calls.rs`: each `kgen.call_param` with a receiver, `mojito.call_method`, and operator on a struct is bound where the walk reaches it, through the resolver both copies share (`mono/method_call.rs`, `Specializer::resolve_method_call`), and made the `kgen.call` of its member as upstream's `concretizeCallee` makes it (`mojito_dialect::transforms::method_calls`). A builtin receiver's `copy()` becomes its read or value copy, a `def(...)` bound's `__call__` the direct call of its callee, and a result adapter keeping the member's reference is read and copied once the instance's constructions are minted. A shape no corpus program reaches is refused as `method-call-shape`, owned by `none`. | No `call-witness`, `call-method`, or `operator-on-struct` refusal is left; destroy and initializer witnesses are refused by name, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.21 |
| W1.21c | R3321 (landed 2026-12-18) | Destroy witnesses, refused as `destroy-witness`: `fold_destroy_witnesses` at template time, then `lower_instance_consumes`. Every `comptime for` header's `paramfor_has_next` waits on it. Landed as: the elaborator mints each destroy witness's index constant before its walk, in MIR's order past the template's registers (`Instantiation::fold_destroy_witnesses`, `transforms::lifecycle_calls::fold_destroy_witness`), closes its witness type where the walk reaches it, demands and names its element's destructor with the other lifecycle sites, and lowers it before the drops by the decision `mono`'s `lower_pointer_consumes` also matches on (`mir::destroy_lowering`, asked through `Specializer::destroy_lowering` with `mono`'s own judge) to its destructor's `kgen.call` on the reference or on the element read through it, or to `none` (`transforms::lifecycle_calls::lower_destroy`). A destroy `mono` leaves for `expand_by_type_drops` is refused as `drop-by-parts`, now owned by W1.21e. The unrolled loops reached a `pop.global_constant` holding a function symbol, refused as `function-value`, and a borrow conflict in `spill_copied_value`, fixed. | `trait_defaults` holds no W1.21 refusal (its W1.23 and W1.25 ones stay), and the R3317 probe loops elaborate whole like `mono` (census below). | W1.21b |
| W1.21d | R3322 (landed 2026-12-18) | Initializer witnesses with no receiver (`T()`, `T(copy=x)`), refused as `initializer-witness`: `construct_type_parameters`. Landed in `native/elaborate/initializers.rs`: both copies fold each call by one function (`mir::construct_initializer`, asked through `Specializer::construct_initializer` under the instance's bindings) into a scalar's zero, the member's call its conformance records, or a value copy reading an addressed `copy=` source first, whose ops `GeneratorModule::import_ops` writes in the call's place, the source passed in as an outside operand. As in `mono`, the fold runs before the walk over the whole body, untaken arms and loop bodies included, its reads numbered past the template's registers and the destroy constants; a pack element its `comptime for` clone binds is folded once that clone's walk ends, before its constructions are minted. A call left unfolded fails the run in `mono`'s words (`Specializer::unconstructed`). Upstream concretizes the call where `processCallOp` reaches it, filed as R3324. | No `initializer-witness` refusal is left (census below). | W1.21b |
| W1.21e | R3323 (landed 2026-12-18) | Destroys by parts: `expand_by_type_drops` over a destroy witness's `Variant` storage, then the second `lower_instance_consumes`. Refused as `drop-by-parts`. Landed in `native/elaborate/by_parts.rs`: both copies expand each site by one function (`mir::destroy_storage_by_parts`, the per-site step of `expand_by_type_drops`), which the elaborator asks for through `Specializer::destroy_storage_by_parts` once every destroy is lowered and before the drops. As in `mono`, every site is expanded first and every part's destroy then lowered to its destructor's call, the registers continuing the rewriter's count; `GeneratorModule::import_ops` writes each site's ops in the destroy's place, located as `mono` locates them, and each call is re-pointed at its destructor's instance. `drop-by-parts` now names only a `mojito.drop_reg` naming no destructor whose death runs code, which no corpus program reaches, owned by `none`. The gap to upstream's library `_DefaultVariantStorage.__deinit__` is R3206. | No `drop-by-parts` refusal is left (census below). | W1.21c |
| W1.22 | R3246 (landed 2026-12-18) | Compile-time applications: every use W1.18 held (`constant-application`, `type-application`, `call-application`, `lane-mask`), atomic orderings and scopes, fast-math flags, and intrinsic names among them. Layout queries already answered, through `mono`'s struct discovery. Fragments were exported to MIR for the VM until W1.30b (R3331). Landed as upstream's one evaluator with skip-and-revisit: each application runs on `mono`'s `demand_application`, and under `Specializer::elaborating` a fragment member the elaborator has not built, or not yet exported, raises a `mono::Blocker` it answers (building the member, or exporting its body with `export::export_body` into `Specializer::record_body`) before the closing runs again; a member it refused refuses the use as `application-refused`, once the closure past it is built as `mono` builds it. Each closer answers the applications `mono`'s body substitution answers and no others, so no instance `mono` lacks is demanded. | Compile-time evaluation fixtures match (census below). | W1.18 |
| W1.23 | R3247 (landed 2026-12-18) | Packs, spreads, and lane gathers. Landed as: a call that passes a pack whole is bound like any other, and a witness or method call keeps its spread when it becomes its member's call, one past the receiver it now passes (`transforms::method_calls::concretize_callee`). Once an instance's walk ends, and before its rebinds are discharged, its packs are expanded where `mono`'s `expand_pack_spreads` expands them (`Instantiation::expand_pack_spreads`, `transforms::pack_spreads`): each `kgen.struct_concat` of closed structs and each `kgen.struct_load_indirect` of a struct of pointers as upstream's `LowerCallingConventions` rewrites them, and each pack an LLVM intrinsic call spreads as `getCallLikeOperands` passes its elements, every site by the decision both copies share (`mir::spread_expansion`, `mir::concat_operand_elements`). An expanded intrinsic call is checked once it takes its elements. After the rebinds, `gather.rs`'s instance checks run over each shuffle and array index through the seam (`Specializer::check_shuffle`, `check_array_index`), failing the run in `mono`'s words. `call-spread` and `pack-concat` are gone from `Construct`. Upstream expands the three ops after elaboration; the gap is R3325. | No `call-spread` or `pack-concat` refusal is left, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.19 |
| W1.24 | R3248 (landed 2026-12-18) | Nested functions, closures, and function values. Landed in `native/elaborate/function_values.rs`: a `kgen.param_constant` naming a function (a parameter closing to one included), a `pop.global_constant` holding function symbols, and a `mojito.closure_make` are each named at their instances where the walk reaches them, as upstream's `processParamConstantOp` concretizes each symbol within a value (`concretizeSymbolsWithin`). Each site runs `mono`'s own per-site steps in `mono`'s order (`Specializer::name_value`): a body nested in a `comptime for` region under the clone's iteration (`region_reference`), then a body nested in the template under the instance (`name_nested_value`), then a generic function's value at its bracket's arguments (`name_function_value`), then a concrete body or a closed value's symbols (`name_reached_value`); `mono`'s whole-body passes now call the same steps. Each instance named is a reference of the instance, refused with it. A direct call of a nested body binds under the instance or its clone's iteration (`bind_region_call`), a generic one's generator as its template under that scope, and a `def(...)` bound's `__call__` of a nested callee applies its generator first (`bind_nested_bound_call`). `call-nested`, `closure`, and `function-value` are gone from `Construct`. The census found indirect calls a slice of their own: W1.24b. The gaps to upstream's promoted closures are R1431 and R1947. | No `call-nested`, `closure`, or `function-value` refusal is left, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.19 |
| W1.24b | R3326 (landed 2026-12-18) | Indirect calls. Landed in `native/elaborate/indirect_calls.rs`: a `kgen.call_indirect` through a value a `kgen.param_constant` or a `mojito.closure_make` of the instance names is the `kgen.call` of the instance that value's body binds to (`CallIndirectOp::replace_with_call`), as upstream emits a call through a compile-time callee as its `kgen.call` and `processCallOp` concretizes it; any other stays indirect, its contract of origins cleared and its `__trait_dispatch.` target named for the callee's concrete type. Both decisions are `mono`'s own, factored out of `rewrite_blocks`' `CallIndirect` arm into `mono/indirect.rs` (`Specializer::bind_known_callee`, `kept_indirect_call`), and `name_value` now answers the body `callable_targets` reads. A memory-only `deinit` receiver is spilled among the method-call postludes (`spill_deinit_receiver`), and each unread generic function's value is erased after them, as `erase_folded_generic_callees` erases it. A call through a value `mono` reaches through a copy, a variable, or a generic allocation, and a kept call binding a parameter that is no origin, stay refused as `call-indirect` (owner `none`); no program reaches either. The gap to upstream's direct `kgen.call` is R3327. | No `call-indirect` refusal is left, and every accepted instance of the corpus exports to `mono`'s text (census below). | W1.24 |
| W1.25 | R3249 (landed 2026-12-18) | Removed arguments, and a failed instance's notes. The census found no plain body that needs it, so it stays last. Landed as: an instance of a generator without its unused arguments, upstream's `_REMOVED_ARG` clone, is built from that generator, which `GeneratorModule::import_generator` imports from `mono`'s own reduction (`Specializer::reduced_generator`, over `without_removed_arguments`) when the program and its package hold none. Each call bound to one drops the operands its callee removed by `mono`'s positions (`drop_removed_call_arguments`, `drop_removed_arguments`, `removes_receiver`), whether a direct, method, witness, indirect, or construction call, so `call-removed-argument` and `callee-removed-forwards` are gone from `Construct`; no `comptime for` clone needs a fresh forward, since the operand is dropped where the call is bound. A copy of `Variant` storage naming no constructor, which the newly accepted instances reached, is written as `mono`'s `expand_by_type_copies` writes it (`mir::copy_storage_by_parts`, `Specializer::copy_storage_by_parts`, `Instantiation::copy_by_parts`). A built instance is checked by `mono`'s own checks on its body exported (`Specializer::check_instance`: `atomic_failure`, `ensure_concrete_function`), a failure names its template, and a run refusing no instance is exported whole and verified as `mono`'s output is (`Specializer::verified_output`). A failing `comptime assert` fails where the walk reaches it, as upstream's `processParamAssertOp` does, which reports what `failed_block_assert` reports on every corpus fixture. | Errors have the same text and location: every fixture `mono` fails in `assets/ok`, `assets/type_error`, and `assets/runtime_error` fails the elaborator with the same text, and no fixture is refused but R900's (census below). | W1.20, W1.20b, W1.21, W1.21b, W1.21c, W1.21d, W1.21e, W1.22, W1.23, W1.24, W1.24b |
| W1.26 | R3250 (landed 2026-12-18) | Switch `--native-lowering dialects` to the new elaborator. **The concrete import ends.** Landed as: both pipelines (`compile_mir` and the CLI's `compile_staged`) elaborate the imported generators (`Compiler::elaborate_generators`, `native::elaborate`) and refuse a program with any instance the elaborator refuses (`Elaborated::whole`, the first refusal that is not `callee-refused`). `kgen_to_llvm::finish_staged` then readies the elaborator's module for the lowering, one uniqued location per op and no names but the error slots' (`lowering_detail::place_for_lowering`), and runs the final passes over it, the entry facts read from the signatures `lower-kgen-to-llvm` records. Each instance's `kgen.func` now has its own symbol (`GeneratorModule::instance_symbol`), as upstream names each instance, where it had reused its generator's; a whole program's package body carries the package's declaration. A construction `mono`'s seam writes in a body of both forms is lowered (`construct_constant`), so R900's `not-a-generator-op` refusals are gone. "No new refusal" was judged by comparison, not bytes: instances follow upstream's order, so the module equals the old one up to function order, private-constant numbering, and which duplicate survives. The concrete half of `tests/heavy/round_trip.rs` exports the elaborator's module. `place_for_lowering` goes with MIR at W4.11. | No new refusal over the corpus. `import_concrete_for_lowering` is deleted. | W1.14c, W1.25 |
| W1.27 | R3251 (landed 2026-12-18) | Judge criterion 3 at 1.20 and 1.30, and record the whole paths beside it. Landed as: not met in time. The lowering is 1.60 of the MIR lowering's time on the focused lane and 1.65 on the corpus lane, and 0.07 of its heap on both; the whole paths from the drop-elaborated program are 0.80 and 1.01 in time and 0.48 in heap. `examples/pliron_dialect.rs` times both windows, the passes outside the lowering's (`finish_staged_program`, `lower_finished_to_llvm`), and counts the process's heap, both elaborators' thread included. The causes are R3328 (`place_for_lowering` over every raw instance, 0.27 on ×16 and 0.48 on the corpus), R3329 (the conversions a fifth slower than over a gathered copy, about 0.20 on ×16, found inherent to rewriting in place and not to be fixed), and the one fixture the lowering refuses, R3330 ([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md), "What R3251 measured"). | Both lanes recorded. Met, or each cause left is a Depends of W1.31. | W1.1, W1.26 |
| W1.28 | R3252 (landed 2026-12-18) | The VM loads a `kgen.func` with no region, as upstream's `FunctionIRBytecode::compile` does. Adds the edge `mojito-vm -> mojito-dialect`. Landed as `machine/dialect.rs` behind `mojito-vm`'s `dialect` feature: each op kind's decoder is shared with MIR's loader, a value is the register its name gives it, and a region or vector op loads as `Op::Unsupported`. | `Op` streams equal the MIR loader's. | none |
| W1.29 | R3253 (landed 2026-12-18) | Its regions and vectors. Landed in `machine/dialect.rs`: a region op the cursor runs loads as `Op::Region` with its regions laid out after its block in MIR's order, and each SIMD op and LLVM intrinsic call through the decoder its MIR instruction shares. | `Op` streams equal over the chosen fixtures. | W1.28 |
| W1.30 | R3254 (landed 2026-12-18) | `run` and compile-time fragments load dialect bodies, behind the feature. Landed for `run`, as `run --vm-input dialects` (`Compiler::with_vm_input(VmInput::Dialects)`): the generators elaborated and placed for the VM (`PlacementFor::Interpreter`, which keeps each named allocation's name for the top-level bindings), what elaboration made placed after it (`place_for_interpreter`), the rest of the concrete pipeline run by `mojito-dialect`'s `transforms::finish::finish_concrete`, which `kgen_to_llvm::finish_staged` now shares and which ends the optimizing pipeline with `check-llvm-translation`, moved below the LLVM crate, and the module run by `Backend::run_module`. The engine reads no MIR once a program is loaded: each loader lays out the blocks, terminators, and region ops the cursor runs (`LoadedBlock`, `Term`, `RegionOp`), as upstream's `FunctionIRBytecode` holds them, and the dialect loader reads an unfolded `kgen.source_loc` at the point the lowering's `resolve_source_loc` reads. Fragments moved to W1.30b. In a release build `run` through the dialects takes 0.93 to 1.07 of the MIR run's time on five fixtures, with less heap on four ([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md), "What R3254 measured"), and 278 of 279 sampled fixtures ran alike (one timed out on both). | Same output and traps. `run`'s time against today's is recorded. | W1.26, W1.29 |
| W1.30b | R3331 (landed 2026-12-19) | Compile-time fragments run the elaborator's `kgen.func` ops, not their export, as upstream's `InterpreterCache` compiles a concrete function: at `-O0` alone (`optimizeInterpreter`), `canonicalize`, `sroa`, `mem-2-reg`, `canonicalize`, and `cse` over a clone first (`compileIfNecessary`), at higher levels none. The clone is the elaborator's instance before `lower-arg-conventions`, as upstream's. Landed as `mono::Blocker::Fragment`: once a fragment's members are all built, the elaborator clones them into a module of the fragment's declarations (`import::fragment_module`), types each call by its instance (`type_by_instances`, shared with `rebuild_module`), verifies them, runs the five passes at `-O0` (`ElaboratorOptions::optimize_interpreter`, `finish::run_named`), and the VM loads them (`Backend::load_fragment`), each `kgen.source_loc` the pin's placeholder. `Blocker::Body` and `Specializer::record_body` are gone. All 31 compile-time evaluation fixtures print through `--vm-input dialects` as through MIR at both levels. In a debug build, `run --vm-input dialects` takes 1.00 of its earlier time on `comptime_collections` and `ctfe_serves_keyed_instances` at the default level, and 1.21 and 1.03 at `-O0`, where the passes run per fragment key (R3332). The span `compile_bytecode` is recorded on the elaborator's thread, which `--timings` does not collect. | The compile-time evaluation fixtures print alike through `--vm-input dialects`. | W1.30, W1.30c |
| W1.30c | R3333 (landed 2026-12-19) | The VM binds a call of an instance before `lower-arg-conventions`, as upstream's interpreter runs the elaborator's own instances. Landed as: both loaders bind each parameter as the callee's entry block takes it (`mir::entry_parameter_bindings_of`, `entry_rebinding` mapped back), and each operand by its type against that entry (`operand_form`), a `Pointer` value copied into a by-address slot and a reference to a by-value slot read as a checked `pop.load`, at `kgen.call` and `kgen.call_indirect` alike. The caller still passes an owned operand by value before the pass, where upstream passes it `owned_in_mem`: R3334. | The chosen fixtures run alike with no final body pass. | W1.30 |
| W1.31 | R3255 (landed 2026-12-19) | The dialect path becomes native production. Landed as: `NativeLowering::Dialects` is the default of `compile`, `run --backend pliron`, and `NativeLowering::default()` wherever the backend has its `dialect` feature, which `backend-pliron` now carries through `pliron-dialect` (LLVM-free). `--native-lowering mir` keeps the MIR-to-LLVM lowering until W1.33. The dialects' `automatic-inline` read the whole caller once per splice in a module whose values have no names, which made `union_many_cases` take 12 min 21 s in a debug build; a caller is now read once for all its splices (3 min 8 s, against 1 min 52 s from MIR, the rest the elaborator's, R3340). 169 of 170 sampled parity fixtures run as their rows pin through the default, the other being R2896's divergence, which the heavy sweep's `DIVERGENCES` already names on both native paths. | Parity through it. | W1.27, and R3330 (landed 2026-12-18) |
| W1.32 | R3256 (landed 2026-12-19) | `pliron` becomes required and `run` uses the dialect path. The commitment point. Landed as: `mojito-dialect` is a required dependency of the root, `mojito-native`, `mojito-vm`, and `mojito-pliron`, and the `pliron-dialect` and three `dialect` features are gone; `VmInput::Dialects` is the default of `run` and `Compiler`, with `--vm-input mir` kept until W1.33. A release sweep of all 3,722 fixtures under `assets/` against the commit before printed alike on all but two at the default pipeline (`initializer_value`, `read_argument_convention_at_compile_time`, where the dialects print what the pin prints and concrete MIR does not), and at `-O0` on all but those two, `parametric_static_method_value` (the dialects run it, MIR fails to verify), and `comptime_assert_string_message` (wrong on both paths, R3341). The elaborator now resolves a call through a generic allocation, which `-O0` spills a bracketed `lambda`'s callee into, as `mono` does (R3327 owns the gap). | The default build has `pliron` and no LLVM. Every corpus fixture exits and prints alike on dialect bodies and on MIR, by a release sweep. | W1.30, W1.30b, W1.31; approved by the owner 2026-12-18 |
| W1.33 | R3257 (landed 2026-12-19) | Delete the MIR-to-LLVM lowering, the MIR post-elaboration driver, `mono`'s work on bodies, and the VM's MIR loader. Landed as: `crates/mojito-pliron/src/lower` keeps only what `kgen_to_llvm` shares (signatures, types, thunks, globals, the atomic and foreign call helpers); `mono` keeps only the specializer the elaborator over the dialects shares; the VM loads `kgen.func` ops alone; `--vm-input` and `--native-lowering` are gone; `exec` elaborates its artifact with `native::elaborate` and runs it through `finish_concrete` and `run_module`; and `CompiledProgram::concrete_mir` exports the finished module. `mono`'s 79 kept unit tests now read the elaborator's exported program and pass, one with an instance's name corrected; the tests of the deleted MIR rewrites (pack spreads, `comptime for` loop folding) and of `Specializer::run` went with them. | None has a caller. Function passes stay for W2. | W1.32 |

R3225 (W1.1) was on the `lowering` track; the rest are on `waist`.

#### W1.17's census (2026-12-18)

`examples/elaborate_census.rs` ran the elaborator over `assets/ok` once,
beside `mono`. Of 2,089 fixtures, 3 fail in `mono` itself, under existing
entries. Over the other 2,086, `mono` made 262,675 instances, the
elaborator accepted 3,628, and every accepted one exports to `mono`'s text.
One fixture, `origin_delegated_call_with_arguments`, is whole.

An instance is refused for each construct it holds. "Alone" counts the
fixtures where that refusal is the only one left.

| Refusal | Owner | Instances refused | Fixtures | Alone |
|---|---|---|---|---|
| `parametric-instance` | W1.18 | 7,905 | 1,717 | 0 |
| `parameter-constant` | W1.18 | 2,165 | 1,110 | 0 |
| `substituted-type` | W1.18 | 299 | 269 | 0 |
| `lane-mask` | W1.18 | 9 | 9 | 0 |
| `struct-instance-type` | W1.19 | 3,658 | 2,025 | 6 |
| `lifecycle` | W1.19 | 1 | 1 | 0 |
| `comptime-control` | W1.20 | 2,265 | 1,111 | 9 |
| `comptime-assert` | W1.20 | 11 | 11 | 0 |
| `rebind` | W1.21 | 300 | 212 | 0 |
| `operator-on-struct` | W1.21 | 195 | 121 | 0 |
| `call-witness` | W1.21 | 15 | 14 | 0 |
| `call-method` | W1.21 | 4 | 4 | 0 |
| `constant-application` | W1.22 | 2,745 | 1,961 | 0 |
| `call-application` | W1.22 | 32 | 32 | 0 |
| `call-spread` | W1.23 | 2,891 | 1,978 | 0 |
| `call-indirect` | W1.24 | 40 | 26 | 0 |
| `call-nested` | W1.24 | 27 | 26 | 1 |
| `function-value` | W1.24 | 27 | 23 | 0 |
| `closure` | W1.24 | 8 | 6 | 0 |
| `callee-refused` | its callee's | 336 | 212 | 0 |

No instance was refused for `call-removed-argument`,
`callee-removed-forwards`, `call-param-register`, a generator's import, or
the verifier. Each parametric instance is refused at the door, so the
reach of the generators behind them is counted too:

| Construct | Owner | Ops | Generators | Fixtures |
|---|---|---|---|---|
| `comptime-control` | W1.20 | 221,563 | 1,055 | 2,085 |
| `rebind` | W1.21 | 134,613 | 1,031 | 2,085 |
| `comptime-assert` | W1.20 | 131,840 | 882 | 2,085 |
| `parameter-constant` | W1.18 | 87,434 | 1,766 | 2,085 |
| `call-witness` | W1.21 | 67,404 | 764 | 2,085 |
| `constant-application` | W1.22 | 12,493 | 727 | 2,022 |
| `call-spread` | W1.23 | 11,606 | 712 | 2,084 |
| `lifecycle` | W1.19 | 4,941 | 233 | 1,980 |
| `call-indirect` | W1.24 | 4,060 | 74 | 1,962 |
| `operator-on-struct` | W1.21 | 3,691 | 99 | 896 |
| `call-method` | W1.21 | 1,395 | 81 | 733 |
| `lane-mask` | W1.18 | 13 | 11 | 7 |
| `pack-concat` | W1.23 | 10 | 2 | 1 |
| `closure` | W1.24 | 9 | 9 | 3 |
| `function-value` | W1.24 | 3 | 3 | 2 |

What it changes in W1.18 to W1.25:

- W1.18 to W1.25 divide as drawn. Every slice but W1.25 owns a refusal the
  census found, and no refusal is left without an owner.
- A fixture is whole only once W1.19, W1.20, W1.22, and W1.23 have all
  landed. `print`'s pack spread refuses `main` of 1,978 fixtures, and the
  two commonest sets of refusals (2,036 instances) both hold a struct
  instance's type, an application, and a spread. Each slice's stop
  condition therefore compares instances, not whole fixtures.
- A closed `comptime if` or assert alone refuses only 80 plain instances,
  and `rebind` alone 16. No slice that folds closed compile-time ops ahead
  of W1.18 pays for itself; W1.20 takes both kinds.
- W1.25 found no plain body to refuse, but 800 parametric instances are of
  a generator without its unused arguments. It stays last.
- The elaboration runs on its caller's thread, since a Pliron `Context`
  stays on the thread that made it. Plain bodies do not recurse through
  types, so W1.18 moves the whole build onto `mono`'s deep stack (done).

#### W1.18's census (2026-12-18)

The same census, with parametric instances elaborated. Over the 2,086
fixtures `mono` elaborates, the elaborator accepted 5,891 instances, 2,216
of them parametric, and every accepted one exports to `mono`'s text. No
fixture fails in the elaborator, and no refusal is left without an owner:
none is `parameter-constant`, `substituted-type`, `parameter-attribute`,
or `verifier`. The door's refusals became the constructs behind it, so
the parametric instances W1.17 never opened now count where they stop.

| Refusal | Owner | Instances refused | Fixtures | Alone |
|---|---|---|---|---|
| `struct-instance-type` | W1.19 | 14,779 | 2,055 | 1 |
| `lifecycle` | W1.19 | 90 | 47 | 0 |
| `comptime-control` | W1.20 | 3,882 | 1,375 | 11 |
| `rebind` | W1.21 | 1,376 | 1,116 | 0 |
| `call-witness` | W1.21 | 622 | 237 | 0 |
| `operator-on-struct` | W1.21 | 209 | 130 | 0 |
| `call-method` | W1.21 | 39 | 21 | 0 |
| `constant-application` | W1.22 | 3,945 | 2,023 | 0 |
| `type-application` | W1.22 | 173 | 59 | 0 |
| `call-application` | W1.22 | 45 | 36 | 1 |
| `call-spread` | W1.23 | 3,421 | 1,937 | 0 |
| `call-nested` | W1.24 | 112 | 46 | 1 |
| `call-indirect` | W1.24 | 109 | 42 | 0 |
| `function-value` | W1.24 | 30 | 24 | 0 |
| `closure` | W1.24 | 20 | 8 | 0 |
| `callee-removed-forwards` | W1.25 | 2,949 | 1,288 | 0 |
| `callee-refused` | its callee's | 512 | 287 | 0 |

What it changes in W1.19 to W1.25:

- `value-parameter-read` (a value parameter read off a struct receiver)
  moves to W1.19 and `call-param-register` (a subscript's index register)
  to W1.21. Neither fires in the corpus.
- Every use only running an application closes is W1.22's: the atomic
  orderings and scopes of the string and `os` paths, which hold
  `Ordering.__mlir_attr(...)` and `_get_kgen_string(...)`, refuse most of
  the 3,945 `constant-application` instances. All 20 lane masks W1.17
  refused close here.
- A `comptime if` whose arm may leave its block leaves what follows it
  undecided, so the walk stops there; W1.17 bound calls past it that
  `mono` never reaches (`SIMD.clamp` at `float16` in `math_exp`).
- W1.25's generators without their unused arguments, which the door hid,
  now refuse 2,949 instances, 2,670 of them beside a struct instance's
  type.

#### W1.19's census (2026-12-18)

The same census, with struct instances declared and lifecycle ops lowered.
Over the 2,086 fixtures `mono` elaborates, the elaborator accepted 17,294
instances, 12,974 of them parametric, and every accepted one exports to
`mono`'s text. No fixture fails in the elaborator, and none of W1.19's
refusals is left: no `struct-instance-type`, `lifecycle`, `drop-by-parts`,
`variant-copy`, `value-parameter-read`, `parameter-attribute`, or
`verifier`. A reflected name list read at an `Array` (17 instances in 10
fixtures) moves to W1.19b. `collections_many` accepts 127 of its 1,054
instances and holds none of W1.19's refusals.

| Refusal | Owner | Instances refused | Fixtures | Alone |
|---|---|---|---|---|
| `reflected-name-list` | W1.19b | 17 | 10 | 0 |
| `comptime-control` | W1.20 | 8,452 | 1,543 | 12 |
| `rebind` | W1.21 | 2,207 | 1,250 | 0 |
| `call-witness` | W1.21 | 2,915 | 732 | 0 |
| `operator-on-struct` | W1.21 | 855 | 331 | 0 |
| `call-method` | W1.21 | 434 | 253 | 0 |
| `constant-application` | W1.22 | 6,289 | 2,034 | 0 |
| `type-application` | W1.22 | 185 | 60 | 0 |
| `call-application` | W1.22 | 46 | 37 | 1 |
| `call-spread` | W1.23 | 4,019 | 1,950 | 3 |
| `call-indirect` | W1.24 | 130 | 46 | 0 |
| `call-nested` | W1.24 | 124 | 47 | 1 |
| `function-value` | W1.24 | 30 | 24 | 0 |
| `closure` | W1.24 | 20 | 8 | 0 |
| `callee-removed-forwards` | W1.25 | 4,280 | 1,395 | 0 |
| `callee-refused` | its callee's | 4,935 | 890 | 0 |

The census now compares each struct instance the elaborated module
declares with `mono`'s of the same name. Of 21,672 declared, 16,286 equal
`mono`'s, and 4,759 lack member rows `mono`'s has and hold none it lacks.
Each missing row sampled (`SIMD.__abs__`, `write_to`, `String.__deinit__`,
`write_string`) is demanded by an instance the elaborator refused, `main`
for a `constant-application` or `comptime-control` among them, so the rows
arrive with the slices that accept those instances. The other 627 differ
in a field's type because `mono` declares one instance per name where two
types share it (R3316): 521 are `Pointer`'s, whose applications keep the
template's name, and the rest differ only in an origin argument.

What it changes in W1.20 to W1.25:

- With struct types open, the instances behind them now count where they
  stop. `comptime-control` more than doubles (3,882 to 8,452 instances),
  `call-witness` grows from 622 to 2,915, `operator-on-struct` from 209 to
  855, and `call-method` from 39 to 434, so W1.21 is now the widest slice
  after W1.20.
- `callee-removed-forwards` grows from 2,949 to 4,280 instances; W1.25's
  generators without their unused arguments are now met past struct
  instances too.
- `Variant` instances open here: a `kgen.variant_create` names its
  constructor's instance.
- `variant-copy`, `value-parameter-read`, and the new `drop-by-parts` (a
  drop tearing its value down field by field) fire nowhere in the corpus,
  so no slice owns them. A future hit is an unowned refusal the census
  lists for the slice that exposes it.

#### W1.19b's census (2026-12-18)

With the construction built, no `reflected-name-list` refusal is left. The
elaborator accepts 17,337 instances (13,007 parametric), 43 more than at
W1.19, every one of which still exports to `mono`'s text. Each of the 17
instances that read a list is now refused only for its other constructs,
`print`'s `constant-application` and `call-spread` among them, or, if it
has none, as `callee-refused`. The `Array` list-literal initializer that
each construction now demands is refused for its own `comptime for`
(W1.20). This adds 11 instances to `comptime-control` (8,463) and 11 to
`callee-removed-forwards` (4,291). Of the 21,712 struct instances the
module declares, 16,330 equal `mono`'s and 4,760 lack only member rows.
A print-free program whose callers are let through elaborates each
construction to `mono`'s ops, registers, and spans; the one difference is
the initializer call's result slot, which is passed once its callee is
accepted.

#### W1.20's census (2026-12-18)

With each `comptime if` decided and its arm spliced, the elaborator
accepts 18,579 instances (13,592 parametric), 1,242 more than at W1.19b,
and every accepted one still exports to `mono`'s text. No fixture fails in
the elaborator and no refusal is unowned. What `comptime-control` refused
splits three ways: 1,922 instances in 627 fixtures still hold a
`comptime for` (W1.20b), a `comptime if` whose condition only running
decides joins `constant-application` (W1.22), and the instances behind
each decided arm now count where they stop.

| Refusal | Owner | Instances refused | Fixtures | Alone |
|---|---|---|---|---|
| `comptime-for` | W1.20b | 1,922 | 627 | 10 |
| `rebind` | W1.21 | 2,859 | 1,295 | 0 |
| `call-witness` | W1.21 | 2,998 | 756 | 0 |
| `operator-on-struct` | W1.21 | 869 | 344 | 0 |
| `call-method` | W1.21 | 463 | 263 | 0 |
| `constant-application` | W1.22 | 7,448 | 2,046 | 1 |
| `type-application` | W1.22 | 196 | 64 | 0 |
| `call-application` | W1.22 | 48 | 39 | 1 |
| `call-spread` | W1.23 | 4,166 | 1,963 | 3 |
| `call-indirect` | W1.24 | 135 | 48 | 0 |
| `call-nested` | W1.24 | 126 | 48 | 1 |
| `function-value` | W1.24 | 30 | 24 | 0 |
| `closure` | W1.24 | 20 | 8 | 0 |
| `callee-removed-forwards` | W1.25 | 4,388 | 1,412 | 0 |
| `callee-refused` | its callee's | 5,282 | 903 | 0 |

Of the 22,395 struct instances the module declares, 16,819 equal `mono`'s
and 4,939 lack only member rows; the 637 others differ for R3316's reasons.
A construction counts its registers from the instance's body before any
splice drops an arm, as `mono` counts them past its template's.

What it changes in W1.20b to W1.25:

- W1.20b's `comptime for` is the last refusal in 10 fixtures, and 894
  instances hold it alone. Every one waits on W1.22, since its header is
  applications.
- `constant-application` grows by 1,159 instances: the applying
  `comptime if` conditions, and the arms behind closed ones. W1.22 is now
  the widest slice.
- `rebind` grows from 2,207 to 2,859 instances, the most of W1.21's
  refusals to grow, since inlined bodies hold them under their arms.

#### W1.22's census (2026-12-18)

With every compile-time application run on `mono`'s evaluator over the
instances the elaborator builds, the elaborator accepts 38,518 instances
(26,043 parametric), 19,939 more than at W1.20, and every accepted one
still exports to `mono`'s text. No fixture `mono` elaborates fails in the
elaborator, and no refusal is unowned. `constant-application`,
`type-application`, and `call-application` are gone: a use whose
application reaches a refused instance is refused as
`application-refused` (1,678 instances in 653 fixtures), owned by that
instance's refusal, and alone it refuses 1,373.

| Refusal | Owner | Instances refused | Fixtures | Alone |
|---|---|---|---|---|
| `comptime-for` | W1.20b | 2,201 | 674 | 14 |
| `call-witness` | W1.21 | 3,087 | 775 | 0 |
| `call-method` | W1.21 | 502 | 278 | 0 |
| `rebind` | W1.21 | 3,181 | 1,449 | 0 |
| `operator-on-struct` | W1.21 | 1,419 | 768 | 0 |
| `call-spread` | W1.23 | 4,305 | 1,972 | 338 |
| `pack-concat` | W1.23 | 1 | 1 | 0 |
| `call-nested` | W1.24 | 130 | 50 | 1 |
| `call-indirect` | W1.24 | 149 | 51 | 0 |
| `closure` | W1.24 | 20 | 8 | 0 |
| `function-value` | W1.24 | 30 | 24 | 0 |
| `callee-removed-forwards` | W1.25 | 5,140 | 1,462 | 0 |
| `callee-refused` | its callee's | 7,175 | 990 | 0 |
| `application-refused` | its member's | 1,678 | 653 | 0 |

Of the 37,885 struct instances the module declares, 28,531 equal `mono`'s
and 8,917 lack only member rows; the 437 others differ for R3316's
reasons, and none holds a row `mono` lacks. A member the elaborator
refused refuses an application only once the fragment's closure past it
is built, as `mono` materializes the whole closure, since `mono`'s
relocation of a struct with no member row yet reads which rows its
earlier instances recorded.

What it changes in W1.20b to W1.25:

- W1.20b is unblocked: its iterator applications run. `comptime for` is
  the last refusal in 14 fixtures.
- `call-spread` is now the last refusal in 338 fixtures, `print`'s pack
  spread among them, so W1.23 makes the most fixtures whole.
- `rebind` grows from 2,859 to 3,181 instances and `operator-on-struct`
  from 869 to 1,419, behind uses that now close.

#### W1.20b's census (2026-12-18)

No `comptime-for` refusal is left. The elaborator accepts 38,956
instances (26,420 parametric), 438 more than at W1.22, and every accepted
one still exports to `mono`'s text; 3 fixtures fail at `mono` itself.
The loops themselves do not unroll yet: each header's `has_next` and
`next` applications reach the `paramfor_*` stubs, which call through a
witness, or a lifted `__iter__`, which holds a `rebind`, so every loop is
refused as `application-refused` (3,878 instances in 952 fixtures, up
from 1,678 in 653). `rebind` grows from 3,181 to 4,925 instances, behind the
bodies the headers now reach.

An experiment the change did not keep let `mono` build the headers'
fragment members. The elaborator then unrolled 3,273 loops and accepted
40,610 instances (27,999 parametric), and no clone differed from
`mono`'s. Its one mismatch was a function symbol in a
`pop.global_constant` array (W1.24, R3248), and it found that a
`kgen.struct_extract` index needs closing as `mono` closes it, which
landed with the slice.

Seven construction refusals in 4 fixtures belong to no slice: a
constant `mono` builds at run time whose builder body only the native
lowering flags reaches the elaborator as an op import refuses (R900).

What it changes in W1.21 to W1.25:

- W1.21 now carries every `comptime for` in the corpus, and its census
  checks the unroller's clones (R3245).
- `call-spread` is still the last refusal in 338 fixtures, so W1.23 still
  makes the most fixtures whole.

#### W1.21's census (2026-12-18)

No `rebind` refusal is left. The elaborator accepts 43,567 instances
(30,739 parametric), 4,611 more than at W1.20b, and every accepted one
still exports to `mono`'s text; 3 fixtures fail at `mono` itself.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `call-witness` | W1.21b | 3,797 | 1,139 |
| `call-method` | W1.21b | 510 | 284 |
| `operator-on-struct` | W1.21b | 24 | 14 |
| `call-spread` | W1.23 | 4,448 | 1,982 |
| `callee-removed-forwards` | W1.25 | 5,233 | 1,474 |
| `application-refused` | callee | 3,854 | 936 |

`operator-on-struct` falls from 1,430 instances to 24: nearly all of it
was `pop.select`, a choice between two struct values that `mono` never
rewrites. The rebinds the corpus reaches are almost all aliases of their
operand; root retyping, the reference bitcast, and the retyped constant
and entry argument each appear in a few library bodies
(`numerics.nan`, `SIMD.rotate_left`, `View.as_imm`).

Accepting the bodies a `rebind` had refused exposed one more construct:
an LLVM intrinsic's pack spread and its `kgen.struct_load_indirect`
(`bit.pop_count`, `numerics.isnan`), which `mono` expands with the other
spreads. They are refused as `call-spread`, so 69 more instances count
there.

What it changes in W1.21b to W1.25:

- Every `comptime for` header now stops at `paramfor_has_next`, which
  calls through receiver and destroy witnesses, so loops unroll once
  W1.21b and W1.21c land.
- W1.23 expands intrinsic spreads too, before the rebind discharge, as
  `mono` runs `expand_pack_spreads` first.

#### W1.21b's census (2026-12-18)

No `call-witness`, `call-method`, or `operator-on-struct` refusal is left,
and `method-call-shape` has no row. The elaborator accepts 48,838
instances (35,271 parametric), 5,271 more than at W1.21, and every
accepted one still exports to `mono`'s text; 3 fixtures fail at `mono`
itself.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `destroy-witness` | W1.21c | 2,484 | 1,028 |
| `initializer-witness` | W1.21d | 374 | 134 |
| `call-spread` | W1.23 | 4,665 | 1,986 |
| `call-removed-argument` | W1.25 | 212 | 124 |
| `callee-removed-forwards` | W1.25 | 6,322 | 1,495 |
| `application-refused` | callee | 3,981 | 947 |

The old `call-witness` row splits by witness: 16,544 destroy-witness ops
in 199 generators, and 329 initializer-witness ops in 55. A witness or
method call that passes a pack whole is refused as `call-spread`, which
grows the construct's reach from 12,751 ops to 17,332.

The method calls exposed two more sites, both now taken as `mono` takes
them:

- A `def(...)` bound's `__call__` on its `$inflated$` struct is the direct
  call of the callee it holds (`direct_from_inflated_bound_call`), which
  46 fixtures reach.
- The generator a call names without its unused arguments (`_REMOVED_ARG`)
  is reached through such a call, and its instance is now refused as
  `call-removed-argument` too, since the elaborator builds the full
  generator.

`mono` also changed: a builtin receiver's `copy()` keeps the call's
location, where it had dropped it. The result adapter's postlude is
minted in two `_MapIterator.__next__` instances.

What it changes in W1.21c to W1.25:

- `destroy-witness` is the refusal at every `comptime for` header's
  `paramfor_has_next`, so W1.21c is what loops wait on.
- W1.23's spread expansion also covers witness and method calls.

#### W1.21c's census (2026-12-18)

No `destroy-witness` refusal is left. The elaborator accepts 59,855
instances (45,625 parametric), 11,017 more than at W1.21b, and every
accepted one still exports to `mono`'s text; 3 fixtures fail at `mono`
itself. The R3317 probe loops elaborate whole, and `trait_defaults`
keeps only its W1.23 and W1.25 refusals and the callers they refuse.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `initializer-witness` | W1.21d | 442 | 151 |
| `drop-by-parts` | W1.21e | 7 | 7 |
| `call-spread` | W1.23 | 5,223 | 2,071 |
| `call-nested` | W1.24 | 739 | 136 |
| `function-value` | W1.24 | 37 | 28 |
| `call-removed-argument` | W1.25 | 278 | 144 |
| `callee-removed-forwards` | W1.25 | 8,410 | 1,517 |
| `application-refused` | callee | 2,181 | 664 |

Before the slice, `mono` folded 16,586 witnesses in 11,812 instances, and
lowered their destroys three ways: 9,775 calls through the reference, 5
reads and calls (`register_passable_one_field_lifecycle`,
`zero_sized_register_passable_argument`), and 7,315 `none`s. It left 34
destroys of `Variant` storage for `expand_by_type_drops`, which the
elaborator refuses for W1.21e. The folded index constant stays dead in
both copies' text (`List$mono$TInt.__deinit__`), as R3142 records.

Loops now unroll, which exposed three more sites:

- A `pop.global_constant` whose value holds a function symbol, which
  `mono` respells as the instance it names, is refused as
  `function-value` (W1.24), whether the symbol is in the template or its
  parameter closes to it.
- `spill_copied_value` read its reference while the op that made it was
  still borrowed, which panicked in `nested_def_capture_storage`; it is
  fixed.
- 599 struct instances differ from `mono`'s declaration, up from 458:
  more accepted instances meet one name first with another origin, as
  R3316 records.

What it changes in W1.21d to W1.25:

- `application-refused` falls from 3,981 instances to 2,181, and what
  blocks the unrolled loops is now W1.21d's, W1.23's, and W1.25's.
- W1.21e owns the destroys `mono` takes apart by their parts.

#### W1.21d's census (2026-12-18)

No `initializer-witness` refusal is left. The elaborator accepts 60,718
instances (46,437 parametric), 863 more than at W1.21c, and every accepted
one still exports to `mono`'s text; 3 fixtures fail at `mono` itself. The
R3322 probe (a `Ts[i]()` in a loop over `Int`, `Bool`, `Float64`, and a
`T()` at `Int`) elaborates whole.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `drop-by-parts` | W1.21e | 7 | 7 |
| `call-spread` | W1.23 | 5,224 | 2,071 |
| `call-nested` | W1.24 | 744 | 138 |
| `function-value` | W1.24 | 37 | 28 |
| `call-removed-argument` | W1.25 | 278 | 144 |
| `callee-removed-forwards` | W1.25 | 8,475 | 1,517 |
| `callee-refused` | callee | 11,387 | 1,100 |
| `application-refused` | callee | 2,341 | 677 |

Before the slice, `mono` folded 556 calls at template time and 58 per
clone, summed over its instances:

- 107 scalar zeros (63 at template time, 44 per clone);
- 455 member calls (441 and 14), led by `AHasher` and
  `DefaultHashBuilder`, which `Dict` and `Set` build;
- 16 value copies, each reading its addressed source first, and 15 copy
  initializers' calls, all at template time.

No program in the subset can spell a `copy=` construction a clone binds
(`Ts[i](copy=a)` does not check), so the per-clone read is ported with the
fold that shares it and no fixture reaches it. No corpus program reaches a
call `mono` leaves unfolded.

The instances the slice lets through reach no construct without an owner.
`callee-refused` and `application-refused` grow because the newly built
instances now reach their own W1.23 to W1.25 callees, and 646 struct
instances differ from `mono`'s declaration, up from 577, as R3316 records.

#### W1.21e's census (2026-12-18)

No `drop-by-parts` refusal is left, and every accepted instance still
exports to `mono`'s text; 3 fixtures fail at `mono` itself. The 7
instances it refused are now refused only as `callee-refused`, since each
destroys a payload whose destructor waits on a later slice:
`String.__deinit__` on W1.25 (`ThinAllocation.unsafe_with_layout`) and
`variant_payload_moved_in`'s `D.__deinit__` on W1.23 (its `print`). So the
elaborator still accepts 60,718 instances (46,437 parametric), and
`callee-refused` grows by those 7, to 11,394 in 1,101 fixtures. A program
whose payloads' destructors elaborate (`Variant[D, Int]` and
`Variant[D, E]` of quiet structs, in
`elaborates_a_variant_destroy_by_parts_like_mono`) elaborates whole like
`mono`, `set` and `__deinit__` included.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `call-spread` | W1.23 | 5,224 | 2,071 |
| `call-nested` | W1.24 | 744 | 138 |
| `function-value` | W1.24 | 37 | 28 |
| `call-removed-argument` | W1.25 | 278 | 144 |
| `callee-removed-forwards` | W1.25 | 8,475 | 1,517 |
| `callee-refused` | callee | 11,394 | 1,101 |
| `application-refused` | callee | 2,341 | 677 |

The 7 `not-a-generator-op` refusals, in compile-time fragments
(`$comptime$main$c0` and three `$comptime$names$c0`), are those of the
W1.21c and W1.21d censuses. The struct declarations differing from
`mono`'s are counted per name, which R3316 records, and that count moves
between runs of the same tree: 661 and 663 in two runs of this one.

#### W1.23's census (2026-12-18)

No `call-spread` or `pack-concat` refusal is left, no fixture fails at
the elaborator, and every accepted instance still exports to `mono`'s
text; 3 fixtures fail at `mono` itself. The elaborator now accepts 119,556
instances (101,961 parametric), up from 60,718. The 66 fixtures whose
intrinsic spreads failed the run when the refusals were only lifted, 65
by checking an intrinsic before its pack was expanded and 1 by a
`kgen.struct_concat` left in a compile-time fragment, elaborate like
`mono`.

No more fixtures become whole: `print`, which every fixture reaches, now
stops at W1.24's `call-indirect` (its integer formatting) and W1.25's
removed forwards. The one whole fixture is still
`origin_delegated_call_with_arguments`.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `call-nested` | W1.24 | 748 | 141 |
| `call-indirect` | W1.24 | 6,199 | 1,934 |
| `closure` | W1.24 | 20 | 8 |
| `function-value` | W1.24 | 37 | 28 |
| `call-removed-argument` | W1.25 | 356 | 181 |
| `callee-removed-forwards` | W1.25 | 19,535 | 2,079 |
| `not-a-generator-op` | none | 7 | 4 |
| `callee-refused` | callee | 59,218 | 2,081 |
| `application-refused` | callee | 2,116 | 677 |

The 7 `not-a-generator-op` refusals are those of the earlier censuses.
The struct declarations differing from `mono`'s beyond their member rows
are 1,264; each sampled one is a `Pointer` declaration shared between
applications or an origin argument inside a field type, R3316's cases.

#### W1.24's census (2026-12-18)

No `call-nested`, `closure`, or `function-value` refusal is left, no
fixture fails at the elaborator, and every accepted instance still
exports to `mono`'s text; 3 fixtures fail at `mono` itself. The
elaborator now accepts 136,060 instances (118,255 parametric), up from
119,556. Naming a constant whose parameter closes to a function symbol
(`print`'s `param(get_digit_value)`), which the elaborator had imported
unnamed, now demands that instance too, as `mono` does.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `call-indirect` | W1.24b | 6,263 | 1,938 |
| `call-removed-argument` | W1.25 | 359 | 182 |
| `callee-removed-forwards` | W1.25 | 20,349 | 2,082 |
| `not-a-generator-op` | none | 7 | 4 |
| `callee-refused` | callee | 61,253 | 2,085 |
| `application-refused` | callee | 2,116 | 675 |

Indirect calls moved to W1.24b: they bind a known callee, rewrite the
calls that stay indirect, spill a `deinit` receiver among the method-call
postludes, and erase the callable definitions nothing reads, a slice's
work of their own. The one whole fixture is still
`origin_delegated_call_with_arguments`, since `print` stops at
`call-indirect`. The struct declarations differing from `mono`'s beyond
their member rows are 1,647, up with the declarations whose rows now
agree; the sampled ones are R3316's origin and `Pointer` cases, as before.

#### W1.24b's census (2026-12-18)

No `call-indirect` refusal is left, and the generators `mono`'s output
reaches hold no op the census counts. No fixture fails at the elaborator,
and every accepted instance still exports to `mono`'s text; 3 fixtures
fail at `mono` itself. The elaborator now accepts 142,239 instances
(124,395 parametric), up from 136,060. `print`'s integer formatting
(`process_digits` through `get_digit_value`'s instance) binds as a direct
call, so W1.25's removed forwards now stop nearly every fixture alone.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `call-removed-argument` | W1.25 | 360 | 183 |
| `callee-removed-forwards` | W1.25 | 20,368 | 2,085 |
| `not-a-generator-op` | none | 7 | 4 |
| `callee-refused` | callee | 61,706 | 2,085 |
| `application-refused` | callee | 2,099 | 673 |

The one whole fixture is still `origin_delegated_call_with_arguments`. The
7 `not-a-generator-op` refusals are those of the earlier censuses. The
struct declarations differing from `mono`'s beyond their member rows are
847; the sampled ones are R3316's origin and `Pointer` cases, as before.
The one `deinit` receiver the corpus spills (`instance_method_value`'s
`main`) is in an instance W1.25 still refuses for its reduced calls, so
`tests/dialect_test.rs`' `elaborates_indirect_calls_like_mono` pins it.

#### W1.25's census (2026-12-18)

No `call-removed-argument` or `callee-removed-forwards` refusal is left. Of
2,089 fixtures, 2,086 are counted and 2,081 elaborate whole, up from one;
every accepted instance exports to `mono`'s text. The elaborator accepts
262,264 instances (231,905 parametric) of the 262,675 `mono` makes. The 3
fixtures `mono` fails (`iterator_bounds`, `list_from_iterable`, and
`span_mutable_converts_to_immutable_view`, each an output the verifier
refuses) fail the elaborator with the same text.

| Refusal | Owner | Instances | Fixtures |
|---|---|---|---|
| `not-a-generator-op` | none | 8 | 5 |
| `application-refused` | callee | 8 | 5 |

The 8 refusals are R900's lifted bodies that keep variable slots, now
including `comptime_local_display_applications`' `$comptime$main$c10`,
which reflects a local's field names. Over `assets/type_error` and
`assets/runtime_error`, all 162 fixtures that `mono` fails fail the
elaborator with `mono`'s text. Without `mono`'s instance checks, 7
elaborated where `mono` failed: 5 atomic orderings an op refuses, a
laneless SIMD lane, and a SIMD width the verifier refuses. 4 more failed
without naming their template. The struct declarations differing from `mono`'s beyond their
member rows are 3,442, R3316's origin and `Pointer` cases; 25 lack
member rows `mono` has.

#### W2: the pre-elaboration pipeline runs on `kgen.generator`

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W2.1 | R3258 (landed 2026-12-19) | What a generator's body reads of its parameters and arguments. Corrects W2.2 to W2.6 first. Landed as the argument half, upstream's `identifyUnusedArguments` over ops (`transforms::unused_arguments`), with no callee's removals at hand. The candidates are the declaration's question, which MIR's `unused_arguments` now shares (`argument_candidates`). The rest is W2.1a to W2.1c. | Same answers as MIR's on all 19,279 program generators the elaborator imports from 2,119 `assets/ok` and `assets/ownership_ok` fixtures, through a temporary probe in `elaborate_generators` (2 fixtures never reach it: R3180's `initializer_value` and a timeout), and on the 41 `remove-unused-params` and `inline-parametric` cases that import (`dialect_census`). | W1.33 |
| W2.1a | R3344 (landed 2026-12-19) | An argument passed on to a callee's removed argument, or back to the function itself, is no use. Landed as `identify_unused_arguments` taking each callee's removals: the operands a `kgen.call`, a resolved `mojito.call_method`, or a resolved `mojito.operator_call` passes for them, and what only computed one, as MIR's `without_removed_argument_forwards` erases it, with the self-recursion assumption narrowed until it holds. MIR's half is `unused_arguments_through_calls`, which the pass now calls. A subscript holds no op, as the import refuses it. | Same answers with each callee's removals at hand: on all 18,741 program generators of 2,121 `assets/ok` and `assets/ownership_ok` fixtures, imported as `remove-unused-params`' first run reads them, through a temporary probe at the program seam, both with the removals that run recorded (192 generators discounted, 8 self-recursive) and with every callee removing each candidate (766 discounted); and on the cases of `dialect_census` that import. | W2.1 |
| W2.1b | R3345 (landed 2026-12-19) | The parameter census over every type and attribute an op holds, a struct read by its layout, with no callee's removals at hand. Landed as `transforms::unused_parameters::identify_unused_parameters`: each op read as the MIR instruction it stands for (`export::export_instruction`) and each value's type as its MIR type, through MIR's own walk driven value by value (`mir::ParameterReads`), so the two censuses share one walker; the op's kind decides what is read whole (a member-running op, a constant, a compile-time condition or sequence, a declared callee's parameter arguments, an `hlcf.match`'s contents), with the copy, move, drop, lifecycle-call, and binder-slot reads. | Same answers as MIR's `unread_parameters_of` with no removals on all 19,302 program generators of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures (2,686 with an unread parameter, in 740 fixtures), through a temporary probe in `elaborate_generators` on a release build, and on the cases of `dialect_census` that import. | W2.1 |
| W2.1c | R3346 (landed 2026-12-19) | The census through callees: members, lifecycle members, nested and lifted bodies, forwards, and self-recursion. Landed as `identify_unused_parameters` taking the generator's removed arguments and each callee's removals (`CalleeRemovals`), and answering MIR's `ForwardedParameters`, the unread parameters and the callees relied on. It reads the body without the generator's own removed arguments, their retired spills, and each call's forwards to a callee's removed argument or parameter, the erasures R3344's view (`transforms::forward_view`) makes, under the reduced declaration, each rewritten op read as MIR's views rewrite its instruction (`mir::{drop_removed_argument_operands, drop_removed_parameter_arguments}`), with the self-recursion assumption (`mir::recursive_call`) narrowed until it holds. MIR's half is `unread_parameters_through_calls`, the loop the pass now calls. The driver's `targets` filter, `nested` map, and `full` rule stay with W2.2. | Same answers as MIR's `unread_parameters_through_calls` over the same reduced body, unread parameters and relied-on callees both, on all 19,302 program generators of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures, through a temporary probe in `elaborate_generators` on a release build: with the removals `remove-unused-params` recorded (628 generators read differently from the census with no removals, in 221 fixtures) and with every callee removing each candidate (893, in 331 fixtures); and on the cases of `dialect_census` that import. | W2.1b |
| W2.2 | R3259 (landed 2026-12-19) | `remove-unused-params`, and `eliminate-dead-symbols` over generators. Landed as `transforms::remove_unused_params` over a module of generators: MIR's walk and census closures, the records on each `mojito.body`, the `_REMOVED_ARG` clones, and the rewrite of each direct call of a program generator to its clone, with what only computed a dropped operand erased. The call-graph readers it shares with MIR moved to `mojito_mir::mir::call_graph`. `eliminate-dead-symbols` over generators reads the module as the program it stands for, through MIR's generic walk, moved to `mojito_mir::mir::symbol_liveness`. A package callee's removals and the rewrite of its calls stay MIR's (R3261). The one `eliminate-dead-symbols` golden does not import (R3263). A `lit.try`'s error slot now keeps its allocation in the forward view, as MIR's `try` reads it. | The 9 `remove-unused-params` goldens that import. Through a temporary probe at the program seam, on all 2,121 `assets/ok` and `assets/ownership_ok` fixtures: MIR's records and bodies on all 17,961 program generators with no package body read (4,099 remove something). With the package read, 33 records differ, all R3261's. `eliminate-dead-symbols` leaves MIR's functions, structs, member tables, and declarations on every fixture, before `remove-unused-params` (129 functions and 124 structs erased) and after it (506 functions). | W2.1a, W2.1c |
| W2.3 | R3260 (landed 2026-12-19) | `inline-parametric`: what it admits, and the substitution of parameters. Corrects W2.4 first. Landed as its price of a body before elaboration on a `kgen.generator` (`transforms::inline_cost`, the op kind deciding the price, as upstream's `InlineParametric` meets only generators and `AutomaticInline` only funcs): the value offset, a `kgen.param_assert` on an open condition, no register-passable discount, a package callee's owned operands by the program's declarations, and a call through a witness or a method read as the MIR instruction it stands for (`mojito_mir::mir::typed_owned_operands`). The rules both copies read moved to `mojito_ir::inline_cost` (`INLINE_SIZE_BOUND`, `returns_value`, `open_condition`, `closed_condition`, `verifier_assert`). The pass is W2.3a to W2.3f. | MIR's `inline_cost(.., false)` on all 108 `inline-parametric` cases (`dialect_price`: the 32 that import priced alike, the 76 refused), and the same price on every program generator of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures, imported as each of the pipeline's two `inline-parametric` runs reads them (17,476 at index 5, 17,198 at index 14), through a temporary probe at the program seam on a release build. That probe found a package callee's owned operands, which the module holds no op for. | W2.2 |
| W2.3a | R3347 (landed 2026-12-19) | The pass over generators for a callee that binds nothing, at a direct `kgen.call`: the walk, the admission by W2.3's price, the splice in MIR's order, and the post-splice steps. The harness's `PARTIAL` list. Landed as `transforms::inline_parametric` over `callees::ProgramGraph`, the walk `remove-unused-params` now shares, splicing through `inline_region`'s generator mode (`Splicing::Generator`: MIR's register numbering, a constructor's `out` slot), then `forward_view::erase_unread`, `record_lowered_callees`, the resolved methods' direct calls, and `simplify_cf::fold_inlined_scopes`. The binding rule (`binding_of`), the owner reads (`call_owner`, `owner_instance`), the caller's scope, and `name_spliced_lifecycles` moved to `mojito-mir`. Contrary to this plan, `call_resolved_methods` does change a caller after a binds-nothing splice, so its plain shape is ported; the rest of it and `name_spliced_lifecycles` are checked against MIR's copy and recorded (R3348, R3349). The forward view now keeps the function's own error-slot allocation, as MIR counts it read. | The importable cases whose spliced callees bind nothing and are called directly, and the six the plan named. Through a temporary probe at both `inline-parametric` seams of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures with no package read, every generator with no kept call is left as MIR's pass leaves it: 17,476 at index 5 (859 rewritten) and 17,198 at index 14 (14 rewritten). The 622 that differ all keep a call for a binding or a fresh splice. | W2.3 |
| W2.3b | R3348 (landed 2026-12-19) | A resolved `mojito.call_method`, a `kgen.call_indirect` through a capture-free closure, and a raising callee called with no raise edge. Landed as `splice_method`: a resolved method call of a member taking its receiver, adapting no returned reference, is tried as the member's `kgen.call` (`method_calls::method_as_call`), standing after the method op and read in its place, and the method op is restored when the splice keeps the call, as MIR's `direct_call` restores its instruction. Contrary to this plan, the other two shapes were withdrawn from MIR's copy rather than ported: upstream's call graph holds `kgen.call` edges alone, `canonicalize`'s `fold_known_callees` already makes a call through a known closure direct, and the lowering omits a raise edge only where the call cannot raise; a census of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures and every golden found neither arm splicing anything (`docs/non-goals.md`). `Unported::{CallShape, RaiseWithoutEdge}` are gone. | `default_wrapper` and `deinit_through_mut_param` match. Through the temporary probe at both `inline-parametric` seams with no package read, the 622 generators that differ are exactly R3347's, each keeping a call for a binding, an owner, a fresh splice, or lifecycle naming; seven more differ only in MIR's register count, which R3350 owns. | W2.3a |
| W2.3c | R3349 (landed 2026-12-19) | Binding a callee's own parameters over the cloned region, upstream's `AttrTypeReplacer`, with `Instantiation` moved to `mojito-mir`. Landed as `transforms::instantiation::instance`: the generator cloned, every value type settled and instantiated, and every attribute holding a type or a parameter replaced by MIR's `Instantiation` (an attribute of any other kind fails the instance by name), then the binding's reads run in MIR's `instantiated` order as the shared per-instruction rules now in `mojito_mir::mir::instantiation` (`record_selecting_bound`, `fold_parameter_constant`, `purge_closed_comptime_arm`, `forget_spelled_bound`, `adopt_callee_binders_of`). `inline_region` types the splice by the instance's declaration and binds each operand as the template takes it (`inlining_utils::Instance`). The parameter-constant folds W2.3e named landed here, and a call whose instance a witness fold or a bound type's construction would change is recorded as `Unported::WitnessFold`. `name_spliced_lifecycles` over ops was split out as W2.3c2. | The nine binding cases the entry named, `callable_symbol_binder`, and `simd_witness_unrecorded` match. Through the temporary probe at both `inline-parametric` seams of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures with no package read, 19,023 of 19,600 generators at index 5 are left as MIR's pass leaves them; the 574 that differ each keep a call for an owner, a fresh splice, a witness fold, or lifecycle naming, but R3350's seven, and all 134 instances replaced their sites as MIR's walk does. | W2.3b |
| W2.3c2 | R3353 (landed 2026-12-19) | `name_spliced_lifecycles` over ops: a lifecycle call a splice makes concrete named as MIR's copy names it. Landed as `transforms::spliced_lifecycles::name_spliced_lifecycles`, run after `record_lowered_callees` in MIR's steps and order: a variant payload's and a result adapter's constructor named, each `mojito.drop_reg` whose type names a destructor its call, each `mojito.value_copy` and `mojito.value_move` whose type names its constructor that constructor's call with the struct arguments it restates (every copy's source read before any is lowered), every `kgen.call`'s result slot, and each trivial site forwarded. The per-site rules moved to `mojito-mir` (`constructor_call_arguments`, `forwards_trivially`), and a member is typed by its declaration (`callees::declared_signature`), which now types a package method's call too. MIR's destroy lowering after a splice waits on W2.3e's fold. `Unported::LifecycleNaming` is gone; the method-call shapes the port leaves are recorded as `Unported::MethodCalls` (W2.3e2). | `generic_type` matches. Through the temporary probe at both `inline-parametric` seams of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures with no package read (3 fail at `HEAD` before the seam), 19,025 of 19,597 generators at index 5 and 19,316 of 19,319 at index 14 are left as MIR's pass leaves them, `initializer_value`'s and `always_inline_nodebug_generic_calls`'s `main` among them. Each that differs keeps a call for an owner, a fresh splice, or a witness fold, but R3350's seven, which differ in MIR's register count alone; no caller records `MethodCalls`. | W2.3c |
| W2.3d | R3350 (landed 2026-12-19) | The fresh-splice record, pass-local, and its price. Landed as `FreshSplice<R>`, generic over its register, the dialects' run keeping a `FreshSplice<Value>` per splice of each generator (`InlineParametricRun::fresh`), built at the splice by `transforms::inline_cost::fresh_splice` from the callee's own records, read through the splice's clone mapping (and an instance's records through `Instanced::Bound`'s), and the held addresses at their roots among the caller's conversions as the walk found them. `transforms::inline_cost::inline_cost` reads it as MIR's price reads `MirFunction::fresh_splices`: `fresh_surcharge`, a closed `comptime assert` one, and untouched slots and register-passable results free, over op walks restating MIR's. The record's assembly, weights, binder rule, and `CarriedBinders` moved to `mojito_ir::inline_cost`, shared by both copies. MIR's register count no longer counts a record's registers (`register_bound`), which nothing counts while one lives. `Unported::FreshSplice` is gone. | `overwritten_in_both_arms_priced` matched already and held no fresh splice, so the stop became the new `fresh_splice_priced`, whose kept call the record alone decides (48 with its records, 29 without), and the `dialect_fresh_price` trial, which prices every function of the importable goldens alike after each side's run (18 with records). Through the temporary probe at both `inline-parametric` seams of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures with no package read (3 fail at `HEAD` before the seam), 16,918 of 17,477 generators at index 5 and 17,195 of 17,198 at index 14 are left as MIR's pass leaves them, register count included; each that differs keeps a call for an owner (R3352) or a witness fold (R3351), and none differs in its register count alone. Every one of the 940 generators holding records whose bodies match prices alike on both sides. | W2.3c |
| W2.3e | R3351 (landed 2026-12-19) | The witness, destroy, and construction folds a binding opens (the parameter-constant folds landed in W2.3c), and callable value binders. Landed in `transforms::instantiation::bind`, in MIR's `instantiated` order: each initializer witness call constructed through MIR's `construct_initializer` and imported in its place (`transforms::initializers::construct_initializers`, `import::import_instructions`, `location::locate_imported`, the last two shared with the elaborator), each closed destroy witness call given MIR's index constant (`lifecycle_calls::fold_destroy_witness`), and each witness lookup folded by `mojito_mir::mir::instantiation::fold_witness_at`, its op made again from the instruction it writes. `Instanced::Bound` carries MIR's register count past the folds to the splice. The closed destroys are lowered after the drops in `name_spliced_lifecycles` (`lower_destroys`, by `destroy_lowering` outside an instance), and the sweep keeps their index as MIR's destroy reads it (`lifecycle_calls::is_destroy_index`, R3142). Callable value binders needed no port: `Instantiation::bind` binds one from the function symbol the call carries, which W2.3c ported. `Unported::WitnessFold` is gone. | `bound_witness`, `construct_type_param`, `lowered_generic_destroy`, `simd_witness`, and `lowered_function_value_arguments` match; `lowered_generic_constructor` stays `PARTIAL` for its owner (W2.3f). Through the temporary probe at both seams of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures with no package read, 19,042 of 19,598 generators at index 5 and 19,316 of 19,319 at index 14 match MIR's pass, and every one that differs keeps a call for an owner (1,524 and 88 calls); the four callers R3349 deferred for a witness fold or construction match but `always_inline_nodebug_type_construction`'s `main`, which keeps three owner calls. No instance folding a destroy is reached yet: each keeps its call for an owner. | W2.3d |
| W2.3e2 | R3354 (landed 2026-12-19) | The resolved method calls MIR's `call_resolved_methods` calls after a splice in shapes the port kept: compile-time arguments, a reference result's adapter, a mutable receiver lent immutably, a call through a bound. Landed in MIR's order, now resolving the calls before `name_spliced_lifecycles` on both copies, so a reference result's copy is a lifecycle site like any other (MIR had left a named `value.copy` in a lowered body, which its debug verifier refused for a non-trivial element: `next(iter(List[String]))`). `transforms::method_calls::call_resolved_method` makes a method call its member's `kgen.call` as MIR's `as_call` does, lending a `ref self` receiver (`lend_immutably`, retyping the value) and reading an adapted reference result (`read_reference_result`, placed by `postlude_placement`); a call through a bound is remade through `instantiation::remake` by the now-public `mojito_mir::mir::as_witness_call`. `Unported::MethodCalls` is gone. | The 7 `main`s R3353's census found are package splices of std's `next`, `iter`, `map`, and `repr`, which no probe without the package reaches, so they moved to W2.4 (R3261). The stop became `assets/ok/always_inline_resolved_method_calls.mojo`, whose `main` holds the three reached shapes and matches at both seams, and the real-compile goldens `resolved_method_reference_result` and `resolved_method_lent_receiver`, which pass every dialect trial. Through the temporary probe at both `inline-parametric` seams of all 2,121 `assets/ok` and `assets/ownership_ok` fixtures with no package read, 19,041 of 19,597 generators at index 5 and 19,315 of 19,318 at index 14 are left as MIR's pass leaves them, the same 556 and 3 differing as at R3351, each in a caller recording `Owner`; no program reaches a call through a bound. | W2.3e |
| W2.3f | R3352 (landed 2026-12-19) | Owner binding. Landed as the owner `Walk::binding` already read (`call_owner`, `owner_instance`) passed on to `Instantiation::new`, which already bound an owner's type, value, origin, and `mut=` binders, so nothing moved: `read_members`, which rewrote a slot read through the receiver, was dead since every body is lowered before the pipeline (R2874), and is deleted with `Instantiation::members` and `OwnerInstance::fields`. The binding exposed a replacer that kept a rewrite only when its `Debug` spelling changed, which a `ParamExpr`'s omits its binder's owner from: `Const` is now `PartialEq` and compared structurally, and the instruction rules (`record_selecting_bound`, `forget_spelled_bound`, `adopt_callee_binders_of`, `fold_witness_at`) report whether they rewrote. `Unported::Owner` and `PARTIAL` are gone. | All 36 importable cases match, the new `owner_binder_same_name` among them (35 before it; the entry counted 33). Through the temporary probe at both `inline-parametric` seams of all 2,122 `assets/ok` and `assets/ownership_ok` fixtures with no package read, every generator at both indices is left as MIR's pass leaves it, with no call kept for want of a port: the closed destroys R3353's census found behind the owner refusal are spliced and lowered. | W2.3e, W2.3c2, W2.3e2 |
| W2.4 | R3261 (landed 2026-12-19) | Its package callees, cycles, and memo. Landed as the package seam's reader, `transforms::callees::{PackageSeam, PackageCycles, PackageCallee}` and the private `PackageCallees`: both passes take a seam (the package's bodies, the running pass's `PIPELINE` index, and MIR's `package_successors`), and call the same `PackageBodies` cycle walks and memo MIR's `Callees` calls, under the pass name both copies share. `inline-parametric` reads a callee the module does not define as MIR's `Callees::body` does, imported into the module on first reach (`import::import_package_callee`: the staged body, MIR's untrimmed register count, and its fresh-splice records over its values), answered by `Callees::insert`, and erased when the run ends. `remove-unused-params` rewrites each program call of a package callee whose own run removed an argument to the package's clone before each body's run, as MIR's `rewrite_package_calls`. Two binding rules the package's bodies alone reach landed with it: a `kgen.struct_gep`'s parameter index closes to an integer as MIR's `visit_field_index` closes it (`Replacer::field_index`), and an instance's `mojito.pointer_convert` whose types closed to a reference and its own pointer becomes the `lit.ref_to_pointer` the import picks (`import::repick_pointer_conversion`, moved from the elaborator). The probe: a temporary block in `pre_elaborate_program` before each call-graph pass, with a temporary `mojito-dialect` dependency of `mojito-analysis`, ran MIR's pass with and without the package, imported the program with its fresh-splice records cleared, ran the dialects' pass with and without the seam, verified each top-level op, and compared each exported program function's text with MIR's, over every `assets/ok` and `assets/ownership_ok` fixture in release, 12 at a time. | `inline-parametric/lowered_tuple_members`, rewritten from a real compile, imports and pins the closed index. Over all 2,122 fixtures with the package read: `inline-parametric` leaves 19,613 of 19,613 generators as MIR's at index 5 and 19,322 of 19,330 at index 14 (W2.4a's 8), and `remove-unused-params` 20,088 of 20,125 at index 0 (W2.4b's 37) and every one at indices 6, 12, and 18. Every op verifies but 2 fixtures' `main` (W2.4c); no import or run fails, and no function is missing or extra. Without the package, every generator matches but W2.4b's 5. MIR read 228 calls of a callee with removed arguments that it kept, as the dialects do (`docs/non-goals.md`). | W2.3f |
| W2.4a | R3355 (landed 2026-12-19) | A never-returning splice's scope result, typed `Never`, where MIR's has none. Both splices give the scope the call's result; the difference was the caller sweep after them. Landed as `forward_view::Body::erase_forward_chains` and `apply_exits` dropping an unread `hlcf.if` or `hlcf.loop` result whatever its exits carry, as MIR's `prune_unread_results` and upstream's `RemoveUnusedLoopResults` do, so a loop no `break` leaves loses its unread `Never` result (`tests/mir_passes/inline-parametric/never_returning_scope_result`). The package-read probe over all 2,122 `ok` and `ownership_ok` fixtures matches 19,330 of 19,330 generators at index 14 and every one at index 5; `remove-unused-params` differs only in W2.4b's 37 at index 0. | W2.4's probe matches every index-14 generator. | W2.4 |
| W2.4b | R3356 (landed 2026-12-19) | The values the dialects' rewrite of a call to a `_REMOVED_ARG` clone keeps and MIR's erases: an error slot's allocation and a destroy's index constant. MIR was right in both: it reads a function's own error slot once per error return, and a destroy's index only between the inliner's binding and `name_spliced_lifecycles`. Landed as `forward_view::Body::erase_forward_chains` keeping the function's own slot only when a `lit.error_return` stands in the body, no error slot going by the store-only rule, and `Body::destroy_indexes`, the index constants an `inline-parametric` run minted (`lifecycle_calls::is_destroy_index` over the ops the run added), as the only ones `Body::erasable` keeps; every other view passes none. Goldens from real compiles: `remove-unused-params/lowered_unread_error_slot`, `remove-unused-params/lowered_dead_destroy_index`, and `inline-parametric/lowered_dead_destroy_index`, the last a third site the W2.4 probe cannot see. | W2.4's probe, over all 2,122 `ok` and `ownership_ok` fixtures, with and without the package: every generator matches at all six seams (`remove-unused-params` 20,125 and 20,096 at index 0, 19,709 and 19,671 at 6, 19,566 at 12, 19,337 at 18; `inline-parametric` 19,613 at 5, 19,330 at 14), and only W2.4c's 2 `VERIFYFAIL`s remain. | W2.4 |
| W2.4c | R3357 (landed 2026-12-19) | A bound `kgen.param_constant` whose value's type stayed open while its result closed, which the verifier refuses. The value was an `#interp.uninitmem` (`mem-2-reg`'s undefined `_mlir_value` field in std's empty `StaticTuple` constructor), and the binding was wrong, not the verifier: MIR's `Const::UninitMem` is typed by its register, so MIR's constant visit leaves it unchanged, and `Replacer::constants` skipped every constant MIR's visit left. Landed as `Replacer::constants` retyping a `kgen.param_constant`'s value by its replaced result, as upstream's `AttrTypeReplacer` replaces a typed attribute's type and `processParamConstantOp` retypes it, and `UninitMemAttr` dropped from the attributes `left()` passes, since every one is a constant `constants` consumes. A program callee reaches it as well as a package one. Golden from a real compile: `inline-parametric/lowered_uninitmem_binding`. | W2.4's probe verifies `index_list` and `static_tuple` at every seam, with and without the package, and every seam's summary is unchanged (`diff=0`); the trial over all 2,122 `ok` and `ownership_ok` fixtures kept R3356's per-seam counts with no `VERIFYFAIL`. | W2.4 |
| W2.5 | R3262 (landed 2026-12-19) | `PIPELINE` and `run_pipeline` on generators. Landed as `transforms::pre_elaboration::{PIPELINE, run_pipeline}`, a loop over MIR's list index for index (a `PackageSeam` borrows, and a pass manager holds `'static` passes), which `CompiledProgram::elaborated_mir` runs on `lit_lowered_mir`'s generators, imported with their source points, then exports for the elaborator to import again until W4. The rule the corpus needed first: a generator module declares none of its package's structs, so a pass now reads them through the context that loaded the package (`kgen::module::load_package`), as upstream resolves an imported symbol; without it `sroa` and `canonicalize` diverged on 1,326 fixtures. A package body's finished stages could not become ops, since a Pliron `Context` is per compile and not `Sync` while the package's bodies are process-wide: that is W2.5b, and W5.2 holds them as ops. Debug `--timings`: the `pre_elaboration` span grew from 1.06 to 1.16 s (`hello_world`), 2.88 to 3.64 s (`bound_generic_write_to`), and 2.62 to 3.72 s (`comptime_call_callee_shapes`), 5 to 10% of each compile; import and export take 1 to 51 ms. | Concrete programs the same up to value numbering on 2,113 of 2,122 `assets/ok` and `assets/ownership_ok` fixtures, 3 failing alike (R3204, R3205), and `initializer_value` now elaborating (MIR's `canonicalize` had left it calls without a result slot). 5 differ beyond numbering, as the planning probe found. Objects byte-identical to `HEAD` at `O0` on the 13-fixture sample but `reflection_source_location`, whose closed `kgen.source_loc` now folds before elaboration, as upstream's `SourceLocOp::fold` does, and `initializer_value`. | W2.4, W2.4a, W2.4b, W2.4c |
| W2.5b | R3358 (landed 2026-12-20) | An imported package's bodies finish through the dialects' pipeline, each in a private context, its stages exported into the shared `FinishedPipeline`. Landed as `transforms::pre_elaboration::finish_package_body`, which the root's `package::finish_package_body` hook runs: the call-graph passes' package-caller mode (`SeamCaller::PackageBody`, MIR's `Callees` without a program: `remove-unused-params` reads package callees' staged removals in its census and hands over the clone as `RemoveUnusedParamsRun::seed`, `inline-parametric` records their removed parameters after a splice), each `inline-parametric` stage carrying its splice records by register (taken before the run erases any) and MIR's register count, and a stage holding records counted changed by the next `mem-2-reg`, as MIR's drops them. Three rules the probe found came first: a `kgen.source_loc` counts the frames inlining added (`mojito_inlined_frames`) and folds only once they exceed `inlineCount`, as upstream's inliner counts it down, or `source_location()`'s own body folded before any caller's `nodebug` splice (family C); a `pop.call_llvm_intrinsic` whose flag a binding closed as an expression reads as closed, so an unread one closed false is dead, as MIR's is (family B); and every package-seam import places its sites (`locations::package_locate`). Family A, `sroa` splitting what MIR's keeps, was the probe running in program mode: with the package-caller modes the census removes MIR's parameters, and both `sroa` gates refuse alike. Release `--timings`, the top-level `package.body.finish` spans: 105 to 213 ms (`hello_world`), 330 to 624 ms (`bound_generic_write_to`), 241 to 450 ms (`comptime_call_callee_shapes`); whole compiles 170 to 277, 653 to 947, and 868 to 1,092 ms. Most of it is exporting the module, once per call-graph pass (`ProgramGraph::build`) and once per stage, which W5.2 removes. | `finish_package_body` runs no MIR pass after `lower-lit`. A comparing oracle over 2,122 `assets/ok` and `assets/ownership_ok` fixtures, each body finished by both copies from MIR-finished callees, matched all 2,087 bodies reached, with no refusal or verifier finding: the finished bodies, the stages at indexes 5 and 14, and the clone seeds up to value numbering and metadata order, and the stage indexes, removals, splice-record counts, and clone indexes exactly; 3 fixtures fail alike on both (R3204, R3205). Objects byte-identical between the seams on a 17-fixture sample. | W2.5 |
| W2.6 | R3263 (landed 2026-12-20) | Delete the MIR function passes. Their goldens become dialect text, the 95 inputs the import refuses rewritten from real compiles first. Landed as `tests/dialect_passes` (`tests/dialect_pass_test.rs`): 315 cases in dialect text, read by `dialect::print::parse_module` and printed by `print::named_text`, values keeping their `r<N>` names, and `mojito opt` over dialect text, or over MIR it imports (`--emit-dialect`). Every MIR pass after `lower-lit` is deleted, with `ConcretePipeline` and `package_successors` moved to the dialects. Contrary to this plan, the refused inputs were deleted with their pass rather than rewritten first: they never ran on the dialects, so no coverage of the remaining copy was lost. `unreached_generics` was rewritten from a real compile (`scripts/trim-mir-artifact`), and the other 94 were rewritten so by R3359 to R3361. | No MIR pass after `lower-lit` remains. | W2.5, W2.5b |

#### W3: ownership, drops, and `lower-lit` run on `lit`

The first three slices register every form with no op today
(`Family::Absent` in `crates/mojito-dialect/src/inventory.rs`), so none is
found one session at a time.

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W3.1 | R3264 (landed 2026-12-20) | Ops for slots and places. Corrects W3.2 to W3.12 first. Landed as `crates/mojito-dialect/src/lit/var.rs` and `mojito/slot.rs`, through `import_parametric_program` and `round_trip_parametric` (`Shadow::Parametric`), which no pipeline calls yet: a body keeping its slots binds each parameter slot as an entry argument (`mojito.slots`) and declares each other one as a `lit.var.decl` at the head of its entry block, a mutable `!lit.ref` to its type, as MIR's slot table is the function's; `var.declare` is the `mojito.var_declare` gap. A `var.use` is a `lit.ref.load` or, moving, a `lit.load.consume`, a `var.store` a `lit.ref.store`, each carrying the form's own fields; a place is its root's reference and one step op per projection, `lit.ref.struct.ger` for a field, a tuple element, or a parameter-indexed field, and the `mojito.ref_project` gap for a subscript, a variant payload, or a rebind, read by a `lit.ref.load`, `lit.load.consume`, or `lit.ref.store` carrying `mojito.place`. `tuple.make` is a `kgen.struct_create` carrying `mojito.tuple_make`, and a storage read `index.get` the `mojito.storage_get` gap. Contrary to the entry, `index.get` naming an accessor, `index.multi`, and `index.multi_set` get no op: MIR lowering names each as its accessor's call before it verifies, as upstream's parser does, so the registry refuses them as `Family::Rewritten`. | `lit::var::tests` and `mojito::slot::tests`. On the pre-drop MIR of every 25th `assets/ok` fixture, all 372 bodies the import takes round-trip exactly; the rest hold R3265's and R3266's forms (360), an error slot that is a variable (15, R3363), or a pre-drop lifecycle site naming its member (7, R3266). | W2.6 |
| W3.2 | R3265 (landed 2026-12-20) | Ops for references and loans. Landed as `crates/mojito-dialect/src/lit/pack.rs`, `lit/ownership.rs`, and `mojito/loan.rs`, through `import_parametric_program`. `ref.read` and `ref.write` are upstream's `lit.ref.load` and `lit.ref.store` carrying no access, through a reference no place's; `lifetime.keep_alive` is `lit.ownership.use` of its slot; `lit.ref.pack.create` and `lit.ref.pack.concat` are upstream's ops. Contrary to the entry, `ref.make` is not the place's reference alone: MIR's slot has no origin, so it is the `mojito.ref_make` gap over that reference, typed as the checker's reference (R3364). `loans.establish` and `interiors.invalidate` are the `mojito.loans_establish` and `mojito.interiors_invalidate` gaps, each slot they name an operand, each loan its place's reference after its steps. | `lit::pack::tests`, `lit::ownership::tests`, `mojito::loan::tests`, and `mojito::slot::tests`. On the pre-drop MIR of every 25th `assets/ok` fixture, 692 bodies round-trip exactly, up from 372, and none is refused for a W3.2 form; the rest hold R3266's forms (34), an error slot that is a variable (26, R3363), or a `scalar.cast` or a call recording captured-owner accesses (2, R3365 and R3366). Over the whole corpus 16,712 bodies round-trip exactly, and 3 more were refused for a discard slot with no type (R3367, since landed). | W3.1 |
| W3.2a | R3363 (landed 2026-12-20) | Error slots that are variables. Landed as `PayloadErrorSlot` in `crates/mojito-dialect/src/mojito.rs`: a raise edge's error operand is the slot's `!lit.ref`, and `mojito.body`'s `error_slot` and `mojito.try_error_slots` name a slot `Var(N)` where they name a register `Some(N)`, as upstream's `findNearestErrorSlot` returns a `lit.var.decl`. | `lit::var::tests`. On the pre-drop MIR of every 25th `assets/ok` fixture, no body is refused for its error slot: 692 bodies round-trip, 11 of them naming one, and the other 20 that name one hold R3266's ownership markers. | W3.1 |
| W3.3 | R3266 (landed 2026-12-20) | Ops for destruction and ownership markers. Landed as `crates/mojito-dialect/src/lit/ownership.rs` and `mojito/lifecycle.rs`, through `import_parametric_program`. `ownership.mark_initialized` and `ownership.mark_destroyed` are upstream's `lit.ownership.mark_initialized` and `lit.ownership.mark_destroyed` of the place, carrying its `mojito.place`, and `consume.var` is the latter of the slot carrying none, upstream's exit `mark_destroyed`. `drop.var` and `drop.place` are the `mojito.destroy` gap, and `pointer.take` and `pointer.destroy` the `mojito.pointer_take` and `mojito.pointer_destroy` gaps, since upstream calls the destructor on a `lit.load.consume`. A copy, a move, or a death names its member as `mojito_constructor` or `mojito_destructor`, refused only in a lowered body, as MIR's verifier refuses it. Drop elaboration now retires the registers its copy elision erases, whose stale types made 28 post-drop bodies fail to disassemble, and reads a move of a slot's whole value through `Rebind` steps as the slot's move, where it destroyed a conditional-type argument before moving it out (`tests/drops_test.rs`). | `lit::ownership::tests` and `mojito::lifecycle::tests`. On every 25th `assets/ok` fixture all 754 bodies round-trip exactly before drop elaboration and all 754 after, up from 703 and 407. Over the whole folder all 18,626 bodies round-trip in both phases. | W3.2, W3.2a |
| W3.4 | R3267 (landed 2026-12-20) | `lower-lit`'s op phase, upstream's `lowerLITOps`. Landed as `crates/mojito-dialect/src/transforms/lower_lit_ops.rs` over a module `import_parametric_program` made, which no pipeline runs yet, its oracle MIR's phase, now `mojito_mir::mir::lower_lit_ops` (`mir/lit_ops.rs`), split from the type phase (`analysis::lower_lit_types`). Each lifetime-only marker is erased with the place steps only it read; a `mojito.drop_reg` naming its destructor is its call; a `mojito.pointer_take` or `mojito.pointer_destroy` at index 0 is a `lit.ref.load` through an untracked `!lit.ref`, a destroy then its destructor's `kgen.call`, `Deinitable.__deinit__`'s `kgen.call_param`, or `none`; a `mojito.scalar_truth` is the `__bool__` body; and a reference pack is a `kgen.struct_create` or `kgen.struct_concat`. Each value made takes a fresh register in MIR's minting order. Both copies read MIR's decisions (`destroy_lowering`, `truth_lowering`, `untracked_reference_ty`). A death of a slot or a place naming its destructor is refused, since drop elaboration calls each it names. `markers_erased` held a closure capturing places, which the parametric import refuses (R1946 retires the form), and unresolved `binary` ops on `Int`, which `pop.cmp` refuses; it was respelled without them. | `transforms::lower_lit_ops::tests`, and a `dialect_ops` trial of each `lower-lit` case with output in `tests/mir_pass_test.rs` (the op phase on the dialects, the type phase on MIR): `markers_erased`, `symbolic_scalar_truth`, and `ref_pack_create` match. Over every post-drop body of all `assets/ok` and `assets/ownership_ok` fixtures, all 18,755 export to the text MIR's phase makes, 7,643 of them changed by it, with no refusal and no ownership op left: 19,019 keep-alives, 5,670 loan and 5,331 invalidation markers, 1,233 and 5,513 initialized and destroyed marks, 1,616 slot exits, 185 takes and 48 destroys through a pointer (16 naming a destructor), 55 truth tests, and 13,601 and 11 reference-pack creations and concatenations. | W3.3 |
| W3.5 | R3268 (landed 2026-12-20) | Its memory phase for slots, upstream's `lowerLITTypes`. Landed as `crates/mojito-dialect/src/transforms/lower_lit_types.rs`, with `transforms/lower_lit.rs` running both phases on each function, the type phase numbering its registers after the op phase's; no pipeline runs it yet. Its oracle is MIR's phase, which moved to `mojito_mir::mir::lower_lit_types` (`mir/lit_types.rs`) so the dialects' tests can call it. Each slot is a `pop.stack_allocation` placed where MIR's census places it: at its `mojito.var_declare`, opening the `comptime for` or `comptime if` arm holding every use, or in the entry prologue; a parameter bound by value is a fresh entry argument stored into its allocation, one bound by address the argument itself. Each access is a `pop.load` or `pop.store`, with the lifetime markers MIR writes, a slot's `mojito.destroy` its drop, and each copy and move is called or forwarded as MIR's `forward_trivial_copies_and_moves` does, with result slots passed. Contrary to the entry, places split off: their steps are W3.5b, so this slice lowers a whole-slot place's access and refuses a step, and the result slots W3.6 named landed here. Where MIR keeps an unlowerable body's slots, the dialects' copy refuses it naming the entry that ports the form, since a kept body is a shape the later dialect passes would have to carry. | `transforms::lower_lit_types::tests`, and a `dialect_lit` trial of `markers_erased` and `symbolic_scalar_truth` in `tests/mir_pass_test.rs` (the whole pass on the dialects). The oracle, a temporary hook in `CompiledProgram::lit_lowered_mir` that imports each drop-elaborated body, runs both phases on the dialects, and compares the export with MIR's `lower_lit_program` (kept as `target/probes/r3268/oracle.patch`), ran over every 4th `assets/ok` fixture and every `assets/ownership_ok` fixture: 1,479 bodies match exactly, none differs or fails to export, and 3,285 are refused, 1,279 for a place's step (R3370) and 2,006 for a reference, a reference binding, an access through a reference, or an error slot that is a variable (R3269). `nested_overloaded_operator_folds` timed out at 600 s in the debug build with or without the hook. | W3.4 |
| W3.5b | R3370 (landed 2026-12-20) | Its memory phase for places: the steps `lit.ref.struct.ger` and `mojito.ref_project` become `kgen.struct_gep`, `pop.array_gep`, `pop.offset`, `pop.variant_bitcast`, and `kgen.rebind` before the access. Landed as `crates/mojito-dialect/src/transforms/lower_lit_types/places.rs`, a port of MIR's `place_address` for places with no `through` slot and no reference-binding root (the rest is W3.6's), reading MIR's `field_index`, `index_constant`, and `spreads_open_pack`, now public. Beyond the five ops the entry named, a step writes `mojito.pointer_convert` and `pop.pointer_bitcast` (each step's container retyped), a `pop.load` of a stored pointer (a subscript of a `Pointer`), a `kgen.param_constant` (an array element's index), and `pop.cast_from_builtin` or `mojito.field_get` (a run-time index of `pop.offset`). Each load and store reads through an address typed as its value after everything its op made, as MIR's `typed_accesses` does, a move or drop of a place ends no lifetime unless it is a whole slot, and a drop of a slot or a place keeps the destructor it names. Contrary to the entry, the corpus spells no `ConstIndex`, `FieldAt`, `Variant`, or tuple `Index` step in a body free of references, at either seam: the oracle checked `Field` (3,990 bodies), `Index` of a `Pointer` (2 std bodies), and `Rebind` (1), and the other four are pinned against MIR by hand-built bodies only, W3.6's oracle being their first corpus check. | `transforms::lower_lit_types::tests`. The W3.5 oracle at both seams (`target/probes/r3370/oracle-seams.patch`, reverted), over every `assets/ok` and `assets/ownership_ok` fixture but `nested_overloaded_operator_folds` (2,121): 9,477 program bodies and 763 distinct std bodies `match`, the 3,712 and 281 the step refusal hid among them, with none refused for R3370 and no `differ`, `unverified`, or `unexported`; the rest are refused for W3.6's forms, in the same counts as before. | W3.5 |
| W3.6 | R3269 (landed 2026-12-20) | Its memory phase for references, by-address operands, and error slots that are variables. Landed in `crates/mojito-dialect/src/transforms/lower_lit_types.rs` and `lower_lit_types/places.rs`, a port of the rest of MIR's parametric `Lowering`: a `mojito.ref_make` is its place's address retyped (a whole slot holding an address re-borrowing the address it holds), an access through a reference a `pop.load` or `pop.store` of it, a place reached through a reference binding or a by-address parameter starts from the handle the slot holds (past the prefix a binding bound to a made reference records, read with MIR's now-public `projections_agree`), a by-address parameter typed as a reference stores its value's type, a raise edge writing a slot starts its lifetime and writes its address, which a `try` handler and the body name by register, and a call consuming a whole slot as its `deinit` receiver ends its lifetime after it. The census counts a place's `through` slot, a raise edge's slot twice, and a handler's twice, as MIR's does. Each place is read as MIR names it through `export::chain_place`, factored out of the export, and a by-address operand through `mojito::memory::passes_address_at`. Contrary to the entry: `call_addresses.rs` and `call_operands.rs` are the call-contract readers of every MIR phase, not `lower-lit`'s, and the concrete `lower-memory` pass in `lower_memory.rs` is not this slice's, so all three stay until W3.12; the read-through `place.load`, the aliased `var.use`, a `through` `Pointer` handle, `accessible`'s retyping, and a `pop.load` or `pop.store` already in a body are never spelled by the corpus and are pinned against MIR by hand-built bodies only; an atomic `pop.load` or `pop.store` is MIR's `atomic`, which the phase leaves alone; and moving the import directly behind drop elaboration is W3.6b. The corpus spells no `ConstIndex` step at all; its oracle checked `Variant` (6 std bodies), `FieldAt` (4 program, 1 std), tuple or pack `Index` and `Pointer` subscripts together (9 program, 17 std), and `Rebind` (16 program). | `transforms::lower_lit_types::tests`, and every `lower-lit` case's `dialect_lit` trial, `ref_pack_create` included. The W3.5 oracle at both seams (`target/probes/r3370/oracle-seams.patch`, reverted), over the same 2,121 fixtures: all 18,749 program body lines and all 1,951 distinct std bodies `match`, 9,069 and 1,170 of them holding a `mojito.ref_make`, with none refused, `differ`, `unverified`, or `unexported`. | W3.5b |
| W3.6b | R3371 (landed 2026-12-20) | The import sits directly behind drop elaboration at both seams, `lower-lit` running on the dialects in the production pipeline. Landed as `pre_elaboration::lower_lit_pipeline`, upstream's `buildLowerLITPipeline` with its `LowerLIT` alone: the program seam imports `CompiledProgram`'s drop-elaborated program with `import_parametric_program`, lowers it, and runs the pre-elaboration pipeline on the same module (`lit_lowered_mir` is that module exported, the elaborator's input with the pipeline off); a package body's finish imports and lowers it at `from == 0` only, a `_REMOVED_ARG` seed being lowered already; and `MOJITO_PRE_ELABORATION=0` gets a finish of its own, `lower_package_body`, which the entry missed. `finish_package_drops`, `lower_lit_function`, `lower_lit_function_types`, and `lower_parametric_function_memory` are gone; the drops hook is `elaborate_drops_function`. Contrary to the entry, `package_successors` did not answer the same over std: 115 of 2,266 bodies listed extra lifecycle callees before `lower-lit` (a strict superset each time; the cycle verdicts agreed only by coincidence), so a package cycle walk now reads each body's edges after `lower-lit`, falling back to the drop-elaborated body's on a refusal. The parametric import refused nothing in `assets/runtime_error`. `exec` and `opt` still lower an artifact's unlowered bodies with MIR's copy (R3372). Cost, debug `run --timings`: +3.4% (`hello_world`), +4.7% (`bound_generic_write_to`), +4.4% (`comptime_call_callee_shapes`) of the whole compile, a fifth to two fifths of the `lower-lit` spans being the edge reads. | All 17 W2.5b sample objects (`target/probes/r3358b/sample.txt`) byte-identical at `O0` against the pre-change binary, with the same VM and native output and `emit-mir` text. | W3.6 |
| W3.7 | R3270 (landed 2026-12-20) | The region walk, and the check of initialization and moves. Landed as `crates/mojito-dialect/src/transforms/check_lifetimes.rs`, upstream's `CheckLifetimes`, over the parametric import's module: `region_walk.rs` is the forward walk alone (the backward one has no user before W3.8's `ReferenceLiveness`), its frames keyed by the node a terminator's `parent_node` names; `facts.rs` reads each op's uses and effects once, its place as the key path of its steps; `moves.rs` is the scan, its checks, and the module-scope refill check of `__toplevel__`, which the entry missed (`store_drops.rs` runs it from the same scan). The lattice moved to `mojito_mir::mir::move_lattice`, shared by both copies; the slot-table reader is `export::slot_values` and the `deinit`-receiver reader `callees::{deinit_receiver, passed_by_address}`, each shared with `lower_lit_types`. Contrary to the entry, `moves.rs`' scan carries the interior state too, so MIR's scan split (`analyze_interior`) and the interior half joins the dialects' scan in W3.9, whose two `root_moved` fixtures are not W3.7's. The check runs behind `Compiler::with_ownership_on_dialects` (`MOJITO_OWNERSHIP_DIALECTS=1`), off by default, since the import sits behind drop elaboration until W3.12. | `transforms::check_lifetimes::tests`, and the `ownership_dialects::*` corpus group. `mojito own` with and without the switch, a fresh cache building std through the check: all 100 `assets/ownership_error` and 32 `assets/ownership_ok` fixtures give the same words at the same spans (51 owned by this check), and every `assets/ok` and `assets/runtime_error` fixture but `nested_overloaded_operator_folds` (the debug build's known outlier) the same verdict. Cost with the switch on, `partial_move_hole_at_exit`: the ownership span 3.7 ms against 0.25 ms, half of it the import. | W3.3 |
| W3.8 | R3271 (landed 2026-12-20) | Loans of places. Landed as `check_lifetimes/loans.rs`: `LoanFacts` reads each op's accesses, `mojito.loans_establish` markers, and generation transfers once; `ReferenceLiveness` is the backward walk `region_walk.rs` now has (`walk_backward`, its exits as the forward walk's), and `LoanScan` the forward one. The rules moved to `mojito_mir::mir::loan_lattice` (accesses, places, generations, `reborrow_conflict`, `access_conflict`, `CalleeRefParams`), shared by both copies. Contrary to the entry, it owns one fixture's verdict (`capturing_lambda_display_moved_capture`), not a corpus share; the `DropLiveness` hooks of the backward walk wait for W3.10; and `analysis::DialectChecks` takes a moves check and a loans check, the latter handed the callee table, rather than one function check. The check reads a package callee's parameters by its declaration (`FoldAdaptor::with_declared_callees`), as MIR's `bound_call` does, since the parametric import holds no function op for it. Upstream reports no loan conflict, only a use of an uninitialized value (R3373), and derives loans from origins rather than markers (R3374). | `transforms::check_lifetimes::tests::loans`. `mojito own` with and without the switch: all 132 ownership fixtures, every `assets/ok`, `assets/runtime_error`, and `assets/type_error` fixture, and the probes give the same verdict, but `nested_overloaded_operator_folds`. A temporary trace of every access, establish, and live reference the check reads matches MIR's line for line over std and 986 programs. Cost with the switch on, `writable_trait_library`: the ownership span 20.0 ms against 1.8 ms, the import 9.1 ms, the loans 4.4 ms against 0.32 ms. | W3.7 |
| W3.9 | R3272 (landed 2026-12-20) | Interior origins. Landed as `check_lifetimes/interior.rs`: `InteriorFacts` reads each body's generations off its `mojito.loans_establish` interior paths, and each op's reference reads and transfers (establish, end, a moved root, `mojito.interiors_invalidate`) once, only for a body installing one. Its state joins the scan's: `moves.rs`' `LifetimeState { moves, interior }` is upstream's `TrackedAndInteriorLiveness`, one walk checking an op's moves, its redefinition, then its interior reads, as MIR's does. The rules moved to `mojito_mir::mir::interior_lattice` (`InteriorState`, `InteriorGeneration`, `interior_origin_invalidated_by`, `interior_origin_display`, `first_use_per_reference`), shared by both copies; `facts::Body` holds the address readers (`place`, `made`, `addressed`) both readers share. MIR's `analyze_interior` and its `Checks` split are deleted, and `analysis::DialectChecks { lifetimes, loans }` runs no MIR check. Contrary to the entry, `register_loans.rs` and `register_ends.rs` are not the check's: `DropFacts` is the forward facts drop elaboration reads, its walk never refusing an op, and `RegisterEnds` serves drop elaboration, copy elision, and MIR's drop verifier, so both move to W3.10a and W3.10b. A reference's first use per op is now kept by a stable sort in both copies, where MIR's unstable one picked an arbitrary duplicate. | `transforms::check_lifetimes::tests::interior`, MIR's interior tests ported by name with three for forms no corpus body reaches with a live generation (a whole-root move, a dropped or consumed reference, a dropped place). `mojito own` with and without the switch, a fresh cache building std through the check: all 132 ownership fixtures byte-identical to MIR's output, the 48 whose verdicts the interior check owns among them; every `assets/ok`, `assets/runtime_error`, and `assets/type_error` fixture the same verdict but `nested_overloaded_operator_folds`. Cost with the switch on, `for_destructuring_targets`, the fixture with the most interior sites: the lifetime span 20.6 ms against 11.7 ms on MIR, down from 23.1 ms when MIR's interior walk ran beside the dialects' moves; the import 19.7 ms. | W3.8 |
| W3.10a | R3375 (landed 2026-12-20) | Drop elaboration's owned values and register ends. Landed as `check_lifetimes/register_ends.rs` (`RegisterEnds`) and `check_lifetimes/values.rs` (`DropValues`), behind `LifetimeCheck::owned_values`, which nothing calls in production until W3.10. The layout moved to `mojito_mir::mir::value_set` (`ValueSet`, upstream's `ValueSet`, with `StoredParts`, `RootRules`, `droppable_root`, `ValueDeath`, and `DenseSet`), shared by both copies; MIR's `DropValues` is its reader over registers and places, and its `Death` turns a part's typed steps back into a `DropPlace`. The call binding is shared as `ParameterContract::{bind_arguments, takes}`, and `owned_convention`, `callable_contract`, and `out_self_slot_of` are public. Contrary to the entry, the layout needed the root rules (`is_droppable_root`, an initializer's `out self`, an owned pack) and a reader-neutral core, not only the readers; the subscript-call arms of MIR's `RegisterEnds` have no op to port, since `call_subscript_accessors` rewrites them before ownership; and a rewritten parameter's handle is read off its SSA uses. Owned values keep MIR's register order, where upstream's `addValue` numbers by discovery; that differs only in which of two deaths at one anchor comes first, and is left for after W3.12. | `transforms::check_lifetimes::tests::owned_values`, each shape against MIR's `RegisterEnds`; `mir::value_set::tests`. A temporary trace at `check_ownership_on_dialects` of each body's owned registers, slot layout (each part's typed path and bits, each level's whole-object bit), register roots and ranks, rewritten parameters and their handles, and each op's and terminator's consumed and forwarded registers matched MIR's line for line, with no refusal, over std under a fresh cache (2,267 bodies) and 341 programs (all 132 ownership fixtures and every 10th `assets/ok` fixture, 2,388 bodies), 244 of them split roots. | W3.7 |
| W3.10b | R3376 (landed 2026-12-20) | Drop elaboration's register-loan facts. Landed as `check_lifetimes/register_loans.rs` (`DropFacts`, keyed by op and block), behind `LifetimeCheck::drop_facts`, which nothing calls in production until W3.10. Its `StepReader` reads each standing op's operands in MIR's order, its by-value arguments (the dialect side of `ArgumentPassing`), and the slots it moves or defines once, and the forward walk transfers them. The rules moved to `mojito_mir::mir::register_loan_lattice` (`RegisterLoanState`, `RegisterLoanStep`, `RegisterUses`, `DropLoanGeneration`, `DropFactsState`, and the load and storage predicates), shared by both copies; MIR's `DropFacts` is its reader over instructions. `region_walk.rs` gained the hooks the facts read: `ForwardScan::leave_op` applies a region op's own result after its regions, and `ForwardObserver::{region_op, block}` hand the state entering a region op and each block's entry and end. Contrary to the entry, MIR's subscript arms of `ArgumentPassing` and the step (`Index`, `MultiIndex`, `MultiSet`) are dead, since `call_subscript_accessors` rewrites them before ownership, and were deleted rather than ported; the facts are compared before store drops, where MIR builds them after (W3.10's harness must build the dialect facts at the same point); slot declarations (`lit.var_decl`) and place steps take no step, as they are no MIR instruction; and a `lit.try`'s stub else is walked where MIR has no block. | `transforms::check_lifetimes::tests::drop_facts`. `emit-mir` over 341 programs byte-identical before and after the lattice move. A temporary trace at `check_ownership_on_dialects` of the generations reaching each op, each op's `RegisterUses`, and each block's entry and end facts matched MIR's line for line, with no refusal, over std under a fresh cache (2,270 bodies) and the same 341 programs (2,388 bodies), 105,240 lines. Cost, release `own`: `for_destructuring_targets` 9.1 ms against 7.1 ms on MIR, `writable_trait_library` 1.9 ms against 0.95 ms, each including the facts it reads. | W3.10a |
| W3.10 | R3273 (landed 2026-12-20) | Drop elaboration, upstream's `DestructorInsertion`. Landed as `LifetimeCheck::insert_destructors` over `check_lifetimes/destructors.rs` (`DropLiveness`, the backward scan over `DropValues`' bits, and the exit demands) and `check_lifetimes/destructors/splice.rs` (`Splice` and `BlockReplay`, which find each death, and `apply`, which inserts its `mojito.destroy` or `mojito.drop_reg`), with each op's accesses read once beside its register-loan step (`register_loans/accesses.rs`) and the hooks MIR's liveness reads added to `region_walk.rs`'s backward walk. A dying part's place steps come from the import's own `import::place_reference`. Contrary to the entry, the slice ports the insertion alone: the store drops stay before it on MIR (`analysis::elaborate_store_drops_function`) and every step after it, receiver drops, copy elision, pack refinement, drops of memory-only registers through storage, and destructor and teardown naming, stays after it (`analysis::finish_drop_elaboration`), so no golden needs W3.11 for its store, receiver, or copy rewrite. A `lit.try`'s stub `else`, which MIR has no block for, is not walked. No pipeline runs it yet. | A temporary oracle diffing the export with MIR's core output on the same store-dropped body (kept as `target/probes/r3273/oracle-saved.rs`) matched byte for byte on all 2,268 std bodies under a fresh cache and on all 87,732 bodies of the ownership corpus with every 10th `assets/ok` fixture (341 programs), none refused. A `dialect_drops` trial of each `elaborate-drops` golden in `tests/mir_pass_test.rs`: 17 of 25 match. The goldens did not import, and were respelled as production bodies are: each callee declared (`print1`, `print2`), each `Int` operator a call of a declared function (`int_add`), a negated literal folded, and each register count trimmed; declaring `print` moves four destructors before a `print` of a loaded field, after their value's last use, as Mojo's ASAP order has it. The other eight pass a memory-only value by value to a borrowing callee and are ignored by name (W3.10c). The steps after the insertion move in W3.11 and W3.11b. | W3.10b |
| W3.10c | R3377 (landed 2026-12-20) | Respell the eight `elaborate-drops` goldens whose `dialect_drops` trial is ignored, so they import. Landed as test inputs alone, each following production's argument passing (upstream's `ArgumentPassing`): every callee declared; the six register cases borrow a register-passable `Noisy` (`register_drop_named.mir`'s row), which dies as a register by its `__deinit__` where it was spilled; `dead_copy_and_dying_slot_copy` borrows its slot by `ref.make` and gives its tuple to an owning `take`. Contrary to the entry, the by-value refusal is MIR's verifier at load, not the import; no case passes a memory-only value to `Error`, whose borrowed registers became `Noisy` values with the error channel left `Error`; `register_keyword_collector_consumed` needed only its declarations; and `register_raising_result_after_edge` also miscounted its registers. The storage spill of a dying register (`$drop_r`) is now pinned by `register_region_values` alone. | All 25 `dialect_drops` trials and all 26 MIR trials match; `tests/mir_pass_test.rs` ignores none. | W3.10 |
| W3.11 | R3274 (landed 2026-12-20) | The drops at stores and raises, beside upstream's `DestructorInsertion`. Landed inside `LifetimeCheck::insert_destructors`, which upstream's pass holds them in: `check_lifetimes/destructors/stores.rs` places the old value's `mojito.destroy` at each write the walk does not follow (a static field of a root kept whole, a whole place written through a reference), after a copy of the write's own steps (`splice::Kill::Stored`), before the write or its in-place initializer (`Stores::in_place_initializer`), before the walk runs; `check_lifetimes/destructors/receiver.rs` turns each whole death of a partly built `out self` into its held fields' deaths, or none, after it. Both read a replay of moves, `moves.rs`'s `observe_move_states` over `MoveFacts` read as `facts::Reading::Replay`, which `check_module_scope_refills` now runs on too. Their rules moved to `mojito_mir::mir::destructor_rules` (`entry_states`, `receiver_entry`, `receiver_fields`, `receiver_end`, `overwrites_initialized`, `overwrites_through_reference`, `refills_maybe_moved`, `droppable_store`, `owns_its_bits`, `INITIALIZER_OPERAND_DEPTH`), shared by both copies. MIR's `finish_drop_elaboration` no longer runs the receiver drops, `elaborate_drops_function` runs them before it, `finish_module_initializer_drops` is the module initializer's tail, and `elaborate_store_drops_function` is deleted. Contrary to the entry: copy elision is upstream's `optimizeCopyDestroys`, a step of its own, and one session could not land it beside these, so it is W3.11a; `copy_calls.rs` and `constructor_calls.rs` run last in MIR's finish, after W3.11b's steps, and porting them here would reorder MIR's steps, so they are W3.11c; the done condition was already met since W3.10c and the lifecycle order cannot change while no pipeline runs the port, so the oracle below is the check; and 25 cases have a trial, `double_drop` expecting an error. The store-drop initializer kinds no corpus body spells (`kgen.call_indirect`, `mojito.call_method`, `kgen.call_param`, a slot's read) are ported but pinned by no test. | All 25 `dialect_drops` trials, now running the store and receiver drops on the dialects, and all 26 MIR trials match. A temporary oracle diffing the export with MIR's store drops, insertion, and receiver drops on the same raw body (`target/probes/r3274/oracle.patch`) matched byte for byte on 3,663 bodies, none refused: 1,144 distinct package bodies and 2,519 program bodies of 293 programs (the ownership corpus with every 10th `assets/ok` fixture, and the 56 fixtures holding a store or receiver drop or an elision; the 100 `assets/ownership_error` programs stop before drops). Its sum, 3.3 s on MIR against 55 s on the dialects, counts the import, verification, and export on the dialects' side. | W3.10c |
| W3.11a | R3379 (landed 2026-12-20) | Copy elision, upstream's `optimizeCopyDestroys` (`analysis/copy_elision.rs`), after `insert_destructors` on its output. Landed as `LifetimeCheck::optimize_copy_destroys` over `check_lifetimes/copy_destroys.rs`: `plan` reads a block's ops that stand for MIR instructions (no place step, `lit.var_decl`, or terminator; region ops included) into units holding every fact the rewrite asks, read before any edit, and runs MIR's rewrite over them function for function; `apply` then makes the edits (a copy's `lit.load_consume`, the fold's place load, a forwarded or lent access re-rooted, a lent load's span origin through `location::set_result_origin`, the lent slot's whole `mojito.destroy`s renamed), erasing each op once nothing reads it. The rules moved to `destructor_rules::{copy_elidable, is_copy_initializer, is_call_result_slot}`, shared by both copies; `Body::{moved_slots, defined_slot}` moved off the drop-facts reader to share it. MIR's `finish_drop_elaboration` is copy elision then `finish_after_copy_elision`, the trials' tail. Contrary to the entry: upstream calls `optimizeCopyDestroys` inside `emitDestructors` at each op, before that op's deaths go in (`CheckLifetimes.cpp:3901`), not after the whole insertion; both copies keep MIR's post-insertion peephole while MIR is the oracle, filed as R3381. The module initializer gets none, as on MIR. | All 28 `dialect_drops` trials and 29 MIR trials match, among them three new goldens: `copy_lent_to_read_call` (the lend: a re-rooted `ref.make`, its origin, the renamed death), `copy_forwarded_to_owned_call` (the forwarding), and `fold_without_elision` (a register-passable `copy` read through its fresh `ref.make`). The R3274 oracle extended with elision on both sides (`target/probes/r3379/`), registers retired and trimmed before destructor naming on both, matched byte for byte on 3,663 bodies, none refused: 1,144 distinct package bodies and 2,519 program bodies of the same 293 programs, the 56 elision-site fixtures among them. Normalizing only after naming left two bodies differing in register numbers alone: MIR keeps an erased top register's number and stale span, the export does not. Its sum is 4.2 s on MIR against 60 s on the dialects, which counts the import, verification, and export. | W3.11 |
| W3.11b | R3378 (landed 2026-12-20) | The destructor calls, upstream's `DestructorInserter::emitDestructorCall` (`CheckLifetimes.cpp:4102`), after copy elision on its output. Landed as `LifetimeCheck::emit_destructor_calls` over `check_lifetimes/destructor_calls.rs`, three walks in MIR's instruction order: `refine_packs` (a concrete pack's death naming no destructor becomes its elements' `mojito.destroy`s and its slot's `lit.ownership.mark_destroyed`, by `mojito_mir::mir::{pack_deaths, PackDeath}`, which MIR's `refine_pack_drops` now reads too, its `marks_ends` parameter gone with its last caller), `spill_register_deaths` (a dying memory-only register's `mojito.drop_reg` becomes a fresh `$drop_r<N>` slot's `lit.ref_store` and `mojito.destroy`), and `call_destructors` (every death and `mojito.pointer_destroy` names its type's destructor, and a death naming one becomes its `kgen.call`, through `lifecycle_calls::lower_drop` for a register and the new `lower_destroy_death` for a slot or part, the receiver a `lit.load_consume` or a `mojito.ref_make` typed by `mojito_mir::mir::consumed_place_handle`). MIR's tail is split into `analysis::emit_destructor_calls`, the oracle, and `finish_after_destructor_calls`, W3.11c's steps, with `finish_module_initializer_after_destructor_calls` beside it; `finish_after_copy_elision` retires the registers copy elision erased before the calls, keeping the count, so a fresh receiver's span never comes from an erased register, as the dialects erase it with its op, and the port numbers its values from the count the caller reads before copy elision (`next`, as `PatternRewriter::numbered_from` takes it), the trial setting the exported count to it. Contrary to the entry: the step is MIR's whole `name_destructors`, which ends in `drop_calls.rs`'s `lower_drops`, the bulk of the port and the only part minting registers; teardown naming renamed none of 987 storage destroys in the plan's census, so no corpus body can show it; MIR's pack refinement also locates each unlocated op a region holds (a death at a region's entry) at its enclosing op's location through `MirOp::located`, which the oracle found and the port copies (`location::locate_unlocated`); MIR's spill now keeps the death's location, as upstream's `__dtor_tmp__` var is built at it; a spill into a body with no slot marks it slot-keeping (`mojito.slots`), as the import marks one; and the module doc's claim that the elaborator refines an instance's pack was stale. | All 29 `dialect_drops` trials and 30 MIR trials match. The new golden `pack_drop_refined` pins an owned collector's refinement (last to first, then its slot's end, each element's death a `ref.make` and its destructor's call), the one golden reaching `pack_deaths`, since a `RuntimePack` cannot be spelled in artifact text; `copy_lent_to_read_call` was respelled to declare `M.__deinit__`, which the dialects' call names with its signature. The R3379 oracle extended with the calls on both sides (`target/probes/r3378/oracle/`), registers trimmed but numbered and spanned exactly, matched byte for byte on 4,763 bodies, none refused: 113 package bodies under a fresh cache and 4,650 bodies of 493 programs (R3274's list with the 114 fixtures spelling a variadic pack, both spill sites, the one corpus pack refinement in `builtin_rebind_param_list`'s `count`, and the entry's two renumbering fixtures; the 100 `assets/ownership_error` programs stop before drops). Its sum is 6.2 s on MIR against 82.5 s on the dialects, which counts the import, verification, and export. Retiring the erased registers before the calls changed one MIR body of the 4,763 (`target/probes/r3378/retire/`, both sides retired again before comparing): `assets/ok/try_outer_value_dies_on_raise_edge.mojo`'s `run`, where a fresh receiver took an erased register's span; the fixture's run output is unchanged. | W3.11a |
| W3.11c | R3380 (landed 2026-12-21) | Constructor naming and the lowering of copies and moves at drop elaboration's end, after the destructor calls on their output. Landed as `LifetimeCheck::lower_copies_and_moves` over `check_lifetimes/constructor_calls.rs`, MIR's `analysis::finish_after_destructor_calls` its oracle: `name` sets or clears every slot use's constructor by its slot type (`mojito_mir::mir::use_constructor_member`), every `mojito.value_copy` and `mojito.value_move`'s by its result type (`mojito::variant::clear_constructor`, new), and a variant's payload and a method call's adapter through `spliced_lifecycles::name_constructors`, now shared and setting or clearing as MIR does; `plan` reads each block's ops standing for MIR instructions in MIR's order, regions first, keeping MIR's two maps (values read through a reference or `!kgen.pointer`, and values loaded from a place) until an op that may write, a destructor-less slot end keeping the loads rooted at it and a `ref` binding's end writing nothing, and decides every site before the first edit; `apply` lowers them in order: a slot's copy a `mojito.ref_make` of the slot and the call, its move a forwarding `lit.load_consume` and the call, both with the use's span originating in the slot, a value's move through `lifecycle_calls::lower_move`, a value's copy through `lower_copy` with its register, reference, or pointer, and a loaded place's copy through fresh steps (`import::place_reference`), a `mojito.ref_make` or, for a `ref` binding's handle, a `lit.ref_load`, and the call, the place's root slot's destructor-less ends between moving after the call. A spread collector's read stays a use, and the module initializer gets the lowering alone. The values made number on from the `next` `emit_destructor_calls` leaves. The slot ops now declare their core rows' effects (`RefLoadOp`, `LoadConsumeOp`, `RefStoreOp::effects` by their access, `VarDeclareOp` and `RefMakeOp` through `MemoryEffectsInterface`, `mojito_mir::mir::core::var_use_effects` shared with MIR), pinned by `lit::var::tests::effects_cross_slotted`; every other `op_effects` caller reads lowered bodies only. Shared helpers: `lifecycle_calls::lifecycle_member` (was `spliced_lifecycles::member`). `finish_module_initializer_after_destructor_calls` went private, the trial being its last outside caller. Contrary to the entry: the module initializer's tail names no constructor; the second most common site, a `value.copy` of a value read through a reference, and copy elision's moves named again and the spread collector's kept read were missing; "nothing written since" needed the slot ops' effects, which answered `ANY` before; the copy through a `ref` binding's handle, the pointer source, a named `value.move`, and the slot end moved past the call reach no corpus body (census, R3380 plan addendum), so they are ported from MIR's rule but no fixture or golden pins them. The new entry R3384 files upstream's order: a copy is emitted as its `__copyinit__` call where it lowers to `lit` and copy elision retargets it. | All 30 `dialect_drops` trials and 31 MIR trials match, the trials running no drop elaboration step on MIR. The new golden `copy_and_move_calls` pins a slot's copy, a slot's move, and a loaded place's copy, its `Box` member row naming a `__moveinit__` by hand, since a user struct's `__init__(out self, *, deinit take: Self)` records none. A temporary oracle (R3378's, extended with both tails and the dialects' `lower_copies_and_moves`, `target/probes/r3380/oracle`) matched 20,621 bodies byte for byte over every `assets/ok`, `assets/ownership_ok`, and `assets/runtime_error` program and std's materialized bodies, none refused or differing; the 100 `ownership_error` programs stop before drops, and `nested_overloaded_operator_folds` timed out in the debug build. The 493-program sample took 7 minutes and the remaining 1,764 29, at 12 jobs. | W3.11b |
| W3.12 | R3275 (landed 2026-12-21) | Move the import above ownership, and delete the MIR analyses. Landed as `check_lifetimes::check_program`, which imports the MIR lowering's own output and runs the check at compile, and `check_lifetimes::elaborate_drops`, `DestructorInsertion` with copy elision, the destructor calls, and the lowering of copies and moves, which `lower_lit_pipeline` runs ahead of `lower-lit` on the module the program seam imports; a package body's finish does both, and the `BodyDrops` hook is gone. `opt`'s two passes run on the dialects (`transforms::artifact_passes`), and `crates/mojito-analysis`, `Compiler::with_ownership_on_dialects`, and `MOJITO_OWNERSHIP_DIALECTS` are deleted. The program is imported twice, once per step (a bullet on R3286), and MIR's copies of the drop steps and of `lower-lit`, then uncalled, were deleted by R3385 (2026-12-21). Cost, debug `run`: +4% (`hello_world`), +6% (`bound_generic_write_to`). | `own` over all 132 ownership fixtures and `run` over 301 corpus fixtures identical to the pre-change binary; `emit-mir` over 69 fixtures identical but for one spilled slot of std's `DType.write_to`, which now keeps its location. | W3.6, W3.6b, W3.9, W3.11b, W3.11c, R3372 (`exec` and `opt` lowering on the dialects, landed 2026-12-20) |

#### W4: the checked program lowers to `lit`, and MIR is retired

The AST and `CheckedProgram` stay through W4. W6 to W10 replace the checked
program.

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W4.1 | R3276 (landed 2026-12-21) | Move what the dialects need of MIR below both crates. Corrects W4.2 to W4.12 first. Landed as the declarations' move: `MirDeclarations` with its lookups and type facts, `ImportedDeclarations` and `link_declarations` (MIR's `link.rs`, deleted), `Signature`, `CollectorParams` and `ListDecls`, and the type helpers they read (`struct_instance_in`, `entry_parameter_ty`, `receiver_value_ty`, `addressed_receiver`, `has_no_destructor`) are `mojito_checked::declarations`, `Declarations` re-exported as `mir::MirDeclarations`; a MIR body types a `Signature`'s receiver and collectors through `mir::BodySignature`, and any other reader through `Signature::param_ty_with`. `witness_requirement` takes the trait and requirement in place of a `MirWitness`. The symbol facts the dialects read through MIR are read where they live: `MODULE_INITIALIZER` and the removed-argument symbols from `mojito-symbol` (a new edge of `mojito-dialect`, above it), `requirement_method` moved there, and `operator_method` is `InfixOp::operator_method`. Contrary to the entry, the rest is more than one session: the ops' value types (R3386, landed 2026-12-21 as the `mojito-ir` crate, directly below `mojito-mir`), the shared ownership rules (R3387, landed 2026-12-21 into `mojito-ir`) and call, inlining, and folding rules (R3390, landed 2026-12-21 into `mojito-ir`), the passes that computed through MIR instructions (R3388, landed 2026-12-23: each reads its ops, by an attribute walk after upstream's `AttrTypeWalker`), and the elaborator's specializer (R3389, landed 2026-12-23: it reads each callee's header, its removals and its receiver's type, off the generator's op). W4.2 to W4.9 now build the `mojito` gap ops too, which W3 left in the import. | Only import and export need `mojito-mir` (R3386, R3387, R3390, R3388). | W3.12 |
| W4.2 | R3277 (landed 2026-12-21) | Statements and structured control flow. Landed as the emitter, a new crate `mojito-emit` (decision 9), upstream's `IREmitter`: `emit_function` (since W4.2a `emit_unit`) and `emit_module_initializer` build a top-level `def`'s or the module initializer's `kgen.generator` straight from its HIR region tree (`Cfg::build_checked_fn`), as the import makes it of the MIR lowering's body: the frame (parameter slots as entry arguments, every other slot a `lit.var.decl` at the entry block's head, the `$error` slot of a raising body), `lit.var.declare`, `lit.ownership.use`, `hlcf.if` with its `elif` regions, the labeled `hlcf.loop`, `hlcf.match`, `hlcf.comptime.if`, `kgen.param_assert`, `hlcf.comptime.for` (its body the `has_next` test, under the loop's index binder), and every terminator but a raise, over two leaves, a `Bool` literal and a copy of a whole local slot naming its type's `__copyinit__`. Each value is named in the lowering's register order and each op located as the lowering locates it. Every other construct is refused by a stable label. Shared rather than copied: the binder rule `EnclosingBinders` moved below MIR (`mojito_ir::binders`), and the import's `declare_slots`, `locate_op`, and `undeclared_signature` are public builders of the dialects. HIR's `HirCond`, whose `Slot` arm nothing built, is gone: an `if`'s condition is a `HirExpr`. Contrary to the entry: `try_finally.rs` is not this slice's but the port of upstream's `LowerSemanticCF` `lowerTryFinally` (R3392, landed 2026-12-21: MIR's lowering keeps the `finally` as `lit.try`'s region and the dialects' `lower-semantic-cf` copies it); no pipeline reads the emitter's ops yet, since no whole program is emittable before W4.7, so the production switch is R3286's; the frames of members (R3391) and of synthesized bodies and thunks (R3394), and building the declarations before any body (R3393), are filed. | `tests/emit_test.rs` (the probe bodies `empty`, `early`, `declared`, `ct_if`, `ct_for`, `flag`, `spin`, `pick`, and `__toplevel__` export to the lowering's text; four refusals pinned). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` (too slow in the debug build) emitted 2,250 of 8,503 top-level `def`s and module initializers identically and refused the rest, none differing: most often `hir.bind`, `hir.eval`, `expr.Infix`, `expr.Call`, `stmt.Comptime`, `frame.nested`, and `frame.variadic`. `tests/heavy/emit.rs` ratchets the count. | W4.1 |
| W4.2a | R3391 (landed 2026-12-21) | Member frames and named results. Landed as `emit_unit`, which frames every lowering unit the program spells (`unit_bodies`: top-level `def`s, a struct's methods and initializers, trait defaults, and the wrappers of them a struct inherits), replacing `emit_function` and `top_level_defs`, as `lower_struct_member` and `lower_function` frame them: the receiver `self` first unless it is an initializer's `out self`, the caller's parameters, then the named result; the owner's binders before the callable's. A named result passed in memory is the trailing entry argument; one returned is a local slot, and each exit is rewritten where the emitter builds it as MIR's `initialize_receiver_returns` and `materialize_named_result_return` rewrite it afterward (an unlocated `lit.ref.store` of a `return value` into `out self`, an unlocated forwarding `lit.load.consume` of the slot, its value numbered after the body's). The rules the emitter shares with MIR moved below it: `StructDeclaration::self_type` (was MIR's `self_receiver_ty`), `unit::MemberOwner` (was `StructLowering`'s owner and binders), and `Declarations::initializer_byref_result`. Synthesized units are refused as `frame.synthesized` and compile-time thunks as `frame.thunk` (R3394). Contrary to the entry: the emitter had no member entry to unrefuse; a top-level `out` result's body cannot emit before `hir.bind` does, since the check requires the result to be written (R3278); a wrapper's body is a method call (R3282) and an initializer's `return value` a call (R3281), so neither emits yet. | `tests/emit_test.rs` (`emits_method_frames`, `emits_initializer_frames`, `emits_trait_default_frames`, `refuses_synthesized_members`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` (too slow in the debug build) emitted 2,547 of 14,737 bodies identically (2,251 top-level `def`s and module initializers, 294 methods, 2 trait defaults), none differing; the member frames refused are `frame.reference_result` (116), `frame.variadic` (98), and `frame.nested` (62). `tests/heavy/emit.rs` ratchets the count. | W4.2 |
| W4.2b | R3393 (landed 2026-12-21) | Declarations before bodies. Landed as the declaration pass `mojito_ir::declare::declare_program`, which `Compiler` runs between the check and the lowering, as upstream's emitter declares each symbol and function type before it emits a body: every struct and inflated function type, every lowering unit's frame (`declare_unit`, over `UnitFrame::of`, the one mapping of a unit to its checked nodes that `lower_unit` reads too) and each `$default$` function an evaluated default lifts, then the package link, the wrappers' member defaults, and the structs' lifecycle members. `lower_declared_program` lowers against that one value, each frame reading its result from its declaration, and declares only what it lifts (nested `def`s, closure storages with their synthesized members and `__call__` witness, which records its own lifecycle members, `$comptime$` functions); the emitter reads it through `CompiledProgram::declarations`. Contrary to the entry: `link_declarations` and `decide_register_passability` were `mojito-checked`'s, the struct declarations were already built before any body, the synthesized members', fieldwise constructors', and requirement defaults' declarations moved too, and the pass lives in `mojito-ir`, below both `mojito-mir` and `mojito-emit`, until R3286 (W4.11) moves it into the emitter. A package unit lowered alone declares its own frame into its scratch declarations rather than reading the package's records, which hold the library's closure storages, whose register-passability a storage's initializers would then read where the library's lowering read none. | `emit-mir` of all 3,724 `assets` fixtures byte-identical to the previous build's, `nested_overloaded_operator_folds` at a longer timeout; the bundled package's `refuse_unequal_units` passes on a fresh cache; `emits_method_frames` and `refuses_synthesized_members` pass. | W4.2a |
| W4.3 | R3278 (landed 2026-12-21) | Bindings, `try` regions, and raises. Landed in the emitter as `Emitter::bind` (`lower_bind`: a declaration, a write, a discard, and a write through a reference parameter's `mojito.ref_make`, each after its `mojito.interiors_invalidate`s), `try_region` (`emit_try`: each handler's error slot declared before `lit.try`, its body under the raise target, then its handlers, its `else` or a pass-through block, its `finally` or an `unreachable` block, and for a `try` without an `except` the re-raising handler or the `unreachable` stub), `raise_exit` (`lit.try.raise` or `lit.error_return` after the store into the routed slot), `comptime` value bindings of a `Bool`, and a `with`'s keep-alive; and the leaves a binding reads: a read of a whole local, through a reference parameter included (`ref.make`, `ref.load`, `value.copy`), and a move or forward of one (`x^`). The frame now interns the slots the walk adds (`intern_slot`, `declare_binding_slot`), types every slot once the body is built as the lowering's `var_types` does, and binds owners to slots where the lowering does (`owner_slots`). A frame's exits inside a `try` part stay as they are. The import's `place_reference` is a public builder the emitter shares. Contrary to the entry: its probe `def f(out x: Int): x = 1` is refused as `expr.implicit.Materialize`, R3279's, and `def f(out x: Bool): x = True` emits instead; the places (`ref` declarations, stores into places, reference results) are W4.3b (R3396); augmented assignments, subscript stores, write-backs, `call_subscript_accessors`, and destructuring are calls, W4.3c (R3397); a `for` loop's iteration protocol, which no slice named, is W4.3d (R3398); a store's call-result operand and a converting raise are R3281's. Found beside it: a `return` inside a `try` part of a frame returning its named result by value traps (R3399). | `tests/emit_test.rs` (`emits_binds`, `emits_moves_and_discards`, `emits_reference_parameter_reads_and_writes`, `emits_comptime_value_bindings`, `emits_try_regions`, `emits_raises`, `emits_reraising_handlers`, `emits_named_results_beside_try`, `refuses_places_and_call_bound_statements`). The corpus census of `tests/heavy/emit.rs` is the nightly gate's. | W4.2 |
| W4.3b | R3396 (landed 2026-12-21) | Places. Landed in the emitter as `Emitter::place` (`places.rs`, the counterpart of `place`, `name_place_root`, `var_place`, and `pure_field_place`: a name's slot or the place a `ref` binding aliases, reached through it, then a field step per member), `place_operand` and `define_after_steps` (a place's `mojito.ref_struct_ger` steps placed before the op using it, as `import_block` places them), `establish_loans` (`mojito.loans_establish`), `ref_declaration` (`lower_stmt_dispatch`'s `RefDecl` place branch: the `ref.make`, its store, and the setup loan), `store_place` (`lower_set_place`'s tail over a field place), `return_value` (`lower_return_value`: a place's `ref.make`, or a `ref` binding's handle), reads and writes through a `ref` binding (`read_slot`'s and `lower_bind`'s alias arms), transfers out of a reference parameter or a field (`transfer`), and the loans a copy carries (`aggregate_borrows`, replacing `carries_no_loans`). The emitter keeps the lowering's alias and loan tables (`aliases`, `aggregate_loans`, both scoped to a `try` part) and the body's `ref_bindings`, which the frame reads off its `ref` declarations to flag each slot (`ref_binding_slots`). `owns_droppable_storage` (`mojito_ir::move_lattice`) and `carries_references` (`mojito_ir::type_facts`) moved below MIR. A name in a statement HIR keeps whole has no HIR slot, so a parameter's first use resolves by its spelling, as `binding_var` does. Found on the way: a reference parameter's handle was typed after its place was marked as reached through the slot, so a `mut` `Pointer` parameter's read and write typed the handle as the pointee (`mut_pointer_parameter_reassign`). Contrary to the entry: a `ref` of a `ref` binding over a place takes the place branch, and the forwarded-handle branch and `bind.destroy_pointee` need a slot storing a handle, which only a call's reference result (R3281) or a `for ref` target (R3398) makes, so both stay refused; a materialized temporary is R169's divergence (`ref b = True`) or a call's (R3281); no `SetPlace` stores into a root place, since `x = v` is a binding. Subscript and variant places stay refused (`place.Index`, `place.Variant`, R3280), as do interior-origin loans (`ref.interior_loans`, R3280) and a store of a constant (`store.call_result_operand`, R3281). | `tests/emit_test.rs` (`emits_ref_declarations`, `emits_stores_into_places`, `emits_reference_results`, `emits_reference_and_field_transfers`, `emits_loans_of_reference_copies`, `refuses_places_and_call_bound_statements`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 3,426 of 14,741 bodies identically (2,547 before), none differing; it also found the two shapes this slice now refuses or fixes: a store of a constant, which `lower_call_argument` holds in a `$call_result_tmp_r` slot when its type owns droppable storage (`store.call_result_operand`, filed under R3281), and the `Pointer` handle above. `tests/heavy/emit.rs`'s `EMITTED` ratchet is raised to 3,426. | W4.3 |
| W4.3c | R3397 (landed 2026-12-22) | Augmented assignments and subscript stores, built of calls as upstream's `emitAugAssign` and `SubscriptDLValue` build them. Landed in a new `stores.rs`: `Emitter::augmented_assignment` calls the in-place dunder the check selected on its place (`in_place_receiver`, `in_place_operand`, `in_place_dunder`, the lowering's `lower_augmented_in_place`); through a getter's reference it holds the handle in its `$call_ref_r<N>` slot and runs the dunder on the referent (`augmented_reference`, `finish_reference_augmented_store`); through a value getter and a setter it evaluates each raw index once (`raw_indexes`, a temporary both accessors read by address held in one `$mat_r<N>` slot, `hold_index`), updates the getter's result in its `$call_result_tmp_r<N>` slot, and passes it to the setter by the setter's convention (`augmented_setter`, `augmented_setter_value`, `Emitter::setter_receiver` in `methods.rs`); a compile-time-indexed element (`t[0] += 1` of a `Tuple`) is the place its getter's reference designates (`element_store`, `element_place`). `Emitter::subscript_store` writes through a getter's reference, destroying the old element first (`destroy_pointee`, naming its destructor at the build), or calls the setter (`setter_store`, `setter_value`); `stmts.rs`' `store_place` stores into a compile-time-indexed element's place, and a write through a `ref` binding destroys its old referent (R3403's `swrite`). `subscripts.rs`' accessor call is shared as `Emitter::accessor` (`AccessorCall`, `ResultRegister`): a store's getter numbers its result after its boundary invalidations, and a setter's result is numbered after the body's values (`Emitter::late`, `define_late`, `pending_stores`), as `call_subscript_accessors` numbers it, its filled defaults spanned at the value and located at the store (`filled_defaults_spanned`, `locate_appended`). `calls.rs` gains `call_boundary`, and `references.rs` `held_reference_place`. Contrary to the entry: write-backs and destructuring are split out (W4.3c′, W4.3c″), since the lowering they port is as large again; no corpus body reaches a native augmented assignment (`aug.native`). Found beside it, and fixed, two read operands the stores reached: a pack element reading an accessor's reference to a referent owning droppable storage or a dependent one is read through its slot uncopied (`place_read`'s `borrows_reference_result`, `Emitter::uncopied_reference_value`, the lowering's `lower_borrowed_reference_result`), and a field read through an accessor's reference by an operand its callee does not bind by address is held at the operand's location (`projects_reference`), as the lowering lowers it as an expression. | `tests/emit_test.rs` (`emits_augmented_assignments`, `emits_subscript_stores`, over `STORES`; `emits_call_reference_results` for `swrite`; `refuses_places_and_call_bound_statements` without the `st`, `aug`, `var_guard`, and `swrite` refusals). The census emitted 13,013 bodies identically (12,399 before), none differing and none emitted before now refused; no `stmt.AugAssign` or `store.setter` refusal is left. `EMITTED` is raised to 13,013. | W4.3b, W4.8 |
| W4.3c′ | R3458 (landed 2026-12-22) | A written-back subscript (`s[0].bump()`, `s[0].x = 9`), held as upstream's `SubscriptDLValue`. Landed in a new `write_backs.rs`: `Emitter::write_back_place` forms the lvalue, begins the read at the awaiting call's setup, loads the getter's result into its `$call_result_tmp_r<N>` slot, and queues a `PendingWriteBack`; `Emitter::with_write_backs` runs an expression op, an address-valued call, or an instruction, then the queued stores, innermost first. `stores.rs`' `augmented_setter` is split into `subscript_dlvalue`, `load_subscript`, and `store_subscript`, which both use. A place's base (`places.rs`), a method's receiver (`setup_receiver`, `receiver`), and a call's operand (`setup_reference`) reach it. A value getter's result that is only read is a fresh temporary (`fresh_temporary`), so `r[0].value`, a discarded `b[13]`, and `b[12]^` emit too. Contrary to the entry: every expression op flushes, not only calls, since an operator's `mut self` operand is written back as well; and `inplace_subscript_value`'s `main` writes nothing back. Three defects of the lowering are fixed with it, each against the pin: that dropped store (`return -c[0]`), a raising getter deferred to its call's setup given a second error region, which destroyed its temporary twice (`close_call_setup`), and an accessor's error type not converted to the enclosing function's (`convert_raised`). | `tests/emit_test.rs` (`emits_write_backs` over `WRITE_BACKS`, `emits_value_getter_temporaries`; `refuses_places_and_call_bound_statements` without the write-back refusal) and `assets/ok/subscript_write_back_raises.mojo`. The census emitted the five bodies refused before and changed no other, none differing; no `access.write_back` or `place.Index` refusal is left. `EMITTED` is raised to 13,113 with the new fixture. | W4.3c |
| W4.3c″ | R3459 (landed 2026-12-22) | A destructuring assignment, built as upstream's tuple unpacking with `TupleNode::getConsumedElements`. Landed in a new `destructuring.rs`: `Emitter::destructure` forms every destination (`leaf_destination`), then the tuple (`destructured_source`), then walks the elements (`destructure_elements`), each read by its accessor's call (`element_reference`), copied or taken (`element_value`, `take_element`), bound by reference (`bind_element_reference`), or descended into (`nested_source`), and marks a tuple whose elements were taken destroyed. The setter store is split, as the lowering's is, into `Emitter::open_setter` and `close_setter` (`stores.rs`), with `set_element` for a leaf and `AccessorEdge` saying where the raise flag is numbered; `stmts.rs`' `write_through_binding` and `store_into` are shared with a plain binding and store. HIR declares a destructuring's leaves (`HirStmt::declared`). Contrary to the entry: a setter leaf cannot reuse `subscript_store`, whose value comes before the receiver is closed, and a tuple display is an owned `VariadicPack` (R3436), so the tests take their tuples from parameters and calls. Found beside it, and fixed in the checker, HIR, and the lowering, six shapes the pin runs: a tuple read through a reference, one that is a field of a temporary, a setter reading its value by address, a `mut` parameter and a `ref` binding as leaves, and a declared leaf shadowing a parameter; and a plain raising setter store located at its raise flag. | `tests/emit_test.rs` (`emits_destructuring` over `DESTRUCTURING`; `emits_subscript_stores` for the raising store). The census emitted 13,030 of the same bodies identically (13,013 before), none differing and none emitted before now refused; no `stmt.Destructure` refusal is left. `EMITTED` is raised to 13,050 with the two new fixtures. | W4.3c |
| W4.3c‴ | R3457 (landed 2026-12-22) | A comprehension, built as upstream's `emitComprehension` and `emitComprehensionsAnd`. Landed in a new `comprehensions.rs`: `Emitter::comprehension` builds the collection empty by the initializer the check selected into a hidden slot, nests the clauses (`comprehension_clauses`: a `for` clause a loop over `borrow_iteration_source`, `get_iter`, `bind_iteration`, and `Emitter::destructure`, a filter an `hlcf.if`), inserts the element inside them all (`insert_element`), and moves the collection out. `iteration.rs` gains `Emitter::next_or_break`, the counterpart of `raising_next_try`: the `try` around `__next__` whose handler breaks the loop. `stmts.rs` shares its `try` slot and region builders (`try_error_slot`, `terminated_region`). Two defects the refusal hid are fixed: `bool_call` read a name a reference reaches otherwise than the lowering (`if x:` over a `for` target, a `ref` binding, or a parameter), and a memory-only `and`/`or` received by address was emitted wrongly and is now refused (`receiver.short_circuit`, R3465, where the lowering is wrong too). | `tests/emit_test.rs` (`emits_comprehensions` over `COMPREHENSIONS`, `emits_tests_of_references` over `TESTED_REFERENCES`, `refuses_what_it_does_not_build` for `receiver.short_circuit`). The census emitted 13,082 bodies identically, none differing; no `expr.Comprehension` refusal is left. `EMITTED` is raised to 13,082. | W4.3c″, W4.3d |
| W4.3d | R3398 (landed 2026-12-22) | A `for` loop's iteration protocol, as upstream's `emitForStmt` builds it. Landed in a new `iteration.rs`: `Emitter::borrow_iteration_source` (`BorrowIter`, the lowering's `borrow_iteration_source`: the retained-source slot holding the whole source's immutable reference, a `ref` binding no read goes through, with its loan at the canonical interior `mojito_ir::origin_loans::interior_origin` finds; a source the check materialized, a value pack's `for v in values`, stored in its owner's slot first), `get_iter` (`GetIter`, `normalize_iterator` and `call_iter`: the source received by its place's reference, a read, or a move, the `__iter__` built by the ordinary method-call target rule, `method_callee`, `method_lends`, `method_call_target`, `raise_edge`, `call_op`, and the source's loans copied onto the iterator while it may refer to the source), `call_next` (`CallNext`, `call_raising_next`, a witness call and its result adapter included), and `bind_iteration` (`BindIteration`, `bind_iteration_result`'s four actions). `mojito-checked` states each protocol call as an ordinary method call's contract (`IterationProtocol::prepare_contract`, `CheckedIteratorCall::contract`), since upstream emits both as member calls. `emitter.rs` splits `Emitter::mark_ref_binding` out of `bind_reference` (the lowering's `ref_bindings` without a run-time alias), and `places.rs` gains `establish_copied_loans`. `stmts.rs`'s `ref_declaration` builds a forwarded handle (`ref y = x` of a `for ref` target) as the lowering's `RefDecl` branch, tested before the name's interior loans as the lowering tests it. Two older defects the loop refusal hid are fixed: a conditional expression with its own result slot received by address is received as that slot's place (`temporary_receiver`), and a pack element reading the `Bool` reference any call returns, not only a subscript, is refused (`collector.bool_reference`, `reads_bool_reference`, R3463). Contrary to the entry: a comprehension builds its own `try` and collection and is split out (R3457, 15 bodies, not 10); `ref y = x` of a loop target was refused as `ref.interior_loans`, not `ref.forwarded_handle`; a value pack's materialized source and the two hidden defects were unnamed. Found beside it: a whole assignment to a `for var` target over a reference-yielding iterator fails the import (a probe on R3400). | `tests/emit_test.rs` (`emits_for_loops`, over `FOR_LOOPS`; `emits_read_packs` for `conditional_expression_transfer`'s `main`; `emits_materialized_and_rebound_receivers` for a conditional receiver; `refuses_what_it_does_not_build` for `collector.bool_reference`). The census emitted 12,399 bodies identically (12,309 before), none differing and none emitted before now refused; no iteration label is left, and of the 206 bodies `hir.get_iter` and `hir.borrow_iter` refused, 90 emit and 90 stop at `stmt.AugAssign` (R3397). `EMITTED` is raised to 12,399. | W4.3b, W4.7 |
| W4.3e | R3424 (landed 2026-12-23) | A name a `match` aliases to another slot. A case's declaration HIR does not run, since the `PatternState` (upstream's `getPathValue` memo) already holds its path's value or its cluster's discriminant, names the slot holding it. `Emitter::local_slot` (`exprs.rs`) refused every binding in `Cfg::aliases`, although the frame's `owner_slots` are seeded with them as the lowering's `owner_vars` are. The refusal is gone and the name resolves as any local's. | `tests/emit_test.rs` (`emits_names_a_match_aliases` over `MATCH_ALIASES` and the entry's two probes). The census emits 18,597 bodies identically and 2,187 of the library's, none differing. One `expr.name` refusal is left, of another cause, a probe of R3464. `EMITTED` is raised to 18,597 and `LIBRARY_EMITTED` to 2,187. | W4.3 |
| W4.3f | R3426, R3428 (landed 2026-12-23) | A reference result in a place or a binding. Contrary to the entry, the lowering was wrong first: finding a borrow's loan lowered the borrowed place again, which evaluated a subscript's index twice, and recorded no interior origin for a field below an element, so growing the list left the borrow live. Both compilers now find a loan as upstream does, from the origin the borrow's type names, with no op: `Flatten::storage_loans` and `container_place` (`facts.rs`), and the emitter's of the same names (`loans.rs`), used by a pointer, a view conversion, a construction, a view result, a slice, and `__get_mvalue_as_litref`. A view an element lends takes the interior below it (`subscripted_origins`, R3428). A loop over an element's field borrows its place (`projected_reference_place_hir`). In the emitter, a place below a temporary the check materialized stores it first (`places.rs`'s `unstored_temporary`, `unstored_place`), a `ref` binding takes one loan per origin its reference may point into (`stmts.rs`'s `bind_place`), and a returned `ref` binding without an alias forwards its own handle. | `tests/emit_test.rs` (`emits_borrows_of_an_elements_fields`, `emits_places_of_materialized_temporaries`, `emits_bindings_of_interior_references`), `assets/ok/element_field_borrow_evaluates_index_once.mojo`, `assets/ownership_error/element_field_{pointer_stale_after_append,view_stale_after_store}.mojo`. The census emits 20 more corpus bodies identically and 2,195 of the library's, none differing. Two bodies now stop at R3427's label. `EMITTED` is raised to 18,632 and `LIBRARY_EMITTED` to 2,195. A field reached through a pointer's dereference still has the wrong origin, a checker rule of its own (R3486). | W4.3 |
| W4.3g | R3427 (landed 2026-12-23) | A by-address `read` of a value a place already holds. The consumer says it takes an address (`Uses::addressed`, set by `temporary_operand` and `read_source`), and the read builds the place's immutable reference where its load would lie (`Emitter::{place_use, lent_place}`, `exprs.rs`), as upstream lends an lvalue: a borrowing conversion's slot (`held_result`), a field of a temporary (`member_read`), a rebound field, and a walrus's destination. No load is built and then replaced. Contrary to the entry, the lowering was wrong first: a borrowing conversion of a named place was moved from the slot holding it into a second call-result slot, which ran the type's move initializer where the pin runs none. The lowering now uses the slot (`Flatten::held_conversion_operand`), lent to a `read` parameter and forwarded to an owning one. It also rejected its own output for a conversion reading a field of a temporary (`named(box().b)`), whose loaded place it now lends (`Flatten::loaded_place`). A walrus's read is deferred to its call's setup only when no reference reaches its destination (`place_setup_read`). | `tests/emit_test.rs` (`emits_places_lent_by_address`), `tests/evaluator_test.rs` (`conversion_result_is_used_in_its_slot`), and `assets/ok/conversion_result_used_in_its_slot.mojo`. Of the 74 corpus bodies the label refused, 72 emit, none differing, and 2 stop at labels other entries own: `bind.aggregate_borrow` (R3429) and `arg.temporary_receiver_reference` (R3463). No body is refused at the label. `EMITTED` is raised to 18,733, 29 of them the new fixture's, and `LIBRARY_EMITTED` to 2,215. | W4.3f |
| W4.4 | R3279 (landed 2026-12-21) | Literals, operators, and conditional expressions. Landed in the emitter as `Emitter::constant` (`constant_at`: a `kgen.param_constant` typed by `Const::value_ty`, which `constant_at` and `close_register_types` now share from `mojito-ir`), `param_constant` (`param_value_register`: a closed value's constant else the parameter constant, then its materializations at the node's type and at `literal_target`), `materialize` and `materialize_at` (`materialize_literal` and `materialize_register`: a `SIMD`'s `mojito.literal_materialize` of its storage and the `kgen.struct_create` over it, at a binding, a write, a `return`, and a field store; `literal_materializes_to` moved to `mojito-types`), `__is_run_in_comptime_interpreter`, and `call_result_operand` (`result_storage`'s constant rule: a constant a store or an operator takes, of a type owning droppable storage, held in its `$call_result_tmp_r` slot and forwarded); and in a new module, `operators.rs`, as `prefix` and `infix` (the built-in `pop` op, `index` op, or `mojito.operator_call` gap through the import's now-public `binary_op` and `unary_op`, a place operand's read and a call-result forward moved to the operator's setup as `defer_to_setup` moves them), `short_circuit` (`and`/`or` of a `Bool` result), `truth` (`scalar_truth`), and `conditional` (`ternary` and `conditional_into_slot`: a register-passable result yielded by `hlcf.if` or `hlcf.comptime.if`, any other moved by each arm into a typed `$sc` slot, through a temporary unless the arm transfers). Every value is typed where it is built, and the `$sc` slots at their `lit.var.decl`. Contrary to the entry: every corpus `hir.eval` evaluates a call (R3281); an operator a struct's dunder answers (`operator.dunder`), a chained comparison, a membership test, a `__bool__` test, and an `and`/`or` whose result is its operand's own value are method calls (R3282); nothing re-types an emitted value, since the emitter never ran `close_register_types`. | `tests/emit_test.rs` (`emits_literals_and_parameter_constants`, `emits_literal_materializations`, `emits_builtin_operators`, `emits_short_circuits`, `emits_scalar_truthiness`, `emits_conditional_expressions`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 4,285 of 14,741 bodies identically (3,426 before), none differing; `tests/heavy/emit.rs`'s `EMITTED` ratchet is raised to 4,285. | W4.3 |
| W4.5 | R3280 (landed 2026-12-21) | Member reads, function values, and parameter reads. Landed in the emitter as `member_read` (`member_expr` over `pure_field_place`: a `lit.ref.load` of the field's place, `load_place`, which `alias_read` now shares, then `copy_read`'s `mojito.value_copy` naming the type's `__copyinit__` where the check copies it, so `name_constructors` has nothing left to name for it; and a pointer's `_mlir_value`, `pointer_convert`, through the import's `pointer_conversion`), `callable_constant` (`access_family`'s guard and `callable_constant`: `Const::Function` or `Const::FunctionInstance` with the bracket's arguments and `static_value_receiver`), `name_read`'s function names (`identifier_read`'s `callable_target` and `overloads.is_function` arms, `function_name`), and the receiver and constant of a `ParamMember` or `DtypeConstant` (`lower_parameter_receiver`, `lower_dtype_constant`, `dtype_slot_register`). `callable_target`, `resolved_callable`, `selected_call`, `static_receiver`, and `static_value_receiver` moved to `CheckedOp` and `CheckedExpr`. Contrary to the entry: `type_construction.rs` is no lowering (its folds are the elaborator's, R3389), and its constructions are calls (R3281); a subscript read is its accessor's call (R3282, refused as `access.accessor_call`); a member of a call's result needs the call (R3281); `retire_unnamed_registers` needs nothing, since the emitter allocates no register it leaves undefined; the inline MLIR ops, variant ops, address builtins, and subscript and payload places are spelled almost only by the library, which the oracle cannot reach, so they are W4.5a to W4.5c. | `tests/emit_test.rs` (`emits_member_reads`, `emits_callable_constants`, `emits_parameter_reads`, `refuses_what_it_does_not_build`, `refuses_places_and_call_bound_statements`). The census of W4.4 emitted 4,486 of 14,741 bodies identically (4,285 before), none differing; `EMITTED` is raised to 4,486. | W4.4 |
| W4.5a | R3401 (landed 2026-12-22) | The library's bodies under the emitter's oracle. Landed as `library_bodies_emit_as_they_lower` in `tests/emit_test.rs`, ratcheted by `LIBRARY_EMITTED`: each of the `std` package's 2,044 units is decoded once (`PackageBodies::unit`, a `PackageUnit`, which the importer's own lowering now also reads), lowered by `lower_package_unit`, and emitted by `emit_unit` over the same nodes and declarations. It sits there and not in the heavy target, as this plan first had it, because it needs no LLVM and takes about 3 s once the package is cached; both sweeps share one comparison, `tests/emit_support`. The sweep found one emitter defect: a frame spelled its collectors' types over the declarations' pre-link field, empty for a package, so 16 bodies taking `*args` held a `VariadicPack` or `VariadicList` with no arguments; it now reads `Declarations::collector_decls`. Of 2,266 functions 1,666 are emitted, none differing, 55 are a closure storage's, which no walk emits (R3449; among them `$comptime$SIMD.slice$c1`, lifted from such a method's body), and 545 are refused. First refusals: `method.parameterized` 153 and `reference.method` 9 (R3418); `call.display` 85 (R3438); `expr.Mlir` 63 and `eval.Mlir` 20 (R3402); `call.variadic.owned_pack` 30 (R3436); `loan.interior` 25, `expr.Variant` 7, `expr.Index` 6, `store.uninit_lvalue` 5, `place.Index` 4, `reference.address` 3, `expr.Address` 2, and `place.Variant` 2 (R3403); `expr.implicit.ParamAssert` 18, `eval.ParamConstant` 9, `arg.read_unreached` 8, `store.pointer_field` 1, `method.builtin_copy` 1, and `expr.comptime_name` 1 (R3464); `call.indirect` 17 and `expr.Invoke` 2 (R3413); `call.variadic.spread` 16 (R3439); `arg.materialized_load` 13 (R3427); `closure.method` 12 (R3449); `bind.aggregate_borrow` 9 (R3428, R3429); `call.variadic.list` 6 (R3437); `expr.implicit.Inflate` 5 (R3452); `expr.name` 4 (R3424); `closure.storage` 3, `closure.lambda_storage` 1, and `call.captures` 1 (R3448); `place.reference_result` 2 and `place.materialized` 2 (R3426). Owners are matched by label and stated cause; a body refused at one construct may hold others. | A sweep over every package unit, no body differing. | W4.5 |
| W4.5b | R3402 (landed 2026-12-23) | Inline MLIR ops. Landed in a new `mlir_ops.rs` as `Emitter::mlir_op`, the counterpart of upstream's `emitMLIROperatorCall`: each operand's value in order, the one op the call names, and a `None` constant when it yields nothing, for every `MlirOpKind`. The `pop`, atomic, and cast ops are built by functions the import shares (`mojito_dialect::import::{pop_op, atomic_op, builtin_cast}`); every other op's own constructor was public already. An expression statement evaluates any inline op, and a `pop.array` value op nothing reads is its operands alone (`Emitter::discard_array_op`). `Emitter::asserted` builds the `kgen.param.assert`s ahead of a folded builtin, and `Emitter::rebound_operand` a conditional type's rebind, a field read as the load of its place rebound. The lowering marked a built-in binary op's result as built in its binding's storage (`Flatten::produced_in_place`), where the op yields a value; it now asks for a resolved dunder. Contrary to the entry: the counts were 104 (`expr.Mlir`), 2 (`eval.Mlir`), 21 (`expr.implicit.ParamAssert`), and 8 (`expr.implicit.Rebind`) corpus bodies, and `ParamAssert` was also a probe of R3464, now closed. | `tests/emit_test.rs` (`emits_inline_value_ops`, `emits_inline_storage_ops`, `emits_assertions_ahead_of_builtins`, `emits_rebinds_of_conditional_types`), and the library's sweep for the atomics and ownership marks. Of the 135 corpus bodies the four labels refused, 127 emit and 8 stop at labels other entries own: `expr.Address` (4, R3403), `collector.owner` (3, R3441), and `arg.read_unreached` (1, R3464); none differs and none emitted before is now refused. No library body is refused at them. `EMITTED` is raised to 17,626 and `LIBRARY_EMITTED` to 2,025. `pop.load` and `pop.store` keep the lowering's reference shape, a divergence (R3476). | W4.5a |
| W4.5c | R3403 (landed 2026-12-23) | Address builtins, variant storage ops, walruses, `field_ref`, interior loans, and subscript and payload places. Landed in three new modules. `address_ops.rs`: `Emitter::address_op`, and `store_uninitialized` for the store through `__get_address_as_uninit_lvalue`. `variant_ops.rs`: `Emitter::variant_op`, a construction naming its payload's `__moveinit__` at the build, a projection and an `unsafe_get` of a storage with a place loading the payload where it lies, and an `init_with=` factory's call by `callables.rs`' `placed_payload`. `walruses.rs`: the counterpart of upstream's `emitWalrus`, one store where the walrus is written (`Emitter::walrus_place`), yielding the value stored for a register-passable type and the destination for any other, which `CheckedOp::Named` now records (`yields_value`). `places.rs` gains the index and payload steps, `takes_ops` (a place only `lvalue` builds), and `storage_read`; `references.rs` gains `field_ref` (`reflected_place`); `loans.rs` names a view's interior (`mojito_ir::origin_loans::field_interior`, moved below MIR with `variant_payload_ty` and `MirIntrinsicSubscript::of`). The lowering was wrong in three places and is brought to upstream's shape: a walrus operand's store moved to the call's setup, after the later operands; an address builtin over a call's reference result did not compile or skipped the accessor; and `unsafe_get` loaded the whole storage. Contrary to the entry: `direct_borrow_interior` stays in the lowering, since no refused body needs it, and no `init_with=` probe without an inflated function exists, so the library's bodies pin that call. | `tests/emit_test.rs` (`emits_loans_of_views`, `emits_address_builtins`, `emits_walruses`), the library's sweep for the variant ops and tuple storage, `tests/evaluator_test.rs` (`walrus_operand_is_stored_where_it_is_written`), and `assets/ok/{address_of_reference_result,walrus_operand_order}.mojo`. Of the 76 corpus bodies the labels refused, 69 emit and 7 stop at labels other entries own: `arg.materialized_load` (4, R3427), `collector.owner` (2, R3441), and `place.implicit.Inflate` (1, R3452); none differs and none emitted before is now refused. No library body is refused at them. `EMITTED` is raised to 17,720, 25 of them the new fixtures', and `LIBRARY_EMITTED` to 2,098. A register-passable walrus passed by address is still read late, a divergence (R3478). | W4.5a |
| W4.6 | R3281 (landed 2026-12-21) | Direct calls and their results. Landed in the emitter as a new module, `calls.rs`: `Emitter::call` (`call_expr` and `direct_call`: a scalar's nullary construction its zero, `default_scalar_construction`; the operands in source order, `lower_call_arguments` over `bind_call_operands`, each bound as the callee's convention for it binds it; the interior invalidations, `emit_call_invalidations`; the `kgen.call` of the function the check selected, built straight from the dialect's `CallOp`, `FuncSymbolAttr`, and `CallAttr`, `import_ty_args` now public; and a raising call's flag, error slot, and `hlcf.if` error region, `raises` and `error_region`), `call_operand` (`lower_call_operand`: a retained place's mutable `ref.make`, a `mut` parameter's after its referent's read; a `read` in place, an aggregate local's `lit.ref.load` or the place's read, or its immutable `ref.make` by address; a temporary held in its `$call_result_tmp_r` slot, `result_storage`, read by a `read` parameter and forwarded to an owning one), `CallSetup` (`open_call_setup` and `close_call_setup`: setup reads, then forwards, which the operators now share), `copy_construction` (`struct_named_copy`, or `struct_copy`'s call of a declared copy initializer, its arguments by `initializer_arguments`, moved below MIR from `type_construction.rs`'s `struct_arguments`), `external_call` (`lower_external_call`), and `result_storage` and `produced_in_place`. An expression statement's call is `discard_result` (`Emitter::eval`), a call's loans `aggregate_borrows`'s call arm (`call_loans`), and a store's or an operator's operand `operand_c` (`call_result_operand`, over `result_storage`). A binding is in place when a non-raising call is the block's last op, as `lower_bind` decides. Found on the way: a re-raising handler's move had a dummy location where the lowering's register has none (`define_unspanned`). Contrary to the entry: `@implicit` conversions and the loans a call's temporary carries are W4.6a (R3404); reference results, a member of a call's result, and a retained `ref` binding are W4.6b (R3405); a converting raise needs `Error`'s `Writable` pack initializer, the fill's, so it is W4.8a (R3406); keywords, omitted defaults, variadic callees, and display constructions are the fill's (R3283), and a local or bound callee and an initializer witness R3282's; the setup's ranking in contract order met no call in the corpus that needs it. | `tests/emit_test.rs` (`emits_direct_calls`, `emits_raising_calls`, `emits_copy_constructions`, `emits_external_calls`, `emits_initializer_frames`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` (R3369) emitted 5,995 of 14,741 bodies identically (4,486 before), none differing; the call refusals left are `call.variadic` (2,643), `eval.MethodCall` (705), `call.keywords` (416), `call.display` (219), `call.indirect` (115), `bind.call_loans` (66), `call.omitted` (43), and `call.witness` (42). `EMITTED` is raised to 5,995. | W4.5 |
| W4.6a | R3404 (landed 2026-12-21) | `@implicit` conversions, and the temporaries a by-address `read` takes. Landed in the emitter as a new module, `conversions.rs`: `Emitter::conversion` (`construct_value` and `apply_conversion`: an owned source's value, a source literal materialized at the constructor's parameter, a `@__nonmaterializable` source's materialization, `materialize_conversion_source`, then the constructor's `kgen.call`, numbered before its raise flag), `read_source` (`read_conversion_source` and `read_in_place`: a named place's `ref.make` where its read would be, a temporary's call-result slot, or a `$mat_r` slot, `materialize_operand_in_slot`), `view_conversion` (`borrowed_conversion_source`: the borrowed place's `ref.make`, after the dead read through a reference parameter; the result held in `$conv_view_r` or its call-result slot with the borrow's loan, `held_result`), `materialized_conversion` and `materialized_operand` (`materialize_borrow_slot` and `read_borrow_slot`, `nominal_string_view_source` as `nominal_string_view`), `view_loans` and the conversion arms of `aggregate_borrows` (`conversion_view_loans`), and `materialize_in_slot` and `owned_temporary`. `calls.rs` gains a conversion operand's temporary path, `loaned_call_result`, `materialize_operand` for a by-address `read` of a temporary no storage holds, a transfer bound to a `read` lending its operand's place, and the conversion arm of `indirect_result`; the `kgen.call` build is factored into `callee_symbol` and `call_op`, shared with `Emitter::call`. `place_handle_ty` now narrows as the lowering's does, by the frame's `read` parameters and its `ref` parameters' origin binders (`Emitter::read_params`, `handle_binders`). The `$mat_r` and `$conv_view_r` prefixes move below MIR (`mojito_ir::slots::MATERIALIZED_SLOT`, `VIEW_SLOT`). Contrary to the entry: the loans of a construction's, a view's, or a pointer's call result, and the argument anchor, are a session of their own (W4.6a′, R3407); `bind.aggregate_borrow` is a method call's borrows (R3282); most of `arg.read_address` reads through a `ref` binding, a reference parameter, a reference result, or a pointee (R3405, relabeled `arg.read_alias`); a conversion through a constructor with a defaulted parameter is the fill's (R3283), and one through a variadic constructor (`raise 3` through `Error`'s `Writable` pack) R3282's; no corpus body reached the setup-deferred register-passable conversion or the lifted-body `bind_comptime_memory` arm, which is refused (`materialized.lifted`). | `tests/emit_test.rs` (`emits_implicit_conversions`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,098 of 14,741 bodies identically (5,995 before), none differing; the refusals of this slice's neighbors left are `bind.call_loans` (72), `arg.retained_alias` (23), `arg.read_alias` (20), `bind.aggregate_borrow` (10), `conversion.variadic` (2), and `conversion.omitted` (1). `EMITTED` is raised to 6,098. | W4.6 |
| W4.6a′ | R3407 (landed 2026-12-21) | The loans a construction's, a view's, or an origin-bearing pointer's call result carries, and the argument anchor of a loan-carrying temporary. Landed in the emitter as a new module, `loans.rs`: `aggregate_borrows`, moved from `stmts.rs`, whose operand walk now peels the uses, temporaries, and assertions `Node::new` folds (`Emitter::lent`), so a materialized temporary no slot holds carries its operand's loans and any other implicit operation, a literal's `Materialize` included, carries none; and `call_loans`, the call arm of `aggregate_borrows_unmaterialized` in its order: a construction's (`construction_loans`, `construction_origin_loans`), a view result's (`view_result_loans`: its arguments' loans, else `node_interior_loans` and a whole loan of each `lends_to_view` place), an origin-bearing pointer's (`pointer_origin_loans`), then `result_argument_borrows`. An `external_call`'s result carries none, as the lowering's fallthrough gives it. The rules that read only the owner-to-slot and slot-type tables move below MIR and are shared: `mojito_ir::origin_loans::{borrowed_ref_arguments, is_construction, place_fields, source_within, origin_places, construction_origin_places, interior_origin, pointer_place_loan, pointer_origin_loans, view_type_interior_loans}`, to which `Flatten::mir_interior_origin`, `pointer_place_loan`, `pointer_origin_loans`, and `view_type_interior_loans` delegate. `calls.rs` gains the argument anchor (`Emitter::anchor`: `anchor_temporary_argument` and `anchor_borrowing_argument`), decided once the operand is built and `result_storage` declines it, under `Emitter::anchors_allowed` (`allow_argument_anchors`, set per call's operands and cleared in a `try` part): a temporary returned through memory anchors in its call-result slot, any other in an `$arg_loan_r<N>` slot (`mojito_ir::slots::ARG_LOAN_SLOT`) read back, or passed as its reference to a by-address `read`, and kept alive by `Emitter::flush_anchors` (`flush_argument_anchors`) at an instruction's end, after an `if`'s or `elif`'s condition, before a binding's or a field store's store, after a return's or raise's operand, and at a conditional or `and`/`or` arm's end; `in_region` keeps the anchors pending outside a region past it, as the lowering's `region` does. A `Read` conversion's hidden `$mat_r` slot is now made after its constructor's result is numbered, as `apply_conversion` makes it. Contrary to the entry: `pointer_field_view_returned`'s and `assign_plain_named_view_over_source`'s `main` call `print` (R3282), so crafted probes pin the view and pointer arms; the memory form of the anchor is a call-result slot, not `$arg_loan_r`; every corpus anchor is a method call's result (R3282), so crafted probes pin each form and flush point; the pointer arm has no corpus site. | `tests/emit_test.rs` (`emits_call_result_loans`, over `CALL_LOANS` and `construction_lent_mut_converts_to_immutable`'s `Box.read` and `Box.mutated`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,108 of 14,741 bodies identically (6,098 before), none differing; no `bind.*` or `arg.anchor` refusal is left, and the 72 bodies `bind.call_loans` refused now stop at `call.variadic` (29), `eval.MethodCall` (10), `call.keywords` (9), `expr.MethodCall` (5), `arg.retained_alias` (3), and other open entries' labels. `EMITTED` is raised to 6,108. | W4.6a |
| W4.6b | R3405 (landed 2026-12-21) | A call's reference result. Landed in the emitter as a new module, `references.rs`: `Emitter::read_reference` (the `ReadReference` a use peels to, as `Node::new` does), `reference_handle` (the direct call built by `Emitter::call_returning` with its result typed as the `!lit.ref`), `reference_result_place` (`materialize_call_reference_place`: the handle held in a hidden `$call_ref_r<N>` slot, `mojito_ir::slots::CALL_REF_SLOT`, bound as a `ref` binding, `Emitter::bind_reference`, with the loans `loans.establish` records of the reference's origin places, `checked_places` over the callee's interior reference), `reference_value` (the referent's load and its copy unless the check reads it without one), and `reference_binding` (a `ref` declaration of the bare result storing the handle in its own slot, its loans from the call's argument places). `places.rs` gains `Emitter::lvalue`, which builds a place rooted at a reference result, and `reaches_reference_result`; `calls.rs` defers a reference result an operand reads as a value to its consumer's setup, after the setup's other reads (`AwaitedSetup`, `CallSetup::defer_after`), retains a place below one or a whole reference parameter through its handle (`retained_operand`), and passes a place below one to a by-address `read`; `exprs.rs` reads, returns, and projects a reference result, typing a read as the checked node's type; `stmts.rs` stores through one, discards one, binds one, and writes a register-passable referent through a `Ref`-typed slot; `loans.rs`'s `lent` passes a read reference through as any call. The loan rules the lowering's `materialize_call_reference_place` and its `ref` declarations share move below MIR: `mojito_ir::origin_loans::{reference_origin_places, interior_path, reference_loan_mutable, reference_binding_loans}`. Contrary to the entry: a reference an accessor (222), a method (31), or an address builtin (7) returns is the method calls' (R3282) or the fill's (R3403); a place a reference binding, a reference parameter, or a `$seq` binding reaches, passed by address or retained, is W4.6b′ (R3408); a member of a call's owned result, a `ref` binding of a temporary, and a materialized parameter constant are W4.6b″ (R3409); a write through a `Ref`-typed slot whose referent needs a destructor is refused (`bind.destroy_pointee`, R3403). | `tests/emit_test.rs` (`emits_call_reference_results`, over `CALL_REFERENCES`, `ref_return_call_result_field`, `always_inline_nodebug_reference_results`, and `raw_list_binder_typelist`; `refuses_places_and_call_bound_statements`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,134 of 14,741 bodies identically (6,108 before), none differing; the refusals of this slice's neighbors left are `reference.accessor` (222), `reference.method` (31), `arg.retained_alias` (25), `arg.read_alias` (13), `place.Call` (10), `reference.address` (7), and `ref.materialized` (2). `EMITTED` is raised to 6,134. | W4.6a |
| W4.6b′ | R3408 (landed 2026-12-21) | A place a reference binding, a reference parameter, or a `$seq` binding reaches, passed by address or retained. Landed in `calls.rs` as the counterpart of the lowering's `address_lowered_operand`, one arm per lowering arm: a read by address becomes the place's `ref.make` where its read lies, originating in the `ref` binding it is reached through (`address_definition`'s `LoadPlace` arm; `places::read_origin`); a whole reference parameter's is a fresh `ref.make` after its referent's dead read (`place_address`; `Emitter::addressed_read`); and a `ref` binding of a call's reference result forwards the handle it holds, its read numbered, its handle built unread, then the stored handle's `ref.make` in the read's stead (`forward_stored_handle`; `Emitter::stored_handle_operand`, over `Emitter::slot_handle`, the prefix it shares with a reference read). A retained place always passes its mutable reference (`retained_operand`), as the lowering's `retains_place` takes precedence over a `read`. The sibling sites take the same arms: a `read` conversion's source (`read_source`, its whole-parameter reference built after the constructor's result is numbered, `conversions::ReadSource`), a view conversion's borrowed source (`view_conversion`), and a `copy=` construction's (`copy_construction`). `stored_handle` and `StoredHandle` move below MIR, to `mojito_ir::place`. The lowering's `copy_construction_keywords` typed a holding place's read as the reference it holds, so `address_operand` took it for an address already and `P(copy=h)` after `ref h = p_of(p)` read uninitialized memory; it is typed as the referent now, and the operand forwards the stored handle. Contrary to the entry: no corpus site reaches the stored-handle arm (`REFERENCE_OPERANDS`'s `result_*` bodies do); a whole `mut` parameter passed to a by-address `read` (`viewl`) needs the dead read; 18 of the 25 `arg.retained_alias` sites were retained reads refused in `place_read`; and the `$seq` bodies (`pair_sum`, four `match_sequence_*` `main`s) and `copyable_iterator_reference_aggregate`'s `main` now stop at R3282's method, accessor, and variadic calls. The by-address setup read's refusal is renamed `arg.setup_by_address`; a copy read by address is `arg.read_copy`, and a place no reference reaches read by address away from the setup `arg.read_unreached` (no corpus body). | `tests/emit_test.rs` (`emits_operands_a_reference_reaches`, over `REFERENCE_OPERANDS`, `origin_of_argument_mut_slot`, `rebind_assignment`, `template_method_reference_local`, `template_method_reference_argument`, and `template_view_over_loan_carrying_argument`; `refuses_places_and_call_bound_statements` for `pair_sum` and `match_sequence_fixed_length`'s `main`); `tests/evaluator_test.rs` (`copy_construction_of_a_reference_result_binding_copies_its_referent`). A census over every `assets/ok` and `assets/ownership_ok` program emitted 6,165 of 14,741 bodies identically (6,134 before), none differing; only the 38 sites changed label. `EMITTED` is raised to 6,165. | W4.6b |
| W4.6b″ | R3409 (landed 2026-12-21) | A member of a call's owned result, a `ref` binding of a temporary, and a materialized parameter constant. Landed in the emitter as the lowering's arms, as upstream holds an expression temporary in an anonymous `lit.var.decl` and projects or borrows it there. `places.rs`: a member's object that is an owned temporary (`temporary_root`, the counterpart of `temporary_root_place`'s test over `Node::is_fresh_temporary`: a fresh temporary, `conversions::fresh_temporary`, or a parameter constant, no reference result, not materialized) roots the place at its storage (`temporary_root_place`, over `expr_c`): a memory-only conditional expression with no borrow over it in its own result slot (`Emitter::conditional_into_slot`, split out of `conditional` in `operators.rs`, the counterpart of `conditional_result_slot`), a result returned through memory in its call-result slot (`result_storage`, `loaned_call_result`, now public), and any other value in a `$mat_r<N>` slot (`temporary_slot`, `temporary_storage`'s arm); `Emitter::rooted_at_temporary` tells `member_read` to copy such a field typed as the node with no origin (`load_temporary_field`). `used` stops at a materialized temporary whose owner's slot is stored, and `place_in` roots its place there (`place_unrebound`'s materialized arm). `stmts.rs`'s `materialized_binding` is the `RefDecl` materialized branch: the temporary stored once in its owner's slot with the dead mutable `ref.make` `reference_handle`'s materialized-owner arm builds (`Emitter::materialized_operand`), the core's interior invalidations, then the place bound as before (`bind_place`, split out of `ref_declaration`). `exprs.rs`'s `implicit_value` reads a `MaterializeTemporary`, and a copy over one, as its operand's value, as the lowering folds both. Contrary to the entry: of the 10 `place.Call` bodies 6 emit (`mk`, `keep`, `mkf`, `mkg`, `make`, `spread`), and `dup` stops at `call.keywords` (R3283), `initializer_value`'s `run` at `call.indirect`, `guard_statement`'s `temporary_field_guard` at `operator.dunder`, and `temporary_field_read_drop_order`'s `main` at `call.variadic` (R3282); neither `ref.materialized` corpus body emits (`ref_binding_temporary_source`'s `main` stops at `call.variadic`, `ref_binding_owned_subscript_result`'s at `access.accessor_call`, R3282); of the 3 `expr.implicit.Copy` bodies only `pick` was this slice's (`getattr_param_member`'s `via` copies an `Invoke`, R3282; `walrus_place_targets`' `P.bump` is R3403's walrus), and it needs no slot; a materialized parameter constant's place has no site left (R3404's `materialized_operand` builds the operand, and `Color.RED.v` folds at the check); a memory-only conditional expression's own result slot was needed. The value arm moves the 81 `expr.implicit.MaterializeTemporary` bodies of R3398 on to `hir.get_iter` (69), `expr.MethodCall` (9), `operator.dunder` (2), and `call.variadic` (1). | `tests/emit_test.rs` (`emits_temporaries`, over `TEMPORARIES`, `construction_unread_struct_parameter_instances`, `fieldwise_constructor_instances`, `inlined_constructor_unread_struct_parameter`, `explicit_initializer_call`, and `struct_value_member_runtime_read`; `refuses_places_and_call_bound_statements` for `getattr_param_member`'s `via`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,172 of 14,741 bodies identically (6,165 before), none differing. `EMITTED` is raised to 6,172. | W4.6b |
| W4.7 | R3282 (landed 2026-12-21) | Method calls. Landed in the emitter as a new module, `methods.rs`: `Emitter::method_call` and `Emitter::operator_call` build a call of the method the check resolved, its operator dunders included (`ordinary_method_call`, and `reflected_operator_call` with its right operand the receiver and its left one evaluated first), as the `kgen.call` `call_resolved_methods` makes of the lowering's `call.method`, the receiver its first operand. The receiver (`lower_setup_receiver`, `lower_method_receiver`, `address_receiver`) is a place's read, its `mojito.ref_make` where the method takes it by address, of the place a stored reference is for a `ref` binding, typed immutable where a `ref self` call does not write through it (`lend_immutably`), or a temporary held in its call-result slot or anchored with its loans in a `$view_recv_r<N>` slot; a receiver read by value is read at the setup ahead of the arguments (`CallSetup::defer_first`). The loans a method's result carries are `aggregate_borrows`' method arm (`method_loans`). Shared rather than copied: `OperandBinding`, `receiver_by_address`, `reads_receiver_by_value`, and `lends_receiver_immutably` moved below MIR (`mojito_ir::call_bindings`), and `VIEW_RECEIVER_SLOT` (`mojito_ir::slots`). Found on the way: a call operand converting a place the setup reads is read whole at the setup, and a parameter constant read in place takes its call-result slot, as the lowering's `defer_to_setup` and `lower_borrowed_name_read` do. Contrary to the entry: calls through a bound, initializer witnesses, function values, accessor reads and references, truthiness tests, chained comparisons, the variadic frame, and variadic collectors are W4.7a to W4.7f and W4.8′; parameterized method calls needed nothing beyond the direct call's instantiated arguments. | `tests/emit_test.rs` (`emits_method_calls`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but those too slow in the debug build emitted 7,916 of 14,741 bodies identically (6,172 before), none differing and none emitted before now refused. `EMITTED` is raised to 7,916. | W4.6b |
| W4.7a | R3410 (landed 2026-12-21) | Static, elided-receiver, and consuming method calls, and a materialized or rebound receiver. Landed in `methods.rs`: a static method's call (`Emitter::static_method_call`, the lowering's `static_method_call`, its target `{type}.{method}` when the check named none) and one through a value whose receiver the check elided (`elided_receiver_call`, `lower_elided_receiver_call`) are the call of the declared function, built by the direct call's own emission (`Emitter::function_call`, factored out of `call_returning`) with the spelled type's instance as the `kgen.call`'s receiver. A `var` receiver is the owned call operand an owned argument is; a `deinit` one (`consuming_receiver`, `consumed_copy`: `consume_receiver`, `copy_consuming_receiver`, `consumed_copy`) is the mutable reference to the storage it consumes, the value moved out of it when register-passable, or a copy the check made, held in a call-result slot when it owns droppable storage; a `^` of a read receiver lends its operand's place. A materialized receiver is held in its owner's slot, a field of an expression temporary is its value, and a `rebind` receiver is its place's rebind step or a call's result typed as the rebind's operand and rebound (`rebound_receiver`, `Emitter::rebound_value`). Shared rather than copied: `MirPlace::rebound` and `lends_parameter_immutably`, which makes a `deinit` parameter's reference immutable in the emitter as in the lowering (R3419 asks whether upstream agrees). Contrary to the entry: parameterized method calls (`parameterized_method_call`) were left by R3282 and hidden under `expr.Invoke`; they are relabeled `method.parameterized` and filed as R3418. | `tests/emit_test.rs` (`emits_static_method_calls`, `emits_consuming_method_calls`, `emits_materialized_and_rebound_receivers`). The census emitted 8,049 bodies identically (7,916 before), none differing and none emitted before now refused; 133 of the 180 bodies first refused at the entry's labels, the other 47 stopping at labels other entries own. `EMITTED` is raised to 8,049. | W4.7 |
| W4.7a′ | R3418 (landed 2026-12-23) | Parameterized method calls (`recv.m[P](args)`, `T.m[P](args)`). Landed in `methods.rs`: `Emitter::parameterized_method_call` picks the static, elided-receiver, or instance call as `method_call_returning` does, each naming its spelled parameters (`method_param_args`), and none for a per-call clone, which has baked them; a call through a bound and one returning a reference take the paths a plain method call's take. An `Invoke` of a member and a `MethodCall` are one kind of call to upstream, so both compilers' rules now ask one question of either (`CheckedOp::is_method_call`, `CheckedTables::method_receiver`). The lowering asked `MethodCall` alone, which was a defect: a view a parameterized method returned carried no loans, so its receiver was destroyed while the view was live, and a `ref` binding of its reference lent the receiver's root. The receiver of an elided-receiver call is no longer read when it is a place or a constant, as at the pin, where a value last used before `b.same(3)` is destroyed before it. Contrary to the entry: the count was 320 corpus and 157 library functions, displays and collectors having uncovered more. | `tests/emit_test.rs` (`emits_parameterized_method_calls`, `emits_references_parameterized_methods_return`, the `method.parameterized` refusals removed), `assets/ok/parameterized_method_receiver_lifetimes.mojo`, and `assets/ownership_error/parameterized_method_view_owner_moved.mojo`. Of the 332 corpus functions `method.parameterized` and `reference.method` refused, 309 emit and 23 stop at labels other entries own: `arg.read_unreached` (5, R3464), `expr.Invoke` (5) and `call.indirect` (3) (R3413), `expr.Mlir` (3, R3402), and one each at `call.variadic.keywords` (R3440), `call.captures` and `call.undeclared` (R3448), `bind.aggregate_borrow` (R3429), `place.reference_result` (R3426), `method.builtin_copy` (R3464), and `place.implicit.Inflate` (R3452); none differs and none emitted before is now refused. `EMITTED` is raised to 17,277, 16 of them the new fixture's, and `LIBRARY_EMITTED` to 1,901. | W4.7a |
| W4.7b | R3411 (landed 2026-12-21) | A call's transfers of its arguments' loans. Landed in `loans.rs` as the counterpart of the lowering's `install_call_transfers`: `Emitter::transfer_roots` finds each `Receiver` or `Argument(i)` destination's root as the place the lowering's operand builders return (a destination without a place of its own is refused as `call.transfer_destination`, which no corpus or library site reaches), and `Emitter::install_call_transfers` establishes, per transfer, the loans its destination domain (the root whole, or the interior path below it, kept in the new `transfer_domain_loans`, which `try_part` saves and restores beside `aggregate_loans`) holds with the ones it adds. The install runs inside the call's own emission, `Emitter::call_op`, after the `kgen.call` and before its error region, as the lowering orders them; an `external_call`'s follows its op. `Emitter::establish_loans_into` (`places.rs`) builds the `loans.establish` as the import does: an interior loan's root, then the destination domain's, as root operands, and the marker originating in the destination; the `loan.interior` refusal is gone, so every caller builds interior loans (R3403's named interior in `lent_to_view` aside). Shared rather than copied, in `mojito_ir::origin_loans`: `anchors_call_arguments` (the direct and external calls now take its transfers half too), `transfer_destination` (the parameter-rooted skip), `transferred_loans` (the merge), and `TransferDomains`. Contrary to the entry: static, elided-receiver, and static parameterized calls install no transfers in the lowering, so the emitter's install none; two of its three probes transfer into `self.items`, a parameter root that installs nothing; and its third, `bundled_instance_loan_carrying_argument`'s `run`, stops next at `stmt.AugAssign` (R3397), so `transferred_view_loan_stays_shared`'s `from_read_parameter` and the crafted `filled` and `pushed` pin an installed loan instead. Planning found a check-side over-approximation, a copied list element keeping a loan on its list's elements, filed as R3420. | `tests/emit_test.rs` (`emits_call_transfers`). The census emitted 8,086 bodies identically (8,049 before), none differing and none emitted before now refused; 37 of the 45 bodies first refused at `call.transfers` emit, the other 8 stopping at `reference.accessor` (R3415), `stmt.AugAssign` (R3397), `call.keywords` (R3283), and `call.variadic` (R3417), and the five bodies refused at `loan.interior` move to `call.variadic`, `store.setter`, and `stmt.AugAssign`. `EMITTED` is raised to 8,086. | W4.7a |
| W4.7c | R3412 (landed 2026-12-21) | Calls through a trait bound, initializer witnesses, and membership tests. Landed in `methods.rs` and `calls.rs`: `member_call` picks the callee at the call site, as upstream's `emitCall` does, a declared method's `kgen.call` or, through a bound, the `kgen.call_param` of the requirement's `#kgen.get_witness` (`Emitter::witness_target`), its witness found by `mojito_ir::call_contract::method_witness`, the rule the lowering's `call_witnesses` now shares (with `calls_bound_callee`), its result adapter's constructor named as `name_constructors` names it. `Emitter::call_op` builds either op from a `CallTarget`, and `produced_in_place` counts a witness call with a receiver, as the lowering decides on it while it is still a `call.method`. `Emitter::initializer_witness_call` builds `T()` and `T(copy=x)` (the `copy=` source read shared with `copy_construction`), `Emitter::contains_call` a membership test over a nominal container, `literal_index` an integer literal's `__mlir_index__`, and `implicit_value` folds a copy of a call's result. A field the check copies for a `var` receiver is read and copied as `copy_consuming_receiver` copies it (`field_copy`), which a witness call reaches (`template_method_copied_consuming_receiver`'s `Purse.total`). Contrary to the entry: the `mojito.call_method` gap has no site (every `call.method` the lowering keeps is a `def(...)` bound's `__call__` reached by `f(x)`, R3413's), `index_of` is reached only under a `Pointer` or pack subscript (R3414), the direct result adapter has no corpus or library site and keeps its `method.result_adapter` refusal, and `via` stops next at `method.parameterized` (R3418). Planning found a `Pointer` subscript at a struct `Indexer` failing MIR verification, filed as R3421. | `tests/emit_test.rs` (`emits_calls_through_bounds`, `emits_initializer_witnesses`, `emits_literal_index_conversions`, `emits_membership_tests`, `emits_consuming_method_calls`). The census emitted 8,402 bodies identically (8,086 before), none differing: 276 of the 453 bodies first refused at `method.witness` emit, the rest stopping at `call.variadic` (R3417), `receiver.reference` and `reference.accessor` (R3415), `call.omitted` (R3283), `call.display`, `stmt.AugAssign` (R3397), and `bind.aggregate_borrow`; 38 of the 53 at `call.witness` emit, the rest stopping at `call.variadic`, `call.indirect`, and `stmt.AugAssign`; both `method.mlir_conversion` bodies emit. `EMITTED` is raised to 8,402. | W4.7b |
| W4.7d | R3413 (landed 2026-12-23) | Calls of a function value. The contract a generic callable's call carries moves below MIR first (`mojito_ir::callable_contract`, from the verifier's `instantiate_generic_callable_contract` and the lowering's `indirect_instantiation`), with the rule that such a call is a bound's requirement (`mojito_ir::call_contract::{is_callable_bound, called_bound_requirement}`). Landed in a new `callables.rs`: `Emitter::named_value_call` calls a local, a parameter, or a callable binder by name, `Emitter::invocation` a field, a lambda without storage from a slot of its own, or any other expression's value, and an `Invoke` recording an initializer witness is that witness's call. `Emitter::value_target` builds a `kgen.call_indirect` or, through a `def(...)` bound, the `mojito.call_method` of its `__call__`, both `CallTarget`s of `Emitter::call_op`. A direct call alone begins its awaited read when its setup closes (`Emitter::calls_function`); a value's and a nested `def`'s begin after the slot's loans. The lowering is brought to upstream's shape in two places: a bound's callee that is a field of a place, or a `mut` or `ref` parameter, is addressed where it lies ahead of the arguments, where its value was read first and the reads left dead. Contrary to the entry: five `Invoke`s are initializer witnesses, and a callable struct's call is a method call to the check, so none reaches this slice. | `tests/emit_test.rs` (`emits_calls_of_named_values`, `emits_calls_through_callable_bounds`, `emits_invocations`, `emits_reference_results_of_called_values`) and `tests/mir_test.rs` (`callable_bound_callee_is_addressed_ahead_of_its_arguments`). Of the 230 corpus functions refused at `call.indirect`, `expr.Invoke`, and `eval.Invoke`, 222 emit and 8 stop at causes other entries own: `call_value.omitted` (3, R3464), an inflated function value (3, R3452), `expr.Named` (R3403), and `call_value.keywords` (R3440); none differs, and in the fixtures holding them none emitted before is now refused. `EMITTED` is raised to 17,499 and `LIBRARY_EMITTED` to 1,921. | W4.7c |
| W4.7e | R3414 (landed 2026-12-21), R3415 (landed 2026-12-22) | A subscript read through its accessor, and the reference an accessor or a method returns. R3414 landed in `subscripts.rs`: `Emitter::subscript_call` builds `a[i]` and `a[i, j]` as the call `a.__getitem__(i)` is, over the method call's receiver and target rules, its raise flag before its result and each index's interior invalidations made unconditionally, as `index_expr` and `multi_index_expr` order them; an accessor taking no run-time index is passed none, carrying the index's expression (`mojito_ir::call_contract::index_parameter`, shared with `record_index_parameter`), and `type_keyed_read` builds `v[T]`; `loans.rs`'s `subscript_loans` gives a view's result its receiver's loans. Two lowering shapes it keeps are `mojo-shape` divergences (R3422, R3423). R3415 landed in `references.rs`: `Emitter::reference_handle` builds an accessor's and a method's call typed as the reference (`subscript_call_returning`, `method_call_returning`); `reference_value` reads a bare handle unless the origin borrows an argument (`reference_borrows_argument`) or the consumer's setup awaits it; `reference_result_place` adds the pointer `shared` flag, a view receiver's loan rewrite, and the setup root-receiver loan over the accessor chain (`place_chain`), its setup read beginning after them; a receiver that is a reference is its place; `method_loans` lends a method's borrowed `ref` arguments as `construction_loans` does; and `index_parameter` reads the compile-time index at its parameter's position among the accessor's own. Reading a reference by its producer's kind is a `mojo-shape` divergence (R3425). | As W4.2. | W4.7c |
| W4.7f | R3416 (landed 2026-12-22) | Truthiness `__bool__` calls, value-result `and`/`or`, and the variadic frame. Landed in `methods.rs`, `operators.rs`, `conversions.rs`, and `emitter.rs`: `Emitter::bool_call` builds a truthiness test's `x.__bool__()` as upstream emits it, an ordinary method call whose receiver the method-call rule builds (`Emitter::receiver`), so the lowering's `truthiness_operand` needs no port, and `bool_call_on` makes the call on a receiver already built, its target from `method_callee` (factored out of `method_target`) and `method_call_target`, which now takes the solved compile-time arguments. `short_circuit` takes the value path under the lowering's own predicate (the left operand a truthiness test or converting, the result not `Bool`): `value_short_circuit` tests the left operand at its own type, a scalar by `mojito.scalar_truth`, any other held in a slot its `__bool__` reads (`hold_tested_operand`), and `short_circuit_into_slot` moves each arm into a result slot, the right arm built first and the left one carrying its loans. `Emitter::convert_value` converts a value already built (`apply_conversion`'s counterpart). The frame types a collector's slot by `mojito_ir::declare::body_parameter_ty`, moved below MIR, records its convention, and counts handle binders over regular parameters only; `indirect_result` counts an accessor's result as a fresh temporary, as `is_fresh_temporary` does. Contrary to the entry: chained comparisons are split to W4.7f′ (R3430), their counterpart being the most intricate the entry named for 7 of its 368 bodies; the probe passing `*args` on is R3417's. Planning found a truthiness test of a memory-only `and`/`or` or conditional result that the lowering passes by value (R3286) and an `or` over two `StringSlice`s of different origins typed `Bool` (a probe on R1962). | `tests/emit_test.rs` (`emits_variadic_frames`, `emits_truthiness_and_value_and_or`), `mojito-ir`'s `body_parameter_ty_binds_each_collector_as_one_aggregate`. The census emitted 8,912 bodies identically (8,756 before), none differing: 141 of the 337 variadic frames emit, the rest stopping at `call.variadic` (R3417), `hir.borrow_iter` and `hir.get_iter` (R3398), `stmt.AugAssign` (R3397), `call.keywords` (R3283), and `frame.nested` (R3284); 14 of the 20 `__bool__` tests and 1 of the 4 value-result `and`/`or`s emit, the rest stopping at `call.variadic`, `call.keywords`, `hir.get_iter`, and `stmt.AugAssign`. `EMITTED` is raised to 8,912. | W4.7e |
| W4.7f′ | R3430 (landed 2026-12-22) | Chained comparisons. Landed first in the lowering (`lower_expr/ctrl.rs`, `lower_expr/expr.rs`): every link is its dunder's method call whatever its receiver's type, typed as the dunder returns (`OperatorContract::result_ty`), `struct_operator_method` deleted; a link through a `where`-refined bound now carries the refined bound, so it calls the requirement as a lone operator does; and an operand a link passes by address passes its place's reference unread, the read converted in place (`chain_link_address`, its `LinkAddress` returning the place a middle so addressed is read again from). A link's sides and each operand's binding move below MIR (`mojito_ir::call_bindings::{chain_link_sides, chain_link_binding, chain_operand_binding, lends_receiver, lends_argument}`). Then in the emitter (`operators.rs`): `Emitter::compare_chain` builds each link in the then arm of an `hlcf.if` on the one before, by the private `chain_link`, `chain_side` (an operand's setup deferral as the lowering's), `chain_address` (a temporary's `$mat_r` slot), and `chain_middle` (the first middle's `$chain_middle_r<N>` slot, a lent or addressed middle's place), a link's adjustments by `Emitter::value_adjustments` (`conversions.rs`), and `transfer` reads through a `read` over its operand. Contrary to the plan: the lowering keeps `read_place` rather than carrying each read's place, and the emitter records the place each read loaded (`Emitter::value_places`) rather than searching for it; a tuple chain stops at `call.variadic` (R3417). Planning found a computed middle passed to its next link by address, which R3432 (landed 2026-12-23) passes as a value in both: each link records whether its dunder takes its `read` receiver by value (`CheckedCompareLink::receiver_by_value`), which `chain_link_sides` reads in place of the operand's own read. | `tests/emit_test.rs` (`emits_chained_comparisons`, the `a < b < 3` refusal removed), `tests/mir_test.rs` (`bound_chain_links_call_their_requirement`, `chained_comparison_operands_pass_their_address_unread`, and `bound_operator_calls` reading a witness's requirement, which `bound_comparison_names_its_requirement` needed), `mojito-ir`'s `chain_link_mut_argument_lends_its_right_operand`, `reflected_chain_link_swaps_its_lent_operands`, and `chain_middle_taken_by_either_link_is_owned`. The 18 chain fixtures print as before on the VM and natively. The census emitted 8,919 bodies identically (8,912 before), none differing, the 7 `operator.compare_chain` bodies all emitting. `EMITTED` is raised to 8,919. | W4.7f |
| W4.7g | R3429 (landed 2026-12-23) | The loans an operator's result carries. An operator is its dunder's method call to upstream (`emitBinOpCall`, `UnaryOpNode::emitArith`), so both compilers now ask one question of either: `CheckedOp::operator_call` gives an operator's receiver and argument (a reflected one's receiver its right operand, a membership test's its container), and `CheckedOp::call_arguments` and `CheckedTables::method_receiver` answer through it. Contrary to the entry, giving the emitter a no-loans arm would have kept a fault of the lowering's, whose `aggregate_borrows` fell through for every operator: `b + 1` returning a view of `b` destroyed `b` first. Landed first in the lowering (`Node::{call_receiver, args}`, the method arm of `aggregate_borrows_unmaterialized`, and `anchor_temporary_argument`, which anchors an operator's view as it does a method's), then in the emitter (`aggregate_borrows` over `method_loans`, and `anchor`). No corpus or library body lowers differently. 26 more corpus bodies and 10 more library bodies emit, and no body stops at `bind.aggregate_borrow`. | The probes' ops export to the lowering's text. | R3282 |
| W4.8 | R3283 (landed 2026-12-22) | Keyword arguments. Landed first below MIR: the argument fill's placement rule moves to a new `mojito_ir::call_shape` (`CallShape`, `ShapedCallee`, the old `DefaultedCallee`, `resolve_callee`, `requirement_member`, and the new `place_operands`, the pure core of `place_positionally`, which reports an omitted slot as `Unplaced::LeftOut`, and `subscript_keyword_names`, `Site::of_subscript`'s naming), so the lowering's fill and the emitter share one rule (`mojito_ast::call` stays binding's owner). In the emitter, `CallSetup` holds each read and forward with the argument source it serves and `close_setup` ranks them by the contract's parameter order (`CallSetup::rank`, `close_call_setup`'s ranking; a subscript keeps source order, as the lowering closes it); `function_call` (direct, static, and elided-receiver calls), `member_call`, and `subscript_call_returning` evaluate the keyword operands after the positional ones, in source order (`Emitter::keyword_operands`, `lower_call_keywords`; a subscript's interleaved, as `multi_index_expr` evaluates them), and pass them placed (`Emitter::place_written`, `place_method_operands` against `resolve_callee`, `place_subscript_operands`); a lone `copy=` keyword over a simple place a declared copy initializer takes is read as `copy_construction_keywords` reads it (`copy_source`); interior invalidations run over every written argument and transfers root by parameter over the placed operands. Found on the way, both in `call_operand_at`: a temporary no implicit read wraps (the checker's `ContiguousSlice` of `l[0 : len(l)]`) bound to a by-address `read` was passed by value, and an implicit read's own by-address flag overrode a by-value binding; both now follow the binding, as the lowering's `temporary_operand` and `lower_call_operand` do. The lowering's `multi_index_expr` now makes a keyword subscript argument's interior invalidations too, as upstream's call emission makes every argument's (no corpus text changes). Contrary to the entry: the omitted defaults are split to W4.8b (R3433), the fill numbering their registers and slots after the body's; the collectors stay W4.8′'s; the `ContiguousSlice` bodies needed the by-address fix, not a `result_storage` change; the lowering drops a transfer into a keyword-bound argument (R3434), which no corpus call reaches. | `tests/emit_test.rs` (`emits_keyword_calls`), `mojito-ir`'s `call_shape` tests. The census emitted 9,196 bodies identically (8,919 before), none differing and none emitted before now refused; no `call.keywords` refusal is left, and of the 527 bodies it refused, 277 emit and the rest stop at `call.variadic` (R3417), `expr.Mlir`, `expr.implicit.ParamAssert`, `store.setter`, `call.omitted` (R3433), `stmt.AugAssign`, and other open entries' labels. `EMITTED` is raised to 9,196. | W4.7f′ |
| W4.8b | R3433 (landed 2026-12-22) | Omitted arguments' defaults. Landed first below MIR: the fill's rules move to a new `mojito_ir::call_defaults` (`DefaultBindings`, `Site`'s old `bound` and `self_type` with `close_parameter_type`; `Omitted` and `OmittedDefault`; `omitted_arguments`, now over the call's counts and keyword names; `passes_positionally`, `fill_call`'s choice; `bindings_of` and `passed_bindings`, the passed compile-time arguments a lookup the lowering answers from its `MirParamArg`s and register constants; `requirement_self_bindings`, `close_parameter_type`, `literal_type`, `literal_constant`, `constructed_arguments`, and `omits_any`), so the fill and the emitter share one rule; the fill keeps its builders. In the emitter, a new `defaults.rs`: `Emitter::place_filled` places the written operands and each default, positionally or by name, as the fill does (`FilledCall`), at the four sites that refused (`function_call`, `place_method_operands` against `resolve_callee`, a call through a bound included, `place_subscript_operands`, and an `@implicit` conversion's constructor, `constructor_operands`); `Emitter::filled_defaults` builds each default right before the call op, as upstream fills it while it emits the call (`evaluate_default`, `evaluate_constant`, `materialize`, `bind_temporary`), its values reserved (`Emitter::reserve_filled`, `define_filled`) and numbered after the exits' and before the copy reads', and its `$call_result_tmp_r<N>` slot declared after every other and named once its value is numbered (`Emitter::filled_slot`, `number_pending`). A call without keywords its callee's layout does not bind passes its operands as written, as the fill leaves it; transfers root over `Option<CheckedNodeId>`, a default rooting none. Contrary to the entry: `widen_index` has no counterpart, since the emitter builds an `Index` and a `MultiIndex` as the same accessor call; no default reads a passed compile-time argument at an emitted call, so the emitter passes none; `copyinit_moveinit`'s `Buf.__init__` stops next at `store.setter` (R3397) and `tempfile_mkdtemp`'s `fail_inside` at `joinpath`'s `*pathsegments` (R3417). | `tests/emit_test.rs` (`emits_omitted_defaults`), `mojito-ir`'s `call_defaults` tests. The census emitted 9,239 bodies identically (9,196 before), none differing and none emitted before now refused; no `call.omitted` or `conversion.omitted` refusal is left, and of the 87 bodies they refused, 43 emit and the rest stop at `call.variadic` (R3417), `store.setter` (R3397), `hir.get_iter`, `method.parameterized` (R3418), and `bind.aggregate_borrow`. `EMITTED` is raised to 9,239. | W4.8 |
| W4.8′ | R3417 (landed 2026-12-22) | A direct call's `read` `VariadicPack`. Landed first below MIR: the fill's collector rules move to a new `mojito_ir::collectors` (`CollectedOperands` with `Bound`, which operands a `*args` collector takes; `CollectorKind`, `collector_type`, `element_lit_ref_type`, `element_origin`; `kept_order`, the order its borrowed places are kept live), shared by `call_defaults.rs` and `variadics.rs`, whose output is unchanged. In the emitter, a new `collectors.rs`, upstream's `emitRemainingPosOperands`: `Emitter::collector` turns each collected operand, emitted where the call evaluates it, into its address at the call, right after the defaults (`pack_reference`: a place read where it lies becomes its `mojito.ref_make`, typed by its slot as `copied_variable` types it; a value with no place is bound to a `$pack_element_r<N>` slot), then the `lit.ref.pack.create` and the `VariadicPack`; `Emitter::postlude` keeps the pack's referents live right after the call op (`Postlude`), in `kept_order`. Late values and slots are numbered after the body's (`Emitter::number_late`, `SlotName`), an address leaving its read's register unused. Drop elaboration's `owned_results_of` (`register_ends.rs`) is now public, the emitter's owner rule reading it. Contrary to the plan: only direct, static, and elided-receiver calls are wired; the method, witness, and conversion sites (slice 6) are R3435. Reaching `print`'s pack exposed operand shapes where the emitter's ops differed from the lowering's, fixed here (a by-address `read` of a whole `ref` binding, a member projection out of a temporary's reference result located at its operand, an operator operand's awaited setup, a static method's argument loans, a `Pointer` receiver's mutability) or refused and filed (R3441 and R3463). Three defects the emitter had before were reached for the first time and fixed: a static or elided-receiver method's reference result was typed as its referent (`static_reference_result_argument`), a by-address receiver projected out of a call's temporary was loaded rather than addressed in the temporary's slot (`construction_lent_mut_converts_to_immutable`), and `CallSetup::defer_first` unlinked a forward while it held the block borrowed (`conditional_expression_transfer`, a panic). | `tests/emit_test.rs` (`emits_read_packs`, and refusals of each follow-up's label), `mojito-ir`'s `collectors` tests. The census emitted 11,780 bodies identically (9,239 before), none differing and none emitted before now refused; it refuses `call.display` (290), `call.variadic.list` (161, R3437), `call.variadic.owned_pack` (155, R3436), `call.variadic` (141, R3435), `call.variadic.spread` (63, R3439), `comptime.display` (44, R3438), `collector.owner` (8, R3441), `call.variadic.keywords` (5, R3440), and seven single-digit residue labels. `EMITTED` is raised to 11,780. | W4.8b |
| W4.8″ | R3435 (landed 2026-12-22) | A method's, witness's, and conversion's `read` `VariadicPack`. `Emitter::written_collector` (`calls.rs`) gathers a call's collected written operands for `Emitter::collector`, shared by `function_call` and `member_call`. `place_method_operands` places a variadic method's or requirement's operands as a direct call's (`place_filled_call`), returning the callee and the bindings its collector closes over; `method_lends` and `witness_target` refuse a variadic callee only when the call passes no collector, and a `**kwargs` one as `call.variadic.keywords`. A declared method's collector sits after its receiver in the `kgen.call` (spread + 1); a witness's `kgen.call_param` carries the spread among its arguments, as `call_resolved_methods` and `call_witnesses` place it. A conversion's constructor collecting `*args` (`Error`'s `Writable` pack initializer) takes its source as the collector's one element (`constructor_operands`, `conversions.rs`). | `tests/emit_test.rs` (`emits_method_read_packs`). The census emitted 11,912 bodies identically (11,780 before), none differing and none emitted before now refused; the method sites it reached moved to `call.variadic.list` (R3437, also the variadic subscript accessor), `call.variadic.owned_pack` (R3436), and `call.variadic.keywords` (R3440). `EMITTED` is raised to 11,912. | W4.8′ |
| W4.8‴ | R3436 (landed 2026-12-22) | An owned `VariadicPack`. `Emitter::reference_pack` (`collectors.rs`, the old `read_pack`) takes the callee's `*args` convention (`PackPassing`), as `build_collector` does: an owned pack (`var *args`, a tuple display's `Tuple.__init__` among them) addresses no operand where it lies, binds each value to a `$pack_element_r<N>` slot by a mutable reference, and marks every slot destroyed once the pack is built, with an empty postlude. A `mut` pack addresses its operands as a `read` one does, by mutable references; `mut *args` does not parse yet (R1303), so nothing runs that branch, and the lowering's `borrowed_element` now types its reference by the pack's mutability as its siblings do. The refusals of a borrowed element (`collector.mlir_result`, `collector.bool_reference`) do not apply to an owned pack. Two gaps the emitter had before were reached for the first time and fixed: a temporary a `deinit` method takes by value (`(Pointer(to=x), 7).reverse()`) is held with the loans it carries and moved out of that slot (`Emitter::anchored_receiver`, shared with a by-address temporary receiver), and an argument converted from a call's reference result (`tw(w[0], bt(w))` through an `@implicit` constructor) reads it at the call's setup (`setup_reference` looks through the conversion, as `defer_to_setup` does). | `tests/emit_test.rs` (`emits_owned_packs`, `emits_consumed_and_converted_operands_beside_tuples`, the two `call.variadic.owned_pack` refusals removed). Of the 183 corpus bodies the label refused, 132 emit, and the rest stop at `call.display` (14, R3438), `collector.bool_reference` (13, R3463), `call.variadic.list` (12) and `call.variadic` (1, both R3437), `method.parameterized` (6) and `reference.method` (1, both R3418), `expr.name` (3, R3424), `conversion.borrow_source` (2, R3464), `collector.owner` (1, R3441), and `bind.aggregate_borrow` (1, R3428, R3429); none differs and none emitted before is now refused. `EMITTED` is set to 16,245, the heavy sweep's own count over every fixture but `nested_overloaded_operator_folds` (R3369); W4.9g's 16,174 was 61 above its census's 16,113, which that sweep could not reach. `LIBRARY_EMITTED` is raised to 1,695 (29 of the 30 library functions the label refused). | W4.8′ |
| W4.8⁗ | R3437 (landed 2026-12-22) | A homogeneous `VariadicList`, and variadic accessors. What a list's constructor takes moves below MIR first (`mojito_ir::collectors::{list_array_type, array_lit_ref_type, list_constructor_args}`), shared with `build_variadic_list`. `Emitter::reference_list` (`collectors.rs`) then builds the list as the fill does: each element addressed where it lies when it is a place's or a variable's read, else bound to a `$list_element_r<N>` slot; the `pop.array.create` of the references in `__passed_varargs__`; the call of `VariadicList.__init__`; and a postlude keeping the borrowed slots live, last to first, then the array. An accessor's callee, placement, and collector travel together as an `AccessorShape` (`subscripts.rs`), so `Emitter::accessor` collects a variadic accessor's indexes for reads, stores, and compound stores alike. A setter's collector and defaults lie where its call does: at the store, or at the subscript when the setter raises. The lowering marked every value slot of a borrowed list destroyed, so a register-passable temporary's destructor never ran; the fill and the emitter now keep the slot live and let the caller destroy it, as a pack's. | `tests/emit_test.rs` (`emits_variadic_lists`, `emits_variadic_subscripts`, the `call.variadic.list` refusal removed) and `assets/ok/variadic_list_temporary_destroyed.mojo`. Of the 191 corpus bodies the two labels refused, 140 emit, and the rest stop at `method.parameterized` (25, R3418), `call.display` (11, R3438), `expr.implicit.Inflate` (5, R3452), `expr.Mlir` (4, R3402), `loan.interior` (2, R3403), and one each at `collector.bool_reference` (R3463), `expr.name` (R3424), `collector.owner` (R3441), and `call.variadic.keywords` (R3440); none differs and none emitted before is now refused. A compound store whose index the getter's collector takes from the setter does not compile in the lowering and is refused here (`store.collected_index`, R3470). `EMITTED` is raised to 16,392 and `LIBRARY_EMITTED` to 1,701. | W4.8‴ |
| W4.8⁗′ | R3438 (landed 2026-12-23) | A display construction. The constructions themselves already emitted, a list display's owned `VariadicList` since W4.8⁗ and an initializer list's constructor call as any call's; what the slice builds is where a display lies. `Emitter::bound_operand` (`calls.rs`), called for an argument, a keyword argument, and a getter's or a setter's index, builds a display bound to a parameter (`Emitter::setup_display`) at its consumer's setup: its elements' lvalue work runs where written, and its element reads, its construction, its temporary's binding, and the forward out of that temporary's slot move to the setup together (`Emitter::awaited_operand`, which reference results share). A receiver, an operator's operand, and an assigned value are built where written. A deferred display is built early and placed late, so what a call's fill defines can no longer be numbered as it is reserved: each call's defaults, collector, and postlude are one part of the fill (`Emitter::begin_fill`), and `Emitter::fill_places` numbers the parts, and declares their slots, by where they lie in the finished body, in the order the lowering's fill visits it (`dialect::export::mir_ordered_ops`). That replaces `Emitter::hoist_fill` and removes the `try.reraise_slot` refusal. Displays reached three gaps for the first time, all fixed: a literal variable materialized at its parameter's type is read at the setup (`Emitter::materialized_literal`), an accessor chain through a materialized value is judged under the uses over each object (`Emitter::chain_objects`), and an element read out of a call's reference result (`[pick(b)]`, `(pick(b), 2)`) is a temporary like any other, so `arg.reference_result` is gone. Contrary to the entry: the count was 608, and the lowering had a defect: its probe of a materialized chain root stored the value, and the read then built it again (`comptime w: W = {n, n * 2}`, `w[0]`); `reads_materialized_temporary` now reads any such chain where written. | `tests/emit_test.rs` (`emits_display_constructions`, `emits_filled_operands_at_every_setup`, `emits_literal_reads_at_the_setup`, the `call.display` refusals removed), `tests/mir_test.rs` (`materialized_accessor_root_is_built_once_per_read`), and `assets/ok/comptime_brace_binding_read_once.mojo`. Of the 608 corpus functions the label refused, 552 emit and 56 stop at labels other entries own, most at `arg.read_unreached` (8, R3464), `expr.name` (6, R3424), `place.implicit.Inflate` (5, R3452), `closure.storage` and `closure.lambda_storage` (4 each, R3448), `loan.interior` (3, R3403), and `method.parameterized` (3, R3418); none differs and none emitted before is now refused. `EMITTED` is raised to 16,952, 8 of them the new fixture's, and `LIBRARY_EMITTED` to 1,771. | W4.8⁗ |
| W4.8⁗″ | R3439 (landed 2026-12-23) | A spread argument. The check records which binding the name under a spread reads (`Checker::record_unpacked`), so a nested `def` spreading a captured pack compiles, and the lowering loads such a pack through its capture's reference. The fill's rules move below MIR (`mojito_ir::collectors::{Concatenation, Segment, pack_value_type, converted_pack_type}`), and a concatenation now binds a register-passable `read` parameter to a `$pack_element_r<N>` slot, as a pack without unpacks does. In the emitter, `Emitter::call_operands_into` (`calls.rs`) reads a pack a call unpacks where it is written (`Emitter::unpacked_operand`): moved for `*args^`, loaded for `*args`, its `_value` for a segment of a concatenation (`Emitter::concatenates`). `Emitter::collector` passes one unpacked alone as it is, an owned one rebuilt at its callee's trait (`Emitter::converted_pack`), and concatenates the rest (`Emitter::concatenated_pack`), its runs built by the steps `reference_pack` is now made of (`addressed_elements`, `references`, `pack_over`). Contrary to the entry, the count was 66, `U.inner` holds no spread, and a spread operand's loans were refused too. Landed with it: R1620, and the pin's rule for a move capture (`Checker::check_move_capture`), which the captured pack reached. | `tests/emit_test.rs` (`emits_spread_arguments`, the `call.variadic.spread` refusal removed), `tests/mir_test.rs` (`a_concatenation_holds_a_value_parameter_in_its_own_slot`), `tests/checker_test.rs`, `mojito_ir::collectors`' unit tests, `assets/ok/pack_spread_captured.mojo`, `assets/ok/move_capture_of_value_bindings.mojo`, and `assets/type_error/capture_move_of_read_value.mojo`. All 66 corpus bodies the label refused emit; none differs and none emitted before is now refused. `EMITTED` is raised to 18,920, 66 of them the new fixtures', and `LIBRARY_EMITTED` to 2,245. | W4.8⁗′ |
| W4.8⁗‴ | R3440 (landed 2026-12-23) | A `**kwargs` keyword collector. The fill's rules move below MIR (`mojito_ir::collectors::{keyword_collector_type, collected_keywords}`, `mojito_ir::callable_contract::applied_callable_contract`, and `CallShape::from` a function type), and the emitter builds the collector where the fill does, after the defaults and before the `*args` collector (`keyword_collectors.rs`'s `Emitter::keyword_collector`, placed by `defaults.rs`'s `Emitter::place_collectors`), in direct, method, witness, and function-value calls (`callables.rs`'s `Emitter::place_value_operands`). Found on the way, in the lowering: a call through a function parameter did not record its callee's type, so `f(1, b=2)` stopped with "invalid checked program", and a `def(var **kw: T)` bound was refused though the function type was accepted; its requirement call is now filled by the bound's contract. A subscript through a `**kwargs` accessor stopped in the lowering and is now a checker error (`docs/non-goals.md`). | `tests/emit_test.rs` (`emits_keyword_collectors`, `emits_keywords_through_function_values`, both refusals removed), `tests/checker_test.rs`, and `assets/ok/kwargs_through_function_values.mojo`. Of the 10 corpus bodies the two labels refused, 9 emit and one reaches R3463's `collector.bool_reference`; none differs and none emitted before is now refused. `EMITTED` is raised to 18,952, 23 of them the new fixture's. | W4.8⁗″ |
| W4.8⁗⁗ | R3441 (landed 2026-12-23) | A pack element with no place of its own. `Emitter::element_owners` (`collectors.rs`) is now the whole of the lowering's rule: a field or a payload read out of a value names the owner of that value, and any other op, an operator or an inline `__mlir_op` among them, names none, its result being a value of its own. Contrary to the entry, the lowering looks through no operator to its operands. Three gaps the refusal hid were closed with it. The dialects' `owned_results_of` (`check_lifetimes/register_ends.rs`) left out the built-in operators MIR's `owned_result_regs` lists, so `not x`'s slot was marked destroyed where the call keeps it live; it now reads `scalar_form`, and drop elaboration is unchanged, since no scalar's drop runs code. A field of a value walrus's result (`print((t := r).x)`) is addressed in its slot (`Address::Field`), the lowering's `borrowed_field`. A truthiness test of a `SIMD` name (`if v:`, `not v`) reads the name's value and not its place (`Emitter::value_name`), as `lower_borrowed_name_read` leaves it. | `tests/emit_test.rs` (`emits_pack_elements_with_no_place`, `emits_truthiness_of_vectors`). Of the 19 corpus bodies the label refused, 18 emit and one stops at `receiver.short_circuit` (R3465); none differs and none emitted before is now refused. `collector.owner` refuses only a read through the reference a call returns, which no corpus body reaches. No library body was refused at it. `EMITTED` is raised to 18,970. | W4.8⁗‴ |
| W4.8⁗⁗′ | R3463 (landed 2026-12-23) | Seven operand shapes that read or anchored a value where the lowering does not. Three were the lowering's defects, fixed there first. A `__bool__` over a parameter constant loaded the constant's slot twice (`lower_borrowed_name_read`). A `ref` binding of a value an accessor returned held a loan of the accessor's receiver, which rejected a later move of it (`reads_owned_subscript`, `mir/facts.rs`). A `var self` receiver that carries a loan was read out of its anchor slot and not taken, so it was destroyed twice (`lower_method_receiver`). Four were the emitter's. A constant read off a type (`Int32.dtype`, a parameter member) is held in a `$call_result_tmp_r<N>` slot (`Emitter::type_constant`). A pack element reading a returned reference judges the referent the read has, not the callee's declared one, so a `Bool` goes uncopied. A `deinit self` temporary passed by value goes through its result slot. A static method called through a parameter constant evaluates nothing (`elided_receiver`). A temporary's reference as an argument and a keyword subscript's reference index matched once unrefused. The refusals also hid an ordering defect: taking an operand's read back erased the op an awaited sibling call was to follow, and the sibling was then called too late (`Emitter::move_awaited_start`). | `tests/emit_test.rs` (`emits_arguments_reading_a_temporary_reference`, `emits_boolean_references`, `emits_deferred_reference_calls_in_order`, `emits_type_constants`, `emits_conditions_over_constants`, and their neighbors), `assets/ok/ref_binding_owned_subscript_base_moved.mojo`, `assets/ok/consuming_receiver_view_temporary.mojo`. All 38 corpus bodies the seven labels refused emit, none differs, and none emitted before is now refused. The evaluation order the lowering gives a free call returning a reference differs from the pin's and stays with R3425. `EMITTED` is raised to 19,033, the two fixtures' 25 bodies included. | W4.8⁗⁗ |
| W4.8⁗⁗″ | R3464 (landed 2026-12-23) | The stage's small leftovers. Most were refusals of ops the emitter already built. A by-address read of a place no reference reaches is the `ref.make` its read would be. A compile-time call read in place (`TypeList[...]()`) is a temporary. A parameter constant and a transfer are statements, the transfer dropped in a hidden slot when its type owns storage. A built-in `.copy()` is a value read, and a store into a pointer's `_mlir_value` stores the pointer. A transfer moves a field's or a `rebind`'s place out, and takes any other operand's value (`(lambda ...)^`); a `rebind` is a place of its own (`Emitter::place_in`). A view conversion of a source that names no place loans the storage its value was read from (`Emitter::view_conversion`), a `copy=` source no simple place holds is the call's keyword operand (`Emitter::unplaced_copy_source`), and a field of a value walrus is read out of its value. An index an accessor takes by `mut` is held by its place (`Emitter::retained_index`), which each accessor addresses or reads for itself (`Emitter::adapted_index`). Four defects outside the emitter were fixed first. `fold_infix` folded no `IntLiteral op FloatLiteral` (`comptime tau = 2 * 3.5`). The setter's index was a `ref` binding's raw handle when the getter took it by `mut` (`xs[0]` bound by `ref r`), and its receiver was too (`Flatten::reload_augmented_source`). A setter alone taking the index by `mut` turned the getter's read of it into a reference (`Flatten::setter_rereads_index`). A write-back's setter kept the getter's conversion of the index (`check_shared_subscript_operands`). Contrary to the entry, the emitter does not port `callable_targets`: the default a call through a held function leaves out belongs to the function's type (R1084). | `tests/emit_test.rs` (`emits_operands_without_a_simple_place`, `emits_copy_constructions_from_temporaries`, `emits_indexes_taken_by_mut`, `emits_fields_of_value_walruses`), a unit test in `fold.rs`, `assets/ok/comptime_int_float_literal_mix.mojo`, and `assets/ok/subscript_index_taken_by_mut.mojo`. The 50 other corpus bodies refused at the entry's labels emit, and the three of `call_value.omitted` go to R1084; none differs, and none emitted before is now refused. No library body is refused. Over 19,088 lowered corpus bodies only the one reading `tau` changed. `EMITTED` is raised to 19,115, the two fixtures' 32 bodies included, and `LIBRARY_EMITTED` to 2,266. | W4.8⁗⁗′ |
| W4.8⁗⁗‴ | R3465 (landed 2026-12-23) | A memory-only `and`/`or` used where it lies. The lowering was wrong first: only a conditional expression answered `expr_c` with its result slot, so every by-address reader of an `and`/`or` (a receiver, a `read` argument, an operator or subscript operand, `in`, `Bool(...)`, a nested `or`) took the slot's forward, a value, and failed MIR verification. `Node::owns_result_slot` (`mir/facts.rs`) is now the one rule for both, `short_circuit_into_slot` returns its slot, and `truthiness_operand`'s own rewrite of that forward is gone. Three defects beside it are fixed. A conditional the check materialized for a reference into it (`(e if c else o).value()`) was taken by its result slot and not its owner's, so it was freed before the reference's use. A `^` left operand moved into the slot its test reads as well as out of it, where the pin moves it once. A register-passable conditional passed by address (`len(Span(a) or Span(a))`) got no storage, since `owned_temporary` did not count an `if`'s result as fresh. The emitter follows: `own_result_slot` answers for both through `Emitter::short_circuit_into_slot`, a bare conditional is a statement, and `receiver.short_circuit` is gone. | `tests/emit_test.rs` (`emits_conditional_results_by_address`) and `assets/ok/and_or_result_by_address.mojo`. The 2 corpus bodies refused at the label emit; none differs. `EMITTED` is raised to 19,149, the fixture's 32 bodies included. | W4.8⁗⁗″ |
| W4.8a | R3406 (landed 2026-12-22) | A converting raise. A raise edge whose node records a raise conversion converts its error in its error region, as upstream's `emitRaise` converts a raised value to its error slot's type and the lowering's `convert_raised`, `error_region`, and `converted_error` build it: `Emitter::raise_edge` (`calls.rs`) takes each site's conversion beside its raised type, so every caller states one (`raise_conversion` reads a node's; a truthiness test passes its own; the four `@implicit` conversion sites pass none, as `entry.rs` never converts), types the routed slot, then writes the error to a fresh `$edge_error<N>` slot of the edge's own; `error_region` builds `Emitter::converted_error` (`conversions.rs`: the target's `@implicit` constructor called on the slot's immutable reference when it reads the error by address, its collector readdressing it and keeping the slot live, else on the error moved out by `Emitter::move_out_of`, `stmts.rs`), then `Emitter::raise_exit`, now public, routed by the unconverted type. A `try`'s re-raising handler converts by the `try`'s `reraise_conversion` the same way, located at the slot's first store, else at a dummy span, as `reraising_handler` locates it. The handler is built after the `finally`, as the lowering builds it, but the fill numbers a region op's values in region order, so the values its conversion reserves are moved ahead of the `else`'s and the `finally`'s (`Emitter::hoist_fill`, `emitter.rs`); a handler binding a fill slot is refused as `try.reraise_slot`, which no corpus or library body reaches. Contrary to the entry: `try_typed_except_clauses`'s `converts_to_error` is a call's conversion and its `nested_finally` the re-raise's; `call.raise_conversion` refused 8 corpus bodies, not 3; and `typed_then_rest`'s `fs()` raises a `String` converted by moving it into `Error.__init__(String, depth=)`, its default filled. The lowering's seven getter and setter sites (R3397) and a raising built-in operator or compare chain (`operator.raises`, no corpus body) have no emitter site yet; when they land they pass their node's conversion to `raise_edge`. | `tests/emit_test.rs` (`emits_converting_raises`, the `call.raise_conversion` refusal removed). The census emitted 11,920 bodies identically (11,912 before), none differing and none emitted before now refused: of the 9 bodies refused at `call.raise_conversion` or `try.reraise_conversion`, 8 emit and `always_inline_resolved_method_calls`'s `main` stops next at `call.display` (R3438). `EMITTED` is raised to 11,920. | W4.8′, R3435 |
| W4.9 | R3284 (landed 2026-12-22) | Nested functions without storage. Landed first below MIR: the closure analysis moves to a new `mojito_ir::closures` (`NestedNode`, `NestedInfo`, `NestedCapture`, `ClosureStorage`, `analyze_root_children`, `scope_registry`, `capture_parameters`, `storage_parameter`, `nested_handle_binders`, `generic_callable_param_decls`, and `nested_callable_ty`, MIR's old `mir_nested_callable_ty`), read by MIR's `nested.rs` and the emitter; `emit-mir` of the 134 fixtures declaring closures stays byte-identical. Then the emitter's `closures.rs`, upstream's `ClosureEmitter`: a body's frame carries its `ClosureScope` (its starting binders, the registry, and its closures not yet emitted), and the walk emits each closure without storage where its declaration or lambda stands (`Emitter::emit_closure`), its lifted body framed by the generalized `Callable` (`emit_closure_body`) in the scope its declaration sees (the enclosing body's binders, its region's `comptime for` indices, its own, and the inherited registry), each closure the walk never evaluates (a lambda in a compile-time argument) once the walk ends; `emit_unit_with_closures` returns them beside the body (`EmittedUnit`). A call by name is `Emitter::nested_call`, a direct call of the lifted body through `function_call`, and a read by name, a bracket over one, or a lambda is its `mojito.closure_make` (`Emitter::closure_value`). The `frame.nested` refusal is gone; a closure's storage is refused by `closure.*` labels. Contrary to the entry: `callable_values.rs` is a dataflow analysis over lowered MIR, not a lowering (its reader is R3413's); the storage-less capture lowering is dead (R1946); a storage's members are synthesized bodies (R3394); and the emitter still reads the declarations MIR's lowering makes of closures (W4.9e). | `tests/emit_test.rs` (`emits_nested_functions`, `emits_closures_where_declared`, `refuses_closure_storage`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 12,041 unit bodies identically (11,920 before; 121 of the 333 `frame.nested` bodies) and 268 lifted bodies, none differing and none regressed; the rest of the old `frame.nested` bodies stop at `closure.storage` (86), `stmt.AugAssign` (30), an inflated function value (31), `call.indirect` (20), and `closure.lambda_storage` (15). `tests/heavy/emit.rs` compares every closure emitted and ratchets 12,309. | W4.8b |
| W4.9a | R3452 (landed 2026-12-23) | An inflated function value (`ImplicitOp::Inflate`). Landed as `Emitter::inflated_value` (`exprs.rs`): the empty `kgen.struct_create` of the inflated type, which alone names the callee, as upstream's `getInflatedClosureTarget` does, so the function under it is never evaluated. An in-place `read` of one is no read of a place (`Emitter::inflates`, `calls.rs`): it is a temporary operand, held in a `$mat_r<N>` slot where the parameter takes it by address. | `tests/emit_test.rs` (`emits_inflated_functions`). The 56 corpus bodies the census refused here emit but one, `generic_struct_initializer_callable_bound`'s `main`, which reaches R3463's `collector.bool_reference`; none differs. `EMITTED` is raised to 18,568 and `LIBRARY_EMITTED` to 2,185. | — |
| W4.9b | R3448 (landed 2026-12-23) | A closure's storage built in the enclosing body. Landed as the emitter's `closure_storage.rs`, upstream's `ClosureEmitter::emitClosure` and `resolveAnonymousClosure`: `Emitter::closure_storage` calls the storage's `__init__` over each capture's place (`capture_place`, `captured_slot`), a declaration stores it in its slot (`closure_declaration`), and a lambda builds it in a slot of its own (`lambda_slot`), which `own_result_slot`, the old `conditional_result_slot`, hands a reading consumer. A call by name, or of a lambda where it stands, is a `kgen.call` of the storage's method on `closure_receiver` through `function_call`; a read by name is the slot's. Every call op ends in a `CallTail`: its raise edge, its transfers, and its `CallCaptures`, the captured owners' slots as trailing operands under a `CapturesAttr`, and the owners its closure arguments and its callee keep alive. A closure's value carries its reference captures' loans (`capture_loans`). A capture-free closure a sibling captures has a slot too, which the pin rejects (R3480). Contrary to the entry: the storage lambda invoked at explicit parameters, and `f.__call__[T](x)`, were not the emitter's gap. The check left such a call at the storage's name before the lift, which `CheckedTables::storage_calls` now retargets at the lifted `__call__`, so both lowerings call it directly. | `tests/emit_test.rs` (`emits_closure_storage`, `emits_captures_of_calls`, `emits_captured_closures_without_storage`, `refuses_closure_storage_methods`, since R3449 `emits_closure_storage_methods`). Of the 116 corpus bodies the entry's labels refused, 110 emit, none differing, and 6 stop at `place.implicit.Inflate` (3, R3452), `arg.materialized_load` (R3427), `arg.temporary_receiver_reference` (R3463), and `call.variadic.keywords` (R3440). `EMITTED` is raised to 17,830 and `LIBRARY_EMITTED` to 2,107. | W4.9 |
| W4.9c | R3449 (landed 2026-12-23) | A closure storage's method framed, its captures read through `self`. Landed as upstream's `liftClosureIntoMethod`: `emit_closure_body` takes a `StorageReceiver` (`closure_storage.rs`), whose storage is the frame's leading `read` parameter and whose captures bind the slots after the named result, and `Emitter::capture_storage_prologue` fills each with a reference to the field keeping it. The slots' analysis moved below MIR for both lowerings (`mojito_ir::closures`' `CaptureSlots`, `CaptureStorage`, `CaptureField`, `shadowed_captures`). The emitter's parameter tests count the frame's parameters (`Emitter::n_params`), not HIR's, which hold the captures too. A sibling's closure is read through its capture's reference. A storage that moves its binders is emitted, then refused with everything lifted under it as `closure.binders` (`ClosureStorage::moves_binders`). | `tests/emit_test.rs` (`emits_closure_storage_methods`, `emits_captured_siblings`, `refuses_moved_storage_binders`). 147 more corpus bodies emit, none differing: 144 methods, a default, and 2 closures nested in a method. 33 stop at `closure.binders` (R3450) and 1 at `arg.materialized_load` (R3427). The sweeps now excuse only a storage's synthesized members and witness (R3451). `EMITTED` is raised to 17,977. `LIBRARY_EMITTED` stays at 2,107, as each of the library's 12 such bodies moves its binders. | W4.9b |
| W4.9d | R3450 (landed 2026-12-23) | A storage's enclosing binders moved to its own over the emitted ops, as `liftClosure` does. The rule moved below MIR (`mojito_ir::storage_binders::StorageBinders`), leaving MIR's `MutTypeVisitor` an adapter over it. The replacer of `transforms::instantiation` became `attr_type_replacer`, upstream's `AttrTypeReplacer`, over a client's policy (`Replacement`): `Instantiation`'s, whose instances are unchanged, and `StorageBinders`', which also moves a call contract's own declarations. It lists the attributes a body keeping its slots holds (a store's binding type, a place's and a loan's types), and a `comptime for`'s binder takes its replaced sequence's type. `Emitter::own_storage_binders` applies it by `replace_generator` once everything under a storage is emitted, inner storages first. The parameters a moved binder types are read off the lifted functions' declarations, which MIR's lowering has moved already. So are the contracts calls carry, so the emitter needs no `follow_moved_contracts`. Contrary to the entry: `generic_nested_def_captures.mojo`'s storages name no enclosing binder, and already emitted. Lifting the refusal showed one other gap: a `def(...)` bound called through its capture is read through the capture's reference, as a `ref` parameter's is (`Emitter::bound_callee`). | `tests/emit_test.rs` (`emits_moved_storage_binders`, in place of `refuses_moved_storage_binders`; `emits_lifted_defaults`). The sweeps now also verify each emitted generator in a module of its own (`tests/emit_support`), which reads the function type the text leaves out. All 33 corpus functions and all 12 of the library's emit, none differing. `EMITTED` is raised to 18,010 and `LIBRARY_EMITTED` to 2,119. | W4.9c |
| W4.9e | R3453 (landed 2026-12-23) | Nested functions and closure storages declared before any body. Landed as `mojito_ir::declare::nested`, which `declare_unit` runs after each frame, over `mojito_ir::closures`: every lifted body, a closure's storage with its members, conformances, and `__call__` witness, and each `$default$` function, with the lambdas in it. The declaration half of `own_storage_binders` moved there, so those declarations name the storage's own binders from the start and the lowering moves only its bodies. Beyond the entry, the `$comptime$` functions a body's compile-time expressions lift, and the lambdas in them, are declared there too (`ComptimeThunks::declared`, the lowering's walk without the body's HIR, which only what a binding denotes needs), so the lowering takes the declarations by shared reference and makes none. The emitter returns a body's closures in declaration order. | `emit-mir` of all 3,736 `assets` fixtures byte-identical to the previous build's, diagnostics and exit codes included, `nested_overloaded_operator_folds` at a longer timeout. Over the 2,132 programs of `assets/ok` and `assets/ownership_ok` that compile the emitter lists its functions in the lowering's order. `tests/mir_test.rs` (`a_program_declares_what_its_bodies_nest_before_lowering_any`) and `tests/emit_test.rs` (`emits_functions_in_declaration_order`). | W4.9 |
| W4.9f | R3451 (landed 2026-12-23) | A storage's synthesized members and `__call__` witness. Landed as the emitter's `storage_members.rs`: `StorageReceiver::emit_members` frames the fieldwise `__init__` and the lifecycle members as a struct's are (`synthesized.rs`, over a `SynthesizedOwner` in place of the checked struct, a reference capture's step storing its `ref` argument's reference), and `StorageReceiver::emit_call_witness`, upstream's `emitStorageCallWitness`, a body of its own (`StorageCall`, `Emitter::{storage_call, forwarding_call}`). What the members take and how the witness forwards each slot moved below MIR, one rule both lowerings read (`ClosureStorage::{initializer_parameters, lifecycle_members, forwarded_receiver, forwarded_argument}`, `forwarded_reference`, `FieldwiseParameter::stored_reference`). A synthesized initializer's result convention is its declaration's: the lowering decides a storage's before declaring the struct, so asking the finished declarations answers otherwise. | `tests/emit_test.rs` (`emits_storage_members`). All 503 corpus members and all 54 of the library's emit, none differing, and `emit-dialect` of 331 fixtures is byte-identical. The sweeps excuse no lowered function any more. `EMITTED` is raised to 18,513 and `LIBRARY_EMITTED` to 2,173. | W4.9d, W4.9g |
| W4.9g | R3394 (landed 2026-12-22) | Synthesized members, defaults, compile-time bindings, and lifted functions. `emit_unit` and `emit_module_initializer` return every function a unit lowers to, in the lowering's order (`Emitted`), matching over `UnitFrame::of`; `unit_bodies`, `EmittedUnit`, the `*_with_closures` entry points, and the `frame.synthesized` and `frame.thunk` refusals are gone. `synthesized.rs` frames a fieldwise `__init__` and the lifecycle members and builds them field by field (`Emitter::synthesized_member`); `thunks.rs` lifts each evaluated default (`emit_defaults`) and each compile-time expression (`emit_thunks`) as a body returning one checked expression, whose bindings and temporaries live in compile-time memory. What a body's compile-time names denote and what it lifts moves below MIR to a new `mojito_ir::comptime_thunks`, one rule both read before building an op. A compile-time name is its expression, never a slot or a place (`Emitter::denoted_name`), a display is built where it crosses (`crossing_operand`). Contrary to the entry: the lowering had to change first, since it read such a name as a place at its call's setup and declared a slot nothing used (`setup_read`); a thunk may still stop at another entry's construct, most at `call.display` (R3438). Found on the way: a display bound in an untaken `comptime if` arm, or after a `return`, was lifted and rejected, where upstream emits no dead statement, so dead statements now lift nothing. | `tests/emit_test.rs` (`emits_synthesized_members`, `emits_lifted_defaults`, `emits_comptime_bindings_and_thunks`), `tests/mir_test.rs` (`comptime_name_operand_declares_no_slot`), `tests/comptime_test.rs` (`dead_code_lifts_no_compile_time_expression`). A census over the `assets/ok` and `assets/ownership_ok` programs emits 16,113 functions identically (13,052 before): 2,272 synthesized members, 447 compile-time thunks, 76 defaults, and 266 more bodies and closures. `tests/heavy/emit.rs` now fails on a lowered function no unit emits but a closure storage's, and ratchets 16,174. | W4.9, W4.2a |
| W4.10 | R3285 (landed 2026-12-22) | `.mir` artifacts become canonical dialect text, with a reader for the old version. Landed as artifact format 2 (`docs/artifact-format.md`, `dialect::artifact`): the module of the artifact program's generators and materialized declarations, carrying `mojito.artifact_version<2, 0>`, verified, and printed once in a fresh context. Contrary to this plan, its given names are kept: a value's name `r<N>` is its register (`value_register`), so name-erased text does not read back (R3455). The elaborator clones the module the reader parsed (R3389), which the reader exports only for the MIR verifier (R3286). Over 32 fixtures and the 13 frozen format 1 artifacts the export's MIR text equals the old artifact's and the program runs alike; the text is 1.28 to 1.40 times format 1's bytes. | Old and new artifacts run alike. | W4.9 |
| W4.11 | R3286 (landed 2026-12-23) | The emitter builds what runs, and the MIR lowering is deleted. `src/emission.rs` emits the program's bodies and the package's (`mojito_emit::program::emit_program`), `check_lifetimes::check_emitted` checks the module emitted, and only then is it exported to the MIR the later stages still import. The lowering, its facts, its text reader with 291 minors of upgrades, and the emitter's oracle and its heavy sweep are gone, about 43,000 lines. Artifact format 1 is retired (`docs/non-goals.md`), and its frozen artifacts are converted. Two bodies differ from the lowering's on purpose: a discarded bare place is no use of its owner, as at the pin, and a pointer aggregate's loan reads its operands in the emitter's order. `emit-mir` no longer refuses a program whose iterator inherits `bounds`. The rest of the slice is W4.11a to W4.11l. | The corpus (2,336 fixtures) runs as before, and 9,007 upstream files check as before. | W4.10, R3388, R3389 |
| W4.11a | R3499 (landed 2026-12-23) | One module from the emitter to the elaborator. Landed as `compiler::ProgramModule`, the emitted module with its context, which `Compiler::compile_importing` checks and drop-elaborates (`pre_elaboration::check_lit_pipeline`, upstream's `buildCheckLITPipeline`, over `check_lifetimes::check_and_elaborate`, one function at a time as upstream's `processFunction`), and the first elaboration takes and runs `lower-lit`, the pre-elaboration pipeline, and the elaborator on in place (`elaborate_module`, which now takes a linked package). A second consumer emits the program again. The MIR accessors are exports for inspection. The MIR verifier read an export of the module in debug builds alone, until R3525. | `run` neither exports nor imports the program's own bodies. All 3,721 executable, ownership, origin, and type-error fixtures print as before, and the package is byte-identical but for its build id. `own` costs 6 ms more and the library's build 0.7 s of 8 s. | W4.11 |
| W4.11b | R3500 (landed 2026-12-24) | Package bodies held and finished as ops. Landed as `dialect::package::PackageBodies`: one Pliron context per imported package, behind a lock, holding each unit's generators as the emitter built them, each body's stages, and its finished generator. A program clones what it reaches into its own context (`clone_into`), and a finish clones the callees it splices within the package's. A pass that walks with a shared context has its package answers prepared first (`PackageCallees::prepare`), since each may finish another body. The container moved to `mojito-checked` (`package/file.rs`), and the build compares a unit with the library by `operation_eq`. MIR is an export for a consumer that inspects a package body, and was one for its verifier in debug builds until R3525. The program and its package still have a context each (R3522). | No package body is a `MirFunction`. All 2,451 finished library bodies export as before, and the package file differs by its build ID alone. Release `run` of `hello_world` goes from 297 to 235 ms, and of a `Dict` program from 1,320 to 1,115 ms; peak memory of finishing the whole library is unchanged at about 0.7 GB. | W4.11a |
| W4.11c | R3501 (landed 2026-12-24) | A constant's construction written as ops. Landed as the decision and the writing held apart: the specializer answers in data what an initializer's witness, a storage's destroy or copy by its parts, or a reflected name list constructs, and the dialects write it in place through the rewriter, `inline-parametric` and the elaborator by one `transforms::initializers::construct`. A name list's display is written in template form, as the emitter writes a display, and the walk processes each op of it like any other, as upstream's `processOp` does, so the elaborator's separate step for constructions is gone. The by-parts rules moved below MIR (`mojito_ir::storage_parts`), and five modules of `mojito-mir` are deleted. The import of instructions went whole, so `mojito-dialect` no longer depends on `mojito-mir`. | `import_ops` is gone. | W4.11 |
| W4.11d | R3502 (landed 2026-12-24) | The MIR verifier's rules over parametric bodies, first part: calls and returns. The list has about 45 rules no op's verifier held, and each goes where upstream holds it: an op's `verify`, `verify-parameters`, or the lifetime scan. Landed as `kgen/call/verify.rs`: a call's operands, result, error slot, and compile-time arguments against the signature it names (upstream's `verifyCallOp`), and what only a declaration says, such as an argument passed by address, as a symbol use (`FuncSymbolAttr::verifySymbolUses`); and `hlcf.return` against its function's result. The rules' cases are dialect text under `tests/dialect_verifier/`, after upstream's `kgen-errors.mlir`. The sites were the emitter's: a value-returning body ended in a bare return where control never arrives, now `hlcf.unreachable`, and a bare `return` inside a `try` returned no value from a function with a named result. Types are still compared loosely (R3085). | The call and return rules' tests run on dialect text. | W4.11 |
| W4.11d2 | R3523 (landed 2026-12-24) | Places, references, bindings, and loans. Landed as `mojito/slot/verify.rs`: what an op's reference and its result say in the op's `Verify` (`lit.ref_load`, `lit.load_consume`, `lit.ref_store`, `lit.var_decl`, a constant or parameter step of `lit.ref_struct_ger`, `mojito.ref_project`), and what the function's slots and the declared fields say in the walk over symbol uses (`verify_place_uses`), as upstream's `RefStructGEROp::verifySymbolUses`; and `mojito.loans_establish`'s and `mojito.interiors_invalidate`'s own rules in `mojito/loan.rs`. The entry had about 47 rules, of which these are 30. Two are stricter than MIR's: a load's result, and a field of a struct with arguments, are typed. No program broke one. Types are still compared loosely (R3528). `run` in release takes what it did. | Each rule has its case under `tests/dialect_verifier/`. | W4.11d |
| W4.11d2b | R3527 (landed 2026-12-24) | Values, captures, and recorded members: the other 18. Landed in each op's `Verify` where its own types and attributes decide (`mojito.storage_get`, `mojito.literal_materialize`, `mojito.pointer_convert`, `mojito.pointer_take`, `mojito.pointer_destroy`, `mojito.operator_call`, `pop.external_call`, and `mojito.closure_make`, whose callee's signature it carries), and in the walk over symbol uses where a declaration does (`mojito/lifecycle/verify.rs`'s `verify_member_use`): the `__copyinit__`, `__moveinit__`, or `__deinit__` a site names is the one its type records. The entry missed one site, a call's result adapter, which copies too. The external table is Mojito's own rule, not upstream's. No program broke a rule; one frozen artifact and six unit tests did, and are repaired. `run` in release takes what it did. | The same. | W4.11d2 |
| W4.11d3 | R3524 (landed 2026-12-24) | Upstream's `verify-parameters`: scope, kinds, and struct arguments. Landed as `transforms/verify_parameters.rs`, run in debug builds where upstream's pipeline runs it and in every build on an artifact read, and it checks declarations as well as bodies. The plan missed four things. A `comptime for`'s binder was exempt with every other `$` owner, and is now in scope in its loop alone, but for a slot, which Mojito declares at the function's head (R3529). `eliminate-dead-symbols` erased a struct only a kept trait names (R3533). A member's value parameter of a struct type was recorded as a type. MIR's own census of unused arguments and parameters had `verify_scope` as its last reader and is deleted with it, about 3,000 lines. An inflated function's declaration (R3531) is not checked, and an origin's parameter is since R3068 (2026-12-30). No fixture of the corpus broke a rule. | The same, under `tests/dialect_passes/verify-parameters/`. | W4.11d |
| W4.11d4 | R3525 (landed 2026-12-24) | An owned register ends once, held by the lifetime scan. Landed in `check_lifetimes/moves.rs`: `LifetimeState` holds the owned values some path has ended, and each op's operands are read and taken in their order, as upstream's `scanBlock` calls `checkUse` and `checkConsume`. So a value one op takes and then reads is refused, which MIR's verifier accepted. A whole-slot `mojito.destroy` in checked text reads and ends its slot by the same scan. A destroy of a memory-only register, and a `deinit` receiver passed by value, are refused in the walk over symbol uses (`verify_member_use`). MIR's verifier now reads an artifact and what the elaborator builds, and nothing else. What it alone held, that a generator's `functionType` agrees with its `funcTypeGenerator`, is a probe of R3504. | `debug_verified` is deleted, and `tests/verify_test.rs` keeps one test. The corpus (2,254 fixtures) runs as before. | W4.11d2b, W4.11d3 |
| W4.11e | R3503 (landed 2026-12-24) | The same for concrete functions. Landed as two passes of upstream's: `transforms/kgen_verifier.rs` (`KGENVerifier`), which the elaborator runs over each instance in every build, and `transforms/ensure_no_parameters.rs` (`EnsureNoParameters`), after the first `mem-2-reg` of a debug build. An external call's closed types moved to its op's `Verify`, a copy of an instance that names no constructor to the walk over symbol uses, and an atomic read-modify-write's and compare-exchange's ordering, which only LLVM refuses at the pin, to `check-llvm-translation`; an ordering an instance closes to another kind of attribute is refused by its op's `Verify`, while a fast-math flag closed so is taken, as at the pin. The plan had these last two held already. A struct instance's recorded members are resolved by a check of the elaborator's own, since a case cut down by hand records members it left out. `pop.simd_extractelement` folds as upstream's does, so a program whose three-lane vectors all fold away still runs. MIR's rule over which members a table may name had no upstream counterpart and is gone, which ends R3204. MIR's verifier now reads an artifact and nothing else. `mir/lower_memory.rs` stays for the VM's and `variadics.rs`'s two helpers (R3508), and `mir/verify/{concrete, lowered}.rs` for `opt` and tests (R3504, R3513 to R3516). | No `kgen.func` is exported for a check. | W4.11d4 |
| W4.11f | R3504 (landed 2026-12-24) | The artifact written and read with no `MirProgram`. Landed as a linker over ops, `link::link_package`: the package bodies an elaboration reached are cloned into the module the elaborator reads, and the package's declarations materialized in it. So an artifact keeps the locations and the attributes the export dropped, such as a region terminator's location. The reader verifies the module and takes its declarations and entry roots from its ops. `opt` had read a closed artifact as `kgen.func`s through MIR; `--pass elaborate-generators` runs the elaborator instead, as `kgen-opt -n` does. `import-mojo` prints `Compiler::import_source`'s module, which links `std`, so `opt` loads the package a module links, and `--link` makes one self-contained for a pass case. `GeneratorOp`'s verifier compares the entry block and the `functionType` with the `funcTypeGenerator`, and holds what the export alone refused: a missing `mojito_body`, and an undeclared body that takes an argument or raises. | `emit-mir`, `import-mojo`, `exec`, and `opt` build none. | W4.11a, W4.11b, W4.11e |
| W4.11g | R3505 (landed 2026-12-23) | The emitter's dead reads and its comments naming the lowering. Landed as one address for a place whichever consumer takes it: a whole reference parameter's `ref.make` stands where the operand lies with no read before it (`Emitter::{addressed_read, retained_operand}`, `read_source`, `view_conversion`, `retained_index`), and a stored handle is its `ref.make` alone (`stored_handle_operand`). Contrary to the plan: a count of the unused loads over the emitted bodies found more kinds, removed here too: the read a collector passes the reference of (`Address::Reference`, `collectors.rs`), and the load or reference of a materialized temporary whose consumer wants only its slot, and the second evaluation of one whose slot already holds it (`Emitter::stored_temporary`). A discarded field of a temporary or a reference result is its place alone, and a discarded `pop.array` op's stored operand is not read (`Emitter::eval`, `discard_array_op`). `tests/emit_test.rs` holds every body it emits, the library's among them, to the rule (`reads_for_nothing`). The only unused `mojito.ref_make`s left are a `Postlude`'s, which keep a pack's elements live through the call. | Both are gone. | W4.11 |
| W4.11h | R3506 (landed 2026-12-23) | The declaration pass and the closure analysis move to `mojito-emit`. Landed as its private `declare`, `closure_analysis` (the old `mojito_ir::closures`), `comptime_thunks`, `storage_binders`, and `binders`, whose readers are all there, with `declare_program` and `Declared` its public ones. The emitter gives the dialects' replacer its policy for a storage's binders, as upstream's `liftClosure` is a client of `AttrTypeReplacer`. `replace_abstract_self` stays below, in `mojito_ir::call_defaults`, which reads it. | `mojito-ir` declares nothing. | W4.11a |
| W4.11i | R3507 (landed 2026-12-24) | The lowering tests assert on ops, first part: upstream's `Mojo/test/mojo-parser` copied as `tests/emission/`, whose cases are Mojo programs with `# RUN:` and `# CHECK` lines (`tests/emission_test.rs`, `tests/filecheck/mod.rs`), over `Compiler::import_source` and `CompiledProgram::module_at`. The first 63 tests of `tests/mir_test.rs` are ported: 60 to cases there, two of which keep a half in `tests/checker_test.rs` or `tests/emit_test.rs`, and one each to `tests/emit_test.rs`, `tests/checker_test.rs`, and `tests/verify_test.rs`. | The ported tests are gone from `tests/mir_test.rs`. | W4.11a |
| W4.11i2 | R3511 (landed 2026-12-24) | The tests of declarations, calls, and loans. The next 54 are ported: 51 to cases of `tests/emission/`, one of which keeps a half in `tests/emit_test.rs`, the argument count two of them edited MIR for to a case of `tests/dialect_verifier/kgen/`, two more to `tests/emit_test.rs`, and one to `tests/checker_test.rs`. | None is left in `tests/mir_test.rs`. | W4.11i |
| W4.11i3 | R3512 (landed 2026-12-24) | The tests of iteration, operands, closures, and callables. The last 76 are ported: 75 to cases of `tests/emission/`, one of which keeps its output in `tests/vm_test.rs` and one the callee it edited MIR for in a case of `tests/dialect_verifier/kgen/`. The other, a generic function passed as a value, was a test of `tests/compiler_test.rs` already. | `tests/mir_test.rs` is deleted. | W4.11i2 |
| W4.11i4 | R3513 (landed 2026-12-24) | The other front-end tests, of nine files. Those that ask for names, instance counts, or callees read the module (`tests/module_ops/mod.rs`, over `CompiledProgram::{module_at, elaborate_generators}`), those that ask for an op's shape are cases of `tests/emission/`, and the lowered memory ops run from a frozen artifact. The library's bodies are verified in a module that links `std`, with `verify-parameters`. `mir::lower_program` and `emission::emitted_program` had no other caller and are deleted. | None names `mojito::mir`. | W4.11d4 |
| W4.11i5 | R3514 (landed 2026-12-24) | The native backend's integration tests. They and the heavy sweeps compile through `pliron_support::compile_program`, the CLI's path. An export is now a root of the elaboration (`kgen::module::elaboration_roots`), as upstream's exported generators are, which gives the elaborator the scalar entry a test asks for by name. The elaborator's placement of a MIR import (`GeneratorModule::placed`) had no other caller and is deleted. | `compile_mir` is deleted. | W4.11b, W4.11e |
| W4.11i6 | R3515 (landed 2026-12-24) | The elaborator's unit tests. They elaborate the module, as a compile does, from the root each names, and assert on the `kgen.func` ops. They stay unit tests: what they read is the elaborator's output before its final passes, which no stage of `tests/emission/` prints. The two that edited MIR read a generator module in dialect text beside them (`native/mono/tests/*.mlir`). The concrete-MIR findings one asserted on are `ensure-no-parameters`', which the harness now runs over every elaboration. `CompiledProgram::drop_elaborated_mir`, `PackageBodies::{all, failures}`, and `PackageDeclarations::failures` had no other caller and are deleted. | `native/mono/tests.rs` names no MIR. | W4.11b, W4.11e |
| W4.11i7 | R3516 (landed 2026-12-24) | The LLVM lowering's unit tests. Each lowers a module of `kgen.func` ops in dialect text beside it (`kgen_to_llvm/tests/*.mlir`), verified as the elaborator's output is. Ten of the modules MIR built did not verify as ops, among them a raising call with no region on its flag and an external call with no result, and are now ones the elaborator could make. `mir::verify::llvm_translation_findings`, which one test compared `check-llvm-translation` with, had no other caller and is deleted. | `kgen_to_llvm/tests.rs` names no MIR. | W4.11e |
| W4.11i8 | R3517 (landed 2026-12-24) | The `kgen` op tests, as upstream writes its own: in IR text. Of the 115, those of a refusal or a round trip are cases of `tests/dialect_verifier/`, six that ask an op's Rust interface read a clean case (`print::tests::verifier_case`), and two ask how a constant picks its form. Seven rules that had no malformed-op test have one. Eight refused what the import alone did: one rule was on no op, that a call's error slot holds its callee's error, and is now in `kgen/call/verify.rs`, which no fixture broke. Whether a call raises at all is R3537. The helpers that build MIR stay for the other dialects' tests until W4.11i11. | They build no `MirProgram`. | W4.11d2b |
| W4.11i9 | R3518 (landed 2026-12-24) | The `pop` op tests, with those of the `index`, `kgen`, `lit`, and `mojito` ops beside them. Of the 162, those of a refusal or a round trip are cases of `tests/dialect_verifier/`, each cut to the values its op reads, and 14 that ask an op's Rust interface stay, the effects of each op of a clean case checked by `effects::tests::case_declares`. Nine halves of a rule that had no malformed-op test have one. A refusal of the import alone was of a MIR spelling no op has, or was held by an op's own rule, so none moved. | The same. | W4.11i8 |
| W4.11i10 | R3519 (landed 2026-12-24) | The `lit` and `mojito` op tests, with those of `kgen.conformance` and `kgen.witness` beside them. Of the 69, those of a refusal or a round trip are cases of `tests/dialect_verifier/`, and nine that ask how a declaration crosses, how a call splits its operands, or what an op may do stay and read a clean case. Sixteen parts of a rule that had no malformed-op test have one. One refusal of the import and the export was on no op: that an error slot named by its number is one the body keeps. `lower-lit` panicked on such a module, which `verify_place_uses` now refuses, and no fixture broke it. The helpers that build a body keeping its slots as MIR are in `lit/var/tests.rs`, for the pass tests of W4.11i11. | The same. | W4.11i8 |
| W4.11i11 | R3520 (landed 2026-12-24) | The tests of `hlcf`, the fold, and the passes. Of the 106, a pass's verdict or output is a case of `tests/dialect_passes/`, an op's refusal or round trip one of `tests/dialect_verifier/`, and 15 that ask a Rust interface (what drop elaboration reads of a body, the control-flow tree, the order of a body's values, the site a location reports) stay and read a case. The `check-lifetimes` pass reports at the use it refuses, where it reported at the module, so a refused case shows which one. Twenty of the 91 inputs the pass tests built did not verify as ops, such as a field step into a struct nothing declares, and are now ones that do. | No test of `mojito-dialect` builds MIR but the round trips'. | W4.11i8 to W4.11i10 |
| W4.11j | R3508 (landed 2026-12-24) | The MIR text and the dialect round trips deleted. With them go what only they read: the import of a whole program and the export of a body, MIR's `lower-memory`, `LoweredMir`, `ConcreteMir`, and the concrete mode of its verifier, the MIR accessors of `CompiledProgram`, the census over MIR, and the shadow's benchmark. `emit-dialect` prints the module the elaborator reads. The round-trip tests of an op have a clean case under `tests/dialect_verifier/` already (W4.11i8 to W4.11i11), so two were ported, on where the lowering places an op and what a module's declarations export. The import of a fragment stays for the elaborator's constants (W4.11c). | Nothing prints MIR. | W4.11f, W4.11i to W4.11i11 |
| W4.11k | R3509 (landed 2026-12-24) | Re-exports named at their own crates, and a function value named with no `MirInstr`. Landed with `Specializer::name_value` split in two: `name_constant` takes the `Const` a `kgen.param_constant`, a `pop.global_constant`, or a parameter attribute holds, as upstream's `concretizeSymbolsWithin` takes an attribute, and `name_callee` a closure's `FuncSymbolRef`. `struct_field_index`, `CallOperands`, and `matched_parameter_arguments` moved to `mojito-ir`, and the VM keeps its own `RegionFrame`. The capability matrix has one row per op of `DIALECT_OPS`, where seven MIR instructions had none (R3295). | Only the facade depends on `mojito-mir`. | W4.11c, W4.11e, W4.11f |
| W4.11l | R3510 (landed 2026-12-24) | Delete `mojito-mir` and the facade's `mojito::mir`. Landed with the values an op holds renamed in `mojito-ir` (`Place`, `PlaceLoan`, `CallParamArg`, `GetWitness`, `OpLoc`, and the rest that kept a `Mir` prefix), and with the table of core ops gone: each op declares its own effects (`effects::MemoryEffectsInterface`), as upstream's implement `MemoryEffectOpInterface`, where `CORE_OPS` listed them by MIR's mnemonics, and `DIALECT_OPS` no longer carries a MIR form. Contrary to this plan, `lowering_detail::place_for_lowering` stays: it gives each op the one location the emitter does not yet write, which is R3160's. | **The crate is gone.** | W4.11a to W4.11k |
| W4.12 | R3287 (landed 2026-12-24) | Plan what is left above `lit`: types and parameters stored twice, and a checked program upstream has no counterpart for. Landed as stages W6 to W10 below, with what was measured for them. | Its stages are filed. | W4.11l |

#### W5: packages hold a `lit.package`

Upstream's `.mojoc` holds `lit.package` as MLIR bytecode. Nothing before W5
reads or writes a package in the dialects. W1 to W3 import each body from
today's package as the elaboration reaches it, and W4 lowers it from the
package's checked syntax.

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W5.1 | R3288 | Write and read a `lit.package` beside today's format. | The standard library round-trips. | W4.11l; waits on a Pliron release with a bytecode |
| W5.2 | R3289 | Load one body on first use. Its finished pipeline stages are ops since R3500. | `hello` reads only the bodies it reaches. | W5.1 |
| W5.3 | R3290 | Delete the old package format. | One format remains. | W5.2 |
| W5.4 | R3522 | Finish a package's bodies in the program's context, in place of one of their own. | A compile has one context. | W4.11i5, W4.11i6 |

#### W6: types, parameters, and declarations below the check are the dialects'

| Slice | Entry | Issue | Stop condition | Depends |
|---|---|---|---|---|
| W6.1 | R3538 (landed 2026-12-26) | A pass reads a Pliron type by building a whole `Ty` from it. Landed as `types::{dyn_cast, isa}`, upstream's `dyn_cast<T>` and `isa<T>`, which borrow the type and replace `read`, which copied it, and every downcast of a borrowed type in `mojito-dialect` and `mojito-native`. `passed_by_address` and `passes_address_at` answer from the operand's handle. Contrary to the entry: `callees.rs` exported a type at one place, through `TrivialTypes::export`, and its two other exports read declarations (R3541); a parameter or an origin needs no view, since its key's `get` borrows it already; and `types.rs` keeps `export_pair`, which asks for four verifiers rules that still take a `Ty` (R3553). | The bundled library's package is unchanged but for its build hash. The counts are below. | none |
| W6.2 | R3539 (landed 2026-12-26) | A crate between the check and the dialects holds rules upstream keeps in its dialect libraries and its parser. Landed as a move with no rule changed. `mojito-emit` took `origin_loans`, `call_shape`, `call_defaults`, and `collectors`, the last as `collector_rules`, since the emitter has a `collectors` that builds the ops. `mojito-dialect` took the rest under their own names, but for `fold`, now `fold::rules`, and `effects` and `location`, which joined the modules of those names. `VarId` and `SHADOW_SLOT_TAG` are in `mojito_common::slot`, so the dialects no longer reach `mojito-hir`. Contrary to the entry: `list_displays.rs` reads five functions of `collectors`, not four, and they are `mojito_dialect::variadic_list`. `replace_abstract_self` is in `instantiation`. | `mojito-ir` holds the four functions that need the native layout, and nothing else. | none |
| W6.3 | R3540 (landed 2026-12-26) | A pass reads a struct from a Rust table rebuilt from the module's own `lit.struct_decl`. Landed as `kgen::module::KgenModule`, upstream's `KGENModule`, whose `lookup_struct` finds a struct's op in the program's module or in that of the package it links: `load_package` imports the package's structs as ops into a module of their own. A lifecycle member and a struct's parameters are read from the op (`StructDeclOp::{member, param_decls}`), and the passes that need a whole declaration export that one op. Contrary to the entry: the table's main source was `export_declarations`, not `export_type_declarations`; 51 files named it, not 34; and no pass looks an alias up by name. The rules that classify a type stay on the table, in methods of `Declarations` no entry named, which is W6.8a. | No file under `transforms/` looks a struct or a field up in `Declarations` itself. What was measured is below. | W6.1, W6.2 |
| W6.4 | R3541 (landed 2026-12-26) | A pass reads a trait, a conformance, or a function from a Rust table rebuilt from the module. Landed as more lookups of `KgenModule`: `lookup_trait` and `lookup_function` find the op, `callee` reads a function's declaration once, and `witness` and `witness_signature` read a conformance table and a trait's requirement. `load_package` imports a package's traits and functions as ops beside its structs. Contrary to the entry: a program's function is a `kgen.generator` or a `kgen.extern_generator`, and a `lit.fn` is a trait's requirement alone; and the `symbol_table` module looks nothing up. | No file under `transforms/` looks one up in `Declarations` itself. What was measured is below. | W6.3 |
| W6.5 | R3542 (landed 2026-12-26) | A parameter attribute is folded by exporting it to a `ParamExpr`, folding that, and importing the result. Landed for the integer operators, as `kgen::param::operator::{get, rebuild}`, upstream's `ParamOperatorAttr::get`, over `kgen::param::{polynomial, scalar}`; the rest are W6.5a to W6.5c. The operand order is now structural, in both copies (`param_expr::order` and `kgen::param::order`), where it compared printed text. Contrary to the entry: upstream folds in each attribute's own `get`, and its `ParameterEvaluator` only substitutes; no pass folded by exporting one attribute, but the canonical check of `export_key` rebuilt every operator, and it is the first reader; and the folds that replace a binder wait for W6.8. | Each integer operator folds alike in both forms over the corpus. What was measured is below. | W6.1 |
| W6.5a | R3706 (landed 2026-12-26) | A `Bool`, comparison, or `SIMD` operator folds only as a `ParamExpr`. Landed as `kgen::param::{boolean, comparison, literal, struct_value}`, over `kgen::param::domain`, which asks of a type handle what `IntDomain::of`, `BoolDomain::of`, and `MetaTy` ask of a `Ty`. `struct_value::{field, struct_value}` are the constructors of `Field` and `StructValue`. Contrary to the entry: `and` is on a `ui8` storage in all but 18 of its 49,414 calls, `eq` is mostly over two `DType`s and `cond` over arms of any type, and an operator with no algebra also takes a `!kgen.dtype`, an `i1`, and a literal. `operator::get` answers `None` only for the operators of W6.5b, which one arm names. | Each of them folds alike in both forms. What was measured is below. | W6.5 |
| W6.5b | R3707 (landed 2026-12-26) | A string, literal, target, dtype, or memory operator folds only as a `ParamExpr`. Landed as `kgen::param::{dtype, string, target, memory, list}`, with `simd_splat`, `cast`, and the attributes over one literal in `literal` and `rebind` in `operator`. `operator::{get, rebuild}` return no `Option`. `variadic_to_array` is typed by its list's length, so `list::length`, a constructor of W6.5c, landed here. | `mojito-dialect` no longer calls `ParamContext::rebuild`. What was measured is below. | W6.5a |
| W6.5c | R3708 (landed 2026-12-26) | A parameter node that is no operator is built canonical only as a `ParamExpr`. Landed as `kgen::param::{list, proposition, type_value}`, with `current_target` and `layout_query` in `target` and `construction` in `struct_value`. Contrary to the entry: a read of a tabulation's element binds its index through types, and most fixtures have one, so `list_get` and `elements` export that element through one private function until W6.8; and `list_tabulate`, `list_pointer_map`, `list_pointer_remove`, `type_expr`, `bind_shape_origins`, and `bind_value_origins`, which no entry named, move in W6.8 too. | Each builds alike in both forms. What was measured is below. | W6.5b |
| W6.6 | R3543 (landed 2026-12-26) | A constant an op holds is read back as a `CtValue`. Landed as `FoldResult::Constant` and `FoldAdaptor`'s constants over a `ParamAttr`, and `fold::rules`, `scalar_truth`, `type_facts::{integer_constant, llvm_index_finding}`, and the passes over its `PayloadValue`. A rule computes with the parameter folds of `kgen::param::scalar`. `Constant::{closed, folded, function, index}` answer what a pass asked of a `Const`. Contrary to the entry: `read_only_memory` reads only a type, so its caller moved and it did not; and `Const` stays for the emitter, the elaborator, and the VM. | No pass exports a constant to fold an op. What was measured is below. | W6.2, W6.5b |
| W6.7 | R3544 (landed 2026-12-26) | A place is read out of its op as a Rust `Place`, its types and origins exported. Landed as `Place` over type handles, `Proj::{Variant, FieldAt}` over the index attribute their ops hold, and `InteriorOrigin` over `lit::origin::PayloadSeg`. `RefType::untracked`, `TypedOrigin::mutability`, and `PointerStruct::lent_mutability` answer what a place asked of a `Ty`, and `memory_rules::index_constant` reads a `Constant`. Contrary to the entry: `interior_lattice` and `pack_deaths` moved with it, since each holds only what a place does; and the emitter also exports, to read the type of a place it built, until W6.14. | The `place` module names no `Ty` and no `mojito_types::origin` type. What was measured is below. | W6.2 |
| W6.8 | R3545 (landed 2026-12-26) | A parameter is replaced in a type by exporting the type. Landed as `kgen::parameter_replacer`, upstream's `ParameterReplacer`, `kgen::parameter_evaluator`, its `ParameterEvaluator` and `IndexDepthAdjuster`, and `kgen::param::generator::bind_params`, its `BindParamsAttr::get`, with the folds of a list that map its elements. Contrary to the entry: it held three slices, and what the passes do and the queries are W6.8b and W6.8c; and `bind_shape_origins` and `bind_value_origins` have no handle form, since the evaluator binds an origin as it binds any parameter. | Each replacement agrees in both forms over the corpus, and `kgen/param/list.rs` exports nothing. What was measured is below. | W6.5c, W6.6, W6.7 |
| W6.8a | R3704 (landed 2026-12-26) | A rule that classifies a struct type reads the struct from `Declarations`. Landed as `lit::type_decl_info::TypeDeclInfo`, upstream's: a `KgenModule` asked of a type handle, its answers kept, over `kgen::declared_params::DeclaredParams::application`, which binds a struct's parameters to an application's arguments. Contrary to the entry: `ParameterEvaluator` alone does not bind a pack or an open argument, so `application` does; and the folds, `kgen/aggregate.rs`, `mojito/aggregate.rs`, `pop/array.rs`, `pop/memory.rs`, and `read_only_memory.rs` moved with the passes, since each holds its operand's handle. | No file under `transforms/` asks `Declarations` about a type. What was measured is below. | W6.4, W6.8 |
| W6.8b | R3717 (landed 2026-12-26) | An inlined call's parameters are replaced by exporting each type. Landed as the trait `Replacement` over handles, `Instantiation` over a `ParameterEvaluator`, `kgen::declared_params::DeclaredParams`, which pairs a generator's parameters with an application's arguments, `StructDeclOp::associated_type`, and `StorageBinders::replacement`. Contrary to the entry: `SelectedShapes` has no handle form, since the evaluator folds a type's shape as it replaces one; and `bind_origin_params` is no later step, since an origin is bound with the other parameters at once, which changes what the splice of some calls prints. | `attr_type_replacer.rs` exports nothing and no `instantiate*` function of `instantiation` takes a `Ty`; those of `callable_contract` are W6.11's. What was measured is below. | W6.8 |
| W6.8c | R3718 (landed 2026-12-26) | A query in a parameter is answered over a `ParamExpr`. Landed as `kgen::parameter_evaluation_context`: the trait `ParameterEvaluationContext`, upstream's, which the `ParameterEvaluator` asks once a parameter's or a type's parts are replaced, with `KgenModule` as the symbol table's context, `CallEvaluation`, and `QueryEvaluationContext`. `ParameterEvaluator::evaluated_param` and `parameter_evaluator::folded` are the forms of `evaluate` and `fold`. `ClosedProjections` is the module's answer for a type. Both copies replace only the taken arm of a `cond`. Contrary to the entry: a chain of propositions needs no rule of its own, since Mojito builds `and` and `or` as a `cond`; and the check's `answer_queries` had to change to agree. | Each query agrees with the check's over the corpus. What was measured is below. | W6.8 |
| W6.9 | R3546 (landed 2026-12-26) | The rules that classify a type take a `Ty`, so each pass exports to ask one. Landed over type handles: `type_facts` with `accessible_as` and `atomic_holds`, upstream's `LITUtils`; the new `kgen::utils` (`is_parametric`, `has_free_parameters`, `mentions`), its `KGENUtils`; and `lifecycle_rules`, `storage_parts`, `aggregate_parts`, and `effects::lane_type`. A struct is asked of `TypeDeclInfo` or `KgenModule`, and `lifecycle_rules::StructTable` lets the elaborator answer for the instances it declares. Beyond the entry: the splice, the rebinds, and the verifiers that ask these rules moved with them. | No function of the five takes or returns a `Ty`. What was measured is below. | W6.6, W6.7, W6.8a |
| W6.10 | R3547 (landed 2026-12-26) | The rules over a struct's fields and deaths take a `Ty`. Landed over type handles: `struct_reads`, `destructor_rules`, `pack_spreads`, `consumes`, and `construction`, with `TrivialTypes::struct_member`. Contrary to the entry: `struct_reads` takes the `KgenModule` a `TypeDeclInfo` holds, since it asks only for a declaration, and `destructor_rules` asked `Declarations` too. | No function of the five takes or returns a `Ty`, and `destructor_calls.rs` exports no element. What was measured is below. | W6.9 |
| W6.11 | R3548 (landed 2026-12-26) | The rules that bind a call's operands take a `Ty`. Landed over type handles: `call_bindings`, `call_contract`, `callable_contract`, and `memory_rules`, over `call_contract::CalleeSignature`, a callee's inputs read out of its `!kgen.generator` or `!kgen.func`, which `kgen::module::Callee` holds as `operands`. `TypeDeclInfo::owned_in_memory` is the one asker that exports. Contrary to the entry: a declaration, a requirement, and a function value were three contracts and are one signature, so `Callee`, `ParameterContract`, `Contract`, and the `requirement_*` copies are gone; `index_parameter` and `call_instantiation`, which read what the check recorded, moved to the emitter; and the VM's and the LLVM lowering's bindings moved with them. | No other function of the four takes or returns a `Ty`. What was measured is below. | W6.4, W6.8, W6.9 |
| W6.12 | R3549 (landed 2026-12-26) | The rules for instantiating and inlining a call take a `Ty`. Landed over type handles: `instantiation`, `splice`, `inline_cost`, and `symbol_table`. `Instantiation::new` pairs the callee's `!kgen.generator` with the call's arguments through `DeclaredParams`, and `call_contract::CalleeResults` reads what an instance gives back out of the same signature, where the splice was given an exported `FunctionDeclaration`. Contrary to the entry: `binder_scopes` names no `Ty`, and its `ParamDecl`s serve the specializer (R3557 to R3559); and `peel_refs` and `replace_abstract_self` are asked only above the dialects and by a verifier (R3552), so they moved to `mojito_types::types`. | No function of them takes or returns a `Ty`. What was measured is below. | W6.11 |
| W6.13 | R3550 (landed 2026-12-26) | The rules for the parameters a callee reads take a `Ty`. Landed over type handles: `parameter_rules` and `parameter_reads`, whose census is a `ParameterReplacer` that replaces nothing, as upstream's is an `AttrTypeWalker`, where it searched each value in its serialized form. It reads an op's attributes as they hold them (`attr_type_walker::HeldPart`) and a callee's signature out of its `!kgen.generator`, through `DeclaredParams`. Beyond the entry: `unused_parameters`, `unused_arguments`, `callee_reads`, and `remove_unused_params`'s rewrites moved with them. | No function of the two takes or returns a `Ty`. What was measured is below. | W6.10, W6.12 |
| W6.14 | R3551 (landed 2026-12-26) | The emitter's own rules for a call's defaults, collectors, and loans take a `Ty`. Landed over type handles: `call_shape`, `call_defaults`, `collector_rules`, and `origin_loans`, with `variadic_list`. `CallShape` is read out of the callee's `!kgen.generator` or `!kgen.func`, `DefaultBindings` closes a type through a `ParameterEvaluator`, and a loan's place comes from an `OriginKey`. Beyond the entry: the emitter's slots and values hold handles as its places do, so its export is gone, and `TypeDeclInfo` answers what it asked `Declarations` about a type. | No function of the four modules takes or returns a `Ty` or an `Origin`. What was measured is below. | W6.10, W6.12 |
| W6.15 | R3552 (landed 2026-12-26) | The verifiers of the `kgen` ops check types rebuilt as `Ty`. Landed over type handles: `kgen/call/verify.rs`, and the verifiers in `kgen/aggregate.rs`, `kgen/comptime.rs`, and `kgen/call.rs`. A callee is read out of its `!kgen.generator` through `CalleeSignature` and `CalleeResults`, and a symbol use asks one `TypeDeclInfo`, where it built the module's whole declarations. Contrary to the entry: `kgen/func.rs` and `kgen/pog.rs` hold no verifier that exports, only exports. | No verifier under `kgen/` exports, and the cases of `tests/dialect_verifier/kgen/` are unchanged. What was measured is below. | W6.12 |
| W6.16 | R3553 (landed 2026-12-26) | The verifiers of the `lit`, `mojito`, and `pop` ops check types rebuilt as `Ty`. Landed over type handles: `mojito/slot/verify.rs` and `mojito/lifecycle/verify.rs`, which ask the one `TypeDeclInfo` a module's symbol uses build, and the verifiers in `mojito/lifecycle.rs`, `mojito/constant.rs`, `pop/call.rs`, `pop/scalar.rs`, `pop/array.rs`, and `hlcf/interfaces.rs`. `deinit_receiver` reads a callee out of its `CalleeSignature`. Contrary to the entry: `hlcf/ops.rs` and `pop/memory.rs` no longer exported, `converts` (`kgen/parameter_evaluator.rs`) asked `export_pair` only whether one generator type converts to another, which is `kgen::param::generator::generator_converts`, and `lit.fn`'s verifier took a rule only the export held. | No verifier in the crate exports, but for the four askers named below. | W6.11 |
| W6.16a | R3703 (landed 2026-12-26) | A fold reads its operands' types as `Ty`. Landed as `fold::rules::Operand` over a type handle, with `kgen::param::domain::{held_vector, is_host_scalar, is_bool_or_i1}`, `type_facts::held_alike`, and `kgen::aggregate::is_pointer_struct`. Contrary to the entry: `FoldAdaptor::ty` is gone rather than retyped, since a fold reads `Value::get_type` as upstream's reads its op's `getType()`; and `fold::rules::calls_directly` compares a callee's own signature with the function value's type, where it read the callee's exported declaration. | No `fold` or `canonicalize` of an op exports a type. What was measured is below. | W6.9, W6.11 |
| W6.17 | R3554 (landed 2026-12-27) | `check-lifetimes` exports each value's type to follow it. Landed over type handles: `loan_lattice`, `register_loan_lattice`, `value_set`, and `destructor_rules::may_alias_owned_storage`, which ask a struct of `TypeDeclInfo`. A `value_set::Part` holds handles, so a destroyed part's place is built with no import. Beyond the entry: the loan check's own table of callees (`CalleeRefParams`) is gone, since `KgenModule::declaration` answers it, and with it the reference masks a package kept for it alone. `move_lattice` names no type, so its copy of the ownership rule over a `Ty` is gone too. | Nothing under `transforms/check_lifetimes/` exports, and the cases of `tests/dialect_passes/check-lifetimes/` are unchanged. What was measured is below. | W6.10, W6.11 |
| W6.18 | R3555 (landed 2026-12-27) | The other passes export the types they rewrite. Landed over type handles in every pass of `transforms/`, `attr_type_walker`, and `scalar_truth::truth_lowering`. `witness_folds` matches a requirement with its member over two `!kgen.generator`s, `symbol_table` searches a declaration and a constant by the handles they hold, and `verify-parameters` keeps its scope as each parameter's type handle. Beyond the entry: `ensure-no-parameters` reads a struct and a function out of their own ops, where it exported both declarations. `AttrPart`, the walker's second reading of an attribute, is gone. | Nothing under `transforms/` calls `export_type`, `export_const`, `export_constant`, or `TrivialTypes::export`, which is deleted. What was measured is below. | W6.13, W6.14, W6.16a |
| W6.19 | R3556 (landed 2026-12-27) | A symbol is mangled from a `Ty` and a `CtValue`. Landed as `mojito_dialect::mangling` over type handles, which the elaborator, the ops' verifiers, the emitter, and the LLVM lowering ask. The walk that spells a key stays one, `mojito_symbol::type_key`, over a trait (`KeyForm`) by which each form opens its own nodes. Beyond the entry: a key falls back to the display of what it names, so `mojito_dialect::display` prints a type, a parameter, and a value from their handles, and `spelled_type`, `spelled_param`, and `spelled_value` export nothing. | Every symbol of the corpus's modules mangles alike both ways, and the elaborator calls only the handle form. What was measured is below. | W6.8 |
| W6.20 | R3557 (landed 2026-12-27) | The elaborator matches and infers parameters over `Ty`. Landed over type handles and parameter attributes: an instance's solutions (`Bindings`) are those, a call's facts (`CallFacts`, `CallReceiver`) hold them, and `equiv`, `unify`, `infer`, and `indirect` bind and compare them. `ParamDecl::aligned_pairs` pairs a declared list with either form's arguments (`types::ApplicationArgument`). Its substitution still read a `Ty`, until W6.21. | The four files name no `TyKind`. What was measured is below. | W6.12, W6.19 |
| W6.21 | R3558 (landed 2026-12-27) | The elaborator substitutes an instance's parameters over `Ty`. Landed as calls of the one `ParameterEvaluator`: `mono/evaluator.rs` is the instance's `ParameterEvaluationContext`, upstream's `IREvaluatorContext`, which answers a reflection and a compile-time member from the `lit.struct_decl` op; `mono/closing.rs` closes a type by it and erases what the bindings leave open; and `mono/{availability, symbolic}.rs` ask over handles. `mono/bridge.rs` holds the adapters a declaration or a key still needs (R3559). | `substitute.rs` is deleted and the other two name no `TyKind`. What was measured is below. | W6.8c, W6.20 |
| W6.22 | R3559 (landed 2026-12-27) | An instance is keyed by its parameters as Rust values. Landed as a key of parameter attributes, which names the instance too, and the elaborator asks the source module's `TypeDeclInfo` how a value is passed, copied, dropped, and translated. Its other uses of a Rust value are three slices of their own, W6.22a to W6.22c. | `InstanceKey` holds `PayloadTyArg`s, `mono/{method_call,instances}.rs` name no `Ty`, and `call_contract::owned_register` has no copy. What was measured is below. | W6.13, W6.21 |
| W6.22a | R3727 (landed 2026-12-27) | A struct instance is discovered and torn down as a `Ty`. Landed as worklists of type handles, and as an instance made the way upstream's elaborator makes a `StructInstanceOp`: the struct's own `lit.struct_decl` cloned and closed (`StructDeclOp::instantiate`), where a Rust declaration was built and then imported. A fragment's module clones those ops, and the VM reads its structs from them. The one export left is the layout index's (R3561). What was measured is below. | Discovery and teardown name no `Ty`, and no destroyed field's type names a parameter of its struct. | W6.22 |
| W6.22b | R3728 (landed 2026-12-27) | The elaborator evaluates a compile-time value as a `CtValue`. Landed as one evaluation, `Specializer::evaluated`, upstream's `concretizeParameterExpr`: a constant, a condition, a message, a loop's header, an attribute, and an application's argument are each its answer. `Applications` and `evaluations` key a result by its argument attributes, `Backend::evaluate` takes and returns the dialects' values, and a parameter rebind is judged where the evaluation meets it. Beyond the entry: the elaborator no longer reads a call's compile-time arguments, which the instantiated ones decide, so `GetWitness`, `witness_arguments`, and the binding of explicit arguments are gone. What was measured is below. | `mono/` names `Const`, `CtValue`, and `ParamExpr` only in `bridge.rs`, but for the layout index (R3561). | W6.22a |
| W6.22c | R3729 (landed 2026-12-27) | The elaborator reads a declaration as the check's. Landed as one lookup, `KgenModule::callee`, for the program's functions and the package's: a function's parameters are walked off its `!kgen.generator` (`DeclaredParams`), an instance's signature is that type closed (`Specializer::instance_signature`), and a `where` clause is read from its constraints. The type a method's `self` spells is the first input of its declared type, so the header holds none, and `load_fragment` reads its declarations off the module. `mono/bridge.rs` is gone. What was measured is below. | `mono/` names no `Ty`, `ParamExpr`, or `CtValue`, but where it asks for a native layout (R3561 (W6.24)). | W6.22b |
| W6.23 | R3560 (landed 2026-12-27, with R3729) | The elaborator exports the types of the ops it clones. The slices before it had ported every site, and R3729 removed the last reader. | `mojito-native` calls no `export_*`, but for a native layout. | W6.22c |
| W6.24 | R3561 (landed 2026-12-27) | A type's native layout is computed from a `Ty`. Landed as the interface upstream's types implement: each dialect type answers for its own layout (`DataLayoutInterface`), and a constant's bytes are read off its attribute. What was measured is below. | `mojito-native-core` names no `Ty` and `mojito-ir` is gone from the workspace. | W6.3, W6.6, W6.11 |
| W6.25 | R3562 (landed 2026-12-27) | The VM loads each type and constant through a Rust copy. Landed with the loader over type handles and attributes, declarations included, and a compile-time result returned as an attribute. What was measured is below. | `mojito-vm` exports nothing but declarations. | W6.23, W6.24 |
| W6.26 | R3563 (landed 2026-12-27) | The LLVM lowering converts a type by way of `Ty`. Landed as a converter over type handles, which reads a struct's fields from its own `lit.struct_decl`, and a pass that erases those declarations once no pass converts a type. What was measured is below. | `mojito-pliron` names no `Ty`, and `layout::TyLayoutCx` is deleted. | W6.23, W6.24, W6.25 |
| W6.27 | R3564 (landed 2026-12-27) | The declarations are exported from the module for the readers left. Landed with every reader on `KgenModule` or the op itself, and the rules only an export held given to the verifiers of the ops that carry a signature. What was measured is below. | `export_declarations`, `export_type_declarations`, and `export_function_declaration` are deleted. | W6.15, W6.16, W6.17, W6.18, W6.25, W6.26 |
| W6.28 | R3565 (landed 2026-12-27) | The export from Pliron types to Rust types has no reader left. Landed with every `export_*` deleted, the passes that read a struct's or a trait's symbols reading its op, and a snippet's variables kept as the dialects' constants. What was measured is below. | No function of the workspace builds a `Ty` from a handle. | W6.27 |

#### W7: the check types with the dialects' types

| Slice | Entry | Issue | Stop condition | Depends |
|---|---|---|---|---|
| W7.1 | R3566 (landed 2026-12-27) | The checker sits below the dialects, where upstream's parser sits above them. Landed with the context made before the check and borrowed by the checker, and with `emit_mir` and the package build in it too. What was found is below. | The checker holds the context the emitter builds in. | W6.28, R609 (one context reaches every phase that builds a type), R610 (a type has no part its identity ignores) |
| W7.1b | R3735 (landed 2026-12-28) | A compiled program read twice is emitted again, into a second context. Landed with a second read an error, and each test that read one twice compiling again. What was found is below. | No compile emits its program into two contexts. | W7.1 |
| W7.2 | R3567 (landed 2026-12-27) | The checked facts sit below the dialects, so none can hold a dialect's type. Landed with the declarations and a package's records of its own in `mojito-dialect`, and a call's checked form still in `mojito-checked`. What was found is below. | `mojito-dialect` does not depend on `mojito-checked`, and `mojito-checked` depends on it. | W7.1 |
| W7.3 | R3568 (landed 2026-12-27) | The checker has no wrapper over a dialect type. Landed as `mojito_checked::ast_type::AstType`, with the queries on a type alone. What was found is below. | Each query answers as `Ty`'s does over the types of the corpus's checked programs, but for the cases below. | W7.2 |
| W7.3a | R3736 (landed 2026-12-27) | A function type's handle does not say whose defaults its arguments take. Landed as `PogDefault::Declared`, with the argument list dropped from each instance's function types. What was found is below. | `AstType::is_equal_canon` answers as `Ty`'s equality for every pair of the corpus's types. | W7.3 |
| W7.4 | R3569 (landed 2026-12-27) | A type is spelled in a diagnostic from its `Ty`. Landed as `AstType::display` and `unqualified_name`, over the dialects' one printer. What was found is below. | Both spell every type of the corpus's checked programs alike. | W7.3 |
| W7.5 | R3570 (landed 2026-12-28) | Coercions and callable contracts are decided over `Ty`. Landed as `ast_type/conversions.rs` and `ast_type/conformance.rs`, over origin rules in `mojito-dialect`. What was found is below. | Each answers alike in both forms over the pairs the corpus's checks ask about. | W7.3a, R2144 (one generator type) |
| W7.6 | R3571 (landed 2026-12-28) | A package's types decode to `Ty`, which each use then copies. Landed as `mojito_dialect::bytecode`, a section of the dialects' own beside the one of `Ty`s, which the package's ops are made from. What was found is below. | A decoded type is a handle, and a `Ty` is made only for a reader `waist-w7b` or `waist-w7c` has yet to move. | W7.3a |
| W7.7 | R3572 (landed 2026-12-28) | The checker's declaration tables hold `Ty`. Landed as `mojito_checked::ast_type::TableType`, a type's handle beside its `Ty`, in every row but a parameter list (W7.7a), and an overload set as a scope's own value. What was found is below. | Each table holds `AstType`. | W7.4, W7.5, W7.6 |
| W7.7a | R3747 (landed 2026-12-28) | A declaration's parameter list in the checker is a list of `ParamDecl`s. Landed as `mojito_checked::ast_type::TableParams`, a list's generator beside its `ParamDecl`s, in every row, and with two declarations' lists compared by `contract_identity`. What was found is below. | No table holds a `ParamDecl` without its handle. | W7.7 |
| W7.8 | R3573 (landed 2026-12-28) | An annotation resolves to a `Ty`. Landed with `TableType` as what an annotation resolves to, its `Ty` still what the resolver builds (W7.14a), and the checker's three printers over a declaration in the dialects' one. What was found is below. | Resolving an annotation gives an `AstType`. | W7.7 |
| W7.9 | R3574 (landed 2026-12-28) | Generic inference unifies `Ty`s. Landed as `checker/generics/unify.rs` and `replace.rs` and the walks of `origins/subst.rs`, over handles, with `mojito_checked::ast_type::Seam` between them and the callers still over `Ty`. What was found is below. | The three files name no `TyKind`. | W7.7a, W7.8 |
| W7.10 | R3575 (landed 2026-12-28) | Trait conformance is decided over `Ty`. Landed with every rule of `traits.rs` over a handle, `Checker::asked` between them and the callers still over `Ty`, and the rules' copies in `mojito-types` deleted. What was found is below. | The three files name no `TyKind`. | W7.9 |
| W7.11 | R3576 (landed 2026-12-28) | A `where` clause is solved over `Ty`. Landed with every question the solver and overload ranking ask of a type over a handle, and the predicates over a compiled operand the `Checker`'s own. What was found is below. | The two files name no `TyKind`. | W7.9 |
| W7.12 | R3577 (landed 2026-12-28) | Compile-time code is checked over `Ty`. Landed with a reflection query over a closed type answered by the dialects' one rule, as the elaborator answers it, and the check's copies deleted. What was found is below. | The five files name no `TyKind`. | W7.9 |
| W7.12a | R3748 (landed 2026-12-28) | Registering a declaration matches on `TyKind`. Landed with what registration asks of a type over its handle, and three more rules' copies over `Ty` deleted. What was found is below. | Neither `declarations.rs` nor `checker.rs` names `TyKind`. | W7.10, W7.11, W7.12 |
| W7.13 | R3578 (landed 2026-12-28) | Statements and expressions are typed over `Ty`. Landed with every question a rule asks of a type's shape over its handle. The types an expression and a call hold are still `Ty`s (W7.13a to W7.13f). What was found is below. | No file of `mojito-checker` names `TyKind` but the resolver's two. | W7.12a |
| W7.13a | R3751 (landed 2026-12-28) | An expression that names an overload set has a type. Landed with the kind gone, `Checker::lookup` answering a typed value alone, and a set selected by the type of its destination. What was found is below. | `Ty::overload_set` is gone. | W7.12a |
| W7.13b | R3752 (landed 2026-12-28) | What a call's inference solves is a `Ty`. Landed with a solution a map to handles (`SolvedTypes`), put into a type by the dialects' `ParameterEvaluator`, in the resolver's two files as well. What was found is below. | No file of `mojito-checker` names `TySubst`. | W7.12a |
| W7.13c | R3753 (landed 2026-12-28) | A rule that takes any expression's type takes a `Ty`. Landed with each such rule over handles, and the pack of a struct applied element by element bound to its list, as upstream binds it. What was found is below. | `Checker::coerces_by_origins` is gone, and none of the others takes a `Ty`. | W7.13a, W7.13b |
| W7.13d | R3754 (landed 2026-12-28) | A resolved call holds its types as `Ty`s. Landed with a call's types made handles once, when it is resolved, and a static called by the signature selected. What was found is below. | None of the four rows holds a `Ty`. | W7.13c |
| W7.13e | R3755 (landed 2026-12-28) | Inferring an expression gives a `Ty`. Landed as an `AstType` from `infer` and every function that types an argument by its expected type, with the rule of each expression kind still over a `Ty` (W7.13f). What was found is below. | `Checker::infer` and `infer_with_expected` give an `AstType`. | W7.13d |
| W7.13f | R3760 (landed 2026-12-28) | The rule of each expression kind gives a `Ty`, which `infer` converts. Landed with every such rule, `Checker::lookup`, and the operand rules of the MLIR ops over handles. What was found is below. | No `infer_*` function names `Ty` in its signature, and `Checker::lookup` gives an `AstType`. | W7.13e |
| W7.14 | R3579 (landed 2026-12-28) | A checked fact holds a `Ty`, which the emitter imports. Landed with every type and bracket argument of a fact a handle, the emitter typing a value by its fact and a callee by its op. What was found is below. | `import_type` is called by no file of `mojito-emit`. | W7.1b, W7.13f |
| W7.14a | R3749 (landed 2026-12-28) | A type expression is built as a `Ty` and then imported. Landed with every builder of a type in the checker giving an `AstType`, and the three walks over a `Ty` in the resolver as `ParameterReplacer`s. What was found is below. | Neither `type_resolution.rs` nor `annotations.rs` names `TyKind`. | W7.14 |
| W7.14b | R3750 (landed 2026-12-29) | A declaration's parameter list is built as `ParamDecl`s and then imported. Landed with each list built as a `ParamList`, upstream's `TypeCheckedParamList`, and with the declaration being checked and a checked fact holding its generator. The rules that read a list are W7.14f and W7.14g. What was found is below. | No list of a declaration is built of `ParamDecl`s. | W7.14a |
| W7.14c | R3761 (landed 2026-12-29) | A declaration table's row holds a `Ty` beside its handle. Landed with every row an `AstType`, and with no `Ty` named in the checker outside its tests. What was found is below. | `TableType` is gone, and each row holds an `AstType`. | W7.14a, W7.14d |
| W7.14d | R3762 (landed 2026-12-29) | A lowered declaration holds `Ty`s that its op holds as handles. Landed with the types beside the facts no context owns, and a package's read from its forms in the reader's context. What was found is below. | `declaration.rs` names `Ty` only inside a `ParamDecl`, `RefTy`, or `CtValue`. | W7.14 |
| W7.14e | R3763 (landed 2026-12-29) | A bracket's bound arguments are `TyArg`s, each imported where it enters an application. Landed with every argument the check holds a `PayloadTyArg`, a call's and a construction's as well as a bracket's. What was found is below. | No struct or signature of `type_resolution.rs` names `TyArg`. | W7.14g |
| W7.14f | R3773 (landed 2026-12-29) | A call reads its callee's parameter list as `ParamDecl`s. Landed with a callee's function type, its key, and its list read off their handles, and with every list a fact of a call holds its generator. What was found is below. | No file of `mojito-checker` names `FuncTy`, and no fact of a call holds a `ParamDecl`. | W7.14b |
| W7.14g | R3774 (landed 2026-12-29) | A bracket's and a declaration's rules read a list as `ParamDecl`s. Landed with `TableParams` a handle alone, and the rules over a Rust list gone from `mojito-types`. What was found is below. | No file of `mojito-checker` names `ParamDecl` but the two functions `mojito-comptime` calls. | W7.14f |
| W7.15 | R3580 (landed 2026-12-28) | A call's origins are solved over Rust `Origin`s. Landed with the types a call reads, their substitutions, and the solve over the dialects' attribute, in `origins/references.rs` as well. What was found is below. | `origins/{subst,solve,sig,references}.rs` name a Rust origin only where they read a `RefTy` a later entry owns, or read or write a `SigOrigin` (R3766). | W7.14a |
| W7.16 | R3581 (landed 2026-12-28) | A construction's and an argument's origins are Rust values. Landed with the mutability rules, brackets, and scopes those files read. What was found is below. | The three files name no `mojito_types::origin` type. | W7.15 |
| W7.17 | R3582 (landed 2026-12-28) | The rest of the checker reads Rust `Origin`s. | No origin the checker holds of its own is a `mojito_types::origin` type. What still names one, and the entry that ends each, is below. | W7.16 |
| W7.18 | R3583 (landed 2026-12-29) | The checker builds and folds `ParamExpr`s. Landed with what a use binds a value parameter to a `ParamKey`, and with one `ParameterEvaluator` for the types and values of a use. The rest is W7.18b to W7.18d. What was found is below. | `generics/`, `generics.rs`, `origins/subst.rs`, and `origins/references.rs` name no `ParamExpr`. | W7.14e |
| W7.18b | R3776 (landed 2026-12-29) | A `where` clause is a `GenericConstraint` the checker proves. Landed with the algebra of a clause in `kgen/constraint.rs`, and with the `Checker` a `ParameterEvaluationContext`. What was found is below. | No file of `mojito-checker` but `interface.rs` names `GenericConstraint`, `ConstraintOperand`, or `ParamBindings`. | W7.18 |
| W7.18c | R3777 (landed 2026-12-29) | The checker compiles a parameter expression to a `ParamExpr`. Landed with one builder that gives a `ParamKey`, and with every scope, alias, member, and package row holding one. What was found is below. | No scope or declaration table holds a `ParamExpr`. | W7.18b |
| W7.18d | R3778 (landed 2026-12-29) | The checker applies, reflects, and records `ParamExpr`s. Landed with the compile-time call, the reflection queries, an op's attributes, and an address space over the dialects' forms. What was found is below. | No file of `mojito-checker` names `ParamExpr`, `ParamContext`, or `MetaTy`, but to convert a fact or a lowered declaration. | W7.18c |
| W7.19 | R3584 (landed 2026-12-29) | The checker holds a compile-time value as a `CtValue`. Landed with module constants, defaults, `__mlir_attr`s, and function symbols over the dialects' `PayloadValue`. What was found is below. | Neither crate names `CtValue`. | W7.18d |
| W7.20 | R3585 (landed 2026-12-29) | The emitter imports the parameters, values, and origins the check hands it. Landed with every checked fact holding the dialects' attributes, and with the emitter's constants, binders, and conditions built of them. The rest is W7.20b to W7.20e. What was found is below. | No checked fact holds a `ParamExpr`, a `CtValue`, or a `ParamDecl`, and the emitter imports only what a lowered declaration holds. | W7.17, W7.19 |
| W7.20b | R3781 (landed 2026-12-29) | A lowered declaration holds its parameter list, its members' values, and its receiver's reference as Rust values. Landed with every reader of a list below the check asking the declaration's op. What was found is below. | `declaration.rs` names no type of `mojito-types`'s lattice. | W7.14d |
| W7.20c | R3782 (landed 2026-12-29) | A rule of the dialects spells a closed type or a constant as a Rust value and imports it. Landed with one module of the types a rule names. What was found is below. | `kgen::param::domain::closed_type` is gone. | Nothing |
| W7.20d | R3783 (landed 2026-12-29) | `mojito-comptime` reads a package's parameters and spells a KGEN type as Rust types. Landed with one module that spells a type's handle as syntax, which the check asks too. What was found is below. | `mojito-comptime` names no type of the lattice. | Nothing |
| W7.20e | R3784 (landed 2026-12-29) | The seam, the second type section, and each `import_*` stay for their last callers. Landed with all three deleted, and with the names of a specialization that no phase wrote. What was found is below. | No `import_*` of a type or an attribute has a caller. | W7.14c, W7.20c, W7.20d |
| W7.21 | R3586 (landed 2026-12-29) | `mojito-types` defines a second type lattice with no reader. Landed with the crate deleted, and with the tables of ops, intrinsics, and C callees in the dialects. What was found is below. | A type, a parameter, a value, and an origin each have one form. | W7.14c, W7.20e |
| W7.22 | R3587 (landed 2026-12-29) | Every parameter expression is one attribute class, where upstream has a class for each kind. Landed with the interface `ParameterAttr`, a handle over any class of it, and the classes of the leaves. The rest is W7.22b to W7.22k. What was found is below. | An op's slot takes any `ParameterAttr`, and no leaf is a variant of `PayloadNode`. | W7.21 |
| W7.22b | R3786 (landed 2026-12-29) | A list or pack expression is a variant of `PayloadNode`. Landed as five `kgen` classes and three `mojito` ones. What was found is below. | The six variants are gone. | W7.22 |
| W7.22c | R3787 (landed 2026-12-29) | An operator is a variant, where upstream has `ParamOperatorAttr`. Landed as that class and `ParamIdenticalAttr`, with the layout queries and the current target as opcodes. What was found is below. | `Op`, `Apply`, and `Identical` are gone. | W7.22b |
| W7.22d | R3788 (landed 2026-12-29) | An operator upstream gives a class of its own is an opcode. Landed as 15 classes over one interface that refolds an operation. The rest is W7.22l to W7.22n. What was found is below. | No opcode is one of the 15. | W7.22c |
| W7.22l | R3802 (landed 2026-12-29) | An operator over literals, a negation, or a difference is an opcode. Landed as eight classes, each with a verifier. What was found is below. | No `ParamOperatorAttr` has a literal operand, and `Neg` and `Sub` are gone. | W7.22d |
| W7.22m | R3803 (landed 2026-12-29) | An exclusive-or or a lane comparison has an opcode of its own. Landed as `xor`, `eq`, `lt`, and `le`. What was found is below. | The five opcodes are gone, and `floordiv` is `floor_div_s`. | W7.22l |
| W7.22n | R3804 (landed 2026-12-29) | `**` over parameters is an operator, where upstream applies `__pow__`. Landed as the application, for `//` and `%` over an `Int` too. What was found is below. | `Pow` and `is_unfolded_call` are gone. | W7.22m |
| W7.22e | R3789 (landed 2026-12-30) | A type, struct, or reflection expression is a variant. Landed as 14 classes, each with a verifier. A type's member is W7.22o. What was found is below. | Seven of the eight variants are gone. | W7.22m |
| W7.22o | R3808 (landed 2026-12-30) | A type's member is a variant, which names no trait. Landed as `GetWitnessAttr`, with the trait. What was found is below. | `TypeMember` is gone, and one class serves ops and parameters. | W7.22e |
| W7.22f | R3790 (landed 2026-12-30) | An origin is a payload, where upstream has `lit` classes. Landed as ten `lit` classes and four `mojito` ones, each with a verifier. What was found is below. | `OriginKey` and `OriginPayload` are gone. | W7.22o |
| W7.22g | R3791 (landed 2026-12-30) | A constant's children are nested values. Landed as constant attributes, each with its own type, and a verifier that refuses any other child. What was found is below. | No `PayloadValue` holds another. | W7.22f |
| W7.22h | R3792 (landed 2026-12-31) | A scalar constant is a variant of `PayloadValue`. Landed as folds that take and give typed constants. The classes are W7.22p to W7.22r. What was found is below. | No fold's signature names `PayloadValue`. | W7.22g |
| W7.22p | R3847 (landed 2026-12-31) | A closed value outside the folds is passed without its type. Landed for the dialects, the VM, the elaborator, both backends, the emitter, and a constraint's operand. The checker is W7.22s. What was found is below. | No signature below the checker names `PayloadValue`. | W7.22h |
| W7.22s | R3850 (landed 2026-12-31) | The checker passes a closed value without its type. Landed whole, and a constant keeps its type there. What was found is below. | No other signature names `PayloadValue`. | W7.22p |
| W7.22q | R3848 (landed 2026-12-31) | An `index`, `i1`, or `ui8` constant is a variant. Landed as Pliron's `IntegerAttr` at `i1` and `ui8`, and as the stand-in `mojito.integer` at `index`. What was found is below. | `Index` is gone. | W7.22s |
| W7.22r | R3849 (landed 2026-12-31) | A lane constant is one of five variants. Landed as `SIMDAttr`, with upstream's verifier. What was found is below. | The five are gone. | W7.22q |
| W7.22i | R3793 (landed 2026-12-31) | A literal, string, or target constant is a variant. Landed as seven classes, and a library literal as the fieldless struct it is upstream. What was found is below. | The variants are gone. | W7.22r |
| W7.22j | R3794 (landed 2026-12-31) | An aggregate constant is a variant. Landed as `ParamListAttr`, `StructAttr`, `VariantAttr`, `ArrayAttr`, and `LITStructAttr`. What was found is below. | The variants are gone. | W7.22i, R3074 (landed 2026-12-31: a list has one element type) |
| W7.22k | R3795 (landed 2026-12-31) | A type, function, or memory constant is a variant. Landed as `TypeParamAttr`, `FuncSymbolAttr`, `GeneratorAttr`, `MemRefAttr`, `PointerAttr`, `StoreToMemAttr`, and `UninitMemAttr`. The operand order is R3709. What was found is below. | `PayloadValue`, `PayloadNode`, and `ParamNodeAttr` are gone. | W7.22j, R3073 (landed 2026-12-31: each such constant carries its type) |

#### W8: a body is final when its check ends

| Slice | Entry | Issue | Stop condition | Depends |
|---|---|---|---|---|
| W8.1 | R3588 (landed 2026-12-30) | A callee's loans are inferred from its body, where upstream reads them from its signature. Landed as the count and the pin's answers: no inferred effect is needed. What was found is below. | The list and the pin's answers are in the pivot plan, and this track's other entries agree with it. | W7.17 |
| W8.1b | R3838 (landed 2026-12-30) | A local `comptime` integer replaces a module constant of its name in every later body. | The probe prints what the pin does, and the undeclared name is refused. | none |
| W8.2 | R3589 (landed 2026-12-30) | A call replays the effects inferred from its callee's body. Landed as the deletion, with one loan the replay had hidden the lack of. What was found is below. | No body's check writes a fact its caller's check reads. | W8.1b |
| W8.3 | R3590 (landed 2026-12-30, with W8.2) | The check of a program runs in rounds. | Each body is checked once. | W8.2 |
| W8.4 | R3591 (landed 2026-12-30) | A pass over the checked program settles how each reference result is read. Landed as the deletion of that pass and of the one that settled how each value is passed. What was found is below. | Both functions are deleted. | W8.3 |
| W8.5 | R3592 (landed 2026-12-30) | Conformances are collected for the emitter after every body is checked. Landed with each struct's facts stated before any body, and with the lifted applications recorded as each body ends. What was found is below. | A body's facts can be read before the next body is checked. | W8.3 |
| W8.6 | R3593 (landed 2026-12-30) | An `@explicit_destroy` value that is abandoned whole is found by an AST walk. Landed in `check-lifetimes`, which asks each death it places for a destructor. What was found is below. | `explicit_destroy.rs` no longer reports a whole value, and each fixture's diagnostic is unchanged. | W6.17 |
| W8.7 | R3594 (landed 2026-12-30) | An `@explicit_destroy` value lost on a raise, or in part, is found by an AST walk. Landed in `check-lifetimes`, with upstream's note on a thrown error. What was found is below. | `check-lifetimes` makes every report `explicit_destroy.rs` makes. | W8.6 |
| W8.8 | R3595 (landed 2026-12-30, with W8.7) | The spliced syntax is kept for the explicit-destruction walk alone. | Nothing walks the program between its last body's check and the handoff. | W8.4, W8.5, W8.7 |
| W8.9 | R3844 (landed 2026-12-30) | The checker reports a value that must be explicitly destroyed where a store overwrites it. Landed in `check-lifetimes`. What was found is below. | The checker reports no abandoned value. | W8.6 |

#### W9: the check emits

| Slice | Entry | Issue | Stop condition | Depends |
|---|---|---|---|---|
| W9.1 | R3596 (landed 2026-12-31) | The emitter runs after the whole program is checked. Landed as an emitter that takes one body at a time, in any order. What was found is below, and W9.1b to W9.1f are the rest. | The emitter takes no whole `CheckedProgram`. | W7.22k, W8.8, R626 and R627 (a losing overload candidate leaves nothing behind) |
| W9.1b | R3864 (landed 2026-12-31) | A method's or a requirement's parameter defaults are checked with its body. Landed with every default outside a body checked where its signature registers. What was found is below. | No body's check checks a parameter default. | W9.1 |
| W9.1c | R3865 (landed 2026-12-31) | The checker borrows its context as `&Context`. Landed, with every lookup of an installed table taking the context. What was found is below. | `Checker` holds `&mut Context` and no table holds a context. | W9.1 |
| W9.1d | R3866 (landed 2026-12-31) | The closures of every body are typed after the last body's check. Landed as a lift of one body at a time, over the sealed tables. What was found is below. | `CheckedProgram::new` rewrites nothing. | W9.1 |
| W9.1e | R3867 (landed 2026-12-31) | Every body is sealed after the last body's check. Landed with every declaration sealed before the first body, and each body sealed and lifted where its check ends. What was found is below. | A body's nodes can be read before the next body is checked. | W9.1b, W9.1d |
| W9.1f | R3868 (landed 2026-12-31) | The check hands no body to the emitter. Landed with the emitter opened once every declaration is sealed, and given each body where its check ends. What was found is below. | Compiling a source program emits each body before the next is checked. | W9.1c, W9.1e |
| W9.2 | R3597 (landed 2026-12-31) | A straight-line statement goes through a region tree before it is emitted. Landed for every straight-line kind, fourteen of them, built from the checked node. The region tree only lists each with the slots it declares or writes. What was found is below. | `mojito-hir` lowers none of them. | W9.1f |
| W9.3 | R3598 (landed 2026-12-31) | A loop or an `if` is emitted from a region tree. Landed for `if`, `while`, `for`, `guard`, `break`, `continue`, and a comprehension's clauses, each op and its regions built from the checked statement. HIR keeps their slots, and the commands of a `case` condition until W9.5. What was found is below. | `mojito-hir` lowers no loop and no `if`. | W9.2, R1227 |
| W9.4 | R3599 (landed 2026-12-31) | A `try` or a `with` is emitted from a region tree. Landed for both, a `with` being the `try` its desugar holds, whose one `finally` calls either `__exit__`. HIR keeps the slots of the named handlers. What was found is below. | `mojito-hir` lowers neither. | W9.3 |
| W9.5 | R3600 (landed 2026-12-31) | A `match` is emitted from a planned list of commands. Landed for a `match` and for the `case` condition of an `if`, a `while`, or a `guard`, each built from its `CheckedCommand`s. HIR keeps the slots of the patterns' declarations, and a `comptime match` until W9.6. What was found is below. | `mojito-hir` lowers no `match`. | W9.3, R2042 (a pattern's value is one node) |
| W9.6 | R3601 (landed 2026-12-31) | Compile-time control flow is emitted from a region tree. Landed for `comptime if`, `for`, `match`, and `assert`, each op and its regions built from the checked statement. HIR holds a body's slots alone. What was found is below. | `mojito-hir` lowers no compile-time statement. | W9.4, W9.5 |
| W9.7 | R3602 (landed 2026-12-31) | Nested functions and thunks are built from a region tree. Landed with the slot numbering and the expression tree moved to `mojito-emit`, which left `mojito-hir` empty (W9.8). What was found is below. | `mojito-emit` calls nothing in `mojito-hir`. | W9.6 |
| W9.7a | R3874 (landed 2026-12-31) | A body's slots are declared before its first op. What was found is below. | A slot is numbered, typed, and declared at its statement. | W9.7 |
| W9.7b | R3869 (landed 2026-12-31) | A statement takes facts after its check has ended. Landed with every statement final when its check ends, but for the facts W9.7c and W9.7d move, and with a loop's `else` built after its body. W9.7c to W9.7h are the rest of the entry. What was found is below. | A debug build refuses a later change of a finished statement's facts. | W9.7, W9.7a |
| W9.7c | R3879 (landed 2026-12-31) | A raise is converted to its handler's type before its `try` is known. Landed for every raise inside a `try`, with R3652, whose `finally` keeps an error's type. What was found is below. | No handler's type is read before the `try` body is built. | W9.7b |
| W9.7d | R3880 (landed 2027-01-01) | A case's body is checked before the next case's pattern. Landed for a `match`, a `comptime match`, a `comptime if`, and the `case` condition of an `if`, a `while`, and a `guard`. What was found is below. | No plan is recorded after a body it governs is checked. | W9.7b |
| W9.7e | R3881 (landed 2027-01-01) | A body's closures and lifted functions are found before its first op. | Emitting a statement reads nothing of a later one. | W9.7b |
| W9.7f | R3882 (landed 2027-01-01) | A body is sealed, lifted, and declared after its last statement. Landed with the three taking a statement, or a part of a compound one, before the next, and with upstream's names for nested functions. What was found is below. | The three work on a prefix of a body. | W9.7e |
| W9.7g | R3883 (landed 2027-01-01) | The emitter holds its place in a body only while it walks it. Landed with every suite built by open, enter, and close steps over an owned state. What was found is below. | The state survives being suspended after every statement. | W9.7c, W9.7d |
| W9.7h | R3884 (landed 2027-01-01) | A body is emitted after its last statement is checked. Landed with each statement sealed, lifted, declared, and built as its check ends, a compound one a suite at a time. What was found is below. | A statement's ops exist before the next statement is checked. | W9.7f, W9.7g |
| W9.8 | R3603 (landed 2026-12-31) | The region tree has no reader left. Landed with W9.7. | The crate is gone from the workspace. | W9.7 |
| W9.9 | R3604 (landed 2027-01-01) | A checked node takes facts after its check has ended. Landed with a debug build stopping on a late write of any fact but the 42 the entries below own, and with a value's use held beside its node. What was found, and the list, are below. | The list is in the pivot plan, and the facts of literals, names, and constants are never late. | W9.1e |
| W9.10 | R3605 (landed 2027-01-01) | A conversion is recorded on the value it converts. Landed with the index normalization and a parameter constant's literal conversion too. What was found is below. | None of them is written late. | W9.9 |
| W9.11 | R3606 (landed 2027-01-01) | A place learns from its consumer how it is read. Landed with each of the five facts moved for its own reason. What was found is below. | None of them is written late. | W9.10 |
| W9.12 | R3607 (landed 2027-01-01) | A call's operands take facts from the call. Landed with an in-place dunder and an accessor pair's setter checked as calls of their own. What was found is below. | None of them is written late. | W9.11 |
| W9.13 | R3608 (landed 2027-01-01) | A method call's receiver takes facts from the call. Landed with the copy made the call's use of its receiver. What was found is below. | None of them is written late. | W9.12 |
| W9.14 | R3609 (landed 2027-01-01) | An operator, a subscript, or a condition is completed after its check. Landed with a store through a subscript and a condition's test made the consumer's use. What was found is below. | None of them is written late. | W9.13 |
| W9.15 | R3610 (landed 2027-01-01) | A construction or a display is completed by the type it is consumed at. Landed with the construction made the consumer's use of the display, and each distinct one a node of its own. What was found is below. | None of them is written late. | W9.13 |
| W9.16 | R3611 (landed 2027-01-01) | A closure's captures are completed after its body. Landed with a closure's body emitted before its storage, and with `WRITTEN_LATE` gone. W9.16a and W9.16b are the rest of the entry. What was found is below. | No fact in the program is written late, and the emitter opens a closure's body without its storage. | W9.14, W9.15 |
| W9.16a | R3896 (landed 2027-01-01) | A nested `def`'s body is sealed with the statement that declares it. Landed with a frame per open `def` in the lift and the declarations. What was found is below. | The check seals, lifts, and declares a nested `def` a statement at a time. | W9.16 |
| W9.16b | R3897 (landed 2027-01-01) | A nested `def`'s statements are emitted when the `def` ends. Landed with an open `def` held as an open statement of the body around it. What was found is below. | The emitter reads a nested `def`'s body through steps alone. | W9.16a |
| W9.17 | R3612 (landed 2027-01-01) | The emitter reads an expression's operands from the checked nodes. Landed with every producer giving a value in upstream's classes, and one function loading each class. What was found is below | Every place, constant, and temporary is a value with no load built. | W9.7h, W9.8, W9.16b |
| W9.17b | R3902 (landed 2027-01-02) | A call converts an argument where it is written. Landed with a call's arguments written, converted, and loaded in three phases. What was found is below. | No argument's ops are moved. | W9.17 |
| W9.17b′ | R3909 (landed 2027-01-02) | A collector takes its elements loaded, then rewrites each load into an address. Landed with each element an `Element` (`mojito-emit/src/collectors.rs`): the place it lies at, a reference, or a value. What was found is below. | No collector erases an op. | W9.17b |
| W9.17c | R3903 (landed 2027-01-02) | A receiver and an operator's operands are read through their trees. Landed with each written, converted, and loaded as a call's argument is, in the new modules `receivers.rs`, `short_circuits.rs`, and `comparison_chains.rs`, and with a conditional over two places a reference everywhere. What was found is below. | `receiver_core`, `setup_operand`, and `tested_operand` are gone. | W9.17b |
| W9.17d | R3904 (landed 2027-01-02) | A subscript builds an index its accessor takes at compile time, then removes it. Landed with the index sealed as the accessor's compile-time argument, so the subscript is the method call it is upstream. What was found is below. | `retire_unpassed` is gone. | W9.17b′ |
| W9.17e | R3905 (landed 2027-01-02) | A store through an accessor pair holds loaded values. Landed with the pair, and a field of it, a `DLValue` (`mojito-emit/src/dlvalues.rs`) formed where it is written, whose every load calls the getter. Its indexes and its reads are W9.17e′ and W9.17e″. What was found is below. | `awaiting_setup`, `walrus_destinations`, and `pending_write_backs` are gone. | W9.17d |
| W9.17e′ | R3918 (landed 2027-01-02) | An accessor pair's index is held loaded. Landed with each index a `SharedIndex` (`mojito-emit/src/arguments/held.rs`), which each accessor takes as an argument of its own. What was found is below. | `aug.held_index` is gone. | W9.17e |
| W9.17e″ | R3919 (landed 2027-01-02) | A read of an accessor pair calls its getter where it is written. Landed with such a read a `PairRead` (`mojito-emit/src/pair_reads.rs`), which its consumer loads. What was found is below. | No consumer but a destination calls the getter of a pair where it is written. | W9.17e′ |
| W9.17f | R3906 | A value's loans are found by walking its expression again. | `loans.rs` names no node. | W9.17e″ |
| W9.17g | R3907 | A statement hands the emitter a tree of its expression. | `expr_tree.rs` is deleted. | W9.17f |
| W9.17h | R3908 | An expression's captures, closures, and lifted functions are found before it is emitted. | Only one walk in `mojito-emit` reads a checked node. | W9.17g |
| W9.18 | R3613 | An expression typed only to be evaluated leaves records to erase. | `probe.rs` and the emitter's undo log are deleted. | W9.17h, R3290 (packages hold ops) |
| W9.19 | R3614 | An expression is emitted when its statement ends. | The check of a source program builds no expression node. | W9.18 |
| W9.20 | R3615 | A package's build seals checked nodes for its importers. | A package holds no checked node. | W9.19 |
| W9.21 | R3616 | The checked program's node tables have no reader left. | An expression has one form after the check, its ops. | W9.20 |

#### W10: declarations are ops, resolved on demand

| Slice | Entry | Issue | Stop condition | Depends |
|---|---|---|---|---|
| W10.1 | R3617 | A struct is a row of the checker's `StructInfo`, copied into its `lit.struct_decl` later. | `StructInfo` holds nothing the op holds. | W9.21 |
| W10.2 | R3618 | A trait is a row of the checker's `TraitInfo`. | `TraitInfo` holds nothing the op holds. | W10.1 |
| W10.3 | R3619 | A function's signature is a row of the checker's tables. | A call reads its callee's signature from the op. | W10.2 |
| W10.4 | R3620 | A `comptime` alias is a row of the checker's tables. | An alias is read from its op. | W10.2 |
| W10.5 | R3621 | A conformance is recorded in a table, then written as an op. | `ConformanceFacts` and `DeclarationTables` are deleted. | W10.3, W10.4 |
| W10.6 | R3622 | A package's declarations are read from their own table format. | The three files are deleted. | W10.5 |
| W10.7 | R3623 | Derived methods are written as syntax before the check. | `synth.rs` is deleted. | W10.6 |
| W10.8 | R3624 | An argument's unbound parameters are written into the syntax before the check. | It is deleted. | W10.6 |
| W10.9 | R3625 | A pass rewrites a program's syntax before the check. | `mojito-comptime` is gone from the workspace. | W10.7, W10.8 |
| W10.10 | R3626 | A declaration read too early is typed twice. | `DemandDriver` retries nothing. | W10.9, R2052 |
| W10.11 | R3627 | The check hands the compiler a `CheckedProgram` beside its module. | `CheckedProgram` and `mojito-checked` are deleted. | W10.10 |
| W10.12 | R3628 | A file is parsed to a whole tree of statements before any is checked. | The plan is written and its entries are filed. | W10.11 |

#### What is measured and what is estimated

- What R3287 measured for W6 to W10, on 2026-12-24:
  - Of the 2,118 `assets/ok` programs, 2,113 are checked in one round and 5 in
    two, and the standard library's build takes two. So W8 removes a mechanism
    few programs use.
  - `hello.mojo`, warm, takes 0.306 s, 4 ms of it in the front end. The
    emitter's copying of types costs almost nothing, so these stages are for
    structure, not speed.
  - `NodeFacts` has 55 facts, since R3604 deleted two, R3605 and R3607 each moved
    eight to `ValueUse`, R3608 one, and R3609 five, and R3610 deleted one. None of
    them is written late.
  - Outside the tests, 49 files call `export_type`, `mojito-dialect` names `Ty`
    386 times, and `mojito-native` 277. The checker names `TyKind` 1,096
    times.
- What R3538 (W6.1) found, on 2026-12-26:
  - A parameter's and an origin's payload are borrowed with no guard, since
    Pliron's uniqued store hands out a reference. A type's is borrowed with one
    (`Ref`), since Pliron keeps each type in a `RefCell` for its recursive
    types. The guard is held across an import and other casts, and the compiler
    refuses one held across a `&mut Context`.
  - The exports left, outside the tests. The last column counts the calls of
    `TrivialTypes::export` and of `FoldAdaptor`'s `ty`, `held`, and
    `constants`, which export a type without naming `export_type`.

    | Where | Files | `export_*` calls | of them `export_type` | through `TrivialTypes` or `FoldAdaptor` |
    |---|---|---|---|---|
    | `kgen/` | 12 | 104 | 32 | 7 |
    | `lit/` | 4 | 35 | 4 | 0 |
    | `mojito/` | 8 | 24 | 23 | 13 |
    | `pop/` | 6 | 13 | 4 | 24 |
    | `hlcf/` | 2 | 2 | 0 | 0 |
    | `transforms/` | 40 | 76 | 28 | 55 |
    | `transforms/check_lifetimes/` | 11 | 2 | 0 | 25 |
    | the crate's root files | 8 | 53 | 12 | 3 |
    | `mojito-native` | 5 | 48 | 22 | 0 |
    | `mojito-vm` | 1 | 5 | 1 | 0 |
    | `mojito-pliron` | 8 | 10 | 1 | 0 |
    | the facade | 2 | 2 | 0 | 0 |
    | **All** | **107** | **374** | **127, in 49 files** | **127** |

  - `hello.mojo` in a debug build, warm, takes 3.7 s before and after.
- What R3539 (W6.2) found, on 2026-12-26:
  - The emitted module and the run output of 29 `assets/ok` fixtures are
    byte-identical, and the bundled library's package differs only in its
    build hash.
  - `assets/ok/mut_owned_params.mojo` in a debug build, warm, takes 6.3 s
    before and after.
- What R3540 (W6.3) found, on 2026-12-26:
  - A program's module declares its own structs alone, where upstream's one
    module holds a package's too. So the context holds a loaded package's
    structs as ops, and a lookup tries the program's module first. Importing a
    struct when it is first looked up is rejected, since making an op takes
    `&mut Context` and most lookups hold `&Context`.
  - `assets/ok/hello_world.mojo` in a release build, warm, takes 240 ms and
    62 MB, where it took 233 ms and 55 MB: the package's 132 structs, imported
    into the program's context and into the package's own. Reading each on
    first lookup is R3622 (W10.6).
  - The emitted module and the run output of 48 `assets/ok` fixtures are
    byte-identical, as is the output of 779 fixtures of `assets/ok`,
    `ownership_ok`, and `ownership_error`. The bundled library's package
    differs only in its build hash.
- What R3541 (W6.4) found, on 2026-12-26:
  - The bundled package declares 40 traits and 2,260 functions, and all of
    them are imported when a context loads it, for the reason R3540 gives. A
    function's declaration is exported from its op once, when something first
    asks for it.
  - `assets/ok/hello_world.mojo` in a release build, warm, takes 270 ms and
    81 MB, where it took 260 ms and 63 MB. Reading each declaration on first
    lookup is R3622 (W10.6).
  - A `_REMOVED_ARG` clone of a package's function is no record of the
    package, since a finish makes it later. It is declared where a body
    calling it enters a context: a clone of a finished body, a materialized
    callee, and the text `mojito opt` reads. A lookup of one the context was
    not told of is an error naming it, and no fixture reaches that error.
  - A rule that still takes `Declarations` keeps its own lookup until its
    entry in `waist-w6b`, so `remove-unused-params` still adds each clone it
    makes to the table for them. The emitter reads a requirement from the
    table too, since a package unit is emitted with no module.
  - The run output of 2,369 fixtures (`assets/ok`, `ownership_ok`,
    `ownership_error`, and `runtime_error`) is byte-identical, as is the
    emitted module of 170 of `assets/ok`, 60 of them in a debug build. The
    bundled library's package differs only in its build hash.
- What R3542 (W6.5) found, on 2026-12-26:
  - The two orders share one walk (`param_expr::order::compare`), which each
    form opens a node at a time for, in place of a comparison written twice.
    A test sorts every pair of 146 samples alike in both forms, and equality
    agrees with `order::same` on each.
  - A throwaway build recorded every distinct call of `ParamContext::op` and
    `rebuild` over 2,197 fixtures (`assets/ok` and `ownership_ok`) and the
    bundled library, and folded each again on the attribute: 348,269 integer
    folds over the fixtures, and no mismatch. Some operators are rare there
    (`pow` is folded 36 times), so a test also folds each integer operator
    over every pair of 70 operands.
  - The operand order changed the emitted module of 20 of 318 sampled
    fixtures, 77 lines in all, each a reordering of one operator's operands:
    `DType`s by code, and types by their Pliron types' names. No case of
    `tests/dialect_passes`, `tests/dialect_verifier`, or `tests/emission`
    changed.
  - The run output of 2,232 fixtures and the `check` output of 1,519 are
    byte-identical.
  - `assets/ok/hello_world.mojo` in a release build, warm, takes 260 ms and
    82 MB, where it took 260 ms and 81 MB.
- What R3706 (W6.5a) found, on 2026-12-26:
  - The replay of R3542 now also records `ParamContext::field` and
    `struct_value`, which are no operators. Over the same 2,197 fixtures each
    of 1,094,071 operator folds, 362,722 field reads, and 264,547 struct
    values gives one parameter in both forms. The operators with no fold on
    the attribute are W6.5b's alone.
  - `simd_cmp_le`, `simd_reduce_and`, and `simd_reduce_or` are folded 19 times
    in all over the corpus, so tests fold each operator over every pair of
    86 operands, each conditional, literal conversion, field, and struct value,
    and each scalar fold over every pair of constants.
  - A constant `Float64`'s `_mlir_value` was refused by both copies, and the
    pin takes it. `ParamContext::field` now does too.
  - Neither copy has two of the pin's folds: R3710 and R3711.
  - The run output of the 2,197 fixtures and the module `emit-mir` prints for
    460 of them are byte-identical. `assets/ok/hello_world.mojo` in a release
    build, warm, still takes 260 ms and 82 MB.
- What R3707 (W6.5b) found, on 2026-12-26:
  - The replay of R3542 over 2,198 fixtures gives one parameter in both forms
    for each of 1,185,663 operator folds, 91,382 of them of the operators this
    slice moved. `string_size`, `string_address`, and `dtype_to_ui8` are 81%
    of those.
  - `float_literal_isa_*`, `float_to_int_literal`, `dtype_from_ui8`, and
    `rebind` are folded 23 times in all, so tests fold each operator over
    every pair of the operands the other tests use, with frozen strings,
    collections, and references among them.
  - A `pop.cast` or `simd_splat` at an `IntLiteral` or `FloatLiteral` type
    gave a vector in the check's copy. Neither copy takes one now, as the
    pin's `CastAttr::verify` refuses any type but a `SIMD`.
  - Both copies read a define where the pin keeps the `get_env`: R3712.
  - The run output of the 2,198 fixtures and the module `emit-mir` prints for
    458 of them are byte-identical. `assets/ok/hello_world.mojo` in a release
    build, warm, still takes 260 ms and 82 MB.
- What R3708 (W6.5c) found, on 2026-12-26:
  - The replay of R3542, recording the constructors in place of the operators,
    gives one parameter in both forms for each of 389,740 calls over 2,198
    fixtures, `list_length`'s among them, and for each call of a compile that
    checks the bundled library, the only one that asks for the target or a
    layout.
  - No call is an error there, and `list_concat`, `value_list`, and
    `type_member` are rare, so tests build each node over every operand the
    other tests use, and read lists of every form at every kind of index.
  - 5,073 of the 16,851 distinct reads of a tabulation bind its index in a
    type or in a nested read. That is the replacer of W6.8.
  - `types::has_free_parameters` and `is_symbolic` differ on a generic function
    type: one whose signature holds a parameter expression over its own binder
    is open to the first and closed to the second. Both copies ask the first,
    until R3726 makes them one predicate.
  - Neither copy has three of the pin's folds: R3713 to R3715. Two more
    differences were read in its source and not probed. The pin keeps a
    concatenation nested until every part is known, and its
    `TypeParamAttr::get` unwraps a type that is only a parameter.
  - The run output of the 2,198 fixtures and the module `emit-mir` prints for
    460 of them are byte-identical.
- What R3543 (W6.6) found, on 2026-12-26:
  - `mojito-dialect` called `export_const` and `export_constant` 34 times
    outside the tests, and calls them 11 times now. None of the 11 folds an op:
    the replacer's are R3717 (W6.8b)'s, a place's index R3544 (W6.7)'s, the
    walker's, `symbol_uses`', and `inline_cost`'s R3555 (W6.18)'s, and an
    atomic ordering's, which the LLVM lowering reads, R3563 (W6.26)'s.
  - Two constants still do not fold where upstream's would: a scalar with a
    `mojito.const_form` (R3093) and a lone `index` (R3716).
  - The run output, the modules of `emit-mir` and `emit-dialect`, and the LLVM
    text of 121 fixtures are byte-identical, as is what each of the 598 pass
    cases prints. One compile takes the same time before and after, 0.55 s.
- What R3544 (W6.7) found, on 2026-12-26:
  - `chain_place` exported a type for the root, each step, and the whole of
    every place a pass read, and exports none now. Five exports of a type are
    left where a pass asks a rule about a place or its slot:
    `constructor_calls.rs` (2) and `destructor_calls.rs` (3).
  - The emitter types a place at 72 sites. Each import and
    export of a place's type is in a helper of `places.rs`, and
    `EmitInput::exports` keeps each export.
  - Interior paths are compared by `compare_paths` and not by their keys: two
    keys may differ and be one parameter.
  - The closure captures the elaborator collected (`ClosureCapture`) had no
    reader and are gone.
  - The module `emit-mir` prints for 310 fixtures and their run output are
    byte-identical. Six fixtures take the same time in a release build, warm,
    0.36 to 1.6 s, and a compile that checks the bundled library first still
    takes 8.0 s.
- What R3545 (W6.8) found, on 2026-12-26:
  - Recording the outermost replacements of the check's copy and repeating them
    over handles gives one result for each of 4,531,552 calls over 2,198
    fixtures, and for each of a compile that checks the bundled library. The
    12,025 calls that bind by name are left out: the evaluator binds by
    identity alone.
  - A pass or the check may bind a type parameter in one of `ParamBindings`'
    two maps. The replay fills the other, since the evaluator holds one value,
    and the callers of W6.8b must bind both.
  - The replay found three faults in the new copy or the old. The evaluator
    gave a forwarded pack (`f[*Us]()`) as its list and not as its spread.
    `lit::application` left a vector's width open over a kept quotient
    (`4 // 2`). The check's copy did not replace an expression within the
    origin of a `Pointer`, a reference, or a `!lit.ref.pack`.
  - Writing the second copy found three more in the check's: `shift` skipped a
    type and a proposition, a partial binding left its result and its open
    parameters' defaults unreplaced, and a nested generator's own parameters
    were replaced by the outer one's values.
  - The run output of the 2,198 fixtures is byte-identical, and so is the
    module `emit-mir` prints for 457 of 460. The three others are tuples, whose
    element's origin now holds the instance's length and no longer the
    template's `Ts`, as `inline-parametric`'s case `tuple_reverse_closed` shows.
  - Six fixtures take the same time in a release build, warm, 0.26 to 0.89 s,
    and a compile that checks the bundled library first still takes 8.4 s.
- What R3717 (W6.8b) found, on 2026-12-26:
  - The old path replaced a callee's types and values first and its owner's
    origins after. An argument that held the caller's origin numbered as the
    owner's own was then rebound: `View[Pointer[Int, a], b]` read back a
    `Pointer[Int, b]` (`inline-parametric`'s case
    `argument_names_caller_origin`). An origin within a `kgen.struct_gep`'s
    result, a place, or a call's argument kept the callee's own number
    (`owner_origin_argument`). Both are the caller's origins now.
  - It also left a function an inlined body names at the callee's own
    parameters (`ident[T]`), which the elaborator refused. It is the call's
    instance now (`function_instance`,
    `assets/ok/always_inline_function_instance.mojo`).
  - The canonical `Pointer[True, T, o]` drops the cast it stands for,
    `o.unsafe_mut_cast[True]()`. A replacement of `o` by an origin that decides
    another mutability, the static one, casts it again (`lit::origin::recast`).
    `Pointer.unsafe_mut_cast[False]` over a static origin cast to mutable
    declared a mutable result, and declares an immutable one now.
  - A reference's `mut` slot holds one form of a binder's read, which
    `Mutability::mut_argument` spells. An export made it canonical, and
    `lit::origin::reference_mutability` does now.
  - The inlined instances of the 2,198 fixtures were compared op by op. They
    differ in the origins above, and in `VariadicList.__init__`, which lost a
    pointer cast of 4 ops now that both sides name one origin. The run output of
    all is byte-identical, and so is the module of 83 fixtures before the passes
    run.
  - Six fixtures take 0.99 of the time in a release build, warm, 0.42 to 3.3 s,
    and a compile that checks the bundled library first still takes 9.1 s.
- What R3718 (W6.8c) found, on 2026-12-26:
  - A program can see that upstream replaces only the taken arm:
    `Flag[n < 2 and conforms_to(Ts[n], Copyable)]` was refused for an `n` past
    the pack, and a binding whose untaken arm called a function that never
    returns ran out of the interpreter's fuel
    (`assets/ok/parameter_cond_taken_arm.mojo`).
  - A `comptime` binding of such an `and` that a function returns is still
    refused, because the emitter stores its right operand as a constant of its
    own (R788).
  - The check's `answer_queries` skipped a query in a node's own type (the
    `S[reflect[P].field_count()]` a call returns or a constant is typed at),
    where upstream replaces an attribute's type with its value. A `String`
    member was answered at its value's `StringLiteral`, not at the type it
    declares. Both copies now do as upstream does.
  - The queries of the 2,198 fixtures were replayed over handles: 2.0 million,
    each distinct in its fixture, of which 133,000 change. All agree but 4, in
    `tuple_static_len_open_pack.mojo`. There the check builds a `Tuple` over an
    open list with the pack's empty `TypeList` as a second argument, and its
    rewrite drops that argument although it replaces nothing.
  - Upstream asks once per node. The elaborator's own answers change as it runs
    (an application it has not reached yet is left, and answered later), so an
    expression that repeats a node could take two answers. The replay gave both
    forms one answer per node. R3558 does so too.
  - The 8.1 million types and arguments an inlined call replaces close as
    `ClosedProjections` closed them. The evaluator also closes a projection
    inside an open expression, which no fixture holds.
  - The run output of all fixtures is byte-identical, and so is the module text
    of the 460 that were compared.
  - Six fixtures take 1.005 of the time in a release build, warm, 0.42 to 3.3 s,
    and a compile that checks the bundled library first takes 9.3 s, from 9.1 s.
- What R3704 (W6.8a) found, on 2026-12-26:
  - Every question the passes and folds ask was replayed against `Declarations`
    over 2,296 fixtures: 62,700 answers, each distinct in its process. All agree.
    No fixture reaches `destructor_calls.rs`' question of a pack's death.
  - The two tables the passes read disagreed about a struct's explicit-destroy
    message, which `export_struct_type` drops. Both copies now read the
    `IsTriviallyDeinitable` row first, which changes no answer of the corpus.
  - Asked more than the passes ask, the two differ on 3 types (`Tagged[Int]`).
    The op holds the message and the exported table did not. That is part of
    R3724.
  - The fields of a `Tuple` over a list computed from its own pack
    (`Tuple[*Ts.reverse()]`, inside `Tuple`) were the unreversed pack's in both
    copies, since an argument that names the pack read as binding it. Both now
    answer that they are open. No pass asks.
  - The judge of a conformance's conditions has no evaluation context, where
    upstream's has the module's, so a drop of `Tuple[Int, Int]` stays a call
    until the elaborator (R3724).
  - A closed `SIMD` and a known `StringLiteral` name their instance through one
    export, which R3556 (W6.19) replaces.
  - `KgenVerifier` now reads the linked package's structs too.
  - The run output of all fixtures is byte-identical, and so is the module text
    of the 459 that were compared.
  - Six fixtures take 0.998 of the time in a release build, warm, 0.31 to 1.1 s.
- What R3546 (W6.9) found, on 2026-12-26:
  - Every question asked of `type_facts`, `kgen::utils`, and
    `reference_capability` was replayed against the old rule over 2,296 fixtures
    and the bundled library. All agree. No fixture reaches
    `storage_element_types`, and `lane_type` is asked only of a native lowering.
  - The old `types_compatible` ended by asking the check's value coercion. Over
    the corpus only 18 pairs reached it, each two `def(...) thin` types whose
    difference is not shown, so the new one states that comparison itself: a
    signature's names, defaults, and `raises` aside.
  - A value reached "whole" or by its fields alone was one question by now: every
    caller asked it of whole values, so `close_over_fields` takes types alone.
  - `initializer_arguments` reads which parameters are the struct's from the
    callee's own `!kgen.generator`, by identity, where the old one read both
    declarations.
  - The elaborator still exports to answer: its instances are keyed by `Ty`
    (R3559), and it copies by `Declarations`. `construction` still took a `Ty`
    (R3547), and `rebind`'s translated type was the specializer's (R3558).
  - A part `sroa` splits an aggregate into now names the aggregate's own origin,
    as the address of the field already did: `Declarations` typed the `_data` of
    a `StringSpan` over the static origin with the declaration's open one. A
    `Pointer` is then no longer taken apart and rebuilt to change that origin.
  - The run output of all fixtures is byte-identical. The module text of 474 of
    the 483 compared differs by those origins alone: with the old part types put
    back, all 483 are byte-identical.
  - Six fixtures take the same time in a release build, warm, within 2%:
    `hello_world` 258 ms, `writable_trait_library` 1.83 s.
- What R3547 (W6.10) found, on 2026-12-26:
  - A place's droppability was one question asked in three places, `stores.rs`,
    `values.rs`, and `facts.rs`. All three now ask
    `destructor_rules::droppable_store`.
  - No instance's body reads a spread pack from a collector, so `pack_spreads`
    no longer has that case. A created pack that is still a parameter is still
    refused.
  - An initializer's fold needs its call and its construction alone, so
    `fold_site`, which exported every operand's type, is gone.
  - The elaborator closes an initializer's type as a `Ty` and imports it to ask
    `construction`, and its judge of a destroy exports to ask `Declarations`,
    since its instances are keyed by `Ty` (R3559).
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for all 3,808 fixtures outside `parse_error`.
  - Four fixtures take 1.01 of the time in a release build, warm:
    `hello_world` 262 ms, `writable_trait_library` 1.87 s.
- What R3548 (W6.11) found, on 2026-12-26:
  - A `kgen.struct_gep` of a field whose type names the struct's origin typed its
    result over the struct's own binder, which the read of it already replaced.
    `memory_rules::field_index` applies the argument, so a conversion between the
    two folds away. The elaborator's teardown still types it the old way (R3559).
  - The contract an indirect call derived bound its parameters by name, and left a
    type naming one as the contract's own. It now binds them by identity, with
    its origins, and folds a width that closes (`Buf[k + 1]`).
  - A requirement's keyword collector takes ownership of its arguments, as a
    declaration's did.
  - The emitter still placed what a call names by a `Ty` (`CallShape`), so it
    exported a derived contract once, until R3551. `register_loans.rs` exports a
    parameter's type to ask `aliases_owned_storage` (R3554).
  - `run` gives the same output, errors, and status for all 3,808 fixtures
    outside `parse_error`. Of 476 sampled `emit-mir` modules, 474 differ in no
    more than the field origins and bound contracts above. In the other two, a
    width folds to its constant, and a conversion folds away while one address
    is no longer merged.
  - Four fixtures take between 0.99 and 1.01 of the time in a release build,
    warm: `hello_world` 258 ms, `writable_trait_library` 1.83 s.
- What R3549 (W6.12) found, on 2026-12-26:
  - A pack's visible parameter is declared over the struct's own list
    (`TypeList[Movable, Ts]`), and the round trip through a `Ty` typed its value
    by itself. `instantiation::owner_arguments` still does, or the splice of
    `Tuple.__moveinit__` into a generic struct's initializer names `Tuple`'s
    `Ts` in the caller (`inline-parametric/tuple_field_of_generic`).
  - A price tests a raising body's result against the `NoneType` struct, so one
    returning `!kgen.none` pays for the store of its result. The pin's does too:
    a callee returning `None` and one returning an `Int` are kept from the same
    padding there and here (24 and 25 calls).
  - `ParameterReplacer::try_replace_value` is new. `symbol_table` walks a type's
    or a parameter's references with it, and replaces nothing. A declaration
    and a constant are still searched in their serialized form (R3555).
  - A verifier replaces a requirement's `Self` after the export, which needs it
    to find the receiver (R3552).
  - `run`'s output and the elaborated module (`mojito emit-dialect`) are
    byte-identical for all 3,822 fixtures outside `parse_error`, and so are 270
    sampled `emit-mir` modules.
  - Four fixtures take between 0.81 and 0.98 of the time in a release build,
    warm, on a loaded machine.
- What R3550 (W6.13) found, on 2026-12-26:
  - The census has three readings of a type, by its layout, whole, or erased, and
    keeps each type and parameter it has walked for each, since registers share
    them.
  - A binder is named by its owner and slot everywhere but a lowered body's slot
    for a callable value or a pack, whose allocation is still found by name.
  - `matched_parameter_arguments` served the elaborator alone, over a `Ty`'s
    declarations, so it is gone into `mono/unify.rs`.
  - What a call-graph pass follows is asked of a `kgen::module::Callee`
    (`transforms::callees::FollowsCallee`), not of `Declarations`.
  - `verify-parameters` exports the parameters of a method's struct for its
    scope, as it does every declaration's (R3555).
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for all 3,817 fixtures.
  - Four fixtures take between 0.91 and 0.97 of the time in a release build,
    warm: `hello_world` 246 ms, `writable_trait_library` 1.77 s.
- What R3551 (W6.14) found, on 2026-12-26:
  - Two handles of one type differ by how a parameter is spelled, which a `Ty`
    comparison ignored. Where the emitter compared two types it now asks
    `kgen::param::order::same_type`: a collector's element, a peeled handle, a
    rebound value, and a handler's error.
  - A `!kgen.func` holds that an input has a default and not which (R3176). The
    check records the function whose defaults a value's type holds
    (`CheckedCallee::callable_defaults`), and the call through it reads them there.
  - The emitter reads a callee's signature by importing its declaration at each
    call, and a checked fact's type where it reads the fact (R3579).
  - `emit_package_unit` loads the package its unit's declarations import, for the
    `TypeDeclInfo` a rule asks.
  - `Declarations::call_requirement` had no other reader, so it is gone.
    `call_shape::bound_requirement` asks the bounds of the receiver's handle.
  - The text the emitter gives (`emit-mir`), the elaborated module
    (`mojito emit-dialect`), and `run`'s output, or the refusal, are
    byte-identical for all 3,808 fixtures outside `parse_error`.
  - Four fixtures take between 0.99 and 1.01 of the time in a release build,
    warm: `hello_world` 243 ms, `writable_trait_library` 1.76 s.
- What R3552 (W6.15) found, on 2026-12-26:
  - `verify_place_uses` is the one symbol use left that exports the module's
    declarations, so it builds them itself (R3553).
  - The `__call__` a function type names is mangled from its `Ty`, so
    `call_contract::{bound_requirement, contract_target}` export it (R3556).
  - A diagnostic spells a type through its `Ty` (`spelled_type`), as every other
    verifier's does (R3565).
  - The scope a nested callee's application leads with is read twice:
    `binder_scopes::nested_application_params` reads the module's generators, and
    `nested_application_scope` serves the specializer (R3559).
  - Every fixture outside `parse_error`, `type_error`, and `origin_error`
    elaborates, or is refused as its folder says, with each pass's verifier on.
  - `writable_trait_library` takes 22.9 s in a debug build, warm, from 25.3 s,
    since a debug build runs these verifiers after each pass.
- What R3553 (W6.16) found, on 2026-12-26:
  - Exporting the module's declarations refused what no verifier did, a trait's
    requirement that raises among them (`lit/fn_raises`), which `lit.fn`'s own
    verifier now refuses. The other refusals of the exports still run, in the
    passes that export (R3564).
  - What still exports in reach of a verifier is a diagnostic's spelling (R3565),
    a symbol mangled from its type (R3556), the native layout an owned argument's
    size is read from (R3561), and the declaration a function's `Callee` keeps
    beside its signature (R3564).
  - No fixture binds a generator to a parameter of another generator type: the
    two are one type, since each owns its parameters by position.
  - `run`'s output, exit code, and diagnostics are identical for the 2,433
    fixtures of `ok`, `runtime_error`, `ownership_ok`, `ownership_error`,
    `origin_ok`, and `extensions`, with each pass's verifier on, and every case of
    `tests/dialect_verifier/` but `lit/fn_raises`, whose report is reworded.
  - `writable_trait_library` takes 22.7 s in a debug build, warm, from 23.4 s.
- What R3703 (W6.16a) found, on 2026-12-26:
  - `FoldAdaptor::ty` had four readers under `transforms/`, which read the
    value's handle too, so `check-lifetimes` and the other passes export through
    `TrivialTypes::export` alone (R3554, R3555).
  - `scalar_truth::truth_lowering`, a rule beside the folds, still takes a `Ty`:
    `lower-lit`'s op phase exports for it (R3555).
  - The check's `held_alike` and `pointer_struct_pointees` had no other reader, so
    they are gone.
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for all 3,808 fixtures outside `parse_error`.
  - Erasing the origins of both elements of every address conversion cost the
    folds a third more time, so `conversion_forwards` compares the elements as
    they stand first. `writable_trait_library` then takes 1.01 times as long in a
    release build, warm: 1.79 s.
- What R3554 (W6.17) found, on 2026-12-27:
  - The table's fallback for a callee with no declaration, a mask of its reference
    parameters, never answered: the diagnostics of every fixture are the same
    without it.
  - `Declarations::field_types` left the origin of a field at the struct's own
    parameter. A part's type now has the instance's origin, as upstream's
    `TypeDeclInfo` gives it, so a field a program assigns over is destroyed at the
    type its variable has. A field destroyed with its whole struct still names the
    parameter.
  - `check-lifetimes` still builds the exported declarations to fill
    `TrivialTypes`, and reads none of them (R3564).
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for 3,807 of the 3,808 fixtures outside `parse_error`. The
    other holds that field, and one address conversion moves; its output is the
    same.
  - `hello_world` takes 242 ms and `writable_trait_library` 1.78 s in a release
    build, warm, as before.
- What R3555 (W6.18) found, on 2026-12-27:
  - `verify-parameters` found an operator that is not canonical only because the
    export refused it. `kgen::param::canonical_operator` is that rule over the
    node's own operands, and exports the operator only to word the refusal
    (R3565). No case pinned it: `operator_not_canonical` does.
  - A `kgen.func` declares a method's receiver as the abstract `Self`, which the
    export left out of the declaration's parameters. `ensure-no-parameters` reads
    the declaration itself, so it passes over that argument.
  - `verify-parameters` and `ensure-no-parameters` run in debug builds alone, so a
    sweep of a release build does not see a program they refuse. The sweep below
    ran them in an optimized build with debug assertions on, which takes minutes
    where a debug build would take about an hour.
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for all 3,808 fixtures outside `parse_error`, with and without
    each pass's verifier. So is what `run` prints for the 2,254 that run, with
    `ensure-no-parameters` on.
  - `mojito emit-dialect` of `hello_world` takes 153 ms, from 155 ms, and of
    `writable_trait_library` 0.93 s, from 0.94 s, in a release build, warm.
- What R3556 (W6.19) found, on 2026-12-27:
  - A key and a diagnostic are one spelling in part, as upstream's
    `mangleParameterValues` falls back to the printer of an attribute, so the
    printer over handles had to come first. It is a copy of the check's
    `Display`s until W7.21.
  - The specializer still holds each argument as a `Ty`, so `mono/naming.rs`
    imports it to name it, and the elaborator's context is passed down to every
    function that names an instance. The import goes in R3559 (W6.22).
  - The elaborator still asks the `Ty` form of `inflated_callee` once
    (`elaborate/method_calls.rs`). It reads a receiver already closed as a `Ty`
    and names nothing, so an import there would only be undone (R3559).
  - `reflected_type_name` spells what a program prints, not a symbol. It still
    read a `Ty`, until R3558.
  - Upstream's symbols have another alphabet (R3725).
  - Two unit tests failed before this slice and after it: whether a generator
    type is open had two answers, until R3726.
  - A temporary hook compared both forms at every instance's name, member table,
    contract target, requirement target, and overload key the elaborator, the
    passes, and the check spelled, and every display it asked of a handle: no
    difference over the 2,269 fixtures that run, whose output is the same.
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for all 3,809 fixtures outside `parse_error`.
  - `mojito emit-dialect` of `hello_world` takes 153 ms, from 154 ms, and of
    `writable_trait_library` 0.91 s, from 0.93 s, in a release build, warm.
- What R3557 (W6.20) found, on 2026-12-27:
  - The solutions had to move with the four files: a matcher over handles that
    fills a map of `Ty`s would export each answer. So `Bindings` holds handles,
    and the substitution (R3558), the instance keys (R3559), and the constraint
    clauses export what they read.
  - Two halves still converted both ways, until R3558. `Specializer::close_facts`
    exported a call's facts, substituted them, and imported the answer, and
    `mono/availability.rs` imported a clause's operands to compare or bind them.
  - An `InstanceArg` is a `Ty` or a `ParamExpr` until R3559, so
    `Bindings::instance_argument` exports each argument of a key.
  - The elaborator's `ParamDecl` lists stay the check's: a declaration is no op
    here yet (R3559).
  - The dialects had a rule for a literal type's default already
    (`instantiation::default_literal`), so the elaborator's own copy is gone.
    `ParamContext::{elaborated_constant, elaborated_constant_typed}` had no
    other reader and are gone too.
  - The elaborated module (`mojito emit-dialect`), or the refusal, is
    byte-identical for all 3,809 fixtures outside `parse_error`, and so is the
    output of the 2,283 that run.
  - `mojito emit-dialect` of `hello_world` takes 151 ms and of
    `writable_trait_library` 0.91 s in a release build, warm, as before.
- What R3558 (W6.21) found, on 2026-12-27:
  - The evaluator answers a node once its parts are replaced, before the
    operator around it folds. So an `or` whose first operand holds would still
    run the function its second applies, where the pin does not. An evaluation
    therefore folds with no application asked, and asks of the closed parameter
    that leaves. That also reaches the applications of a bound argument
    (`SIMDLength(vals[0])`), which the walk puts in place of its binder without
    entering.
  - A key keeps its applications, as the pin keys `S[h(3)]` by its unevaluated
    `#kgen.apply`. The evaluation takes what it is for (`evaluator::Reach`),
    which also says whether an operator with no value fails the instance.
  - `mojito emit-dialect` prints the module the elaborator reads, not the one it
    makes. So the byte-identity R3556 and R3557 measured by it holds for the
    passes before the elaborator alone, and the outputs of the programs that run
    are what they show of an instance.
  - The elaborator's own output (`ModuleStage::Concrete`), dumped by a patched
    build, holds the same ops for all 3,808 fixtures outside `parse_error`, or
    is the same refusal. In 32 the struct declarations are in another order, as
    `SIMDLength` is asked for earlier, and 4 no longer declare an `AddressSpace`
    nothing reads. `mojito run` prints the same for all of them.
  - `mojito run` takes 235 ms for `hello_world` and 1.73 s for
    `writable_trait_library` in a release build, warm, as before.
- What R3559 (W6.22) found, on 2026-12-27:
  - The entry was several sessions' work under one title. The key and the
    questions asked of a type are what landed. Discovery and teardown (R3727), compile-time
    values (R3728), and declarations (R3729) are the rest.
  - The handles' erasure of origins did not enter an application's arguments,
    where the check's does. A parameter bound to an unevaluated application over
    a `Span` was then two keys under one symbol, which `enqueue` refuses.
    `type_facts::erase_param_origins` enters them now. With that, a trial beside
    the old key divided 451,068 demands of 677 fixtures alike.
  - The two addresses of one field in `pointee_places_at_pointer_origin.mojo`
    are not the teardown's. They come of two spliced bodies (R3730).
  - A generator's header still holds its receiver as a `Ty`: a package's is read
    in the package's own context, and a handle belongs to one context (R3729).
  - The table of an LLVM intrinsic's signatures stays one. It reads a
    `SignatureType`, which a `Ty` and a type handle each make.
  - `mojito run` prints the same as before for 598 fixtures, drawn from `ok`,
    `ownership_ok`, and the error folders, and every one that spells a rebind or
    an intrinsic is among them. The native backend prints what the VM does for
    105.
  - `mojito run` takes 240 ms for `hello_world` and 1.75 s for
    `writable_trait_library` in a release build, warm, as before.
- What R3727 (W6.22a) found, on 2026-12-27:
  - The entry blamed `InstanceParts::fields` for a destroyed field whose type
    names a parameter of its struct. No fixture reaches it. The walks that do are
    `lifecycle_rules::{close_over_fields, relocated_types}`, which asked a
    struct's fields by its name, so nothing could apply the type's arguments.
    They ask by the type now.
  - An instance's own op cannot answer them. One instance serves every origin, so
    its fields name the template's origin parameter, and hold the origins of
    whichever type it was discovered from: `Span[Pointer[Int, o]]` had another
    body's `o`. The cause is that `lower-lit` leaves origins where upstream's
    erases them (R3731).
  - A teardown reads the struct's declaration instead, closed at the arguments of
    the type. The struct's own origins are replaced first
    (`DeclaredParams::origin_bindings`), since an origin inside an argument may
    have the number of one of them.
  - A pass before the elaborator still gets the fields as declared. It asks which
    structs a generic body may reach.
  - Of 334 fixtures' 244,584 fields a teardown or a fragment reads, none names an
    origin parameter that its type does not. Read from the instance's op, 58,478
    did, in 324 fixtures.
  - The elaborated module is the same for the 2,296 fixtures that reach the
    elaborator, but for the numbers Pliron gives its blocks, and so is what
    `mojito run` prints.
  - `mojito run` takes 1.75 s for `writable_trait_library` in a release build,
    warm, as before, though the VM now reads a fragment's structs from its module.
- What R3728 (W6.22b) found, on 2026-12-27:
  - The entry asked for a port of each function. Most of them were a second
    evaluator over `ParamExpr`, so they are deleted, not ported: the one
    `ParameterEvaluator` of R3558 already had their rules, but for five.
  - An evaluation stops at the first application with no value, as upstream's
    `narrowCondOp` returns null at a condition with none. The evaluator went on
    and recorded every application it passed, so by it alone `f() or g()` runs
    `g`; the second evaluator, which walked a condition itself, is what kept a
    condition lazy.
  - An instance's key takes the type of a constant's value, not the type the
    constant was declared at. No symbol spells the declared type, so
    `type_of(AnyType)` and `type_of(Movable)` over one trait were two keys under
    one symbol, which `enqueue` refuses.
  - A type argument may be keyed by an application itself
    (`CompilationTarget[_current_target()]`). It is closed, though its constant
    is not one a `constant_of` accepts.
  - A construction whose fields are constant is that constant, so it no longer
    asks for its constructor. An `@always_inline("builtin")` member folds in the
    same way. The elaborated module of 234 fixtures loses such functions
    (`SIMDLength.__init__`, `DType.__eq__`, `DType.__init__`), and gains none but
    a `FloatLiteral.__int_literal__` that was reached through `__int__`.
  - Of the 2,296 fixtures that reach the elaborator, 1,935 modules differ in
    text, nearly all in the order of their structs alone. One materializes a
    `Scalar[DType.bool]` as a vector of one lane, not as a `Bool`.
  - `mojito run` prints the same for all 3,864 fixtures, refusals included, and
    the native backend prints what the VM does for the 19 that were asked.
  - `mojito run` takes 240 ms for `hello_world` and 1.77 s for
    `writable_trait_library` in a release build, warm, as before.
- What R3729 (W6.22c) found, on 2026-12-27:
  - A method that spells the type of its `self` (`self: Held[U]`) signed `Self`,
    and only its entry block held the type, so a header had to carry it from one
    context to another. It signs the type now, as upstream's does. Its instance
    signs `Self`: one that kept its template's open receiver has a parameter
    nothing decides.
  - The package's clone of a generator without its unused arguments is declared
    in the program only when its body joins the program. A question asked before
    that, such as its `where` clause or the binders in its scope, is asked of the
    generator, which answers the same. Asked of the clone, it failed 12 of the
    sampled fixtures.
  - The entry after this one, R3560, had nothing left. `mojito-native` exports a
    type for a native layout alone (R3561).
  - `mono/tests.rs` still builds its cases as `Ty` and `CtValue`, through three
    helpers. R3565 takes them.
  - `mojito run` prints the same as before for 278 fixtures, and the native
    backend prints what the VM does for the 28 that were asked.
  - `mojito run` takes as long as before. At `opt-level` 1, `hello_world` takes
    0.50 s of processor time and `writable_trait_library` 3.55 s, both before and
    after; no release build was timed.
- What R3561 (W6.24) found, on 2026-12-27:
  - A struct type holds a name and arguments, not fields, so it cannot answer
    alone. The question carries the struct's fields (`DeclaredFields`): the
    module's own for the backends, and the instance the elaborator makes for a
    compile-time size.
  - `Layout`, `StructLayout`, and `compose` stay in `mojito-native-core`, since
    the runtime ABI lays its own records out with them. They hold sizes and
    alignments and name no type.
  - `TypeDeclInfo::owned_in_memory` reads a struct's fields as its declaration
    spells them, before any argument is put in.
  - The VM and the LLVM lowering still held a `Ty` where they ask, and asked
    through `layout::TyLayoutCx`, which imported it. R3562 removed the VM's
    uses, and R3563 the lowering's and the type itself.
  - `mojito run` prints the same as before, with the same exit code, for all
    2,433 programs of the `ok`, `runtime_error`, ownership, and extension
    folders, and natively for the 2,197 of the first two.
  - No cost was measured. In a release build with a warm cache, `hello_world`
    takes 243 ms on the VM and 324 ms natively, from 240 and 325, and
    `writable_trait_library` 1.78 s and 2.11 s, from 1.76 and 2.09.
- What R3562 (W6.25) found, on 2026-12-27:
  - The VM exports nothing, declarations included. The loader asks
    `TypeDeclInfo` what a declaration says, so R3564 has no site there, and
    `mojito-vm` depends on neither `mojito-checked` nor `mojito-symbol`.
  - The loader encoded a constant's lanes itself, beside the materializer. It
    has one path now. The padding of a `bool` vector constant held zeros and
    now holds no value, as the materializer writes it.
  - A snippet's top-level variables leave the VM as attributes. The facade
    exports them (`compiler::exported_bindings`) for the CLI and the tests,
    which R3565 ends.
  - `mojito run` prints the same as before, with the same exit code, for all
    3,863 programs under `assets/`.
  - In a release build with a warm cache, `hello_world` takes 0.24 s, as
    before, and `writable_trait_library` 1.76 s, from 1.79.
- What R3563 (W6.26) found, on 2026-12-27:
  - The converter kept a table of the module's declarations, made before the
    first pass erased them. It reads the ops now, so the erasure is a pass of
    its own, `erase-type-symbols`, after the last pass that converts a type.
    Upstream has no such pass, since its `!kgen.struct` holds its fields. The
    gap is R3095's and R3096's.
  - `mojito-pliron` exports no declaration either, so R3564 has no site there.
  - The LLVM text of 59 fixtures is the same but for the names of blocks and
    values, which Pliron numbers by its arenas.
- What R3564 (W6.27) found, on 2026-12-27:
  - `witness_call_target` was no site. The emitter reads the check's own table
    of declarations, which no export builds.
  - A `_REMOVED_ARG` clone was a record of the checked package beside its op.
    It is the op alone now, and the package keeps only its name, so that a
    lookup of a clone no op declares is an error rather than a miss.
  - The rules the exports held are one module, `kgen::declared_signature`,
    which four verifiers ask: a generator's, an extern generator's, a
    `kgen.func`'s over its source declaration, and a `lit.fn`'s. None of the
    1,313 modules of the test suites' dialect text broke one. An extern generator without
    its `mojito.fn_decl`, and a `kgen.func` with a declaration and no
    `mojito.fn_decl` or the reverse, were accepted and are refused.
  - Three passes and a liveness walk still export one struct or one trait from
    its op, to read the symbols it names. They are R3565's.
  - The emitted module's text and what `mojito run` prints are the same as
    before, with the same exit code, for 246 programs, one in nine of
    `assets/ok` among them.
  - In a release build with a warm cache, `hello_world` takes 0.21 s, from 0.23,
    and `writable_trait_library` 1.70 s, from 1.75.
- What R3565 (W6.28) found, on 2026-12-27:
  - The seam is one way now: `import_*` makes a handle of a `Ty`, and nothing
    below the emitter makes a `Ty` of a handle.
  - Two rules had only an export to hold them, and the declaration ops'
    verifiers hold them now. A struct's convention is one of the two, and the
    parameters of a struct, of its parameterized values, and of a trait are
    each declared by the type that binds them, with no constraint that names a
    function (`kgen::declared_signature::verify_declared_parameters`).
  - Over 1,215 programs of `assets/`, the walk over a struct's or a trait's op
    finds the symbols the walk over its export found, and on 7 traits `Bool`
    beside them.
  - The dialects' tests of a type's import compare its printed text and its
    handle, where they compared a round trip.
  - What `mojito run` prints is the same as before, with the same exit code, for
    405 programs, one in three of those 1,215.
  - In a release build with a warm cache, `benchmarks/compile/hello.mojo` takes
    0.21 s, against the 0.306 s R3287 measured before W6, and `hello_world`
    0.21 s, as after R3564. `writable_trait_library`, timed in turn with the
    build before this slice on a busy machine, is no slower.
- What R3566 (W7.1) found, on 2026-12-27:
  - The checker needs `&Context` alone: a type or an attribute is made through
    a shared borrow. W9.1f builds ops, which needs `&mut Context` (W9.1c).
  - Two production paths emitted a program into a second context: `emit_mir`,
    which now elaborates a copy of the module, and the package build, which
    emits the library again in the compile's own. A second read of a
    `CompiledProgram` did too, until R3735.
  - The dialects read more of `mojito-checked` than W7.2 listed: a call's
    checked form, and the package file's reader.
  - `emit-mir`'s text is unchanged for 28 programs, `run`'s output and exit
    code for 50 from five folders of `assets/`, and the library's package but
    for its build id.
  - An edit to a dialect now rebuilds the checker too, as upstream's does its
    parser.
- What R3735 (W7.1b) found, on 2026-12-28:
  - One reader outside the tests read a program twice:
    `examples/elaborate_census.rs`, which reads the generators again after it
    elaborates them. It compiles again too.
  - `CheckedSource::into_checked` is gone, so a checked program is read beside
    the context it was checked in.
  - The Pliron tests take a program's entry roots from its elaboration, as the
    CLI does, so a parity fixture compiles twice, not three times.
- What R3567 (W7.2) found, on 2026-12-27:
  - `mojito-checked`'s `package.rs` divides in two. The bytes, the directory,
    and the declaration records are `mojito-dialect`'s `package_declarations`,
    which the import and the passes read. The check's name lookups over the
    modules its link reached stay, with the file, whose units are checked
    programs.
  - `PackageBodies` stays in the dialects, contrary to the entry, since the
    passes and the elaborator read it. Decoding a unit left it: an importer
    lends it a closure (`UnitEmission`).
  - A call's checked form stays in `mojito-checked`, contrary to the entry. The
    rules that read it had the emitter alone as a caller, and are now its own
    (`operand_bindings`).
  - `mojito-native`, `mojito-pliron`, and `mojito-comptime` no longer depend on
    `mojito-checked`.
  - The library's package is unchanged but for its build id, and so are `run`'s
    and `emit-mir`'s output and exit code for 150 programs from six folders of
    `assets/`.
  - An edit to a dialect now rebuilds `mojito-checked` and `mojito-hir` too, and
    an edit to `checked.rs` no longer rebuilds the dialects, the VM, or the
    elaborator.
- What R3568 (W7.3) found, on 2026-12-27:
  - A type's handle and its `Ty` answer alike over 4,094,581 types and
    403 million pairs, those live at the end of the check of each of the
    corpus's 2,574 programs that pass it, but for the cases below.
  - Two function types that differ in whose defaults they take were one handle
    until R3736: 30 pairs in three programs, and four of `names_binder`'s
    answers.
  - Three answers are upstream's where `Ty`'s are not, and stay:
    - `names_binder` reports free references alone, as upstream's
      `collectParameterReferences` does, so a generic function does not name
      its own parameter. The checker's callers are listed in R3574 and R3577.
    - `trivially_register_passable_leaf` holds of every `Pointer`, one whose
      `mut` or origin decodes to no reference among them.
    - `mentions` reads a function's `raises` type.
  - `erase_origins` erases a value argument's own type too, where `Ty`'s
    leaves a `StringSpan`'s. The two spell alike.
  - The queries that read a declaration (`isCopyable`, `doesConformTo`,
    `getDecl`) take upstream's `SharedState`. They wait for R3575.
  - `AstType` has no `==` and no hash. A handle's own keep sugar.
  - An overload set has no handle, as upstream has no type for one.
- What R3569 (W7.4) found, on 2026-12-27:
  - The dialects' printer (R3556) already spelled all but one kind of type as
    `Ty`'s `Display` does. The one is a closure's storage struct, which a
    diagnostic shows as its closure trait (`def(x: Int) -> Int`) and a pass by
    its symbol. Upstream's printer has both answers, and takes the first when
    its `ASTTypePrinterContext` has a `shared`. `PrinterContext` is that.
  - Both spellings agree over 6.35 million types: every type each check of the
    corpus's 3,811 fixtures built, live at its end or not, the 1,229 checks
    that refuse their program among them.
  - `Ty`'s unqualified spelling gave a closure's storage no name at all, so an
    origin mismatch read `P[[origin_of(n)], origin_of(a)]`. It reads
    `P[def(x: Int) -> Int, origin_of(a)]` now, as the pin's does.
  - The checker's printers that read a declaration, to name an origin or leave
    out an infer-only argument, wait for R3573.
- What R3736 (W7.3a) found, on 2026-12-27:
  - A type's handle and its `Ty` now answer alike on equality, on
    `is_same_template`, and on their order, over 4,094,579 types and
    1.46 billion pairs: those live at the end of the check of each of the
    corpus's 2,574 programs that pass it. `names_binder` differs in 43 answers,
    all a generic function's own parameter, as R3568 left it.
  - The entry missed three sites. The check's own order (`func_term` in
    `param_expr/order.rs`) left defaults out too, `verify-parameters` did not
    read what a default's function is applied to, and the elaborator keyed an
    instance by a type its symbol does not show in full. Two types of one
    spelling then collided on one symbol.
  - Upstream has no such collision: its `LowerLIT` drops every argument list
    before the elaborator. Mojito's elaborator drops it as it closes an
    instance's types. Doing so in `lower-lit` needs the declarations rewritten
    as well as the bodies (R3737).
  - Names, passing kinds, and `required` had collided the same way before this
    slice (R2989).
  - The package has no version to raise, since its build id names it. The
    artifact's is 2.1.
- What R3570 (W7.5) found, on 2026-12-28:
  - Upstream decides conversions in its parser (`ExprConversions.cpp`) and an
    origin's part of them in its dialect (`OriginType::covers`,
    `isSpecializedOriginWithin`). The rules are divided so here: `AstType` has
    the conversions, and `lit::origin` has `coerces_to`,
    `provenance_coerces`, and `is_specialized_within`.
  - Each rule answers as `Ty`'s does over what the checks of the corpus's 3,811
    programs ask: 65,140 pairs of types to `coerces`, 10,048 pairs of origins,
    299 pairs of references, 250 contracts, and 118 pairs of generators. The
    rules on one type agree over 6.4 million types.
  - The dialects' conformance rule answered yes or no, where the check's has a
    third answer. It is one rule now, with upstream's three (`TriBool`).
  - `Ty`'s copy had a defect the comparison showed. A pack bounded by a
    trait-valued parameter (`*Ts: Tr`) kept its first owner's `Tr` when its
    signature was compared, so two functions of one signature were two types.
  - A generic function's canonical type differs between the forms where a `ref`
    argument's `mut` parameter is renamed: import knows the parameter's storage
    by its name. No answer reads the difference.
  - `generator_converts` in `kgen/param/generator.rs` stays beside
    `AstType::generator_converts`: it erases origins, which an instance's
    arguments have lost.
- What R3571 (W7.6) found, on 2026-12-28:
  - The reader that copied is the load of a package (`load_package`), not the
    check. It decoded every declaration to `Ty` and imported each one, in the
    program's context and again in the package's. It reads each op's types and
    attributes from the package now, and decodes no declaration.
  - `mojito_types::type_section` could not move to the dialects: `Ty`'s own
    encoding calls it from below them. The dialects have a section of their
    own, in the shape of MLIR's `BytecodeDialectInterface`, and the old one
    goes with its last reader, which R3784 ended.
  - The table of what is read is one per context for the dialects' section. A
    `Ty` belongs to no context, so its table stays one per process.
  - `hello_world.mojo` decodes 76 declarations to `Ty`, from 469. The package
    is 5.99 MB, from 5.46 MB, until the section of `Ty`s goes.
  - Some lookups run before the check: `prepare_importing` and
    `mojito-comptime` read the installed interfaces. The compile makes its
    context, and attaches the package's section to it, before them.
- What R3572 (W7.7) found, on 2026-12-28:
  - A row holds a pair, since no rule makes a `Ty` of a handle. The handle is
    imported as the row is made, and a reader says which it takes. The dialects
    intern a type, so rows that share one share its node.
  - A type with no handle is now an error where the row is made, so the
    helpers that make a row can fail. Nothing in the corpus has one.
  - An overload set is a value of the scope, as upstream's `OverloadSet` is.
    `declare_with_mutability` alone makes one.
  - The rows' lookups run before the check (`prepare_importing`), so an
    `InstalledInterfaces` belongs to one context from its start.
  - `names_binder` answers alike over a handle and its `Ty` where registering a
    declaration asks it, in 5,352 questions of the library and 700 fixtures.
  - A diagnostic's printer reads a closure's trait from its struct's row. `Ty`'s
    own `Display` read the table of `closure_trait.rs` until R3586 deleted both.
  - The parameter lists are a slice of their own (W7.7a): 341 readers in 28
    files. So is what registration matches on (W7.12a), which no slice listed.
  - The package is 6.00 MB, from 5.99 MB, and two builds write the same bytes.
- What R3573 (W7.8) found, on 2026-12-28:
  - Resolving an annotation gives the pair a table's row holds, for the reason
    R3572 gives: a caller that still reads a `Ty` cannot get one from a handle.
    The resolver's own 137 matches build that `Ty`, so they go after the last
    reader does, in a slice of their own (W7.14a).
  - A row made from an annotation took the type apart and imported it again.
    It keeps the handle the annotation resolved to now.
  - Upstream's printer reads which parameters are infer-only, and what an
    origin is named, from its `shared`. `PrinterDeclarations` answers both
    here, and a closure's trait, from the checker's tables and scope.
  - Two rules of the old printers are easy to lose. A struct over a pack keeps
    every argument, since they do not stand one to a parameter. A cast of an
    origin that has no name stays, or `S[o]` and `S[ImmOrigin(o)]` would read
    alike.
  - Over the 3,811 fixtures `check` prints what it did but for two messages,
    each now naming the argument of an interior origin
    (`origin_of(xs)._get_owned_interior["element"]`, not `origin#1`). The
    lowered text of 454 programs is unchanged.
- What R3747 (W7.7a) found, on 2026-12-28:
  - A row's list is a pair too, for the reason R3572 gives, and its handle is
    the generator over nothing that `StructForm::params` holds. Every list of
    the library and of 3,878 fixtures imports.
  - A list was edited in place in four spots: a `where` clause of the header, a
    requirement's origins numbered past its conformer's, a method's list at a
    receiver, and a default's wrapper. Each makes a new list now.
  - Two overloads, and a requirement and its witness, are compared as one
    function type over each one's own parameters by position
    (`SignatureTypes::are_same_over`). It answered as
    `canonical_generic_signature` did in each of 8,084 questions, 1,315 of them
    "no", and the old rule is deleted.
  - A contract's origin and `mut=` binders are still renamed over `Ty` first
    (`canonical_own_binder_reads`), which R3582 ended.
  - The lists of the declaration being checked, and the function that builds a
    list, are a slice of their own (R3750, W7.14b), as an annotation's resolver
    is (W7.14a).
  - `check` and `run` print what they did over the 3,878 fixtures. The library
    is checked and packaged in the same 7.8 s. The package format is 366, at the
    same 6.00 MB.
- What R3574 (W7.9) found, on 2026-12-28:
  - A rule cannot move alone while its callers hold a `Ty`, and moving them all
    at once is the rest of the stage. So the check has a way from a handle back
    to its `Ty`, `Seam`, which each later slice can use. It is in
    `mojito-checked`: the dialects still have none. R3784 deleted it.
  - A node holds all its `Ty` does. The 1,360,732 types that the check of 3,811
    fixtures held came back equal, but for a constraint's syntax id, which no
    rule reads. Only an overload set has no node.
  - The solves still bound `Ty`s and `ParamExpr`s, since the maps they fill are
    their callers'. R3752 moved the types and R3580 a call's origins, and R3583
    moves the values.
  - Each walk that puts a use's bindings into a type was a recursion of its own
    over `TyKind`. Each is a `ParameterReplacer` now, as upstream's
    substitutions are, and says only which parts it replaces.
  - A trait's `Self` is replaced where a type names it, and not inside a
    parameter: `Box[Self.K]` reads a member, which `substitute_self_members`
    answers after.
  - `MemoKey` names no `TyKind` and still hashes a `Ty`. It moves with what
    asks it, the inference of an expression (R3755).
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 448
    programs. The library is checked and packaged in 8.2 s, from 7.9.
- What R3575 (W7.10) found, on 2026-12-28:
  - The queries that read a declaration are the `Checker`'s own methods over an
    `AstType` (`conformance`, `is_copyable`, `refined_bound`). Upstream's are
    `ASTType`'s, over a `SharedState`, which here is the `Checker`'s tables.
  - An overload set has no handle, and a conformance rule is still asked of one
    where its name is an argument. `Seam::asked` gives a function's type, which
    every such rule answers alike. R3751 ended it, with an expression's type.
  - Deciding whether a struct's `__call__` fulfills a contract compares two
    generators as `contract_identity` spells them (`AstType::is_same_contract`),
    `where` clauses included.
  - `trait_defaults.rs` named no `TyKind`: R3574 had moved its walks.
  - `leaf_conformance` and `modeled_conformance` over a `Ty` had no reader left,
    so the dialects' rules are the only ones. `reflects_no_conformance` kept
    its copy until R3577.
  - The checker names `TyKind` 648 times, from 798 when the stage's second part
    was filed.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 361
    programs. The library is checked and packaged in the same 8.3 s.
- What R3576 (W7.11) found, on 2026-12-28:
  - A compiled operand is still a `ParamExpr`, whose meta-type holds a `Ty`
    (R3583). `Checker::value_type` gives that type's handle, so the predicates
    over an operand (`struct_valued`, `bool_valued`, `is_scalar_value`) are the
    `Checker`'s, where they were free functions.
  - An overload set has no handle, and two rules must not take `asked`'s
    function type for it: ranking a conversion, and a callable argument's match
    with a `def(...)` bound. Both ask `Seam::handle`, which fails for a set.
  - `opaque_element` gives a handle, so `element_view` is gone. A caller that
    wants a `Ty` back asks `capable_type`.
  - The dialects' walk for a parameter a type mentions also reads a signature's
    error type, which the one over `Ty` skipped. No fixture tells them apart.
  - The checker names `TyKind` 579 times, from 648.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs. The library is checked and packaged in the same 8.4 s.
- What R3577 (W7.12) found, on 2026-12-28:
  - The check answered `reflect[T]` with its own copies of two rules the
    elaborator asks of a handle: a query's answer (`reflection_value`) and a
    type's name (`reflected_type_name`). Both copies are gone, and so is that of
    `reflects_no_conformance`.
  - The memo of a `comptime for`'s element types is keyed by the iterator type's
    exact handle, so `AstType` still has no hash. Two spellings of one type are
    each typed once.
  - A callee bound to several functions is read from its scope
    (`Checker::lookup_overloads`), not from an overload set's type.
  - The values these files read (`CtValue`, `ParamExpr`) are still the check's
    own (R3583). `Seam::constant` gives a constant attribute's.
  - The checker names `TyKind` on 476 lines, from 579.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs.
- What R3748 (W7.12a) found, on 2026-12-28:
  - Whether a value converts was decided twice over: `AstType::coerces`, and the
    checker's own step that leaves an origin's `mut=` value to the origin. That
    step is over handles now (`Checker::converts_by_origins`), and reads which
    parameters are origins from the struct's generator (`DeclaredParams`).
  - Its 45 callers hold an expression's type, so `Checker::coerces_by_origins`
    took two `Ty`s for them until R3753.
  - `callable_bound_accepts`, `same_generic_callable`, and
    `defer_origin_decided_mutability` over a `Ty` had no reader left and are
    deleted. `coerces` and `generator_converts` are the conversions that still
    have a copy.
  - A function that builds an instance can now fail, as a row that holds one
    can. An argument with no handle is an `InvariantViolation`.
  - An overload set is still a type where an expression names one.
    `Ty::overloads` reads it for the two rules here that take one.
  - Nine files took `TyKind` from `checker.rs`'s imports and name their own
    now. The checker names it on 400 lines in 39 files, from 476.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs.
- What R3578 (W7.13) found, on 2026-12-28:
  - The matches and the types they matched are two pieces of work. A match on
    `TyKind` became a question of a handle in every file, but `Checker::infer`
    still gives a `Ty`, and some 1,700 lines of the checker name one. R3752 to
    R3755 move those, a call's solve before its rows and its rows before the
    expression.
  - What storage takes of a value (`AstType::storage_coerces`) is a rule beside
    `AstType::coerces`, stricter where a coercion would drop a loan. It answers
    as the check's old rule did over the 774,400 pairs of 880 types.
  - The origins of a construction and of a `return` are matched over two
    handles, but were bound and compared as `Origin`s until R3580 and
    R3581.
  - Implicit destruction asks whether a call returns, which it read from a
    fact's `Ty`. The check tells it now (`SpanFacts::diverging`).
  - `mojito_types::types::coerces` has no reader in the checker. A parameter
    expression built over `Ty`s still asks it (`MetaTy::is_generator_of`,
    R3583).
  - The checker names `TyKind` on 138 lines in the resolver's two files, from
    400 in 39.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs.
- What R3751 (W7.13a) found, on 2026-12-28:
  - Most readers of a set's type asked only whether a name is bound. 76 callers
    of `Checker::lookup` ask `Checker::binds` now, and `lookup` answers a typed
    value alone.
  - A set is selected where a value is needed, as upstream's
    `OverloadSet::getDirectSymbol` does: by the type of its destination, or by
    its brackets. The two rules of the conversion step that selected one are
    gone (`inflates_to`, `record_implicit_conversion`). They ran after the
    expression had its type, too late for an argument, a default, or an arm of a
    conditional.
  - A generic call solves its arguments in order, so an earlier argument closes
    the type a later one's set is selected at (`ParamInf.cpp`).
  - `Seam::asked` keeps its answer for a type with no node, which only the struct
    metatype of a trait (`AnyStruct`) is now.
  - This changes what programs do, where the slices before it did not: some 20
    forms the pin runs are no longer rejected
    (`assets/ok/overloaded_function_value_destinations.mojo`).
- What R3752 (W7.13b) found, on 2026-12-28:
  - The resolver's results are the inference's own (`BoundParameters`,
    `ExplicitTypes`), and how a type expression is built does not bear on them,
    so they moved here and not with R3749.
  - `ParameterEvaluator` answers as `substitute` did, but for a pack bound to a
    computed list (`Tuple[*Ts.reverse()]`). `substitute` left `Ts[i]` as it was,
    and the evaluator reads the list, as upstream's does.
  - Two passes over the result had made up for that, and put the list in once
    more: `reverse` of a `Tuple` read its elements unreversed. A pack bound to a
    list is in the type once the solution is, so one pass is gone
    (`forwarded_pack_lists`), and the other closed only the packs of a struct
    applied element by element until R3753.
  - Values and origins are still put in apart from the types. One evaluator for
    all three, as `InferenceState` holds, waits for R3583.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs.
- What R3753 (W7.13c) found, on 2026-12-28:
  - Two questions about a struct's fields want two applications. What a closure
    captures reads the fields with the instance's origins in them. What a type's
    storage holds reads them as declared, or a field typed by one of the struct's
    origin parameters counts as holding whatever the instance names.
    `DeclaredParams::application` answers both, with the origin arguments or
    without them.
  - A walk over a type's fields must remember the types it has seen. The one over
    `Ty`s did not, so a closure over a struct holding a pointer to its own type
    overflowed the stack.
  - `Tuple[Int]` binds its pack to a list of one now, so `Ts[i]` closes when the
    arguments go in. `Checker::close_pack_elements` and its callers' passes
    are gone.
  - An annotated tuple's solve had typed every argument at the pack's first
    element. Each is typed at its own now, so `(9, [])` runs at `Tuple[Int,
    List[Int]]`. An explicit bracket still gives no context (R3756).
  - `Checker::unrefined_value_coerces` makes `Ty`s for one step, the origins'
    `mut=` values, which R3580 moved. `declared_by_address_slots` reads a call's rows
    (R3754).
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs.
- What R3754 (W7.13d) found, on 2026-12-28:
  - A call's types become handles once, when it is resolved, and `Ty`s again
    only for a reader a later entry moves: an argument's expected type (R3755),
    a recorded fact (R3579), and an origin's solve, which R3580 moved.
  - Two things stay in the old form. A resolved call's bracket arguments are the
    fact's own `BracketBound`s (R3579), and its parameter list is `ParamDecl`s
    (R3750).
  - A static was matched back to its signature by its parameter types. Where two
    overloads bound the same types, the call checked the first one's `ref`
    clauses. The selection gives the signature now, as upstream's
    `OverloadSet` gives the candidate it chose.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over 397
    programs. The static above was in no fixture.
- What R3755 (W7.13e) found, on 2026-12-28:
  - `infer` and the functions that take an expected type are one layer, and
    the rule of each expression kind is another. `infer_unmemoized` and
    `infer_impl` are where the two meet, so each kind's result is converted
    once (W7.13f).
  - A conversion's selection, a raise site's type, a common type, a candidate
    method's parameters, and the instance `MemoKey` holds for a spelled
    construction are handles too.
  - Three rules stay over a `Ty`: an origin's solve (moved by R3580), an MLIR op's
    verifier, and the chain that binds a method's result
    (`MethodInstantiation::bound_result`, `close_method_values`), whose
    links are origin and `TyArg` rules.
  - `AstType::non_pointer_struct` leaves out `SIMD`, as
    `TyKind::as_non_pointer_struct` does, and `nominal_parts` does not. A
    slice that replaces `nominal_parts` asks for the `StructType` itself.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over
    2,182 programs. Checking the bundled library from source takes about 5%
    longer, a type being converted where an old rule meets a moved one.
- What R3760 (W7.13f) found, on 2026-12-28:
  - The rules call one another, so their signatures moved at once. A slice of
    a few files would have added a conversion at each edge to remove later.
  - A `Ty` is still made beside a reader a later entry moves: a recorded fact
    (R3579), the functions that build a type (`array_type`, `variant_type`,
    `denoted_type`'s callees, R3749), a parameter list (R3750), an origin's
    rules, which hold a `RefTy` (R3582), and a `ParamExpr` (R3583).
  - `infer_reference_value` and `infer_place_address` gave a `RefTy`, whose
    referent is a `Ty`, until R3581.
  - `erase_origins` over a `Ty` and over a handle leave a `StringSpan`
    constant's type differently, so the two sides of a comparison are erased
    in one form.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over
    2,273. Checking the bundled library from source takes the time it did
    (9.2 s in a release build).
- What R3579 (W7.14) found, on 2026-12-28:
  - The entry's test, that no file of `mojito-emit` calls `import_type`, could
    be met with the work undone: `closed_type`, `Emitter::imported`, and
    `import_ty_args` import types as well. None has a caller there now, but for
    `import_ty_args` over the arguments of a `ParamDecl` (R3750).
  - A callee's op did not exist until its body was emitted, so a call further up
    had no op to read. Each function's op is placed first, and its body fills
    it.
  - The closures' rewrite, a package unit's encoding, and the seal each took a
    context. A program of the check is read in the context it was checked in,
    which a compile already kept (R3735).
  - `AstType` has no `==`. The facts that derived one are compared by
    `is_equal_canon`, or not at all.
  - Two things still hold `Ty`s that a handle stands for: a table's row, whose
    readers are the resolver's too (W7.14c), and a lowered declaration, whose
    trait requirements are `static` and which every context shares (W7.14d).
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over the
    397 programs sampled. The bundled library's package is 5% smaller (5.73 MB
    from 6.00), a type being an entry of its section once. Checking the library
    from source takes the time it did (9 s in a release build), and so does
    checking a program against its package.
- What R3749 (W7.14a) found, on 2026-12-28:
  - The entry's test, that neither file names `TyKind`, could be met with the
    work undone, by building through `Ty`'s own constructors. What landed is
    that no builder of the two files gives or takes a `Ty`: one appears there as
    a part of a `ParamDecl`, a `ParamExpr`'s type, or an edge a later entry
    owns.
  - The entry left out most of the sites. A substitution, a reference's
    result, and a construction's solve all take what the resolver gives, so 45
    files changed.
  - A bracket's arguments stay `TyArg`s, imported as they enter an application.
    They are a slice of their own (R3763, W7.14e).
  - The solve of a generic call still reads a `FuncTy`
    (`Checker::infer_generic_call` and the rules it calls), whose parameters are
    a `ParamDecl` list (R3750).
  - The dialects have two unsolved values: `UnknownAttr`, a slot an
    application leaves open, and `HoleAttr`, a `_` its initializer
    solves. `is_open` answers the first alone.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over the
    397 programs sampled. Checking the bundled library from source takes about
    4% less time (12.6 s from 13.1 in a lightly optimized release build), and
    checking a program against its package takes the time it did.
- What R3580 (W7.15) found, on 2026-12-28:
  - The entry's test, that its three files name no `mojito_types::origin` type,
    cannot be met in them. A transfer effect, an access contract, and a view
    result name origins by argument slot, in types of `mojito-types` (R3766, landed 2026-12-29).
    `origins/references.rs`, which R3764 added after the entry was written, holds
    what a call solves and had to move with them.
  - An origin's attribute holds a cast, a projection, and a union as nodes of
    one sum, so one replacer walks it (`replace_origins`, `try_replace_origins`,
    `lit/origin.rs`) where the check had a recursion for each rule.
  - Two attributes are compared by what they mean (`order::same_origin`,
    `OriginMutSlot::is_same`), never by `==`: a parameter's spelling is in the
    attribute and not in its identity.
  - Reading an origin into a context can fail, where cloning one could not. So
    building a call's references, a bracket's origins, and a declared
    call's arguments each give a `Result` now.
  - The callers still hold Rust origins, so each converts once at its edge:
    an argument's and a place's origin and a construction's binding (R3581), and
    the rest of the checker (R3582).
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over the
    397 programs sampled. Checking the bundled library from source takes the
    time it did (15 s in a release build).
- What R3581 (W7.16) found, on 2026-12-28:
  - The three files share their rules of a mutability with `generics.rs`,
    `type_resolution.rs`, and `scopes.rs`, so a bound origin's `mut`, a bracket's
    origins (`BoundOrigin`, `StructBracket`, `PointerBracket`), and the binder of
    a `ref` parameter moved with them. A bracket's mutability is an
    `OriginMutSlot`, as an origin's type holds it.
  - `infer_reference_value`, `reference_actual`, and `infer_place_address` give
    the `!lit.ref` itself now. A recorded fact still holds a `RefTy`, so each
    `reference_result` is made by `Checker::reference_record`.
  - A binding's rules that read a mutability no longer fail, since the slot is
    the attribute an origin's type already holds. R3580 had made them fallible.
  - What still reads a Rust origin is the aggregate origins of a value
    (`aggregate_origins`, `origins/{ref_params,interior,transfer}.rs`), the
    clause lowering (`origins/clause.rs`), and the access records
    (`origins/{accesses,exclusivity}.rs`). Each converts what a place or a
    reference gives it (R3582).
  - The Rust rules with no other caller are gone (`Origin::{from_lit_attribute,
    lit_attribute, owned_interior, element, subtree, without_projection,
    names_no_binder, single_place, multi_element, ends_in_subtree}`).
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over the
    397 programs sampled.
- What R3582 (W7.17) found, on 2026-12-28:
  - The entry's test, that no file of the checker names `mojito_types::origin`,
    cannot be met by moving the checker alone. What names it now is a form
    another entry owns:
    - an origin named by argument slot, with the paths and access contracts
      made of them (R3766, landed 2026-12-29);
    - a `FuncTy`'s captures and a `ParamDecl`'s mutability (R3750);
    - a bracket's `TyArg` (R3763), and a lowered declaration's `receiver_ref`
      (R3781, landed 2026-12-29).
  - The checked facts had to move with their writers. A reference fact is a
    `RefType`, a capture a `PayloadCapture`, and an interior an origin's handle, so
    the emitter's imports of them are gone and the package format is 375.
  - A contract's own binders are renamed by binding each in a
    `ParameterEvaluator` (`set_origin_binding`). The struct substitution
    (`replace_struct_origins`) is no renaming: it keeps a pointer's origin while
    the `mut` that governs it is undecided.
  - One diagnostic changed. A `Pointer` whose address space stays unbound names
    its origin `origin_of(x)`, as the pin does, where it printed the owner's
    number.
  - `check` prints what it did over the other 3,810 of the 3,811 fixtures, and
    `emit-mir` over the 397 programs sampled.
- What R3750 (W7.14b) found, on 2026-12-29:
  - The entry's test, that no file of the checker names `ParamDecl`, is two
    slices more: what builds a list moved, and what reads one did not. A call's
    rules are R3773 and the rest R3774.
  - Upstream names a signature's own parameter by position, so placing one ahead
    of another renames nothing. Ours are named by declaration and slot, so a
    `ParamList` that places a pack's list, joins two lists, or gives one to
    another owner moves every reference to what it moved (`Renaming`).
  - A `ref` parameter's own origin is numbered with its list, so a signature's
    arguments are lowered before the list is closed over them
    (`SpelledArgument`, `AstType::function`).
  - A trait's method and a projected binding no longer build a `FuncTy` for
    their type. A binding from a package held a Rust environment that was always
    the thin one, and does not now.
  - One emitted type changed, for the better. An origin parameter declared
    `Origin[mut=Self.mut]` left its `mut` unbound in the method's own list, and
    now names the struct's parameter. `emit-mir` shows it on four declarations
    of `Span` and `Pointer`, in each of the 397 programs sampled. `check`
    prints what it did over the 3,811 fixtures.
  - The package format is 376: a declaration's list is one type of the package's
    type section.
  - A `//` after a `*` marker was accepted, and is refused as at the pin.
  - What still holds a Rust form, and the entry that ends each: a default and a
    `where` clause's operands as they are read (R3777), a generator argument's
    value (R3584), and a package's lowered declaration (R3761 and R3781, landed).
- What R3773 (W7.14f) found, on 2026-12-29:
  - The check and the emitter need one reading of a callee's function type, so
    `CallShape` moved from `mojito-emit` to `mojito-dialect`
    (`call_contract.rs`). The check adds the conventions, the `!lit.ref`s, and
    the results (`CalleeType`).
  - A symbol is keyed off a signature's handle (`mangling::HandleForm`), which
    has to leave out what the `Ty` form did: the origin and mutability of a
    pointer in a receiver (`type_facts::erase_origin_arguments`).
  - A bracket's arguments are `TyArg`s until R3763, so
    `DeclaredParams::{aligned, source_argument, place_raw_origins}` take either
    form of an argument (`ApplicationArgument`).
  - Pairing the whole list with an argument view gives what pairing the two
    views did, so a rule of a call takes the list and not a view of it.
  - An error type and a declared default now have a bracket's origins put in, as
    the arguments and the result already had.
  - The package format is 377: the lists of a call's facts are types of the
    package's type section.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over the
    397 programs sampled.
  - What a call still reads as `ParamDecl`s it hands to a rule of W7.14g:
    `resolve_use_params` and the bracket's origins, `ConstraintEnvironment`,
    `SolvedTypes::of_instance`, and `DependentValues::own`.
- What R3774 (W7.14g) found, on 2026-12-29:
  - A generator constant has two lists of its parameters. Its body reads the
    one its value holds, by name, and its type's names them by position, so a
    partial application binds the first.
  - `Self` spells a lone pack element by element (`declared_application`), and
    an application that keeps the pack's visible value is another type.
  - An initializer's refinement (`refinement_admits`) was given the whole list
    at one caller and the argument view at the other, and each needs its own.
  - `==` on a `TableParams` compares one node, since a context builds each type
    once.
  - `ParamDecl` keeps the readers a lowered declaration asks, whose list W10
    ends, and the two functions `mojito-comptime` calls still make a list of
    them.
  - The package format is 378: a row holds its list's generator, an entry of the
    package's type section, without the `ParamDecl`s beside it.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over the
    397 programs sampled.
- What R3763 (W7.14e) found, on 2026-12-29:
  - The entry's test covers one file, but what a bracket binds is read by every
    rule of a call, a construction, a method, a trait, and an origin. All of
    them moved, 35 files of the checker, so no list is converted at an edge.
  - `TyArg` is left in the checker at two places. A function symbol's arguments
    are `TyArg`s because `CtValue::FuncSymbol` holds them (R3584), and
    `replace_argument_parameters` replaces a parameter expression (R3583).
  - `==` on two `PayloadTyArg`s compiles and is the wrong question: two
    attributes that differ in how they spell a parameter are one argument. The
    rules ask `kgen::param::order::same_argument`.
  - A pack's visible value has to be typed one way everywhere. Typing it by its
    slot (`TypeList[element_trait, Ts]`) at one site made `VariadicPack` differ
    from its own `Self`. `DeclaredParam::pack_argument` is the one maker.
  - Which parameters an argument reads is asked of `parameter_references`,
    which looks in the types it embeds too, where `free_parameters` did not.
  - `DeclaredParams` pairs one form of an argument, so its functions are no
    longer generic over `ApplicationArgument`.
  - The package format stays 378: a fact held `PayloadTyArg`s already.
  - `check` prints what it did over the 3,811 fixtures, and `emit-mir` over all
    2,234 programs that compile.
- What R3583 (W7.18) found, on 2026-12-29:
  - The entry was four slices. It moved what a use solves a value parameter to,
    and the solve's own files. The clauses (R3776), the compiler of an
    expression (R3777), and what applies or records one (R3778) are the rest,
    and each converts at its edge until it lands.
  - A use's types and values are one binding (`Solutions`), put in by one
    `ParameterEvaluator`, as upstream's `InferenceState` puts them. The origins
    are still put in first (R3779).
  - A value parameter was bound by name in a constructor and in a member read
    through an alias, so a method's own `mut` could take its struct's. Every
    binding is now by declaration and slot.
  - A default is typed by its parameter's declared type (`constant_as`). An
    omitted trait argument was typed by its own trait, so it named another
    instance than the same argument spelled.
  - `Origin`'s own number stayed in the spelling of an origin member's value
    (`origin._get_owned_interior[name]`), where it could name the applying
    member's binder. The origins and the values now go in together.
  - A parameterized member's own default reads the struct's arguments (`comptime
    sum[c: Int = Self.b]`), which stayed open. The outer binding goes into the
    member's list before its brackets bind, as upstream's `bind_params` does.
  - Many functions of a construction gave a `Result` only for a conversion
    between the two forms, and do not now.
  - `check` prints what it did over the 3,811 fixtures. `emit-mir` over the 397
    programs sampled changes in the two ways above alone.
- What R3776 (W7.18b) found, on 2026-12-29:
  - A clause's algebra is `mojito_dialect::kgen::constraint`. The copy in
    `mojito-types` served a lowered declaration until R3781 landed. The seam
    and the imports alone read it now.
  - A clause binds an erased parameter by its declaration and slot. A binding by
    name (`constraint_bindings`) is gone.
  - Two nodes of one meaning are not one key, so an assumption, a repeated
    conformance, and an implication compare by `order::{same, same_constraint}`.
  - A vector compares with a scalar by the mask its dunder reduces
    (`scalar::comparison_holds`). `scalar::compare` refuses one, and `where x >
    0` over a `Scalar[DType.int8]` then failed.
  - A condition's value is a `ParamKey` beside its clause, so a branch's
    assumptions convert nothing.
  - The package format is 379: a member's clauses are nodes of the package's
    dialect section (`TableClauses`).
  - `check` over the 3,811 fixtures and `emit-mir` over the 397 programs sampled
    print what they did. The library builds in the 8.9 seconds it took.
- What R3777 (W7.18c) found, on 2026-12-29:
  - A query is asked of the check's declarations where it is built
    (`Checker::get_and_fold`), as upstream's `getAndFold` asks its context.
  - What applies a callable is still over `ParamExpr` (R3778), so an operator's
    application, a display, and a reflection convert at that edge, and a
    conversion can fail, so what records one gives a `Result`.
  - The dialects' `fold_invert` took an exact literal alone, and `~X` over a
    module's `comptime X: Int` then folded to nothing. The folds of the two
    forms are compared by `scalar_folds_agree_with_the_checks`, which had left
    that one out.
  - The type of a generator constant names its parameters by declaration
    (`generator_constant`), and a trait's requirement names its own by position,
    so a member's generator is closed (`generator_type`) before the two compare.
  - A read already recorded is found by comparing the fact's `ParamExpr`, since
    two keys can be one parameter.
  - The bodies of builtins the check folds (`FoldedBody`) are keys as well, and
    the package format is 380.
  - `check` over the 3,811 fixtures and `emit-mir` over the 397 programs sampled
    print what they did.
- What R3778 (W7.18d) found, on 2026-12-29:
  - The checker's own `ParamContext` was also what an address space was built
    in, so a pointer's bracket and a `ref` clause hold a `PayloadAddressSpace`
    now.
  - A reflection is a node the `Checker` answers as an evaluation context, as
    upstream's `ParserEvaluationContext` does. A struct whose fields have not
    resolved answers nothing, so a member's query stays a node.
  - The names of a type's fields were typed by their literals once the type was
    closed. They are a list of `!kgen.string` now, as upstream types them, so an
    index that is still a parameter reads one (a probe of R272). The type of
    that constant is all that changes in `emit-mir`.
  - The walk of a parameter's operands (`kgen::param::visit`) and the walk that
    also enters the types a node embeds (`parameter_references`) are two. Which
    binders a lifted function takes depends on the first.
  - A fact is converted where it is recorded, so recording the lifted
    applications can fail, and `into_carry` and `into_handoff` give a `Result`.
  - No fact changed its type, and the package format stays 380.
  - `check` over the 3,811 fixtures prints what it did. `emit-mir` over the 397
    programs sampled differs in the type of the names alone.
- What R3584 (W7.19) found, on 2026-12-29:
  - `mojito-comptime` needed no edge to the dialects, though one is approved.
    Its classification of a parameter built types and a default that nothing
    read. The one question asked of it is whether a pack binds values, which
    the pack's spelling answers.
  - The checker still looked up the clones of the deleted discovery rounds,
    named by `mojito_symbol::symbol::mangle`. No phase writes such a name, and
    no lookup was reached over 3,811 checked fixtures, so the lookups are gone.
    `specialization_template` still had readers, which R3784 ended.
  - The checker's one `FuncSymbolRef` was the fact `callable_defaults`, which
    R3585 ended.
  - A package holds a module's values as nodes of its dialect section, and the
    package format is 381.
  - `check` over the 3,811 fixtures and `emit-mir` over the 397 programs
    sampled print what they did.
- What R3585 (W7.20) found, on 2026-12-29:
  - The slice's stop condition was not its own. `Seam` and each `import_*` still
    had callers that R3762, R3761, and R3766 own, so the end is W7.20e.
  - Three causes had no entry: the parts of a lowered declaration that are no
    `Ty` (W7.20b), the closed types the dialects' own folds spell (W7.20c), and
    the two files of `mojito-comptime` that name a `Ty` (W7.20d).
  - A position's Rust forms (`IndexAttr`, `LaneMask`) and the call's
    `CallParamArg` were each a copy of an attribute the op holds, so they are
    gone.
  - A function lifted from an expression declares each parameter with its
    `where` clauses, so its list is taken from the scope's (`ParamList::filtered`)
    and not built a parameter at a time.
  - `mojito-hir` has no edge to the dialects, so it names an op's position by
    `mojito_checked::checked::GepIndex`.
  - The package format is 382.
  - `check` over the 3,811 fixtures, `emit-mir` over the 397 programs sampled,
    and `run` over 854 print what they did.
- What R3762 (W7.14d) found, on 2026-12-29:
  - A handle belongs to one context, and a package's declarations are shared by
    every context. So a declaration keeps the facts no context owns, and its
    types are beside it: in a `DeclaredFunction`, `DeclaredStruct`, or
    `DeclaredTrait` as a program is lowered, and in a package's
    `DeclarationForms`, which the reader's context decodes.
  - The type of a closure's receiver depends on what its storage's type does,
    which the emitter asked of a copy of `TypeDeclInfo` over `Ty`s. It now builds
    a module of the declared structs and traits, asks `TypeDeclInfo`, and erases
    the module. The copies had no other caller, so they are gone, as are
    `CheckedConst`'s conversion and evaluated defaults, which are
    `ArgDefaultPayload`s.
  - The check compares a package's rows with its forms by handle, so `join`
    imports nothing, which R3761 had listed.
  - `Ty` is still named once outside a `ParamDecl` or a `RefTy`, to key the
    dispatch symbol of `Copyable`'s `__init__` (R3781).
  - The package format is 383.
  - `declare` over `closures` takes 41 ms and not 1.4 in a debug build, and
    `emit` 7 and not 51: the first to ask loads the package's ops. The front end
    takes 180 ms and took 179.
  - `run` and `emit-mir` over 19 fixtures of closures, defaults, collectors, and
    associated types print what they did.
- What R3781 (W7.20b) found, on 2026-12-29:
  - What a lowered declaration kept without a context is its names,
    conventions, markers, and rows. Its parameter list, clauses, members'
    values, and receiver's type are beside its types, so a package's record
    holds none of them twice.
  - A receiver has one type, as upstream's argument 0 does. `receiver_ref` was
    a second one, and is now that type with a `ReceiverPassing` beside it.
  - The emitter read a callee's binders from the declaration table, and asks the
    callee's op now, as upstream's emitter does.
  - A storage's list, its members, and its body were moved to its own binders by
    two rules, one over `ParamDecl`s. One policy of the dialects' replacer does
    both.
  - The package's `Ty` section still holds 32 KB. All of it is the `TableType`s
    of the checker's residue, so it goes with R3761. The debug library's package
    is 4.23 MB and was 4.57, and its format is 384.
  - `run` and `emit-mir` over 81 fixtures print what they did, in the time they
    took.
- What R3782 (W7.20c) found, on 2026-12-29:
  - Other sites imported a type with no `closed_type`: the verifiers of `hlcf`,
    `kgen`, `pop`, and `mojito` ops, `type_of`, and three passes. A test that a type
    is `Bool` asks `is_struct`, and imports nothing.
  - `mojito_dialect::named_types` holds the types a rule names. `AstType::int`
    and its kin call it, so the check and the dialects build one form.
  - The folds the dialects share with a `ParamExpr` gave a `CtValue`
    (`fold_int_literal`, `CtLane::from_value`, `KgenTarget::field`). They give
    an `ExactNumber`, a `CtLane`, and a `TargetField`, and the check's copy
    alone makes a `CtValue`.
  - A reflected name read the values a struct's symbol bakes, and no phase
    writes such a symbol any more, so that is gone.
  - `run` and `emit-mir` over 42 fixtures and `check` over 114 refused ones
    print what they did.
- What R3783 (W7.20d) found, on 2026-12-29:
  - The check spelled a type as syntax by the same rule at four sites, each over
    a `Ty` made for it. `mojito_dialect::source_expr` spells the handle for them
    all, so `mojito_types::ct::source_expr` and `CtValue::materialize` are gone.
  - `mojito_types::types::mlir_type_named` had two callers in the checker beside
    `mojito-comptime`. They ask `AstType::mlir_named`, and it is gone.
  - `mojito-comptime` has edges to `mojito-dialect` and `pliron`. It keeps the
    one to `mojito-types` for `ScalarKind`, `conformance::refines`, and
    `TYPE_OF_ALL_TYPES`, none of them of the lattice.
  - The 207 parameters the library's structs and aliases declare read as they
    did. `check` over the 3,811 fixtures and `emit-mir` over the 397 programs
    sampled print what they did.
- What R3761 (W7.14c) found, on 2026-12-29:
  - `TableType::ty()` had 174 readers. Most asked a rule that the dialects
    already had over a handle, so they lost a conversion each way and nothing
    took its place.
  - Five rules had only their `Ty` form in reach of the check: which C type a
    host call's argument fits, an intrinsic's signature, an inflated function's
    name, a cast's pointer once its mutability settles, and the type a pack's
    element materializes to. The first four are asked of the dialects' form,
    which the verifiers and the passes read, and the last moved to the checker,
    its one caller. The `Ty` forms are gone.
  - A handle has no `==`, since two are equal only in their context. What compared
    rows by a derived `==` asks a method with the context (`MethodSig::is_same`).
  - A row could fail to be made, for a type with no node. None can now, and 18 of
    the checker's functions return no `Result` for it.
  - No file of the checker names `Ty` outside its tests. It still asks `Seam` for
    the origins of a transfer effect, an access contract, and a view result
    (R3766), one of which carries a `Ty`, so `Seam` ends with those (R3784).
  - The package's `Ty` section holds 181 bytes, and held 32 KB. The release
    library's package is 4.20 MB and was 4.23, and its format is 385.
  - `check` over the 3,811 fixtures and `emit-mir` over the 397 programs
    sampled print what they did.
- What R3766 found, on 2026-12-29:
  - Origins by argument slot are numbered two ways. An access contract's
    `*[0,k]` is the signature's own implicit origin `k`, as upstream's is. A view
    result and an effect name an argument by its position, the receiver at 0 and
    regular argument `i` at `i + 1`, since the receiver and a register argument
    may have no implicit origin (`origins::{argument_slot, slot_argument}`).
  - The package held a view result too, not only the access contract and the
    effects.
  - An effect could not hold a node in the lowered part of a declaration's
    record, which is decoded once per process and belongs to no context. The two
    kinds are the checker's own now (`checker/effects.rs`), in the residue, by
    the index of their function.
  - `SigOrigin::Carried` was no origin but the type a body stores
    (`TransferSource::Stored`).
  - Upstream has neither a view result nor an effect beside a signature. R3785
    ends the first, and R3589 ended the second.
  - `Seam` keeps the three callers R3784 lists. The package's `Ty` section has no
    entry, and the format is 386.
  - `check` over the 3,846 fixtures and `emit-mir` over the 558 programs sampled
    print what they did.
- What R3784 (W7.20e) found, on 2026-12-29:
  - Tests were nearly all that still imported a node. A test that compared an
    import with the check's form had nothing left to compare. A test that needed
    a sample builds it with the dialects' constructors or reads it from dialect
    text.
  - The names `mojito_symbol::symbol::mangle` gave a specialization were written
    by no phase. A clone's name is `mojito_dialect::mangling`'s, so the 17
    callers of `specialization_template` got back the name they gave, and the
    pair is gone with them.
  - A key has one form that production reads,
    `mojito_dialect::mangling::HandleForm`. `KeyForm` stays a trait, since
    `mojito-symbol` is below the dialects.
  - The table of what a package's type section has decoded belongs to
    `dialect::bytecode` now, beside its one reader. The format is 387.
  - `check` over the 3,811 fixtures and `emit-mir` over the 397 programs sampled
    print what they did, but for two diagnostics. A constructor's origin mismatch
    printed the number of the place it found (`origin_of(#368)`) and now names it
    (`origin_of(x)`), as the check's printer does everywhere else.
- What R3586 (W7.21) found, on 2026-12-29:
  - Nothing read the lattice, but its crate also held names, tables, and numbers
    that every phase reads. Each went to the lowest crate that has a use for it,
    and no crate gained an edge. A binding's owner (`OwnerId`) is
    `mojito-common`'s, since a package's encoding numbers it. A symbol
    reference is `mojito-symbol`'s, and the target a layout query asks
    is `mojito-native-core`'s. The rest is the dialects': the tables of `pop`
    ops, LLVM intrinsics, and C callees, the scalar arithmetic, a binder's
    identity, and the names the library's declarations are known by.
  - The old constructors had tests of 14 identities over parameter expressions
    that no test of the dialects asked, and six of origins. They are asked of
    `kgen::param` and `lit::origin` now. The rest were pinned already by the
    dialects' own tests or by a fixture.
  - Two roadmap entries blamed the deleted types for faults that are gone:
    R2938, an instance's implicit origin binder printed twice, and R3341, a
    compile-time `String` at `-O0`. Every probe of both prints what the pin
    does, before this change as after it.
  - The workspace is some 26,000 lines shorter, and the package format stays 387.
  - `check`, `own`, or `run` over 1,906 fixtures prints what it did.
- What R3587 (W7.22) found, on 2026-12-29:
  - Upstream has no `ParamExprAttr`. The interface is `ParameterAttr`
    (`KGENAttrInterfaces.td`), and a slot that takes any expression is a
    `TypedAttr`.
  - A class is a plain Pliron attribute that holds its fields and its type. Only
    the handle is uniqued: `ParamKey` is a `Copy` newtype over Pliron's
    `Uniqued<AttrObj>`, so a class needs no storage of its own.
  - An op's slot holds the class's attribute, not the handle. `ParamKey::held`
    reads one back.
  - A variant is not a class. `Constant` hides 28 kinds of value, and `Op` some
    50 operators of which many are classes upstream. Ten entries split the rest
    (W7.22b to W7.22k).
  - A reference to a parameter is the one leaf with a rule: it names a
    declaration and a parameter. `verify-parameters` runs each nested
    expression's own verifier, which Pliron runs for an op's direct attributes
    alone.
  - The order of a commutative operator's operands stays Mojito's own, a number
    per kind. Upstream's `ParameterAttr::compare` compares classes, and is R3709.
  - The text changes, for the first time in W7. A class is spelled by its name
    wherever it stands, so the artifact is version 8.0 and the package format is
    388.
  - `run` over 230 fixtures prints what it did, and `emit-mir` over 38 prints
    what it did once the old text is respelled. A debug build takes about 5%
    longer to check, elaborate, and run a program, and its memory does not move.
- What R3786 (W7.22b) found, on 2026-12-29:
  - A `Select` was an element read of a list written out. It is a
    `ParamListGetAttr` over that list, and an open list of types is a
    `ParamListAttr`, where it was a tabulation of a `Select`.
  - A length had two nodes, a query and an application of a builtin function. It
    is `ParamListSizeAttr` alone.
  - `conforms_to` over a list is the proposition over a type with a list for its
    subject, as upstream's `TypeConformsToTraitAttr` takes one, so three
    questions are gaps and not four (R3797).
  - A constant list stays a `Tuple` constant, typed by its elements' types, until
    R3794 (landed 2026-12-31). A verifier that asks for a list accepts both forms.
  - Upstream types a size, a count, and an index `index` (R3798) and holds a
    generator in a tabulation (R3799).
  - The artifact is version 9.0 and the package format is 389.
  - `run` over 633 fixtures prints what it did, and `emit-mir` over five that
    build every kind of list prints what it did once the old text is respelled.
- What R3787 (W7.22c) found, on 2026-12-29:
  - An application named its callee by a string. Upstream's first operand is the
    callee's symbol, whose type `apply` is checked against, so the symbol is typed
    as the function the arguments and the result give. A callee's compile-time
    parameters are still listed among the operands (R3801).
  - `kgen.get_sizeof`, `kgen.get_alignof`, and `kgen.current_target` were
    applications of functions nothing declares. They are the opcodes upstream has.
  - `rebind` and `get_env` listed their result type as an operand. The attribute's
    own type says it. `SimdSplat`, `Cast`, `VariadicToArray`, and the literal
    conversions still list theirs, which R3788 settles with their classes.
  - The rule that operands share one type found one site: an integer literal
    beside a machine integer in an operator with no algebra, such as
    `mask_size // 2`. The constructor converts the literal.
  - `string_address` is typed as the library's `Pointer` struct, where upstream's
    is a `!kgen.pointer`. The verifier accepts both.
  - The artifact is version 10.0 and the package format is 390.
  - `run` over the 3,867 fixtures prints what it did, and `emit-mir` over one that
    builds operators and applications prints what it did once the old text is
    respelled.
- What R3788 (W7.22d) found, on 2026-12-29:
  - The slice was larger than one session: 23 classes and several merges. Fifteen
    landed. The classes over literals are R3802, the opcodes to merge R3803, and `**`
    R3804. `and` and `or` over parameters leave `ParamOp` with R2070.
  - `StringConcat` is `#pop.string_concat`, which the library spells, and not the
    `str_concat` opcode of `POC`.
  - Refolding matched on an operator, so an operation in a class of its own would
    have stayed unfolded once its operands closed, and unification would have
    stopped at it. `OperationAttr` gives both what they read.
  - A cast's type was an operand, and a walk over operands read the parameters in
    it. Seven walks now ask for the given type (`ParamKey::given_type`), and so see
    the type of a `rebind` and a `get_env` too, which R3787 had taken out of the
    operands.
  - The canonical order does not move: each class sorts where its opcode did.
    Upstream's order is R3709.
  - No fixture reached the new verifiers with a type they refuse, in the smoke
    suites or in 345 programs run with a debug build, which verifies each pass.
  - The artifact is version 11.0 and the package format is 391.
  - `run` over the 3,624 fixtures of `assets/ok`, `runtime_error`, and
    `type_error` prints what it did.
- What R3802 (W7.22l) found, on 2026-12-29:
  - An operator over an open literal's struct (`-v` over `v: IntLiteral[_]`) was an
    opcode too, and its type was its operand's, so `Box[-v]` was `Box[4]` for `4`.
    The check now applies the literal's dunder, whose type is right, and a value of
    a literal type with a closed `value` is that literal
    (`struct_value::struct_value`).
  - The six comparisons are six predicates. Upstream's do not swap, so `a > b`
    proves no `b < a`, where Mojito's four opcodes did.
  - `getSub` makes a sum of a signed dtype alone. A `UInt` difference is an atom,
    and `struct.extract` and `struct.create` map it as they map a sum's terms.
  - Upstream makes such a sum over every signed dtype, and Mojito over `Int`
    alone (R3805).
  - The fold of a negative shift is `0`, as a zero divisor's is.
  - `run` over the 3,799 fixtures of `assets/ok`, `runtime_error`, `type_error`,
    `ownership_ok`, and `ownership_error` prints what it did.
  - The artifact is version 12.0 and the package format is 392.
- What R3803 (W7.22m) found, on 2026-12-29:
  - The type of the operands tells the two comparisons apart: over storages it is
    the mask of the lanes, and over anything else a `Bool`.
  - `ParamOp::BitXor` took `BoolXor`'s place in the canonical order. No operator
    over integers stands between the two places, so no order moved but that of
    one-lane masks.
  - One lane's `!=` is an exclusive-or in the `Bool` domain, so the `Bool` made of
    it is the negation of the one made of its `==`, as the pin has it.
  - A struct value alone keeps the call it folded from, and that `Bool` is none:
    `where d.is_floating_point()` showed its folded body. The negated operand is
    now spelled as the negation of the call, and `boolean::construction_spelling`
    reads the call back. Upstream's `SugarAttr` needs no such rule (R3806).
  - `&`, `|`, and `^` over more than one lane are neither flattened nor ordered,
    so the pin takes `~v.ne(w)` for `v.eq(w)` and Mojito does not (R3807).
  - `run` over the 3,802 fixtures of `assets/ok`, `runtime_error`, `type_error`,
    `ownership_ok`, and `ownership_error` prints what it did. Eight of them caught
    the lost spelling, which no suite pinned.
  - The artifact is version 13.0 and the package format is 393.
- What R3804 (W7.22n) found, on 2026-12-29:
  - The checker already applied the dunder to open operands. An opcode came from
    three places alone: a converted `SIMDLength` operand, closed operands, and
    the emitter's thunks. The first two now apply the dunder, and the third
    already had a route for a call.
  - The pin keeps the call over closed operands as written, so `Buf[Int(3) ** 2]`
    is not `Buf[9]`. Mojito folded it.
  - `floor_div_s` and `mod` stay, over an `index` or a storage, where a builtin
    body holds them. `SIMDLength.__floordiv__` is one, over `index.floordivs`,
    and the bundled struct had left it out.
  - Upstream's `foldCast` and `foldSIMDSplat` give back an operand that is of the
    result's type. Without them `Int(w)` in an operator was not the lane count
    `w` converts to, so `Buf[2 * w]` was not `Buf[2 * Int(w)]`.
  - `check` and `run` over 3,850 fixtures print what they did.
  - The artifact is version 14.0 and the package format is 394.
- What R3789 (W7.22e) found, on 2026-12-30:
  - Seven variants became 14 classes: `TypeParamAttr`, `BindParamsAttr`,
    `TypeConformsToTraitAttr`, and seven reflection queries in `kgen`,
    `LITStructAttr` and `StructExtractAttr` in `lit`, and `TypeIsTrivialAttr` and
    `UnqualifiedTypeNameAttr` in `mojito`, the two with no class upstream.
  - A field count needs no class. It is upstream's `ParamListSizeAttr` over
    `StructFieldTypesAttr`.
  - A type's member did not land with them. Upstream's names the trait that declares
    it, which rejects programs Mojito accepts, so it is R3808.
  - The three queries whose answer is a list or a type hold their type, as
    upstream's do. The plan gave each a fixed one, but a list of names is also read
    at its `Array`, and a list of types at a trait's.
  - The name of a field, the flag of a type's name, and the trait of a conformance
    are expressions, as upstream's are, where the variants held Rust values. The
    checker still gives constants alone (R3811).
  - `verify-parameters` reads a struct value and a field's read as uses of the
    struct's declaration, as `LITStructAttr::verifySymbolUses` does. No site broke
    the rule.
  - `run` over the 3,853 fixtures of `assets/ok`, `extensions`, `runtime_error`,
    `type_error`, `ownership_ok`, and `ownership_error` prints what it did, and the
    old `emit-mir` of 436 of them, respelled, is the new one byte for byte.
  - The artifact is version 15.0 and the package format is 395.
- What R3808 (W7.22o) found, on 2026-12-30:
  - A `kgen.call_param`'s callee and a parameter's `T.K` are one class,
    `GetWitnessAttr`, whose subject is a parameter. A callee's subject was a bare
    type.
  - Of the bound's traits and their bases that declare a member, the pin names the
    last by module path and then name, whatever the order of the bound. So a trait
    that refines `P` and declares `K` again names its own `K` only if it sorts after
    `P`.
  - A substitution keeps the trait the read named. Picking again at the new type
    would accept what the pin rejects.
  - A member with parameters is `BindParamsAttr` over the witness, so the
    elaborator answers `T.get` with a constant generator and the binding folds.
  - `verify-parameters` checks that the trait is declared. That it declares the
    member waits for the aliases of `lit.trait_decl` (R759).
  - A member's type, `ParamTypeBody::Assoc`, still names no trait (R3813). Two
    declarations of one member are not merged (R3814).
  - `check` over 3,917 fixtures prints what it did.
  - The artifact is version 16.0 and the package format is 396.
- What R3790 (W7.22f) found, on 2026-12-30:
  - The payload had 17 kinds. Ten are `lit` classes, the untracked origin being the
    union of nothing, as upstream's is. Four have no upstream class and are the
    `mojito` dialect's: a local's origin (R3832), a bound receiver's (R3767), and
    the two of R3157. An origin parameter is `ParamDeclRefAttr` and an unbound
    origin `UnknownAttr`, as any parameter's are.
  - An origin argument of a function was a node that held the origin and a type. It is
    now what upstream's is, a constant of the struct `Origin`, whose type holds the
    origin (`value::origin_value`).
  - `ParameterReplacer` has one hook where it had one for origins and one for the
    rest, so each rule for values alone asks `ParamKey::is_origin` first. The walks
    that ask what a body reads skip origins too.
  - A union of nothing used to be kept apart from the untracked origin, and it stood for
    "no argument lends a place here". That answer is now an `Option`
    (`origins/subst.rs`), since the two are one attribute.
  - The verifiers refuse what no constructor builds. The library and the corpus
    broke no rule, and four samples of the unit tests did.
  - The evaluator still binds origins in a map of its own, which goes when a struct
    type's argument is one attribute (R3834). An interior's name is still a
    `StringLiteral` (R3833), and a union keeps members upstream's absorbs (R3835).
  - `check` over 3,934 files and `run` over 854 print what they did.
  - The artifact is version 24.0 and the package format is 404.
- What R3791 (W7.22g) found, on 2026-12-30:
  - Seven places held a value: `Struct`, `Tuple`, `List`, `PopArray`, `Variant`, a
    frozen pointer's slot, and `StoreToMem`. Each now holds a `ParamKey`.
  - A held value had no type of its own, so `value::nested` types it by its value
    (`type_of`), where upstream keeps the type it was given. The two differ for a type
    in a list bound by a trait, for a generic struct's value, and for a lane of a
    folded struct. R3074 types a list's elements, and R3794 the rest (both landed 2026-12-31).
  - The replacer still rebuilds a held constant from its value, and never folds it as a
    parameter (`Replacing::nested`). It is one walk since R3795 (2026-12-31).
  - No constructor held anything but a constant, and the verifier found no site to fix.
  - `run` over 3,890 fixtures prints what it did. The artifacts of 16 differ only in how
    a held constant is spelled, and each runs from its artifact.
  - `check` and `run` take the time they did, within the noise. An artifact's text grows
    by 5 to 15 percent, and the `std` package by 1.6 KB.
  - The artifact is version 27.0 and the package format is 409.
- What R3792 (W7.22h) found, on 2026-12-31:
  - The work is four slices, not one, and this was the first: a fold reads and gives
    typed constants. R3847, R3848, and R3849 are the others.
  - A fold gives its result the type its value has alone, and the caller types it for its
    place, where upstream's fold gives the type at once. An `Int` in `!kgen.simd` storage
    and one typed `Int` therefore still fold alike.
  - Dozens of places asked whether an attribute is a constant by asking for its value. A
    scalar with a class of its own has no `PayloadValue`, so each would have answered
    "no" with nothing failing to compile. They now ask `ParamKey::is_constant`, upstream's
    `isConstant`. About 70 more ask it by matching the value against `None`
    (R3848).
  - Upstream types `#kgen.simd` at `!kgen.simd` alone and wraps it in a `#lit.struct` for
    an `Int`. Mojito does not yet (R3857).
  - `run` over 600 fixtures, `own` over 1,584 that are refused, and `emit-mir` over 200
    print what they did. The formats stay at 27.0 and 409.
- What R3847 (W7.22p) found, on 2026-12-31:
  - The work is two slices. The checker's own carriers are W7.22s (R3850).
  - Each site keeps the type it gave before. A value once typed by itself on arrival is
    now typed so where it is made (`value::{nested, self_typed}`), and any other keeps the
    type of its attribute.
  - A replacement answers for a constant with a constant
    (`ParameterReplacer::try_replace_constant`), and its walk still rebuilds one from its
    parts. A changed one is typed by its value alone, where upstream's keeps a declared
    type (one walk since R3795, 2026-12-31).
  - Two rules ask about the value and not the attribute, since one value has several
    types here: a price counts it once in a scope, and `==` over two closed operands
    compares it. Upstream has one attribute for each.
  - The display of a `DType` was keyed on the bare value. It is now `display::Held`'s,
    the one display of a constant shown as its value.
  - A constraint's operand was the one stored form with no type. It is typed by its value
    alone, so a clause over an `Int` and one over its storage are one clause.
  - `run` over 600 fixtures and `own` over 1,584 that are refused print what they did.
    `emit-mir` over 200 differs only in an operand's spelling.
  - The artifact is version 28.0 and the package format is 410.
- What R3850 (W7.22s) found, on 2026-12-31:
  - The checker also typed a constant again wherever it read one, by its value alone.
    It now keeps the type it has, as upstream's `TypedAttr` does.
  - Three shapes no fixture spelled change with that, each to what the pin does. A
    `!kgen.scalar<ui8>` constant is no longer a `UInt8` parameter's argument, a widened
    trait constant is named by its declared type, and a specialization (`tw[4]`) solves
    the result type of the function type it binds.
  - `Checker::constant_value_ty` still types a tuple and a list by a rule of its own,
    since each listed a type per element, which R3074 ended. A function symbol
    had no signature, which R3073 gave it.
  - A match that took "no value" for an expression now asks `is_constant` first in the
    checker, which R3848 needs.
  - `own` over 3,919 fixtures, `run` over 600, and `emit-mir` over 250 print what they
    did. The formats stay at 28.0 and 410.
- What R3848 (W7.22q) found, on 2026-12-31:
  - One function picks the class from the type (`kgen::param::integer::builtin`,
    called by `value::constant`), so no site can build the old form.
  - `ParamKey::value` answers `None` for the three. A reader asks `as_scalar`,
    `as_vector`, or `is_constant`. A replacer that took "no value" for an expression
    would have called itself without end.
  - Every Pliron `IntegerAttr` on an op is now a `ParameterAttr`, as upstream's is. One
    of another width is a constant whose value no reader has.
  - Such a constant keeps its type, where an `i1` was typed as a `Bool` again. Six
    shapes that were refused therefore run, each as at the pin: an `i1` written as the
    argument of an `i1` or a `Bool` parameter
    (`assets/ok/mlir_i1_constant_parameter.mojo`). R3852 is the named one.
  - An `Int` and an `index` of one number are two prices and two values, as upstream's
    two attributes are. No inlining changed.
  - The positions ops hold are still `i64` attributes (R3853).
  - `own` over 3,922 fixtures and `run` over 600 print what they did, and `emit-mir`
    over 250 differs only in how the three are spelled.
  - The artifact is version 29.0 and the package format is 411.
- What R3849 (W7.22r) found, on 2026-12-31:
  - One function picks the class from the type (`SIMDAttr::get`): R3848's integer
    attributes at `index`, `i1`, and `ui8`, and `SIMDAttr` at any other. `value::constant`
    no longer asks, since a `PayloadValue` is no lane.
  - Upstream's verifier reached two sites, an `Int` zero built for a `UInt` and a zero
    retyped at an open `T`. `Constant::retyped` was no third.
  - A one-lane `bool` constant is a `Bool`, a `SIMD[DType.bool, 1]`, or the storage of
    either, and only its type says which, where the variant did. Seven readers had to ask
    it: the infix fold, a conversion to a declared type, the emitter's constant, the
    display of a `not`, an argument's `Bool`, a field's read, and a value's source.
  - A price keys a lane constant by its values and not its type, as it did.
  - A scalar constant carries no `mojito.const_form` (R3093).
  - Upstream types `#kgen.simd` at `!kgen.simd` alone. Here the library's `SIMD` and
    `Bool` type it too, until such a constant is a struct around its lanes (R3857).
  - The reflected name of a struct with a one-lane `bool` vector argument changes from
    `M[True : SIMD[DType.bool, 1]]` to the pin's `M[True]`. `own` over 3,924 fixtures,
    `run` over 600, and `emit-mir` over 250 print what they did, the last but for the
    constants' text.
  - The artifact is version 30.0 and the package format is 412.
- What R3793 (W7.22i) found, on 2026-12-31:
  - Ten variants became seven classes. `None`, a dtype, a target, and a deferred
    attribute are `kgen`'s, under upstream's names, and the two exact numbers are
    `pop`'s. One trait, `LeafConstant`, states what tells each from another.
  - Upstream has no attribute for a library literal: `handleIntFPStringLiteral`
    (`ExprNodes.cpp`) makes a fieldless `#lit.struct` whose type holds the number.
    So `3` is a `Struct` of no field at `IntLiteral[3]`, and `ParamKey::as_literal`
    reads the type. A reader of `Struct` asks it first.
  - Such a constant is never rebuilt from its value, which holds no number.
    `ParamKey::owned` keeps it as itself.
  - `mojito.string` stands in for MLIR's `StringAttr`, since Pliron's has no type. One
    typed `String` stands for a `#lit.struct` of its fields until R3859.
  - `None` at the library's `NoneType` is the struct of its one field, `_value`.
  - The price of a literal is its number or its text. Keyed by its value alone, every
    integer literal was one price, and one fixture (`std_numerics_fputils.mojo`)
    inlined differently.
  - A deferred attribute is still its text (R3854).
  - `own` over 3,967 fixtures, `run` over 600, and `run` over the 2,883 programs in the
    Rust tests print what they did, and `emit-mir` over 250 differs only in how these
    constants are spelled.
  - The artifact is version 31.0 and the package format is 413.
- What R3074 (before W7.22j) found, on 2026-12-31:
  - Upstream has no attribute typed as a compile-time tuple or list of the library.
    What Mojito typed one type per element is a `ParamListAttr`, whose type is one
    `!kgen.param_list<T>`, or the storage of a `!kgen.struct<(…)>`. `[1, 2]` was an
    `Array[Int, 2]` already.
  - The verifier's rule was put in place first: each element of a constant list has
    the list's type, and each field of a constant storage its field's. A join asks one
    type of its lists, as `ParamListConcatAttr::getChecked` does.
  - The names of a struct's fields were `StringLiteral`s, each of a type of its own.
    They are `!kgen.string`s, the type the query has over a parameter.
  - A call that forwards packs of two traits retypes each to the callee's list
    (`Checker::concatenated_packs`), by the `rebind` upstream's `UpcastAttr` is.
  - A pack among a struct's arguments keeps `!kgen.param_list<!kgen.type>`. Every
    builder of a struct application must convert it at once (R3856).
  - `own` over the corpus, `run` over 600 fixtures, and `run` over the 2,883 programs
    in the Rust tests print what they did, and
    `emit-mir` over 125 differs only in these types.
  - The artifact is version 32.0 and the package format is 414.
- What R3794 (W7.22j) found, on 2026-12-31:
  - A `Tuple` was two things, and its type said which. One of a parameter list is a
    `ParamListAttr`, which now holds a constant list and an open one, and one of a
    `!kgen.struct` a `StructAttr`. An array is a `pop.array`, as upstream's is.
  - A constant struct and an open one are one class too, `LITStructAttr`. It is a
    constant when it has no `spelling`, the text an open one is named by.
  - A part keeps the type it was given, so a generic struct's constant names its
    arguments, where it was typed by the struct's bare name.
  - `ParamNodeAttr`'s rule, that a constant holds constants, is now a rule of each
    class's verifier, with the type of each part. `verify-parameters` holds a constant
    struct to the fields its declaration has, as `LITStructAttr::verifySymbolUses`
    does. No program broke either.
  - A list of names read at an `Array` is the frozen array, so nothing reached the
    display the elaborator built of one, and that code is gone.
  - Three gaps are left: lanes typed as the library's struct (R3857), a `Tuple` that is
    its bare storage until it is read as one (R3858), and a `String` that is its text
    (R3859).
  - The corpus did not show what the unit tests did: how an `Origin`, a tuple, and a
    literal print in a diagnostic, and that a constant list of types is no metatype.
  - `own` over 3,967 fixtures, `run` over 600, and `run` over the 2,883 programs in the
    Rust tests print what they did, as do 118 fixtures and probes natively. `emit-mir`
    over 250 differs in how these constants are spelled and in the display's bodies,
    which are gone.
  - The artifact is version 33.0 and the package format is 415.
- What R3795 (W7.22k) found, on 2026-12-31:
  - A closed type and an open one are one class, `kgen.type`, and so is a trait, which
    holds the `!lit.trait` type. A reader that asked for the class to find an open type
    now finds a closed one too, so each asks `open_type`, `closed_type`, or `as_type`.
  - The attribute that names a call's callee was already upstream's
    `#kgen.func.symbol`, so a constant function and a callee are one class. Its verifier
    refuses a type that is no function's, which three verifier cases had.
  - A generator computes its type from its body and its parameters, as upstream's does,
    where it stored it.
  - A pointer was one variant, and is upstream's two classes: into memory
    (`interp.memref`), and an address (`interp.pointer`). A removed argument is
    `#interp.uninitmem`, as `RemoveUnusedParams.cpp` spells it. Upstream's checks no
    type, so the rule against the type `_` is gone.
  - No method replaces a constant apart from any other parameter. A constant op's type
    is still no read of the parameters in it, which `parameter_reads` now says itself.
  - The order of a commutative operator's operands did not move. R3709 owns it. In 18
    probes the pin's diagnostics print the operands as they are written, so the order
    shows only in stored text.
  - Two of upstream's rules break programs here: a function's symbol is no constant when
    its type names a parameter (R3860), and a generator never is one (R3861). Two parts
    are left out: a type's second type (R3862), and memory as blobs of bytes (R3863).
  - The corpus sweep missed one of the readers above, and a unit test of `type_facts`
    caught it.
  - `own` and `run` over the corpus print what they did, 4,004 commands, as do 111
    fixtures natively, 195 through an artifact, and 1,442 programs in the Rust tests.
  - The artifact is version 35.0 and the package format is 417.
- What R3588 (W8.1) found, on 2026-12-30:
  - No inferred effect is needed. Each loan a call installs is in the
    destination's type already, or it is wrong, so W8.2 deletes the replay and
    builds nothing.
  - Upstream takes a call's origins from the type of each argument, the callee's
    declared access sets, and its captures (`OperationEffects::analyzeCallOp`,
    `OriginTrackable.cpp`). It reads no callee body and records nothing on the
    destination of a store. A later use of the destination uses the origins its
    own type names. A store whose loan that type cannot name is a type error at
    the store.
  - A trial build had the replay, the second round, and the packages' effect
    records switched off. Over 4,078 files `own` differed for two, and over about
    700 runnable fixtures `run` differed for none. The two are the programs R49
    and R167 pin, which then print `1`, as at the pin. A third build, with
    `check_outward_store` off too, differed for the same two.
  - The callables with an effect. The corpus counts are per file, so a name in
    two files counts twice.

    | Effect | Library | Corpus |
    |---|---|---|
    | Transfer | 35 | 88, in 55 files |
    | Call-through | 30 | 214, in 102 files |

  - The 117 loans that calls of the corpus install, in 65 files, against the type
    of the destination:

    | Is the loan in the destination's type? | Loans | What they are |
    |---|---|---|
    | Yes, the same origin | 31 | `List[Pointer[Int, origin_of(a)]]` |
    | Yes, at an interior of the same variable | 25 | The type says `xs["element"]` and the effect says `xs`. |
    | No: a parameter's own place | 55 | `result.append(value^)` over `value: T`, whose type says `T`. This is the cause of R49 and R167. |
    | No: the place an element was read from | 6 | `b.append(a[0])` over `List[Int]`, whose value carries no loan. This is R3420. |

  - The pin's answer to each shape. Each program stores a pointer, prints, and
    reads the pointer back through the destination. "Agrees" means that Mojito
    does what the pin does, with the replay and without it.

    | Shape | Pin | Mojito |
    |---|---|---|
    | Destination and source name one origin (`Bag[o]`, `Pointer[_, o]`) | runs | agrees |
    | The stored type is the struct's `T`, a `def`'s own `T`, a rebound `T`, or a trait's member | runs | agrees |
    | A call through a `thin` parameter, one level and two, or a struct's `__call__` | runs | agrees |
    | A call through a run-time closure bound over `T`, or with an origin parameter of its own | runs | agrees |
    | The same bound over the caller's origin parameter (`F: def(mut Bag[o])`) | runs | refused, for its contract (R3839) |
    | A closure writes a captured destination, or an outer function's `mut` argument | runs | agrees |
    | `+=` that stores, a variadic source, a generic field, a copy through a local list | runs | agrees |
    | The source is one of two pointers over `o`, or a field that holds a loan | runs | agrees |
    | The destination comes from a call, a move, a copy, a late assignment, or a list of lists | runs | agrees |
    | The source has no origin in the signature | refused at the store | agrees |
    | The source is a local of a callee that takes `mut bag: Bag[o]` | refused at the call | agrees |
    | The source moves while the destination lives, or grows under a destination over its interior | refused | agrees |
    | An element is read out of a list, then the list grows (R3420) | runs | refused, and runs without the replay |
    | `T` moves into a local list (R49, R167) | runs | refused, and runs without the replay |

  - `call_actual` finds no actual for a union or a projection of an argument, and
    no loan is lost by it. The pin runs a store into `Bag[origin_of(p, q)]` from
    either pointer, and into `Bag[origin_of(pair.first)]` from `pair.first`, since
    the type names the origin. Mojito cannot spell either signature (R1299,
    R2462). A destination over a union that a caller names runs as at the pin.
  - The five programs that need a second round have no transfer effect. Each reads
    a call-through effect before its callee is checked. They are still the only
    five, of 2,197. The library's second round comes from `List.append`,
    `Dict._append_new`, and `Dict.__setitem__`.
  - The library's second round hid a wrong answer. A body's `comptime` integer
    stayed in the module's table, and checked in one round the library failed to
    pack over nine such names. A body's integer is now in its scope alone, and
    the library packs when it is checked in one round without the replay (R3838).
  - Two loans a type names are not lent: an interior named by the type of an
    element read out of a list (R93), and the origin of a call's result that no
    argument lent (R2461). The replay supplies neither.
  - R87, R122, R125, and R126 ran as at the pin already, with the replay and
    without it, and are closed.
- What R3589 (W8.2 and W8.3) found, on 2026-12-30:
  - One loan was missing, and the replay had hidden it. The iterator of a `for`
    loop took no loan on an interior its type names, so growing a list inside a
    loop over a span of it was refused only when the loop variable was what the
    program appended. The iterator now lends what its type names
    (`Emitter::get_iter`), as at the pin:

    | Program | Pin | Before | Now |
    |---|---|---|---|
    | `for x in Span(xs): xs.append(x)` | refused | refused | refused |
    | The same, appending `7`, or `xs.clear()` | refused | runs | refused |
    | Over `xs[0:2]`, or the span of a `mut` parameter | refused | runs | refused |
    | `for c in s.codepoint_slices(): s += "x"` | refused | runs | refused |
    | An append, then `break` at once | runs | runs | runs |
    | `ys.append(x)` in the loop, `xs.append(9)` after it | runs | refused | runs |
    | `var it = Span(xs).__iter__()`, `next`, append, `next` | refused | runs | runs (R2461) |

  - The rounds went with the replay. With no effect to compare, the loop over the
    check had no condition left and `PassCarry` had no reader.
  - `own` over 6,846 programs and `run` over 4,942, the ones inside the Rust tests
    among them, differ for the programs R49 and R167 pinned, which run as at the
    pin. The other 14 differences are where the note of an error points.
  - The first build of the library's package takes 4.9 s, from 8.4 s, and peaks at
    275 MB, from 363 MB. The package format is 405.
  - Nothing set the interior domain of `mojito.loans_establish` any more, so R3841
    deleted it the same day.
- What R3591 (W8.4) found, on 2026-12-30:
  - There were two problems. `check_reference_result_reads` was about reference
    results. `record_result_conventions` decided how every result and every
    conversion's result is returned, and how every `read` argument and `deinit`
    receiver is passed.
  - The pin reads a convention off the callee's signature, not at the consumer.
    So `Checker::settle_passing` decides it where the call, the conversion, or
    the passing is recorded, again after each fact it reads. W9.10 to W9.15 leave
    it fewer of those writes.
  - The copy of a reference result is decided at its consumer, and could not move
    there alone: ranking an overload ran each candidate's whole call, copies
    included. The pin ranks first and copies for the winner, and Mojito now does
    too.
  - The pass at the end answered wrongly, both ways:

    | Program, where `h.get()` returns a reference | Before | Pin and now |
    |---|---|---|
    | `Tok(1) < h.get() < Tok(5)`, `h.get() or Tok(1)`, not implicitly copyable | runs | refused |
    | `raise h.t`, `(y := h.t)`, not implicitly copyable | runs | refused |
    | `raise h.t`, implicitly copyable | raises the bits, uncopied | copies |
    | `var x = it.__next__()` over a `Copyable`-only element | runs | refused |
    | `pick(h.t, 1)`, whose better overload copies | runs the worse | refused |
    | `var x: Seen = h.get()`, whose `@implicit` constructor takes `read` | refused | runs |
    | `t"{h.get()}"`, not implicitly copyable | refused | runs |
    | `match h.get():` | refused, or matches a copy | matches in place |

  - Checking 4,319 programs and running 2,662 differ from before in one line, the
    consumer a copy error names. None of the programs above was in the corpus.
  - The store of a place to a field still copies bits (R3842), because `Tuple`'s
    own copy needs it (R2028).
- What R3592 (W8.5) found, on 2026-12-30:
  - Upstream emits a struct's conformance tables when it resolves the struct,
    before any method body, and fills in the witnesses later
    (`StructASTDecl::resolveBody`, `ConformanceASTDecl::resolveBody`). Mojito now
    verifies every conformance, and states what the emitter reads of a struct,
    in one step before the first body (`Checker::settle_conformances`).
  - A second pass at the end completed body facts and no entry named it. It wrote
    each expression's lifted application on its node. Each body's are now written
    when its check ends (`Checker::settle_lifted_applications`).
  - The pin reports a conformance whose requirements nothing meets after every
    body's errors, wherever the struct stands. Mojito reported it at the struct,
    ahead of the bodies below. It now reports it last. A struct's other errors (an
    unknown trait, a decorator, a field that cannot be copied) stay at the struct.
  - Checking 4,520 programs and 2,806 more from the Rust tests differs from before
    in the reported error of four, all refused as before. `emit-mir` over 2,338
    prints the same text.
  - What is left between the last body and the handoff is the walk over
    `@explicit_destroy` values and the seal.
- What R3593 (W8.6) found, on 2026-12-30:
  - Upstream asks each death it places whether the type has a destructor
    (`emitDestructorCall`, `getDestructorForType`). The pass now does, off the ops
    (`check_lifetimes/abandoned.rs`, `TypeDeclInfo::destructor_for_type`). A trait's
    op holds why it is linear (`linearTypeErrorMsg`), as upstream's does.
  - The walk missed values the pin reports: a field a `deinit self` method leaves,
    an operator's discarded result, and a value only a dead `comptime if` arm
    consumes. The bundled library abandoned five. All are fixed.
  - The pass must ask before copy elision, which hides a value whose last copy it
    turns into a move.
  - At the pin a `comptime assert` narrows the type of a value made after it. No
    type narrows here, so the pass reads the asserts ahead of the value's first store.
    What that misses is R3845.
  - The checker still reported two overwrites itself, through a reference and of a
    stored operand. R3844 moved both.
  - Checking 4,541 programs reports the same text as before, except one probe
    whose field the pin refuses too (R408).
- What R3594 (W8.7) and R3595 (W8.8) found, on 2026-12-30:
  - With the walk switched off, no program of 7,127 changed its verdict, and 12
    changed their text. The pass was missing the note, and the order of its
    reports.
  - Upstream reports a value once, at the first fault its backward walk meets. A
    hole, a later use, and an abandonment are therefore one list
    (`destructors::faults`), where the pass had reported holes first.
  - Upstream adds "value was not consumed when an error is thrown" to a death that
    opens a call's error region, when the region raises (`emitDestructorCall`).
    A `for` loop's step breaks from there. Here it raises to a `try` around the
    step, which `mojito_loop_step` now marks.
  - A call that consumes a field also counted as a use of the whole value, since it
    borrowed its receiver to do so. It hid the first of two consumed fields.
  - A missing part is named by the bits missing in it, and a trivial value's never
    are (`digIntoTypeAtFieldOffset`): `p.a.s` for a field with a `String` in it,
    `p.a` for one that starts with a value whose `__del__` runs.
  - 233 probes were run at the pin, and seven differ. Five do for another reason,
    and two are a `with` whose two `__exit__` methods raise, which R3599 settled.
  - The walk was wrong four ways the pin is not: it said "conditionally destroyed"
    or "incomplete", noted a thrown error at a `raise` statement and at a loop's
    end, and hid a hole behind an abandonment.
  - A struct's record of its fields that must be explicitly destroyed had no other
    reader, and an installed struct's obligation none. Both are gone.
- What R3844 (W8.9) found, on 2026-12-30:
  - The checker's report covered a store to a `ref` binding or to a call's result.
    It missed one to a pointer's pointee, to a subscript's element, and to a
    captured variable, which the pin refuses too. A discarded
    `__get_address_as_owned_value(p)` was missed as well.
  - The pass had placed every one of these deaths already, or the emitter had
    (`mojito.pointer_destroy`, R3142). It now judges both.
  - Upstream tracks no value for such storage, so its report names nothing. The
    type is the reference's at the store, so an assert ahead of the store counts,
    even one after the reference was made.
  - Of 7,127 programs, four changed. Three are the entry's fixtures, whose text
    changed, and the fourth stores to an element the pin refuses to index.
- What R3596 (W9.1) found, on 2026-12-31:
  - The entry held six changes. Handing over a body when its check ends needs
    that body final, and four things still finish it later: its closures, its
    sealed nodes, the defaults a caller's emission reads, and the context the
    checker cannot lend. W9.1b to W9.1f take them one each.
  - A body's emission reads its nodes' tables, the types of two kinds of
    declaration site, and the overload sets, which are now a `CheckedBody`.
    Only the signatures read the program.
  - The emitter declared what every body nests before the first body. A body's
    own declarations are now made with it, into the module it is emitted in, so
    the second module that answered for their types is gone.
  - The order bodies come in changes nothing. The 2,312 programs that run or
    trap emit the same text as before, and the same again with the bodies handed
    over backwards. The library's package is the same, byte for byte, but for
    the build's hash.
  - The check's order is not the module's: it takes roots, then trait members,
    then wrappers. The emitter places a body by its lowering unit, so W9.1f may
    keep the check's.
  - A statement inside a loop has no op to be emitted into while the region tree
    builds that op. W9.2 to W9.6 therefore keep emitting at the body's end, and
    W9.7h moves every kind of statement at once.
  - Compile time and memory did not move.
- What R3864 (W9.1b) found, on 2026-12-31:
  - A module function's defaults were checked with its body as well, since its
    statement resolved the whole signature again. It now takes the signature its
    registration kept.
  - A function whose default called one declared below it was registered at its
    statement alone, so a body above it could not name it. Functions now register
    through the demand order, as methods do, and the program runs.
  - A trait member registered its whole signature after every root. It now
    registers before the first body.
  - The pin gives a default none of its method's `where` facts, and Mojito now
    gives none either.
  - An overload set registers whole. A default or a result type that called an
    earlier overload of its own function ran, where the pin reports a recursive
    reference. Resolving a signature once turned the first into an op the emitter
    refuses, so a read of a set still registering is now the pin's error.
  - A nested `def`'s defaults are still checked with its statement, since they
    belong to the body that declares it. The types a requirement's default solves
    are also still found early, for the wrappers that register before trait
    members do.
  - Of 4,188 programs, no other verdict changed. The module text differs in the
    numbers of owners and `e$binding` names, now counted once, and in one
    parameter's spelling in `simd_length_struct`, whose value is the same. The
    cause was not traced. The second resolution is the likely one.
  - W9.1e must seal the defaults before the first body, since their nodes are
    allocated only when their root is entered.
- What R3865 (W9.1c) found, on 2026-12-31:
  - The compiler reported 104 errors with the field changed, not 21. Of these, 96
    copied the context out of the checker, and now reborrow it.
  - The larger part was the lookups. A record decodes on its first lookup, so 260
    calls over twelve tables, and nine readers of `InstalledInterfaces`, take
    the context as an argument.
  - Every lookup must pass the compile's one context, since a decoded record is
    kept. No type says so now, where a lifetime did in part.
  - A parameter list read through a `Ref` cannot be held across the check of a
    body. Three places did: a wrapper's assumptions, a folded construction's
    slots, and the declaration of value parameters.
  - A package build's export made a second checker beside the first. It now reads
    the first one's own entries, as a build attaches no package.
  - Trial reborrows of the context placed where a body's check ends compile, so
    W9.1f can lend it to the emitter there.
- What R3866 (W9.1d) found, on 2026-12-31:
  - A body names its closures in its nodes and in the `FunctionType` site of
    each `def` nested in it, which the emitter reads. A census of about 7,500
    programs and the library found a closure's check-time name nowhere else, and
    never in another body.
  - The module initializer is a body that is no lowering unit. Its nodes are not
    one range of numbers, so a lift takes the nodes a walk reaches.
  - A closure in erased code is never lifted and keeps its check-time name. The
    assertion of `CheckedProgram::new` refuses the names of lifted ones alone.
  - The lift reads a struct's parameters and a function's type from the
    declaration sites. W9.1e lifts while those are still the checker's.
  - Of 7,473 programs, the 420 that nest a `def` or spell a lambda emit the same
    module text. Neither build rewrites anything in the others.
- What R3867 (W9.1e) found, on 2026-12-31:
  - Sealing the defaults first is not enough for W9.1f. `declare_signatures`
    reads each declaration's whole node, so every `def`, struct, and trait is
    sealed before the first body, its methods' heads included.
  - Node numbers do not reach a package, whose units number their nodes again.
  - Seven programs of 7,669 set a fact on a sealed node, all in one way: a body
    typed the syntax of another declaration again, a module constant's value or
    an omitted argument's default. Each is now read inside `Checker::query`.
  - A probe's write to a sealed node that it rolls back is common and harmless.
    W9.9 must judge the writes that are kept, as the assertion does.
  - The module initializer spans several roots and ends after the last one.
  - The 7,669 programs emit the same module text.
- What R3868 (W9.1f) found, on 2026-12-31:
  - A module constant needs no declaration ahead of its statement. A body that
    reads one declared below it carries the constant's checked expression, and
    the emitter asks nothing of the functions in it. No emission of the 221
    programs declaring a module constant looked up an inflated type not declared
    yet. Should one do so, its statement must be checked where
    `predeclare_lifted_constant` binds it, as upstream resolves an alias on first
    use.
  - The signatures read sealed nodes, so the emitter opens after
    `seal_declarations`, not after `settle_conformances`.
  - A body's region tree shares the tables the next body seals into, so the
    check keeps them in an `Arc` and asserts that no body still holds it.
  - A struct's synthesized members, and a trait's methods that only declare
    defaults, have no check of their own. They are emitted at their root.
  - The package's build emits through the check as well. Its second emission,
    which it compares the packaged bodies with, still reads the assembled
    program until W9.20.
  - The 7,669 programs emit the same module text or report the same error, and
    the library's package differs in the build's hash alone.
  - Building the library peaks at 328 MB, where it peaked at 279 MB, since the
    ops and the check's tables now live together. Its time did not move (5.9 s,
    from 5.8 s).
- What R3597 (W9.2) found, on 2026-12-31:
  - A slot's number and its shadow tag count the slots of the loops and the
    `match`es between the statements. So the region tree still numbers every
    slot, and W9.7a declares each at its statement instead.
  - The check never recorded which binding a walrus target names, and the region
    tree found it by spelling. The check now records it. Every other local name
    had its binding, so the region tree's name scopes are gone.
  - An expression's tree and place, and what a discard does with its value, are
    read from the tables alone.
  - `declared_result` is a call's fact, read by the checker alone, and
    `statement_warnings` never reaches the emitter.
  - A `|` pattern runs one declaration twice, with a slot each time, so a
    statement carries its own slots.
  - The 7,669 programs emitted the same module text or reported the same error.
- What R3598 (W9.3) found, on 2026-12-31:
  - The emitter walks a body's suites itself now, so a statement a `try`, a
    `match`, or a compile-time statement nests is reached by its checked node,
    and HIR's region tree is one statement's, not the body's.
  - A loop's label is the emitter's own count, and its text did not change.
  - A `guard` is an `hlcf.match` over one `case`, built with the `if` and the
    loops. The commands of every `case` condition wait for W9.5.
  - A pattern's reads run one declaration more than once, so they keep their
    slots where they stand in the `match`'s tree, and only a suite's
    statements are found by node.
  - A `for` clause's loop takes the location of the statement that holds the
    comprehension, under an `if` clause too.
  - The 7,671 programs emitted the same module text or reported the same error.
- What R3599 (W9.4) found, on 2026-12-31:
  - A `with` needs no emission of its own. The check's desugar holds a `try`,
    so the `try` emitted from its node covers both.
  - The desugar's shape was wrong: the error-taking `__exit__` was called from
    a handler and the plain one from a `finally` guarded by a flag. Upstream
    calls both from one `finally`, so either may take the manager (R1820).
  - The stashed error's storage is marked initialized ahead of the body and
    destroyed on the path with no error. In a loop it is marked again after
    its value ended, so a mark of a whole slot is not a use.
  - The reshape did not settle the probe. Upstream meets the arms of an `if`
    with no `elif` first to last, and of every other op last to first, so which
    of two faults is reported depends on the op (`scan_order.rs`).
  - 34 programs that leave one value behind in two places report the pin's
    line and note. With two values left behind the pin reports both, and
    Mojito one.
  - An `__exit__` taking a typed error was passed over in silence. It is called
    now, and its parameter's type is the type of the slot that holds the error.
  - Of the 7,671 programs, three changed their module text, each a `with` over
    an error-taking `__exit__`, and none its output.
- What R3600 (W9.5) found, on 2026-12-31:
  - `match_plan` needed no change. The check records it once, at the statement or
    the condition's value, and the seal spreads it over the cases.
  - The slots stay HIR's until W9.7a. Which declarations a `match` makes, and how
    often, follows the emission (a cluster reads a path once, each `|` alternative
    again), so HIR lists them in that order and the emitter takes the next.
  - A covered case's region was sealed unreachable, and a value the earlier cases
    miss does reach it. Upstream ends it in `hlcf.match.next`, and so does Mojito
    now. No program of the corpus spelled the shape.
  - Of the 7,671 programs, none changed its module text.
- What R3601 (W9.6) found, on 2026-12-31:
  - The four facts the entry named are on the checked ops already.
    `comptime_conditional` and `instance_assertions` are an expression's, which
    the emitter reads from its node.
  - Which arms of a `comptime if` an instance can take, and which cases of a
    `comptime match` are arms, are each asked twice, by HIR for the slots and by
    the emitter for the regions. W9.7a ends the first.
  - Upstream gives a covered case, and the test of a concluding one, an arm that
    Mojito leaves out (R3878).
  - No region tree is left, so `Cfg` is the slots of a body (R892).
  - Of the 7,671 programs, none changed its module text.
- What R3602 (W9.7) found, on 2026-12-31:
  - No region tree was left to replace. The three builders of a `Cfg` differed
    only in the captures a nested `def` shadows and in a thunk's returned value,
    which is the frame's (`BodySource::Expression`), not a slot's.
  - Moving the code emptied `mojito-hir`, so W9.8 landed here. `HirExpr` is
    `ExprTree`, `Cfg` is `BodySlots`, and `HirStmt` is `StmtSlots`.
  - Nothing read the projections of a `HirPlace`, which hid behind the crate's
    public interface. An `ExprPlace` is its binding, its type, and whether it is
    the whole of the binding's storage.
  - Of `tests/hir_test.rs`, the claims about slots are the emission case
    `decls/slot_identity.mojo`, and the one about the checked walk is in
    `tests/compiler_test.rs`.
  - Of the 7,671 programs, none changed its module text.
- What R3874 (W9.7a) found, on 2026-12-31:
  - The entry claimed that no program's output changes. That was wrong:
    `check-lifetimes` destroys the values dying at one point latest slot first, so where
    a slot is made is a fact of the run. Upstream's order is the new one. Of the 2,301
    accepted programs, none changed its output, since no fixture had a temporary a `ref`
    keeps beside a later `var`.
  - A name that was only assigned was given a slot before the body. Each such name has a
    checked binding whose own statement declares it, so the second slot was the fault of
    R3875 and is gone.
  - No slot was ever found again by its spelling, so the interning went too.
  - A slot's `lit.var_decl` still stands at the entry block's head. R3869 needs a slot
    declared by the time its statement is emitted, not where it is written, so moving the
    op is R3529's.
  - An argument a call's collector gathers is still kept alive after the call, apart from
    the call's other arguments, so the pin's order there is R1929's.
- What R3869 (W9.7b) found, on 2026-12-31:
  - The entry named two facts read from the whole body before its first op. There
    are eight such readers. What each needs, and the slice that ends it:

    | Reader | Needs | Slice |
    |---|---|---|
    | `ClosureScope::of_unit` | every closure of the body | W9.7e, landed |
    | `NestedInfo::slotted` | whether a later sibling captures this closure | W9.7e, landed |
    | `ComptimeThunks::of` | every `comptime` binding and lifted request | W9.7e, landed |
    | `Signatures::declare_unit`, `declare_initializer`, `declare_constant` | the functions the body nests | W9.7f, landed |
    | `Sealing::body` | the body's nodes | W9.7f, landed |
    | `ClosureLift` | how often the scope spells each nested name | W9.7f, landed |
    | `settle_lifted_applications` | each statement's own, since this slice | none left |
    | `Emitter<'a>` | tables nothing changes meanwhile | W9.7g, landed |

  - The check's order was not the order the ops are built in for five constructs.
    Upstream's is the one to reach:

    | Construct | Check | Emission | Upstream | Slice |
    |---|---|---|---|---|
    | a loop's `else` | after the body | before it, until this slice | after the body | this one |
    | `guard` | `else`, then the pattern | the case, then `else` | the case, then `else` | W9.7d |
    | `if case`, `while case` | the plan after the body | the plan first | the commands, then the body | W9.7d |
    | `match` | a case at a time | by cluster | every pattern, then the bodies by cluster | W9.7d |
    | `comptime if`, `comptime match` | an arm at a time | every condition, then the arms | every condition, then the arms | W9.7d |
    | `try` | the handler's type after the body | the type first | each raise stores its own type | W9.7c |

  - A fact was written on a finished statement for four other reasons. A
    synthesized `ref` was made read-only after it was declared. A lifted
    application was settled at the body's end. A later read of a local `comptime`
    name typed its initializer's own syntax again. A compile-time condition typed
    the initializers it inlines. All four are fixed, the last with a copy under
    identities of its own, as a `comptime for` already had.
  - Of 7,669 programs, none trips the assertion, and none changed its
    diagnostics.
- What R3879 (W9.7c) found, on 2026-12-31:
  - A clause lists its conversions by the type raised, not by raise. Two raises
    of one type convert in the same way, and the emitter knows each raise's type
    once it has built it.
  - R3652 had to land with it. The handlers a `try` without an `except` gets are
    upstream's forwarding handlers, one for each type raised, and not one
    handler for a unified type. The cleanup `try` of a `with` is the exception:
    `parseSingleWithStmt` unifies its errors first.
  - A raise with no node of its own, a raising implicit conversion's or a raising
    iteration's, converts inside a `try` with no more work, since the handler
    makes the conversion. At function level it still has none, where upstream's
    context is eager (R2092, `docs/non-goals.md`).
  - A slot is numbered by the first raise of its type, ahead of the slots the
    handlers declare. Over 338 programs with a `try`, no output changed but the fixture R3652
    names.
  - Two gaps older than the slice showed: a `finally` that raises over a pending
    error (R3886), and the place an unread error is destroyed (R3887).
- What R3880 (W9.7d) found, on 2027-01-01:
  - No case's scope is kept to enter again. Upstream's `buildCheckList` types a
    pattern and its paths and declares nothing, and a case is tested, bound, and
    checked at once when it is emitted. So a pattern's own errors come before
    every body, and an error in a test or a binding comes after the bodies before
    it. Only a `guard` sets its names aside, while its `else` is checked.
  - A condition has no node, and the node of its value is replaced by its
    anchor's. Its commands are therefore on the statement that holds it, found by
    the value's node (`CasePlan`).
  - A plan holds the emission from its recording, and each case adds its commands
    before its own body. So it is not whole before the first body, and W9.7h can
    emit a case once its commands are there.
  - The first case of a `comptime match` that always matches is checked last,
    after the cases written below it, as `emitComptimeCases` orders them.
  - The order showed that a cluster took in a case with no literal spelling
    (R1822), which is fixed with it. Two gaps are left: a `comptime if case` chain
    and a `comptime guard` are nested statements (R3888), and an open `match`
    with no `_` case does not warn (R3889).
- What R3881 (W9.7e) found, on 2027-01-01:
  - The entry asked for a slot for a closure without storage where a sibling first
    captures it. Upstream has no such capture. Its `promoteClosure` makes a `def`
    with no capture list a function, which a capture list cannot name. So the slot
    is gone, and the check rejects the capture (R3480) and lets a body name the
    function (R2155).
  - A statement cannot take all its expressions before its first op. An `elif`'s
    or a `case`'s condition is built inside the statement, after earlier bodies,
    so each is taken where it is built.
  - There was a ninth reader. `Emitter::suite` took the live prefix of a suite
    (`live_statements`) before building it. It now stops after the statement that
    ends the block (`ends_block`).
  - A suite nothing builds still has closures the pin checks for ownership, so they
    are emitted where it stands (`Emitter::take_dead_suite`).
  - The elaborator resolved a nested name by a prefix of its caller's, which missed
    a sibling beside a closure's storage. It now asks what is declared around the
    body (`declared_around`, `native/mono/specializer.rs`).
  - Of 4,108 programs, eight changed their emitted text. Five list a lifted function
    after the ones their statements reach first, two changed only an error's
    wording, and one is now refused.
  - Two gaps are left. A closure cannot use a sibling function that reads the
    enclosing function's parameters (R1431), and a closure after a `return` is not
    checked for ownership (R3890).
- What R3882 (W9.7f) found, on 2027-01-01:
  - A lifted name depended on later siblings because a repeated spelling took an
    ordinal. Upstream's `getNestedSymbolPath` joins each enclosing symbol, its
    signature included, so a nested `def` now takes its overload symbol
    (`outer$choose$ov$Int`) and no name is counted.
  - A storage takes the source name alone (`outer$f$__storage`), and the pin makes
    one per name in a function. A second capturing `def` of that name is refused,
    as at the pin, and no corpus program has one.
  - What a closure nests is named under the closure, not under its storage's method.
    The elaborator found such a body's enclosing arguments by the method's name, and
    now asks whether the owner is a storage (`native/mono/specializer.rs`).
  - A compound statement is a list of parts (`mojito_checked::steps`): its own
    expressions and its suites' statements, in the order its nodes are built. The
    seal, the lift, and the declarations read the same list.
  - Its own node is sealed last, but a `comptime for` enters its loop before its
    suite. So the open statement keeps its shaped node (`OpenStmt`), which the lift
    rewrites once past the iterable and once at the close.
  - The module initializer's state lives across the function bodies between its
    statements. Its ops are still built after the last one.
  - Of 4,108 programs, 154 changed their emitted text, all by a nested function's
    name. None changed its output. Taking a statement at a time changed no text.
  - Two gaps are filed: a function-typed argument inside a closure of a generic `def`
    (R1431), and two nested `def`s of one name in one block (R3891).
- What R3883 (W9.7g) found, on 2027-01-01:
  - The steps are upstream's moves of its builder: a statement's op is attached where
    the statement opens, and each suite is entered after what governs it.
  - Only a `try` has regions whose number its head does not give. Upstream replaces the
    op when its body forwards more than one error type. Pliron adds a region to an op,
    and the handlers are an op's last ones, so Mojito appends them.
  - Upstream reads every condition of a `comptime if` or a `comptime match` before it
    creates the op, so those are read as the op opens, and its suites stay unread.
  - Whether a `match` of one case stands inline depends on that case's commands. The
    check knows it where it plans the cases, and records it (`MatchEmission::inline`).
  - A cluster still reads ahead: its value and each group's test come from cases
    checked later. The check has to record them first, which R3884 does.
  - A dead statement, an untaken arm, and a covered case take the same steps, which
    keep the stack and build nothing.
  - The modules of 4,108 programs, and the verdicts of 7,669, are unchanged.
- What R3884 (W9.7h) found, on 2027-01-01:
  - The steps the emitter already had are the ones the check takes. What was missing was
    a node for a statement still under check: a compound one now has its place in the
    tables from its first suite on, each operand not sealed yet `MISSING`, so an op
    that reads ahead stops the compiler.
  - Only what a suite needs is read before it (`CheckedStmtOp::header`). A `match`'s
    clusters were the one reader of a later part, and the check now records their
    value and tests in the plan as it emits them.
  - A statement is one the check entered in the suite being taken. A desugar's
    statements stand for the one it replaces. A comprehension clause's target and a
    lambda's `return` belong to an expression, and are neither.
  - A comprehension clause that destructures its element used to end the statement
    around it, so a debug build stopped on `var [a, b] = [x + y for (x, y) in pairs]`
    for a fact written late. It ends nothing now.
  - The module initializer is set aside while the functions between its statements are
    checked.
  - A nested `def` and a lambda were still taken whole, with their statement. A nested
    `def` is now sealed (W9.16a) and emitted (W9.16b) by steps. A lambda is taken whole
    (W9.18, W9.19).
  - The modules of 4,108 programs, and the verdicts of 7,669, are unchanged.
- What R3604 (W9.9) found, on 2027-01-01:
  - Upstream's `emitExpr` returns a value, and its consumer makes a new value from it.
    Nothing is written back to the operand.
  - "Its check has ended" needs these rules (`checker/emit/checks.rs`):
    - The check is the outermost one open on the expression, through any of the six
      functions that check one (`Checker::checking`). A typing that records nothing is a
      question, and ends nothing.
    - An operand with no check of its own ends with the expression that holds it: a
      callee's name, a static receiver, a type operand.
    - A construction spelled again is a new construction (until R3610, which made each its own node).
    - Only a write that is kept counts, and only one that changes a fact.
  - A debug build stops on a late write of any fact but those a table listed, which it
    counted. R3605 to R3610 each deleted their row of the table, and R3611 the table.
  - The facts of literals, names, and constants were late at 2,391 places:
    - `lifted_application` (1,839) and `compile_time_load` (62) were no facts of the value.
      They say what its consumer makes of it, so they are its `ValueUse` now, held beside
      the nodes. This is the node over the value that R3605 asks for. The two facts are
      gone, and no lift waits for its statement's end.
    - `ty` of a sugar (347) was overwritten by the type of the construction spelled for
      it. A sugar answers with its construction's type now (`Checker::type_at`).
    - `binding` (69), and the `ty` of 23 more, came from typing the same syntax twice: a
      module constant bound ahead of its statement, a `return`'s annotation, a subscript's
      object. Each is now a question. A predeclared constant has one owner, where its
      statement gave it a second.
    - `comptime_value` (20) and `failing_assertion` (1) are a `comptime assert`'s, and are
      recorded on the statement, as upstream's `ParamAssertOp` holds them.
    - The rest are a condition's constant (5), which is its use now, and a construction
      spelled again (24), which is a new one.
    - `comptime_display` and `type_operand` were never late.
  - Two typings could not become questions as they stand. The fold of
    `predeclare_module_constant` records facts that nothing records again, and a question
    forgets the argument memo, so asking one of a typed subscript object is exponential in
    the nesting.
  - A debug build of the standard library takes 66.1 s with the check, and 65.5 s without.
  - The modules of 4,572 programs are unchanged, but for the numbers of some owners, and
    a build with debug assertions checks 7,669 with no stop.
  - R3605 to R3610 ended every fact it found written late.
  - Late writes that leave the fact as it was do not count. `parameter_attributes` is set
    and replaced (116 places).
  - Never late: `bound_instantiation`, `raise_conversion`,
    `captures`, `closure_storage`, `comprehension_bindings`,
    `instantiated_callable_contract`, `construction`, `parameterized_method_call`,
    `reflected_field`, `borrowed_arguments`, `view_result`, `compare_links`,
    `field_invocation`, `transfer_verdict`, `receiver_value_result`,
    `register_passable_result`, `receiver_from_first_argument`, `callable_defaults`,
    `comptime_iteration`, `comptime_conditional`, `call_conventions`, and the statements'
    own.
- What R3605 (W9.10) found, on 2027-01-01:
  - Upstream's `emitImplicitConversionToType`, `emitBValue`, `emitCopyOfValue`, and
    `emitIndex` each take the operand's value and return a new one. So a conversion, a
    borrow, a copy, a temporary's slot, a `rebind`, and a destructor's `^` are the
    consumer's `ValueUse`, and no facts of the value.
  - Two more moved than the entry named:
    - `index_normalization`. A value is converted or normalized, never both, and a write
      of one clears the other, so the two belong in one record.
    - The type a parameter constant's literal converts to (`literal_target`). It is the
      conversion any literal has, and was 96 of the 106 late writes of `operation`. The
      seal wraps the constant in an `ImplicitOp::Materialize` now, as it wraps a literal.
  - A constant folded from an operation (`c - 3` of `c - 3 and f.n`) keeps the conversion
    made of the operation. A constant recorded over another constant drops the one it had.
  - A use is erased wherever its value's record is erased whole: `Emitter::remove`,
    the end of an evaluation, and `discard_unheld` (and a respelled construction's,
    until R3610). The
    handoff asserts that no use is left on syntax no node holds.
  - A local `comptime q: SIMD[dt, w] = K`, where `K` is a literal constant, was bound as
    the literal and did not elaborate. It binds the converted vector now, as at the pin.
  - The 7,669 programs leave the other 35 facts late where they were. The modules of 4,572
    programs are unchanged.
- What R3606 (W9.11) found, on 2027-01-01:
  - Upstream's `MLValue` is a value of type `!lit.ref`, and its stored type is read from
    that type. Its consumer asks for the category (`emitLValue`, `emitBValue`,
    `emitRValue`), and a store never loads the place. Here each of the five facts was late
    for a reason of its own, and only one was a use:
    - `binding_ty` is the type of the variable a value initializes. It is the
      declaration's, as upstream's `lit.var.decl` holds it, and `CheckedExpr` has no such
      field any more.
    - `interior_reference` of a `ref` declaration's value repeated the origin of the
      declaration's type. The emitter reads it there (`declared_interior`).
    - `place_ty` of a call, a conditional, or a slice equaled its `ty`. It is recorded for
      a name, a field, and an index alone.
    - `reference_result` was cleared where a store writes through the getter's reference.
      The seal reads no value there now (`implicit_ops`).
    - `interior_invalidations` mixed what an expression's own evaluation ends with what
      its consumer's write to the place ends. The second is the consumer's
      (`ValueUse::written`), and the seal puts it after the first.
  - The third writer of `reference_result` was a bracket argument typed twice, first as if
    it were run-time code (`param_arg_value_ty`). It is typed at a compile-time position
    now, as its binding types it. So `a[XS[0]]()` over `def a[T: Copyable & Movable, //,
    n: T]()` and `comptime XS = [1, 4, 5]` runs, as at the pin, where inference of `T`
    failed, and ten nested bracket calls check in 0.4 s, from 5.4 s.
  - A brace display is still typed there as a question. It has no type until its parameter
    gives it one.
  - A value getter that ends interiors itself (`r[1] += 5` over a `mut self` getter) has
    them in its contract. They are off the node while the setter is selected, and put back
    after, and the seal leaves them out of the node.
  - The 7,669 programs leave the other 30 facts late. The modules of 4,572 programs are
    unchanged, and so is the output of 495 generated programs, 11 kinds of place by 9 ways
    to write one by 5 references held across the write.
- What R3607 (W9.12) found, on 2027-01-01:
  - Upstream says how an argument is passed at the call, and never on the argument. So the
    eight facts of an operand are its consumer's (`ValueUse`).
  - `indirect_result` is none of them. It is the callee's convention, and was late only
    because one function decided how a value is returned and how it is passed
    (`Checker::settle_passing`). A consumer asks the second alone now
    (`Checker::settle_use`).
  - The five facts of the call were late because two calls shared one record:
    - An augmented assignment's dunder was checked at its place's record, and taken off it
      again. An accessor pair's setter was checked at its getter's. Upstream emits each as
      a call (`SubscriptDLValue::emitLoad` and `emitStore`). Each has an occurrence of its
      own now (`call_of_its_own`), and its contract is taken off it
      (`Checker::take_call`) with the conversion of its error
      (`CheckedCallContract::raise_conversion`).
    - So the calls of one place may raise different types. In a `try`, the second had no
      edge. In a `raises E` function, one conversion to `E` served both.
  - Or because a question left a record:
    - A function bound to a callable parameter was recorded, and its record read back. The
      answer is returned now (`selected_callable_value`).
    - A call applied in a compile-time position recorded a run-time call's contract. It is
      the application's now (`ValueUse::applied_call`), as upstream's
      `emitCallInParamContext` wraps the bound call in a parameter value.
  - A method call typed twice counted what its first typing ended as there before the
    second, whose contract then lost it (`call_boundary_snapshot`).
  - `method_instantiation`, `call_capture_accesses`, and `setter_value_keyword`, of R3608
    and R3609, are late no more either: they were the setter's.
  - An in-place dunder's contract leaves out the interiors the store's write to the place
    ends. Sharing the place's record did that before.
  - The 7,669 programs leave 13 facts late. The modules of 4,572 programs are unchanged
    after `check-lifetimes`, and so is the output of R3606's 495 generated programs. As
    emitted, 42 of them lose a second `mojito.interiors_invalidate` of an interior that
    the op before it ends: a dunder's through a `ref` binding, or the store's after a
    setter's, which upstream's `emitStore` does not have either.
- What R3608 (W9.13) found, on 2027-01-01:
  - Upstream's call takes a consumed receiver as it takes an owned argument: a place is
    copied into a new value (`emitCopyOfValue`), and an rvalue is taken. So the copy of
    a receiver is the one an owned argument's place has (`ValueUse::copied`), and the
    seal never told the two apart.
  - One rule of an owned argument was missing for a receiver. A compile-time value
    materializes into a temporary that its consumer owns, and a `var self` method left
    it to its caller too, which destroyed it a second time. Such a read hands its value
    over now (`Checker::consume_parameter_read`), as at the pin.
  - The 7,669 programs leave the other 12 facts late. The modules of 4,572 programs are
    unchanged, since none of them consumed a compile-time receiver by `var self`.
- What R3609 (W9.14) found, on 2027-01-01:
  - The nine facts had three causes:
    - Five say what a consumer makes of the value, and are its `ValueUse` now: the store
      or the write-back through a subscript (`subscript_store`, `subscript_write_back`),
      the test of a condition's operand (`truthiness_condition`, `truthiness_call`), and
      the value a compile-time test closes it to (`comptime_condition`). Upstream's
      consumers are `SubscriptDLValue::emitStore`, `emitScalarBool`, and
      `emitComptimeConditionalClauses`.
    - Two belong to the statement and are recorded on it: the in-place dunder of an
      augmented assignment (`augmented_in_place`), and a loop's protocol, as upstream's
      `emitForStmt` holds it. A comprehension holds one for each `for` clause
      (`iteration_protocols`).
    - Two mixed the value with its conversion. An assertion of the `SIMD` constructor a
      value converts through is the conversion's (`ValueUse::conversion_assertions`), and
      `instance_assertions` keeps those of the node's own call. `operation` is below.
  - `operation` had three writers:
    - `and` and `or` recorded their folded left operand over its call
      (`record_folded_literal`). The type of `c - 3` is already `IntLiteral[0]`, so the
      emitter reads the constant there (`constant_truth`), and the operand is emitted as
      any operator over literals is. Folding each where it is built is R2052's.
    - A module constant was folded three times before its statement typed it, and each fold
      left records that ended its check. The three are questions now
      (`fold_module_constant`, `predeclared_constant_type`, `evaluate_module_alias`), the
      first of the two typings R3604 left.
    - A member of a parameter value read twice was recorded twice. A second read of one
      value keeps the first (`record_member_value`).
  - `record_dtype_parameter_arguments` recorded nothing any reader used, and is gone.
  - The 7,669 programs leave R3610's 3 facts late, and their verdicts and diagnostics are
    unchanged. Of 4,572 programs the modules of one changed: the folded left operand of
    `and` and `or` is a call in it. The output of R3606's 495 generated programs is
    unchanged, and so is that of 324 that test a value, 27 kinds of value by 12 places a
    condition stands.
- What R3610 (W9.15) found, on 2027-01-01:
  - Upstream's `InitializerUValue` keeps a list, dictionary, set, or slice literal's
    elements with no type. `emitAsCValue` emits a constructor call at the consumer's
    type, or at a default type. Two consumers make two calls, and nothing is written back
    to the literal.
  - The three facts had three causes:
    - The construction of a display, a slice literal, a tuple, or a converted receiver is
      its consumer's use of it (`ValueUse::construction`). Another sugar's (a t-string, a
      call through an alias, a scalar `range`) is spelled in its own check, and stays
      `spelled_construction`.
    - `display_construction` was no fact. The seal marks the call from the sugar's op.
    - `tuple_unpack_plan` is the destructuring statement's, beside its declared leaves, as
      `emitDestructuringPValue` belongs to the target.
  - A tuple is no `UValue` upstream: `TupleNode::emitLCVIR` emits its elements and calls
    `Tuple`'s constructor. It has the same use here since the generic solver types a nested
    tuple before its element type is known.
  - Each candidate spelled the sugar over one node, whose record, use, memo entries, and
    ops the next one cleared. Each distinct spelling has identities and a node of its own
    now (`Checker::derived_construction`), and all of that clearing is gone.
    `Emitter::reopen` is left to the end of an evaluation (R3613).
  - A display holds no type of its own, and answers with its construction's. Recording one
    was a late write where a getter and a setter take different index types.
  - An operator's right operand, the left of `in`, and a subscript's index were typed
    before the dunder was selected, so `a + [1, 2.5]` at a `List[Float64]` was rejected.
    Each is constructed at the dunder's parameter now.
  - The check of 7,669 programs writes no fact late, and their verdicts and diagnostics are
    unchanged. The modules of 4,572 are unchanged but for an identity in the local names of
    one. Of 388 generated programs, each kind of display at each kind of consumer, 11 stop
    being rejected by the check. The pin runs 9 of them. It rejects one at elaboration, as
    Mojito now does, and the last is a wrong acceptance R2958 owns.
- What R3611 (W9.16) found, on 2027-01-01:
  - Its stop condition already held, since R3610 emptied the table. What a closure still
    completed late was its storage: the emitter needed the whole struct, each enclosing
    binder included, before the body's first op.
  - Upstream's `constructClosure` emits the body, then `emitClosure` the storage, and
    `liftClosureIntoMethod` moves the one under the other. The emitter now does the same.
    Its body knows only its captures. What is named in the list is bound as the body
    opens, and the rest at the first step that names them.
  - A capture's reference needs an origin before the storage has one. It is a provisional
    parameter, replaced with the storage's own by the walk that already moved the binders.
  - Upstream also has a storage-first mode (`--emit-closure-struct`). It is off by default
    and takes listed captures alone, so it was not followed.
  - A reference to a capture-free `def` nested in a closure kept an argument for each
    enclosing parameter the closure does not name, because the lift dropped as many
    arguments as it wrote and not as many as the check had. Such a program was refused, or
    got one argument twice. It runs now.
  - A call of a sibling closure lists the owners that closure captures, and now leaves out
    one its own caller has not named yet. Upstream has no such capture there either.
  - The modules of 94 programs changed of 4,572, all of them closures': the order of a
    closure's locals, and the numbers of its values. The output of 510 and the verdicts of
    7,669 are unchanged.
- What R3896 (W9.16a) found, on 2027-01-01:
  - Upstream knows whether a closure has storage before it resolves the body, from the
    capture list. `CheckedDef::capture_list` now says the same: a list that is not empty.
  - What the storage declares is known only at the close, so a reference to a capture-free
    `def` nested in the closure cannot be named before. It keeps the check's symbol, as
    upstream's keeps the nested symbol until `replaceDecl`.
  - The close must select the arguments it keeps by their position. It may not write them
    anew: a closure nested in it has by then moved some to its own storage's parameters.
  - It must name the reference in what was declared too: fields, parameter and result
    types, `where` clauses, and defaults. A closure trait is held as a string, so it is
    spelled only once no `def` is open.
  - No corpus program reaches the last two points. Each was found by a probe, while the
    text of every corpus module was already equal.
  - Once a capture-free `def` is promoted to module scope (R1431), a reference to it is
    final when it is declared, and the withholding goes away.
  - The storage's own parameters must reach its method's defaults too. They had not, so a
    default constructing a type over a nested `def` was refused.
  - The module text of 543 programs, most of them nesting a `def`, and the verdicts of
    7,669, are unchanged. The output of one probe changed, that default's.
- What R3897 (W9.16b) found, on 2027-01-01:
  - An open `def` is one more open statement of the body around it, so the stack of open
    statements (W9.7e) was enough. It holds the closure's own open body.
  - Telling the module again at the close is not enough. A function copies its signature
    from its declaration as it opens, and a call op copies its callee's, and both are
    stale once a closure around them closes. They are read again at the outermost close.
  - The closure's own name is needed at its open, not at its close. The lift knows it
    then, and writes it into the published node.
  - A closure trait can no longer wait until no `def` is open, since a body built before
    that asks for the conformance. Each close spells it again.
  - No op holds a check-time symbol inside a string.
  - A `def` of an untaken `comptime if` arm was emitted by a sweep of the finished nodes.
    It goes by steps too. So the lambda of an `elif` condition there now follows the
    `def`s of the suite above it, in source order, as in a suite that is built. That is
    upstream's order, and no corpus program has the shape.
  - Once a capture-free `def` is promoted to module scope (R1431), naming the check-time
    symbols in the ops goes away with the withholding.
  - The module text of 7,669 programs is unchanged, and so are their verdicts and the
    output of the 578 compared.
- What R3612 (W9.17) found, on 2027-01-01:
  - The slice was eight. 384 functions of `mojito-emit` take a checked node or its tree,
    and 170 of them only ask what an operand is. Those questions are what a value's class
    answers, so the classes land first and each family of consumers follows
    (W9.17b to W9.17h).
  - A name, a field, a payload, a pack's element, and a walrus load in six ways. They
    differ in the slot a load or its copy originates in, and in what stands beside the
    load, so a place carries that (`Load`, `mojito-emit/src/values.rs`).
  - A copy is a flag on the operand, which an owned value ignores. Three questions of the
    tree that told a place from a constant and from a call went with it.
  - The pin converts an argument after every operand is evaluated, by parameter. Mojito
    converts it where it is written. No corpus program shows it, and the output changes
    with W9.17b.
  - `DLValue` and `UValue` have no producer yet, and come with their consumers (W9.17b,
    W9.17e).
  - The emitted text of the 2,315 programs of `assets/ok`, `assets/ownership_ok`, and
    `assets/runtime_error` is unchanged, as are the 116 artifacts compared, which hold
    source locations. One shape outside the corpus changed: `own((x := v)^)` forwards the
    walrus's slot, as `own(x^)` does, where it named `__moveinit__`. Its output is the
    pin's both ways.
- What R3902 (W9.17b) found, on 2027-01-02:
  - Two passes over the parameters are not enough. The pin converts what a `*args`
    collects before every other argument (`emitOperandsNeedingReEmission`), and a
    `**kwargs` element at its collector's turn.
  - What a `^` gives a call ends at the call, so `two(h^, h.v)` and `many(h^, n=h.v)`
    read `h` first. Upstream passes the place, with no op for the move. Here the move is
    an op, so it is built after every other load, and a `*args` collector that takes one
    is built with it. A `**kwargs` collector moves at its own turn, as at the pin, which
    rejects `kw(h.v, a=h^)`.
  - A register-passable walrus is the value it stored, so it is loaded where it is
    written, and a later argument that writes the name does not change it.
  - Keeping a reference's handle where its call is written, whatever the callee's kind,
    needed no rule of its own per producer. The condition that kept an accessor chain
    over a temporary apart was not needed either.
  - A conditional's copy moved to the call with the rest, ahead of R3903. R689, R715,
    and R3487 landed with it. R3425 is left with the reads outside a call's arguments.
    R691 is rewritten: the pin now rejects its program, and Mojito does not.
  - Of the 4,020 corpus programs compared with the commit before, the output of five
    probes of this order changed, and nothing else.
- What R3903 (W9.17c) found, on 2027-01-02:
  - `CallSetup` went whole. Subscripts and the setters already passed through the same
    operands, so W9.17d keeps only the index that is built and then removed.
  - A receiver a method consumes looks through its `^`, and so does a chain's middle: the
    pin lends or consumes what the `^` names, and moves nothing. `a < b^ < c` leaves `b`
    usable.
  - Only the first middle of a chain becomes a temporary of the chain's own. A `var`
    parameter copies a place and consumes a temporary, so reading a consumed middle again
    is a use of an uninitialized value, at the pin too.
  - An implicit conversion recorded whether its constructor takes the source by address
    only when the source was read. A borrowing one, as `StringSpan`'s from a `String`, now
    records it too (`source_by_address`).
  - `t^.consume()` over a trivial type copies `t`, as the check's verdict says, where the
    seal recorded a destruction.
  - R3697, R3828, R2334, and R718 landed with it. The `for` over a temporary's field is
    R3910.
  - Of the 2,315 corpus programs that run, none prints anything else. Of 1,716 that are
    rejected or trap, only the case added for R3697 differs.
- What R3909 (W9.17b′) found, on 2027-01-02:
  - An owning collector takes the storage that already owns its element, so nothing of
    the collector's own holds it, and a temporary reaches that storage through its move
    initializer. R1131 landed with it.
  - An accessor's collector was the widest site: an augmented store evaluates an index
    once for two accessors that may each declare it otherwise. Each index is held as what
    it was written as, and each accessor takes it its own way. A collector only the
    setter declares was refused.
  - An owning accessor collector under `+=` destroyed the caller's index twice. It copies a
    place, and consumes a temporary, which the setter may then not read, as at the pin.
  - The check took any source for an `@implicit` initializer's homogeneous collector,
    which the emitter then read at the element's type. It now converts as a parameter of
    the element's type does.
  - Of the 2,315 corpus programs that run, one prints anything else: R1131's fixture, now
    as the pin does. The text of 1,775 changed. Instantiation shrinks by 1,114
    instructions.
- What R3904 (W9.17d) found, on 2027-01-02:
  - The emitter asked the accessor's layout whether it takes an index. A run-time
    parameter with a default makes that layout nonempty, so the index was passed as that
    parameter. Upstream asks the accessor's name, before it emits anything.
  - A closed index was already an attribute of the subscript. An open one (`g[n + 1]`) is
    now, and a subscript of a `__getitem_param__` is emitted as a method call, which
    fills its defaults and collectors.
  - `p[]` was the other site. The emitter passed it as the constant `0`, and the check
    typed it as an index, so a `__getitem__` and `__setitem__` pair was refused.
  - R3423 landed with it.
  - Of the 2,315 corpus programs that run, none prints anything else, and the text of 471
    changed. No row of `benchmarks/instantiation.tsv` moves. Of 2,089 that are rejected
    or trap, none differs.
- What R3905 (W9.17e) found, on 2027-01-02:
  - Upstream has two classes of lvalue with no address, a subscript
    (`SubscriptDLValue`) and a field of one (`StoredAttributeRefDLValue`). The field's
    load and its store each load the value around it again.
  - A call's `mut` arguments are stored after it, the last loaded first. A queue on the
    emitter did this for every operation. Each call now carries its own.
  - A target that a reference reaches is formed before the value too, so the value may
    invalidate it. The reference is held with its loans, and the interiors the store ends
    are invalidated after the store, since the target may lie in one.
  - Every read of a reference a call returns is now of its `$call_ref_r` slot, whatever
    the callee's kind, so R3425 landed too. So did R1626 and the stores of R1625.
  - `place_order` has three parts that are reads. The check records a setter for a use
    that writes the subscript alone, so they were R3919, below.
  - A field that is not `ImplicitlyCopyable` is used in place (R3466), which the pin
    refuses.
  - Of the 2,315 corpus programs that run, none prints anything else, and the text of
    1,151 changed. Instantiation shrinks by 10,200 instructions. Of 2,046 that are
    rejected or trap, none differs.
- What R3918 (W9.17e′) found, on 2027-01-02:
  - The entry says upstream converts an index once. It does so only where the getter's
    parameter names an origin of its own (`emitOperandsNeedingReEmission`): what a
    `*args` gathers, and a display a view borrows. Every other conversion is made again
    by each accessor's call.
  - The setter is selected over what the getter converted. So a `List[Int]` setter does
    not take the display a `Span` getter borrowed, which is an `Array` by then.
  - A temporary is moved into an owning accessor, not copied. An owning getter under
    `+=` is therefore refused, and an owning setter alone is not.
  - A display is not a value until a call constructs it. Its elements are held instead,
    and the setter's construction is a second checked node (`CheckedSetterDisplay`).
  - A plain store resolves its getter upstream, and so converts a collector's index
    before the value. Mojito's records no getter: R3920.
  - Of the 2,315 corpus programs that run, none prints anything else, and the text of 105
    changed. Of 2,048 that are rejected or trap, none differs.
  - Instantiation grows by 330 instructions, all but a few in
    `assets/ok/inplace_subscript_value.mojo`, whose pair constructs a display for each
    accessor. A generic `s[i] op= v` is 8 instructions longer as a generator.
- What R3919 (W9.17e″) found, on 2027-01-02:
  - Whether a getter waits depends on the type and on the use. A type with no
    `__setitem__` has no such lvalue. A use with an `ExprDest` loads where the subscript
    is written. The check knows both, so it records the lvalue and the emitter asks
    nothing of the type.
  - An element of a display has a destination when the display's type is known: an
    annotated `var`, a `return`, a store, and a destructuring whose every target is a
    place. A call's argument and a `var` with no annotation give it none.
  - A field of a pair's value never has a destination, even in such a display.
  - A middle of a comparison chain, and the left operand of an `and` or `or` whose result
    is not `Bool`, call the getter twice. Upstream holds the lvalue there, not a value.
  - A read and a write are two types, not one `DLValue`. A read reuses the ordinary
    emission of its consumer, which takes the getter's operands already evaluated. So
    the consumers learn when to load, and no second way to load was written.
  - A reference to a field of a temporary destroyed the field twice. The check named the
    field as the temporary, and the whole value lived elsewhere. It names the whole value
    now, so R3892 and R3469 landed too.
  - Upstream makes a tuple display of lvalues an lvalue itself (`TupleDLValue`): R3921. An
    owning collector loads each element's field too early: R3922.
  - Of the 2,315 corpus programs that run, none prints anything else, and the text of 50
    changed. Of 2,049 that are rejected or trap, none differs.
  - Instantiation grows by 637 instructions in the programs that were there, 0.01%, all
    in programs that index a `Dict`. The two new fixtures add 6,357.
- The slice sizes of W2 to W5 are estimates from line counts. The first entry
  of each stage corrects the stage's other entries against the tree it finds.
  In W6 to W10 the first entry of each part does.
- W1.18 to W1.25 divide as W1.17's census measured them, above.
- Pliron's speed at cloning regions and at running these passes is unknown.
  The passes are outside criterion 3's comparison, so W1.13 and W1.27 also
  record the whole paths.

### What completes the plan

A7's conditions stand, read against the dialects:

- all post-check production IR uses Pliron;
- the VM and every backend consume verified `kgen.func` ops;
- the new `.mir` text is stable, deterministic, source-located, and backward
  compatible;
- ownership and drop semantics have exact differential parity;
- native parity reaches the roadmap threshold;
- two Pliron upgrade rehearsals have succeeded without a broad fork;
- default builds remain LLVM-free and have acceptable compile time and memory;
- crash reports can print a minimized canonical IR and pass pipeline;
- Mojito has a documented response if Pliron becomes unmaintained.

W6 to W10 add one: a type, a parameter, a declaration, and an expression each
have one form after the check.

## Build and distribution

- Core `pliron` became required at R3256 (W1.32, 2026-12-19). It is Rust-only
  and ships in every build.
- Keep `pliron-llvm` and `llvm-sys` under `backend-pliron`; the default VM CLI
  must neither discover nor link LLVM.
- Linux remains the promotion platform first. Package an exact LLVM 23.1 toolchain
  or document distro packages and `LLVM_SYS_231_PREFIX`.
- macOS requires universal decision records for Homebrew/package LLVM, rpaths,
  deployment targets, codesigning, and arm64/x86_64 CI before support claims.
- Windows requires an LLVM distribution, MSVC ABI/linker testing, DLL/static
  linkage policy, path discovery, and CI before support claims.
- If distributing the compiler, prefer a hermetic bundled LLVM subset where
  licensing and size permit; otherwise make native support an installable
  component. A VM-only Mojito distribution remains small and Rust-native.

## Risk register

| Risk | Trigger | Mitigation / rollback |
|---|---|---|
| Upstream API churn | repeated expensive 0.x upgrades | adapter boundary, exact pins, scheduled rehearsals; freeze or revert to option B. |
| Maintainer concentration | prolonged inactivity or incompatible direction | fund/contribute upstream, maintain a small audited patch queue; reject a broad fork. |
| Missing legality/type conversion | conversions become hand-audited walks | upstream, used from a Pliron release, never a local patch; `crates/mojito-dialect` carries stand-ins until then. A legality check after conversion is the maintainer's `check_dialect_legality` (pliron#337, merged 2026-12-14; `docs/pliron-future.md`, "Pliron-side work" item 3); `unrealized_conversion_cast` is still open. |
| Weak tooling | IR bugs cannot be minimized/reproduced | build printer, pipeline parser, verifier-after-pass, reducer/fuzzer before cutover. |
| Compile-time/memory regression | Pliron object graph exceeds budgets | benchmark each stage; compact attributes/types, intern aggressively, or retain Rust MIR. |
| Semantic drift during port | ownership/drop/try behavior differs | dual pipelines, VM differential, lifecycle traces, randomized tests; never delete old path early. |
| LLVM leakage | default build links/discovers LLVM | dependency-tree guard separating `pliron` from `pliron-llvm`. |
| LLVM dialect gaps | broad local operation patch set | upstream narrow additions; fall back to Cranelift from `kgen.func`. |
| Artifact instability | canonical text changes across Pliron upgrades | own `.mir` syntax/version adapter or pin printer semantics independent of upstream IDs. A1 found value and block names follow allocation history: its canonical text is printed after a parse into a fresh context, which costs a print and a parse. W4.10 prints each artifact once in a fresh context, its given names kept, and pins determinism by `compiler_test`'s repeated emission and the conformance fixpoint. |
| Artifact size | core text exceeds twice the v1 text | A1 measured 2.6 to 3.4 times, and 1.56 to 2.00 after its design review. Bytes fell 41% and the text round trip's time about 17%: time follows operation count. W4.10's artifacts are 1.28 to 1.40 times format 1's bytes, and `exec` reads one about three times slower in release (0.45 s against 0.14 s for hello_world), Pliron's parser dominating; a bytecode would win it back (R3456). |
| Canonical text cost | printing and re-parsing a module costs more than the budget | Fired. A1's canonical form is a print and a parse into a fresh context, about 0.12 to 0.18 ms per operation in a release build, which alone breaks the 20% budget once a closure reaches several thousand operations. Pliron 0.20.0 needs no parse: clone into a fresh context and print (#309) for text, `operation_hash` for equality; A1's focused lane rerun with a hash per compile passes every row, Gate ×64 1.09 (2026-12-11, `docs/notes/pliron-a1.md` "Focused lane rerun"). |
| Framework introspection gaps | a closed inventory cannot be read back from the framework | A1 found no public enumeration of a dialect's operations at the pin, and a string printer its parser cannot read back. Both are worked around; the enumeration is merged upstream (pliron#331). |
| Op arena doubling | a module passes 262,144 ops | Pliron's op arena doubles there and never shrinks. `trait_defaults` ×16 peaks at 255,909 live ops after `lower-global-pop-to-llvm`, with the import above the inliner as before it; the inliner's own peak is 223,703 (R3237, W1.13). Raw instances hold more once the elaborator moves. Both inliner copies now erase each function their walk left dead, as upstream's `AutomaticInline` does (R3310); dropping dead instances before inlining is the elaborator's work (W1.17 on). |
| Two copies of a fold or a type predicate | a fix lands in one | From W6.5 to W7.21 a fix goes in both (decision 12). Each port is compared with the original over the corpus, and W7.21 deletes the original. |
| Two copies of a pass | a fix lands in one | From R3227 (W1.3) to R3263 (W2.6) a fix goes in both, and the cases both run catch a miss. |
| Criterion 3 still unmet without the import | R3251 (W1.27) measures over 1.20 or 1.30 | Fired: R3251 measured 1.60 in time on the focused lane and 1.65 on the corpus lane, met in heap. The owner made the criterion a measurement (decision 5), so R3255 (W1.31) waits only on R3330's refusal, R3328 landed as an optimization, and R3329 found the rest not worth fixing. Less `place_for_lowering` the corpus lane is at 1.17 ([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md), "What R3251 measured"). |
| False Mojo analogy | architecture expands toward GPU goals ahead of their schedule | scope goals explicitly; add hardware dialects only behind demonstrated programs and funding. |

## Rejected alternatives

- **Immediate replacement of MIR:** too much simultaneous change, destroys the
  oracle boundary, and makes failures impossible to localize.
- **Parser direct to Pliron as a first step:** nothing below would have been
  ready to read its ops. W9 and W10 reach it last, once every phase below the
  check reads the dialects alone.
- **LLVM dialect as the stable waist:** loses ownership, nominal, exact literal,
  structured exception, and target-independent facts too early.
- **A one-to-one mechanical MIR dialect forever:** adds framework overhead
  without exploiting SSA, interfaces, passes, or progressive lowering. It is
  acceptable only as the A1 migration bridge.
- **Expose Pliron IR in the source language now:** locks user programs to an
  immature dialect ecosystem and creates compatibility obligations before the
  compiler substrate is proven.
- **Assume Pliron enables non-LLVM native output:** false today. Future
  Cranelift/SPIR-V paths are separate backends consuming core dialects.

## Smallest falsifiable proof

Before A4 was approved, A1 was to be implemented for a deliberately difficult vertical slice:

1. one generic struct containing an exact literal and reference field;
2. a generic method specialized twice;
3. a raising call inside `try/finally`;
4. a move followed by deterministic drop on each normal/error edge;
5. VM interpretation and LLVM execution from the same `mojito.core` module;
6. canonical print/parse/print and v1-MIR translation;
7. one optimization that removes dead scalar work without changing lifecycle.

This slice stresses every reason to retain a language-aware IR. The pivot is
falsified if Pliron cannot represent and verify it cleanly, if source locations
or lifecycle order become lossy, if conversion totality remains informal, if
the default build acquires LLVM, or if measured overhead is disproportionate.

**Result, 2026-09-30: `PASS-SLICE`, decision `NO`.** All seven items pass
on `assets/extensions/ok/pliron_a1_gate.mojo`. Four of the five falsifiers
were tested and did not fire: representation and verification, locations
and lifecycle order, conversion totality, and default-build isolation. The
fifth fired: measured overhead is disproportionate. The stress input with
64 copies of the gate compiles 1.62 times as slowly under the shadow (1.54
to 1.69), against a limit of 1.20, and peak memory does not move. The
record and its limits are in
[`docs/notes/pliron-a1.md`](notes/pliron-a1.md); the corpus aggregate was
not measured.

The slice is a vertical proof. It is not Stage A1's exit, which asks for
every canonical fixture and a corpus budget.

## Final assessment

Pliron is up to being **Mojito's** required IR framework, provided Mojito wants
an extensible Rust-native middle end and accepts ownership of its dialects,
passes, tooling, and some upstream framework work. It is not currently up to
being **MLIR in general**, so adopting it does not by itself make Mojito
architecturally or operationally equivalent to Mojo's MLIR-based heterogeneous
stack — that equivalence is the goal this plan serves in part, not something
one framework choice delivers.

Option A is feasible because Mojito's scope is narrower and the existing MIR,
VM, native ABI, and differential corpus provide unusually strong migration
oracles. The recommended commitment point is A4, not today: first prove that a
Pliron `mojito.core` can replace the current MIR representation without losing
semantic clarity, artifact stability, diagnostics, or build isolation. Since
2026-12-17 that point is R3256 (W1.32), and what has to be proven first is the rest
of stage W1.

## Primary sources

- Pliron repository and status: <https://github.com/pliron-org/pliron>
- Pliron API documentation: <https://pliron-org.github.io/pliron/>
- CUDA Oxide pipeline/status: <https://github.com/NVlabs/cuda-oxide>
- CubeCL current architecture: <https://github.com/tracel-ai/cubecl>
- MLIR language reference: <https://mlir.llvm.org/docs/LangRef/>
- MLIR dialect conversion: <https://mlir.llvm.org/docs/DialectConversion/>
- MLIR data layout: <https://mlir.llvm.org/docs/DataLayout/>
- MLIR LLVM target: <https://mlir.llvm.org/docs/TargetLLVMIR/>
- Mojo inline MLIR reference: <https://mojolang.static.modular.com/docs/reference/inline-mlir/>
- Modular Mojo FAQ: <https://docs.modular.com/stable/mojo/faq/>
