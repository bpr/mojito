# Shrinking Mojito: Closing the Code-Size Gap with Modular's Mojo Compiler

*Baseline measured 2026-12-30 (post-W6/W7b, mid-`waist-w7c`) against Modular's
C/C++ Mojo compiler (`~/src/mojo/repos/modular/Mojo`, measured 2026-12-26).*

---

## 1. Where Things Stand

Even though Mojito implements a CPU-first subset of Mojo — without Modular's
LLDB debugger, LSP server, REPL/Jupyter support, or multi-version GPU/Metal
object compiler (`ObjectCompiler` alone is 35.2k lines in Mojo) — Mojito's Rust
codebase is substantially larger than `modular/Mojo`'s checked-in C/C++:

| Metric | Mojito (Rust `.rs`, 2026-12-30) | Modular Mojo (C/C++) | Ratio |
| --- | ---: | ---: | ---: |
| **Files** | 642 | 722 (696 excl. `.c`) | 0.89× |
| **Total lines** | **435,955** | **298,095** (295,892 excl. `.c`) | **1.46× (+46%)** |
| **Production lines (non-test)** | **351,104** | **288,026** | **1.22× (+22%)** |
| **Test lines in implementation language** | **84,851** (19.5%) | **9,845** (3.3%) | **8.62×** |
| **Code lines (SLOC, no comments/blanks)** | **~345k** | **201,180** | **~1.72× (+72%)** |

*(Notes: `modular/Mojo` also contains 90 TableGen `.td` files totaling 25,528
lines that expand into generated C++ at build time, and directly `#include`s
LLVM, MLIR, and >95k lines of sibling Modular C++ in `Support/`, `Target/`,
`AsyncRT/`, and `Cache/`.)*

### Current Crate Breakdown (2026-12-30)

| Crate / Directory | Files | Total Lines |
| --- | ---: | ---: |
| `crates/mojito-dialect` | 296 | 135,333 |
| `crates/mojito-checker` | 89 | 109,531 |
| `tests/` (integration tests) | 38 | 57,400 |
| `crates/mojito-emit` | 42 | 31,711 |
| `crates/mojito-checked` | 19 | 19,182 |
| `crates/mojito-native` | 32 | 19,108 |
| `crates/mojito-pliron` | 49 | 16,105 |
| `crates/mojito-vm` | 16 | 9,060 |
| `crates/mojito-ast` | 6 | 7,344 |
| `crates/mojito-parser` | 10 | 6,262 |
| `src/` (driver, CLI, facade) | 8 | 4,689 |
| `crates/mojito-comptime` | 9 | 4,444 |
| `crates/mojito-common` | 8 | 3,635 |
| `crates/mojito-module` | 3 | 3,131 |
| `crates/mojito-hir` | 2 | 2,433 |
| `crates/mojito-symbol` | 4 | 2,048 |
| `crates/mojito-native-core` | 5 | 1,320 |
| `crates/mojito-lexer` | 2 | 1,063 |
| `crates/mojito-runtime`, `tools/`, `examples/`, `build.rs` | 4 | 2,156 |
| **Total** | **642** | **435,955** |

### An Empirical Lesson from W6–W7b (2026-12-26 → 2026-12-30)

Between 2026-12-26 and 2026-12-30, Stages W6 and W7a–b of
[pliron-backend-pivot-plan.md](pliron-backend-pivot-plan.md) landed and
**deleted `crates/mojito-types` (36.7k lines) and `crates/mojito-ir` (124
lines)**, while trimming ~1k lines each from `mojito-native-core`,
`mojito-symbol`, `mojito-native`, `mojito-checked`, and `mojito-checker`.

Yet total Rust lines fell by only **4,327 lines** (440,282 → 435,955). Why?
Because in the same window `crates/mojito-dialect` grew by **+35,920 lines**
(99,413 → 135,333), and its hand-written Pliron entity count jumped from **165**
(112 ops, 25 types, 28 attrs) to **239** (115 ops, 34 types, 90 attrs) as
parameter expressions and origins began splitting into individual
`#[pliron_attr]` classes (R3789, R3808, R3819, R3824).

That result shows two things clearly:

1. **Moving onto Pliron without an ODS generator trades compact Rust enums for
   verbose hand-written dialect classes** — nearly 1-for-1 in line count — and
   `waist-w7c` (origins) and `waist-w7d` (constants) will add still more
   attribute classes before finishing.
2. **Real, durable line-count reduction comes from two places:**
   - **Tier 1:** Finishing the remaining *stage-eliminating* stages of
     [pliron-backend-pivot-plan.md](pliron-backend-pivot-plan.md) (W8, W9, W10,
     W10.12), which delete entire intermediate representations (`mojito-hir`,
     `mojito-checked`, `mojito-comptime`, `mojito-ast`, and the handoff surface
     of `mojito-emit`).
   - **Tier 2:** Five structural levers *beyond* the current pivot plan —
     generating dialect boilerplate at build time (`pliron-build`), retiring the
     `mojito` gap dialect, consolidating `mojito-checker`, tightening
     `mojito-dialect/src/transforms/`, and migrating Rust integration tests to
     declarative `.mojo`/`.mlir` fixtures.

---

## 2. Tier 1: Remaining Savings from the Ongoing Pivot Plan

Per [road-ahead.md](road-ahead.md), the remaining stages are `waist-w7c`,
`waist-w8`, `waist-w7d`, `waist-w9a`/`b`, and — once a Pliron release carries
bytecode — `waist-w5`, `waist-w9c`, `waist-w10a`/`b`, and W10.12.

*(Note: `waist-w7c` and `waist-w7d` are expected to be roughly line-neutral or
slightly additive until a dialect generator lands, because they split unified
origins and constants into separate `#[pliron_attr]` classes.)*

### 2.1 Stage W8 — Final Bodies When Checking Ends (~3k–5k net lines saved)

- **Deletes:** `crates/mojito-checker/src/explicit_destroy.rs` (**1.6k lines**,
  replaced by `check-lifetimes` in W8.6–W8.7), body-inferred callee loan/effect
  replay (W8.1–W8.2), multi-round program checking (W8.3), post-check
  reference-result settlement (W8.4), post-check conformance collection (W8.5),
  and spliced-syntax retention (W8.8).

### 2.2 Stage W9 (`waist-w9a`–`w9c`) — Checker Emits Ops Directly (~25k–35k net lines saved)

- **Deletes:**
  - `crates/mojito-hir` (**2.4k lines**, W9.8) and `tests/hir_test.rs` (0.9k).
  - `CheckedOp`, `CheckedTables`, all 79 `NodeFacts`, late-fact mutation logic
    (W9.9–W9.16), `checker/probe.rs`, and the emitter undo log (W9.18).
  - The handoff translation layer of `crates/mojito-emit` (**31.7k lines**) and
    much of `tests/emit_test.rs` (**9.2k lines**).
- **Offset:** Core IR-building logic (~12k–15k lines of `mojito-emit`) moves
  directly into expression/statement checking (analogous to Modular's
  `MojoParser/IREmitter.cpp`), while all table-decoding, fact-reconstructing,
  and duplicate emitter-oracle code disappears.

### 2.3 Stage W10 (`waist-w10a`–`w10b`) — Declarations as Ops (~12k–18k net lines saved)

- **Deletes:**
  - The remainder of `crates/mojito-checked` (completing deletion of the entire
    **19.2k-line** crate at W10.11).
  - `crates/mojito-comptime` (**4.4k lines**, W10.9 — deleting `synth.rs`,
    unbound-parameter syntax rewrites, and pre-check rewriting) plus most of
    `tests/comptime_test.rs` (2.1k).
  - Duplicate checker declaration tables (`StructInfo`, `TraitInfo`,
    `ConformanceFacts`, `DeclarationTables`, ~3k–5k lines) and the custom
    package declaration codec (W10.6, replaced by Pliron bytecode in W5).

### 2.4 Stage W10.12 — Parser-Direct-to-Pliron (~8k–12k net lines saved)

- **Deletes:** The persistent statement tree in `crates/mojito-ast` (**7.3k
  lines**) and statement-AST construction/walking boilerplate across
  `mojito-parser` (6.3k) and `mojito-checker` (`statements.rs` 5.4k,
  `declarations.rs` 8.4k), retaining only short-lived expression nodes and
  declaration handles as `MojoParser` does.

**Tier 1 subtotal:** **~50k–70k net lines removed** from the 2026-12-30
baseline (436k → **~365k–385k total**, ~290k–310k non-test). Because W6–W7b
transferred `mojito-types` into `mojito-dialect` rather than compressing it,
finishing the pivot plan alone will *not* by itself bring Mojito below
`modular/Mojo` — Tier 2 is essential.

---

## 3. Tier 2: High-Leverage Reductions Beyond the Pivot Plan

### 3.1 Build-Time Dialect Generator (`pliron-build` / ODS) — **~20k–35k lines saved**

`docs/pliron-future.md` (R3198, 2026-12-17) deferred a build-time dialect
generator when Mojito had ~90 hand-written ops, setting the payoff threshold at
**~150**. As of 2026-12-30, `crates/mojito-dialect/src/` is well past that
threshold and still growing:

| Subtree | Files | Lines | Ops | Types | Attrs |
| --- | ---: | ---: | ---: | ---: | ---: |
| `(root)` | 78 | 39,958 | 3 | 9 | 12 |
| `transforms/` | 70 | 36,147 | 0 | 0 | 0 |
| `kgen/` | 72 | 32,949 | 21 | 15 | 28 |
| `lit/` | 22 | 9,087 | 20 | 7 | 3 |
| `pop/` | 18 | 6,172 | 29 | 3 | 22 |
| `mojito/` | 19 | 5,843 | 26 | 0 | 25 |
| `hlcf/` | 6 | 2,357 | 16 | 0 | 0 |
| other modules | 11 | 2,820 | 0 | 0 | 0 |
| **Total** | **296** | **135,333** | **115** | **34** | **90** |

At **239 hand-written dialect entities** (and rising through `waist-w7c` and
`waist-w7d`), `mojito-dialect` is already larger than Modular's entire
dialects + `LowerLIT` + `Transforms` C++ combined (~86k lines), because
Modular's 25.5k lines of `.td` expand into generated C++ at build time.

**What to do:**
- Build the schema + `build.rs` generator (`pliron-build`) designed in
  [pliron-future.md](pliron-future.md) §Defining the dialects (ideally proposed
  upstream to Pliron).
- Generate the mechanical surface repeated across all 239+ entities: struct
  definitions, runtime `Dialect::register` / `OpId` glue, typed builders,
  variadic operand-segment accessors, declared operand/result/attribute type
  verifiers, and canonical assembly format printers/parsers.
- Keep semantic verifiers, folders, lowering, and lifetime analysis handwritten.
- **Payoff:** Replaces ~20k–35k lines of repetitive Rust with a few thousand
  lines of declarative dialect schemas — and prevents `waist-w7c`/`w7d` from
  inflating `mojito-dialect` further.

### 3.2 Retire the `mojito` Gap Dialect & Upstream Missing Pliron Primitives — **~8k–15k lines saved**

`crates/mojito-dialect/src/mojito/` is now **5,843 lines** (26 ops, 25 attrs),
and workaround glue for it and for Pliron gaps permeates `transforms/`,
`mojito-emit`, and `mojito-pliron`:

- **Pliron-side stand-ins** (tracked in [pliron-future.md](pliron-future.md)
  §Pliron-side work): `#mojito.uniqued_loc`, `mojito.index` (`builtin.index`),
  `mojito.unrealized_conversion_cast` + `reconcile_unrealized_casts`,
  `mojito_symbol` name legalization (arbitrary string `sym_name`), fused
  per-argument block locations, and Pliron bytecode (unblocking W5/W9c/W10).
- **Transitional MIR-era payload ops:** `mojito.body`, `mojito.slots`,
  `mojito.place`, `mojito.destroy`, `mojito.var_declare`, `mojito.ref_make`,
  `mojito.ref_project`, `mojito.loans_establish`, `mojito.interiors_invalidate`,
  etc., which exist where MIR semantics have not yet fully converged onto
  upstream `lit`/`kgen`/`pop` ops.

**What to do:**
- Prioritize upstreaming the narrow Pliron additions (especially bytecode,
  uniqued locations, `builtin.index`, `sym_name` strings, and
  `unrealized_conversion_cast`) and upgrade to the release carrying them plus
  already-merged pliron#331/#332/#333/#337.
- Progressively retire each `mojito.*` gap op onto its native `lit`/`kgen`/`pop`
  counterpart once W8–W10 finish.

### 3.3 Consolidate and De-Fragment `mojito-checker` (109.5k lines) — **~25k–40k lines saved**

At **109,531 lines across 89 files**, `crates/mojito-checker` alone is 29%
larger than Modular's entire `MojoParser` (`lib/` + `include/` = 84,923 lines),
even though `MojoParser` also lexes, parses, and emits MLIR for the full
language. Major consolidation targets:

1. **Collapse `checker/comptime_validation.rs` (8.1k) and
   `checker/builtin_fold.rs` (1.9k) into normal checking +
   `kgen::parameter_evaluator`:** `comptime_validation.rs` originated as a
   validation layer when Mojito checked after AST cloning. Once checking is
   uniformly symbolic over `kgen` attributes (W7) and emits `hlcf.comptime.if`
   / `hlcf.comptime.for` directly (W9), a separate validation walker duplicates
   normal statement/expression checking.
2. **De-duplicate `checker/constraints.rs` (8.7k) against `mojito-dialect`'s
   parameter folder/evaluator:** Much of `constraints.rs` duplicates parameter
   folding, comparison, and evaluation that now live in `mojito-dialect::kgen`.
3. **Simplify `checker/origins/` (~8.4k across 5+ files):** Completing
   `waist-w7c` (typed origin attributes) and W8.1–W8.2 (signature-driven loans
   instead of body-inferred loan propagation) allows origin solving to operate
   directly on `#lit.origin.*` attributes.
4. **Unify per-construct special cases:** Rapid incremental evolution across
   ~3,800 roadmap entries produced parallel code paths across `declarations.rs`
   (8.4k), `type_resolution.rs` (6.0k), `statements.rs` (5.4k), `checker.rs`
   (5.3k), `traits.rs` (5.2k), `call_inference.rs` (4.0k), `generics.rs`
   (3.5k), `inference.rs` (3.0k), `patterns.rs` (2.5k), `indexing.rs` (2.3k),
   `initializer_list.rs` (1.7k), and `operators.rs` (1.6k). Unifying direct
   calls, method calls, parameterized methods, operators, subscripts, and
   constructors onto one shared callable-binding and overload-resolution core
   can cut 20–30% of checker volume.

### 3.4 Migrate Rust Integration Tests to Declarative `.mojo` / `.mlir` Fixtures — **~40k–55k lines of Rust saved**

**84,851 lines (19.5%)** of Mojito's Rust code are tests — 8.6× Modular Mojo's
9,845 lines of C/C++ tests:

- `tests/checker_test.rs`: 12.7k lines
- `tests/emit_test.rs`: 9.2k lines (also largely obsoleted by W9)
- `tests/parser_test.rs`: 6.3k lines
- `tests/compiler_test.rs`: 4.9k lines
- `tests/evaluator_test.rs` + `vm_test.rs` + `comptime_test.rs` +
  `pliron_backend_test.rs` + `dialect_test.rs`: 10.0k lines
- Crate-internal test files & `#[cfg(test)]` modules: ~27.5k lines

Mojito already has fixture harnesses (`assets/`, `tests/filecheck/`,
`tests/dialect_passes/`), yet tens of thousands of Rust lines embed inline Mojo
snippets and hand-write `assert!(err.contains(...))` or IR-shape checks.

**What to do:**
- Stop adding new end-to-end diagnostic, parser, type-check, emission, and
  pass tests as Rust functions; put them in `.mojo` / `.mlir` FileCheck
  fixtures (matching Modular's 1,347 `.mojo` + 328 `.mlir` lit tests).
- Batch-convert `checker_test.rs`, `parser_test.rs`, `emit_test.rs`, and
  `compiler_test.rs` into fixture directories driven by a small Rust harness.
- Keep Rust tests focused on unit tests for internal algorithms (parameter
  folding, unification, layout, VM instruction semantics) and property/oracle
  harnesses.
- **Secondary benefit:** Dramatically faster `cargo test` compilation and
  linking.

### 3.5 Tighten `mojito-dialect/src/transforms/` (36.1k lines) & Reuse Pliron Passes — **~5k–10k lines saved**

`crates/mojito-dialect/src/transforms/` (70 files, 36.1k lines — including
`check_lifetimes/` at 10.6k) is larger than Modular's `lib/Transforms` +
`lib/LowerLIT` combined (~33.6k lines).

**What to do:**
- Delete MIR-compatibility holdovers left over from the W1–W4 oracle transition
  (register-number compatibility, `FreshSplice` workarounds, legacy cleanup
  walks like `forward_view.rs` where Pliron's own `dce`, `mem2reg`,
  `cfg_simplify`, `DialectLegality`, and pattern-rewrite drivers suffice).
- Consolidate duplicate traversal/cloning helpers across `transforms/` and
  `mojito-native/src/native/mono/` (19.1k lines) onto Pliron's `irbuild`
  walkers and `AttrTypeReplacer`.
- *(Longer-term option)*: `mojito-vm` (9.1k lines) currently serves as both
  full runtime oracle and CTFE engine. If native Pliron/LLVM reaches full
  parity and becomes the primary runtime, narrowing `mojito-vm` to an IR-level
  CTFE bytecode interpreter (like Modular's 2.6k-line `lib/Interpreter`) could
  reclaim another ~3k–5k lines.

---

## 4. Recommended Sequencing & Projected Size Trajectory

Order matters so work is not thrown away across migrations:

1. **Now (unblocked):** Finish `waist-w7c` → `waist-w8` → `waist-w7d` →
   `waist-w9a`/`b` per [road-ahead.md](road-ahead.md), and **build
   `pliron-build`** (already past break-even at 239 entities) before more
   attribute classes are written by hand.
2. **In parallel (low risk, immediate build-time win):** Adopt a "fixtures
   first" rule for new tests and incrementally migrate the largest Rust
   integration test files (`checker_test.rs`, `parser_test.rs`,
   `compiler_test.rs`) to `.mojo`/`.mlir` FileCheck fixtures.
3. **Once Pliron releases bytecode + upstream fixes:** Finish W5 → W9c → W10a/b
   → W10.12 (deleting `mojito-checked`, `mojito-hir`, `mojito-comptime`,
   `mojito-ast`, and the handoff half of `mojito-emit`), and delete the
   Pliron-gap stand-ins in `mojito-dialect/src/mojito/`.
4. **Post-W10 cleanup:** Consolidate `mojito-checker` (`comptime_validation.rs`,
   `constraints.rs`, `origins/`, unified call/member resolution) and simplify
   `mojito-dialect/src/transforms/` onto native Pliron passes.

### Projected Trajectory

| Milestone | Est. Total Rust | Est. Prod Rust | Est. Rust Tests | vs. Modular Mojo C/C++ (298k total / 288k prod) |
| --- | ---: | ---: | ---: | --- |
| **Baseline (2026-12-30, post-W7b)** | **436k** | **351k** | **85k** | +46% total (+72% SLOC) |
| **After W8–W10 + W10.12** | ~365k–385k | ~290k–310k | ~70k–75k | ~+22–29% total; ~par on prod |
| **+ `pliron-build` (ODS) & gap-dialect retirement** | ~325k–350k | ~250k–275k | ~70k–75k | ~+9–17% total; **smaller prod** |
| **+ `mojito-checker` & `transforms/` consolidation** | ~285k–315k | ~210k–240k | ~70k–75k | **Par on total; ~20% smaller prod** |
| **+ Rust integration tests → `.mojo`/`.mlir` fixtures** | **~235k–265k** | **~210k–240k** | **~25k–35k** | **~11–21% smaller overall** |
