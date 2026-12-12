# Pliron dialects shaped like upstream's (step 2)

Step 2 of [`docs/pliron-future.md`](../pliron-future.md) builds Pliron
dialects shaped like upstream Mojo's `hlcf`, `kgen`, `lit`, and `pop` from
MIR's region ops and the uniqued parameter-expression attribute, as a shadow
beside MIR checked by round trip. This note holds the decisions, the exit
criteria, and the slices. The `dialect` track of
[`docs/roadmap.md`](../roadmap.md) schedules the slices; the census tables
R3045 produces go here too.

Code anchor: `crates/mojito-dialect` (`register`, `DIALECTS`), reached from
the root only through the `pliron-dialect` feature and re-exported as
`mojito::dialect`.

## Why now

Step 1 passes. A1's focused lane, rerun with one `operation_hash` per compile
in place of the print-and-parse round trip, comes in under budget on every
input: Gate ×64 1.09 and `stdlib_heavy` 1.02, against a 1.20 limit
([`pliron-a1.md`](pliron-a1.md), "Focused lane rerun"). The `pmir` track has
already given MIR `hlcf`'s shape: one block per region, no CFG terminators,
region arguments and results, and a VM that runs regions directly.
`ParamExpr` is already a uniqued canonical node, and
[`param-expr-attributes.md`](param-expr-attributes.md) §Re-homing into a
parametric dialect designs its move into a Pliron attribute.

## Where this stands against the architecture

`docs/architecture.md` forbids reproducing the MIR schema as a second
operation set except as a migration bridge. These dialects are that bridge.
No phase consumes them, nothing is replaced, and the MIR waist, the
`CheckedProgram` handoff, and the VM's authority are unchanged until a
migration stage lands (step 5 of `docs/pliron-future.md`).

## Decisions

1. **An LLVM-free crate, `crates/mojito-dialect`.**
   - Depends on `pliron = "0.20.0"`, `mojito-types`, `mojito-checked`, and
     `mojito-mir`, and on nothing that needs LLVM. Each Mojito edge is
     declared by the slice that first uses it, since Cargo warns about an
     unused dependency: `mojito-types` with R3046, `mojito-mir` and
     `mojito-checked` with R3048. The scaffold declares `pliron` alone.
   - Optional: the root reaches it only through the `pliron-dialect`
     feature, so `tests/backend_isolation_test.rs` keeps `pliron` out of the
     default graph.
   - `mojito-pliron` may depend on it later; nothing here plans that.
2. **The shadow point is `CompiledProgram::elaborated_mir()`.**
   - That is generic, structured, drop-elaborated MIR after `lower-lit` and
     the pre-elaboration pipeline: where upstream holds `hlcf`/`kgen`/`lit`/
     `pop` IR before elaboration. A1 shadowed concrete MIR after `mono`.
   - Package bodies are out of scope; they belong to step 4 (bytecode).
3. **Dialect and op names follow upstream.**
   - Dialects: `hlcf`, `kgen`, `lit`, and `pop`.
   - An op is named after the upstream op its `MirInstr` or `MirTerm` doc
     comment names: `hlcf.if`, `lit.try`, `kgen.param.assert`, `pop.select`.
   - A MIR form with no upstream counterpart goes in a fifth dialect,
     `mojito`, and the census lists each one as a gap to close. It is not the
     narrow backend `mojito` dialect `docs/architecture.md` allows below the
     waist; the two never share a context today, and if they come to, the
     backend's takes another name.
4. **No effect tokens.** A1 threaded one token through every effectful op.
   Here, as in MLIR, op order is effect order, and each op declares
   `pliron::opts::dce::SideEffects`.
5. **Registers are SSA values.**
   - Regions are not isolated from above, so a nested region reads values
     defined outside it, as an `hlcf` region does.
   - The census (R3045) checks the precondition: one definition per
     register, every use dominated by its definition across regions. A
     violation is fixed in MIR, or filed, before the module round trip
     (R3048) starts.
6. **Round trip**, per program:
   1. import into a fresh context;
   2. run Pliron's verifiers and the dialects' own;
   3. export to MIR;
   4. require `mojito_mir::mir::text::disassemble` byte-equal to the
      input's;
   5. require `operation_hash` (`IGNORE_LOC_NAMES`) equal before and after
      `clone_operation_into_context` (Pliron #309).
   Canonical text is printed only on request, as `NativeModule::plir_text`
   does; no per-compile print.
7. **A1's patterns are reused from git**
   (`git show 86a25b67a^:crates/mojito-pliron/src/a1/<file>`): `params.rs`
   (the uniqued `ParamExprAttr`), the `core_op` registry macro with its
   closed op inventory and named refusals (`ops.rs`, `inventory.rs`),
   `provenance.rs` (identity carried in locations), and `measure.rs` with
   `scripts/bench-pliron-a1` (the measurement harness). A1's import, export,
   outcome, and lifecycle code is not reused: it worked on a concrete CFG.

## Exit criteria

Step 2 is done, and step 3 may start, when:

1. every `assets/ok` fixture's `elaborated_mir` round-trips, with zero named
   refusals;
2. every op has a malformed-op diagnostic test;
3. a per-compile shadow stays below 1.20 time and 1.30 peak memory on the
   focused lane and on the corpus aggregate;
4. the default build is unchanged.

## Slices

Each slice is one roadmap entry in the `dialect` track, chained by Depends.

| Slice | Entry | Content |
|---|---|---|
| Scaffold | R3044 (landed 2026-12-11) | The crate, the `pliron-dialect` feature, `register` for the five empty dialects, and this note. |
| Census | R3045 | `examples/dialect_census.rs` over `elaborated_mir`: `MirInstr`/`MirTerm`, `TyKind`, `ParamKind`/`ParamOp`, `Const`, `Proj`, and declaration kinds per fixture; the SSA precondition; a greedy op-family order; the op-family entries filed from it. |
| `kgen` parameter attribute | R3046 | A1's `params.rs` ported to today's `ParamKind`/`ParamOp`. |
| Types | R3047 | A Pliron type per `TyKind`, named after upstream's (`!kgen.param`, `!pop.scalar`, `!lit.ref`). |
| Module, functions, declarations | R3048 | Ops, locations from MIR spans, the closed-registry importer and exporter, and the round-trip driver, green on `benchmarks/compile/empty.mojo`. |
| Region ops | R3049 | `hlcf.if`, `hlcf.loop`, `hlcf.match`, `hlcf.comptime.if`, `hlcf.comptime.for`, `lit.try`, and their terminators. |
| Plain op families | filed by R3045 | In census order. |
| Corpus sweep | R3050 | A round-trip sweep over `assets/ok` in `tests/heavy/`. |
| Measurement | R3051 | A1's harness ported; the step 2 decision recorded here and in `docs/pliron-future.md`. |

## Verification per slice

- `cargo build`, and `cargo build --features pliron-dialect`.
- The AGENTS.md Clippy command, which lints `mojito-dialect` with the rest
  of the workspace.
- The slice's named tests (`cargo nextest run -p mojito-dialect`) and the
  isolation test (`cargo nextest run --test backend_isolation_test`).
- The heavy sweep and the full suites are the nightly gate's.
