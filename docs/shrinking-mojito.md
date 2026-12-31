# Shrinking Mojito: Closing the Code-Size Gap with Modular's Mojo Compiler

*Baseline measured 2026-12-30 (post-W6/W7c, ahead of `waist-w8`/`w7d`/`w9a`/`w9b`)
against Modular's C/C++ Mojo compiler (`~/src/mojo/repos/modular/Mojo`, measured
2026-12-26).*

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

### An Empirical Lesson from W6–W7c (2026-12-26 → 2026-12-30)

Between 2026-12-26 and 2026-12-30, Stages W6 and W7a–c of
[pliron-backend-pivot-plan.md](pliron-backend-pivot-plan.md) landed and
**deleted `crates/mojito-types` (36.7k lines) and `crates/mojito-ir` (124
lines)**, while trimming ~1k lines each from `mojito-native-core`,
`mojito-symbol`, `mojito-native`, `mojito-checked`, and `mojito-checker`.

Yet total Rust lines fell by only **4,327 lines** (440,282 → 435,955). Why?
Because in the same window `crates/mojito-dialect` grew by **+35,920 lines**
(99,413 → 135,333), and its hand-written Pliron entity count jumped from **165**
(112 ops, 25 types, 28 attrs) to **239** (115 ops, 34 types, 90 attrs) as
parameter expressions and origins split into individual `#[pliron_attr]` classes
(R3789, R3790, R3808, R3819, R3824, R3825).

That observation shapes the plan below:

1. **Moving onto Pliron without an ODS generator trades compact Rust enums for
   verbose hand-written dialect classes** — nearly 1-for-1 in line count — and
   `waist-w7d` (constants as attribute classes) will add still more classes.
2. **You do not need to wait for Pliron bytecode or W10 to shrink Mojito
   dramatically.** In fact, the *largest* reductions (dialect code generation,
   `mojito-checker` consolidation, gap-dialect cleanup, and fixture-based tests)
   sit completely outside W10 and can land immediately after W9.

---

## 2. Segmented Plan by Horizon

The plan is segmented around the real dependency boundary in
[road-ahead.md](road-ahead.md): **Pliron bytecode** (`waist-w5`, R3290), which
gates `waist-w9c` (from W9.18 onward), `waist-w10a`, `waist-w10b`, and W10.12.

```text
Horizon 1 (Now — no Pliron bytecode needed)
  waist-w8 -> waist-w7d -> waist-w9a -> waist-w9b (+ W9.17)
        |
        v
Horizon 2 (Post-W9 — while waiting on Pliron bytecode / deferring W10)
  1. pliron-build (ODS generator)               ~20k–35k lines saved
  2. Rust integration tests -> .mojo/.mlir      ~35k–50k lines saved
  3. Retire mojito gap dialect & Pliron shims    ~8k–15k lines saved
  4. Consolidate mojito-checker (body/expr)     ~20k–35k lines saved
  5. Tighten transforms/ & mono/                 ~5k–10k lines saved
        |
        v
Horizon 3 (Long-Range — once a Pliron release carries bytecode)
  waist-w5 -> waist-w9c (W9.18–W9.21) -> waist-w10a/b -> W10.12
                                                ~45k–65k net lines saved
```

---

## 3. Horizon 1: Active Waist Tracks Through W9 (No Bytecode Needed)

Per [road-ahead.md](road-ahead.md), the tracks runnable today without Pliron
bytecode are:

1. **`waist-w8`** — Bodies are final when checking ends:
   - Deletes `crates/mojito-checker/src/explicit_destroy.rs` (**1.6k lines**,
     folded into `check-lifetimes`), post-check reference-result settlement,
     and spliced-syntax retention. Multi-round checking and the body-inferred
     callee loan/effect replay are gone (R3589, R3590).
2. **`waist-w7d`** — Compile-time constants become attribute classes:
   - Structurally cleaner, but expect it to be **roughly line-neutral or
     slightly additive** (+1k–3k lines) until `pliron-build` generates attribute
     boilerplate.
3. **`waist-w9a`** — Checker emits statements directly:
   - Deletes `crates/mojito-hir` (**2.4k lines**, W9.8) and `tests/hir_test.rs`
     (0.9k).
4. **`waist-w9b`** — Every expression is final when its check ends:
   - Eliminates all late mutations of the 79 `NodeFacts`.
5. **Optional endcap before the bytecode gate — `W9.17` (R3612):**
   - Although `W9.17` lives at the top of `waist-w9c`, its only dependencies are
     W9.8 and W9.16 (not bytecode). Landing `W9.17` refactors `mojito-emit` onto
     upstream's value classes (`AnyValue`, `LValue`, `BValue`, `RValue`,
     `PValue`) so only one walk reads checked nodes — a very clean parking point
     while waiting on bytecode (`W9.18` is where the R3290 `waist-w5` bytecode
     dependency begins).

**Expected size impact of Horizon 1:** **~3k–8k net lines removed** (436k →
~428k–433k). That is normal and expected: Horizon 1 establishes the structural
preconditions (`mojito-hir` gone, single-pass bodies, final expressions), while
`mojito-checked` (19.2k) and the bulk of `mojito-emit` (31.7k) must stay until
`W9.18–W9.21` can stop sealing checked nodes into packages.

---

## 4. Horizon 2: What to Do After W9 (While W10 & Bytecode Are Long-Range)

Once `waist-w9b` (and ideally `W9.17`) lands, Mojito is in an ideal state for
**high-leverage, zero-throwaway shrinking**. Every item below is independent of
Pliron bytecode and W10, and the ordering specifically avoids refactoring code
that W9c or W10 will later delete.

### Priority 1: Build `pliron-build` — Build-Time Dialect Generator (~20k–35k lines saved)

**Why do this first after W9:**
- [pliron-future.md](pliron-future.md) (R3198, 2026-12-17) deferred a dialect
  generator when Mojito had ~90 ops, setting break-even at **~150**.
- As of 2026-12-30, `crates/mojito-dialect/src/` already has **239 hand-written
  dialect entities** across **135,333 lines** — and `waist-w7d` will push that
  past **250+**:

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

- Unlike checker refactors, this has **zero overlap with W9c/W10** — and it
  actually makes W10 *smaller and faster* when W10 eventually adds declaration
  ops.
- Proposing the schema + `build.rs` generator upstream to Pliron (as outlined in
  [pliron-future.md](pliron-future.md) §Defining the dialects) also keeps your
  working relationship with Pliron active while bytecode is being developed.

**Scope:** Generate only the mechanical surface repeated across all 250+ ops,
types, and attributes (struct boilerplate, runtime registration, typed builders,
variadic operand-segment accessors, declared type constraints, and canonical
format parsers/printers). Keep semantic verifiers, folders, lowering, and
lifetime analysis handwritten.

### Priority 2: Migrate Rust Integration Tests to `.mojo` / `.mlir` Fixtures (~35k–50k lines saved)

**Why do this right after (or alongside) `pliron-build`:**
- **84,851 lines (19.5%)** of Mojito's Rust are tests (vs. 9,845 lines of C/C++
  tests in `modular/Mojo`).
- Migrating inline-source integration tests to declarative `.mojo` / `.mlir`
  FileCheck fixtures immediately shrinks the Rust codebase, cuts `cargo test`
  compile/link times, and **reduces the test-churn cost when W9c and W10
  eventually land**.

**What to migrate — and what to skip:**
- **Migrate:**
  - `tests/checker_test.rs` (**12.7k lines**) → `.mojo` diagnostic/check
    fixtures.
  - `tests/parser_test.rs` (**6.3k lines**) → `.mojo` parse-ok / parse-error
    fixtures.
  - `tests/compiler_test.rs` (**4.9k lines**), `tests/evaluator_test.rs` +
    `tests/vm_test.rs` (**4.3k**), and `tests/pliron_backend_test.rs` +
    `tests/dialect_test.rs` (**3.6k**) where they just embed Mojo snippets and
    assert stdout/errors/IR patterns.
  - Adopt a standing rule: **all new end-to-end diagnostic, parser, checker,
    and pass tests go into fixtures, not `.rs` files.**
- **Do NOT spend time migrating:**
  - `tests/emit_test.rs` (**9.2k lines**) and `tests/comptime_test.rs`
    (**2.1k lines**) — W9c and W10.9 will largely retire or reshape both, so
    leave them as-is until Horizon 3 deletes them.

### Priority 3: Consolidate `mojito-checker` — Body & Expression Logic Only (~20k–35k lines saved)

At **109,531 lines across 89 files**, `crates/mojito-checker` is larger than
Modular's entire `MojoParser` (`lib/` + `include/` = 84,923 lines). Post-W9b,
several large subsystems inside `mojito-checker` are ready for major cleanup
without colliding with W10:

- **Safe and high-value post-W9b:**
  1. **Collapse `checker/comptime_validation.rs` (8.1k) and
     `checker/builtin_fold.rs` (1.9k):** Once W7d/W8/W9a/W9b finish, checking is
     uniformly symbolic over `kgen` attributes and emits `hlcf.comptime.if` /
     `hlcf.comptime.for` directly. Fold the remaining comptime-validation and
     builtin-folding logic into normal checking + `kgen::parameter_evaluator`
     and delete the parallel walkers.
  2. **De-duplicate `checker/constraints.rs` (8.7k):** Strip constant/parameter
     folding and comparison logic that duplicates what `mojito-dialect::kgen`
     now owns (landed in W6–W7).
  3. **Shrink `checker/origins/` (~8.4k across 5+ files):** After `waist-w7c`
     (typed origin attribute classes) and R3589 (no body-inferred effect
     replay), remove residual origin bookkeeping that
     predated typed origin attributes.
  4. **Unify parallel call/member/subscript/operator paths:** Across ~3,800
     incremental roadmap fixes, `call_inference.rs` (4.0k), `indexing.rs`
     (2.3k), `operators.rs` (1.6k), and `initializer_list.rs` (1.7k) grew
     separate special cases. Consolidating them around one core callable
     resolution path reduces both line count and future bug surface.
- **Explicitly defer until Horizon 3 (W10) to avoid throwaway work:**
  - Do *not* rewrite `StructInfo`, `TraitInfo`, `ConformanceFacts`, or
    `DeclarationTables` in `checker/declarations.rs` — W10.1–W10.5 replace them
    with ops.
  - Do *not* polish `crates/mojito-checked` internals (`emitted/seal.rs`,
    `NodeFacts`, `CheckedTables`) or `crates/mojito-comptime` (`synth.rs`) —
    W9c and W10 delete both crates outright.

### Priority 4: Retire `mojito` Gap Dialect Ops & Pliron Stand-Ins (~8k–15k lines saved)

`crates/mojito-dialect/src/mojito/` is **5,843 lines** (26 ops, 25 attrs), with
adapter glue spread across `transforms/` and `mojito-pliron`. Everything here is
below the checker and completely independent of W10:

- Upgrade to a Pliron release carrying the already-merged upstream fixes
  (pliron#331 dialect enumeration, #332 DCE fix, #333/#334 `OpOrderAnalysis` /
  `BlockOrderAnalysis`, #337 `check_dialect_legality`) and delete Mojito's local
  stand-ins (`dialect_legality.rs`, source-scraping inventory checks).
- Upstream and retire the remaining Pliron-side stand-ins listed in
  [pliron-future.md](pliron-future.md) (`#mojito.uniqued_loc`, `mojito.index`,
  `mojito.unrealized_conversion_cast`, arbitrary string `sym_name`, per-arg
  block locations).
- Replace transitional MIR-shaped `mojito.*` ops (`mojito.body`, `mojito.slots`,
  `mojito.place`, `mojito.destroy`, `mojito.ref_make`, etc.) with native
  `lit`/`kgen`/`pop` ops wherever W8–W9b have removed the last MIR-era
  assumption.

### Priority 5: Tighten `mojito-dialect/src/transforms/` & `mojito-native/src/native/mono/` (~5k–10k lines saved)

`transforms/` (36.1k lines, 70 files) and `mono/` (19.1k lines) still carry
artifacts from the W1–W4 MIR-to-dialect port:

- Remove MIR-compatibility holdovers (register-number tracking, `FreshSplice`
  workarounds, and hand-rolled cleanup walks like `forward_view.rs` where
  Pliron's own `dce`, `mem2reg`, `cfg_simplify`, and pattern-rewrite drivers
  suffice).
- Share `irbuild` walkers and `AttrTypeReplacer` utilities between `transforms/`
  and `mojito-native/src/native/mono/`.

### A Note on Unblocking Pliron Bytecode

If Pliron bytecode stays the sole blocker on Horizon 3 for a long time, you have
two strategic options during Horizon 2:

1. **Contribute Pliron bytecode upstream yourself** (matching how
   `pliron#331`/`#333`/`#337` were handled, on a branch of
   `~/src/rust/repos/pliron` proposed upstream). Since you only need a clean
   binary serialization of Pliron's core `Operation`/`Type`/`Attribute` graph
   (no MLIR backward-compatibility burden), a focused upstream PR is likely much
   smaller than waiting indefinitely — and avoids inventing a throwaway
   Mojito-only package codec.
2. **Keep Horizon 3 cleanly parked until bytecode lands.** Horizon 2 alone
   already removes **~90k–145k lines** and brings Mojito down to **~285k–340k
   total lines** (~235k–275k production lines), closing the code-size gap with
   `modular/Mojo` *without* touching W9c or W10 at all.

---

## 5. Horizon 3: Long-Range — Once Pliron Releases Bytecode

When a Pliron release ships bytecode, [road-ahead.md](road-ahead.md)'s second
block unlocks the final wave of crate deletions:

1. **`waist-w5`** — Packages hold `lit.package` ops in Pliron bytecode (R3290).
2. **`waist-w9c` (W9.18–W9.21)** — Checker emits expressions directly, packages
   stop sealing checked nodes (~20k–30k net lines saved):
   - Deletes `checker/probe.rs`, emitter undo log, `emitted/seal.rs` (2.3k),
     `NodeFacts`, `EmittedNodes`, `CheckedTables`, `CheckedOp`, `fact_store.rs`,
     the handoff half of `mojito-emit`, and `tests/emit_test.rs` (9.2k).
3. **`waist-w10a` & `waist-w10b`** — Declarations as ops, demand resolution
   (~12k–18k net lines saved):
   - Deletes the remainder of `crates/mojito-checked` (19.2k total with W9c),
     `crates/mojito-comptime` (4.4k) + `tests/comptime_test.rs` (2.1k),
     duplicate declaration tables (`StructInfo`, `TraitInfo`,
     `ConformanceFacts`, `DeclarationTables`), and the custom package table
     codec.
4. **`W10.12`** — Parser-direct-to-Pliron (~8k–12k net lines saved):
   - Deletes the persistent statement AST in `crates/mojito-ast` (7.3k) and
     statement-tree walking boilerplate in `mojito-parser` and `mojito-checker`.

*(Optional long-term Horizon 3+ item: if native Pliron/LLVM eventually achieves
full runtime parity and `mojito-vm` (9.1k) narrows from a full runtime oracle to
a pure CTFE bytecode interpreter like Modular's 2.6k `lib/Interpreter`, another
~3k–5k lines can be shed.)*

---

## 6. Projected Size Trajectory

| Milestone | Est. Total Rust | Est. Prod Rust | Est. Rust Tests | vs. Modular Mojo C/C++ (298k total / 288k prod) |
| --- | ---: | ---: | ---: | --- |
| **Baseline (2026-12-30, post-W7c)** | **436k** | **351k** | **85k** | +46% total (+72% SLOC) |
| **End of Horizon 1 (`w8`, `w7d`, `w9a`, `w9b`, `W9.17`)** | ~428k–433k | ~344k–349k | ~84k | +44% total (structure ready; big deletions gated on W5) |
| **Horizon 2.1: + `pliron-build` (ODS)** | ~395k–410k | ~311k–326k | ~84k | +33–38% total |
| **Horizon 2.2: + Rust tests → `.mojo`/`.mlir` fixtures** | ~350k–370k | ~311k–326k | ~35k–45k | +17–24% total |
| **Horizon 2.3–2.5: + checker, gap-dialect & transforms cleanup** | **~300k–330k** | **~260k–285k** | **~35k–45k** | **~Par on total & prod — before W9c/W10 even start** |
| **End of Horizon 3 (`w5`, `w9c`, `w10a/b`, `W10.12`)** | **~240k–275k** | **~215k–240k** | **~25k–35k** | **~8–19% smaller overall than `modular/Mojo`** |
