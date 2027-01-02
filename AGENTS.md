# AGENTS.md

Repository guidance for all coding agents. Tool-specific setup (e.g. Claude
Code's context imports) lives in the per-tool file that points here, such as
`CLAUDE.md`.

## Start Here

Mojito is a Rust compiler for a strict, executable subset of current Mojo. The
register VM is the sole runtime and executable oracle; there is no tree-walking
execution path.

**Architectural direction.** Resembling Mojo's own implementation as closely as
a small compiler can is a **goal**, not a divergence we have accepted. Where
Mojito's structure departs from Mojo's, that gap is something to close, and the
closing is staged over a long horizon rather than promised for any one release.
Read a rule below as the arrangement the code follows *today*, not as a claim
that the arrangement is right.

**Backend direction.** The end goal is native code below a verified,
Mojo-shaped waist. The prioritized native backends are
[Pliron](https://github.com/pliron-org/pliron) — a Rust-native, MLIR-inspired IR
framework whose LLVM dialect emits LLVM IR; `docs/roadmap.md` contains the
staged adoption and fallback plan — and Cranelift, with a C or C++ source backend as a possible
additional target. Pliron is a required, Rust-only dependency of the default
build, and LLVM stays behind the `backend-pliron` feature. The elaborator's
`kgen.func` ops in `mojito-dialect`, which the dialects' verifier checks, are
the concrete program both the VM and the native lowering consume, and the VM
remains the executable semantic oracle. The emitter (`mojito-emit`) builds
every body as `kgen.generator` ops from the checked program, in one module
that every pass up to the elaborator runs on in place, and an imported
package's bodies are such ops in the package's own context, cloned into a
program that reaches them. `mojito-dialect` holds the values an op holds and
the rules the emitter and the passes read. The
serialized backend-independent artifact (`emit-mir`, `exec`, `opt`) is the dialects'
module of those generators in text (`docs/artifact-format.md`), which `exec`
elaborates as `run` does.
`docs/pliron-future.md` assesses what a Pliron-centered architecture would
cost above the waist, and `docs/pliron-backend-pivot-plan.md` stages the move
below `CheckedProgram`, from the native lowering upward. The arrangement here
stays the rule the code follows until a further migration stage actually
lands. See the `waist` and `native` tracks of `docs/roadmap.md` for the
ordering.

Read these documents before changing behavior:

- `docs/features.md` — authoritative support matrix.
- `docs/symbol-map.md` — symbol-level ownership and navigation map.
- `docs/architecture.md` — pipeline invariants and phase design.
- `docs/grammar.md` and `docs/frontend.md` — accepted syntax and parser design.
- `docs/roadmap.md` — current direction, pending work, and task lifecycle policy.
- `docs/parametric-mir-plan.md` — the staged plan toward Mojo's pipeline
  order (parametric generators, one elaborator), behind the roadmap's `pmir` track.
- `docs/non-goals.md` — what we have decided not to do, and what would reopen it.
- `docs/native-abi.md` — the normative native target/layout/runtime-ABI
  contract; owned in code by `crates/mojito-native-core` (target/rt_abi,
  below the dialects), `crates/mojito-dialect` (each type's layout, a
  constant's bytes), and `crates/mojito-native` (mono/mangle, above it), and
  implemented by the `crates/mojito-runtime` workspace member.

Do not copy the feature inventory into this file. Update `docs/features.md` when
support changes and update `docs/symbol-map.md` when ownership or entry points
move.

## Workspace Layout

The compiler is a Cargo workspace with one crate per phase under `crates/`;
the root `mojito` crate is the facade: driver (`compiler::Compiler`,
`artifact`), CLI (`main.rs`), and a `lib.rs` re-exporting every crate at its
historical `mojito::<module>` path, so tests and consumers never spell crate
names. Bottom-up dependency order (Cargo-enforced):

```text
mojito-common      token/literal/error/slot/binding-owner vocabulary (no
                   mojito deps)
mojito-ast         AST + structural call binding (call.rs) + lang-item table
mojito-symbol      callable identity / overload mangling + symbol references
mojito-lexer       tokenization
mojito-parser      parsing
mojito-module      linking + bundled stdlib root
mojito-native-core native target/rt_abi + the target a layout query asks
                   (below the dialects)
mojito-dialect     Pliron dialects shaped like upstream's (LLVM-free,
                   required; holds the concrete program the VM runs, the
                   one form of a type, a parameter, a value, and an origin,
                   the program's declarations and a package's records of its
                   own, each type's native layout, the tables of ops,
                   intrinsics, and C callees both backends read,
                   the ownership, call, inlining, and folding rules the
                   emitter and the passes read, and
                   check-lifetimes: ownership/liveness + drop elaboration)
mojito-checked     the CheckedProgram semantic handoff + the package file
mojito-emit        the emitter: the program's declarations, then each
                   body's slots numbered and its ops built straight from
                   its checked statements (upstream's IREmitter), with the
                   rules for a call's defaults, collectors, and loans it
                   alone reads
mojito-checker     semantic checking (+ explicit_destroy), handing each
                   statement to mojito-emit where its check ends, in the
                   one Pliron context both use
mojito-vm          register VM + Backend enum (seam contract)
mojito-native      the elaborator (mono, for both backends) + mangling;
                   runs compile-time applications on mojito-vm (the one CTFE)
mojito-pliron      Pliron/LLVM backend (only crate that may need LLVM)
mojito-comptime    elaboration above the check (folds closed values, never a call)
mojito (root)      facade: compiler driver, CLI, re-exports, tests/
```

**Rule:** a crate may depend only on crates above it in this list (the crate
DAG is not the pipeline order — see `docs/architecture.md` §Workspace
Layout). If a change seems to require a new dependency edge, stop and raise
it as a design question rather than adding the edge to fix a compile error.
The default lane must never build LLVM: only `mojito-pliron` (reached via
the root `backend-pliron` feature) may, and `scripts/check` excludes it.

## Non-Negotiable Invariants

1. Mojito is a subset of current Mojo with a short, explicit list of
   extensions. Accepted programs use valid Mojo syntax and semantics; Mojito
   may reject valid Mojo but must not invent a different language. An
   extension is *kept* only when it tracks an announced upstream direction
   (today: what upstream's enum proposal adds to the `enum` and `union`
   declarations the pin has, a gap roadmap entries R3655 to R3657 close) and
   is listed in `docs/non-goals.md`; every other
   Mojito-only acceptance is a divergence on `docs/roadmap.md`'s `divergences` track,
   waiting to be withdrawn. Both kinds keep their fixtures under
   `assets/extensions/`, where `scripts/sweep-assets-mojo --extensions`
   asserts the pin rejects each one — every fixture in the ordinary `assets/`
   `_ok` folders must compile with the pinned Mojo, which the same script
   checks. The five error folders are gated the
   other way round, by `--errors`: the pin must reject what they claim it
   rejects, and compile-and-trap what `runtime_error` claims, per fixture in
   `conformance/assets-mojo-errors.tsv`.
2. Unsupported semantics fail explicitly. Prefer an early, contextual checker
   error; use `EmitError` or `RuntimeError::Unsupported` only for a
   genuine later-phase boundary.
3. `Compiler` owns the production pipeline:

   ```text
   source -> lex -> parse -> link -> prepare -> comptime elaboration
          -> one check (CheckedProgram): every declaration, then a body at a
             time, each statement emitted where its check ends
             (emitter: its slots, then kgen.generator ops)
          -> lower-semantic-cf (each `finally` copied, dead code erased)
          -> check-lifetimes (ownership/liveness, then drop elaboration,
             a function at a time) -> lower-lit
          -> pre-elaboration passes -> elaborator (native::elaborate): kgen.func ops
          -> placement for the VM -> post-elaboration passes (finish_concrete) -> VM
   ```

4. `CheckedProgram` is the semantic handoff. Later phases consume checked facts;
   they do not silently re-check or recover unchecked execution.
5. The emitted `kgen.generator` ops are the *pre-elaboration* waist. The
   elaborator consumes them, their types and symbols checked by the ops' own
   verifiers and their ownership by `check-lifetimes`, with checked
   declaration metadata, rather than rediscovering language rules from AST
   syntax. The VM and the native backend both run the
   elaborator's verified `kgen.func` ops, which `mojito-dialect` holds, and
   there is no other concrete form. Moving the waist further
   is a staged decision recorded in `docs/pliron-future.md` and
   `docs/pliron-backend-pivot-plan.md`, never an incidental consequence of
   another change.
6. `crates/mojito-ast/src/call.rs` owns structural call binding and
   `crates/mojito-symbol/src/symbol.rs` owns callable identity. Do not
   duplicate either policy in the checker, the emitter, or the VM.
7. Preserve source/module provenance on every AST and lowered location.

## Working Practices

- Inspect the worktree before editing. Existing staged and unstaged changes belong
  to the user; preserve unrelated work.
- When a decision comes down to following Mojo or not following Mojo, always
  follow Mojo. This applies to semantics, which match the pin, and to
  structure, which resembles Mojo's own implementation, even when the
  Mojo-shaped option is more work. Do not ask the owner to choose between the
  two, and do not plan a Mojito-only shortcut as the chosen path. If following
  Mojo cannot be done now, stage it: a plan's slices must each move Mojito
  closer to Mojo, and any gap left behind is filed as a divergence on
  `docs/roadmap.md`.
- A performance limit never gates a slice that moves Mojito toward Mojo's
  structure. Measure and record the cost, and file what is worth winning
  back as an optimization entry, never as a Depends of a structural slice.
  Only a slowdown of several times is a reason to stop and ask the owner.
- Order items public-first, strictly. Rust ignores item order, but readers should
  not: put every public item at the top so a top-down read shows what the file
  exports. Layout within a file: module docs and `use`/`mod` imports; then public
  items (`pub`, then `pub(crate)`/`pub(super)`), with a public type immediately
  followed by its own `impl` blocks; then private items; then `#[cfg(test)]`
  modules last. Public functions bubble to the top even when that separates them
  from a private helper only they use. Within the private section, order by
  fan-in: a helper called by many items sits higher, and the more solitary a
  helper is the lower it sinks.
- Prefer ripgrep (`rg`) for repository searches, and make focused, reviewable
  edits.
- Third-party crates are welcome. Any crate under a compatible license (MIT or
  Apache-2.0) may be added, and for a hard, well-studied algorithm — float
  formatting, Unicode tables — a maintained crate is preferred over a
  from-scratch implementation. The constraints that remain are the crate DAG
  above, the rule that only `mojito-pliron` may pull in LLVM, and
  `crates/mojito-runtime`'s ban on depending on the `mojito` crate or a native
  toolchain.
- Prefer macro-free Rust, then a declarative `macro_rules!` macro, and a proc
  macro last. Avoid `dyn`: use a generic, an enum, or an `fn` pointer first.
  When two designs do the job, choose the simpler one.
- Dependencies name released versions (`pliron = "0.20.0"`), never a git
  URL, revision, or branch. A direct pointer to a repository is for testing
  an unreleased fix only, and it goes back to a numbered release before the
  test's task is reported complete. Pliron is no exception: the committed
  `Cargo.toml` names a Pliron release and has no `[patch]` table. A fix
  Mojito makes to Pliron goes on its own branch, to be proposed
  upstream. Until a release carries it, Mojito
  carries a stand-in of its own, such as a `mojito` dialect type
  (`docs/pliron-future.md`, "Pliron-side work").
- Add positive and negative tests at the phase that owns the rule.
- Parser support is not semantic support. Keep those states distinct in code,
  diagnostics, and `docs/features.md`.
- When syntax changes, update `docs/grammar.md` first and parser tests with the code.
- When public pipeline or symbol ownership changes, update
  `docs/architecture.md` and `docs/symbol-map.md`.
- Keep comments about current invariants. Historical comparisons belong in design
  notes or commit history, not production-code commentary.
- No document refers to a local git checkout of an external project, such as
  Modular's or Pliron's repository. Cite the upstream repository instead, by
  a GitHub link at a commit where the revision matters, and give paths
  relative to its root.
- Keep `docs/roadmap.md` to work that is actually next. An item we decide
  not to do moves to `docs/non-goals.md` with its reason, rather than sitting
  unchecked forever.
- A rule that holds across many sites (a verifier check, a pass invariant,
  an operand or calling convention) is enforced sites-first: put the check
  in place, find every site it reaches (`scripts/smoke --suites`,
  `scripts/focused`, or a search for every construct that reaches it), and
  fix or file them as one list. Never tighten it one construct per session,
  discovering the next site each time.
- Keep a rule's sites to what programs spell. If a site is a construct no
  corpus fixture or bundled library function spells, and the rule would
  need new support for it, the checker rejects that construct explicitly
  (invariant 1 permits rejecting valid Mojo). Record it in
  `docs/non-goals.md` with a spelling that runs. Do not file it as a
  prerequisite. Rare shapes filed one prerequisite at a time are how a
  plan's residue outgrows its slices (2026-11-27).
- A failure your own change causes is never residue. Fix the code, or update
  the test, snapshot, or golden the change makes stale, in the same task.
- Size every `docs/roadmap.md` entry so one session can land it and delete
  it: `scripts/claude_loop.py` counts a task done only when its entry is
  gone. Split multi-session work, including a plan's multi-session slices,
  into separate entries chained by Depends bullets. An entry that cannot
  land until something outside Mojito happens, such as a Pliron release,
  carries a `Waits on` bullet instead, which keeps it out of the loop's
  work order (the roadmap's **Entry Style** section).
- Size every track so one loop run (`scripts/claude_loop.py --track T`)
  lands it in a day: a plan files at most eight entries in a track. A plan
  with more slices files one track per stage, or per part of a stage
  (`waist-w4a`, `waist-w4b`), the first entry of each depending on the
  last of the track before it. A session's splits and follow-ups stay in
  their entry's track only when that entry depends on them.
- When a track's intro names an entry that collects small leftovers, a
  session adds a small leftover to that entry as a probe bullet instead of
  filing a new one.
- Write `docs/roadmap.md` entries for a human reader: one problem per
  checkbox, its first sentence stating the issue (or that it is not to be
  fixed, and why), then short bullets — never a semicolon-chained paragraph.
  The roadmap's **Entry Style** section is the rule.
- Roadmap entries have stable IDs (`R12`), never positions: reserve one with
  `scripts/roadmap.py new-id`, cite entries only by ID, never renumber, and
  run `scripts/roadmap.py lint` after editing the file. The work order is
  computed (`scripts/roadmap.py list [--track T]`), so landing, filing, or
  moving an entry edits that entry alone.
- `commit_msg.txt` (untracked, repo root) is **overwritten** with one new
  paragraph per task — never appended, no footers. It must never exceed 100
  words and should usually be far shorter: two sentences saying what the
  change does and what it fixes. Fixture names, counts, ratchets, symbol
  names, and residues belong in the docs, not here. The long paragraphs in
  the committed history are not the model.

## Commands

**Testing during development is deliberately minimal.** The repository owner
runs the full gate (every suite, the corpus binary, and the pliron manifests)
overnight and triages failures in the morning; that is where broad
verification happens. In-session verification must take seconds, not hours:

- The in-session gate is `cargo build` plus `cargo run -- run FILE` on the
  handful of fixtures/probes that exercise the touched behavior (and
  `--backend pliron` on them when native lowering changed). Nothing more.
- Do NOT run test-suite binaries (`cargo nextest run --test …`), corpus
  filters, `cargo nextest run --profile quick`, `scripts/check`, or the pliron
  manifest regenerations unless the owner asks for them in the session. Say
  in the summary which checks were left to the nightly gate.
- A single named test is fine when it pins the exact behavior being changed:
  `cargo nextest run test_name`.
- New `assets/ok` fixtures: add their manifest rows by hand (parity:
  `exe-differential`/`sanitized` when the native run matches; scalar:
  `ineligible`/`no-scalar-entry-shape` unless the fixture has a scalar
  `compute` entry), bump the exe ratchet in `tests/heavy/main.rs`
  (`differential == N`) by the row count; do not run the
  regeneration. A row
  goes in its folder's sorted position, since the sweep sorts. Both mistakes
  — a misplaced row and an under-bumped ratchet — used to surface only in the
  heavy lane, days later; `scripts/check-parity-manifest` now catches them in
  the default gate, so run it after hand-editing either manifest.
- `scripts/smoke` runs a corpus cross-section on both backends in under a
  minute (`docs/usage.md` §Smoke check), and with `--suites` also compiles
  every test target and runs the dialect pass, emission, and
  Pliron backend suites. `scripts/claude_loop.py` runs `--suites` after every task, so a
  session need not; run it when fixing a failure it reported, or to find
  every site of a rule being enforced sites-first.
- `scripts/focused` runs the fragile-area fixtures in
  `tests/focused/list.txt` through every corpus group and natively in about
  four minutes (`docs/usage.md` §Focused check). It is the owner's
  between-gates check; a session runs it only when fixing a failure it
  reported, as with smoke.
- CLI: `cargo run -- <lex|parse|check|own|run> [FILE]`
- Module roots: repeat `--module-path PATH` / `-I PATH`; `--stdlib PATH` is
  another search root. `std` always comes from the bundled library.

The memory-heavy corpus sweeps are their own lane
(`scripts/check-pliron-heavy`, `tests/heavy/`): never run them beside the
rest of the suite, and never in-session unless the owner asks.

Before reporting a task complete: `cargo fmt --all`, `git diff --check`, a
clean `cargo build`, and a clean Clippy run (`cargo clippy --workspace
--exclude mojito-pliron --lib -- -D warnings`) whatever the size of the
change — it takes seconds. Fix every Clippy warning by rewriting the code the
lint points at; do not add `#[allow(clippy::…)]` directives. An existing
`allow` elsewhere is not precedent: an exception needs a very good reason,
stated in the directive's `reason = "…"` and in the task summary. Full tests
and the manifests are the nightly gate's job — report what was and was not
run.

## Test and Fixture Ownership

Integration tests are grouped by phase: lexer, parser, checker, comptime,
emission, dialects, ownership, drops, VM, modules, symbols, compiler driver, and self-hosted
stdlib. `tests/evaluator_test.rs` is a historical filename; it exercises the
compiler-and-VM execution path.

Files under `assets/<outcome>/` run through the whole pipeline as one
generated test per fixture in the `tests/corpus_test.rs` binary
(`harness = false`, libtest-mimic), grouped as `assets_*`, `vm_ok`,
`artifact`, `verify::*`, `origin_*`, and `ownership_*` — each group pinning a distinct
pipeline entry path; the phase-grouped files keep only targeted tests. The
outcome folders are `ok`, `parse_error`, `type_error`, `runtime_error`,
`ownership_ok`, and `ownership_error`. See `assets/README.md`.

`tests/heavy/` is a separate test target (`heavy`) holding the
memory-heavy Pliron corpus sweeps: the two generated manifests
(`conformance/pliron-scalar.tsv`, `conformance/pliron-parity.tsv`) with
their coverage ratchets, the negative-ownership corpus check, and the
corpus-wide debug-correlation premise. Each compiles several hundred
fixtures through the front end and the native backend and peaks at several
gigabytes, so it is excluded from `scripts/check-pliron`;
`scripts/check-pliron-heavy` runs it alone, one sweep at a time, and the
overnight gate (`scripts/run-overnight-gates`) runs that script as its own
step, directly after `check-pliron`. Put a new whole-corpus sweep there, not in `tests/pliron_*.rs`.

`tests/dialect_passes/<pass>/` holds the pass tests of the passes over the
dialects, dialect text in and the printed module out, run by
`tests/dialect_pass_test.rs`; a new pass adds its cases there
(`tests/dialect_passes/README.md`). `tests/dialect_verifier/<dialect>/`
holds the cases of the dialects' verifiers, a clean module and the refused
ones edited from it, run by the same binary
(`tests/dialect_verifier/README.md`): a new rule of an op's verifier or a
symbol use adds its cases there. A rule of a value's end is a case of
`tests/dialect_passes/check-lifetimes/`.

`tests/emission/<directory>/` holds the tests of what the emitter builds, in
the shape of upstream's `Mojo/test/mojo-parser`: a Mojo program with
`# CHECK` lines matched against its ops at the point of the pipeline its
`# RUN:` line names, run by `tests/emission_test.rs`
(`tests/emission/README.md`). A new assertion on emitted or lowered ops is a
case there, never a Rust assertion on an op. A Rust test that asks what
functions a program defines or calls reads its module through
`tests/module_ops/mod.rs`.

Every executing test goes through `Compiler` (`compile_source`,
`compile_path`, or `compile_unlinked`, with `with_snippet_module_scope` for
snippet programs that keep executable statements at module scope): the VM
runs the elaborator's `kgen.func` ops only, and no test seam runs a checked program without
the elaborator. The raw phase functions (`link`/`parse` → `elaborate` →
`check_program` → `emission::emit_declared_program`, which emits a program whose
check emitted nothing) are for phase tests only, and
a std-linked checker test checks through `Compiler::check_source`, against
the cached package, never the whole library from source.
- DO NOT generate narrative comments that merely restate what the code does.
- DO NOT re-implement existing types or functions; check existing modules first.
- Prefer idiomatic Rust patterns (e.g., `.map()`, `.and_then()`, `?` operator) over nested `match` or `if let` blocks.
- Never generate placeholder `todo!()`, `unimplemented!()`, or panic macros unless explicitly instructed.
