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
`waist-w5` (W5). The three questions that plan had to answer:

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

`CheckedProgram` remains the language-semantic handoff. Pliron becomes the
required representation framework below that boundary. The register VM remains
the executable oracle, but it eventually loads verified `kgen.func` ops rather
than a parallel Rust MIR object model. Ownership and drop elaboration remain
Mojito passes; moving their IR storage into Pliron does not move their language
policy into Pliron.

The current textual `.mir` contract is preserved through migration and then
versioned into the canonical textual form of the dialects. Existing artifacts
continue to load through a compatibility parser. This stage is not
Mojo's reported parser-direct-to-MLIR frontend: Mojito retains its AST,
`CheckedProgram`, and explicit semantic checks, which are useful correctness
boundaries and are not what this migration is for. Closing that part of the
distance to Mojo is a later question (`docs/pliron-future.md`), not a settled
difference.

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
| `mojito.abi` | none | Upstream goes from `kgen` and `pop` to `llvm` directly. Step 3's passes do, by `mojito_native_core`'s layout. |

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

### Stages W1 to W5

A2 to A7 planned one switch to a monomorphic core. These replace them, from
the back of the pipeline to the front.

| Stage | What it does | Replaces | Needs bytecode |
|---|---|---|---|
| W1 | The post-elaboration passes, the elaborator, and the VM's loader run on `kgen.func` | A2, A4, A5, and part of A6 | no |
| W2 | The pre-elaboration pipeline runs on `kgen.generator` | the rest of A6, and the missing parametric layer | no |
| W3 | Ownership, drop elaboration, and `lower-lit` run on `lit` | A3 | no |
| W4 | The checked program lowers straight to `lit`, and MIR is retired | A7 | no |
| W5 | Packages hold a `lit.package` | none | **yes** |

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
   `mojito-checked`, `mojito-common`, `mojito-hir`, `mojito-ir`,
   `mojito-symbol`, `mojito-types`, `mojito-dialect`, and `pliron`, every
   edge pointing up the crate list, and never on `mojito-mir`, so the rule
   that it builds no MIR instruction is Cargo's. The root depends on it.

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

The AST and `CheckedProgram` stay. R3287 (W4.12) plans what that still leaves
between Mojito and upstream.

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W4.1 | R3276 (landed 2026-12-21) | Move what the dialects need of MIR below both crates. Corrects W4.2 to W4.12 first. Landed as the declarations' move: `MirDeclarations` with its lookups and type facts, `ImportedDeclarations` and `link_declarations` (MIR's `link.rs`, deleted), `Signature`, `CollectorParams` and `ListDecls`, and the type helpers they read (`struct_instance_in`, `entry_parameter_ty`, `receiver_value_ty`, `addressed_receiver`, `has_no_destructor`) are `mojito_checked::declarations`, `Declarations` re-exported as `mir::MirDeclarations`; a MIR body types a `Signature`'s receiver and collectors through `mir::BodySignature`, and any other reader through `Signature::param_ty_with`. `witness_requirement` takes the trait and requirement in place of a `MirWitness`. The symbol facts the dialects read through MIR are read where they live: `MODULE_INITIALIZER` and the removed-argument symbols from `mojito-symbol` (a new edge of `mojito-dialect`, above it), `requirement_method` moved there, and `operator_method` is `InfixOp::operator_method`. Contrary to the entry, the rest is more than one session: the ops' value types (R3386, landed 2026-12-21 as the `mojito-ir` crate, directly below `mojito-mir`), the shared ownership rules (R3387, landed 2026-12-21 into `mojito-ir`) and call, inlining, and folding rules (R3390, landed 2026-12-21 into `mojito-ir`), the passes that still compute through MIR instructions (R3388, before W4.11), and the elaborator's specializer, which reads MIR bodies, the receiver's type among them (R3389, before W4.11). W4.2 to W4.9 now build the `mojito` gap ops too, which W3 left in the import. | Only import and export need `mojito-mir` (R3386, R3387, R3390, R3388). | W3.12 |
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
| W4.4 | R3279 (landed 2026-12-21) | Literals, operators, and conditional expressions. Landed in the emitter as `Emitter::constant` (`constant_at`: a `kgen.param_constant` typed by `Const::value_ty`, which `constant_at` and `close_register_types` now share from `mojito-ir`), `param_constant` (`param_value_register`: a closed value's constant else the parameter constant, then its materializations at the node's type and at `literal_target`), `materialize` and `materialize_at` (`materialize_literal` and `materialize_register`: a `SIMD`'s `mojito.literal_materialize` of its storage and the `kgen.struct_create` over it, at a binding, a write, a `return`, and a field store; `literal_materializes_to` moved to `mojito-types`), `__is_run_in_comptime_interpreter`, and `call_result_operand` (`result_storage`'s constant rule: a constant a store or an operator takes, of a type owning droppable storage, held in its `$call_result_tmp_r` slot and forwarded); and in a new module, `operators.rs`, as `prefix` and `infix` (the built-in `pop` op, `index` op, or `mojito.operator_call` gap through the import's now-public `binary_op` and `unary_op`, a place operand's read and a call-result forward moved to the operator's setup as `defer_to_setup` moves them), `short_circuit` (`and`/`or` of a `Bool` result), `truth` (`scalar_truth`), and `conditional` (`ternary` and `conditional_into_slot`: a register-passable result yielded by `hlcf.if` or `hlcf.comptime.if`, any other moved by each arm into a typed `$sc` slot, through a temporary unless the arm transfers). Every value is typed where it is built, and the `$sc` slots at their `lit.var.decl`. Contrary to the entry: every corpus `hir.eval` evaluates a call (R3281); an operator a struct's dunder answers (`operator.dunder`), a chained comparison, a membership test, a `__bool__` test, and an `and`/`or` whose result is its operand's own value are method calls (R3282); nothing re-types an emitted value, since the emitter never ran `close_register_types`. | `tests/emit_test.rs` (`emits_literals_and_parameter_constants`, `emits_literal_materializations`, `emits_builtin_operators`, `emits_short_circuits`, `emits_scalar_truthiness`, `emits_conditional_expressions`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 4,285 of 14,741 bodies identically (3,426 before), none differing; `tests/heavy/emit.rs`'s `EMITTED` ratchet is raised to 4,285. | W4.3 |
| W4.5 | R3280 (landed 2026-12-21) | Member reads, function values, and parameter reads. Landed in the emitter as `member_read` (`member_expr` over `pure_field_place`: a `lit.ref.load` of the field's place, `load_place`, which `alias_read` now shares, then `copy_read`'s `mojito.value_copy` naming the type's `__copyinit__` where the check copies it, so `name_constructors` has nothing left to name for it; and a pointer's `_mlir_value`, `pointer_convert`, through the import's `pointer_conversion`), `callable_constant` (`access_family`'s guard and `callable_constant`: `Const::Function` or `Const::FunctionInstance` with the bracket's arguments and `static_value_receiver`), `name_read`'s function names (`identifier_read`'s `callable_target` and `overloads.is_function` arms, `function_name`), and the receiver and constant of a `ParamMember` or `DtypeConstant` (`lower_parameter_receiver`, `lower_dtype_constant`, `dtype_slot_register`). `callable_target`, `resolved_callable`, `selected_call`, `static_receiver`, and `static_value_receiver` moved to `CheckedOp` and `CheckedExpr`. Contrary to the entry: `type_construction.rs` is no lowering (its folds are the elaborator's, R3389), and its constructions are calls (R3281); a subscript read is its accessor's call (R3282, refused as `access.accessor_call`); a member of a call's result needs the call (R3281); `retire_unnamed_registers` needs nothing, since the emitter allocates no register it leaves undefined; the inline MLIR ops, variant ops, address builtins, and subscript and payload places are spelled almost only by the library, which the oracle cannot reach, so they are W4.5a to W4.5c. | `tests/emit_test.rs` (`emits_member_reads`, `emits_callable_constants`, `emits_parameter_reads`, `refuses_what_it_does_not_build`, `refuses_places_and_call_bound_statements`). The census of W4.4 emitted 4,486 of 14,741 bodies identically (4,285 before), none differing; `EMITTED` is raised to 4,486. | W4.4 |
| W4.5a | R3401 | The library's bodies under the emitter's oracle. | A sweep over every package unit, no body differing. | W4.5 |
| W4.5b | R3402 | Inline MLIR ops. | As W4.2, and the library bodies holding them. | W4.5a |
| W4.5c | R3403 | Address builtins, variant storage ops, walrus reads, and subscript and payload places. | As W4.2, and the library's variant bodies. | W4.5a |
| W4.6 | R3281 (landed 2026-12-21) | Direct calls and their results. Landed in the emitter as a new module, `calls.rs`: `Emitter::call` (`call_expr` and `direct_call`: a scalar's nullary construction its zero, `default_scalar_construction`; the operands in source order, `lower_call_arguments` over `bind_call_operands`, each bound as the callee's convention for it binds it; the interior invalidations, `emit_call_invalidations`; the `kgen.call` of the function the check selected, built straight from the dialect's `CallOp`, `FuncSymbolAttr`, and `CallAttr`, `import_ty_args` now public; and a raising call's flag, error slot, and `hlcf.if` error region, `raises` and `error_region`), `call_operand` (`lower_call_operand`: a retained place's mutable `ref.make`, a `mut` parameter's after its referent's read; a `read` in place, an aggregate local's `lit.ref.load` or the place's read, or its immutable `ref.make` by address; a temporary held in its `$call_result_tmp_r` slot, `result_storage`, read by a `read` parameter and forwarded to an owning one), `CallSetup` (`open_call_setup` and `close_call_setup`: setup reads, then forwards, which the operators now share), `copy_construction` (`struct_named_copy`, or `struct_copy`'s call of a declared copy initializer, its arguments by `initializer_arguments`, moved below MIR from `type_construction.rs`'s `struct_arguments`), `external_call` (`lower_external_call`), and `result_storage` and `produced_in_place`. An expression statement's call is `discard_result` (`Emitter::eval`), a call's loans `aggregate_borrows`'s call arm (`call_loans`), and a store's or an operator's operand `operand_c` (`call_result_operand`, over `result_storage`). A binding is in place when a non-raising call is the block's last op, as `lower_bind` decides. Found on the way: a re-raising handler's move had a dummy location where the lowering's register has none (`define_unspanned`). Contrary to the entry: `@implicit` conversions and the loans a call's temporary carries are W4.6a (R3404); reference results, a member of a call's result, and a retained `ref` binding are W4.6b (R3405); a converting raise needs `Error`'s `Writable` pack initializer, the fill's, so it is W4.8a (R3406); keywords, omitted defaults, variadic callees, and display constructions are the fill's (R3283), and a local or bound callee and an initializer witness R3282's; the setup's ranking in contract order met no call in the corpus that needs it. | `tests/emit_test.rs` (`emits_direct_calls`, `emits_raising_calls`, `emits_copy_constructions`, `emits_external_calls`, `emits_initializer_frames`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` (R3369) emitted 5,995 of 14,741 bodies identically (4,486 before), none differing; the call refusals left are `call.variadic` (2,643), `eval.MethodCall` (705), `call.keywords` (416), `call.display` (219), `call.indirect` (115), `bind.call_loans` (66), `call.omitted` (43), and `call.witness` (42). `EMITTED` is raised to 5,995. | W4.5 |
| W4.6a | R3404 (landed 2026-12-21) | `@implicit` conversions, and the temporaries a by-address `read` takes. Landed in the emitter as a new module, `conversions.rs`: `Emitter::conversion` (`construct_value` and `apply_conversion`: an owned source's value, a source literal materialized at the constructor's parameter, a `@__nonmaterializable` source's materialization, `materialize_conversion_source`, then the constructor's `kgen.call`, numbered before its raise flag), `read_source` (`read_conversion_source` and `read_in_place`: a named place's `ref.make` where its read would be, a temporary's call-result slot, or a `$mat_r` slot, `materialize_operand_in_slot`), `view_conversion` (`borrowed_conversion_source`: the borrowed place's `ref.make`, after the dead read through a reference parameter; the result held in `$conv_view_r` or its call-result slot with the borrow's loan, `held_result`), `materialized_conversion` and `materialized_operand` (`materialize_borrow_slot` and `read_borrow_slot`, `nominal_string_view_source` as `nominal_string_view`), `view_loans` and the conversion arms of `aggregate_borrows` (`conversion_view_loans`), and `materialize_in_slot` and `owned_temporary`. `calls.rs` gains a conversion operand's temporary path, `loaned_call_result`, `materialize_operand` for a by-address `read` of a temporary no storage holds, a transfer bound to a `read` lending its operand's place, and the conversion arm of `indirect_result`; the `kgen.call` build is factored into `callee_symbol` and `call_op`, shared with `Emitter::call`. `place_handle_ty` now narrows as the lowering's does, by the frame's `read` parameters and its `ref` parameters' origin binders (`Emitter::read_params`, `handle_binders`). The `$mat_r` and `$conv_view_r` prefixes move below MIR (`mojito_ir::slots::MATERIALIZED_SLOT`, `VIEW_SLOT`). Contrary to the entry: the loans of a construction's, a view's, or a pointer's call result, and the argument anchor, are a session of their own (W4.6a′, R3407); `bind.aggregate_borrow` is a method call's borrows (R3282); most of `arg.read_address` reads through a `ref` binding, a reference parameter, a reference result, or a pointee (R3405, relabeled `arg.read_alias`); a conversion through a constructor with a defaulted parameter is the fill's (R3283), and one through a variadic constructor (`raise 3` through `Error`'s `Writable` pack) R3282's; no corpus body reached the setup-deferred register-passable conversion or the lifted-body `bind_comptime_memory` arm, which is refused (`materialized.lifted`). | `tests/emit_test.rs` (`emits_implicit_conversions`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,098 of 14,741 bodies identically (5,995 before), none differing; the refusals of this slice's neighbors left are `bind.call_loans` (72), `arg.retained_alias` (23), `arg.read_alias` (20), `bind.aggregate_borrow` (10), `conversion.variadic` (2), and `conversion.omitted` (1). `EMITTED` is raised to 6,098. | W4.6 |
| W4.6a′ | R3407 (landed 2026-12-21) | The loans a construction's, a view's, or an origin-bearing pointer's call result carries, and the argument anchor of a loan-carrying temporary. Landed in the emitter as a new module, `loans.rs`: `aggregate_borrows`, moved from `stmts.rs`, whose operand walk now peels the uses, temporaries, and assertions `Node::new` folds (`Emitter::lent`), so a materialized temporary no slot holds carries its operand's loans and any other implicit operation, a literal's `Materialize` included, carries none; and `call_loans`, the call arm of `aggregate_borrows_unmaterialized` in its order: a construction's (`construction_loans`, `construction_origin_loans`), a view result's (`view_result_loans`: its arguments' loans, else `node_interior_loans` and a whole loan of each `lends_to_view` place), an origin-bearing pointer's (`pointer_origin_loans`), then `result_argument_borrows`. An `external_call`'s result carries none, as the lowering's fallthrough gives it. The rules that read only the owner-to-slot and slot-type tables move below MIR and are shared: `mojito_ir::origin_loans::{borrowed_ref_arguments, is_construction, place_fields, source_within, origin_places, construction_origin_places, interior_origin, pointer_place_loan, pointer_origin_loans, view_type_interior_loans}`, to which `Flatten::mir_interior_origin`, `pointer_place_loan`, `pointer_origin_loans`, and `view_type_interior_loans` delegate. `calls.rs` gains the argument anchor (`Emitter::anchor`: `anchor_temporary_argument` and `anchor_borrowing_argument`), decided once the operand is built and `result_storage` declines it, under `Emitter::anchors_allowed` (`allow_argument_anchors`, set per call's operands and cleared in a `try` part): a temporary returned through memory anchors in its call-result slot, any other in an `$arg_loan_r<N>` slot (`mojito_ir::slots::ARG_LOAN_SLOT`) read back, or passed as its reference to a by-address `read`, and kept alive by `Emitter::flush_anchors` (`flush_argument_anchors`) at an instruction's end, after an `if`'s or `elif`'s condition, before a binding's or a field store's store, after a return's or raise's operand, and at a conditional or `and`/`or` arm's end; `in_region` keeps the anchors pending outside a region past it, as the lowering's `region` does. A `Read` conversion's hidden `$mat_r` slot is now made after its constructor's result is numbered, as `apply_conversion` makes it. Contrary to the entry: `pointer_field_view_returned`'s and `assign_plain_named_view_over_source`'s `main` call `print` (R3282), so crafted probes pin the view and pointer arms; the memory form of the anchor is a call-result slot, not `$arg_loan_r`; every corpus anchor is a method call's result (R3282), so crafted probes pin each form and flush point; the pointer arm has no corpus site. | `tests/emit_test.rs` (`emits_call_result_loans`, over `CALL_LOANS` and `construction_lent_mut_converts_to_immutable`'s `Box.read` and `Box.mutated`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,108 of 14,741 bodies identically (6,098 before), none differing; no `bind.*` or `arg.anchor` refusal is left, and the 72 bodies `bind.call_loans` refused now stop at `call.variadic` (29), `eval.MethodCall` (10), `call.keywords` (9), `expr.MethodCall` (5), `arg.retained_alias` (3), and other open entries' labels. `EMITTED` is raised to 6,108. | W4.6a |
| W4.6b | R3405 (landed 2026-12-21) | A call's reference result. Landed in the emitter as a new module, `references.rs`: `Emitter::read_reference` (the `ReadReference` a use peels to, as `Node::new` does), `reference_handle` (the direct call built by `Emitter::call_returning` with its result typed as the `!lit.ref`), `reference_result_place` (`materialize_call_reference_place`: the handle held in a hidden `$call_ref_r<N>` slot, `mojito_ir::slots::CALL_REF_SLOT`, bound as a `ref` binding, `Emitter::bind_reference`, with the loans `loans.establish` records of the reference's origin places, `checked_places` over the callee's interior reference), `reference_value` (the referent's load and its copy unless the check reads it without one), and `reference_binding` (a `ref` declaration of the bare result storing the handle in its own slot, its loans from the call's argument places). `places.rs` gains `Emitter::lvalue`, which builds a place rooted at a reference result, and `reaches_reference_result`; `calls.rs` defers a reference result an operand reads as a value to its consumer's setup, after the setup's other reads (`AwaitedSetup`, `CallSetup::defer_after`), retains a place below one or a whole reference parameter through its handle (`retained_operand`), and passes a place below one to a by-address `read`; `exprs.rs` reads, returns, and projects a reference result, typing a read as the checked node's type; `stmts.rs` stores through one, discards one, binds one, and writes a register-passable referent through a `Ref`-typed slot; `loans.rs`'s `lent` passes a read reference through as any call. The loan rules the lowering's `materialize_call_reference_place` and its `ref` declarations share move below MIR: `mojito_ir::origin_loans::{reference_origin_places, interior_path, reference_loan_mutable, reference_binding_loans}`. Contrary to the entry: a reference an accessor (222), a method (31), or an address builtin (7) returns is the method calls' (R3282) or the fill's (R3403); a place a reference binding, a reference parameter, or a `$seq` binding reaches, passed by address or retained, is W4.6b′ (R3408); a member of a call's owned result, a `ref` binding of a temporary, and a materialized parameter constant are W4.6b″ (R3409); a write through a `Ref`-typed slot whose referent needs a destructor is refused (`bind.destroy_pointee`, R3403). | `tests/emit_test.rs` (`emits_call_reference_results`, over `CALL_REFERENCES`, `ref_return_call_result_field`, `always_inline_nodebug_reference_results`, and `raw_list_binder_typelist`; `refuses_places_and_call_bound_statements`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,134 of 14,741 bodies identically (6,108 before), none differing; the refusals of this slice's neighbors left are `reference.accessor` (222), `reference.method` (31), `arg.retained_alias` (25), `arg.read_alias` (13), `place.Call` (10), `reference.address` (7), and `ref.materialized` (2). `EMITTED` is raised to 6,134. | W4.6a |
| W4.6b′ | R3408 (landed 2026-12-21) | A place a reference binding, a reference parameter, or a `$seq` binding reaches, passed by address or retained. Landed in `calls.rs` as the counterpart of the lowering's `address_lowered_operand`, one arm per lowering arm: a read by address becomes the place's `ref.make` where its read lies, originating in the `ref` binding it is reached through (`address_definition`'s `LoadPlace` arm; `places::read_origin`); a whole reference parameter's is a fresh `ref.make` after its referent's dead read (`place_address`; `Emitter::addressed_read`); and a `ref` binding of a call's reference result forwards the handle it holds, its read numbered, its handle built unread, then the stored handle's `ref.make` in the read's stead (`forward_stored_handle`; `Emitter::stored_handle_operand`, over `Emitter::slot_handle`, the prefix it shares with a reference read). A retained place always passes its mutable reference (`retained_operand`), as the lowering's `retains_place` takes precedence over a `read`. The sibling sites take the same arms: a `read` conversion's source (`read_source`, its whole-parameter reference built after the constructor's result is numbered, `conversions::ReadSource`), a view conversion's borrowed source (`view_conversion`), and a `copy=` construction's (`copy_construction`). `stored_handle` and `StoredHandle` move below MIR, to `mojito_ir::place`. The lowering's `copy_construction_keywords` typed a holding place's read as the reference it holds, so `address_operand` took it for an address already and `P(copy=h)` after `ref h = p_of(p)` read uninitialized memory; it is typed as the referent now, and the operand forwards the stored handle. Contrary to the entry: no corpus site reaches the stored-handle arm (`REFERENCE_OPERANDS`'s `result_*` bodies do); a whole `mut` parameter passed to a by-address `read` (`viewl`) needs the dead read; 18 of the 25 `arg.retained_alias` sites were retained reads refused in `place_read`; and the `$seq` bodies (`pair_sum`, four `match_sequence_*` `main`s) and `copyable_iterator_reference_aggregate`'s `main` now stop at R3282's method, accessor, and variadic calls. The by-address setup read's refusal is renamed `arg.setup_by_address`; a copy read by address is `arg.read_copy`, and a place no reference reaches read by address away from the setup `arg.read_unreached` (no corpus body). | `tests/emit_test.rs` (`emits_operands_a_reference_reaches`, over `REFERENCE_OPERANDS`, `origin_of_argument_mut_slot`, `rebind_assignment`, `template_method_reference_local`, `template_method_reference_argument`, and `template_view_over_loan_carrying_argument`; `refuses_places_and_call_bound_statements` for `pair_sum` and `match_sequence_fixed_length`'s `main`); `tests/evaluator_test.rs` (`copy_construction_of_a_reference_result_binding_copies_its_referent`). A census over every `assets/ok` and `assets/ownership_ok` program emitted 6,165 of 14,741 bodies identically (6,134 before), none differing; only the 38 sites changed label. `EMITTED` is raised to 6,165. | W4.6b |
| W4.6b″ | R3409 (landed 2026-12-21) | A member of a call's owned result, a `ref` binding of a temporary, and a materialized parameter constant. Landed in the emitter as the lowering's arms, as upstream holds an expression temporary in an anonymous `lit.var.decl` and projects or borrows it there. `places.rs`: a member's object that is an owned temporary (`temporary_root`, the counterpart of `temporary_root_place`'s test over `Node::is_fresh_temporary`: a fresh temporary, `conversions::fresh_temporary`, or a parameter constant, no reference result, not materialized) roots the place at its storage (`temporary_root_place`, over `expr_c`): a memory-only conditional expression with no borrow over it in its own result slot (`Emitter::conditional_into_slot`, split out of `conditional` in `operators.rs`, the counterpart of `conditional_result_slot`), a result returned through memory in its call-result slot (`result_storage`, `loaned_call_result`, now public), and any other value in a `$mat_r<N>` slot (`temporary_slot`, `temporary_storage`'s arm); `Emitter::rooted_at_temporary` tells `member_read` to copy such a field typed as the node with no origin (`load_temporary_field`). `used` stops at a materialized temporary whose owner's slot is stored, and `place_in` roots its place there (`place_unrebound`'s materialized arm). `stmts.rs`'s `materialized_binding` is the `RefDecl` materialized branch: the temporary stored once in its owner's slot with the dead mutable `ref.make` `reference_handle`'s materialized-owner arm builds (`Emitter::materialized_operand`), the core's interior invalidations, then the place bound as before (`bind_place`, split out of `ref_declaration`). `exprs.rs`'s `implicit_value` reads a `MaterializeTemporary`, and a copy over one, as its operand's value, as the lowering folds both. Contrary to the entry: of the 10 `place.Call` bodies 6 emit (`mk`, `keep`, `mkf`, `mkg`, `make`, `spread`), and `dup` stops at `call.keywords` (R3283), `initializer_value`'s `run` at `call.indirect`, `guard_statement`'s `temporary_field_guard` at `operator.dunder`, and `temporary_field_read_drop_order`'s `main` at `call.variadic` (R3282); neither `ref.materialized` corpus body emits (`ref_binding_temporary_source`'s `main` stops at `call.variadic`, `ref_binding_owned_subscript_result`'s at `access.accessor_call`, R3282); of the 3 `expr.implicit.Copy` bodies only `pick` was this slice's (`getattr_param_member`'s `via` copies an `Invoke`, R3282; `walrus_place_targets`' `P.bump` is R3403's walrus), and it needs no slot; a materialized parameter constant's place has no site left (R3404's `materialized_operand` builds the operand, and `Color.RED.v` folds at the check); a memory-only conditional expression's own result slot was needed. The value arm moves the 81 `expr.implicit.MaterializeTemporary` bodies of R3398 on to `hir.get_iter` (69), `expr.MethodCall` (9), `operator.dunder` (2), and `call.variadic` (1). | `tests/emit_test.rs` (`emits_temporaries`, over `TEMPORARIES`, `construction_unread_struct_parameter_instances`, `fieldwise_constructor_instances`, `inlined_constructor_unread_struct_parameter`, `explicit_initializer_call`, and `struct_value_member_runtime_read`; `refuses_places_and_call_bound_statements` for `getattr_param_member`'s `via`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 6,172 of 14,741 bodies identically (6,165 before), none differing. `EMITTED` is raised to 6,172. | W4.6b |
| W4.7 | R3282 (landed 2026-12-21) | Method calls. Landed in the emitter as a new module, `methods.rs`: `Emitter::method_call` and `Emitter::operator_call` build a call of the method the check resolved, its operator dunders included (`ordinary_method_call`, and `reflected_operator_call` with its right operand the receiver and its left one evaluated first), as the `kgen.call` `call_resolved_methods` makes of the lowering's `call.method`, the receiver its first operand. The receiver (`lower_setup_receiver`, `lower_method_receiver`, `address_receiver`) is a place's read, its `mojito.ref_make` where the method takes it by address, of the place a stored reference is for a `ref` binding, typed immutable where a `ref self` call does not write through it (`lend_immutably`), or a temporary held in its call-result slot or anchored with its loans in a `$view_recv_r<N>` slot; a receiver read by value is read at the setup ahead of the arguments (`CallSetup::defer_first`). The loans a method's result carries are `aggregate_borrows`' method arm (`method_loans`). Shared rather than copied: `OperandBinding`, `receiver_by_address`, `reads_receiver_by_value`, and `lends_receiver_immutably` moved below MIR (`mojito_ir::call_bindings`), and `VIEW_RECEIVER_SLOT` (`mojito_ir::slots`). Found on the way: a call operand converting a place the setup reads is read whole at the setup, and a parameter constant read in place takes its call-result slot, as the lowering's `defer_to_setup` and `lower_borrowed_name_read` do. Contrary to the entry: calls through a bound, initializer witnesses, function values, accessor reads and references, truthiness tests, chained comparisons, the variadic frame, and variadic collectors are W4.7a to W4.7f and W4.8′; parameterized method calls needed nothing beyond the direct call's instantiated arguments. | `tests/emit_test.rs` (`emits_method_calls`, `refuses_what_it_does_not_build`). A census over every `assets/ok` and `assets/ownership_ok` program but those too slow in the debug build emitted 7,916 of 14,741 bodies identically (6,172 before), none differing and none emitted before now refused. `EMITTED` is raised to 7,916. | W4.6b |
| W4.7a | R3410 (landed 2026-12-21) | Static, elided-receiver, and consuming method calls, and a materialized or rebound receiver. Landed in `methods.rs`: a static method's call (`Emitter::static_method_call`, the lowering's `static_method_call`, its target `{type}.{method}` when the check named none) and one through a value whose receiver the check elided (`elided_receiver_call`, `lower_elided_receiver_call`) are the call of the declared function, built by the direct call's own emission (`Emitter::function_call`, factored out of `call_returning`) with the spelled type's instance as the `kgen.call`'s receiver. A `var` receiver is the owned call operand an owned argument is; a `deinit` one (`consuming_receiver`, `consumed_copy`: `consume_receiver`, `copy_consuming_receiver`, `consumed_copy`) is the mutable reference to the storage it consumes, the value moved out of it when register-passable, or a copy the check made, held in a call-result slot when it owns droppable storage; a `^` of a read receiver lends its operand's place. A materialized receiver is held in its owner's slot, a field of an expression temporary is its value, and a `rebind` receiver is its place's rebind step or a call's result typed as the rebind's operand and rebound (`rebound_receiver`, `Emitter::rebound_value`). Shared rather than copied: `MirPlace::rebound` and `lends_parameter_immutably`, which makes a `deinit` parameter's reference immutable in the emitter as in the lowering (R3419 asks whether upstream agrees). Contrary to the entry: parameterized method calls (`parameterized_method_call`) were left by R3282 and hidden under `expr.Invoke`; they are relabeled `method.parameterized` and filed as R3418. | `tests/emit_test.rs` (`emits_static_method_calls`, `emits_consuming_method_calls`, `emits_materialized_and_rebound_receivers`). The census emitted 8,049 bodies identically (7,916 before), none differing and none emitted before now refused; 133 of the 180 bodies first refused at the entry's labels, the other 47 stopping at labels other entries own. `EMITTED` is raised to 8,049. | W4.7 |
| W4.7a′ | R3418 | Parameterized method calls (`recv.m[P](args)`, `T.m[P](args)`). | As W4.2. | W4.7a |
| W4.7b | R3411 (landed 2026-12-21) | A call's transfers of its arguments' loans. Landed in `loans.rs` as the counterpart of the lowering's `install_call_transfers`: `Emitter::transfer_roots` finds each `Receiver` or `Argument(i)` destination's root as the place the lowering's operand builders return (a destination without a place of its own is refused as `call.transfer_destination`, which no corpus or library site reaches), and `Emitter::install_call_transfers` establishes, per transfer, the loans its destination domain (the root whole, or the interior path below it, kept in the new `transfer_domain_loans`, which `try_part` saves and restores beside `aggregate_loans`) holds with the ones it adds. The install runs inside the call's own emission, `Emitter::call_op`, after the `kgen.call` and before its error region, as the lowering orders them; an `external_call`'s follows its op. `Emitter::establish_loans_into` (`places.rs`) builds the `loans.establish` as the import does: an interior loan's root, then the destination domain's, as root operands, and the marker originating in the destination; the `loan.interior` refusal is gone, so every caller builds interior loans (R3403's named interior in `lent_to_view` aside). Shared rather than copied, in `mojito_ir::origin_loans`: `anchors_call_arguments` (the direct and external calls now take its transfers half too), `transfer_destination` (the parameter-rooted skip), `transferred_loans` (the merge), and `TransferDomains`. Contrary to the entry: static, elided-receiver, and static parameterized calls install no transfers in the lowering, so the emitter's install none; two of its three probes transfer into `self.items`, a parameter root that installs nothing; and its third, `bundled_instance_loan_carrying_argument`'s `run`, stops next at `stmt.AugAssign` (R3397), so `transferred_view_loan_stays_shared`'s `from_read_parameter` and the crafted `filled` and `pushed` pin an installed loan instead. Planning found a check-side over-approximation, a copied list element keeping a loan on its list's elements, filed as R3420. | `tests/emit_test.rs` (`emits_call_transfers`). The census emitted 8,086 bodies identically (8,049 before), none differing and none emitted before now refused; 37 of the 45 bodies first refused at `call.transfers` emit, the other 8 stopping at `reference.accessor` (R3415), `stmt.AugAssign` (R3397), `call.keywords` (R3283), and `call.variadic` (R3417), and the five bodies refused at `loan.interior` move to `call.variadic`, `store.setter`, and `stmt.AugAssign`. `EMITTED` is raised to 8,086. | W4.7a |
| W4.7c | R3412 (landed 2026-12-21) | Calls through a trait bound, initializer witnesses, and membership tests. Landed in `methods.rs` and `calls.rs`: `member_call` picks the callee at the call site, as upstream's `emitCall` does, a declared method's `kgen.call` or, through a bound, the `kgen.call_param` of the requirement's `#kgen.get_witness` (`Emitter::witness_target`), its witness found by `mojito_ir::call_contract::method_witness`, the rule the lowering's `call_witnesses` now shares (with `calls_bound_callee`), its result adapter's constructor named as `name_constructors` names it. `Emitter::call_op` builds either op from a `CallTarget`, and `produced_in_place` counts a witness call with a receiver, as the lowering decides on it while it is still a `call.method`. `Emitter::initializer_witness_call` builds `T()` and `T(copy=x)` (the `copy=` source read shared with `copy_construction`), `Emitter::contains_call` a membership test over a nominal container, `literal_index` an integer literal's `__mlir_index__`, and `implicit_value` folds a copy of a call's result. A field the check copies for a `var` receiver is read and copied as `copy_consuming_receiver` copies it (`field_copy`), which a witness call reaches (`template_method_copied_consuming_receiver`'s `Purse.total`). Contrary to the entry: the `mojito.call_method` gap has no site (every `call.method` the lowering keeps is a `def(...)` bound's `__call__` reached by `f(x)`, R3413's), `index_of` is reached only under a `Pointer` or pack subscript (R3414), the direct result adapter has no corpus or library site and keeps its `method.result_adapter` refusal, and `via` stops next at `method.parameterized` (R3418). Planning found a `Pointer` subscript at a struct `Indexer` failing MIR verification, filed as R3421. | `tests/emit_test.rs` (`emits_calls_through_bounds`, `emits_initializer_witnesses`, `emits_literal_index_conversions`, `emits_membership_tests`, `emits_consuming_method_calls`). The census emitted 8,402 bodies identically (8,086 before), none differing: 276 of the 453 bodies first refused at `method.witness` emit, the rest stopping at `call.variadic` (R3417), `receiver.reference` and `reference.accessor` (R3415), `call.omitted` (R3283), `call.display`, `stmt.AugAssign` (R3397), and `bind.aggregate_borrow`; 38 of the 53 at `call.witness` emit, the rest stopping at `call.variadic`, `call.indirect`, and `stmt.AugAssign`; both `method.mlir_conversion` bodies emit. `EMITTED` is raised to 8,402. | W4.7b |
| W4.7d | R3413 | Calls of a function value. | As W4.2. | W4.7c |
| W4.7e | R3414 (landed 2026-12-21), R3415 (landed 2026-12-22) | A subscript read through its accessor, and the reference an accessor or a method returns. R3414 landed in `subscripts.rs`: `Emitter::subscript_call` builds `a[i]` and `a[i, j]` as the call `a.__getitem__(i)` is, over the method call's receiver and target rules, its raise flag before its result and each index's interior invalidations made unconditionally, as `index_expr` and `multi_index_expr` order them; an accessor taking no run-time index is passed none, carrying the index's expression (`mojito_ir::call_contract::index_parameter`, shared with `record_index_parameter`), and `type_keyed_read` builds `v[T]`; `loans.rs`'s `subscript_loans` gives a view's result its receiver's loans. Two lowering shapes it keeps are `mojo-shape` divergences (R3422, R3423). R3415 landed in `references.rs`: `Emitter::reference_handle` builds an accessor's and a method's call typed as the reference (`subscript_call_returning`, `method_call_returning`); `reference_value` reads a bare handle unless the origin borrows an argument (`reference_borrows_argument`) or the consumer's setup awaits it; `reference_result_place` adds the pointer `shared` flag, a view receiver's loan rewrite, and the setup root-receiver loan over the accessor chain (`place_chain`), its setup read beginning after them; a receiver that is a reference is its place; `method_loans` lends a method's borrowed `ref` arguments as `construction_loans` does; and `index_parameter` reads the compile-time index at its parameter's position among the accessor's own. Reading a reference by its producer's kind is a `mojo-shape` divergence (R3425). | As W4.2. | W4.7c |
| W4.7f | R3416 (landed 2026-12-22) | Truthiness `__bool__` calls, value-result `and`/`or`, and the variadic frame. Landed in `methods.rs`, `operators.rs`, `conversions.rs`, and `emitter.rs`: `Emitter::bool_call` builds a truthiness test's `x.__bool__()` as upstream emits it, an ordinary method call whose receiver the method-call rule builds (`Emitter::receiver`), so the lowering's `truthiness_operand` needs no port, and `bool_call_on` makes the call on a receiver already built, its target from `method_callee` (factored out of `method_target`) and `method_call_target`, which now takes the solved compile-time arguments. `short_circuit` takes the value path under the lowering's own predicate (the left operand a truthiness test or converting, the result not `Bool`): `value_short_circuit` tests the left operand at its own type, a scalar by `mojito.scalar_truth`, any other held in a slot its `__bool__` reads (`hold_tested_operand`), and `short_circuit_into_slot` moves each arm into a result slot, the right arm built first and the left one carrying its loans. `Emitter::convert_value` converts a value already built (`apply_conversion`'s counterpart). The frame types a collector's slot by `mojito_ir::declare::body_parameter_ty`, moved below MIR, records its convention, and counts handle binders over regular parameters only; `indirect_result` counts an accessor's result as a fresh temporary, as `is_fresh_temporary` does. Contrary to the entry: chained comparisons are split to W4.7f′ (R3430), their counterpart being the most intricate the entry named for 7 of its 368 bodies; the probe passing `*args` on is R3417's. Planning found a truthiness test of a memory-only `and`/`or` or conditional result that the lowering passes by value (R3286) and an `or` over two `StringSlice`s of different origins typed `Bool` (a probe on R1962). | `tests/emit_test.rs` (`emits_variadic_frames`, `emits_truthiness_and_value_and_or`), `mojito-ir`'s `body_parameter_ty_binds_each_collector_as_one_aggregate`. The census emitted 8,912 bodies identically (8,756 before), none differing: 141 of the 337 variadic frames emit, the rest stopping at `call.variadic` (R3417), `hir.borrow_iter` and `hir.get_iter` (R3398), `stmt.AugAssign` (R3397), `call.keywords` (R3283), and `frame.nested` (R3284); 14 of the 20 `__bool__` tests and 1 of the 4 value-result `and`/`or`s emit, the rest stopping at `call.variadic`, `call.keywords`, `hir.get_iter`, and `stmt.AugAssign`. `EMITTED` is raised to 8,912. | W4.7e |
| W4.7f′ | R3430 (landed 2026-12-22) | Chained comparisons. Landed first in the lowering (`lower_expr/ctrl.rs`, `lower_expr/expr.rs`): every link is its dunder's method call whatever its receiver's type, typed as the dunder returns (`OperatorContract::result_ty`), `struct_operator_method` deleted; a link through a `where`-refined bound now carries the refined bound, so it calls the requirement as a lone operator does; and an operand a link passes by address passes its place's reference unread, the read converted in place (`chain_link_address`, its `LinkAddress` returning the place a middle so addressed is read again from). A link's sides and each operand's binding move below MIR (`mojito_ir::call_bindings::{chain_link_sides, chain_link_binding, chain_operand_binding, lends_receiver, lends_argument}`). Then in the emitter (`operators.rs`): `Emitter::compare_chain` builds each link in the then arm of an `hlcf.if` on the one before, by the private `chain_link`, `chain_side` (an operand's setup deferral as the lowering's), `chain_address` (a temporary's `$mat_r` slot), and `chain_middle` (the first middle's `$chain_middle_r<N>` slot, a lent or addressed middle's place), a link's adjustments by `Emitter::value_adjustments` (`conversions.rs`), and `transfer` reads through a `read` over its operand. Contrary to the plan: the lowering keeps `read_place` rather than carrying each read's place, and the emitter records the place each read loaded (`Emitter::value_places`) rather than searching for it; a tuple chain stops at `call.variadic` (R3417). Planning found a computed middle passed to its next link by address (R3432). | `tests/emit_test.rs` (`emits_chained_comparisons`, the `a < b < 3` refusal removed), `tests/mir_test.rs` (`bound_chain_links_call_their_requirement`, `chained_comparison_operands_pass_their_address_unread`, and `bound_operator_calls` reading a witness's requirement, which `bound_comparison_names_its_requirement` needed), `mojito-ir`'s `chain_link_mut_argument_lends_its_right_operand`, `reflected_chain_link_swaps_its_lent_operands`, and `chain_middle_taken_by_either_link_is_owned`. The 18 chain fixtures print as before on the VM and natively. The census emitted 8,919 bodies identically (8,912 before), none differing, the 7 `operator.compare_chain` bodies all emitting. `EMITTED` is raised to 8,919. | W4.7f |
| W4.8 | R3283 (landed 2026-12-22) | Keyword arguments. Landed first below MIR: the argument fill's placement rule moves to a new `mojito_ir::call_shape` (`CallShape`, `ShapedCallee`, the old `DefaultedCallee`, `resolve_callee`, `requirement_member`, and the new `place_operands`, the pure core of `place_positionally`, which reports an omitted slot as `Unplaced::LeftOut`, and `subscript_keyword_names`, `Site::of_subscript`'s naming), so the lowering's fill and the emitter share one rule (`mojito_ast::call` stays binding's owner). In the emitter, `CallSetup` holds each read and forward with the argument source it serves and `close_setup` ranks them by the contract's parameter order (`CallSetup::rank`, `close_call_setup`'s ranking; a subscript keeps source order, as the lowering closes it); `function_call` (direct, static, and elided-receiver calls), `member_call`, and `subscript_call_returning` evaluate the keyword operands after the positional ones, in source order (`Emitter::keyword_operands`, `lower_call_keywords`; a subscript's interleaved, as `multi_index_expr` evaluates them), and pass them placed (`Emitter::place_written`, `place_method_operands` against `resolve_callee`, `place_subscript_operands`); a lone `copy=` keyword over a simple place a declared copy initializer takes is read as `copy_construction_keywords` reads it (`copy_source`); interior invalidations run over every written argument and transfers root by parameter over the placed operands. Found on the way, both in `call_operand_at`: a temporary no implicit read wraps (the checker's `ContiguousSlice` of `l[0 : len(l)]`) bound to a by-address `read` was passed by value, and an implicit read's own by-address flag overrode a by-value binding; both now follow the binding, as the lowering's `temporary_operand` and `lower_call_operand` do. The lowering's `multi_index_expr` now makes a keyword subscript argument's interior invalidations too, as upstream's call emission makes every argument's (no corpus text changes). Contrary to the entry: the omitted defaults are split to W4.8b (R3433), the fill numbering their registers and slots after the body's; the collectors stay W4.8′'s; the `ContiguousSlice` bodies needed the by-address fix, not a `result_storage` change; the lowering drops a transfer into a keyword-bound argument (R3434), which no corpus call reaches. | `tests/emit_test.rs` (`emits_keyword_calls`), `mojito-ir`'s `call_shape` tests. The census emitted 9,196 bodies identically (8,919 before), none differing and none emitted before now refused; no `call.keywords` refusal is left, and of the 527 bodies it refused, 277 emit and the rest stop at `call.variadic` (R3417), `expr.Mlir`, `expr.implicit.ParamAssert`, `store.setter`, `call.omitted` (R3433), `stmt.AugAssign`, and other open entries' labels. `EMITTED` is raised to 9,196. | W4.7f′ |
| W4.8b | R3433 (landed 2026-12-22) | Omitted arguments' defaults. Landed first below MIR: the fill's rules move to a new `mojito_ir::call_defaults` (`DefaultBindings`, `Site`'s old `bound` and `self_type` with `close_parameter_type`; `Omitted` and `OmittedDefault`; `omitted_arguments`, now over the call's counts and keyword names; `passes_positionally`, `fill_call`'s choice; `bindings_of` and `passed_bindings`, the passed compile-time arguments a lookup the lowering answers from its `MirParamArg`s and register constants; `requirement_self_bindings`, `close_parameter_type`, `literal_type`, `literal_constant`, `constructed_arguments`, and `omits_any`), so the fill and the emitter share one rule; the fill keeps its builders. In the emitter, a new `defaults.rs`: `Emitter::place_filled` places the written operands and each default, positionally or by name, as the fill does (`FilledCall`), at the four sites that refused (`function_call`, `place_method_operands` against `resolve_callee`, a call through a bound included, `place_subscript_operands`, and an `@implicit` conversion's constructor, `constructor_operands`); `Emitter::filled_defaults` builds each default right before the call op, as upstream fills it while it emits the call (`evaluate_default`, `evaluate_constant`, `materialize`, `bind_temporary`), its values reserved (`Emitter::reserve_filled`, `define_filled`) and numbered after the exits' and before the copy reads', and its `$call_result_tmp_r<N>` slot declared after every other and named once its value is numbered (`Emitter::filled_slot`, `number_pending`). A call without keywords its callee's layout does not bind passes its operands as written, as the fill leaves it; transfers root over `Option<CheckedNodeId>`, a default rooting none. Contrary to the entry: `widen_index` has no counterpart, since the emitter builds an `Index` and a `MultiIndex` as the same accessor call; no default reads a passed compile-time argument at an emitted call, so the emitter passes none; `copyinit_moveinit`'s `Buf.__init__` stops next at `store.setter` (R3397) and `tempfile_mkdtemp`'s `fail_inside` at `joinpath`'s `*pathsegments` (R3417). | `tests/emit_test.rs` (`emits_omitted_defaults`), `mojito-ir`'s `call_defaults` tests. The census emitted 9,239 bodies identically (9,196 before), none differing and none emitted before now refused; no `call.omitted` or `conversion.omitted` refusal is left, and of the 87 bodies they refused, 43 emit and the rest stop at `call.variadic` (R3417), `store.setter` (R3397), `hir.get_iter`, `method.parameterized` (R3418), and `bind.aggregate_borrow`. `EMITTED` is raised to 9,239. | W4.8 |
| W4.8′ | R3417 (landed 2026-12-22) | A direct call's `read` `VariadicPack`. Landed first below MIR: the fill's collector rules move to a new `mojito_ir::collectors` (`CollectedOperands` with `Bound`, which operands a `*args` collector takes; `CollectorKind`, `collector_type`, `element_lit_ref_type`, `element_origin`; `kept_order`, the order its borrowed places are kept live), shared by `call_defaults.rs` and `variadics.rs`, whose output is unchanged. In the emitter, a new `collectors.rs`, upstream's `emitRemainingPosOperands`: `Emitter::collector` turns each collected operand, emitted where the call evaluates it, into its address at the call, right after the defaults (`pack_reference`: a place read where it lies becomes its `mojito.ref_make`, typed by its slot as `copied_variable` types it; a value with no place is bound to a `$pack_element_r<N>` slot), then the `lit.ref.pack.create` and the `VariadicPack`; `Emitter::postlude` keeps the pack's referents live right after the call op (`Postlude`), in `kept_order`. Late values and slots are numbered after the body's (`Emitter::number_late`, `SlotName`), an address leaving its read's register unused. Drop elaboration's `owned_results_of` (`register_ends.rs`) is now public, the emitter's owner rule reading it. Contrary to the plan: only direct, static, and elided-receiver calls are wired; the method, witness, and conversion sites (slice 6) are R3435. Reaching `print`'s pack exposed operand shapes where the emitter's ops differed from the lowering's, fixed here (a by-address `read` of a whole `ref` binding, a member projection out of a temporary's reference result located at its operand, an operator operand's awaited setup, a static method's argument loans, a `Pointer` receiver's mutability) or refused and filed (R3441 and R3463). Three defects the emitter had before were reached for the first time and fixed: a static or elided-receiver method's reference result was typed as its referent (`static_reference_result_argument`), a by-address receiver projected out of a call's temporary was loaded rather than addressed in the temporary's slot (`construction_lent_mut_converts_to_immutable`), and `CallSetup::defer_first` unlinked a forward while it held the block borrowed (`conditional_expression_transfer`, a panic). | `tests/emit_test.rs` (`emits_read_packs`, and refusals of each follow-up's label), `mojito-ir`'s `collectors` tests. The census emitted 11,780 bodies identically (9,239 before), none differing and none emitted before now refused; it refuses `call.display` (290), `call.variadic.list` (161, R3437), `call.variadic.owned_pack` (155, R3436), `call.variadic` (141, R3435), `call.variadic.spread` (63, R3439), `comptime.display` (44, R3438), `collector.owner` (8, R3441), `call.variadic.keywords` (5, R3440), and seven single-digit residue labels. `EMITTED` is raised to 11,780. | W4.8b |
| W4.8″ | R3435 (landed 2026-12-22) | A method's, witness's, and conversion's `read` `VariadicPack`. `Emitter::written_collector` (`calls.rs`) gathers a call's collected written operands for `Emitter::collector`, shared by `function_call` and `member_call`. `place_method_operands` places a variadic method's or requirement's operands as a direct call's (`place_filled_call`), returning the callee and the bindings its collector closes over; `method_lends` and `witness_target` refuse a variadic callee only when the call passes no collector, and a `**kwargs` one as `call.variadic.keywords`. A declared method's collector sits after its receiver in the `kgen.call` (spread + 1); a witness's `kgen.call_param` carries the spread among its arguments, as `call_resolved_methods` and `call_witnesses` place it. A conversion's constructor collecting `*args` (`Error`'s `Writable` pack initializer) takes its source as the collector's one element (`constructor_operands`, `conversions.rs`). | `tests/emit_test.rs` (`emits_method_read_packs`). The census emitted 11,912 bodies identically (11,780 before), none differing and none emitted before now refused; the method sites it reached moved to `call.variadic.list` (R3437, also the variadic subscript accessor), `call.variadic.owned_pack` (R3436), and `call.variadic.keywords` (R3440). `EMITTED` is raised to 11,912. | W4.8′ |
| W4.8a | R3406 (landed 2026-12-22) | A converting raise. A raise edge whose node records a raise conversion converts its error in its error region, as upstream's `emitRaise` converts a raised value to its error slot's type and the lowering's `convert_raised`, `error_region`, and `converted_error` build it: `Emitter::raise_edge` (`calls.rs`) takes each site's conversion beside its raised type, so every caller states one (`raise_conversion` reads a node's; a truthiness test passes its own; the four `@implicit` conversion sites pass none, as `entry.rs` never converts), types the routed slot, then writes the error to a fresh `$edge_error<N>` slot of the edge's own; `error_region` builds `Emitter::converted_error` (`conversions.rs`: the target's `@implicit` constructor called on the slot's immutable reference when it reads the error by address, its collector readdressing it and keeping the slot live, else on the error moved out by `Emitter::move_out_of`, `stmts.rs`), then `Emitter::raise_exit`, now public, routed by the unconverted type. A `try`'s re-raising handler converts by the `try`'s `reraise_conversion` the same way, located at the slot's first store, else at a dummy span, as `reraising_handler` locates it. The handler is built after the `finally`, as the lowering builds it, but the fill numbers a region op's values in region order, so the values its conversion reserves are moved ahead of the `else`'s and the `finally`'s (`Emitter::hoist_fill`, `emitter.rs`); a handler binding a fill slot is refused as `try.reraise_slot`, which no corpus or library body reaches. Contrary to the entry: `try_typed_except_clauses`'s `converts_to_error` is a call's conversion and its `nested_finally` the re-raise's; `call.raise_conversion` refused 8 corpus bodies, not 3; and `typed_then_rest`'s `fs()` raises a `String` converted by moving it into `Error.__init__(String, depth=)`, its default filled. The lowering's seven getter and setter sites (R3397) and a raising built-in operator or compare chain (`operator.raises`, no corpus body) have no emitter site yet; when they land they pass their node's conversion to `raise_edge`. | `tests/emit_test.rs` (`emits_converting_raises`, the `call.raise_conversion` refusal removed). The census emitted 11,920 bodies identically (11,912 before), none differing and none emitted before now refused: of the 9 bodies refused at `call.raise_conversion` or `try.reraise_conversion`, 8 emit and `always_inline_resolved_method_calls`'s `main` stops next at `call.display` (R3438). `EMITTED` is raised to 11,920. | W4.8′, R3435 |
| W4.9 | R3284 (landed 2026-12-22) | Nested functions without storage. Landed first below MIR: the closure analysis moves to a new `mojito_ir::closures` (`NestedNode`, `NestedInfo`, `NestedCapture`, `ClosureStorage`, `analyze_root_children`, `scope_registry`, `capture_parameters`, `storage_parameter`, `nested_handle_binders`, `generic_callable_param_decls`, and `nested_callable_ty`, MIR's old `mir_nested_callable_ty`), read by MIR's `nested.rs` and the emitter; `emit-mir` of the 134 fixtures declaring closures stays byte-identical. Then the emitter's `closures.rs`, upstream's `ClosureEmitter`: a body's frame carries its `ClosureScope` (its starting binders, the registry, and its closures not yet emitted), and the walk emits each closure without storage where its declaration or lambda stands (`Emitter::emit_closure`), its lifted body framed by the generalized `Callable` (`emit_closure_body`) in the scope its declaration sees (the enclosing body's binders, its region's `comptime for` indices, its own, and the inherited registry), each closure the walk never evaluates (a lambda in a compile-time argument) once the walk ends; `emit_unit_with_closures` returns them beside the body (`EmittedUnit`). A call by name is `Emitter::nested_call`, a direct call of the lifted body through `function_call`, and a read by name, a bracket over one, or a lambda is its `mojito.closure_make` (`Emitter::closure_value`). The `frame.nested` refusal is gone; a closure's storage is refused by `closure.*` labels. Contrary to the entry: `callable_values.rs` is a dataflow analysis over lowered MIR, not a lowering (its reader is R3413's); the storage-less capture lowering is dead (R1946); a storage's members are synthesized bodies (R3394); and the emitter still reads the declarations MIR's lowering makes of closures (W4.9e). | `tests/emit_test.rs` (`emits_nested_functions`, `emits_closures_where_declared`, `refuses_closure_storage`). A census over every `assets/ok` and `assets/ownership_ok` program but `nested_overloaded_operator_folds` emitted 12,041 unit bodies identically (11,920 before; 121 of the 333 `frame.nested` bodies) and 268 lifted bodies, none differing and none regressed; the rest of the old `frame.nested` bodies stop at `closure.storage` (86), `stmt.AugAssign` (30), an inflated function value (31), `call.indirect` (20), and `closure.lambda_storage` (15). `tests/heavy/emit.rs` compares every closure emitted and ratchets 12,309. | W4.8b |
| W4.9a | R3452 | An inflated function value (`ImplicitOp::Inflate`). | As W4.2. | — |
| W4.9b | R3448 | A closure's storage built in the enclosing body: its declaration, calls, reads, lambdas, keepalives, and call capture accesses. | As W4.2. | W4.9 |
| W4.9c | R3449 | A closure storage's method framed, its captures read through `self`. | As W4.2. | W4.9b |
| W4.9d | R3450 | A storage's enclosing binders moved to its own over the emitted ops, as `liftClosure` does. | As W4.2. | W4.9c |
| W4.9e | R3453 | Nested functions and closure storages declared before any body. | `emit-mir` byte-identical. | W4.9 |
| W4.9f | R3451 | A storage's synthesized members and `__call__` witness. | As W4.2. | W4.9d, W4.9g |
| W4.9g | R3394 (landed 2026-12-22) | Synthesized members, defaults, compile-time bindings, and lifted functions. `emit_unit` and `emit_module_initializer` return every function a unit lowers to, in the lowering's order (`Emitted`), matching over `UnitFrame::of`; `unit_bodies`, `EmittedUnit`, the `*_with_closures` entry points, and the `frame.synthesized` and `frame.thunk` refusals are gone. `synthesized.rs` frames a fieldwise `__init__` and the lifecycle members and builds them field by field (`Emitter::synthesized_member`); `thunks.rs` lifts each evaluated default (`emit_defaults`) and each compile-time expression (`emit_thunks`) as a body returning one checked expression, whose bindings and temporaries live in compile-time memory. What a body's compile-time names denote and what it lifts moves below MIR to a new `mojito_ir::comptime_thunks`, one rule both read before building an op. A compile-time name is its expression, never a slot or a place (`Emitter::denoted_name`), a display is built where it crosses (`crossing_operand`). Contrary to the entry: the lowering had to change first, since it read such a name as a place at its call's setup and declared a slot nothing used (`setup_read`); a thunk may still stop at another entry's construct, most at `call.display` (R3438). Found on the way: a display bound in an untaken `comptime if` arm, or after a `return`, was lifted and rejected, where upstream emits no dead statement, so dead statements now lift nothing. | `tests/emit_test.rs` (`emits_synthesized_members`, `emits_lifted_defaults`, `emits_comptime_bindings_and_thunks`), `tests/mir_test.rs` (`comptime_name_operand_declares_no_slot`), `tests/comptime_test.rs` (`dead_code_lifts_no_compile_time_expression`). A census over the `assets/ok` and `assets/ownership_ok` programs emits 16,113 functions identically (13,052 before): 2,272 synthesized members, 447 compile-time thunks, 76 defaults, and 266 more bodies and closures. `tests/heavy/emit.rs` now fails on a lowered function no unit emits but a closure storage's, and ratchets 16,174. | W4.9, W4.2a |
| W4.10 | R3285 (landed 2026-12-22) | `.mir` artifacts become canonical dialect text, with a reader for the old version. Landed as artifact format 2 (`docs/artifact-format.md`, `dialect::artifact`): the module of the artifact program's generators and materialized declarations, carrying `mojito.artifact_version<2, 0>`, verified, and printed once in a fresh context. Contrary to this plan, its given names are kept: a value's name `r<N>` is its register (`value_register`), so name-erased text does not read back (R3455). The reader still exports the module to MIR for the elaborator (R3389). Over 32 fixtures and the 13 frozen format 1 artifacts the export's MIR text equals the old artifact's and the program runs alike; the text is 1.28 to 1.40 times format 1's bytes. | Old and new artifacts run alike. | W4.9 |
| W4.11 | R3286 | Retire MIR, its import, and its export, and `lowering_detail::place_for_lowering` with them, once the front end writes each op at its own location. | **No import of any kind remains.** | W4.10, R3388, R3389 |
| W4.12 | R3287 | Plan what is left above `lit`: types and parameters stored twice, and a checked program upstream has no counterpart for. | Its stages are filed. | W4.11 |

#### W5: packages hold a `lit.package`

Upstream's `.mojoc` holds `lit.package` as MLIR bytecode. Nothing before W5
reads or writes a package in the dialects. W1 to W3 import each body from
today's package as the elaboration reaches it, and W4 lowers it from the
package's checked syntax.

| Slice | Entry | Work | Stop condition | Depends |
|---|---|---|---|---|
| W5.1 | R3288 | Write and read a `lit.package` beside today's format. | The standard library round-trips. | W4.11; waits on a Pliron release with a bytecode |
| W5.2 | R3289 | Load one body on first use. A package body's finished pipeline stages (`FinishedPipeline`) become ops then, in the context that loads it. | `hello` reads only the bodies it reaches. | W5.1 |
| W5.3 | R3290 | Delete the old package format. | One format remains. | W5.2 |

#### What is measured and what is estimated

- The slice sizes of W2 to W5 are estimates from line counts. The first entry
  of each stage corrects the stage's other entries against the tree it finds.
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
| Two copies of a pass | a fix lands in one | From R3227 (W1.3) to R3263 (W2.6) a fix goes in both, and the cases both run catch a miss. |
| Criterion 3 still unmet without the import | R3251 (W1.27) measures over 1.20 or 1.30 | Fired: R3251 measured 1.60 in time on the focused lane and 1.65 on the corpus lane, met in heap. The owner made the criterion a measurement (decision 5), so R3255 (W1.31) waits only on R3330's refusal, R3328 landed as an optimization, and R3329 found the rest not worth fixing. Less `place_for_lowering` the corpus lane is at 1.17 ([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md), "What R3251 measured"). |
| False Mojo analogy | architecture expands toward GPU goals ahead of their schedule | scope goals explicitly; add hardware dialects only behind demonstrated programs and funding. |

## Rejected alternatives

- **Immediate replacement of MIR:** too much simultaneous change, destroys the
  oracle boundary, and makes failures impossible to localize.
- **Parser direct to Pliron:** copies a reported Mojo choice without Mojito's
  needs; it would erase valuable AST and checked-semantic seams.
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
