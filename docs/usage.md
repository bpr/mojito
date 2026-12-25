# Using Mojito

Building and testing the compiler, running programs through the CLI, adding
fixture coverage, running differential conformance against Mojo, and embedding
the compiler as a Rust library. For what the language supports, see the
[feature matrix](features.md); for the project narrative, see the
[overview](overview.md).

## Build And Test

```sh
cargo build
cargo test
cargo clippy --all-targets
```

If your local environment sets `RUSTC_WRAPPER` to a tool that cannot write its
cache, this form is useful:

```sh
env RUSTC_WRAPPER= cargo test
env RUSTC_WRAPPER= cargo clippy --all-targets
```

### Smoke check

`scripts/smoke` is the fast check between a change and the overnight gate.
It builds the CLI and runs the fixtures listed in `tests/smoke/fixtures.txt`,
a cross-section of the corpus, in under a minute:

- a `run` fixture must exit 0 on the VM, print its golden output
  (`tests/smoke/expected/`), and print the same natively;
- a `vm` fixture is checked on the VM alone;
- a `reject` fixture must fail `mojito check` with its `# expect:` text.

```sh
scripts/smoke                 # VM and native
scripts/smoke --vm-only       # no LLVM needed
scripts/smoke --suites        # also compile every test target and run the suites
scripts/smoke --filter dict   # fixtures whose path contains `dict`
scripts/smoke --bless         # record the VM's output as each golden
```

`--suites` adds what a session's own testing never reaches, about a minute
more: `cargo check --tests` over the workspace, one failure per target whose
tests do not compile, and each `suite <target>` line's root test target run
whole, one failure per failing test (the dialect pass cases, the emission
cases, and the Pliron backend's own tests).

It exits 1 when a fixture fails and 2 when the build does, and keeps the
report in `target/smoke/last.log`. `scripts/claude_loop.py` runs it with
`--suites` after every task (`--no-smoke`, `--smoke-vm-only`, `--smoke-fix
N`), so a task that breaks a suite repairs it before the next task starts. Add a fixture to the
list, then bless it, when a gate failure shows a feature the list misses.

### Focused check

`scripts/focused` is the tier between smoke and the overnight gate: it runs
the fixtures and named tests in `tests/focused/list.txt`, the areas recent
gates broke, in about four minutes (its budget is ten). The list has two line kinds:

- `fixture <path under assets/>` runs every `corpus_test` trial the harness
  generates for that file (`assets_*`, `vm_ok`, `artifact`,
  `pre_elaboration`, `verify`, `roundtrip`, and the origin and ownership
  groups), in a process of its own with `MOJITO_CORPUS_FOCUS` set to the
  path, then the native differential its `conformance/pliron-parity.tsv` row
  allows: an `exe-differential` fixture must print the same on both
  backends, an `error-differential` one must fail on both, and one without
  such a row (an `undefined` one, whose run the pin leaves undefined,
  included) is checked on the VM alone;
- `test <root test target> <name>` runs that named test, after confirming
  the target still lists it.

```sh
scripts/focused                 # VM and native
scripts/focused --vm-only       # no LLVM needed
scripts/focused --filter span   # entries whose path or test name contains `span`
scripts/focused --no-build      # the newest built test binaries
scripts/focused --jobs 12       # entries in parallel (default 8)
scripts/focused --from-gate LOG # list lines for a nextest gate log's new failures
```

It exits 1 when an entry fails and 2 when the build does, prints
`FAIL fixture <path>` or `FAIL test <target>::<name>` with the detail, and
keeps the report in `target/focused/last.log`. A fixture or test an overnight
gate finds broken joins the list under a dated `Gate failures` heading
(`--from-gate` prints the lines a `check-default.log` adds, mapping each
failing corpus trial to its file through the harness); a
fixture that is red today waits for the entry that owns it, so the tier
stays green until something regresses.

### Freeing disk space

`scripts/clean-target` lists the old cargo builds and probe dumps that can be
deleted, and `scripts/clean-target --delete` deletes them, cheapest to lose
first, until 400 GB are free (`--free GB`). It keeps what the last three days
wrote (`--days N`), what holds a script or notes, and what a document names,
except that its last resort is the `target/debug` build. It
refuses to delete beside a build, the overnight gate, the loop, or VS Code.

### Emission cases

`tests/emission/` holds Mojo programs with the ops expected of them written
in `# CHECK` lines. Run one by its trial, and read the ops it matched in the
file it writes:

```sh
cargo nextest run --test emission_test emission::exprs::subscripts
less target/tmp/emission/exprs/subscripts.CHECK.mlir
```

`tests/emission/README.md` has the `# RUN:` lines a case may use and the
rules for writing one.

### Stdlib-name literals

`scripts/check-stdlib-names` (a `scripts/check` step, under a second) keeps
compiler code from naming more bundled library declarations by their
spelling. It counts, per file under `crates/`, the string literals that spell
a top-level `struct`, `trait`, or `comptime` name from `stdlib/std` (or `Int`
and `UInt`), alone or followed by `.member`, `[`, `$`, or punctuation, and
compares the counts with `conformance/stdlib-names.tsv`. Comments, character
literals, test code (`tests/` directories, `tests.rs`, `*_tests.rs`, and
`#[cfg(test)]` items), `mojito-runtime`, and the lang-item table
(`crates/mojito-ast/src/lang_items.rs`) are not counted. A file whose count
grows fails with the sites `HEAD` lacks; a name the compiler needs belongs in
the lang-item table. A file whose count falls fails too, printing the lowered
row, so the manifest stays tight.

```sh
scripts/check-stdlib-names                 # compare with the manifest
scripts/check-stdlib-names --update        # rewrite it after a drop
scripts/check-stdlib-names --list [FILE]   # every counted site
```

## CLI Usage

Run a compiler stage over a file:

```sh
cargo run -- <command> [FILE]
```

Commands:

| Command | What it does |
| ------- | ------------ |
| `lex` | print the token stream, one token per line |
| `parse` | print the parsed AST |
| `check` | compile as `run` does, through ownership analysis, and report `ok` or the first error |
| `own` | `check`, naming an ownership error's source byte range |
| `run` | compile and execute on the register VM |
| `emit-mir` | compile and print the program's artifact: its dialect module, verified and versioned (`docs/artifact-format.md`) |
| `import-mojo` | check types and print the module the emitter builds, before `lower-semantic-cf` and `check-lifetimes`, after upstream's `kgen-translate -import-mojo`: plain dialect text linking `std`, for `opt`. A program whose ownership `check` refuses prints too. `exec` refuses it, since its drops are not elaborated |
| `emit-dialect` | compile as `emit-mir` does and print the module the elaborator reads, no package linked into it, verified, its given names erased (no LLVM needed) |
| `compile` | native-compile via the supported Pliron backend (requires the `backend-pliron` feature and LLVM 23.1) |
| `exec` | execute an artifact: the dialect module `emit-mir` prints |
| `opt` | run each `--pass NAME` in order, verifying after each, and print the result; no pass runs unasked. The input is dialect text (`emit-dialect`'s or `import-mojo`'s form, `tests/dialect_passes`) or an artifact, the dialect module `emit-mir` prints. An artifact prints as an artifact; `--emit-dialect` prints it as plain dialect text. An artifact whose bodies keep their slots needs `--pass lower-lit` before a later pass. `--pass elaborate-generators` elaborates the module and leaves `kgen.func`s, which a pass of the concrete pipeline reads and is refused without. A module that links `std` resolves through the bundled package, and `--link` declares the package's symbols in the module itself |

`run` and `exec` instantiate every reachable generic body before execution,
as the native backend does: the VM runs the elaborator's `kgen.func` ops,
elaborated from the compiled program for `run` and from the artifact for
`exec`.

`FILE` is optional. Use a path, `-`, or omit it to read from standard input:

```sh
cargo run -- parse conformance/fixtures/integer_arithmetic.mojo
cargo run -- check -
echo 'def main(): print(1)' | cargo run -- lex
cargo run -- run assets/ok/list_and_struct.mojo
cargo run -- emit-mir assets/ok/defines_main.mojo | cargo run -- exec -
cargo run -- emit-dialect assets/ok/defines_main.mojo
```

`-D NAME[=VALUE]` (also `-DNAME=VALUE` and `--define NAME[=VALUE]`;
repeatable) defines a compile-time name for `check`, `own`, `run`,
`emit-mir`, and `compile`, as `mojo -D` does: `-D ASSERT=all` enables
every `assert`, and `get_defined_string["NAME", "default"]()` and its
siblings read the value. `-D NAME` alone defines the empty string.

`compile` selects its output with `--emit plir|ll|bc|obj|exe` (default `ll`;
text kinds print to stdout unless `-o PATH` is given, binary kinds require
`-o PATH`) and rejects any program whose reachable-from-`main` call graph
leaves the scalar subset — including `print`, until the native runtime stage.
`--target TRIPLE` (or the pin's spelling, `--target-triple`) selects the
checked native target (default: the build host;
`x86_64-unknown-linux-gnu` is currently the only supported triple),
`--target-cpu CPU` the target CPU (any of the pin's x86-64 CPU names;
default: the host CPU, as at the pin), `--target-features LIST` edits over that CPU's features
(`+avx2,-fma`; merged as the pin merges them, see `docs/native-abi.md`),
and `--native-opt 0|release` (with `1` as a permanent alias of `release`)
the optimization profile; all of them also apply to
`run --backend pliron`, and the three target flags to `run` on the VM.
`compile` and `run --backend pliron` lower the program to LLVM through the
dialects: the elaborator's `kgen.func` ops, the rest of the concrete
pipeline run over them; a program it cannot lower whole is refused, naming
the first op no pass converts
([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md)).
`run` executes the elaborator's `kgen.func` ops on the VM, once the rest
of the concrete pipeline has run over them, and its compile-time
applications run the elaborator's own instances, loaded by the VM.
`exec` elaborates the artifact's program from its entry roots the same way and
runs the finished `kgen.func` ops. `--timings` works with every command (the
`elaborate` counters appear only for commands that elaborate, `run` and
`compile`): it prints one
`timing\t<phase path>\t<inclusive µs>\t<self µs>\t<count>` record per
pipeline phase (link, each transfer round of the checker,
emission, ownership, drop elaboration, VM) plus `count\t<path>\t<n>`
counters to stderr — the benchmark drivers' channel (`scripts/bench-compile`
times the compiler over `benchmarks/compile/`; `scripts/bench-pliron` runs
the native corpus under `benchmarks/native/`; `scripts/instantiation-report`
records the elaborator's size counters per fixture in
`benchmarks/instantiation.tsv`, and with `--check` compares a fresh run with
it, as the overnight gate does; see
[`docs/performance.md`](performance.md)). Executables link the `mojito-runtime`
static archive, discovered in a fixed order: `--runtime-lib PATH`, then
`MOJITO_RUNTIME_LIB`, then an installation bundle's `lib/`, then the
development target tree (built by `cargo build -p mojito-runtime`) — the
full contract is [`docs/native-abi.md`](native-abi.md):

```sh
export LLVM_SYS_231_PREFIX="$(scripts/llvm-prefix)"   # LLVM 23.1 (see docs/notes/pliron-stage0.md)
cargo build --features backend-pliron
cargo build -p mojito-runtime           # the linked native runtime archive
target/debug/mojito compile pure.mojo --backend pliron --emit exe -o pure
```

`check`, `own`, `run`, `emit-mir`, and `compile` link imports. Add repeatable module roots with
`--module-path PATH` (or `-I PATH`) and explicit standard-library roots with
`--stdlib PATH`; either spelling also accepts `--option=PATH`. Resolution checks
the importing file's directory first, then CLI roots in their command-line order,
then mojito's bundled `stdlib/` fallback. An import of `std.*` resolves at the
bundled library alone, as `mojo` always reads `std` from its own package: no
directory or root can replace it.

```sh
cargo run -- run -I vendor --module-path ../shared --stdlib ~/mojo/stdlib main.mojo
```

Stage errors are written to standard error with a non-zero exit code, so the CLI
is usable in scripts.

## Writing Programs

Like Mojo, Mojito permits declarations, imports, and compile-time constants at
file scope but rejects executable statements there. Put runtime work in a
function; a zero-argument `main()` is called as the program entry point.

Example:

```mojo
@fieldwise_init
struct Counter:
    var n: Int

    def bump(mut self, by: Int):
        self.n += by

def main():
    var c: Counter = Counter(10)
    c.bump(5)
    print(c.n)
```

Run it:

```sh
cargo run -- run path/to/file.mojo
```

## Fixture Workflow

The easiest way to add coverage is to place `.mojo` files under `assets/`.

The test harness walks these folders:

| Folder | Meaning |
| ------ | ------- |
| `assets/ok/` | program should lex, parse, check, pass ownership analysis, and run |
| `assets/parse_error/` | lexer or parser should reject it |
| `assets/type_error/` | parser accepts it, checker rejects it |
| `assets/runtime_error/` | checker accepts it, VM reports a runtime error |
| `assets/ownership_ok/` | ownership analysis should accept it |
| `assets/ownership_error/` | ownership analysis should reject it |

So adding an accepted language example is usually just:

```sh
$EDITOR assets/ok/my_feature.mojo
cargo test
cargo run -- run assets/ok/my_feature.mojo
```

Negative fixtures can pin part of the expected error with a top comment:

```mojo
# expect: use after move
@fieldwise_init
struct Box:
    var n: Int

def main():
    var a: Box = Box(1)
    var b: Box = a^
    print(a.n)
```

See [`assets/README.md`](../assets/README.md) for the fixture rules.

## Differential Conformance

`conformance/parity.tsv` is the authoritative Mojo comparison ledger. It pins the
reference build and records, for every inventoried manual feature family, the
status, scope, relationship to Mojo, each implementation's behavior, and
evidence. Relations distinguish matching semantics, strict-subset rejection,
true divergence, representation differences, explicit exclusions, and stretch
goals. `conformance/manual-sections.tsv` fixes the official manual inventory
boundary.

The current language target is recorded in
[`docs/mojo-nightly.md`](mojo-nightly.md). Mojito presently tracks
**Mojo 1.3.0.dev2026120405 (2026-12-04)**, whose window since the last audit
(`1.3.0.dev2026110105`) was audited on 2026-12-06; the audit records nightly language
drift separately from claims of implemented parity.

Shared cases in `conformance/cases.tsv` run under both implementations. They can
assert matching output, matching rejection, a documented strict-subset gap, or a
documented acceptance or output divergence. `scripts/check-parity-manifest`
validates the schema, IDs, classifications, evidence links, fixtures, manual
coverage, the rule that every divergence has an executable differential case,
and the rule that every implemented first-pass match cites differential evidence.

Point the runner at a Pixi project containing the pinned Mojo compiler:

```sh
scripts/conformance --mojo-pixi-manifest /path/to/pixi.toml
```

The same path can be supplied through `MOJO_PIXI_MANIFEST`. The ordinary
`scripts/check` gate does not require Mojo or network access; differential
conformance is an explicit additional gate.

`scripts/sweep-assets-mojo` takes the same option and runs the pinned Mojo over
whole fixture folders instead of a case list — `assets/ok`,
`assets/ownership_ok`, and `assets/origin_ok` by default, which every fixture
must compile with (`AGENTS.md` invariant 1). It compares what it finds against
`conformance/assets-mojo-rejects.tsv` and fails on any difference, so that file
is the burn-down list of fixtures still to respell. `--compare` also runs
Mojito and diffs stdout, `--only PATH...` narrows it to a few fixtures for an
in-session check, and `--extensions` inverts the expectation over
`assets/extensions/`, where the pinned Mojo must reject every fixture.
`--benchmarks` sweeps `benchmarks/compile` with `--compare` and no burn-down
list: every benchmark must run under both compilers with equal stdout, as the
overnight gate's `benchmarks-mojo-sweep` step checks.

`--errors` sweeps the five error folders instead, where an exit code proves
nothing because both compilers reject the program. It classifies each fixture by
what the pin's own driver line says — `compile-reject`, `trap` (it compiled and
failed at run time), `runs`, or `timeout` — and gates that verdict, plus the
pin's first complaint, against `conformance/assets-mojo-errors.tsv`. Verdict
drift and text drift are reported separately: the first is the pin changing its
answer, the second is it changing its words or complaining about something
earlier and masking the defect the fixture pins. Mojito's own message never
enters the comparison; `tests/corpus_test.rs` owns that through each fixture's
`# expect:` directive. `--errors` composes with `--only`, which then checks each
named fixture against its own ledger row rather than skipping the comparison as
it does for the `_ok` folders; it does not compose with `--compare` or
`--extensions`. Each run also writes a paste-ready `ledger.tsv` under
`target/assets-mojo-sweep/<timestamp>/`, carrying families forward for every row
whose fixture and normalized text are unchanged, so a re-pin refresh is a copy
plus a review of the rows left marked `?`.

## Library API

The frontend stages are also available as library functions:

```rust
let tokens = mojito::lex(source)?;
let ast = mojito::parse(source)?;
mojito::check(&ast)?;
mojito::check_ownership(&ast)?;
```

For whole-program execution and artifact emission, use the compiler driver:

```rust
use mojito::Compiler;

let compiler = Compiler::default();
let program = compiler.compile_unlinked(source)?;
let artifact = program.emit_mir()?;
let execution = compiler.execute(&program)?;
println!("{}", execution.output);
```

## Warnings

A check may record nonfatal diagnostics — today, `match` coverage: a
non-exhaustive `Bool` match, an unreachable case. The program still
compiles and runs. Every command that compiles the input prints each one
to stderr as `warning: FILE:LINE: message` (`warning: MODULE: message`
for a linked module) after a successful compile, in source order; library
users read the same list from `CompiledProgram::warnings()` with no
stderr effect.
