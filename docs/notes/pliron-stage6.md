# Pliron Stage 6 — Optimization and Distributable Artifacts (record)

Implementation record for Stage 6 (plan: `pliron-stage6-plan.md`). The
sections below are the binding policy decisions as landed; changing any of
them is a reviewed policy change. Status: complete and promoted. The LLVM 23.1
upgrade rehearsal and promotion decision are recorded in
`pliron-promotion.md`.

## Optimization profiles and pipelines

`src/backend/pliron/pipeline.rs` is the single owner of optimization
policy. Public profiles: `O0` (default) and `release` (`--native-opt
release`, with `1` a permanent alias). Both share the pliron cleanup stage
— per-function `mem2reg` then `dce`, run between whole-module
verifications; profiles diverge only at the LLVM stage, where `release`
runs `opt -passes=default<O1>` over emitted bitcode out of process
(pliron-llvm 0.17 keeps its `LLVMModuleRef` private). `Pipeline::describe`
is pinned by expect-tests, so any pass-list or pipeline-string change is a
deliberate diff. `default<O2>` was not evaluated; adopting it requires the
benchmark gate below. `MOJITO_PLIRON_VERIFY_EACH_PASS` verifies around
every individual pass (the instrumented lane); production verifies before
and after the whole pipeline.

Analysis invalidation is tested against pliron 0.17's real
`AnalysisManager` (`src/backend/pliron/pipeline.rs` tests): a mutating
pass that does not preserve evicts, preserved-or-unchanged retains, a
wrongly-preserving pass demonstrably serves stale data, and a change
inside the production `NestedOpsPass` boundary evicts module-level
analyses (eviction is by analysis type across all op keys). pliron 0.17
has no analysis-dependency tracking and no per-scope analysis-manager
hierarchy; the tests are scoped to what exists.

## Toolchain and tool pins

`crates/mojito-pliron/src/toolchain.rs` resolves `clang`/`opt` to absolute PATH
entries once, requires LLVM major 23 (the `llvm-sys = "231"` pin), and
validates the runtime archive — provenance, sha256, and the
`mjrt_abi_version` value read mechanically from the archive — before any
frontend work (`check_toolchain`). `--print-toolchain` reports it all as
stable `key\tvalue` lines. Tool invocations pin `LC_ALL=C`, pass
`--no-default-config` and an explicit `--target`, and executable links add
`-Wl,--build-id=none`; the clang argument order is snapshot-pinned.

Runtime discovery order: `--runtime-lib` → `MOJITO_RUNTIME_LIB` →
installation bundle (`<exe>/../lib/`) → development target tree. Explicit
steps naming a missing file are hard errors, never fallthroughs.

## Debug information policy

`--native-debug lines` (the default; `none` opts out) emits DWARF 5 line
tables, the pin's `-g1` (`LineTablesOnly`), from op locations, as MLIR's
LLVM translation emits them for the pin: pliron-llvm's conversion
(`ToLLVMOptions::debug_info`, `src/backend/pliron/debug.rs` holds its
options) gives each function with a located op a subprogram and every
instruction a `!dbg` from its op's location, line 0 for an op without
one. A MIR op's call-site chain (`MirLoc`) lowers to pliron's
`callsite(callee at caller)` with the callee frame `Named` after the
inlined function, which the conversion turns into `inlinedAt` over that
function's inlined subprogram: a plain `@always_inline` or automatically
inlined callee keeps its own lines, and a `nodebug` one's code is at the
call. A frame in a source the backend does not register (a library
file) is left out, so its code sits at the call. The heavy lane's
`pliron_debug_info_verifies_across_the_corpus` converts every runnable
fixture with debug information under the LLVM verifier. `DIFile` names
are the compilation's source labels —
relative labels exactly as given, an absolute CLI path degraded to its
file name — with an empty compile-unit directory, so no absolute or
temporary path is ever embedded (test-pinned). Textual
IR and the JIT never carry debug info. Backtraces resolve exact
file:line at `O0` and retain call-site lines at `release` (inlining may
merge frames). Policy: debug info stays in the emitted image at both
profiles; stripping (and separate debug files) is the deployer's choice —
no strip emission mode exists.

## Artifact contract

Every binary artifact is written failure-atomically (temp + rename in the
destination directory; failures preserve prior outputs). `--emit obj`
objects contain the synthesized C `main` wrapper and ship a sidecar
`<obj>.link.tsv` (schema, target, ABI version, object and runtime sha256,
ordered libs, clang major); `mojito link OBJ -o EXE` validates every field
against the resolved toolchain and issues the same deterministic link
line. Executables are self-contained PIEs: x86-64, non-executable stack,
dynamic dependencies limited to libc/libm/libgcc_s/ld-linux, the
`mjrt_abi_version` anchor exported (all test-pinned via
`src/backend/pliron/inspect.rs`, the pure-Rust `object`-crate reader).

## Reproducibility

Two fully independent clean builds are byte-identical for bitcode,
objects, link manifests, and executables at both profiles, debug info
included (`pliron_repro_test`, with per-section sha256 diffs on
mismatch). Known residual nondeterminism: the *textual* `--emit ll`
output at `release` embeds the PID-unique scratch bitcode path in its
`; ModuleID =` comment line (text-only; no binary artifact is affected).
Development-built artifacts legitimately embed cargo paths in the runtime
archive's DWARF; bundle builds remap them (`--remap-path-prefix`) and the
packaged compiler and runtime carry no build-tree paths.

## Distribution

`scripts/package-pliron` produces `dist/mojito-<version>-<triple>/`
(`bin/mojito`, `lib/libmojito_runtime.a` + `lib/runtime-link.tsv`,
`lib/mojito/std.mojoc` — the standard library's package, which the
bundle's own `mojito precompile` writes and an installed compiler
refuses to compile without, as upstream ships `lib/mojo/std.mojoc` —
`share/mojito/stdlib` — an installed compiler resolves
`<exe>/../share/mojito` before any development tree —
`share/mojito/smoke`, `share/doc`, `manifest.tsv`, `checksums.sha256`)
plus a deterministic tar (`--sort=name --mtime=@0 --owner=0 --group=0`,
`gzip -n`), and smoke-compiles and runs a program from a relocated copy
of the assembled bundle in a clean environment. `pliron_dist_test` proves relocated-bundle
discovery (paths with spaces/non-ASCII), bundle-stdlib and package
service with the development tree hidden behind a mount namespace, `--runtime-lib`
precedence, empty-environment execution, and actionable rejection of
missing, corrupt, and ABI-mismatched runtimes.

## Benchmarks

`benchmarks/native/` holds the nine-category corpus (differentially
validated at both profiles), `manifest.tsv`, and `noise-policy.md` (the
authority for sampling, MAD conclusiveness, and regression thresholds;
`tools/bench` mirrors its `--check` thresholds). `tools/bench`
(`mojito-bench`, outside the workspace) measures compile wall/phase
times (`--timings`), peak RSS via `wait4`, artifact sizes, executable
runtime, and the VM baseline; raw JSONL with a runner-metadata record,
median/MAD TSV summaries, a seeded-slowdown self-test, and the
`check-pliron` smoke subset. `scripts/bench-pliron` is the release-build
performance lane; `run-bench-baseline.sh` scripts the pinned-runner
capture (two agreeing runs, governor pinned).

## Dependency-upgrade rehearsal

Completed 2026-09-08 by moving from the 0.17.0 crates.io release and
`llvm-sys 221` to Pliron revision `477e6b0e` and `llvm-sys 231`. The small
adaptation set was limited to moved given-name/byte-attribute APIs, boxed typed
constant attributes, explicit alloca address spaces, and JIT context ownership.
No fork, MIR change, native ABI change, or new dependency edge was required.
See `pliron-promotion.md` for gate evidence and the resulting support decision.

## Acceptance evidence

Recorded 2026-08-26 on the pinned runner (`pop-os`), with the dependency
upgrade completed on 2026-09-08:

1. Pinned-runner baseline committed under
   `benchmarks/native/baseline/pop-os/` (two agreeing governor-pinned
   runs per the noise policy). Budget evaluation
   (`scripts/stage6-budget-report` over `summary.tsv`): release 1.40x
   over `O0` by exec geomean (budget 1.15x) and far past the VM budget;
   no fixture regresses >10% at release; compile median release 1.04x
   worst-case (budget 2.0x); peak RSS 1.02x worst-case (budget 1.5x);
   exe-size geomean 1.00x (budget 1.10x, unstripped upper bound);
   startup within allowance. Waivers: the "O0 within 1.15x of the
   pre-Stage-6 compile baseline" line is N/A — no pre-Stage-6 baseline
   was ever captured, so this baseline is the first reference point; and
   a handful of micro-metrics (sub-ms startup walls, few-KB RSS medians)
   jitter above the MAD conclusiveness bound, but every affected verdict
   passes with margin several times the jitter.
2. Full gates: `scripts/check` (3322/3322 workspace tests, fmt, clippy)
   and `scripts/check-pliron` (344/344 pliron-lane tests, spike gate
   11/11, bench smoke) — the complete parity + sanitizer lanes at both
   profiles run inside the pliron gate's manifest test.
3. Container-based compiler-free execution: the packaged bundle compiled
   the smoke fixture and the executable ran in a bare `ubuntu:24.04`
   container printing `mojito bundle ok` (the automated approximation —
   `env -i` + DT_NEEDED inspection — remains in `pliron_dist_test`).
4. The dependency-upgrade rehearsal completed as described above.

## Regression-free period accrual

Green full-gate runs recorded toward the promotion decision's sustained
regression-free period (`scripts/run-overnight-gates`: default gate,
pliron gate, differential conformance):

- 2026-08-28 — all three PASS (default 3451/3451 workspace tests plus
  fmt/clippy; pliron lane 344/344 with spike gate 11/11; conformance
  215/215 vs the pinned `1.1.0.dev2026082605`), covering the 2026-08
  collection-parity, ref-field struct-return/borrowing-view, and
  ref-field-place + explicit-origin-argument work. Log:
  `target/overnight-gates/20260828T122111Z/`.
