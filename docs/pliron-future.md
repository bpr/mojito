# Pliron as Mojito's Compiler IR Framework: Front-End Feasibility

**Status:** assessment recorded 2026-09-11; the dialect-definition section
added 2026-09-16, its generator recommendation revised 2026-09-17, its
check-order statements brought up to date 2026-09-30, the investigation
reopened 2026-11-09 (see "Direction" below), and its Pliron-side work
taken up 2026-12-11 ("Pliron-side work" below). The goal it serves — an implementation that resembles Mojo's
own — is settled (`docs/architecture.md`). Its staging is scheduled: the
`dialect` and `lowering` tracks of [`docs/roadmap.md`](roadmap.md) hold steps 2
and 3 below, and the `waist` track step 5. The earlier staging, with MIR rather
than Pliron as the parametric IR, is
[`docs/parametric-mir-plan.md`](parametric-mir-plan.md), track `pmir`.

**Companion document.**
[`docs/pliron-backend-pivot-plan.md`](pliron-backend-pivot-plan.md) decides how
Pliron could become the required IR framework *below* `CheckedProgram`, and
stages that migration (A0 and A1, then W1 to W5, commitment point R3256 (W1.32)).
This document asks the
question that plan deliberately leaves out: what would it take for Pliron to be
to Mojito what MLIR is to Mojo, *including above the waist*, and in what order
should the work happen. The two agreed on keeping the AST and `CheckedProgram`
until 2026-12-24, when that plan's stages W6 to W10 were filed to replace the
checked program (R3287). They differ in where the remaining distance to Mojo
actually lies.

## Direction

The project's aim is to recreate Mojo in Rust rather than C++, and in the
long term a Pliron-based substrate should do much or all of the work for
Mojito that MLIR does for Mojo: hold the dialects, verify them stage by stage,
rewrite and lower them, serialize packages, and drive the passes.

The order was chosen on purpose. Rewriting everything onto Pliron at once was
too large a first step, so the first stage made the whole architecture as
Mojo-shaped as it could be without MLIR, with Pliron only as the route to
LLVM. That stage is now largely done: the check order is upstream's, MIR is
parametric with `hlcf`-shaped regions, the pre-elaboration pipeline runs
upstream's passes on generic MIR, the dialect level is library code, and the
representation gaps the `pmir` track consolidated have landed or have their
cores in. With the shape in place, the question of a larger role for Pliron
is reopened (2026-11-09).

The measured obstacle is unchanged: the Stage A1 bridge failed its overhead
budget on the canonical-text round trip
([`docs/non-goals.md`](non-goals.md)). The reopened investigation therefore
starts there. The steps run 1, 2, 3, 5, 4: step 5 needs no bytecode until its
last stage (R3218, 2026-12-17), and the numbers stay because other documents
cite them.

1. A canonical form without a reparse. Pliron 0.20.0 already has one: clone
   into a fresh context, then print (pliron#309). Equality checks need no text
   at all (`operation_hash`). See "Pliron-side work" below. A1's focused lane,
   rerun with a hash in place of the round trip, passes every row: Gate ×64
   1.09, `stdlib_heavy` 1.02 (2026-12-11,
   [`docs/notes/pliron-a1.md`](notes/pliron-a1.md), "Focused lane rerun"). The
   corpus aggregate A1 did not measure remains.
2. An `hlcf`-shaped dialect from MIR's region ops and the uniqued
   parameter-expression attribute ([`docs/notes/param-expr-attributes.md`](notes/param-expr-attributes.md)),
   as a shadow beside MIR checked by round trip. Its decisions, exit
   criteria, and slices are in
   [`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md), its slices in the
   roadmap's `dialect` track, and its code in the LLVM-free
   `crates/mojito-dialect` (a required dependency since R3256), which registers the
   `hlcf`, `kgen`, `lit`, `pop`, `interp`, and `mojito` dialects. A program's
   module, its `kgen.generator` bodies, their declarations, and
   `hlcf.return` round-trip; every other form is refused naming its slice
   (2026-12-11). Its compile-time cost was measured on 2026-12-12: time
   and peak memory pass step 2's budget on both lanes once an erasure
   retires a register's span with its definition (R3107), and since R3111
   every `assets/ok` fixture round-trips, so step 3 may start.
3. Declarative legality (a conversion target and an
   `unrealized_conversion_cast`) and the build-time definition generator
   described under "Defining the dialects", built around a first real
   conversion: upstream's `LowerToLLVMPipeline` from concrete `kgen.func`
   ops to Pliron's `llvm` dialect, beside the MIR-to-LLVM lowering and
   checked against it. Its decisions, exit criteria, and slices are in
   [`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md), its
   slices in the roadmap's `lowering` track. The generator was measured on
   2026-12-17 and again on 2027-01-01, and waits for the Pliron release with
   bytecode (R3291).
4. A Pliron bytecode, so packages can hold dialect IR. Stage W5 of step 5 is
   its only reader, so it comes after the other stages. R3288 (W5.1) waits on a
   Pliron release that carries one. Until then a package holds the types and
   attributes of its declarations' ops in Mojito's own
   (`mojito_dialect::bytecode`), in the shape of MLIR's
   `BytecodeDialectInterface`.
5. Moving the waist, in stages W1 to W5 of
   [`docs/pliron-backend-pivot-plan.md`](pliron-backend-pivot-plan.md), from the
   native lowering upward, its parametric layer included. The slices are the
   roadmap's `waist` track. W1 has the elaborator hand the lowering
   `kgen.func` ops, which ends step 3's import of concrete bodies.

Data layout without LLVM, object emission through `pliron-llvm`, and tooling
can proceed in parallel; parallel passes come last. Generic pieces go to
Pliron upstream as narrow additions rather than a fork; Mojo-specific passes,
including the elaborator, stay in Mojito. Until R3256 (W1.32) lands, the MIR waist
contract in `docs/architecture.md` remains the rule.

### Pliron-side work (taken up 2026-12-11)

Mojito's Pliron fixes are made on one branch per fix, off upstream
[pliron-org/pliron](https://github.com/pliron-org/pliron) `master`, and
proposed upstream from that branch. Mojito builds only against a Pliron
release from crates.io, never such a branch, so whoever clones Mojito needs
nothing else. Until a release carries a fix, Mojito
carries a stand-in of its own, as `mojito.index` stands in for
`builtin.index` (item 4 below, roadmap R3109). Mojito's toolchain follows
what Pliron `master` needs, Rust 1.100.1 (`rust-toolchain.toml`).

**Canonical text needs no Pliron change.** A print-order naming scheme was
built and dropped on 2026-12-11. Issue pliron#203 records that names
deliberately stay stable across transforms, so IR can be compared before and
after a pass, and Pliron already has the tools:
- **Canonical text.** Clone into a fresh context
  (`irbuild::cloning::clone_operation_into_context`, pliron#309, in 0.20.0),
  then print. Equal IR prints identically, whatever built it.
  `NativeModule::plir_text` (`crates/mojito-pliron/src/lib.rs`) does this, on
  demand rather than on every compile.
- **Equality.** `irbuild::equivalence::operation_hash` with
  `IGNORE_LOC_NAMES`, or `operation_eq`. No text at all.

Measured on the `--emit plir` modules of the compile benchmarks: release
build, Rust 1.100.1, median of seven runs, given names erased first. "Old
canonical" is A1's recipe: print, parse into a fresh context, print.

| Input | Ops | Print ms | Parse ms | Old canonical ms | Clone + print ms | `operation_hash` ms |
|---|---|---|---|---|---|---|
| `hello` | 458 | 0.28 | 3.06 | 3.71 | 1.56 | 0.15 |
| `generic` | 977 | 0.61 | 6.64 | 7.82 | 3.27 | 0.34 |
| `tstring` | 1,381 | 0.84 | 8.72 | 10.56 | 4.47 | 0.48 |
| `tuple` | 1,840 | 1.12 | 11.79 | 14.25 | 5.95 | 0.64 |
| `stdlib_heavy` | 9,745 | 5.91 | 61.69 | 75.33 | 29.75 | 3.38 |
| `collections_many` | 57,478 | 35.19 | 387.60 | 483.23 | 187.06 | 20.67 |

Clone-and-print text was identical whichever context history it was cloned
from, on all six. A clone costs about four prints and a hash about half of
one.

What this does to A1's budget:
- Clone and print on every compile, projected from A1's phase medians:
  Gate ×64 near 1.22, just over the 1.20 limit, and `stdlib_heavy` near
  1.15. Not measured: A1's pin lacks pliron#309.
- Hash on every compile, measured by rerunning A1's focused lane
  (2026-12-11): Gate ×64 1.09 and `stdlib_heavy` 1.02, where the round trip
  gave 1.54 and 1.39 in the same run. Every row passes.
- So A1's mistake was doing text work on every compile. Compare by hash,
  and print canonical text only when an artifact is emitted.

The remaining work, in order:

1. **A public enumeration of a dialect's operations** (A1 finding 2:
   `Dialect::ops` is crate-private). Merged upstream as pliron#331
   (2026-12-12), not yet in a release: `Dialect::get`,
   `Dialect::sorted_all`, and `Dialect::op_ids`, `type_ids`, and
   `attr_ids`. Until a release carries it, the inventory test reads the
   registered op names from the crate's source (R3182).
2. **The DCE crash on a block argument queued twice** (roadmap R1265).
   Fixed upstream by the maintainer as pliron#332 (2026-12-12), not yet in a
   release.
3. **Conversion legality:** a legality check after conversion, and an
   `unrealized_conversion_cast`. The legality check is the maintainer's
   pliron#337, merged 2026-12-14, not yet in a release: a checker apart
   from the conversion driver, in place of the owner's dropped branch
   `conversion-target`, which ported MLIR's `ConversionTarget`.
   A `DialectLegality` names the ops, types, and attributes that may
   remain, and `check_dialect_legality` (or `LegalityCheckPass`) walks an
   op and its nested IR, the root included, failing at the first illegal
   one with `InvalidInput`. `apply_dialect_conversion` is unchanged. Casts were
   declined before (pliron#147) for want of a use case that operand type
   history does not cover; the case for them, a value converted in one
   per-dialect pass whose user a later pass converts, is drafted in
   `.mojito/unrealized-conversion-cast-discord.md`, with Mojito's own
   `mojito` dialect cast as the fallback. Step 3's lowering hits the case:
   upstream's `LowerToLLVMPipeline` splits `lower-kgen-to-llvm` from
   `lower-pop-to-llvm` and ends with `reconcile-unrealized-casts`, so
   Mojito carries `mojito.unrealized_conversion_cast` and its
   `reconcile-unrealized-casts` pass (R3186, landed 2026-12-16,
   [`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md),
   decision 5).
4. **MLIR's builtin `index` type** (R3066), which the `dialect` track's
   `TyKind::Index` maps to. Not proposed upstream: a branch adding
   `IndexType` (`builtin.index`) beside the other fieldless builtin types
   was made on 2026-12-11 and deleted unproposed on 2026-12-12. Until a
   release carries `builtin.index`, the dialect types `index` as its own
   `mojito.index` (R3109). An `index` constant is MLIR's `builtin.integer` at
   `index`, which Pliron's `IntegerAttr` cannot be without that type, so
   `mojito.integer <3: index>` stands in for it (R3848) and goes with it.
5. **String symbol names.** MLIR's `sym_name` is any string; Pliron's
   `Identifier` is not, so a MIR symbol (`S.__init__`, `f[Int]`) is
   legalized for `sym_name` and kept whole beside it (`mojito_symbol`).
   Not taken up, and not on Pliron `master` (2026-12-15, R3158).
6. **Per-argument block locations.** MLIR gives each block argument a
   location; Pliron gives the block one, so the dialect fuses one span
   per argument into it. Not taken up, and not on Pliron `master`
   (2026-12-15, R3158).
7. **Op order in a block.** `strictly_precedes_in_block` walked the block
   from one op to the other, so value dominance verified a long block
   quadratically. Merged upstream as pliron#333 (2026-12-13), not yet in a
   release: `OpOrderAnalysis` (`src/analyses/relative_order.rs`) numbers a
   block's ops with gaps, as MLIR's `Operation::isBeforeInBlock` does, but
   caches the numbers in an analysis rather than in each op, and the
   dominance queries take it as an argument. pliron#334 adds
   `BlockOrderAnalysis` for blocks in a region. The owner's branch, which
   cached the index in each op, verified a 36,000-op body in 0.155 s
   rather than 1.06 s. Mojito calls no dominance query directly, so the
   move to the release that carries it changes no Mojito code.
8. **Uniqued locations.** MLIR uniques locations in the context. A
   Pliron op owns its `Location`, which for the dialect is a fused
   location with a boxed metadata attribute per op: about 67 of the
   module's 774 bytes per op, so uniquing would save at most about 60.
   Step 2's memory budget passes without it. Step 3 needed it: in the
   module its lowering reads, locations were 264 of about 811 bytes per
   op, 184,209 ops sharing 7,458 of them, and each conversion copied one
   for every op it wrote. Mojito now carries a stand-in,
   `#mojito.uniqued_loc`, a fused location's attribute that holds a key to
   the context's one copy (R3216, `docs/notes/dialect-lowering.md`
   §Measurement), until a release uniques locations (roadmap R3223). Not
   taken up.
9. **An inlined subprogram's line and linkage name.** pliron-llvm's
   location-driven debug conversion (0.20.0), which native debug
   information has used since R1074, makes the `DISubprogram` of a
   `callsite` frame from its `Named` name alone, at line 0 without a
   linkage name, where the pin gives the callee's `def` line and mangled
   name. It needs a way to carry both on the frame, such as a payload on
   `Named` or a subprogram attribute as MLIR's `FusedLoc<DISubprogram>`.
   Not yet taken up (roadmap R3163).

A1 finding 3 (the string printer and parser disagreeing on escapes) is
fixed in 0.20.0: the printer still uses Rust's `{:?}`, and the parser
(`irfmt::parsers::quoted_string_parse`) accepts every escape it emits,
`\\`, `\"`, `\'`, `\0`, `\n`, `\r`, `\t`, and `\u{…}`.

The rest of this document is the assessment as recorded before that
reopening; its first two recommendations have landed.

## Bottom line

Rearchitecting is technically feasible, but Pliron is not the obstacle, and
adopting it does not by itself produce Mojo's architecture. What makes Mojo's
pipeline Mojo-like is that it type-checks parametric code *before* instantiating
it, and keeps that code as parametric IR. When this was written Mojito did the
reverse: it elaborated the AST first and then checked the concrete clones. That
front-end change is language work that has to happen with or without Pliron. Do
it first, and treat the move to Pliron as a later, optional step.

Both halves have since landed. Mojito checks a template body once with its
parameters symbolic and checks no instance again; what an instance still owes
below the waist is
[`docs/notes/generator-contract.md`](notes/generator-contract.md). The
template reaches HIR and MIR as parametric IR, and `native::mono` elaborates
it for both backends (`docs/parametric-mir-plan.md`).

## What the source notes got wrong

The two notes in `~/markdown` that prompted this assessment have been corrected
in place. The corrections matter because three of them change the conclusion.

- **Mojo does not JIT-compile compile-time code.** The 2025 LLVM Dev Meeting
  talk states that meta-code is "Executed by an IR interpreter" and "supports
  ~arbitrary logic, including malloc".
- **Type checking does not happen during MLIR verification.** It happens in the
  parser, symbolically, before IR generation: "Type check + Generate IR before
  instantiating… Type checking is symbolic instead of concrete." Upstream's
  errors on the probes below even end with "failed to parse the provided Mojo
  source module".
- **Mojo has many dialects, each with a distinct job.** Among them, `lit`
  carries declarations and calls (`lit.fn`, `lit.call`), `kgen` is the meta
  layer (`kgen.param.constant`, `#kgen.param.expr`), `pop` holds
  base operations, and `hlcf` holds structured control flow, compile-time
  (`hlcf.comptime.if`/`for`) as well as run-time; `co`, an
  interpreter dialect, and upstream MLIR dialects sit beside them. The value types
  (`!kgen.simd<size, dtype>`, `!kgen.pointer`, `!kgen.dtype`) belong to `kgen`,
  not `pop`. Parameter expressions live as uniqued typed *attributes*, so type
  equality reduces to canonicalization plus pointer comparison. See
  [Defining the dialects](#defining-the-dialects).
- **Pliron is not rewrite-free.** It ships `irbuild::match_rewrite`, `rewriter`,
  and `dialect_conversion`. Per `docs/notes/pliron-stage0.md` finding 1, only
  MLIR's legality-declaration layer is missing.
- **Pliron has a JIT.** `pliron-llvm` ships an ORC LLJIT wrapper, which Mojito's
  differential harness already uses.
- **The "write a Rust interpreter" path already exists here.** Mojito's register
  VM runs all CTFE: `crates/mojito-comptime/src/comptime/ctfe.rs` builds a
  `VmBackend` and calls `run_function_value` at four sites. The third-party
  `plirun` interpreter is version 0.1.2 with 50 downloads and is not a
  foundation.

## The real obstacle: Mojito checks after it rewrites

Three probes, run against the pinned Mojo (`mojo-2026082605`) and against
Mojito at `a13af11`:

| Probe | Upstream | Mojito |
|---|---|---|
| `var x: Int = "hello"` in the untaken branch of a `comptime if` | rejected | **runs, prints 1** |
| `x.nonexistent()` on a generic `T` in an untaken `comptime if` branch | rejected | **runs, prints ok** |
| `x.nonexistent()` in a generic function that is never called | rejected | rejected |

The first probe:

```mojo
def f[n: Int]() -> Int:
    comptime if n == 0:
        return 1
    else:
        var x: Int = "hello"
        return x


def main():
    print(f[0]())
```

Upstream reports `cannot implicitly convert 'StringLiteral["hello"]' value to
'Int'`. The second probe replaces the body with `x.nonexistent()` on a
`T: Copyable` parameter and a `flag: Bool` that selects the other branch;
upstream reports `'T' value has no attribute 'nonexistent'`. Mojito runs both.

So Mojito accepted invalid Mojo, which broke `AGENTS.md` invariant 1. Resolved
2026-09-16 by source validation (`checker/comptime_validation.rs`,
`docs/architecture.md` §Stage 2): both probes now reject with the
diagnostics above; the pack-keyed remainder is [`docs/roadmap.md`](roadmap.md)
R2.

- **Cause.** `comptime::elaborate` runs before the checker, and dropping untaken
  branches is intended behavior: "a type error in a dropped branch is never
  seen" (`crates/mojito-comptime/src/comptime.rs`, module docs).
- **Stale claim.** `docs/features.md` described clone-and-re-check as "matching
  real Mojo's per-instantiation model". The slides and the third probe show
  upstream checks generic bodies without instantiating them. That sentence has
  been corrected.
- **What Mojo's model requires.** The checker must type-check generic bodies,
  including `comptime if`/`for`, with parameters left symbolic. That needs a
  decision procedure for parameter-expression equality, so that `SIMD[dt, n+1]`
  and `SIMD[dt, 1+n]` are the same type. That problem is the fourth section of
  the 2025 talk. Mojito avoided it by making everything concrete first; the
  parameter-expression layer (`docs/notes/param-expr-attributes.md`) now
  decides it.
- **How far Mojito already was.** Trait-bound generics already got an abstract
  pre-check and ran through erased dispatch, so the machinery was not absent, it
  was bypassed whenever elaboration could specialize. Source validation and
  checked templates have since extended it to the specialized bodies.

## Do you need a high-level dialect?

Yes. Without one, Pliron stays what it is in Mojito today: an LLVM emitter. That
is the current design, and it works.

The three layers needed are the ones the pivot plan already names:
`mojito.semantic` (declarations, calls, places, origins, argument conventions,
the `lit` analog), a parametric layer (`kgen`'s analog: parametric
`if`/`for`/`call` plus parameter-expression attributes, which the pivot plan
does not yet model), and `mojito.core` (base operations, the `pop` analog).
The parametric layer is the piece that is genuinely missing from both the
current compiler and the existing plan, and it is exactly what the front-end
work below produces.

Adopting it reverses decisions the repository has written down. Each is
recorded as the arrangement the code follows today, not as a permanent one —
the goal is to resemble Mojo's implementation, so these are the rules a stage
is expected to move:

- The architecture doc's dialect policy: "Do not reproduce the MIR schema as a
  second operation set."
- `AGENTS.md` invariant 5, which makes MIR the stable waist, and the Start Here
  rule that no backend IR is a required internal layer.
- `docs/architecture.md` Design Goals, which now record the opposite intent:
  not reproducing Mojo's production architecture "is now regarded as a mistake
  that must be corrected".
- The default-lane isolation test, which forbids Pliron in the default build.
  This one is only policy: Pliron core is pure Rust (slotmap, downcast-rs,
  combine), and only `pliron-llvm` needs LLVM.

A cheaper middle path has a precedent. cuda-oxide models rustc MIR as a
`dialect-mir` in Pliron and lowers it through the llvm and nvvm dialects.

## What survives a rearchitecture

Rust line counts are `src` only, excluding tests.

| Component | kLOC | Fate |
|---|---|---|
| lexer, parser, ast, common, module | 11.6 | Reused as is |
| types, symbol | 6.3 | Mostly reused; parameters gain a symbolic expression form |
| checker (+ checked handoff) | 37.5 (+2.3) | Name resolution, overloads, trait conformance, and diagnostics carry over. Its output already is emitted ops: the check seals its emitted nodes, each holding its facts as attributes, into the checked tables (R766, R767). What separates them from `lit` ops in regions: nodes are arena slots numbered post-order, not values in regions; the module's and each default wrapper's roots are the nodes the check entered for them, as the module op holds its body ops (R2571), and every fact naming another operation names its node, as an op names its operands' values (R2570); and span-keyed copies of per-occurrence facts sit beside the nodes (R2572). It gains symbolic checking |
| comptime | 17.4 | **Mostly not reusable as code.** The AST-cloning core (`rewrite`/`specialize`/`mono`/`nested`, about 8.7k lines) becomes an elaborator over IR. CTFE-safety rules, the fuel budget, value crossing, and pack/SIMD-width logic carry over, and its tests become the spec |
| hir | 1.6 | Dropped |
| mir | 24.8 | Lowering logic (places, partial moves, try regions, calls) is ported. About 6.6k of text writer/parser and 3.9k of verifier are replaced by Pliron op definitions, printer, and verifiers |
| analysis | 5.9 | Algorithms (loans, partial-move tree, drop order) are rewritten over Pliron ops |
| native mono | 4.8 | Replaced by the elaborator; mangling is reused |
| pliron backend | 20.7 | The most reusable large crate: ABI, emission, toolchain, pass pipeline, debug info, and SIMD lowering stay. `lower/*` becomes conversion patterns from the mid-level dialect |
| native-core, runtime | 2.0 | Reused as is |
| stdlib (7.6k lines of Mojo) + fixture corpus | — | Fully reused, and the corpus is what makes a rewrite survivable |

That is roughly 60k of about 149k lines rewritten. These are estimates, not
measurements.

**The VM is not the part to discard.** Mojo still needs an IR interpreter for
compile-time code, and the VM is that component, reading the wrong IR. It is
also the reference implementation every VM-versus-native parity test depends on.
Its runtime value model and libc/builtin semantics carry over; the execution
loop changes.

## Other obstacles

- **Interpreter speed.** Pliron ops are trait objects downcast at runtime, and
  values are arena indices. An interpreter walking ops directly pays that per
  step. The fast answer is to translate the dialect into a register form before
  interpreting, which is MIR again. Mojo does the same: its elaborator's
  interpreter compiles functions to `FunctionIRBytecode` before evaluating
  them (see [How Mojo's pipeline uses its dialects](#how-mojos-pipeline-uses-its-dialects)).
- **Artifact text.** `docs/notes/pliron-stage0.md` finding 2 records that
  Pliron's parse-then-print is not a fixpoint without name erasure. Mojito's
  lossless `.mir` round trips and the `exec` verb depend on a stable text form.
- **API churn.** Mojito builds against the Pliron 0.20.0 release, and a fix
  it needs before a release carries it is a stand-in of its own
  (see "Pliron-side work"). Today that churn is confined to two
  feature-gated crates, `mojito-pliron` and the LLVM-free
  `mojito-dialect`; afterwards it touches everything.
- **No stdlib compatibility gain.** Upstream's stdlib is written against the
  closed `pop`/`kgen`/`lit` ops through `__mlir_op`. Pliron clones of those
  dialects still would not let Mojito compile upstream stdlib source. Mojito
  accepts only a handful of `__mlir_type` spellings (`index`,
  `!kgen.scalar<index>`, `!kgen.type`, `!kgen.string`, and the applied
  `!kgen.param_list` and `!kgen.simd`).
- **Compile time.** The A1 shadow, which adds a core module beside MIR,
  failed its budget only because it round-tripped canonical text on every
  compile: 45% on `stdlib_heavy` and 62% on a stress input of ten thousand
  operations, in September. With one `operation_hash` in place of that
  round trip it passes the focused lane, at 1.09 on Gate ×64 and 1.02 on
  `stdlib_heavy` (2026-12-11,
  [`docs/notes/pliron-a1.md`](notes/pliron-a1.md), "Focused lane rerun").
  The step 2 dialect shadow (import, verify, `operation_hash`, and a
  streamed export over `elaborated_mir`) was measured on 2026-12-12
  ([`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md) §Measurement).
  Time passes everywhere: 1.070 on the focused lane and 1.027 on the
  corpus aggregate of 2,086 inputs. Memory passes on every input (corpus
  median 1.095) and on both aggregates, the two stress inputs at 1.18 and
  1.22. They failed at 1.35 and 1.45 until an erasure retired a
  register's span with its definition (R3107): spans of registers no
  instruction defined were 37% of the module. The module costs about 774
  bytes per op. A pipeline that replaces MIR rather than shadowing it is
  unmeasured.

## Corpus sweep for untaken-branch type errors

Run 2026-09-11 over every `assets/`, `stdlib/`, and `conformance/` Mojo file
containing `comptime if` (68 occurrences across 25 files), with the pinned Mojo
as the oracle. Files without that spelling were not swept.

Four sites broke once the check order is fixed. Two are gone as of the
2026-09-12 respelling pass: `assets/ok/generic_ctfe_value_param.mojo` and
`assets/ok/generic_ctfe_associated_value.mojo` placed a deliberate type error
(`var wrong: Int = "…"`) in the untaken branch as a compile-time assertion, and
now fold the assertion into a second `comptime` alias instead. Two remain,
both the same narrowing rule:

- `conformance/fixtures/pack_element_type_narrowing.mojo` (`get`,
  `count_matching`, moved out of `assets/ok/variadic_method_type_params.mojo`)
  and `stdlib/std/builtin/tuple.mojo` (`__contains__`) rely on the guard
  narrowing the method's `T` to the element type `Self.Ts[i]`, which upstream
  does not do.

The narrowing rule was probed directly:

| Program | Upstream | Mojito |
|---|---|---|
| `comptime if T == Int: return x + 1` | rejected, `'T' does not implement the '__add__' method` | runs, prints 4 |
| `comptime if T == Int: return rebind[Int](x) + 1` | runs, prints 4 | rejected, `Undefined variable 'rebind'` |

So upstream's fix for the shape is `rebind`, which Mojito now implements
(`checker/rebind.rs`); the bundled `Tuple.__contains__` and
`assets/ok/pack_element_rebind.mojo` use it. The implicit narrowing itself is
still accepted in those two bodies, which are methods: a pack-keyed method
clones per instance until `docs/roadmap.md` R5, where a module-level
pack-keyed `def` is now checked once with its pack symbolic.

Everything else is safe. The remaining branches return same-typed literals,
write to a `Writer`, or are the `comptime if …: pass` specialization markers in
`stdlib/std/utils/variant.mojo`.

The sweep also found eight `assets/ok` fixtures that the pinned Mojo rejected
for reasons unrelated to branches, none of them listed in
`conformance/cases.tsv`. All eight were respelled on 2026-09-12 and now run on
both compilers as `cases.tsv` `run` rows.

## Recommendation: incremental, and not first

Existing lifecycle and place defects come first, but not all of
[`docs/roadmap.md`](roadmap.md)'s other tracks, since `divergences` reopens at every re-pin.
What gated the pivot was the handful of native-backend defects whose shapes
the Stage A1 slice itself uses. Those have landed, the last of them with the
slice: scalar arithmetic on a direct `ref` field fed a pointer to the
operator. The slice executes natively and on the VM from one module, so a
backend that miscompiles those shapes cannot be judged for conversion
totality or execution parity.

The slice is built ([`docs/notes/pliron-a1.md`](notes/pliron-a1.md),
2026-09-27). It confirms two things this assessment predicted and corrects
one. Canonical text is not stable from Pliron's printer alone, because value
names follow allocation history; A1 prints after a parse into a fresh
context. The parametric gap is as described: A1's core is closed and
monomorphic, and its parameter attributes carry no generic body. The
correction is on cost: core text was 2.6 to 3.4 times the v1 text (1.56 to
2.00 after a review), the shadow failed its compile-time budget on
2026-09-30 because of the print and parse its canonical text needs, and the
interpreter question is still open, because both backends ran MIR exported
from core. The `pmir` track's own entries do not gate it:
they move the check order above `CheckedProgram`, while A1 shadows MIR below
it. The pivot entry's `Depends on` bullet carries the current numbers, which
move as the `pmir` track closes. The rest of the roadmap is orthogonal to steps 1 and 2 below
and can interleave with them.

1. **Fix the check order inside the current architecture.** *Landed*
   (every body is checked once with its parameters symbolic;
   `docs/notes/generator-contract.md` names what the elaborator still owes
   an instance). Type-check
   `comptime if`/`for` bodies symbolically and reject what upstream rejects.
   Conformance needs this regardless of Pliron, and it is where the Mojo-like
   behavior users actually notice lives: errors before instantiation, rather
   than template stack traces.
2. **Give parameter expressions a symbolic, normalized form.** *Landed*
   (`docs/notes/param-expr-attributes.md`): `mojito_types::param_expr`, which
   the dialects' `kgen::param` has replaced (R3586), stored
   them typed, uniqued per compilation, and canonicalized, as independent Rust
   data shaped like Pliron attributes, so the later move is a re-homing of
   storage onto `uniqued_any`. The canonical form is the pinned Mojo's and no
   stronger. There is still no parametric IR: the attribute layer alone is not
   the pivot plan's falsifiable A1 proof.
3. **Only then decide on hosting MIR as a Pliron dialect**, via the pivot plan's
   Stage A1 falsifiable slice. The full Mojo-style version, with an elaborator
   and an interpreter over parametric IR, rewrites about 40% of the compiler.

## Defining the dialects

Recorded 2026-09-16 from a check of `~/markdown/pliron-tablegen.md` (a note on
building an MLIR TableGen equivalent for Pliron, and Mojo-like dialects on top
of it). The note was checked against Pliron at the pin `477e6b0` and at master
`8e0edee`, against Modular's own dialect definitions
(`Mojo/include/Mojo/<X>Dialect/*.td` at `modular` `dafad186fb`), and against
the pinned toolchain. Its architecture holds. Its Pliron inventory is out of
date, and most of its Mojo op names beyond the compiler walkthrough's short
tables are invented.

Dialects are not the next step: the recommendation above still puts the
front-end work first. But a Mojo-shaped Mojito will need them, and probably
quite a few. Mojo has many, and the pivot plan plus this assessment already
name four for Mojito: `mojito.semantic`, a parametric layer, `mojito.core`, and
`mojito.abi`. Across that many dialects the definitions are a large mechanical
surface. Mojo writes its dialects in MLIR ODS (TableGen). Pliron has no ODS.

### What Mojo's dialects contain

The table covers the four dialects the front end is built around, not every
dialect Mojo has. Counts are top-level `def` lines in the `.td` files, so
approximate.

| Dialect | Job | Ops / types / attrs | Real names |
|---|---|---|---|
| `lit` | Parser output: declarations, calls, places, origins. There is no tree of statements, only a short-lived one per expression (`ExprNode`) and an object per declaration (`ASTDecl`). | 56 / 17 / 26 | `lit.fn`, `lit.call`, `lit.var.decl`, `lit.ref.load`/`store`, `lit.ownership.mark_initialized`/`mark_destroyed`; `!lit.ref<T, origin>`, `!lit.origin`; `#lit.origin.union`/`field`/`subtree`/`mutcast` |
| `kgen` | Program structure and the parametric layer; the canonical IR after checking | 35 / 22 / 86 | `kgen.generator`, `kgen.func`, `kgen.call`, `kgen.param.constant`/`apply`/`yield`, `kgen.struct.extract`; `!kgen.simd`, `!kgen.pointer`, `!kgen.dtype`, `!kgen.string`, `!kgen.param`; `#kgen.param.expr`, `#kgen.dtype.constant` |
| `pop` | Base operations, parametric before elaboration and concrete after | 73 / 4 / 36 | `pop.add`, `pop.cmp`, `pop.cast`, `pop.load`/`store`, `pop.simd.splat`, `pop.array.gep`, `pop.stack_allocation`; its only types are `!pop.array`, `!pop.union`, `!pop.int_literal`, `!pop.float_literal` |
| `hlcf` | Structured control flow, run-time and compile-time, every region one block; present before and after elaboration | 20 / 0 / 1 | `hlcf.if`/`if.elifcond.yield`/`switch`/`match`/`for`/`loop`/`break`/`continue`/`yield`/`return`/`unreachable`, `hlcf.comptime.if`/`comptime.for`; `#hlcf.unroll_level` |

They are not the whole set.
- `Mojo/lib` holds a `<Name>Dialect` directory for each of these four plus
  `co` (coroutines, 14 ops).
- The walkthrough's summary table adds `debuginfo` and `interp`.
- The pipeline also uses upstream MLIR's `index`, `llvm`, `nvvm`, and `rocdl`.

The count moves as Mojo grows; the point is that a Mojo-style compiler owns
several dialects, not one or two.
`mojo build --mlir-timing` shows the passes by name: `LowerSemanticCF`,
`CheckLifetimes`, `LowerLIT`, `ElaborateGenerators`, `RaiseForLoops`,
`LowerControlFlow`, `LegalizePOPOperations`, `LowerPOPToLLVM`,
`LowerKGENToLLVM`.

Three facts bear on Mojito's planned dialects:

- **Value types live in the parametric layer.** A scalar is a size-one
  `!kgen.simd`, and SIMD, pointer, and dtype types are all `kgen` types,
  because their widths and dtypes are parameter attributes. The pivot plan's
  `mojito.core` is monomorphic, so its value types are concrete. A Mojito
  parametric layer would have to own a parametric form of them, or
  `mojito.core`'s types would have to accept parameter attributes.
- **The parametric layer is mostly attributes.** `kgen` defines more than
  twice as many attributes as ops. That is the landed parameter-expression symbolic form
  (`docs/notes/param-expr-attributes.md`) at framework scale.
- **Compile-time and run-time control flow are one dialect.**
  - `hlcf.comptime.if` and `hlcf.comptime.for` are the compile-time branch
    and loop. The elaborator keeps the taken arm and unrolls the loop into
    labeled `hlcf.loop`s.
  - Run-time branches and loops stay structured in `hlcf` until
    `LowerControlFlow`, after elaboration.
  - `#hlcf.unroll_level` steers a separate loop-unrolling transform on
    run-time loops.
  - Mojito's HIR builds a CFG for both kinds, with `comptime if`/`for` as
    MIR terminators the elaborator interprets. Upstream's `CheckLifetimes`,
    `Canonicalizer`, and elaborator all want the structure before any CFG
    exists, so the `hlcf` analog is needed above the waist, not only for
    lowering: `docs/structured-control-flow-plan.md` stages it.

### What Pliron already provides

The same at the pin and at master:

- **Definitions.**
  - `#[pliron_op]` takes `name`, `format`, `interfaces`, `attributes`,
    `operands`, `results`, and `verifier = "succ"`.
  - `#[pliron_type]` and `#[pliron_attr]` define types and attributes.
  - `operands`/`results` generate `get_operand_<name>` getters and the
    `OperandNOfType`/`ResultNOfType` interfaces.
  - `derive_attr_get_set` generates attribute accessors.
- **Text form.** `format_op` directives:
  - Entity references: `$attr`, `$i`.
  - Types: `type($i)`, `typesig`.
  - Regions and successors: `region($i)`, `succ($i)`.
  - Lists: `operands(sep)`.
  - Attributes: `attr(...)`, `opt_attr(...)`, `attr_dict`.
  - Escape to the generic form: `canonical`.
- **Interfaces.**
  - `op_interface`, `type_interface`, and `attr_interface`, with impl macros.
    Queries go through `op_cast::<dyn I>` and `op_impls`.
  - Builtin interfaces cover MLIR's common traits: terminators, operand and
    result arity, `OperandSegmentInterface`, `SingleBlockRegionInterface`,
    `IsolatedFromAboveInterface`, `SymbolOpInterface`,
    `SameOperandsAndResultType`, `CallOpInterface`.
  - Interface `verify` functions run automatically.
- **Rewriting and passes.**
  - Rewrite and conversion: `irbuild::{match_rewrite, rewriter,
    dialect_conversion}`.
  - Pass infrastructure: `PassManager` and `AnalysisManager`.
  - Folding and optimizations: `ConstFoldInterface`, mem2reg, DCE, and CFG
    simplification.
- **Registration.** `Dialect::register` and `OpId`. The proc macros register
  each item into distributed slices.
- **Shipped dialects.** Only `builtin` and `llvm`. There is no structured
  control flow and no `func`/`cf` dialect.

`mojito-pliron` builds `builtin` and `llvm` ops and runs mem2reg and DCE;
`crates/mojito-dialect` defines its dialects with `#[pliron_op]`,
`#[pliron_type]`, and `#[pliron_attr]`.

### What an ODS layer would add

Missing at the pin and at master:

- variadic operand and result groups declared in the definition (today:
  `OperandSegmentInterface` plus hand-written accessors);
- generated builders;
- generated verifiers beyond the successor check, and declarative type
  constraints beyond the builtin `*OfType` interfaces;
- assembly-format optional groups, custom directives, `functional-type`, and
  type inference from the format (parsed operand types are ignored);
- a runtime descriptor of each op's operands, attributes, and interfaces;
- documentation generated from the definitions;
- declarative rewrite patterns, and MLIR-style legality targets (already
  recorded in `docs/notes/pliron-stage0.md` finding 1).

Where the note goes wrong:

- **It treats existing Pliron facilities as future work.** Rewrite patterns,
  dialect conversion, a pass manager, and folding already exist. Only the
  declarative forms are missing.
- **Several API and trait names are wrong.** `op.get_interface::<dyn I>()` is
  `op_cast`, and Pliron has no `Pure` or `Commutative` traits.
- **Its crate layout was judged a poor fit, and that judgment was wrong.** The
  2026-09-16 reading said a separate generator and schema crate would sit
  beside Pliron's per-item proc-macro registration rather than inside it.
  Pliron's own history says the per-item model is the cost: open PR pliron#282
  (2026-09-17, from the cubecl project) halves macro expansions for a 30%
  incremental-build gain and names rust-analyzer as the motivation, generic
  `Type`/`Attribute` derives were added and reverted the next day (`71da105`,
  `c244710`), and the walkers were de-macroed "at the cost of some
  duplication" (`e514bc5`). A build-time generator that emits plain Rust over
  Pliron's existing runtime registration (`OpId`, `Dialect::register`, the
  interface verifier tables) is the fix those signals point at, and the note's
  `pliron-build` shape is that design. `pliron-pr.md` (repo root, untracked)
  holds the evidence and the upstream proposal.
- **Most Mojo names beyond the walkthrough are invented.**
  - The note lists `lit.yield`, `lit.destroy`, `kgen.param.bind`/`get`,
    `kgen.field.*`, `kgen.alloc`, `pop.broadcast`, `pop.extract`/`insert`,
    `pop.array.set`, and `hlcf.while`. None exists.
  - `hlcf.if` takes a `!kgen.scalar<bool>`, not an `i1`.

The note's split between generated and handwritten code is right, and it maps
onto code Mojito already has:

| Dialect | Handwritten subsystem | Mojito's existing counterpart |
|---|---|---|
| `lit` | Origin algebra, lifetime checking | checker origins, ownership analysis, drop elaboration |
| `kgen` | Elaboration, compile-time interpreter | comptime elaborator, VM-backed CTFE |
| `pop` | Parametric type rules, lowering | SIMD and scalar rules, `mojito-pliron` lowering |
| `hlcf` | Structured-to-CFG lowering | `mojito-pliron`'s `lower/regions.rs`, the only lowering of region ops to blocks (`docs/structured-control-flow-plan.md`) |

### Recommendation for dialect definitions

1. **Write the first dialects by hand.** Use `#[pliron_op]` for the pivot
   plan's Stage A1 shadow `mojito.core` and any first parametric-layer slice.
   A generator pays off in proportion to op count, summed across dialects.
   The five in `Mojo/lib` hold about 190 ops and 200 types and attributes,
   far more than a first slice. So build it only once Mojito's dialects repeat
   accessors, builders, and verifiers often enough to show the shape the
   generator must take. Expect that point to come: Mojito is likely to own
   several dialects, as Mojo does. Until then, keep hand-written definitions
   uniform (one `#[pliron_op]` style, operand segments and verifiers done
   the same way everywhere), so a later generator replaces them mechanically.
   Counted on 2026-12-17 (R3198) and 2027-01-01, it is not worth building
   before the Pliron release with bytecode
   (`docs/notes/dialect-lowering.md` §Definition generator).
2. **Let the front-end work order the dialects, not the framework.** The note
   suggests `hlcf`, then `pop`, then `kgen`, then `lit`, to exercise Pliron
   feature by feature. For Mojito, the first Pliron-shaped artifact is the
   symbolic parameter-expression form, which has landed outside Pliron
   (`mojito_types::param_expr`, until R3586). It is an attribute: a
   `#[pliron_attr]` wrapper over a uniqued payload with canonicalization, once a
   dialect exists to hold it. Next comes the parametric layer with its
   compile-time `if` and `for`, then `mojito.core`.
3. **Grow any declarative layer upstream, as a build-time generator rather
   than more derive macros.** Propose it to Pliron in line with the pivot
   plan's "upstream narrow additions" stance, as the answer to issue pliron#42
   and the structural fix behind PR pliron#282 (see the crate-layout bullet
   above). The shape: a per-dialect definition file parsed into a schema crate
   independent of code generation, a `build.rs` step that emits deterministic
   plain Rust into `OUT_DIR` (checked in where a project wants definition
   changes visible in `git diff`, as Mojito does), and output that targets the
   same runtime registration the derives use, so both paths coexist during a
   transition and nothing already written against `#[pliron_op]` is lost. The
   existing `#[pliron_op(...)]` argument grammar is already the schema, so the
   first generator accepts the same fields. The first pieces worth generating
   are the ones missing above that every dialect repeats: variadic groups,
   builders, and declared type constraints. Documentation and descriptors come
   after. The generator does not touch the `linkme`/`inventory` registration
   fork, and verifiers, folding, lowering, and the elaborator stay
   handwritten. Fallback: if the maintainer keeps the derive-only model, the
   same three pieces as `pliron-derive` extensions. Either way, any attribute
   Mojito proposes upstream first (the uniqued parameter expression,
   `docs/notes/param-expr-attributes.md`) is written as plain trait code over
   `uniqued_any`, not as a new macro option.

## How Mojo's pipeline uses its dialects

Recorded 2026-09-16 from Modular's compiler walkthrough
(`Mojo/docs/compiler/MojoCompilerWalkthrough.md`). smolnero's essay "What a
Compiler Chooses to Remember" (2026-08-30) prompted it; the essay retells the
walkthrough and cites it as its only source. The essay's one imprecision is
that a `.mojoc` package holds IR from "before elaboration". It holds post-parse
`lit` IR, as below.

These points bear on Mojito, and none is visible from the dialect definitions
alone.

- **Dialects are split by concern, not by phase, and they mix.**
  - `kgen`, `pop`, and `hlcf` ops already appear beside `lit` before
    `LowerLIT`. A stage is defined by which ops are legal: no `lit` after
    `LowerLIT`, no generators after `ElaborateGenerators`, and only `llvm`
    at the end.
  - This matches the pivot plan's "avoid a dialect per frontend phase" rule,
    and says how to keep it with many dialects: phase legality belongs in
    verifiers and conversion targets, not in dialect boundaries.
- **Generators are optimized before they are instantiated.**
  - Between `LowerLIT` and elaboration, `SROA`, `Mem2Reg`, `Canonicalizer`,
    `SCCP`, `EliminateDeadSymbols`, and `RemoveUnusedParams` run on the
    parametric generators.
  - Two restricted inliners run there too: `InlineParametric` for
    `always_inline_no_debug` and small functions, and `ApplyInliner`. The
    restriction is deliberate: more inlining would weaken the elaborator's
    caching.
  - The work is done once per template rather than once per instantiation.
    Mojito checks each body once too (R3589).
- **Elaboration is a cached, parallel expansion graph.**
  - Each node is a generator plus its parameter values.
  - Independent instantiations are elaborated concurrently. Compile-time
    evaluation is a synchronization point.
  - Mojito's counterparts are the discovery rounds and the specialization
    key (`mojito-symbol` mangling).
- **The compile-time interpreter is a bytecode VM, not an op walker.**
  - It compiles functions to `FunctionIRBytecode`.
  - It evaluates ops through dedicated interpreter hooks or their fold hooks.
  - It keeps an emulated address space for loads and stores, and needs no
    JIT.
  - This is Mojito's VM-backed CTFE design, and it supports keeping the VM
    as the interpreter in any Pliron-hosted future.
- **Precompiled packages cache checked templates, not binaries.**
  - `mojo precompile` writes a `.mojoc` file: the `lit.package` op with its
    function bodies, as MLIR bytecode.
  - Importers load bodies lazily and elaborate them with their own
    parameter values.
  - The file is tied to the compiler version, and the walkthrough calls it a
    cache, not a distribution format.
  - Mojito's counterpart is the precompiled-prelude cache
    `docs/performance.md` proposes. Caching the prelude as checked templates
    needs the template checking of the roadmap's `pmir` track. Caching elaborated clones would have
    to be redone for every new instantiation.
- **Parsing is lazy in three passes.**
  - Name resolution registers declarations.
  - Signature resolution types them.
  - Body resolution parses a body only when it is needed.
  - Source and binary packages both materialize bodies on first use. Mojito
    parses and checks its linked stdlib again in every compiler process.
- **Debug info is parametric.**
  - A `debuginfo` type can wrap a parameter
    (`!debuginfo.unresolved<!kgen.param<T>>`).
  - Elaboration concretizes it by the same substitution that concretizes
    code, with no special handling.
  - A Mojito parametric layer should carry debug types as ordinary attributes
    for the same reason.
- **Calling conventions are lowered before concrete optimization.**
  - `LowerArgConventions` and `LowerCallingConventions` rewrite the
    `byref_result`, `byref_error`, pack, and variant forms first.
  - `SROA`, `SCCP`, `AutomaticInline`, `LoopUnrolling`, and
    `DeadArgumentElimination` then run on concrete `kgen.func`.
  - That is the job the pivot plan gives `mojito.abi`.
- **Lowering is not one-way.** `RaiseForLoops` runs on concrete `kgen.func`
  and turns a simple `hlcf.loop` with no early exits into an `hlcf.for`, the
  form `LoopUnrolling` works on. A higher level can be recovered when a later
  pass wants it back.

## Relationship to the pivot plan

- The pivot plan rejected parser-direct-to-Pliron as a first step, for the
  seams it would discard. Its stages W9 and W10 reopen it, last, once every
  phase below the check reads the dialects alone.
- The pivot plan's commitment point, R3256 (W1.32), is below `CheckedProgram`. The
  front-end change it was independent of has landed, so generators reach the
  plan parametric.
- The pivot plan lacked a parametric layer when this was written. Since
  2026-12-17 it has one: `kgen.generator` bodies, which W1's elaborator clones
  and W2's passes rewrite, in place of `mojito.semantic` and `mojito.core`.
- What W1 to W5 leave between Mojito and upstream, a checked program beside the
  IR and types stored twice, stages W6 to W10 close (R3287 planned them). The
  statement tree is what they leave, and R3628 (W10.12) plans it.

## Sources

- Lattner and Zhu, "Building Modern Language Frontends with MLIR: Lessons from
  Mojo's Compile-Time Meta-Programming", LLVM Dev Meeting 2025:
  <https://llvm.org/devmtg/2025-10/slides/technical_talks/lattner_zhu.pdf>
- Modular, Mojo at LLVM 2023: <https://www.modular.com/blog/mojo-llvm-2023>
- cuda-oxide Pliron chapter:
  <https://nvlabs.github.io/cuda-oxide/compiler/pliron.html>
- `plirun` on crates.io: <https://crates.io/crates/plirun>
- smolnero, "First-Principle Mojo: KGEN, MLIR, and What a Compiler Chooses to
  Remember" (2026-08-30):
  <https://smolnero.com/posts/first-principle-mojo-kgen-mlir-and-what-a-compiler-chooses-to-remember>
- Modular's dialect definitions and compiler docs, in
  [modular/modular](https://github.com/modular/modular): `Mojo/include/Mojo/{LIT,KGEN,POP,HLCF,CO}Dialect/*.td`,
  `Mojo/docs/compiler/MojoCompilerWalkthrough.md`,
  `Mojo/docs/compiler/manual/PassesAndIR.md`, `Mojo/proposals/origin-design.md`,
  `Mojo/docs/stdlib/internal/pop_dialect.md`
- Pliron derive macros and interfaces: `pliron-derive/src/lib.rs`,
  `src/builtin/op_interfaces.rs`, `src/irbuild/`, `src/pass.rs` at the pin
- Local evidence: `docs/notes/pliron-stage0.md` (facility matrix and findings),
  `crates/mojito-comptime/src/comptime/ctfe.rs` (VM-backed CTFE),
  Pliron at revision
  [`477e6b0e`](https://github.com/pliron-org/pliron/tree/477e6b0edb18b29df4cf7b90f0f468dc8a872f22).
