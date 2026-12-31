# Pliron dialects shaped like upstream's (step 2)

Step 2 of [`docs/pliron-future.md`](../pliron-future.md) builds Pliron
dialects shaped like upstream Mojo's `hlcf`, `kgen`, `lit`, and `pop` from
MIR's region ops and the uniqued parameter-expression attribute, as a shadow
beside MIR checked by round trip. This note holds the decisions, the exit
criteria, and the slices. The `dialect` track of
[`docs/roadmap.md`](../roadmap.md) schedules the slices; the census tables
R3045 produced are in §Census.

The shadow has ended. The emitter builds a program's ops (R3286), and R3508
(2026-12-24) deleted what checked them against MIR: `round_trip`, `measure`,
`examples/{dialect_census,pliron_dialect}.rs`,
`scripts/bench-pliron-dialect`, the heavy sweeps, and
`CompiledProgram::{lit_lowered_mir, elaborated_mir, concrete_mir}`. What
follows names them as they were, and a commit before R3508 holds them
(`git show caec47ddb:<path>`). An op's rules are tested by its cases under
`tests/dialect_verifier/`.

Code anchor: `crates/mojito-dialect` (`register`, `DIALECTS`), a required,
LLVM-free dependency of the root since R3256 (2026-12-19), re-exported as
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
migration stage lands (step 5 of `docs/pliron-future.md`, the roadmap's
`waist` track).

## Decisions

1. **An LLVM-free crate, `crates/mojito-dialect`.**
   - Depends on `pliron = "0.20.0"`, `mojito-common`, `mojito-ast`,
     `mojito-types`, `mojito-checked`, and `mojito-mir`, and on nothing
     that needs LLVM. Each Mojito edge is declared by the slice that first
     uses it, since Cargo warns about an unused dependency. R3046 added
     `mojito-types`, `mojito-ast` (`Dtype`), and `mojito-common` (the
     literals); R3048 added `mojito-mir` and `mojito-checked`. Neither is a
     dependency now: `mojito-mir` is gone (R3510), and `mojito-checked` sits
     above the dialects (R3567). `mojito-types` is gone too (R3586).
     `postcard` was a test-only dependency, for the encoding comparison, until
     R3567 brought a package's declaration records here.
   - Re-exports `pliron` (`mojito::dialect::pliron`), since its functions
     take a Pliron `Context` and the root's own `pliron` dependency is
     optional, behind `backend-pliron`.
   - Optional at first: the root reached it only through the
     `pliron-dialect` feature, which kept `pliron` out of the default graph.
     R3256 (2026-12-19) made it required and removed the feature;
     `tests/backend_isolation_test.rs` now keeps LLVM alone out.
   - `mojito-pliron` comes to depend on it in step 3
     ([`dialect-lowering.md`](dialect-lowering.md), decision 1).
2. **The shadow point is `CompiledProgram::lit_lowered_mir()`.**
   - That is generic, structured, drop-elaborated MIR after `lower-lit`:
     where upstream builds its pre-elaboration pipeline on `hlcf`/`kgen`/
     `lit`/`pop` IR. A1 shadowed concrete MIR after `mono`.
   - The pre-elaboration pipeline imports it there as `kgen.generator`
     ops and runs on them (R3262, W2.5 of
     [`docs/pliron-backend-pivot-plan.md`](../pliron-backend-pivot-plan.md)).
     Since R3499 it runs on the module the emitter built, which the
     elaborator then reads, and `elaborated_mir()` is an export for
     inspection.
   - Package bodies join the elaborator's module on demand
     (`import::GeneratorModule::materialize`, W1.16), finished by MIR's
     copy of the pipeline until W2.5b.
3. **Dialect and op names follow upstream.**
   - Dialects: `hlcf`, `kgen`, `lit`, and `pop`, and `interp` for the
     interpreter attribute a constant can be (`#interp.uninitmem`, R3053).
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
      `clone_operation_into_context` (pliron#309).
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
| Census | R3045 (landed 2026-12-11) | `examples/dialect_census.rs` over `elaborated_mir`: `MirInstr`/`MirTerm`, `TyKind`, `ParamKind`/`ParamOp`, `Const`, `Proj`, and declaration kinds per fixture; the SSA precondition; a greedy op-family order; the op-family entries filed from it. |
| `kgen` parameter attribute | R3046 (landed 2026-12-11) | A1's `params.rs` ported to today's `ParamKind`/`ParamOp` as `kgen.param_expr` (§Parameter attribute). |
| Types | R3047 (landed 2026-12-11) | A Pliron type per `TyKind`, named after upstream's (§Types mapping); the callable kinds stayed on an interim carrier. |
| Callable types | R3065 (landed 2026-12-11) | `kgen.func` and `kgen.generator` with upstream's argument and parameter lists and function metadata (§Callable types); deleted the carrier. |
| Builtin `index` | R3066 (landed 2026-12-11) | Pliron's `builtin.index` on the owner's branch `builtin-index-type`, and `TyKind::Index` on it. On 2026-12-12 `TyKind::Index` moved to `mojito.index`, so Mojito builds against Pliron 0.20.0 (R3109). |
| Typed parameter attribute | R3067 (landed 2026-12-11) | A canonical `MetaTy`, `mojito` gap types for its aggregates, and `ParamAttr` as a `TypedAttrInterface`; the untyped constants and the aggregates' upstream structs are filed as R3073 and R3074. |
| Module, functions, declarations | R3048 (landed 2026-12-11) | `kgen.generator`, `kgen.extern_generator`, and `hlcf.return`; function declarations as generator signatures; locations from MIR spans; the closed registry; the importer, exporter, and round-trip driver, green on `benchmarks/compile/empty.mojo` (§Module and functions). |
| Struct declarations | R3077 (landed 2026-12-11) | `lit.struct_decl`, its `lit.struct_field`s and `lit.alias_decl`s, and its `kgen.conformance` tables of `kgen.witness` entries (§Struct declarations). |
| Trait declarations | R3078 (landed 2026-12-11) | `lit.trait_decl` and its bodiless `lit.fn` requirements (§Trait declarations). |
| Region ops | R3049 (landed 2026-12-11) | `hlcf.if`, `hlcf.loop`, `hlcf.match`, `hlcf.comptime_if`, `hlcf.comptime_for`, `lit.try`, and their terminators, with upstream's control-flow interfaces and verifier (§Region ops). |
| Edge types | R3082 (landed 2026-12-11) | The one `if` whose result type its arms did not yield (`sliced`): the checker now types a compile-time position's borrow of a compile-time binding as compile-time memory, the origin its application carries, so every region edge meets the identity check. |
| Calls | R3052 (landed 2026-12-11), R3087 (landed 2026-12-14), R3117 (landed 2026-12-14), R3366 (landed 2026-12-20) | `kgen.call`, `kgen.call_indirect`, `kgen.call_param` over a `#kgen.get_witness` (an initializer's with no receiver), and the `mojito.call_method` gap, before `lower-memory` with the `mojito_captures` gap of a call's captured-owner accesses, with the raise edge upstream's call emission builds and a module-level callee check (§Calls). |
| Constants | R3053 (landed 2026-12-11) | `kgen.param_constant`, `kgen.is_run_in_comptime_interpreter`, `kgen.source_loc`, and the `mojito.store_to_mem` and `mojito.literal_materialize` gaps, with `#interp.uninitmem` and the constant-form gap (§Constants). |
| Memory | R3054 (landed 2026-12-11), R3119 (landed 2026-12-14), R3200 (landed 2026-12-16), R3201 (landed 2026-12-16) | `pop.stack_allocation`, its `pop.stack_alloc.lifetime.start` and `.end` markers, `pop.load`, `pop.store`, `kgen.struct.gep`, `pop.array.gep`, `pop.pointer.bitcast`, `pop.global_constant`, `pop.variant.bitcast`, `pop.variant.discr_gep`, `lit.ref.to_pointer`, and the `mojito.pointer_convert` and `mojito.variant_tag` gaps, each declaring its core row's effects (§Memory). |
| Variant values | R3202 (landed 2026-12-16) | `kgen.variant.create`, `kgen.variant.is`, and `kgen.variant.get`, and the `mojito.variant_take` and `mojito.variant_copy` gaps and the `mojito_constructor` key, so a concrete body's tagged-union values cross (§Variant values). |
| Aggregates | R3055 (landed 2026-12-11) | `kgen.struct.create`, `kgen.struct.extract`, `kgen.struct.concat`, `kgen.struct.load_indirect`, and the `mojito.field_get` and `mojito.closure_make` gaps (§Aggregates). |
| Scalars | R3056 (landed 2026-12-12), R3365 (landed 2026-12-20) | The `pop` lane, compare, select, cast, string, dtype, and pointer ops, MLIR's `index` ops over `index`, and the `mojito.not`, `mojito.operator_call`, and `mojito.scalar_truth` gaps (§Scalars). |
| Lifecycle | R3057 (landed 2026-12-12), R3115 (landed 2026-12-13), R3266 (landed 2026-12-20) | The `mojito.value_copy`, `mojito.value_move`, and `mojito.drop_reg` gaps, each a site whose member only an instance decides, naming none once `lower-lit` has run (§Lifecycle). |
| Slots and places | R3264 (landed 2026-12-20) | A body keeping its variable slots, before `lower-memory`: each parameter slot an entry argument (`mojito.slots`), each other slot a `lit.var.decl` at the head of the entry block, `lit.ref.load`, `lit.load.consume`, and `lit.ref.store` for the slot and place accesses, `lit.ref.struct.ger` and the `mojito.ref_project` gap for a place's steps, the `mojito.var_declare` and `mojito.storage_get` gaps, and `tuple.make` as a `kgen.struct.create` (`crates/mojito-dialect/src/lit/var.rs`, `mojito/slot.rs`). |
| Destruction and ownership markers | R3266 (landed 2026-12-20) | Before and after drop elaboration: `lit.ownership.mark_initialized` and `lit.ownership.mark_destroyed` of a place, the latter of a slot for `consume.var`, the `mojito.destroy`, `mojito.pointer_take`, and `mojito.pointer_destroy` gaps, and the lifecycle gaps naming their members before `lower-lit` (`crates/mojito-dialect/src/lit/ownership.rs`, `mojito/lifecycle.rs`; §Lifecycle). |
| References and loans | R3265 (landed 2026-12-20) | Before `lower-memory`: `lit.ref.load` and `lit.ref.store` carrying no access for `ref.read` and `ref.write`, `lit.ownership.use` for `lifetime.keep_alive`, `lit.ref.pack.create` and `lit.ref.pack.concat`, and the `mojito.ref_make`, `mojito.loans_establish`, and `mojito.interiors_invalidate` gaps (`crates/mojito-dialect/src/lit/pack.rs`, `lit/ownership.rs`, `mojito/slot.rs`, `mojito/loan.rs`). |
| Subscripts | R3058 (landed 2026-12-12), R3116 (landed 2026-12-13), R3118 (landed 2026-12-14) | No op: a subscript is its accessor's `kgen.call`, since MIR lowering names it so, and an element's death its destructor's call or the `Deinitable` witness's `kgen.call_param` (§Subscripts). |
| Arrays | R3059 (landed 2026-12-12) | `pop.array.create`, `pop.array.repeat`, `pop.array.get`, and `pop.array.replace`, each declaring its core row's effects (§Arrays). |
| Compile-time ops | R3060 (landed 2026-12-12), R3117 (landed 2026-12-14) | `kgen.rebind` and `kgen.param.assert`; a construction of a type parameter or type expression is the receiverless `kgen.call_param` of its initializer's witness since R3117 (§Compile-time ops). |
| SIMD | R3061 (landed 2026-12-12) | `pop.simd.splat`, `pop.cast`, `pop.bitcast`, `pop.simd.shuffle`, `pop.simd.select`, `pop.simd.extractelement`, `pop.simd.insertelement`, `pop.simd.reduce_and`, and `pop.simd.reduce_or`, each declaring its core row's effects (§SIMD). |
| Foreign ops | R3062 (landed 2026-12-12), R3120 (landed 2026-12-14) | `pop.atomic.rmw`, `pop.atomic.cmpxchg`, `pop.fence`, an atomic `pop.load` or `pop.store`, `pop.external_call`, and `pop.call_llvm_intrinsic`, each declaring its core row's effects; one that yields nothing has no result, as MIR's instruction has no destination since R3120 (§Foreign). |
| Corpus sweep | R3050 (landed 2026-12-12) | `the_corpus_round_trips_through_the_dialects` in `tests/heavy/round_trip.rs`: every `assets/ok` fixture round-trips but the ones `NOT_ROUND_TRIPPED` names with their owning entries, under the ratchet `ROUND_TRIPS`; `scripts/check-parity-manifest` checks the ratchet and the list sum to the folder. The list is empty since R3111, so exit criterion 1 is met. The same sweep round-trips each fixture's lowered concrete program under `CONCRETE_ROUND_TRIPS` and `NOT_CONCRETE_ROUND_TRIPPED` (R3185, `docs/notes/dialect-lowering.md`). |
| Malformed-op tests | R3183 (landed 2026-12-15) | Each `DIALECT_OPS` entry names, by path from the crate root, the tests that refuse its op's malformed shapes; `every_op_names_its_malformed_op_tests` (`inventory.rs`) holds every op of a Mojito dialect to at least one and every named test to a `#[test] fn` of its module. The lane-op and `index`-op refusals now loop over every op of their macro, and `hlcf.comptime_for_continue` and `hlcf.unreachable` gained tests, so exit criterion 2 is met. Pliron's `builtin.module` carries no Mojito rule and names none. |
| Measurement | R3051 (landed 2026-12-12) | A1's harness ported as `mojito_dialect::measure`, `examples/pliron_dialect.rs`, and `scripts/bench-pliron-dialect`; time and memory pass on both lanes since R3107 retired the spans of erased registers (§Measurement). Pliron's in-block ordering is fixed on master by `OpOrderAnalysis` (pliron#333), not yet released. |

## Measurement

R3051 measured exit criterion 3 on 2026-12-12 with A1's harness, ported:
`mojito_dialect::measure` (the shadow and the budget summary),
`examples/pliron_dialect.rs` (one input, one mode per process), and
`scripts/bench-pliron-dialect` (freezing inputs, paired samples through
`wait4`).
Both lanes were rerun the same day once a span stopped outliving its
register's definition (R3107, §Where the memory goes); the tables below
are that rerun.

### What a compile and its shadow are

- **Baseline:** `Compiler::default().compile_path` and
  `CompiledProgram::lit_lowered_mir`, the shadow point (decision 2).
- **Shadow:** the same compile, then `measure::shadow` over
  `lit_lowered_mir`: import into a fresh context, Pliron's and the
  dialects' verifiers with the symbol-use check, one `operation_hash`
  (`IGNORE_LOC_NAMES`), and export. No text is made.
- The export hands back one module item at a time
  (`export::export_items`) and holds none, so the shadow keeps the module
  beside MIR and never a second program. `export_program` collects the
  same items for the round trip. Held whole, the export was most of the
  memory: 1.54 and 1.72 on the two stress rows.
- Each phase is timed exclusively and written to the run's metrics row.

### Inputs

- `scripts/bench-pliron-dialect inputs` freezes both lists under
  `target/pliron-dialect/`.
- **Focused lane:** the eleven `benchmarks/compile` inputs and
  `trait_defaults` repeated 16 and 64 times under distinct names, each
  copy's `main` its own `run<N>` (1,170 and 4,674 bodies). A1's gate
  fixture used direct `ref` fields, since withdrawn, so `trait_defaults`
  replaces it.
- **Corpus lane:** every `assets/ok` fixture the heavy round trip sweeps,
  less the two fixtures `NOT_ROUND_TRIPPED` then named (since fixed by
  R3063 and R3111), and the focused set: 2,086 inputs.

### Focused lane

Release build, ten alternating pairs after one warmup, one input at a
time. The ratio is the median of the paired shadow-to-baseline ratios,
bounded by three median absolute deviations. Limits: time strictly below
1.20, memory strictly below 1.30.

| Input | Baseline ms | Shadow ms | Time ratio (lower to upper) | Peak KiB, baseline / shadow | Memory ratio upper | Verdict |
|---|---|---|---|---|---|---|
| `add` | 58.2 | 59.4 | 1.019 (0.975 to 1.063) | 37,680 / 41,808 | 1.118 | pass |
| `collections_many` | 443.8 | 457.5 | 1.026 (1.011 to 1.041) | 61,900 / 65,720 | 1.073 | pass |
| `empty` | 2.0 | 2.3 | 1.117 (0.833 to 1.400) | 31,376 / 34,832 | 1.137 | time inconclusive |
| `generic` | 108.8 | 111.2 | 1.018 (0.995 to 1.041) | 40,812 / 44,920 | 1.111 | pass |
| `hello` | 89.4 | 91.4 | 1.020 (0.995 to 1.044) | 40,296 / 44,088 | 1.104 | pass |
| `keyed` | 295.4 | 306.2 | 1.037 (1.026 to 1.047) | 57,424 / 61,112 | 1.073 | pass |
| `nested_generics` | 241.5 | 248.8 | 1.026 (1.014 to 1.038) | 51,204 / 55,456 | 1.090 | pass |
| `stdlib_heavy` | 196.2 | 201.0 | 1.024 (0.997 to 1.050) | 48,132 / 51,796 | 1.092 | pass |
| `trait_defaults` | 330.3 | 342.8 | 1.039 (1.016 to 1.062) | 59,340 / 63,732 | 1.088 | pass |
| `tstring` | 78.0 | 79.3 | 1.020 (0.986 to 1.054) | 39,472 / 43,204 | 1.112 | pass |
| `tuple` | 117.6 | 120.9 | 1.020 (0.993 to 1.046) | 43,904 / 47,536 | 1.097 | pass |
| `trait_defaults` ×16 | 2,500.4 | 2,722.5 | 1.091 (1.077 to 1.105) | 154,124 / 178,700 | 1.184 | pass |
| `trait_defaults` ×64 | 15,180.1 | 16,282.4 | 1.073 (1.058 to 1.087) | 451,900 / 550,832 | 1.224 | pass |
| All thirteen, summed per run | 19,651.1 | 21,026.8 | 1.070 (1.059 to 1.081) | 451,900 / 550,832 | 1.224 | pass |

`empty` compiles in about 2 ms, so its bounds are wide. Under A1's rule
it was repeated alone; it stays inconclusive (§Corpus lane).

Median exclusive phase times of the shadow on the stress rows, in
milliseconds:

| Input | Front end | Import | Verify | Hash | Export |
|---|---|---|---|---|---|
| ×16 | 2,493 | 81 | 30 | 21 | 71 |
| ×64 | 15,122 | 379 | 161 | 119 | 324 |

### Corpus lane

Three alternating pairs after one warmup, four inputs at a time, each
input's pairs serial. Every sample of the 2,086 inputs succeeded.

| Aggregate | Baseline s | Shadow s | Time ratio | Peak KiB, baseline / shadow | Memory ratio | Verdict |
|---|---|---|---|---|---|---|
| All 2,086 inputs | 343.8 | 352.9 | 1.027 (1.025 to 1.028) | 451,968 / 550,412 | 1.220 | pass |
| Without the two stress inputs | 326.1 | 333.9 | 1.024 (1.024 to 1.024) | 176,884 / 178,960 | 1.011 | pass |

- The aggregate's peak is its largest input's, so the ×64 stress row
  decides the corpus memory verdict, as it does the focused one.
- Per input, time: median 1.021, p90 1.040, largest 1.093 (×16) after
  `empty`'s inconclusive 1.133. No input's lower bound reaches 1.20.
  `empty`, `application_value_pack`, and `lambda_generic_comptime` are
  inconclusive, each with a lower bound below 1.0.
- Per input, memory: median 1.095, p90 1.105, largest 1.220 (×64) and
  1.175 (×16). Every input passes. `hashlib_values`, inconclusive at
  1.286 before R3107, is 1.055.

`empty` stays inconclusive repeated alone: 1.111 (0.994 to 1.228) over
ten pairs and 1.098 (0.959 to 1.237) over thirty. Its shadow adds about
0.25 ms to a 2.7 ms compile, within the run-to-run noise.

### What the measurement fixed

- `SourceTexts::locate` (`src/locations.rs`), which places every span the
  import locates, counted lines from the start of the text on every call.
  The import was quadratic in a file's length: 1.46 s of ×16's 1.58 s
  import, 21 s for ×64. Each text now keeps its line starts, and a site
  costs a binary search. Every `kgen.source_loc` resolution gets the same
  speedup; locations are unchanged.
- Export interns its types and expressions (`ParamContext::new`), and the
  shadow exports one item at a time.

### Where the memory goes

- The module, not the export: verify, hash, and the streamed export add
  about 8 MB at their peaks on ×16. A counting allocator over
  `import_program` measured the parts on ×16 (1,170 bodies, 56,997 ops).
- **Orphan spans, before R3107.** The pre-elaboration pipeline erased
  definitions and `retire_unnamed_storage` retired their registers'
  types but kept their spans: 84% of `elaborated_mir`'s span entries
  over the corpus named a register no instruction defined. The import
  carried each as an orphan in its generator's `mojito.body`: 198,096 of
  them, 26.3 MB of the module's 70.4 MB (461 of 1,236 bytes per op). An
  erasure now retires a register's span with its definition, as MLIR
  erases an op's location with the op, and the module is 44.1 MB, 774
  bytes per op. The 288 orphans left on ×16 then were `pop.fence`'s
  `NoneType` registers, which MIR no longer defines since R3120; the
  compile's own live heap falls by 13 MB, the span entries MIR no
  longer keeps. Inputs holding struct copies kept more: `lower-lit`'s
  erased `MakeRef`s and forwarded copies, about 4% of the corpus's
  bodies. Since R3121 every pipeline seam retires a register's type and
  span with its definition, the verifier refuses one that outlives it,
  and `mojito.body` carries no orphans.
- **What the 774 bytes are.** Op structure (Pliron's arena
  `Operation`, its operand, result, and region vectors, blocks, and
  regions) about 496 per op; attribute maps that spill to a boxed map
  about 100, 13,888 of the 21,923 only because a given name is a second
  key beside a one-entry `SmallMap`; result given names about 86; op
  locations, a fused location with a boxed `#mojito.span`, about 67; all
  other attribute values about 37.
- Uniquing locations in the context, as MLIR does, would save at most
  about 60 bytes per op: 1,490 distinct locations among ×16's 39,056
  located ops. Not needed for step 2's budget
  ([`docs/pliron-future.md`](../pliron-future.md), "Pliron-side work"
  item 8).
- One long block verified quadratically. Pliron ordered two ops in a
  block by walking it (`strictly_precedes_in_block`), where MLIR caches op
  order. The stress inputs spread their calls over functions. A single
  36,000-op `main` verified in 1.06 s, against 0.16 s spread out. With
  the owner's branch, which cached the order in each op as MLIR does, the
  single `main` verified in 0.155 s. Pliron master instead caches it in
  `OpOrderAnalysis` (pliron#333, 2026-12-13), not yet measured on that
  `main`; the build has it once a Pliron release does
  ([`docs/pliron-future.md`](../pliron-future.md), "Pliron-side work"
  item 7).

### The step 2 decision

Exit criterion 3 is **met**.
- **Time passes.** Every focused row and both aggregates are below 1.20:
  1.070 on the focused lane and 1.027 on the corpus. Step 1's hash in
  place of text holds for the dialect shadow: on ×64 the hash is about a
  tenth of the time the shadow adds. `empty` is inconclusive, never
  failing.
- **Memory passes.** Every focused row, every corpus input, and both
  aggregates are below 1.30. The stress rows, which failed at 1.35 and
  1.45 before R3107, pass at 1.18 and 1.22.
- Exit criterion 1 is met since R3111, so step 3 may start.

### Reproducing

```sh
scripts/bench-pliron-dialect inputs
cargo build --release --example pliron_dialect
scripts/bench-pliron-dialect run --bin target/release/examples/pliron_dialect --inputs target/pliron-dialect/focused-inputs.tsv --out target/pliron-dialect/focused --warmup 1 --runs 10
scripts/bench-pliron-dialect run --bin target/release/examples/pliron_dialect --inputs target/pliron-dialect/corpus-inputs.tsv --out target/pliron-dialect/corpus --warmup 1 --runs 3 --jobs 4
```

Run the first `run` alone on a quiet machine. Both exit nonzero while any
input fails a sample, after writing every raw sample. The machine for the
numbers above: AMD Ryzen 7 9800X3D, Linux 7.2.15, governor `powersave`,
Rust 1.100.1, load average about 2, 11 GB of 31 GB available.

## Census

R3045 counted what `elaborated_mir` holds, with `examples/dialect_census.rs`:

```text
cargo run --release --example dialect_census -- [--jobs N] [--tsv PATH] [PATH...]
cargo run --release --example dialect_census -- --params --types [...]
cargo run --release --example dialect_census -- --regions [...]
cargo run --release --example dialect_census -- --calls [...]
```

It compiles every `.mojo` file under the paths (by default `assets/ok` and
`benchmarks/compile`) with `Compiler::default()`, counts each program's
`elaborated_mir`, and prints the tables below. `--tsv` writes the counts per
fixture. The run took 12 seconds on 10 threads. The numbers are from
2026-12-11.

### What it covers

- 2086 inputs: the 2075 `assets/ok` fixtures and the 11 compile
  benchmarks.
- 2085 were counted, holding 18186 bodies and 1,497,525 instructions, with
  no verifier finding.
- `assets/ok/collection_fill_with_raising.mojo` did not compile, a
  checker regression filed as R3063 and since fixed. The census also found
  `generator_runtime_value.mojo` failing, which R3045 fixed.
- Only a program's own bodies are counted. A std package body joins the
  module on demand (decision 2). So no `variant.*` op appears, though 14 fixtures hold a
  `Variant`: the ops that build and read one are in package bodies.
- `lower-memory` has run on every body. No slot op (`var.*`, `place.*`),
  reference op (`ref.*`), ownership marker, or `lit.ref.pack.*` op is left,
  and no `MirPlace` carries a projection, so `Proj` needs no attribute.
- Absent mnemonics need no op for the round trip, only a named refusal:
  `consume.var`, `drop.place`, `drop.var`, `interiors.invalidate`,
  `lifetime.keep_alive`, `lit.ref.pack.concat`, `lit.ref.pack.create`,
  `loans.establish`, `ownership.mark_destroyed`,
  `ownership.mark_initialized`, `place.load`,
  `place.move`, `place.store`, `place.store_ref`, `pointer.take`,
  `ref.make`, `ref.read`, `ref.write`, `scalar.cast`, `tuple.make`,
  `unsupported`, `var.declare`, `var.store`, and `var.use`. The five
  `variant.*` value ops were absent too, and have ops since R3202 for the
  concrete bodies that hold them (§Variant values).

### SSA precondition

- No register is defined twice, and no use sits outside the scope of its
  definition.
- No use names a register no instruction defines. A direct call of a
  program function names the function's clone (R1263), and a call of a
  package generator, from the program or another package body, names the
  package's clone (R3101), so neither passes an operand for a removed
  argument. Over ops, Pliron's `verify_operation` checks it.
- The round trip cannot import such a register as a Pliron value. On
  2026-12-12, after R3101, the whole-program round trip passes on 2,084
  of the 2,085 counted fixtures. The one refusal,
  `assets/ok/atomic_scalar_ops.mojo`, was a `pop.bitcast` of `Scalar[int]`
  in `Atomic.compare_exchange`'s dead float path. Since R2008 the guard
  folds and the canonicalizer drops the path, and since R3111 an atomic
  store of the `Scalar`'s storage through a pointer to the `Scalar`
  verifies (§Foreign), so the fixture round-trips. R3048's input,
  `benchmarks/compile/empty.mojo`, holds none.

### Gaps: forms with no single upstream op

R3150 listed every gap the dialect still registers, with the sites that
build it and the entry that owns it, so a session closing one gap does
not discover the next. The counts are from 2026-12-14. A corpus count is
`dialect_census --calls`, `--types`, `--decls`, or `--regions` over the
own elaborated bodies of the 2,096 `assets/ok` fixtures and compile
benchmarks, as occurrences in fixtures. The census reaches no package
body, so a `std` count is a walk of the bundled package's 2,450
finished bodies (`PackageBodies::all()`), before elaboration.

The first rows are the `mojito` dialect's ops, types, and attributes, and
the `mojito_*` keys it hangs on upstream ops. The last rows are the gaps
an upstream op of the dialect accepts. An entry after "after" is a
prerequisite of the owning entry. The `mojito.*` ops are named by the
MIR forms in the inventory (`crates/mojito-dialect/src/inventory.rs`),
and a builder is the lowering or elaboration function that constructs the
MIR form.

| Gap | Upstream form | Sites: MIR form, builders, corpus and `std` counts | Entries |
|---|---|---|---|
| `mojito.call_method`, its `mojito_method_call` (`MethodCallAttr`) | `kgen.call_param` of a `def(...)` bound's `#__CALL__#` witness, or `kgen.call` of the member | `call.method` that `mir::call_resolved_methods` leaves: a callable bound's `__call__` (`lower_expr/calls.rs::emit_indirect_invocation`), and a generic capture-list closure's `__call__` with bracket arguments, which resolves to an undeclared storage symbol. 124 trait-dispatch calls in 63 fixtures, every one `__call__`, and 2 undeclared in 2. `std`: 42, all `__call__` | R3140, R3155; `refined_bound` R1496 |
| `mojito.literal_materialize` | `kgen.param.constant` of `#pop.int_literal_convert` or its float form | `literal.materialize`: `call_defaults.rs::materialize`, `lower_expr/calls.rs`, and the elaborator's `mono/equiv.rs::register_constant`. 182 in 58. `std`: 304 | R3090 |
| `mojito.store_to_mem` | `kgen.param.constant` of `#interp.store_to_mem` | `store_to_mem`: `calls.rs::bind_comptime_memory`. 585 in 181. `std`: 87 | R3091 |
| `mojito.pointer_convert` | `kgen.struct.create` or `kgen.struct.extract` of `Pointer`'s one field; after `LowerLIT` a reference is its pointer | `pointer.convert` other than a reference to its own pointer: `lower_expr/expr_call.rs::pointer_convert`, `address_op.rs::address_expr`, `mlir_op.rs`, `lower_stmt.rs`, `lower-memory` (`spill_to_allocation`, `untracked_reference`, `pointer_in`, `retype`), and the elaborator's `mono/rebind.rs`. `Pointer` to `!kgen.pointer` 21,076 in 1,531, back 19,695 in 1,477, `Pointer` to `!lit.ref` 27 in 15; `!kgen.pointer` to `!lit.ref` 116,793 in 2,094, a reference to another pointer 45 in 25. `std`: 1,822, 1,404, 16; 7,984, 42 | R3095 (the `Pointer` forms), R3096 (the `!lit.ref` forms) |
| `mojito.field_get` | `kgen.struct.extract` of the lowered `!kgen.struct` at the field's index | `field.get` by name: `lower_expr/expr_access.rs::member_expr`, `expr_call.rs::field_invocation`, `scalar_truth.rs`, `by_type_drops.rs`, `lower_memory.rs`, `canonicalize.rs::hoist_wrapper_fields`. 141,803 in 2,093. `std`: 13,058 | R3096 |
| `mojito.closure_make` | `kgen.param_constant` of the function's symbol | `closure.make`: `lower_expr/calls.rs::emit_nested_closure`, the elaborator's `specializer.rs::instantiate_nested_bodies`. 19 in 8, none capturing. `std`: 0 | R1947, after R1946 |
| `mojito.var_declare` | `lit.var.decl` where it sits, which MIR's function-wide slot table cannot place | `var.declare`: `lower_stmt.rs` (`var x: T`), `try_handlers.rs`. Before `lower-memory` only, no census | `lower-lit`'s memory phase on the dialects (`transforms::lower_lit_types`) places the allocation there when MIR's census does; W4 emits `lit.var.decl` at the declaration |
| `mojito.ref_project` | `kgen.struct.gep` of a tuple or pack element at a known or parameter index (`lit.ref.pack.get`), `pop.offset` of the element pointer at a run-time index, `pop.variant.bitcast` of a payload, `kgen.rebind` of a pointer, each on the lowered pointer | a place's `Proj::Index`, `Proj::Variant`, `Proj::Rebind` step. Before `lower-memory` only | `lower-lit`'s memory phase on the dialects (`transforms::lower_lit_types`) lowers each step as MIR's `place_address` does |
| `mojito.storage_get` | `kgen.struct.extract` or `pop.variadic.get` of the storage | `index.get` with an intrinsic: `lower_expr/expr_access.rs`, `lower_stmt.rs`. Before `lower-memory` only | none in `lower-lit`: MIR's memory phase keeps it, and so does the dialects' copy |
| `mojito_slots`, `mojito_var`, `mojito_var_use`, `mojito_var_store`, `mojito_place` (`SlotsAttr`, `VarAttr`, `VarUseAttr`, `VarStoreAttr`, `PlaceAttr`) | a `lit.var.decl`'s name; the conventions and ownership ops `CheckLifetimes` reads | every slot body before `lower-memory` | `lower-lit`'s memory phase on the dialects (`transforms::lower_lit_types`) retires them with the slots; `lower-lit`'s op phase on the dialects (`transforms::lower_lit_ops`) erases each marker carrying a `mojito_place` |
| `mojito_tuple_make` (`TupleMakeAttr`) on `kgen.struct.create` | `kgen.struct.create` | `tuple.make`: `lower_expr/expr_call.rs` (`__RuntimeTuple(a, b)`), which no fixture or library body spells | none |
| `mojito.destroy`, and `mojito_destructor` on it, `mojito.drop_reg`, and `mojito.pointer_destroy` | a `kgen.call` of `__deinit__`, or its witness's `kgen.call_param`, on the slot's or place's `lit.load.consume` | `drop.var` and `drop.place`: drop elaboration (`drops.rs`, `store_drops.rs`), named by `name_destructors`. Between drop elaboration and `lower-lit` only | `lower-lit`'s op phase on the dialects (`transforms::lower_lit_ops`) calls a `mojito.drop_reg` naming its destructor and lowers each `mojito.pointer_destroy` at index 0; its memory phase (`transforms::lower_lit_types`) a slot's or a place's `mojito.destroy` |
| `mojito.pointer_take`, `mojito.pointer_destroy`, their `mojito_element` | `lit.load.consume` of `__get_address_as_owned_value`, and that load destroyed | `pointer.take` and `pointer.destroy`: `lower_stmt.rs` (`__get_address_as_owned_value`, an assignment through a handle), `by_type_drops.rs`, `teardown_calls.rs`. Before `lower-lit` only | `lower-lit`'s op phase on the dialects lowers each at index 0 to a `lit.ref.load` (`transforms::lower_lit_ops`) |
| `mojito_constructor` on `mojito.value_copy` and `mojito.value_move` | none: drop elaboration's call of the member | a `value.copy` or `value.move` naming its member: MIR lowering of a synthesized `__copyinit__` or `__moveinit__`. Before drop elaboration only | R3273, R3274 |
| `mojito.ref_make` | the place's reference, its `lit.ref.immut`, or its `lit.ref.upcast`, typed from the variable's own origin | `ref.make`: `lower_stmt.rs`, `calls.rs`, `call_operands.rs`, and the rest of MIR lowering wherever a place is passed or bound by reference. Before `lower-memory` only; 16,172 in every 5th `assets/ok` fixture. `lower-lit`'s memory phase on the dialects (`transforms::lower_lit_types`) lowers it to its place's address retyped (`pop.pointer_bitcast` or `mojito.pointer_convert`), as MIR's lowers `ref.make` | R3364 |
| `mojito.loans_establish`, its `mojito_loans` (`LoansAttr`) | none: `CheckLifetimes` derives a reference's loans from its origin | `loans.establish`: `lower_stmt.rs`, where a reference or a reference-bearing aggregate is bound. Before drop elaboration only | R3271 |
| `mojito_captures` (`CapturesAttr`) on a call op | none: `CheckLifetimes` reads a closure's accesses from its `captureOrigins` | a call's `capture_accesses`: `facts.rs::call_capture_accesses`, from the checker's recorded accesses of a capturing closure's call. Before `lower-memory` only | R3271 |
| `mojito.interiors_invalidate`, its `mojito_invalidate` (`InvalidateAttr`) | none: `CheckLifetimes` ends an interior origin's generation itself | `interiors.invalidate`: `calls.rs`, after a call that may mutate storage owning interior origins. Before drop elaboration only | R3272 |
| `mojito.variant_tag` | `kgen.struct.gep` of the storage's `tag` field and `pop.load`: upstream's `enum` storage is `__UnionStorage` beside an explicit `__EnumTag[n]` | `variant.tag`, an `enum` storage's `get_discriminant()`: `lower_expr/variant_op.rs`. 0 in own bodies; in concrete bodies, 21 in 1 (`io_error_kind.mojo`, `std.io`'s `IOErrorKind`) | R1408 |
| `mojito.variant_take` | a `pop.load` through `pop.variant.bitcast` of the storage's memory, `_DefaultVariantStorage`'s payload read | `variant.take`, `Variant.unwrap`'s storage take: `lower_expr/variant_op.rs`, `by_type_drops.rs`. In concrete bodies, 5 in 2 (`variant_owning_api.mojo`, `variant_deinit_with_linear_payload.mojo`) | R3206 |
| `mojito.variant_copy` | the discriminant's store and the payload's `__copyinit__` in place through `pop.variant.bitcast` (`_DefaultVariantStorage.__init__(copy=)`) | `variant.copy`: the elaborator's `by_type_copies.rs`. In concrete bodies, 2 in 1 | R3206 |
| `mojito_constructor` on `kgen.variant_create` and `mojito.variant_copy` | the member's `kgen.call` on the storage's memory (`init_pointee_move`, `unsafe_write(copy=)`); `kgen.variant.create` moves by bits | a `variant.make` or `variant.copy` naming its member: `constructor_calls.rs`, the elaborator's `specializer.rs`. 22 imported in the 16 fixtures holding variant values, 16 of them `String.__moveinit__` | R3206 |
| A trapping `kgen.variant_get` | `unsafe_get`'s `debug_assert` and `pop.variant.bitcast`; upstream's `kgen.variant.get` is poison on a wrong tag | `variant.get`, the storage's `unsafe_get`: `lower_expr/variant_op.rs`. In concrete bodies, 14 in 3 | R3206 |
| `mojito.not` | `Bool.__invert__`, `pop.simd.xor` with `true` | `unary not` of a `Bool`: `lower_expr/expr.rs::prefix_op`. 7,092 in 1,044. `std`: 726 | R3097, after R3079 |
| `mojito.scalar_truth` | the operand's `@always_inline("builtin")` `__bool__` body, inlined where it is called: `SIMD.__bool__`'s `pop.cmp ne` against zero, a literal's folded constant, or a `Bool` itself | `scalar.cast` to `Bool`, a scalar's truthiness test: `lower_expr/ctrl.rs::scalar_truth`, which `lower-lit` writes as that body (`scalar_truth.rs`). Before `lower-lit` only | `lower-lit`'s op phase on the dialects writes the body (`transforms::lower_lit_ops`); R3368 writes it in MIR lowering |
| `mojito.operator_call`, its `mojito_operator_call` | `kgen.call_param` of the requirement's witness | a resolved `binary`: `lower_expr/expr.rs::emit_comparison`. 9 in 5. `std`: 0 | R3140 |
| `mojito.value_copy` | the value, or a call of `__copyinit__` through the bound's witness | `value.copy` naming no member, left by drop elaboration (`copy_calls.rs`) and named per instance (`by_type_copies.rs`). 298 in 168. `std`: 21 | R3123; tuple and `Variant` storage R3124 |
| `mojito.value_move` | the value, or a call of `__moveinit__` through the witness | `value.move` naming no member (`copy_calls.rs`, `lower_memory.rs::lower_parametric_use`). 397 in 199. `std`: 85 | R3123 |
| `mojito.drop_reg` | a call of `__deinit__` through the witness | `drop.reg` naming no member (`drop_calls.rs`, `lower_memory.rs::lower_drop`, `by_type_drops.rs`). 5 in 4. `std`: 13 | R3123; R3142 adds the consuming loads |
| `mojito.infer` | the constant's own type | a constant `MetaTy::of_value` cannot type: a frozen pointer (4,966 `Const::Value(Pointer)`s in 1,030), a stored reference, a function symbol, a removed argument | R3073 |
| `mojito.index` | MLIR's `builtin.index` | `TyKind::Index`: 11,363 in 1,437. `std`: 1,279 registers | R3109 (a Pliron release) |
| `mojito.unrealized_conversion_cast` | MLIR's `builtin.unrealized_conversion_cast` | no MIR form: no import builds one; a lowering pass bridges a value it converted to a user a later pass converts, and `reconcile-unrealized-casts` (`reconcile_unrealized_casts.rs`) removes it. A value has one cast to each type its readers need, where it is defined, and a reader whose lowering needs only the value's LLVM type or scalar has none (R3220), where MLIR's driver casts for each | none: closed if a Pliron release carries a builtin cast ([`pliron-future.md`](../pliron-future.md), item 3) |
| `mojito.trap_if` (`mojito_trap_category`) | none: upstream's library asserts what the VM traps on, or leaves it undefined | no MIR form: no import builds one; the passes of the lowering to LLVM write each run-time check as one, of a pointer, a zero divisor, a lane index, or a variant's tag, and `lower-control-flow` lowers it to a branch into the function's trap block for its category (R3219) | none: the VM's traps are the lowering's contract |
| `mojito.runtime_pack`, `mojito.variadic_pack` | a `VariadicPack` of references, a `VariadicList` | `TyKind::RuntimePack` 10 in 8, `TyKind::VariadicPack` 0, built for a collector's storage (`call_defaults.rs`). `std`: 0 registers | R3151 |
| `mojito.comptime_list` | the `List` struct | `TyKind::ComptimeList`: 0. `std`: 0 registers | R3074 |
| `mojito.meta_tuple`, `meta_list` | the `Tuple` or `List` struct | a compile-time aggregate's meta-type, one per element (`ParamContext::value_list`) | R3074 |
| `#mojito.span` | a `FileLineColLoc` | every location: a span's byte offsets and origin variable | R3152 |
| `#mojito.uniqued_loc` | nothing: MLIR uniques every location | no MIR form: the import for the lowering to LLVM gives each op a fused location that holds a key to the context's one copy (R3216); the round trip builds none | R3223 (a Pliron release) |
| `mojito_symbol`; a block's fused argument locations | a string `sym_name`; one location per block argument | every generator; every block with arguments | R3158 (a Pliron release) |
| `mojito.body` (`mojito_body`) | the `byref_error` argument (and the `byref_error` input a concrete `kgen.func` drops), `RemoveUnusedParams`' clone | every body: 19,307, of which 2,096 module initializers. `std`: 2,450 | `error_slot` R3148; `removed_args` R3149; `callee_removed_args` R3103; `removed_params`, `callee_removed_params` R912 |
| `mojito_declaration` | nothing: upstream's `kgen.func` keeps its concrete signature alone | every declared concrete body | R3203 |
| `mojito.fn_decl` (`mojito_fn_decl`) | the `lit.fn`'s nesting and `synthetic`, `!lit.ref` arguments, the pog list | every declared function: 17,211 | `method` R2451; `enclosing`, `region_binders`, `synthesized` R3153; the argument defaults (`ArgDefaultPayload`) R3176 |
| `mojito.struct_decl` (`mojito_struct_decl`) | the nesting of `lit.file_module` and `lit.struct_decl`, which `lower-lit` erases | 1,390 struct declarations in 881 | `module`, `members`, `provided_defaults`, the explicit-destroy facts R3153; `declared` R3072; parameterized associated members R759 |
| `mojito.trait_fn` (`mojito_trait_fn`) | the `lit.fn`'s input count | each requirement of 174 traits in 132 | R3083; the declarations themselves R3153 |
| `mojito.conditions` | one `#kgen.constraint` | each synthesized `kgen.conformance` answer | R3072 |
| `mojito.try_error_slots` (`mojito_try_error_slots`) | the handler's `__try_error__` declaration | each `lit.try` handler: 791 in 325 | R3148 |
| `mojito.call` (`mojito_call`) | `kgen.call` of a callee applied to its compile-time arguments, over a `VariadicPack` the call builds | every `call`: 91,055 in 2,094 | `param_args`, `receiver` R3085; each `param_args` entry's dead `value` flag R3100; `spread` R3151 |
| `mojito.call_indirect` (`mojito_call_indirect`) | `lit.bind_params`, then `kgen.call_indirect` of a `!kgen.func` | every `call.indirect`: 207 in 58, 44 over a generic function's value in 17. `std`: 10 | R3088; `spread` R3151 |
| `mojito.call_param` (`mojito_call_param`) | `kgen.call_param`'s witness and operands | every `call.param`: 1,449 in 476. `std`: 584 | `receiver` R3180; `refresult`, `recv_writes`, `receiver_convention` R3170; `result_adapter` R3156; `param_decls`, `instantiated_args`, `param_args` R3085; `spread` R3151 |
| `mojito.const_form` (`mojito_const_form`) | the constant's attribute alone | a `Const` form the value does not say: 6,089 parameters of a constant node in 1,166, 14 function instances with a receiver in 3, 28 string lists read at an `Array` in 13 | R3093; the string lists R900 |
| `mojito.source_sites` (`mojito_source_sites`), `mojito_inline_count_form` | the op's `callsite` location, each site with the point it reports (R3226); an `index` inline count | `kgen.source_loc`: 5 in 1, 3 with an `Int` count. `std`: 8 | R3092 |
| `mojito_inlined_frames` | the frames inlining added to a `kgen.source_loc`, by which upstream's inliner counts its `inlineCount` down (R3358): each splice adds one, and the import takes the chain's length past its first site, a lower bound, as MIR's form carries no count | every `kgen.source_loc` | — |
| `mojito_spliced` | the op's `callsite` location | a `kgen.param_assert` a call graph pass spliced in: 15,427 of 15,501 | R3166 |
| `mojito_message_form` | a `!kgen.string` message | `kgen.param_assert`: 15,436 `Const::Str` messages, 28 parameters, 37 absent | R3098 |
| `mojito_index_form`, `mojito_fastmath_form`, `mojito_ordering_form`, `mojito_failure_ordering_form`, `mojito_syncscope_form`, `mojito_intrin_form`, `mojito_has_side_effects_form` | the attribute alone | a `Const` form: 110 `kgen.struct_extract` indices and 11 array indices spelled as a parameter or value, 23 fast-math flags, the orderings and scope of 13,936 atomics in 1,023, the names of 69 and the effects of 73 intrinsic calls | R3093 |
| `mojito_next_value` on `hlcf.comptime_for` | `hasNext` and `getNextIter` as `!kgen.generator` symbols | `comptime.for`: 1,283 in 382. `std`: 125 | R3154 |
| A `Bool` condition (`is_condition`) | `!kgen.scalar<bool>` | 44,383 `if`s, 51 `if.elifcond.yield`s, every raise flag, every `is_run_in_comptime_interpreter`, every compare into a `Bool`, and every `kgen.variant_is` | R3079 |
| A numbered loop label | no label on a source loop | 555 loops, 574 `break`s, 565 `continue`s | R3080 |
| `lit.error_return` without its flag | `lit.error_return %true` | 666 in 211 | R3081 |
| A requirement's `lit.fn` without `throws` or `defaultedTraitFn` | both | 6 raising and about 48 defaulted requirements | R3083 |
| A callee typed by its declaration | by its instantiation | 69,757 calls in 1,860 unlike it; every `kgen.call` of a concrete body, checked against its callee's `mojito_declaration` | R3085 |
| Element types alike once origins erase | identity after `LowerLIT` | 26,041 `pop.store`s and 1,218 `pop.load`s | R3094 |
| Edge types alike once origins erase, reference mutability and `!lit.ref` against `!kgen.pointer` still apart | identity after `LowerLIT` | every region edge (`alike_along_edge`) | R3096 |
| `pop.load`, `pop.store`, `kgen.struct.gep`, `kgen.struct.create` over a `!lit.ref`, a `Pointer`, or a nominal `!lit.struct`; `pop.string_address` yielding a `Pointer` | the lowered `!kgen.pointer` and `!kgen.struct` | 1,213 loads and 7,705 stores through a reference, 155 loads through a `Pointer`, 59,805 geps and 216,738 creates of a nominal struct | R3095, R3096 |
| `origin_of(o)` and the identity-free index step | no attribute | §Origin attributes | R3157 |
| Function and generator type metadata (unspelled conventions, `DeclExtra`, `ConstraintPayload`) | resolved conventions, one `!kgen.generator`, `#kgen.constraint` | every function type | R3174, R3176, R3177, R3071, R3072 |

Two forms differ from upstream's only as a subset and own no entry:
`#pop.bin_op` holds MIR's five combinations of upstream's nine, and
`pop.external_call` carries no `numFixedArgs` or argument attributes,
which MIR's closed libc table gives each callee.

Decision 3 puts each in the `mojito` dialect, inside its family's entry, as a
gap to close: `call.method`, `closure.make`, `drop.reg`,
`literal.materialize`, `store_to_mem`, `value.copy`, and `value.move`.
`field.get` and `pointer.convert` are gaps only in part: one of their forms
is an upstream op. `binary`, `unary`, `pop`, and `atomic` are one op per
operator, named after the `pop` op each operator is, but for `unary not`
and a resolved `binary` (§Scalars).

Four types are gaps too, in the `mojito` dialect (§Types mapping):
`mojito.runtime_pack` (`TyKind::RuntimePack`), `mojito.variadic_pack`
(`VariadicPack`), `mojito.comptime_list` (`ComptimeList`), and
`mojito.infer` (`Infer`, the meta-type `MetaTy::of_value` gives a constant
that does not carry its type, R3073). Two more type the compile-time
aggregate meta-types (§Parameter attribute): `mojito.meta_tuple` and
`mojito.meta_list`, one meta-type per element where upstream types the
`Tuple` or `List` struct (R3074). A compile-time dictionary or set is a
frozen struct over its storage, typed as its struct. `mojito.index` stands in for MLIR's builtin `index`
until a Pliron release carries `builtin.index` (R3109), and `mojito.integer` for
MLIR's `builtin.integer` at `index` (R3848). Their gap is in
Pliron, not in MIR, and so is `mojito.unrealized_conversion_cast`'s,
MLIR's builtin cast, which step 3's lowering passes need (R3186).

The callable types hold Mojito halves where MIR keeps more than
upstream's slots (§Callable types, R3071, R3072, R3174, R3176, R3177). The module and its
generators hold more (§Module and functions):

- **Symbol names.** Pliron's are identifiers and MLIR's strings, so
  `sym_name` is a legalized identifier and the MIR symbol the
  `mojito_symbol` string beside it. A Pliron-side item
  ([`pliron-future.md`](../pliron-future.md), "Pliron-side work").
- **`mojito.body`.** The error slot's register, which upstream passes
  as the `byref_error` argument, and the removed parameters and
  arguments, upstream's `RemoveUnusedParams` result, which upstream
  applies rather than keeps. The body reads its signature from the
  generator, as upstream's does, and so does MIR's (R3147): export and
  import both refuse a body whose slots its declaration does not declare
  or whose receiver or collector its entry does not type, and an
  undeclared body (the module initializer) that takes parameters
  (`mir::signature_findings`).
  It carries no register count and no register no value defines (R3121):
  export counts one past the highest register the body names
  (`mir::register_bound`), and import refuses a body whose count is
  looser or that keeps a type or span no value carries.
- **`mojito.fn_decl`.** Whether the first input is a method's receiver,
  whether the compiler synthesized the function (upstream's `lit.fn` has
  `synthetic`; `kgen.generator` has none), the enclosing declaration
  (upstream nests the `lit.fn`), and the region binders. The keyword
  collector's place is its pog's, past every other input, as upstream's
  argument list places it, so the gap holds no index.
- **`ArgDefaultPayload`.** An argument default as MIR's `CheckedConst`,
  where upstream's pog holds the folded default's typed attribute (R3176).
- **`#mojito.span`.** A location's byte offsets and origin variable,
  beside upstream's file, line, and column.
- **`#mojito.uniqued_loc`.** A key to a location the context holds once,
  on each op the lowering to LLVM reads, where an MLIR op points to its
  uniqued location. A Pliron-side item.
- **Block argument locations.** Pliron gives a block one location and
  MLIR each argument its own, so a block's location fuses one per
  argument. A Pliron-side item.
- **The link dependency.** Upstream hangs `#kgen<link.dependencies>` on
  `lit.package`; the module carries it as `dependencies`.
- **Struct declarations** (§Struct declarations). `mojito.struct_decl`
  holds the declaring module's path (upstream's `lit.file_module`
  nesting), each declared conformance's condition list (upstream's
  `!lit.trait` holds one constraint per symbol), the member table
  (upstream nests the member functions), the named destructors and the
  explicit-destroy `declared` flag and obligated fields, the provided
  defaults (the stubs upstream declares and drops), and the associated
  members with parameters of their own. A `kgen.conformance`'s
  `constraint` is `mojito.conditions`, the synthesized answer's
  disjunction, absent on a table MIR synthesized no answer for, and its
  trait and witnesses are MIR's strings; upstream nests the tables in the
  `kgen.struct.generator` `LowerLIT` makes, where MIR's declaration holds
  them beside its declared form.
- **Region ops** (§Region ops). Conditions typed `Bool` or `i1`, where
  upstream's are `!kgen.scalar<bool>` (R3079); `loop<N>` labels on source
  loops, which upstream leaves unlabeled (R3080); `lit.error_return`
  without its raise flag (R3081); `hlcf.comptime_for`'s
  `mojito_next_value`, the loop variable's value over its binder, which
  no upstream slot holds, and its `initial`, `hasNext`, and `getNextIter`
  as parameter expressions where upstream's two functions are
  `!kgen.generator` symbols; and `lit.try`'s `mojito_try_error_slots`,
  each handler's error slot, its address's register after `lower-memory`
  and its variable slot before, where upstream's raise path names
  the `__try_error__` declaration. A variable slot is one the body
  keeps (`verify_place_uses`), and so is `mojito.body`'s own. The
  control-flow interfaces drop the
  constant operands upstream passes its interpreter.
- **Trait declarations** (§Trait declarations). Upstream's `lower-lit`
  erases trait declarations, so their presence in `elaborated_mir` is
  itself a gap: they sit beside the generators where upstream's
  post-`lower-lit` IR holds none. `immediateParents` keeps `refines` in
  declaration order where upstream's `#kgen.trait_symbols` sorts by
  flattened name. A requirement's `mojito.trait_fn` holds the arity the
  overload scan counts. MIR's requirement keeps no raising contract and
  no default body, so its `lit.fn` signs no `throws` and has no
  `defaultedTraitFn` (R3083), and no static flag, so every requirement
  takes a receiver (static requirements are rejected, R942).
- **Calls** (§Calls). `mojito.call_method`, left only for a
  `def(...)` bound's `__call__`, which upstream calls through the
  `#__CALL__#` witness (R3140), and for a generic capture-list closure's
  `__call__` with bracket arguments, which names an undeclared storage
  symbol (R3155); a
  call through a trait bound is `kgen.call_param` of its witness, and a
  call of a declared method `kgen.call` of its symbol; `kgen.call_param`
  keeps the receiver's write and convention and the requirement's
  `__next__` adapter in `mojito_call_param`; `mojito.call`'s receiver type and
  spread position; a
  `kgen.call` callee typed
  by its declaration rather than its instantiation (R3085);
  `mojito.call_indirect`'s binding of a generic callable, which upstream
  does with `lit.bind_params` first (R3088); and the `Bool` raise flag
  (R3079).
- **Constants** (§Constants). `mojito.literal_materialize`, a literal
  register converted where upstream converts the literal type's parameter
  (R3090); `mojito.store_to_mem`, a register moved into compile-time
  memory where upstream's `#interp.store_to_mem` is a constant's
  attribute (R3091); `kgen.source_loc`'s one tuple result and its
  `mojito.source_sites` chain, where upstream yields three results and
  reads the chain off a `callsite` location (R3092); `mojito.const_form`,
  the `Const` form a value alone does not say (R3093), and a
  compile-time string list's own meta-type where the value is typed at
  the `Array` it materializes as (R900); and
  `kgen.is_run_in_comptime_interpreter`'s `Bool` result (R3079).
- **Memory** (§Memory). `mojito.pointer_convert`, a conversion among a
  `Pointer`, a `!kgen.pointer`, and a `!lit.ref` other than a reference
  to its own pointer (R3095, R3096); `pop.load` and `pop.store` through
  a `!lit.ref` or a `Pointer` (R3095, R3096); `pop.pointer_bitcast` of
  two `Pointer`s (R3095); element types compared as `LowerLIT` lowers
  them, where an inlined callee's origin parameter survives in a slot's
  type (R3094); and `kgen.struct_gep` into a nominal `!lit.struct`
  (R3096).
- **Aggregates** (§Aggregates). `mojito.field_get`, a field read by
  name, where upstream's `kgen.struct.extract` reads the lowered
  `!kgen.struct` at the field's index (R3096); `kgen.struct_create` of a
  nominal `!lit.struct`, and the struct ops over a `!lit.ref_pack`, which
  `LowerLIT` lowers to a `!kgen.struct` of fields or of pointers (R3096);
  `mojito.closure_make`, a function value of a lifted body, which
  upstream's thin function value spells as its symbol (R1947); and
  `mojito_index_form`, a `kgen.struct_extract` index's MIR constant form
  (R3093), which a `pop.array_get`'s and a `pop.array_replace`'s index
  carry too (§Arrays).
- **Scalars** (§Scalars). `mojito.not`, a built-in negation of a `Bool`,
  where upstream calls `Bool.__invert__` (R3097); `mojito.scalar_truth`, a
  scalar's truthiness test before `lower-lit`, where upstream inlines the
  operand's `__bool__` (R3368); `mojito.operator_call`,
  an operator resolved to a trait-dispatch symbol, where upstream calls a
  witness (R3140); `pop.cmp` over and into the `Bool` struct (R3079);
  `pop.string_address` yielding a `Pointer` of `UInt8` (R3095); and
  `mojito_fastmath_form`, a `fastmathFlags`' MIR constant form (R3093).
- **Lifecycle** (§Lifecycle). `mojito.value_copy`,
  `mojito.value_move`, and `mojito.drop_reg`, a copy, move, or death of a
  value whose type only an instance decides, naming no member, where
  upstream calls the bound's witness (R3123); drop elaboration calls
  every named member and makes a trivial copy or move the value (R3115).
  A copy or move is checked at its result's type as `LowerLIT` lowers
  both.
- **Subscripts** (§Subscripts). None: a subscript is its accessor's
  call since R3116, and an element's death its destructor's call or the
  `Deinitable` witness's `kgen.call_param` since R3118.
- **Compile-time ops** (§Compile-time ops). `kgen.param_assert`'s message as a
  `Const::Str`, a `StaticString` or `String` parameter, or absent, where
  upstream's is a `!kgen.string` (R3098); and `mojito_spliced`, whether a
  call graph pass spliced the assertion in with its callee's body.
- **Foreign ops** (§Foreign). An atomic access's,
  rmw's, or cmpxchg's address a `!lit.ref` (R3095, R3096); the form gaps
  of an ordering, a `syncscope`, an `intrin`, and a `hasSideEffects`
  (R3093); `#pop.bin_op` holding MIR's five combinations of upstream's
  nine; and `pop.external_call` without `numFixedArgs` or argument
  attributes, which MIR's closed libc table gives each callee.

Two origin forms have no upstream attribute (§Origin attributes): `origin_of(o)` and the identity-free index step.

### Greedy order

From the region and call ops, each step adds the family that completes the most
fixtures, ties broken by how many fixtures use it. The first four families
are needed together: almost every fixture holds a constant, an
allocation, a struct, and a `pop` op. The entries are filed in this order.

| Step | Family | Entry | Fixtures using it | Completed by it | Complete after |
|---:|---|---|---:|---:|---:|
| 0 | region, calls | R3049, R3052 | — | — | 2 |
| 1 | constants | R3053 | 2083 | 0 | 2 |
| 2 | memory | R3054 | 2083 | 0 | 2 |
| 3 | aggregates | R3055 | 2082 | 0 | 2 |
| 4 | scalar | R3056 | 2082 | 322 | 324 |
| 5 | lifecycle | R3057 | 743 | 86 | 410 |
| 6 | subscripts | R3058 | 847 | 170 | 580 |
| 7 | arrays | R3059 | 521 | 134 | 714 |
| 8 | params | R3060 | 1294 | 61 | 775 |
| 9 | simd | R3061 | 1287 | 265 | 1040 |
| 10 | foreign | R3062 | 1045 | 1045 | 2085 |

### Instructions

| Mnemonic | Family | Dialect op | Occurrences | Fixtures |
|---|---|---|---:|---:|
| `pointer.convert` | memory | `lit.ref.to_pointer` (R3054); gap `mojito.pointer_convert` for the rest | 158456 | 2083 |
| `const` | constants | `kgen.param.constant` | 116062 | 2083 |
| `pop.store` | memory | `pop.store` (R3054) | 104611 | 2083 |
| `pop.stack_allocation` | memory | `pop.stack_allocation` (R3054) | 94031 | 2083 |
| `struct.create` | aggregates | `kgen.struct.create` (R3055) | 241572 | 2082 |
| `field.get` | aggregates | gap `mojito.field_get` (R3055): read by field name, where upstream extracts by index | 138540 | 2082 |
| `pop` | scalar | one `pop` op per `PopOp` (R3056); an unsigned compare is `index.cmp` | 60719 | 2082 |
| `call` | calls | `kgen.call` (R3052) | 44878 | 2082 |
| `call.method` | calls | `mojito.call_method` (R3052); a call through a trait bound is now `call.param` (`kgen.call_param`, R3087), and a call of a declared method `call` | 59965 | 1822 |
| `pop.load` | memory | `pop.load` (R3054) | 63184 | 1790 |
| `kgen.struct.gep` | memory | `kgen.struct.gep` (R3054) | 59774 | 1765 |
| `binary` | scalar | one `pop` op per operator, or `index` op over `index` (R3056); gap `mojito.operator_call` for a resolved one | 75380 | 1721 |
| `pointer.bitcast` | memory | `pop.pointer.bitcast` (R3054) | 31780 | 1480 |
| `builtin.cast` | scalar | `pop.cast_to_builtin`, `pop.cast_from_builtin` (R3056) | 12092 | 1458 |
| `comptime.if` | region | `hlcf.comptime.if` (R3049) | 37687 | 1334 |
| `loop` | region | `hlcf.loop` (R3049) | 15142 | 1266 |
| `comptime.assert` | params | `kgen.param.assert` (R3060) | 16020 | 1255 |
| `if` | region | `hlcf.if` (R3049) | 43040 | 1242 |
| `value.rebind` | params | `kgen.rebind` (R3060) | 43718 | 1240 |
| `simd.select` | simd | `pop.simd.select` | 14667 | 1195 |
| `literal.materialize` | constants | gap (R3053): upstream converts the literal type's parameter, `#pop.int_literal_convert` in a `kgen.param.constant` | 7449 | 1144 |
| `simd.cast` | simd | `pop.cast` | 13804 | 1106 |
| `unary` | scalar | `pop.neg` (R3056); gap `mojito.not` for `not` | 6895 | 1053 |
| `is_run_in_comptime_interpreter` | constants | `kgen.is_run_in_comptime_interpreter` | 6562 | 1009 |
| `atomic` | foreign | `pop.atomic.rmw`, `pop.atomic.cmpxchg`, `pop.fence`, atomic `pop.load` and `pop.store` (R3062) | 13110 | 1007 |
| `pointer.destroy` | consumes | none in `elaborated_mir`: `lower-lit` makes each its destructor's call or the `kgen.call_param` of the `Deinitable` witness (R3118) | 3651 | 798 |
| `array.gep` | memory | `pop.array.gep` (R3054) | 1929 | 524 |
| `array.create` | arrays | `pop.array.create` | 1831 | 519 |
| `value.copy` | lifecycle | gap `mojito.value_copy` (R3057, R3123): a witness call of `__copyinit__`; drop elaboration makes every other copy the value or the call (R3115) | 1013 | 518 |
| `comptime.for` | region | `hlcf.comptime.for` (R3049) | 1239 | 382 |
| `select` | scalar | `pop.select` (R3056) | 813 | 375 |
| `try` | region | `lit.try` (R3049) | 770 | 324 |
| `value.move` | lifecycle | gap `mojito.value_move` (R3057, R3123): a witness call of `__moveinit__` | 669 | 274 |
| `drop.reg` | lifecycle | gap `mojito.drop_reg` (R3057, R3123): a witness call of `__deinit__` | 1482 | 203 |
| `struct.extract` | aggregates | `kgen.struct.extract` (R3055) | 1644 | 185 |
| `store_to_mem` | constants | gap: upstream's `#interp.store_to_mem` is an attribute | 585 | 181 |
| `simd.insert` | simd | `pop.simd.insertelement` | 532 | 161 |
| `call.indirect` | calls | `kgen.call_indirect` (R3052) | 198 | 58 |
| `simd.extract` | simd | `pop.simd.extractelement` | 146 | 58 |
| `simd.make` | simd | `pop.simd.splat`, or `kgen.param.constant` | 107 | 44 |
| `external_call` | foreign | `pop.external_call` (R3062) | 123 | 42 |
| `array.get` | arrays | `pop.array.get` | 333 | 41 |
| `match` | region | `hlcf.match` (R3049) | 201 | 41 |
| `simd.shuffle` | simd | `pop.simd.shuffle` | 52 | 15 |
| `llvm.intrinsic` | foreign | `pop.call_llvm_intrinsic` (R3062) | 76 | 13 |
| `simd.reduce` | simd | `pop.simd.reduce_and`, `pop.simd.reduce_or` | 67 | 13 |
| `kgen.struct.load_indirect` | aggregates | `kgen.struct.load_indirect` (R3055) | 71 | 11 |
| `array.repeat` | arrays | `pop.array.repeat` | 22 | 10 |
| `closure.make` | aggregates | gap `mojito.closure_make` (R3055): upstream's thin function value is its symbol | 18 | 8 |
| `simd.bitcast` | simd | `pop.bitcast` | 20 | 5 |
| `array.replace` | arrays | `pop.array.replace` | 4 | 4 |
| `kgen.struct.concat` | aggregates | `kgen.struct.concat` (R3055) | 11 | 1 |
| `kgen.source_loc` | constants | `kgen.source_loc` | 5 | 1 |

### Operators

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `pop StringSize` | 25457 | 2081 |
| `pop StringAddress` | 25455 | 2081 |
| `binary Add` | 9007 | 1473 |
| `pop Offset` | 9260 | 1344 |
| `binary Eq` | 8527 | 1239 |
| `binary Ne` | 21250 | 1173 |
| `binary Sub` | 6902 | 1108 |
| `binary BitAnd` | 20406 | 1050 |
| `unary Not` | 6837 | 1035 |
| `binary Shl` | 6618 | 1021 |
| `atomic Rmw` | 6556 | 1007 |
| `atomic Fence` | 6554 | 1007 |
| `binary Mul` | 907 | 471 |
| `binary Lt` | 798 | 394 |
| `binary Ge` | 282 | 149 |
| `binary Gt` | 231 | 144 |
| `pop DtypeToUi8` | 429 | 68 |
| `binary BitXor` | 131 | 53 |
| `binary Div` | 107 | 52 |
| `unary Neg` | 58 | 36 |
| `binary FloorDiv` | 83 | 33 |
| `binary Le` | 36 | 22 |
| `binary BitOr` | 39 | 20 |
| `binary Shr` | 47 | 15 |
| `pop PointerToIndex` | 32 | 10 |
| `pop Fma` | 21 | 8 |
| `pop Max` | 15 | 5 |
| `pop Min` | 13 | 5 |
| `pop Rem` | 10 | 5 |
| `binary Lt (resolved)` | 8 | 4 |
| `pop Abs` | 6 | 4 |
| `pop Ceil` | 4 | 4 |
| `pop Floor` | 4 | 3 |
| `pop Round` | 4 | 3 |
| `pop Trunc` | 3 | 2 |
| `pop DtypeFromUi8` | 2 | 2 |
| `binary Gt (resolved)` | 1 | 1 |
| `pop Uge` | 1 | 1 |
| `pop Ugt` | 1 | 1 |
| `pop Ule` | 1 | 1 |
| `pop Ult` | 1 | 1 |

### Terminators

`return` is `hlcf.return` (R3048); R3049 gave every other terminator its
op (§Region ops).

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `return` | 18522 | 2085 |
| `break` | 58348 | 1263 |
| `unreachable` | 10247 | 1248 |
| `yield` | 84110 | 1242 |
| `comptime.yield` | 36519 | 1221 |
| `comptime.for.break` | 1250 | 382 |
| `comptime.for.continue` | 1244 | 382 |
| `try.yield` | 1077 | 317 |
| `try.raise` | 791 | 315 |
| `continue` | 543 | 287 |
| `error_return` | 657 | 210 |
| `match.next` | 329 | 41 |
| `match.complete` | 358 | 40 |
| `if.elifcond.yield` | 51 | 20 |

### Types

R3047 covers them (§Types mapping). A nested type is counted at each level.

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `None` | 49310 | 2085 |
| `Struct` | 1303040 | 2083 |
| `KgenPointer` | 266364 | 2083 |
| `Ref` | 143546 | 2083 |
| `KgenSimd` | 316454 | 2082 |
| `LitRefPack` | 13639 | 2082 |
| `KgenString` | 25526 | 2081 |
| `Index` | 11165 | 1434 |
| `Param` | 23186 | 769 |
| `PopArray` | 19144 | 533 |
| `Tuple` | 4222 | 288 |
| `I1` | 558 | 170 |
| `Dependent` | 2596 | 115 |
| `Func` | 798 | 86 |
| `Never` | 144 | 73 |
| `KgenDtype` | 467 | 69 |
| `Ui8` | 432 | 68 |
| `PopIntLiteral` | 115 | 40 |
| `GenericFunc` | 231 | 33 |
| `PopFloatLiteral` | 68 | 19 |
| `Variant` | 106 | 14 |
| `Assoc` | 90 | 13 |
| `ParamList` | 15 | 9 |
| `RuntimePack` | 7 | 6 |
| `VariadicPack` | 9 | 4 |
| `KgenDeferred` | 16 | 3 |
| `Generator` | 20 | 1 |
| `Trait` | 2 | 1 |
| `TypeType` | 1 | 1 |

### Parameter expressions

R3046 covers them (§Parameter attribute).

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `Constant` | 2287074 | 2083 |
| `Apply` | 146382 | 2081 |
| `DeclRef` | 29359 | 1060 |
| `Op` | 12750 | 455 |
| `TypeShape` | 3200 | 399 |
| `StructValue` | 5743 | 351 |
| `Field` | 3520 | 238 |
| `ListTabulate` | 941 | 207 |
| `PackQuery` | 356 | 112 |
| `Select` | 1475 | 106 |
| `ListGet` | 1600 | 103 |
| `IndexRef` | 261 | 83 |
| `Conforms` | 190 | 41 |
| `TypeMember` (now `GetWitnessAttr`) | 195 | 30 |
| `Reflect` | 295 | 28 |
| `ListLiteral` | 70 | 20 |
| `BindParams` | 28 | 8 |
| `ListConcat` | 35 | 2 |
| `Trivial` | 4 | 2 |
| `Origin` | 4 | 1 |
| `Identical` | 2 | 1 |

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `Eq` | 2485 | 182 |
| `CastToBuiltin` | 2343 | 124 |
| `Lt` | 523 | 118 |
| `Add` | 948 | 88 |
| `BoolXor` | 1104 | 69 |
| `IntLiteralConvert` | 166 | 69 |
| `Le` | 361 | 68 |
| `Mul` | 903 | 65 |
| `Cond` | 1741 | 50 |
| `BitAnd` | 268 | 50 |
| `DtypeToUi8` | 237 | 47 |
| `BoolAnd` | 101 | 40 |
| `BoolOr` | 124 | 39 |
| `StoreToMem` | 433 | 29 |
| `SimdSplat` | 94 | 24 |
| `CastFromBuiltin` | 381 | 19 |
| `LoadFromMem` | 201 | 18 |
| `Cast` | 54 | 17 |
| `FloatLiteralConvert` | 27 | 14 |
| `Div` | 10 | 6 |
| `Neg` | 28 | 5 |
| `DataToStr` | 8 | 5 |
| `Sub` | 22 | 4 |
| `TargetGetField` | 6 | 4 |
| `BitXor` | 6 | 3 |
| `FloorDiv` | 125 | 2 |
| `IntToFloatLiteral` | 8 | 2 |
| `BitOr` | 7 | 2 |
| `Shl` | 5 | 2 |
| `SimdCmpEq` | 5 | 2 |
| `SimdCmpLt` | 12 | 1 |
| `SimdCmpLe` | 4 | 1 |
| `SimdReduceAnd` | 4 | 1 |
| `Mod` | 2 | 1 |
| `Shr` | 2 | 1 |
| `StringConcat` | 2 | 1 |

### Constants

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `Param` | 102385 | 2081 |
| `Value(KgenString)` | 25442 | 2081 |
| `Bool` | 11595 | 2081 |
| `Int` | 36032 | 1990 |
| `Value(Simd)` | 29874 | 1282 |
| `Str` | 15974 | 1254 |
| `IntLiteral` | 3315 | 1152 |
| `Value(MlirAttr)` | 13775 | 1098 |
| `Value(Index)` | 1012 | 517 |
| `Float` | 893 | 314 |
| `Value(Struct)` | 636 | 231 |
| `None` | 414 | 229 |
| `UninitMem` | 638 | 225 |
| `FloatLiteral` | 171 | 74 |
| `Value(UInt)` | 73 | 32 |
| `Function` | 51 | 19 |
| `FunctionInstance` | 41 | 14 |
| `Value(Bool)` | 76 | 13 |
| `Value(Int)` | 2 | 1 |

### Declarations

The table counts a program's own bodies and declarations. R3048 covers
bodies and function declarations, R3077 structs, and R3078 traits. A
program's text also holds its imported package's declarations, which cross
by reference (§Module and functions).

| Kind | Occurrences | Fixtures |
|---|---:|---:|
| `body` | 16101 | 2085 |
| `function` | 4321 | 2085 |
| `body: module initializer` | 2085 | 2085 |
| `method` | 5911 | 1184 |
| `function (generic)` | 3183 | 1020 |
| `struct` | 1386 | 877 |
| `method (generic)` | 2686 | 868 |
| `struct (generic)` | 1213 | 751 |
| `trait` | 172 | 130 |

## Parameter attribute

R3046 landed the attribute as one class, `kgen.param_expr`. R3587 (W7.22) made
it an interface over a class per kind
(`crates/mojito-dialect/src/kgen/attr_interfaces.rs`):

1. **A class per kind behind one interface.** A parameter expression is a
   Pliron attribute that implements `ParameterAttr`, upstream's interface of
   the same name. `ParamKey`, Pliron 0.20.0's `Uniqued<AttrObj>`, is the handle
   of any of them, since Pliron attributes are boxed values, not uniqued as
   MLIR's are. Children are keys, so equal subexpressions share one attribute.
   - An op's dictionary holds the class's attribute, and `ParamKey::held` reads
     it as a handle.
   - The leaves have their classes: `kgen.param_decl_ref`
     (`#kgen.param.decl.ref`), `kgen.param_index_ref`
     (`#kgen.param.index.ref`), `kgen.unknown`, and the gap `mojito.hole`
     (R3796), an unknown with a token that keeps it equal to no other.
   - The expressions over a parameter list have theirs (R3786):
     `kgen.param_list` (`#kgen.param_list`), `kgen.param_list_size`,
     `kgen.param_list_get`, `kgen.param_list_tabulate`, and
     `kgen.param_list_concat`. The gaps `mojito.param_list_satisfies`,
     `mojito.param_list_contains`, and `mojito.param_list_index_of` ask of a
     pack's types what upstream's library computes (R3797).
   - An operator is `kgen.param_expr` (`#kgen.param.expr`, R3787): an opcode, its
     operands, and its type. An application is its opcode `apply`, and its first
     operand is the callee's symbol, typed as a generator with no parameters
     over the function applied. `kgen.param_identical` is
     `ParamIdenticalAttr`.
   - An operation upstream has a class for is that class (R3788):
     `kgen.cast_to_builtin`, `kgen.cast_from_builtin`, `kgen.simd_splat`,
     `interp.store_to_mem`, and in `pop` `string_size`, `string_concat`,
     `dtype_to_ui8`, `dtype_from_ui8`, `float_literal_isa`, `cast`,
     `int_literal_convert`, `float_literal_convert`, `simd_reduce_and`,
     `simd_reduce_or`, and `variadic_to_array`. So are the operators over
     literals, a negation, and a difference (R3802): `int_literal_bin`,
     `int_literal_cmp`, `float_literal_bin`, `float_literal_cmp`,
     `int_to_float_literal`, `float_to_int_literal`, `simd_neg`, and `simd_sub`.
     An exclusive-or over `Bool`s is the opcode `xor`, and a comparison of two
     storages' lanes `eq`, `lt`, or `le`, its `!=` the `xor` of an `eq` with
     `true` (R3803). A `//`, `%`, or `**` over a `SIMD` value is the `apply` of
     its dunder (R3804), so `floor_div_s` and `mod` are over an `index` or a
     storage alone.
   - A type that names a parameter is `kgen.type`, a struct value
     `lit.struct`, a field's read `lit.struct_extract`, a partial binding
     `kgen.bind_params`, a conformance `kgen.type_conforms_to_trait`, and each
     reflection query the class upstream has for it (R3789). A triviality and
     an unqualified type name have none upstream, so theirs are
     `mojito.type_is_trivial` and `mojito.unqualified_type_name`.
   - A type's member is `kgen.get_witness<type, trait, "member"> : TYPE`, the
     class a `kgen.call_param`'s callee is too, its subject a parameter and its
     trait part of its identity (R3808).
   - An origin is a class of its own kind (R3790, §Origin attributes).
   - Every other kind, a constant, is a `PayloadNode` variant in one
     class, `mojito.param`, whose documentation names the class it stands for.
     What an aggregate holds is a constant attribute of its own (R3791).
     What hands a constant over hands this attribute (R3847, R3850). An `i1` or
     `ui8` constant is Pliron's `builtin.integer`, and an `index` one
     `mojito.integer` (R3848). Any other constant of lanes is `kgen.simd<1, 2 : TYPE>`,
     upstream's `#kgen.simd`, typed by the library's `SIMD` and `Bool` too (R3849).
     A literal, a string, a dtype, `None`, a target, and a deferred attribute have
     their classes too, such as `pop.int_literal<3>` (R3793), and a library literal
     is a struct of no field whose type holds its number.
     R3794 and R3795 give each other kind its class.
   - `CloneIntoContext`, `StableHash`, `Printable`, and `Parsable` are
     Pliron derives; nothing is hand-cloned as A1's `clone_param` was.
2. **Identity is finer than `ParamExpr` equality.** A struct value's
   spelling, a binder's name, and a hole's token are all kept, so the MIR text round trip (decision 6) keeps its bytes. Two
   struct values equal by their fields but spelled apart are two keys.
3. **Types cross as their own Pliron types** (§Types mapping, §Callable
   types). Nothing in the dialect encodes a `Ty`; binding owners cross as
   the origin attribute's `Local(owner)`, as MIR text spells them
   (`$v<n>`).
4. **The attribute is typed** (`TypedAttrInterface`), as upstream's
   expression attribute is: the payload holds its node's `MetaTy` as one
   `TypeHandle`. `MetaTy::value` spells each meta-type one way, so each is
   one type: `Type` (a value of `!kgen.type` or of a trait type too) is
   `kgen.type`, `ParamList(m)` (a raw `KGENParamList[T]` value too) is
   `kgen.param_list`, a value domain is its own type, and the aggregates
   are `mojito` gap types (R3074). Import refuses a `Value` spelling that
   `MetaTy::value` would respell (`MetaTy::is_canonical`); the corpus holds
   none (R3067).
5. **Export rebuilds raw.** `ParamContext::decode` is upstream's builder
   for its generated parser beside the canonicalizing one: it builds the
   node as written, so nothing folds (A1 finding 7). An operator node must
   be a fixed point of `kgen::param::operator::rebuild`; export refuses one
   that is not rather than give it another identity.
6. **Origins are `lit` origin attributes** (§Origin attributes), each a
   `ParamKey` as any other parameter is.
7. **A generator constant's type is built over its value's own
   parameters**, not re-owned as `Ty::generator` owns them, so the binders
   its body names come back exactly.

`dialect_census --params` round-trips every parameter expression the census
visits, comparing the export by `==`, by display, and by its re-imported
key. On 2026-12-11 all 2,162,802 root expressions of the 2085 counted
fixtures came back exact, with no refusal: every root kind the corpus holds
and every `ParamOp` it uses, the `rebuild` fixed point included. The
crate's unit tests cover the rest: every `ParamKind` and `CtValue` form,
key sharing, a cross-context clone, and print and parse.

## Types mapping

The Rust types this section maps from are deleted (R3586, 2026-12-29), and the
right-hand forms are the only ones. The table keeps the correspondence.

R3047 landed the types (`crates/mojito-dialect/src/types.rs`, with the
`kgen`, `lit`, `pop`, and `mojito` type modules). `import_type` maps a
`TyKind` to the type below and `export_type` maps it back, rebuilding each
node raw through `Ty::new`, so nothing folds.

| `TyKind` | Pliron type | Upstream (TableGen) | Payload |
|---|---|---|---|
| `Struct` | `lit.struct` | `LIT_StructType` | symbol, `Vec<PayloadTyArg>` (types, value keys, origin keys with their kind) |
| `KgenSimd`, `KgenAddressSimd` | `kgen.simd` | `KGEN_SIMDType` | width slot `Known(i64) \| Expr(key)`; dtype slot `Known(dtype) \| Address \| Expr(key)` |
| `KgenPointer` | `kgen.pointer` | `PointerType` | element, address-space slot `Known(u32) \| Expr(key)` |
| `Ref` | `lit.ref` | `LIT_RefType` | referent, origin key (as mutable as the reference), address-space slot |
| `LitRefPack` | `lit.ref_pack` | `LIT_RefPackType` | elements, origin key |
| `Param`, `SelfType`, `Assoc`, `Dependent` | `kgen.param` | `KGEN_ParamType` | `ParamTypeBody`: `Binder` (binder, bounds, callable bound, trait binder), `SelfType`, `Assoc` (base, name, arguments), `Expr(key)` |
| `PopArray` | `pop.array` | `POP_ArrayType` | size slot `Known(u64) \| Expr(key)`, element |
| `Tuple` | `kgen.struct` | `KGEN_StructType` | elements, as upstream's `Tuple` stores them |
| `Variant` | `kgen.variant` | `KGEN_VariantType` | alternatives |
| `ParamList` | `kgen.param_list` | `KGEN_ParamListType` | element |
| `Trait` | `lit.trait` | `LIT_TraitType` | trait symbols |
| `AnyTrait`, `AnyStruct` | `lit.meta` | `LIT_MetaType` | `lit.meta<lit.trait<…>>` for a trait's; any other type for a struct's (an `AnyStruct` of a `Trait` is refused) |
| `LitOrigin`, `LitOriginSet` | `lit.origin`, `lit.origin_set` | `LIT_OriginType`, `LIT_OriginSetType` | mutability slot `Known(bool) \| Expr(key)`; none |
| `I1`, `Ui8` | `builtin.integer` | MLIR's `i1`, `ui8` | Pliron's `IntegerType` |
| `None`, `Never`, `KgenString`, `KgenDtype`, `KgenDeferred`, `KgenTarget`, `TypeType` | `kgen.none`, `kgen.never`, `kgen.string`, `kgen.dtype`, `kgen.deferred`, `kgen.target`, `kgen.type` | the `KGEN_*Type` of each | none |
| `PopIntLiteral`, `PopFloatLiteral` | `pop.int_literal`, `pop.float_literal` | `POP_IntLiteralType`, `POP_FloatLiteralType` | none |
| `RuntimePack`, `VariadicPack`, `ComptimeList`, `Infer` | `mojito.runtime_pack`, `mojito.variadic_pack`, `mojito.comptime_list`, `mojito.infer` | gaps (§Gaps) | elements, element, element, none |
| `Index` | `mojito.index` | MLIR's `index` | none; a gap (§Gaps) until a Pliron release carries `builtin.index` (R3109). Its constant is `mojito.integer` |
| `Func` | `kgen.func` | `KGEN_FuncType` | values, `FnMetadata`, `PogList` (§Callable types) |
| `Generator` | `kgen.generator` | `KGEN_GeneratorType` (`KGEN_FuncTypeGeneratorType` over a `kgen.func`) | input types, body, `PogList`, `DeclExtra` per declaration (§Callable types) |

Notes:

- **A Pliron type's name is an identifier**, so an upstream mnemonic's
  inner `.` is spelled `_`: `!lit.origin.set` is `lit.origin_set` and
  `!lit.ref.pack` is `lit.ref_pack`.
- **`!kgen.scalar<dt>` is no type of its own.** It is `KGENTypes.td`'s
  width-one `ConfinedType` alias of `!kgen.simd<1, dt>`, so `KgenSimd` maps
  to `kgen.simd` at every width.
- **One `kgen.param` for four kinds.** Upstream has one
  `!kgen.param<TypedAttr>`, a type a parameter expression gives: a decl
  ref for a binder or `Self`, a witness lookup for an associated type, any
  type-valued expression for a dependent one. A binder keeps its trait
  bounds, which Mojito's decl-ref meta-type (`MetaTy::Type`) does not
  carry as upstream's `!lit.trait<…>` does.
- **Identity is exact.** Each type holds every field its kind holds, and
  its slots are expression keys, so a binder's and a construction's
  spellings are kept: two binders equal by `ParamRef` but spelled apart are
  two types.

`dialect_census --types` round-trips every root type the census visits
(each type site, type argument, variant alternative, and value
parameter's type), comparing the export by `==`, by display, by its
re-imported handle, and by its encoding's bytes. On 2026-12-11 all
1,426,057 root types of the 2085 counted fixtures came back exact, with no
refusal, and `--params` still round-trips all 2,162,802 root expressions.
With `Index` on `builtin.index` (R3066), the rerun the same day gave the
same totals, its 11,134 `Index` roots in 1434 fixtures among them.
The crate's unit tests cover every `TyKind`, each slot known and symbolic,
and print and parse into a fresh context.

## Callable types

R3065 landed the callable types (`crates/mojito-dialect/src/kgen/func.rs`,
with `kgen/pog.rs` and `lit/signature.rs`), deleting the interim
`mojito.mir_ty` carrier. Each is upstream's KGEN type (`KGENTypes.td`,
`KGENAttrs.td`, `LITAttrs.td`), with a documented Mojito half wherever MIR
keeps more than upstream's slots.

**`Func` is `!kgen.func<values, metadata, argListAttrs>`.**

| Upstream slot | Mojito payload | From `FuncTy` |
|---|---|---|
| `FunctionType values` | `builtin.function` | the inputs in call order (`FuncTy::call_layout`: regular arguments, the positional collector at `keyword_only`, or after every regular argument when none is keyword-only, the keyword collector), then the implicit `__error__` input for a typed `raises`, then a declaration's implicit `byref_result` input; one result, `ret`, `None` for a `byref_result` declaration |
| `FnMetadataAttr` `argConventions` | `PayloadConvention` per input | `conventions`: unspelled as `Unspelled` (R3174), a keyword collector's as `Unspelled` too, a positional collector's its `variadic_convention`, `var` as `owned_in_mem`, `deinit` as `deinit_mem`, `out` as `byref_result`; `byref_error` for `__error__` |
| `FnMetadataAttr` `fnEffects` | `FnEffects { throws, refresult }` | `raises`; `returns_reference` |
| `FnMetadataAttr` `metadata` | `#lit.fn_origin_metadata`, `FnOriginMetadata` | `implicit_origins` as `numImplicitOriginDecls`; `environment` as the captures (R3177) |
| `PogListAttr argListAttrs` | `PogList`, one `PogMetadata` per input | `names`; passing kind `pos` before `positional_only`, `kw` from `keyword_only`, `pos_or_kw` otherwise, `implicit` for `__error__` and a declaration's `byref_result` (named `self`); `pos_vararg`/`kw_vararg` on the collectors; default `Declared` where `required` is false and `defaults` names the function that declares it, with what that function is applied to, `Elided` where it names none, and an unnamed collector (R3176) |

**A `Generator` is
`!kgen.generator<inputParamTypes, body, paramListAttrs>`.** A generic
function's body is its `kgen.func` (upstream's `FuncTypeGeneratorType`) and
any other generator's is its result's type. A generator that yields a
function type is over a generator of no parameters over the `kgen.func`, as
upstream's is, so the two are different types.
Each `ParamDecl` gives:

- an input type: a value binder's declared type, a type binder's
  `!lit.trait<bounds>`, and an origin binder's `!lit.origin<m>` (a `Bool`
  binder's `mut` as the key of its read) or
  `!lit.origin.set`;
- a pog: its name; passing kind `inferred` for an infer-only binder, `kw`
  for a keyword-only one, `pos_or_kw` otherwise; `pack_vararg` for a type
  pack, `pos_vararg` for a value pack; its default (a type, a value key,
  or a uniqued callable default);
- a `DeclExtra`, the Mojito half (R3071): the binder's owner and slot, a
  type binder's trait binder and callable contract, and an origin
  binder's `lit` and `mlir_origin`, the binder of the raw origin it is made of.

Its `where` clauses are the list's body constraints, each a uniqued
`ConstraintPayload` with its declaration's index (R3072).

Import refuses each shape export would not give back, by name: a
signature whose per-argument lists differ in length, a `/` before no
argument or past the last, a `*` after the last argument, an argument both
positional-only and keyword-only, an error type without `raises`, a
declaration both infer-only and keyword-only, and one with both a value and a
callable default.

On 2026-12-11 `dialect_census --params --types` over the 2085 counted
fixtures gave the same totals as before: all 1,426,057 root types came back
exact by `==`, display, re-imported handle, and encoding bytes, among them
276 `Func` roots in 58 fixtures, 51 generic functions' in 18, and 13 other
generators in 1 (`assets/ok/generator_runtime_value.mojo`), and all 2,162,802 root
expressions. None hit a refusal. The crate's unit tests cover the shapes the
corpus does not spell: every convention, both markers with both
collectors, a typed `raises`, each contract origin form, transfers, every
declaration kind with every field, every constraint and callable default
form, and each refusal.

## Origin attributes

R3064 landed the `lit` origin attributes
as one payload, and R3790 gave each kind the class upstream has
(`crates/mojito-dialect/src/lit/origin_attrs.rs`), or one of the `mojito`
dialect's where upstream has none (`mojito/origin.rs`). An origin is a
`ParamKey`, uniqued as every parameter is, so equal sub-origins share one node,
and each class holds its `!lit.origin<m>` type (R3819) and has a verifier
(`LITAttrs.td`, `proposals/origin-design.md`). The first column is the form the
MIR text gave each.

| MIR origin | Class | Upstream |
|---|---|---|
| `Param(id)` | `ParamDeclRefAttr` | `#kgen.param.decl.ref` |
| `SelfParam` | `SelfOriginAttr` | `#kgen.param.decl.ref<"self">` |
| `Place { root, path }` | `LocalOriginAttr(owner)` under one projection per step | `#kgen.param.decl.ref` to the local, under its projections |
| `Of(id)` | `OriginOfAttr` | no attribute: compared apart from `o` only in an abstract associated application |
| `Static` | `OriginFieldAttr` of `StaticOriginAttr`, `"__constants__"` | `#lit.origin.field<#lit.static.origin, "__constants__">` (`StaticConstantOrigin`) |
| `Projected(base, path)` | one projection per step over `base` | as for a place |
| `OriginSeg::Field` | `OriginFieldAttr` | `#lit.origin.field<base, "name">` |
| `OriginSeg::Element` | `OriginElementAttr` (index `Known`, `Expr(key)`, or contract `Binder`) | `#lit.origin.element<base, index>` |
| `OriginSeg::Interior` | `InteriorOriginAttr` (tag likewise) | `#lit.interior.origin<base, userName>` |
| `OriginSeg::Subtree` | `OriginSubtreeAttr` | `#lit.origin.subtree<base>` |
| `OriginSeg::AnyIndex` | `AnyIndexOriginAttr` | no attribute: an index outside the origin's identity |
| `Union(members)` | `OriginUnionAttr` | `#lit.origin.union<…>` |
| `Untracked { mutable }` | `OriginUnionAttr` of nothing | `#lit.origin.union<> : !lit.origin<m>` (`UntrackedOrigin`) |
| `Implicit { depth, index }` | `ImplicitOriginRefAttr` | `#lit.implicit.origin.ref<depth, index>` |
| `UnsafeAny { mutable }` | `AnyOriginAttr` | `#lit.any.origin : !lit.origin<m>` |
| `MutCast(o, m)` | `OriginMutCastAttr(o)` | `#lit.origin.mutcast<o> : !lit.origin<m>` |
| `Unbound` | `UnknownAttr` | `#kgen.unknown` |

Notes:

- **A reference's mutability is its origin's type.** `lit.ref` and
  `lit.ref_pack` hold an origin key alone, whose type is
  `!lit.origin<m>`: `Immutable` and `Mutable` are `Known`, and a `Bool`
  binder's `mut` is the key of its read
  (`Mutability::mut_argument`). Export refuses a symbolic type reading no
  binder.
- **Every node is typed** (R3819), as upstream's origin attributes are, and
  prints as `node : type`. A projection has its base's type, a union the `and`
  of its members', and a cast, an untracked origin, and an unsafe-any one the
  type they are written at. A union casts each member to its own type, and a
  reference at another mutability than its place holds a cast of the place.
  So does an origin argument at another type than its parameter has at the
  arguments beside it. One a set parameter takes is an `OriginSetAttr`, which holds
  each origin without its cast, sorted by mutability and then by value.
- **A verifier refuses what no constructor builds** (R3790): a type that is not
  the one the class's rule gives, a projection of a union, a cast, a subtree, an `origin_of`, an
  untracked, an unsafe-any, or an unbound origin, static storage under any field
  but `__constants__`, and a union or set out of its order
  (`tests/dialect_verifier/lit`, `tests/dialect_verifier/mojito`).

`dialect_census --params --types` round-trips every origin these reach.
On 2026-12-11 all 2,162,802 root expressions and 1,426,057 root types of
the 2085 counted fixtures came back exact, with no refusal, including the
corpus's 4 `ParamKind::Origin` nodes
(`assets/ok/generator_binds_origin_binder.mojo`). The crate's unit tests
cover every `Origin` form, each projection operand, references at each
permission through print and parse, key sharing, and the refusals.

## Module and functions

R3048 landed the program round trip (`crates/mojito-dialect`:
`import`, `export`, `round_trip`, `kgen::ops`, `kgen::decl`, `hlcf`,
`location`, `inventory`).

- **The module** is Pliron's `builtin.module @main`, its generators in
  MIR's `functions` order. A program importing a package names it
  (`dependencies = kgen.link_dependencies<[std]>`), and export
  reattaches the caller's `ImportedDeclarations` for that name, so the
  3.4 MB of std declarations `disassemble` writes never enter the module.
  Export rebuilds `collectors` as linking does.
- **A body is a `kgen.generator`.** Its `funcTypeGenerator` is the
  declaration's signature, its `functionType` the entry block's
  `builtin.function` (entry registers' types to the result), and its
  `inlineLevel` upstream's `i32` level. The one block's arguments are the
  entry registers, given the names `r<N>`: a register's identity is its
  value's given name, which `IGNORE_LOC_NAMES` ignores with the
  locations, so no identity rides in a location as A1's did. A body MIR
  declares no function for (the module initializer) carries a signature
  built from its own parameters and no `mojito.fn_decl`.
- **A declaration** rides on its body's generator; one with no body is a
  `kgen.extern_generator` (upstream's `kgen.extern.generator`; Pliron's
  op names are identifiers). Its signature is upstream's: a
  `!kgen.generator` of `param_decls` over the `!kgen.func` of its
  arguments, a method's receiver the first input `self:
  kgen.param<Self>`, an initializer's `out self` its result (the
  `!kgen.func`'s one result when register-passable, else a last implicit
  `byref_result` input named `self` and typed by the struct, the result
  `None`, R3178), each `ref` argument its `!lit.ref<T, o>` type (a
  `ref` receiver's `!lit.ref<kgen.param<Self>, o>`, R3069), each `mut` one
  and each memory-only `read` one its `!lit.ref<T, *[0,k]>` over an implicit
  origin of the signature (`ImplicitOriginRefAttr`), from which a call
  reads whether the argument passes by address, whether it writes, and its
  handle's mutability, each
  default its pog's, each collector's convention
  its input's, a `ref` result its `!lit.ref<T, o>` under the effects'
  `refresult` (`returns_reference`), and a
  member's `where` clauses function-level body constraints
  (`ConstraintOwner::Function`). Export derives `required` (no default)
  and `variadic_index` (the
  `keyword_only` a positional collector always sets, the parameter count
  when it trails every parameter); import refuses a declaration breaking
  any of them.
- **A concrete body is a `kgen.func`** (R3184), upstream's op for what
  `ElaborateGenerators` leaves, in the shadow of the program
  the native lowerings read: the concrete program after `lower_memory`
  (`import::import_concrete_program`, `round_trip::round_trip_concrete`).
  It carries `sym_name`, `mojito_symbol`, `inlineLevel`, and a
  `funcTypeGenerator` built as upstream's elaborator builds an
  instance's (`Elaborator.cpp`, `FuncType::get(generatorOp
  .getFunctionType(), conventions, effects)`): a `!kgen.generator` of no
  input parameters over a `!kgen.func` whose values are the entry
  block's form (the entry registers' lowered types to the result), whose
  conventions and effects are the declaration's, and whose argument list
  and origin metadata are empty (`kgen::ops::concrete_signature`). A
  concrete body's entry types are not its declaration's (a receiver is
  `kgen.param<Self>` there and a `!kgen.pointer` at the entry), so the
  source signature rides beside it as the `mojito_declaration` gap. A
  body holding its own error slot drops the declared `byref_error`
  convention, R3148's gap. Its verifier is upstream's `FuncOp::verify`:
  the block's arguments are the values' inputs, one by one, and the
  conventions number them. The concrete program imports no package and
  declares no bodiless function, so import refuses either by name, and a
  form no op holds is refused as `` `unsupported` has no dialect op in
  a concrete body``. Export recomputes the signature from the exported
  declaration and the entry and refuses a `kgen.func` whose signature
  differs. A module holds generators or `kgen.func`s, never both;
  no generator outliving elaboration is the lowering pipeline's legality
  rule (`docs/notes/dialect-lowering.md`, decision 2).
- **`hlcf.return`** takes MIR's one optional value and sits beneath a
  generator or a `kgen.func`. Its operand's type is not compared with the generator's
  result, as MIR compares the two by `types_compatible`.
- **Locations.** A span is `fused<#mojito.span<start, end,
  origin>>["path": line L, column C]`, the line and byte column placed by
  `CompiledProgram::source_point` (`0:0` when no text holds the span).
  Export reads the offsets, origin, and path, never the line. A span's
  `SyntaxId` is not carried: the text never writes it. An op's location
  fuses its own (`MirOp::loc`, unknown when it has none) and then one
  span per result (`location::op_location`, read back by `op_spans`), so
  an op that defines nothing, a `pop.store` or a fence, keeps its own.
  An inlined op's own location is upstream's
  `callsite("callee"(span) at caller)`, the inlined function naming the
  inner frame and the caller itself such a chain when the call was
  inlined too (`location::own_location`).
- **The registry** is two exhaustive matches, `instruction_family` and
  `terminator_family`, so a new MIR form does not compile until it is
  placed. A form without an op is refused naming its entry (`` `const`
  has no dialect op until R3053``), and a form `elaborated_mir`'s own bodies
  never hold as such. Since R3264 a subscript naming its accessor
  (`index.multi`, `index.multi_set`, `index.get` with a call) is refused
  as `Family::Rewritten`: MIR lowering names it as its accessor's call
  before it verifies. Since R3265 the reference, reference-pack,
  keep-alive, and loan forms have ops too, and since R3365 `scalar.cast`
  has the `mojito.scalar_truth` gap, and since R3266 the destruction and
  ownership markers, `pointer.take`, and `pointer.destroy` have ops,
  leaving `place.store_ref` and `unsupported` refused as never in
  `lit_lowered_mir`'s own bodies. It found MIR's `INSTRUCTION_MNEMONICS` missing
  `builtin.cast`, `pointer.bitcast`, and `select`, which it now lists.
- **Refusals before text.** Import refuses an invariant error, a
  slot-form body (`lower-memory`'s input) but through
  `import_parametric_program` (R3264), unbound calls or uncleaned splices, an operand no
  instruction defines, a register count other than one past the
  highest register the body names, and a type or span of a register no
  value defines (R3121).

On 2026-12-11, `dialect_census --decls --round-trip` over the 2085 counted
fixtures round-tripped all 16,101 own function declarations exactly (by
`Debug` text) and all 18,186 body headers (each body with its block
emptied to a bare `return`, with its declaration, compared field by field,
spans and register types included). The whole-program round trip passes
on `benchmarks/compile/empty.mojo` and
`assets/ok/origin_delegated_call_with_arguments.mojo`; every other fixture
is refused by name: 1320 on a struct declaration (R3077), 7 on a trait
declaration (R3078), and the rest on their first instruction's family
(612 on `const`, R3053). `tests/dialect_test.rs` pins the two green inputs
and a refusal.

## Struct declarations

R3077 landed the struct declaration (`crates/mojito-dialect`:
`lit::structs`, `kgen::conformance`). The module holds one
`lit.struct_decl` per own declaration, in `structs` order, before the
generators.

| Op | Upstream | Holds |
|---|---|---|
| `lit.struct_decl` | `LIT_StructDeclOp` | `sym_name` (legalized) and `mojito_symbol`; `params`, the parameter declarations as a `!kgen.generator` over `kgen.none`; `canonicalTrait`, the `!lit.trait` of the declared conformances in order; `convention` (`lit.type_convention<RegisterPassable>` or `<MemoryOnly>`); `transparentWrapper`; `linearTypeErrorMsg`, the explicit-destroy message; `mojito_struct_decl` |
| `lit.struct_field` | `LIT_StructFieldOp` | `name`, `type` |
| `lit.alias_decl` | `LIT_AliasDeclOp` | `paramDecl` (`#kgen.param_decl`, the member's spelling and meta-type) and `value`: a type for an associated type, a parameter expression for an associated value |
| `kgen.conformance` | `KGEN_ConformanceOp` | `traitSymbol`, and `constraint` when MIR synthesized an answer for the trait; its body the witnesses |
| `kgen.witness` | `KGEN_WitnessOp` | `mojito_symbol`, the requirement's dispatch symbol, and `value`, the member's symbol |

The body holds the fields in order, then the associated types and values
(each sorted by member), then one table per synthesized answer in its
order (`LIFECYCLE_TRAITS`'), holding its trait's witness table, then one
per remaining witness table. Export sorts the witness tables by trait,
as the checker does. Import refuses a declaration answering a trait
twice, with unsorted witness tables, or with an empty witness table for
a trait it answers, since export would not give any back; none occurs
in the corpus. Each op verifies its parent and slots, with a refused case
of each rule, `tests/dialect_verifier/lit/{struct_decl,struct_field,alias_decl}_*`
and `tests/dialect_verifier/kgen/{conformance,witness}_*`.

On 2026-12-11, `dialect_census --decls --round-trip` round-tripped all
2,599 own struct declarations of the 2085 counted fixtures exactly (1386
in 877 fixtures without parameters, 1213 in 751 generic), each a
one-struct module compared by disassembled text, which sorts the maps.
The whole-program round trip now refuses no fixture on a struct; R3078
then removed the trait refusal (§Trait declarations). `tests/dialect_test.rs`
pins two fixtures' struct declarations through `Compiler`.

## Trait declarations

R3078 landed the trait declaration (`crates/mojito-dialect`:
`lit::traits`). The module holds one `lit.trait_decl` per own
declaration, in `traits` order, before the struct declarations.

| Op | Upstream | Holds |
|---|---|---|
| `lit.trait_decl` | `LIT_TraitDeclOp` | `sym_name` (legalized) and `mojito_symbol`; `params`, the one `_Self` binder as a `!kgen.generator` over `kgen.none`; `immediateParents`, the `#kgen.trait_symbols` of `refines`; `linearTypeErrorMsg`, on a trait that does not refine `Deinitable`, with `mojito.trait_decl`, the declaring module its symbol is ordered by; its body the requirements |
| `lit.fn` | `LIT_FnOp` | `sym_name` (legalized) and `mojito_symbol`, the dispatch symbol; `sourceName`, the requirement's name; `funcTypeGenerator`, `functionType`, and `inlineLevel` as a generator's; `mojito_trait_fn`, the arity; its body one block taking the `functionType`'s inputs and ending in `hlcf.unreachable` |

A requirement's signature is the one `kgen::decl` builds for a method
declaration with the requirement's parameters, conventions, defaults,
collectors, and own parameters, its receiver the first input. Overloads
share a source name, so the symbol is the dispatch symbol, as upstream
mangles overloaded `lit.fn` symbols. A parameter a call may leave out
whose value the requirement does not hold (a defaulted requirement's,
whose member function declares it) is an elided pog default, which
`kgen::decl` now reads back for any declaration. Export refuses a
`lit.fn` whose signature raises, returns a reference, or carries a `where`
clause or an inline level, none of which a requirement keeps, and the
symbol uses, which read each declaration so, refuse it first. Each op
verifies its parent and slots, with a refused case of each rule,
`tests/dialect_verifier/lit/{trait_decl,fn}_*`.

On 2026-12-11, `dialect_census --decls --round-trip` round-tripped all
172 own trait declarations of the 2085 counted fixtures exactly, each a
one-trait module compared by disassembled text, with every function
declaration and body header still exact. No program is refused on a
trait; every refusal is now an instruction family's (1221 on `const`,
R3053). `tests/dialect_test.rs` pins two fixtures' trait declarations
through `Compiler`.

## Region ops

R3049 landed MIR's structured regions (`crates/mojito-dialect`:
`hlcf::interfaces`, `hlcf::ops`, `lit::ops`, `kgen::constant`, and the
recursive walkers in `import` and `export`). Every op name is an
identifier after the dialect, so an upstream mnemonic's inner `.` is `_`.
The lowering through the dialects turns them into LLVM blocks and
branches in `lower-control-flow` (`mojito-pliron`'s
`kgen_to_llvm::lower_control_flow`, R3190), over upstream's control-flow
tree analysis (`hlcf::control_flow_tree`).

| Op | Upstream | MIR | Regions, in index order | Attributes |
|---|---|---|---|---|
| `hlcf.if` | `HLCF_IfOp` | `if` | 0 `then`, 1 `else`, then per elif its condition and its `then` | — |
| `hlcf.loop` | `HLCF_LoopOp` | `loop` | 0 `body` | `label` |
| `hlcf.match` | `HLCF_MatchOp` | `match` | 0 `else`, then each case | — |
| `hlcf.comptime_if` | `HLCF_ComptimeIfOp` | `comptime.if` | each arm, then `else` | `conds` (parameter expressions) |
| `hlcf.comptime_for` | `HLCF_ComptimeForOp` | `comptime.for` | 0 `body`, 1 `else` | `initial`, `hasNext`, `getNextIter`, `paramDecl` (`kgen.param_decl`), `mojito_next_value` |
| `lit.try` | `LIT_TryOp` | `try` | 0 `try`, 1 `else`, 2 `finally`, then each `except` | `label` (`try<N>`), `mojito_try_error_slots` |
| `hlcf.yield`, `hlcf.if_elifcond_yield`, `hlcf.break`, `hlcf.continue`, `hlcf.match_next`, `hlcf.match_complete`, `hlcf.comptime_yield`, `hlcf.comptime_for_break`, `hlcf.comptime_for_continue`, `hlcf.unreachable` | the `HLCF_` terminators | the terminators of the same names | — | `label` on `break` and `continue` |
| `lit.try_yield`, `lit.try_raise`, `lit.error_return` | the `LIT_` terminators | `try.yield`, `try.raise`, `error_return` | — | `label` and `handlerIndex` on `try_raise` |

- **Interfaces.** Upstream gives hlcf its own control-flow interfaces
  rather than MLIR's `RegionBranchOpInterface`, whose edges must leave a
  region of the op itself: three quarters of the corpus's `break`s, nearly
  every `match.next` and `try.raise`, and every compile-time loop exit
  leave more than one region. `ControlFlowNode` and
  `ControlFlowTerminator` are ports of `HLCFInterfaces.td`, and
  `verify_control_flow` of `verifyControlFlow`: run from `kgen.generator`'s
  `FunctionLikeInterface` (upstream's `KGEN::FunctionLike`), it walks the
  tree with a scope stack, resolves each terminator to its nearest node
  for which `is_parent_node` holds, and compares the types along each edge
  as `verifyTypesAlongEdge` compares the types `LowerLIT` leaves: by
  identity once their origins are erased (`alike_along_edge`), since MIR's
  types keep the origins upstream's lowered types do not hold (R3096).
  `canonicalize` holds a fold at an edge by the same rule.
  `ReturnLikeInterface` is MLIR's
  `ReturnLike`. Every region op has single-block regions
  (`SingleBlockRegionInterface`, upstream's `SizedRegion<1>`), and every
  terminator `IsTerminatorInterface`. No region op declares `SideEffects`
  or `BlockArgRemoval`, so Pliron's DCE keeps each op and its region
  arguments.
- **Values.** A region op's results and its regions' arguments are the
  registers MIR lists, named `r<N>` as entry registers are, typed from
  `reg_types` (a register without a type is refused by name). A region
  op's location fuses its own and one span per result, and a region
  block's one per argument; a terminator's is unknown.
- **Labels.** `inlined_cf_scope` and `param_for_outer` are upstream's;
  a numbered source loop is `loop<N>` (R3080). A `try` is
  `LowerSemanticCF`'s `try<N>`.
- **`lit.try`'s shape is upstream's.** A MIR `try` without an `else`
  crosses with upstream's stub `else`, a `lit.try_yield` of its own
  arguments, typed as the results; export reads that stub back as no
  `else`, and import refuses a MIR `else` that only passes its arguments
  on, which the corpus never spells. A MIR `try`'s `finally` crosses
  as the `finally` region, which `lower-semantic-cf` copies and leaves
  one `hlcf.unreachable` block, as `LowerSemanticCF` does; a `try`
  without one crosses with that block.
- **Compile-time conditions.** A closed `Const::Bool` crosses as
  upstream's `#kgen.simd<b> : !kgen.scalar<bool>` (a constant node of that
  type), and a symbolic `Const::Param` as its own expression, typed `Bool`
  (R3079); `kgen::constant` refuses every other kind, which no
  `comptime.if` value is. The constant ops' own values are §Constants'.
- **Verifiers.** Each op's verifier is upstream's, with MIR's structure:
  an even number of elif regions, at least one `match` case and one
  `except` region, `comptime_if` regions one more than its conditions,
  each condition typed `!kgen.scalar<bool>` (or `Bool`/`i1`, R3079),
  `comptime_for`'s operands and results equal in number and type, its
  `paramDecl` typed as `initial`, its body opening with the `hasNext` test
  and ending in `hlcf.unreachable`, and its `else` one `hlcf.unreachable`;
  `try_raise` names an enclosing `try` (`getMatchingTry`) and a handler in
  range; `try_yield` sits directly in a `lit.try`; `error_return` takes
  no operand and sits in a generator or `kgen.func` whose signature throws.
- **Where MIR's checks differ.** Edges compare types by identity once
  their origins are erased, where `verify/structure.rs` uses
  `types_compatible`; every pair the edge takes as one, MIR's check
  accepts too. A compile-time loop exit
  may cross an `hlcf.loop`, as upstream's `isParentNode` lets it.
  `hlcf.return` still sits beneath a generator with its operand unchecked
  against the result.

On 2026-12-11, `dialect_census --regions` walked every region edge of the
2085 counted fixtures as `verify/structure.rs` resolves it: 245,532 edges
carrying 105,952 value flows, every region register typed, and no
terminator without its node. Two flows differed by identity, both in
`sliced` (`compile_time_parameter_origin_binders.mojo`): the arms of its
bracket conditional were applications typed in compile-time memory and
the result the binding's place. Since R3082 none of the 105,950 flows
differs. The census now asks the verifier's own edge rule
(`alike_along_edge`). All 657
`error_return`s sit in bodies declared raising. The census also counted
43,961 non-local `break`s of 58,348, 47 `inlined_cf_scope` breaks that
skip a nearer loop, 695 `try`s without an `else`, and one raise that
reaches an outer `try` past a nearer one. No corpus fixture round-trips
whole yet, as every one holding a region op holds a call, a constant, or
an allocation first; the cases under `tests/dialect_verifier/{hlcf,lit}/`
print and read every op back and refuse each malformed shape.

## Calls

R3052 landed MIR's calls (`crates/mojito-dialect`: `kgen::call`,
`mojito::call`, and the call arms of `import` and `export`).

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `kgen.call` | `KGEN_CallOp` | `call` | `callee`, a `#kgen.func_symbol<sym, [args] : !kgen.generator<…>>` typed by the callee's declared generator; `mojito_call` |
| `kgen.call_indirect` | `KGEN_CallIndirectOp` | `call.indirect` | `mojito_call_indirect` |
| `kgen.call_param` | `KGEN_CallParamOp` | `call.param` | `callee`, a `#kgen.get_witness<type, trait, "requirement"> : !kgen.generator<…>` typed by the requirement's generator; `mojito_call_param` |
| `mojito.call_method` | none: upstream calls a `def(...)` bound's `#__CALL__#` witness through `kgen.call_param` (R3140); a generic capture-list closure's `__call__` with bracket arguments is a `kgen.call` of its member (R3155) | `call.method` | `mojito_method_call` |

- **Operands**, in order: the callee value of `kgen.call_indirect` or
  the receiver of `kgen.call_param` and `mojito.call_method`; the arguments; the error slot's
  address when the call raises, where upstream passes the callee's
  `__error__`; and the result slot's address when a `kgen.call` returns
  `None` from a callee taking a `byref_result` input, where upstream
  passes the callee's `out` argument; then the root slot of each
  captured-owner access the call records, in its order (R3366). A call's compile-time arguments are attributes alone, as
  `kgen.call`'s are: each call op refuses a `param_args` entry that holds
  a run-time register (`verify_attribute_arguments`).
- **Results.** The raise flag first when the call raises, then the
  value, as upstream's throwing call returns its "did throw" flag first
  (`emitCallControlFlow`). The error type is not carried: export reads it
  back as the slot's `!kgen.pointer` pointee.
- **`RaiseEdgeInterface`** splits the operands and checks the raise edge.
  It runs for each of the three ops.
- **`mojito.call`** holds the receiver type, the spread position, and
  the parameter arguments (name, whether a register holds the value, and
  the parameter expression). `mojito.call_indirect` holds the resolved
  symbol, the parameter declarations as a `!kgen.generator`, the
  instantiated arguments and `!kgen.func`, the spread, and the parameter
  arguments. `mojito.method_call` holds the method, the resolved symbol,
  `refresult`, the result adapter, the receiver writes and convention,
  the parameter declarations, the instantiated arguments, the spread,
  the refined bound, and the parameter arguments. `mojito.call_param`
  holds whether operand 0 is the receiver, `refresult`, the result
  adapter, the receiver writes and convention, the parameter
  declarations, the instantiated arguments, the spread, and the
  parameter arguments; its witness names the method.
- **An initializer's witness** (`T()`, `Ts[i]()`, `FT()`, `T(copy=x)`)
  is a `kgen.call_param` with no receiver, as upstream's op has no
  receiver slot: its result is the initializer's `out self`, and its
  operands are the initializer's arguments, `copy=`'s source for
  `Copyable`'s `__init__(out self, *, copy: Self)` (R3117).
- **`mojito_captures`** (`CapturesAttr`, R3366) rides on any of the
  four ops when the call records the accesses a closure it calls makes
  to the owners it captures (MIR's `capture_accesses`, which the loan
  analysis checks before `lower-memory` clears them). Each access holds
  its origin path below its root slot and whether it writes, and its
  root slot is a trailing operand, as `mojito.loans_establish` names its
  slots. Upstream has no counterpart: `CheckLifetimes` reads the
  closure's `captureOrigins`.
- **An error slot holds the callee's error** (R3517), as upstream's
  `verifyCallOp` compares the `__error__` input with the others. A call of a
  declared callee, a `def(...)` bound, or a function value is refused when
  its slot is of another type. Whether a call raises at all is not compared
  with its callee (R3537).

Each op's verifier is upstream's where upstream has one, with MIR's
structure (`crates/mojito-mir/src/mir/verify/calls.rs`), and each op
requires its gap attribute. Each rule has a refused case,
`tests/dialect_verifier/{kgen,mojito}/call_*`:

| Rule | Op | Check |
|---|---|---|
| K1 | `kgen.call` | the callee is a `kgen.func_symbol` typed by a `!kgen.generator` over a `!kgen.func` |
| K2 | `kgen.call` | the callee carries every compile-time argument its generator declares |
| K3 | `kgen.call` | no compile-time argument is the `origin_unbound` placeholder |
| K4 | module | each callee is a generator the module defines, typed by that generator's `funcTypeGenerator`, or a function its linked package declares, typed by the generator that declaration signs (`verify_symbol_uses`, MLIR's symbol-use check through the defining symbol table) |
| K5 | `kgen.call` | a nongeneric call carries no compile-time value argument |
| R1 | each | the raise flag is typed as a condition, the error slot a `!kgen.pointer` or a variable's slot holding the error type the callee declares, and the results the flag and value |
| R2 | each | a raising call's flag reaches an error region (an `hlcf.if` on it, or the block's last op), and nothing between reads a result before it |
| I1 | `kgen.call_indirect` | the callee is a `!kgen.func` or a `!kgen.generator` over one |
| I2 | `kgen.call_indirect` | a generic callee's call carries its instantiated `!kgen.func` and every compile-time argument |
| I3 | `kgen.call_indirect` | the parameter declarations match the callee's, and a nongeneric call carries none |
| M1 | `mojito.call_method` | a `refresult` call returns a `!lit.ref` of its destination |
| M2 | `mojito.call_method` | a copy-reference adapter sits only on a value-yielding `__next__` |
| M3 | `mojito.call_method` | an unresolved call spreads no argument |
| P1 | `kgen.call_param` | the callee is a `#kgen.get_witness` typed by a `!kgen.generator` over a `!kgen.func` |
| P2 | `kgen.call_param` | a `refresult` call returns a `!lit.ref` of its destination |
| P3 | `kgen.call_param` | a copy-reference adapter sits only on a value-yielding `__next__` |
| P4 | `kgen.call_param` | a call taking no receiver calls an `__init__` witness |
| S1 | each | the spread position is an argument the call passes |
| CA1 | each | a `mojito_captures` records at least one access |
| CA2 | each | each captured-owner access's root operand is a slot |

`kgen/call/verify.rs` holds the rest of the callee's signature over the op:
operand binding, by-address arguments, and the operand, result, and error
types, compared by `types_compatible`. Nothing is compared by identity
until the callee is typed by its instantiation (R3085).

On 2026-12-11, `dialect_census --calls` cut each of the 18,186 bodies of
the 2085 counted fixtures down to its calls and region ops
(`inventory::registered_part`), the registers it reads that nothing kept
defines becoming entry registers, and round-tripped each fixture's cut
program, then any failing body alone. 18,153 bodies round-tripped
exactly: 44,852 of 44,878 `call`s, 59,950 of 59,965 `call.method`s, and
all 198 `call.indirect`s. The other 33 bodies (15 fixtures) are inputs
MIR's text verifier rejects, as the cut window reads a parameter slot the
body removed or names a binder nothing keeps. None was invalid, refused,
or changed. The census also counted:

- 1,108 raise edges on calls (457 `call`, 648 `call.method`, 3
  `call.indirect`) and 110 on subscripts (97 `index.get`, 13
  `index.multi`);
- compile-time arguments held in a register on 1,297 `call`s, 128
  `call.method`s, and 9 `call.indirect`s (R2327);
- `call.method` resolving to a declared method 36,335 times, to a
  trait-dispatch symbol 23,628 times, and to an undeclared symbol twice,
  with 357 reference results, 8 result adapters, and 22 refined bounds;
- `call.indirect` of a `Func` value 160 times and of a generic function's
  value 38 times (R3088);
- against the callee's declared signature, 13,519 `call`s one operand
  short (R3084), 12,881 with other operands and 5,179 identical, and
  1,378 results unlike it (R3085).

On 2026-12-13, after R3086 lowered each method call resolving to a
declared method as the `call` of its symbol, the same census counted no
`call.method` resolving to a declared method. The 24,287 left (1,449
fixtures) resolve to a trait-dispatch symbol, except 2 that resolve to an
undeclared one. All 19,251 bodies of the 2,088 counted fixtures
round-tripped, with 66,954 `call`s.

On 2026-12-14, after R3084 passed a memory-only or raising initializer's
result slot as its call's `byref_result` operand, all 19,312 bodies of
the 2,097 counted fixtures round-tripped, with 91,074 `call`s. Against the
callee's declared signature, 117 `call`s in 32 fixtures were one operand
short, each a register-passable initializer's (R3178); 69,757 passed
other operands and 7,680 identical ones, and 10,703 results were unlike
it (R3085).

On 2026-12-15, after R3178 made an initializer's `out self` its result,
no `call` of a sampled initializer fixture was one operand short of its
callee's declared signature, and the sample round-tripped whole.

`tests/dialect_test.rs` round-trips two fixtures' calls through
`Compiler`.

## Constants

R3053 landed MIR's constant family (`crates/mojito-dialect`:
`kgen::constant`, `mojito::constant`, `interp`, and the constant arms of
`import` and `export`).

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `kgen.param_constant` | `KGEN_ParamConstantOp` | `const` | `value`, a parameter expression or `interp.uninitmem` typed as the result; `mojito_const_form` where needed |
| `kgen.is_run_in_comptime_interpreter` | `KGEN_IsRunInComptimeInterpreterOp` | `is_run_in_comptime_interpreter` | — |
| `kgen.source_loc` | `KGEN_SourceLocOp` | `kgen.source_loc` | `inlineCount`, a constant as `value` is (closed ones typed `index`); `mojito_source_sites`; `mojito_inlined_frames`; `mojito_inline_count_form` where needed |
| `mojito.store_to_mem` | none: `#interp.store_to_mem` is an attribute | `store_to_mem` | — |
| `mojito.literal_materialize` | none: upstream converts the literal type's parameter | `literal.materialize` | —; the target is the result's type |

- **A constant's value is typed as its result**, as upstream's builder
  and `verifyParamValueOp` require. A closed constant is a constant node
  of the result's type: `Int`, `Float` (its bits), the literals, `Bool`,
  `Str`, `Dtype`, and `None` are the `CtValue` of their name, a function
  and a function instance a `#kgen.func.symbol`, and `Const::Value` its
  value. A `Const::Param` is its own expression, typed by its meta-type,
  and `Constant::uninit_mem` is upstream's `#interp.uninitmem : T`, which
  brings in the `interp` dialect.
- **A compile-time string list read at an `Array`** (R3089). MIR keeps
  `reflect[T].field_names()` as the list of names (a `ComptimeTuple` of
  `StringLiteral`s once closed, a `ParamList[!kgen.string]` query while
  symbolic) and writes it to the `Array[String, N]` register the
  elaborator constructs it into (R900). Upstream's `field_names()` is a
  library function returning `Array[StaticString, N]`, so its
  `lit.materialize_into` (lowered to `kgen.param.constant`) carries the
  `Array` value the compile-time run built, typed at the `Array`
  (`ReferenceElementType`). The dialect gives the list's expression that
  type, and `mojito.const_form<NameList(meta)>` keeps the list's own
  meta-type, which export restores; P4 holds the gap to that shape.
- **The form gap.** A value alone reads as the closed form that spells
  it, else as `Const::Value`, and an expression as `Const::Param`.
  `mojito.const_form` rides only where MIR spelled it otherwise:
  `Const::Value` of a value a closed form spells, `Const::Param` of a
  constant node (5,895 in 1,166 fixtures), and a function instance with
  a receiver (12 in 3) or no arguments. Upstream's one attribute is the
  value (R3093).
- **Effects** (decision 4). `kgen.param_constant`, `kgen.source_loc`, and
  `mojito.literal_materialize` declare none, as upstream's `Pure` ops;
  `kgen.is_run_in_comptime_interpreter` and `mojito.store_to_mem` do.

Each op verifies upstream's rule where upstream has one, and MIR's
(`verify/instr.rs`) otherwise. Each rule has a refused case,
`tests/dialect_verifier/kgen/{param_constant,is_run_in_comptime_interpreter,source_loc}_*`
and `tests/dialect_verifier/mojito/{store_to_mem,literal_materialize}_*`:

| Rule | Op | Check |
|---|---|---|
| P1 | `kgen.param_constant` | the value is a parameter expression or an `interp.uninitmem` |
| P2 | `kgen.param_constant` | the value's type is the result's (`verifyParamValueOp`) |
| P3 | `kgen.param_constant` | a `!kgen.string` value is read at `!kgen.string`, an `index` at `index`, a generator at a `!kgen.generator` |
| P4 | `kgen.param_constant` | a `NameList` form's meta-type is a compile-time string list (a `!kgen.param_list<!kgen.string>`, or a `mojito.meta_tuple` of `StringLiteral`s or `!kgen.string`s), read at an `Array[T, n]` |
| C1 | `kgen.is_run_in_comptime_interpreter` | the result is a condition: `!kgen.scalar<bool>`, or `Bool` (R3079) |
| L1 | `kgen.source_loc` | the `inlineCount` is a parameter expression |
| L2 | `kgen.source_loc` | the `inlineCount` is an `index`, or an `Int` expression |
| L3 | `kgen.source_loc` | the op carries its call sites |
| L4 | `kgen.source_loc` | the result is `Tuple[index, index, !kgen.string]`, by its template's name or a concrete instance's |
| L5 | `kgen.source_loc` | the op counts the frames inlining added to it (`mojito_inlined_frames`) |
| S1 | `mojito.store_to_mem` | the result is a `!lit.ref` |
| S2 | `mojito.store_to_mem` | the reference's referent is the operand's type |
| M1 | `mojito.literal_materialize` | the result is a `!kgen.simd` storage |
| M2 | `mojito.literal_materialize` | the operand is an `IntLiteral` or `FloatLiteral` |

On 2026-12-11, `dialect_census --calls`, its registered parts now
holding the constants, round-tripped 18,117 of the 18,186 bodies of the
2085 counted fixtures exactly: 115,596 of 116,059 `const`s, 7,432 of
7,449 `literal.materialize`s, 578 of 585 `store_to_mem`s, 6,546 of 6,562
`is_run_in_comptime_interpreter`s, and all 5 `kgen.source_loc`s. None was
refused or changed. 36 bodies (16 fixtures) are cut-window inputs MIR's
text verifier rejects, as under §Calls. The other 33 bodies (19 fixtures)
fail P2 on 41 parameter constants whose meta-type is not their
register's type:

- a compile-time string list read at the `Array[String, N]` it
  materializes as, 28 in 13 fixtures (R3089);
- a call's kept compile-time register typed by the callee's parameter: a
  `ParamList[T]` at `$variadic[T]` (9 in 4), and a `Span` keeping the
  callee's origin binder where the value has the static origin (4 in 2)
  (R2327).

`tests/dialect_test.rs` round-trips two fixtures' constants through
`Compiler`.

On 2026-12-12, with the string list's value typed at its `Array`
(R3089), `dialect_census --calls` round-tripped 18,175 of the 18,186
bodies exactly. All 28 list constants of the 13 fixtures now carry the
`NameList` gap and round-trip. The other 11 bodies fail P2 on R2327's 13
constants. The whole-program round trip (`dialect_census --round-trip`)
passes on 2,068 of the 2085 counted fixtures, up from 2,055. The other
17 read a register no instruction defines (11, R1263) or fail P2 on a
kept compile-time register (6, R2327). `tests/dialect_test.rs`
round-trips a closed list and a symbolic one whole through `Compiler`.

Later on 2026-12-12, with a call's compile-time arguments attributes
alone (R2327: no call slot holds a run-time register, and the call ops
and `mojito.type_construct` refuse one), `dialect_census --calls`
round-tripped all 18,186 bodies exactly, and the whole-program round
trip (`dialect_census --round-trip`) passes on 2,074 of the 2,085
counted fixtures, up from 2,068. The other 11 read a register no
instruction defines (R1263). The census counts no compile-time register
on a call; 5 remained on `index.get`s in 2 fixtures, a subscript's
compile-time index, until R3116 made each subscript its accessor's call,
its index an instantiated argument alone.

## Memory

R3054 landed MIR's memory family (`crates/mojito-dialect`: `effects`,
`pop::memory`, `kgen::memory`, `lit::pointer`, `mojito::memory`, and the
memory arms of `import` and `export`). A Pliron op name is an
identifier, so an upstream mnemonic's inner `.` is `_`.

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `pop.stack_allocation` | `POP_StackAllocationOp` | `pop.stack_allocation` | `count` (always 1), `markedLifetimes` (always set, as `LowerLIT` sets it) |
| `pop.stack_alloc_lifetime_start` | `POP_StackAllocLifetimeStartOp` | `pop.stack_alloc.lifetime.start` | — |
| `pop.stack_alloc_lifetime_end` | `POP_StackAllocLifetimeEndOp` | `pop.stack_alloc.lifetime.end` | — |
| `pop.load` | `POP_LoadOp` | `pop.load` | — |
| `pop.store` | `POP_StoreOp` | `pop.store` | — |
| `kgen.struct_gep` | `KGEN_StructGEPOp` | `kgen.struct.gep` | `index`: an integer, or a parameter expression a template's instance closes |
| `pop.array_gep` | `POP_ArrayGEPOp` | `array.gep` | — |
| `pop.pointer_bitcast` | `POP_PointerBitcastOp` | `pointer.bitcast` | — |
| `pop.global_constant` | `POP_GlobalConstantOp` | `pop.global_constant` | `value`: a constant op's typed attribute at the result's element, its `Const` form in the `mojito.const_form` gap; no `alignment`, which MIR never sets (R3200) |
| `pop.variant_bitcast` | `POP_VariantBitcastOp` | `pop.variant.bitcast` | `index`: an integer, or a parameter expression a template's instance closes, as `kgen.struct_gep`'s (R3201) |
| `pop.variant_discr_gep` | `POP_VariantDiscrGEPOp` | `pop.variant.discr_gep` | — (R3201) |
| `lit.ref_to_pointer` | `LIT_RefToPointerOp` | `pointer.convert` from a `!lit.ref` to the `!kgen.pointer` it is | — |
| `mojito.pointer_convert` | none: upstream's `Pointer` is a one-field struct, and `LowerLIT` makes a reference its pointer | every other `pointer.convert` | — |
| `mojito.variant_tag` | none: upstream's `enum` storage keeps its tag in a field of a library struct (R1408) | `variant.tag`, a `!kgen.variant` value's case index as an `Int` | — (R3201) |

- **Effects.** Each op names the MIR core row it stands for
  (`effects::MemoryEffectsInterface`, `crates/mojito-mir/src/mir/core.rs`)
  and declares that row's fixed effects: the allocation and the lifetime
  start `ALLOCATES`, the lifetime end `FREES` (upstream's `MemFree`), the
  load `READS`, the store `WRITES`, `pop.array_gep` `MAY_TRAP` (the core
  row's, where upstream's op is `Pure` and yields poison out of bounds),
  and the rest none. Pliron's dead-code answer (`SideEffects`) follows:
  the store and the two lifetime markers are kept when nothing reads
  them, as MLIR keeps an op with an effect on an operand.
- **Lifetime markers.** Each value a variable's allocation holds begins
  at a `pop.stack_alloc_lifetime_start` and dies at a
  `pop.stack_alloc_lifetime_end`, as `LowerLIT` lowers `CheckLifetimes`'
  `lit.var.lifetime.start` and `.end`, so every allocation carries
  `markedLifetimes`.
- **Variable names.** An allocation's source name rides its location, a
  Pliron `Location::Named` (MLIR's `NameLoc`) around the op's own, where
  upstream keeps it in the debug location's variable.
- **Element types.** Upstream's `PointerElementType` and its GEP
  verifiers compare the lowered types by identity. MIR's types keep their
  origins and stay nominal (R3094, R3096), so the dialect compares them
  as MIR's `verify::accessible_as` does: identical, or one type once
  `LowerLIT` lowers them.
- **Addresses.** A load or store also reads through a `!lit.ref` or a
  `Pointer`, and a bitcast also retypes a `Pointer` to a `Pointer` of the
  same mutability, as MIR's verifier admits (R3095, R3096).

Each op verifies upstream's rule where upstream has one, and MIR's
(`verify/instr.rs`: `verify_lowered_memory`, `verify_array_gep`,
`verify_pointer_bitcast`, `verify_pointer_convert`) otherwise. Each rule
has a refused case of `tests/dialect_verifier/`, named after its op in its
dialect's directory:

| Rule | Op | Check |
|---|---|---|
| A1 | `pop.stack_allocation` | the `count` is 1 |
| A2 | `pop.stack_allocation` | the result is a `!kgen.pointer` |
| M1 | `pop.stack_alloc_lifetime_start`, `_end` | each operand is a `pop.stack_allocation` (upstream's `verifyLifetimeMarker`) |
| M2 | `pop.stack_alloc_lifetime_start`, `_end` | each operand's allocation has `markedLifetimes` |
| M3 | `pop.stack_alloc_lifetime_start`, `_end` | no operand repeats |
| L1 | `pop.load`, `pop.store` | the address is a `!kgen.pointer`, a `!lit.ref`, or a `Pointer` |
| L2 | `pop.load` | the result is the address's element |
| S1 | `pop.store` | the value is the address's element |
| G1 | `pop.array_gep` | the operand is a `!kgen.pointer` to a `!pop.array` |
| G2 | `pop.array_gep` | the index is a `!kgen.scalar<index>` |
| G3 | `pop.array_gep` | the result is a `!kgen.pointer` to the array's element |
| B1 | `pop.pointer_bitcast` | both types are `!kgen.pointer`s, or both `Pointer`s |
| B2 | `pop.pointer_bitcast` | a `Pointer` keeps its origin's mutability |
| C1 | `pop.global_constant` | the op carries its `value` |
| C2 | `pop.global_constant` | the result is a `!kgen.pointer` |
| C3 | `pop.global_constant` | the `value` is typed as the result's element (upstream's `PointerElementType`) |
| V1 | `pop.variant_bitcast` | the operand is a `!kgen.pointer` to a `!kgen.variant` (upstream's `PointerOf<KGEN_VariantType>`) |
| V2 | `pop.variant_bitcast` | the result is a `!kgen.pointer` |
| V3 | `pop.variant_bitcast` | the op carries its `index` |
| V4 | `pop.variant_bitcast` | a known index is in bounds of the alternatives |
| V5 | `pop.variant_bitcast` | and yields that alternative's pointer, unless the alternative is parametric |
| D1 | `pop.variant_discr_gep` | the operand is a `!kgen.pointer` to a `!kgen.variant` |
| D2 | `pop.variant_discr_gep` | the result is a `!kgen.pointer` to an unsigned integer `!kgen.scalar`, or one of a parameter's dtype (upstream's `ScalarOfDType<UnboundOr<UIntDType>>`) |
| VT1 | `mojito.variant_tag` | the operand is a `!kgen.variant` |
| VT2 | `mojito.variant_tag` | the result is an `Int` |
| T1 | `kgen.struct_gep` | the operand is a `!kgen.pointer` |
| T2 | `kgen.struct_gep` | the result is a `!kgen.pointer` |
| T3 | `kgen.struct_gep` | the op carries its `index` |
| T4 | `kgen.struct_gep` | the operand addresses a struct (`!kgen.struct` or `!lit.struct`) or a `!kgen.param` |
| T5 | `kgen.struct_gep` | a known index into a `!kgen.struct` that is not parametric is in bounds |
| T6 | `kgen.struct_gep` | and yields that field's pointer |
| P1 | `lit.ref_to_pointer` | the operand is a `!lit.ref` |
| P2 | `lit.ref_to_pointer` | the result is the reference's `!kgen.pointer` (`RefPointerType`) |
| C1 | `mojito.pointer_convert` | both types are among `Pointer`, `!kgen.pointer`, and `!lit.ref` |
| C2 | `mojito.pointer_convert` | the conversion is not one `lit.ref_to_pointer` holds |

`mir::verify` keeps what MIR's types decide beyond these: a conversion's
element and address space.

On 2026-12-11, `dialect_census --calls`, its registered parts now
holding the memory ops, round-tripped 18,141 of the 18,186 bodies of the
2085 counted fixtures exactly, and every memory op of those bodies:
94,031 `pop.stack_allocation`s, 104,611 `pop.store`s, 63,184 `pop.load`s,
59,774 `kgen.struct.gep`s, 31,780 `pointer.bitcast`s, 158,456
`pointer.convert`s, and 1,929 `array.gep`s (by root, before the cut
fails a body). No memory op was refused or invalid. The other 45 bodies
are the constants' (§Constants): 33 fail P2, and 12 are cut-window
inputs MIR's text verifier rejects. The census counted the forms the
gaps carry:

- `pointer.convert`: 1,003 from a reference to its own pointer
  (`lit.ref_to_pointer`), and as the gap 115,786 from a `!kgen.pointer`
  to a `!lit.ref`, 21,328 from a `Pointer` to a `!kgen.pointer`, 20,274
  back, and 65 from a reference to a pointer of another element type;
- accesses through a `!lit.ref` (1,165 loads, 7,143 stores) and through a
  `Pointer` (155 loads);
- 25,734 stores and 1,150 loads whose element and value differ as Pliron
  types but not once `LowerLIT` lowers them (R3094);
- 58,978 `kgen.struct.gep`s into a nominal `!lit.struct` and 795 into a
  `!kgen.struct`;
- every `pointer.bitcast` between two `!kgen.pointer`s.

`tests/dialect_test.rs` round-trips two fixtures' memory ops through
`Compiler`.

## Variant values

R3202 landed the tagged-union value ops (`kgen::variant`, the variant
gaps of `mojito::variant`, and the variant arms of `import` and
`export`). Each reads or builds a `!kgen.variant` register, the value
MIR's intrinsic `Variant` storage is, where upstream's
`_DefaultVariantStorage` keeps its `!kgen.variant` in memory (R3206).

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `kgen.variant_create` | `KGEN_VariantCreateOp` | `variant.make` | `index`, as `pop.variant_bitcast`'s; `mojito_constructor`, the `__moveinit__` MIR names, a `kgen.func` symbol checked as a call's callee is. The alternatives are the result's |
| `kgen.variant_is` | `KGEN_VariantIsOp` | `variant.is` | `index` |
| `kgen.variant_get` | `KGEN_VariantGetOp` | `variant.get`, which traps on a wrong tag (R3206) | `index` |
| `mojito.variant_take` | none: upstream takes a payload from the storage's memory | `variant.take` | `index` |
| `mojito.variant_copy` | none: upstream copies the payload in place | `variant.copy` | `index`; `mojito_constructor`, the `__copyinit__` MIR names |

- **Effects.** Each op declares its core row's effects: `kgen.variant_is`
  none, `kgen.variant_get` `MAY_TRAP`, and `mojito.variant_take` `READS`
  and `WRITES`. A construction is pure and a copy `READS`, and each
  `CALLS` when it names a constructor, as the rows' `Constructor` rule
  reads MIR's.
- **Payload types** compare as MIR's `verify::accessible_as` does, as
  the memory ops' element types do.

Each rule has a refused case, `tests/dialect_verifier/{kgen,mojito}/variant_*`:

| Rule | Op | Check |
|---|---|---|
| VC1 | `kgen.variant_create` | the result is a `!kgen.variant` |
| VC2 | `kgen.variant_create` | the op carries its `index` |
| VC3 | `kgen.variant_create` | a known index is in bounds of the alternatives |
| VC4 | `kgen.variant_create` | and selects the operand's type, unless the alternative is parametric |
| VI1 | `kgen.variant_is` | the operand is a `!kgen.variant` |
| VI2 | `kgen.variant_is` | the op carries an `index` in bounds |
| VI3 | `kgen.variant_is` | the result is a condition (§Gaps, R3079) |
| VG1 | `kgen.variant_get` | the operand is a `!kgen.variant` |
| VG2, VG3 | `kgen.variant_get` | the op carries an `index` in bounds |
| VG4 | `kgen.variant_get` | which selects the result's type, unless the alternative is parametric |
| VK1 to VK4 | `mojito.variant_take` | as VG1 to VG4 |
| VY1 | `mojito.variant_copy` | the operand is a `!kgen.variant` |
| VY2 | `mojito.variant_copy` | the op carries an `index` in bounds |
| VY3 | `mojito.variant_copy` | the result is the operand's type |

The concrete sweep's 16 fixtures holding these forms round-trip since
R3202, `CONCRETE_ROUND_TRIPS` 2080.

## Aggregates

R3055 landed MIR's aggregate family (`crates/mojito-dialect`:
`kgen::aggregate`, `mojito::aggregate`, and the aggregate arms of
`import` and `export`).

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `kgen.struct_create` | `KGEN_StructCreateOp` | `struct.create` | — |
| `kgen.struct_extract` | `KGEN_StructExtractOp` | `struct.extract` | `index`: a constant typed `index`, or a parameter expression; `mojito_index_form` |
| `kgen.struct_concat` | `KGEN_StructConcatOp` | `kgen.struct.concat` | — |
| `kgen.struct_load_indirect` | `KGEN_StructLoadIndirectOp` | `kgen.struct.load_indirect` | — |
| `mojito.field_get` | none: upstream extracts the lowered struct's field by index, or loads it through a `kgen.struct.gep` | `field.get` | `field`, the field's name |
| `mojito.closure_make` | none: upstream's thin function value is its symbol | `closure.make` | `callee`, a `kgen.func_symbol` typed as a call's callee |

- **Literal structs.** Upstream's struct ops take a `!kgen.struct`. MIR's
  also build and read a `!lit.ref_pack` as the struct of its element
  references, and `struct.create` builds a nominal `!lit.struct`, both
  LIT types `LowerLIT` lowers away (R3096).
- **Effects.** `kgen.struct_create` and `kgen.struct_extract` declare
  their core rows' (none), and `mojito.closure_make` its row's `READS`.
  `kgen.struct_concat` and `kgen.struct_load_indirect` have no core row,
  as the elaborator expands them, and are `Pure` as upstream declares
  them. `mojito.field_get` follows the `field.get` row's rule: nothing of
  a value, `READS` through a `!lit.ref`. None is kept when nothing reads
  it.
- **Symbols.** A closure's function is a symbol use: the module verifier
  (`verify_symbol_uses`) checks it as it checks a `kgen.call`'s callee.
  A nominal creation's struct is one too: the module verifier resolves
  its `lit.struct_decl`, or else the linked package's declaration, as
  MIR's `struct_instance` resolves the declaration (the shared
  `struct_instance_in`) and checks its fields.

Each op verifies upstream's rule where upstream has one, and MIR's
(`verify/instr.rs`: `verify_struct_creation`, `verify_struct_extract`,
`verify_struct_concat`, `verify_load_indirect`, the `closure.make` rule)
otherwise. A struct over a pack or a list still open is judged by the
instance that closes it, as MIR's verifier judges one. Each rule has a
refused case, `tests/dialect_verifier/kgen/struct_*` and
`tests/dialect_verifier/mojito/{field_get,closure_make}_*`:

| Rule | Op | Check |
|---|---|---|
| SC1 | `kgen.struct_create` | the result is a `!kgen.struct`, a `!lit.ref_pack`, or a `!lit.struct` |
| SC2 | `kgen.struct_create` | a closed literal struct gets one operand per element (`TypesMatchWith`) |
| SC3 | `kgen.struct_create` | each operand is its element (a reference to its referent, in a reference pack) |
| SC4 | `kgen.struct_create` | a nominal `!lit.struct` gets one operand per `lit.struct_field` of the declaration it names (module verifier, `verify_struct_creations`) |
| SC5 | `kgen.struct_create` | and, for a concrete instance, each operand is its field's type (`types_compatible`) |
| SC6 | `kgen.struct_create` | an application's operands are counted alone, as MIR's are |
| SC7 | `kgen.struct_create` | the struct is one the module declares or else one its linked package declares, judged by SC4 and SC5 against that declaration |
| SE1 | `kgen.struct_extract` | the operand is a `!kgen.struct` or a `!lit.ref_pack` |
| SE2 | `kgen.struct_extract` | the op carries a parameter expression `index` |
| SE3 | `kgen.struct_extract` | the index is an `index` (or MIR's `Int`) (`AttrOfType<Index>`) |
| SE4 | `kgen.struct_extract` | a known index into a closed struct is in bounds |
| SE5 | `kgen.struct_extract` | and yields that element |
| CC1 | `kgen.struct_concat` | it has one or more operands |
| CC2 | `kgen.struct_concat` | each operand is a literal struct |
| CC3 | `kgen.struct_concat` | a closed result holds the operands' elements in order |
| CC4 | `kgen.struct_concat` | the result is a literal struct |
| LI1 | `kgen.struct_load_indirect` | it loads a `!kgen.struct` into a `!kgen.struct` |
| LI2 | `kgen.struct_load_indirect` | a closed operand's elements are `!kgen.pointer`s |
| LI3 | `kgen.struct_load_indirect` | the result is the struct of their pointees (`inferReturnTypes`) |
| FG1 | `mojito.field_get` | the op carries its `field` |
| FG2 | `mojito.field_get` | the operand is a struct (`!lit.struct`, `!kgen.struct`, or `!kgen.param`), or a `!lit.ref` to one |
| CM1 | `mojito.closure_make` | the op carries its `callee` |
| CM2 | `mojito.closure_make` | the result is a `!kgen.func` or a `!kgen.generator` |
| CM3 | `mojito.closure_make` | each operand is an address |
| CM4 | `mojito.closure_make` | the module defines or links its function (symbol use) |

`mir::verify` keeps what MIR's declarations decide beyond these: a
nominal struct's field count and types, and a closure's capture count
against its function's parameters.

On 2026-12-11, `dialect_census --calls`, its registered parts now
holding the aggregate ops, round-tripped 18,141 of the 18,186 bodies of
the 2085 counted fixtures exactly, as before, and every aggregate op of
those bodies: 240,894 `struct.create`s, 138,191 `field.get`s, 1,644
`struct.extract`s, 71 `kgen.struct.load_indirect`s, 18 `closure.make`s,
and 11 `kgen.struct.concat`s (by root, before the cut fails a body). No
aggregate op was refused or invalid; the other 45 bodies are the
constants' (§Constants, §Memory). The census counted the forms the gaps
carry:

- `struct.create`: 225,929 of a nominal `!lit.struct`, 13,431 of a
  `!lit.ref_pack`, and 2,211 of a `!kgen.struct`;
- `field.get`: 138,539 of a nominal `!lit.struct` value, none through a
  reference;
- `struct.extract`: 1,545 of a `!kgen.struct` at a `Const::Int`, 8 at a
  `Const::Param`, and 91 of a `!lit.ref_pack` at a `Const::Param`;
- `kgen.struct.concat`: 11 of `!lit.ref_pack`s; `kgen.struct.load_indirect`:
  69 of a closed list and 2 of an open one;
- `closure.make`: 18, none capturing a place or an address, 6 binding
  compile-time arguments.

`tests/dialect_test.rs` round-trips three fixtures' aggregate ops through
`Compiler`.

## Scalars

R3056 landed MIR's scalar family (`crates/mojito-dialect`: `pop::scalar`,
`index`, `mojito::scalar`, and the scalar arms of `import` and `export`).
Arithmetic over MLIR's `index` is the `index` dialect's, as upstream's
library spells it (`simd_length.mojo`), the seventh dialect `register`
adds. An inner `.` of an upstream mnemonic is `_`, as Pliron's op names
are identifiers.

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `pop.add`, `pop.sub`, `pop.mul` | `POP_AddOp`, … | `binary + - *` | `fastmathFlags`, a parameter expression; `mojito_fastmath_form` |
| `pop.div`, `pop.floordiv`, `pop.shl`, `pop.shr`, `pop.simd_and`, `pop.simd_or`, `pop.simd_xor` | `POP_DivOp`, … | `binary / // << >> & \| ^` | — |
| `pop.cmp` | `POP_CmpOp` | `binary == != < <= > >=` | `pred`, a `#kgen.cmp_pred` |
| `pop.neg` | `POP_NegOp` | `unary -` | — |
| `pop.rem`, `pop.max`, `pop.min`, `pop.abs`, `pop.round`, `pop.floor`, `pop.ceil`, `pop.trunc` | `POP_RemOp`, … | `pop` of its name | — |
| `pop.fma` | `POP_FmaOp` | `pop fma` | `fastmathFlags` |
| `pop.string_size`, `pop.string_address`, `pop.dtype_to_ui8`, `pop.dtype_from_ui8`, `pop.pointer_to_index`, `pop.offset` | `POP_StringSizeOp`, … | `pop` of its name | — |
| `pop.cast_to_builtin`, `pop.cast_from_builtin` | `POP_CastToBuiltinOp`, `POP_CastFromBuiltinOp` | `builtin.cast` | — |
| `pop.select` | `POP_SelectOp` | `select` | — |
| `index.add`, `index.sub`, `index.mul`, `index.divs`, `index.floordivs`, `index.and`, `index.shrs` | MLIR's `index` ops | `binary` over `index` | — |
| `index.cmp` | `index::CmpOp` | `binary` compares over `index`; `pop ult`, `ule`, `ugt`, `uge` | `pred`, an `#index.cmp_predicate` |
| `mojito.not` | none: upstream calls `Bool.__invert__`, a `pop.simd.xor` with `true` | `unary not` | — |
| `mojito.operator_call` | none: upstream calls the operator's witness (R3140) | a resolved `binary` | `mojito_operator_call`: the operator, the resolved symbol, and the refined bound |
| `mojito.scalar_truth` | none: upstream inlines the operand's `__bool__` body where it calls it (R3368) | `scalar.cast` to `Bool`, before `lower-lit` | — |

- **Effects.** Every op is `Pure` or `NoMemoryEffect` upstream:
  `ScalarEffects` gives a division or remainder `MAY_TRAP` and the rest
  none, and none is kept when nothing reads it. `mojito.operator_call`
  calls a method, so it may do anything and is kept.
  `mojito.scalar_truth` declares no effects, as MIR's `scalar.cast` has no
  core row, and is dead when nothing reads it, as MIR's
  `would_be_trivially_dead` says.

Each op verifies upstream's rule. Each rule has a refused case of
`tests/dialect_verifier/{pop,index,mojito}/`, named after its op, N2 and IX1
one for each op:

| Rule | Op | Check |
|---|---|---|
| N1 | lane ops | operands and result are one type (`SameOperandsAndResultType`) |
| N2 | lane ops | that type is a `!kgen.simd` |
| N3 | lane ops | its lanes are a dtype the op admits (`LaneKinds`); a parameter's dtype is judged by its instance |
| N4 | lane ops | only `pop.add`, `pop.sub`, `pop.mul`, and `pop.fma` carry `fastmathFlags` |
| K1 | `pop.cmp` | the op carries its `pred` |
| K2 | `pop.cmp` | the operands are `!kgen.simd` lanes (or, as R3079's gap, `Bool`s) |
| K3 | `pop.cmp` | the result is `bool` lanes of their width (or a width-one `Bool`) |
| SL1 | `pop.select` | the condition is a `!kgen.scalar<bool>` |
| SL2 | `pop.select` | both values are of the result's type (`AllTypesMatch`) |
| CB1 | `pop.cast_to_builtin` | a width-one `!kgen.simd` into the builtin type it is (`index`, `i1`, `ui8`) |
| CB2 | `pop.cast_from_builtin` | that builtin type into the `!kgen.simd` |
| ST1 | `pop.string_size` | a `!kgen.string` into a `!kgen.scalar<index>` |
| ST2 | `pop.string_address` | a `!kgen.string` into the address of a byte (or, as R3095's gap, a `Pointer` of `UInt8`) |
| DT1 | `pop.dtype_to_ui8` | a `!kgen.dtype` into a `ui8` |
| DT2 | `pop.dtype_from_ui8` | a `ui8` into a `!kgen.dtype` |
| PI1 | `pop.pointer_to_index` | a `!kgen.pointer` into a `!kgen.scalar<index>` |
| OF1 | `pop.offset` | the first operand is a `!kgen.pointer` |
| OF2 | `pop.offset` | the second a `!kgen.scalar<index>` |
| OF3 | `pop.offset` | the result is the pointer's type (`AllTypesMatch`) |
| IX1 | `index` binary ops | the result is `index` |
| IC1 | `index.cmp` | the op carries its `pred` |
| IC2 | `index.cmp` | the operands are `index` |
| IC3 | `index.cmp` | the result is `i1` |
| NT1 | `mojito.not` | the operand is a condition |
| OC1 | `mojito.operator_call` | the gap names a binary operator and its resolved method |
| TR1 | `mojito.scalar_truth` | the result is a `Bool` |

`dialect_census --calls`, its registered parts now holding the scalar
ops, round-tripped 18,146 of the 18,186 bodies of the 2085 counted
fixtures exactly and every scalar op of those bodies: 75,208 `binary`s,
60,517 `pop`s, 12,061 `builtin.cast`s, 6,879 `unary`s, and 814
`select`s (by root, before the cut fails a body). No scalar op was
refused or invalid; the other bodies are R3089's and R2327's
(§Constants) and the cut windows MIR's text verifier refuses. The census
counted the forms the gaps carry:

- compares: 15,047 in 1,081 fixtures yield a `Bool`, 50 of them over two
  `Bool`s; 523 over `index` yield an `i1`;
- `unary not`: 6,837 in 1,035 fixtures, all over a `Bool`;
- `pop string.address`: 25,455 in 2,081 fixtures, all yielding a
  `Pointer` of `UInt8`;
- resolved `binary`s: 9 in 5 fixtures, all naming a
  `__trait_dispatch.…` symbol, 2 with a refined bound;
- `fastmathFlags`: 23, on `binary` and `pop fma`;
- `builtin.cast`: 10,515 `index` into `Int`'s storage and 600 back, 535
  `i1` into `bool` lanes and 9 back, 430 `ui8` into `uint8` lanes and 3
  back.

With the four families before it, the scalar family completes whole
programs: the whole-program round trip (`dialect_census --round-trip`)
passes on 322 of the 2085 counted fixtures, the first it covers whole.
Of the rest, 1,760 are refused naming their first instruction of a later
family, 2 fail R3089's rule, and 1 reads an operand no instruction
defines (R1263). `tests/dialect_test.rs` round-trips two fixtures' scalar
ops through `Compiler`.

## Lifecycle

R3057 landed MIR's lifecycle family (`crates/mojito-dialect`:
`mojito::lifecycle`, and the lifecycle arms of `import` and `export`).
Upstream has no op for any of them: its destructor insertion leaves a
copy as the value or a `kgen.call` of its type's `__copyinit__`, a move
as a call of its `__moveinit__` or the value moved by bits, and a death
as a call of its `__deinit__`, through the bound's witness for a type
parameter's value. Since R3115 MIR does the same for every site whose
member it can name: drop elaboration calls each named member
(`lower_drops`, `lower_copies_and_moves`, a destructor available only
under a `where` clause included), and `lower-lit` makes each copy or move
that runs no code in any instance the value
(`forward_trivial_lifecycles`). What stays is a site of a type only an
instance decides, naming no member, which the elaborator names and calls
per instance, where upstream calls the witness (R3123). So all three are
gaps. Before `lower-lit`, a body keeping its slots holds them naming their
members too, and since R3266 each op carries the member it names; MIR's
verifier refuses a named one in a lowered body (`verify_called_member`),
and so do import and the ops' verifiers.

R3266 added the deaths of slots and places and the consuming loads
through a pointer, which a body holds until `lower-lit`. Upstream's
destructor insertion calls the destructor on the slot's or the place's
`lit.load.consume`, and its `__get_address_as_owned_value` is a
`lit.load.consume` of the pointer's reference, so these are gaps too.

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `mojito.value_copy` | none: a witness call of `__copyinit__` | `value.copy` | `mojito_constructor`, before `lower-lit` |
| `mojito.value_move` | none: a witness call of `__moveinit__`, or the value | `value.move` | `mojito_constructor`, before `lower-lit` |
| `mojito.drop_reg` | none: a witness call of `__deinit__` | `drop.reg` | `mojito_destructor`, before `lower-lit` |
| `mojito.destroy` | a call of `__deinit__` on the slot's or place's `lit.load.consume` | `drop.var`; with `mojito_place`, `drop.place` | `mojito_place`, `mojito_destructor` |
| `mojito.pointer_take` | `lit.load.consume` of `__get_address_as_owned_value` | `pointer.take` | `mojito_element` |
| `mojito.pointer_destroy` | that load, destroyed | `pointer.destroy` | `mojito_element`, `mojito_destructor` |

- **Members.** A named member is a `kgen.func_symbol` typed by its
  declaration, a symbol use `verify_symbol_uses` checks. A copy, a move,
  or a `drop.reg` naming one in a lowered body is refused
  (`verify_unnamed`, `in_lowered_body`, which reads a body as MIR's
  `is_lowered_only` does). A named one does not fold.
- **Effects.** `mojito.value_copy` follows the `value.copy` core row: it
  reads, and is dead when nothing reads it, and a named one calls.
  `value.move` and `drop.reg` have no core row, as concrete MIR holds no
  move and a backend sees only an unnamed drop, so their ops may do
  anything and are kept, as MIR's `effects` answers for a form with no
  row. The deaths and pointer loads declare no effects, so they are kept.

Each rule has a refused case, named after its op in
`tests/dialect_verifier/mojito/`:

| Rule | Op | Check |
|---|---|---|
| VC1, VM1, DR1 | `mojito.value_copy`, `mojito.value_move`, `mojito.drop_reg` | it names no member in a lowered body: drop elaboration called each named member |
| VC2 | `mojito.value_copy` | the copy is of its result's type as `LowerLIT` lowers both, or a `!lit.ref_pack` copied at its `!kgen.struct` of pointers (`mem-2-reg`'s read of a pack slot) |
| VM2 | `mojito.value_move` | the move is of its result's type as `LowerLIT` lowers both |
| DS1, DS2 | `mojito.destroy` | its operand is a place's reference, and a slot when it carries no `mojito_place` |
| PT1, PT2, PD1, PD2 | `mojito.pointer_take`, `mojito.pointer_destroy` | it carries its `mojito_element`, and sits in no lowered body |

`dialect_census --calls`, its registered parts now holding the
lifecycle ops, round-tripped every lifecycle op of the corpus: 1,013
`value.copy`s in 518 fixtures, 669 `value.move`s in 274, and 1,482
`drop.reg`s in 203, none refused or invalid. Bodies are unchanged at
18,146 of 18,186 (§Scalars). The census counted the forms the gaps carry:

- `value.copy`: 1,012 naming no constructor at their own type, and 1
  whose result's type differs in an origin alone (a `StringSpan` of a
  local origin copied into one of a binder);
- `value.move`: 601 naming no constructor, 68 naming one, 21 of those
  into a register whose type holds an inlined callee's origin binder
  (`VariadicPack`s, R3094);
- `drop.reg`: 1,473 naming their destructor and 9 naming none;
- no copy of a `!lit.ref_pack` at its pointers: `mem-2-reg` reads one
  only in package bodies.

With the lifecycle ops the whole-program round trip (`dialect_census
--round-trip`) passes on 408 of the 2085 counted fixtures, the 86 the
greedy order predicted. `tests/dialect_test.rs` round-trips three
fixtures' lifecycle ops and one whole program through `Compiler`.

After R3115 the own bodies of `assets/ok` and `benchmarks/compile`
(`CompiledProgram::elaborated_mir`, 2,088 fixtures) hold 302
`value.copy`s in 169 fixtures, 398 `value.move`s in 199, and 9
`drop.reg`s in 8, none naming a member: the copies, moves, and drops of
a type only an instance decides (R3123), and 24 copies of tuple or
`Variant` storage whose copy runs code (R3124).

## Subscripts

R3058 landed MIR's subscript family (`crates/mojito-dialect`:
`mojito::subscript`, and its arms of `import` and `export`), R3116
removed its subscript ops, and R3118 its storage destroy, so the family
has no op. Upstream has no op for a subscript: `a[i]` is
`a.__getitem__(i)` and `a[i] = v` is `a.__setitem__(i, v)`, `kgen.call`s
of the accessor's symbol, the receiver operand 0. MIR lowering names each
subscript so once the argument fill has placed its operands
(`mir::call_subscript_accessors`), its compile-time index an
instantiated argument alone, and `mir::verify` rejects a subscript that
names an accessor, so no body holds one and the import refuses one as a
form `elaborated_mir` never holds. A subscript through a trait bound is
the `kgen.call_param` of its requirement's witness.

An element's death at an address (the discard of
`__get_address_as_owned_value` in the library's `unsafe_deinit_pointee`,
an assignment through a handle, a parametric slot's drop) is MIR's
`pointer.destroy`, upstream's `lit.load.consume` whose value destructor
insertion destroys. `lower-lit` makes each its destructor's call, and one
whose destructor only an instance decides the `kgen.call_param` of
`Deinitable.__deinit__`'s witness (`mir::destroy_witness_call`), which the
elaborator and `inline-parametric` fold at the bound type
(`mir::fold_destroy_witnesses`). `mir::verify` refuses `pointer.destroy`
and `pointer.take` in a lowered body, and the import refuses both as forms
`elaborated_mir` never holds (R3118).

When R3058 landed, `dialect_census --calls` round-tripped 437 `index.get`s
in 127 fixtures, 96 `index.multi`s in 34, and 170 `index.multi_set`s in
62 through the subscript gaps. `tests/dialect_test.rs` checks that five
fixtures' subscripts are calls of their accessors and round-trips their
registered parts, and round-trips one whole program that subscripts a
dictionary.

## Arrays

R3059 landed MIR's array family (`crates/mojito-dialect`: `pop::array`,
and the array arms of `import` and `export`). Each MIR form is the
upstream op of its name, so the family has no gap op.

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `pop.array_create` | `POP_ArrayCreateOp` | `array.create` | — |
| `pop.array_repeat` | `POP_ArrayRepeatOp` | `array.repeat` | — |
| `pop.array_get` | `POP_ArrayGetOp` | `array.get` | `index`: a constant typed `index`, or a parameter expression; `mojito_index_form` |
| `pop.array_replace` | `POP_ArrayReplaceOp` | `array.replace` | `index`, as `pop.array_get`'s; `mojito_index_form` |

- **Operands.** A replace's are upstream's order, the value then the
  array. A repeat takes any number of values and cycles them, as upstream's
  does. The emitter builds one of a single value.
- **Index.** A read's or a replace's index is checked as a
  `kgen.struct_extract`'s (`kgen::aggregate::index_value`), and carries
  its MIR constant form in the same `mojito_index_form` gap (R3093).
- **Effects.** Upstream declares all four `Pure`. Each op declares its
  MIR core row's effects: none for a create and a repeat, `MAY_TRAP` for
  a read and a replace, whose rows keep a bound check. None is kept when
  nothing reads it.

Each op verifies upstream's rule, an element's type read as MIR's
verifier reads one (`accessible_as`, R3094). A size or an index a
template's parameter leaves open is judged by the instance that closes
it, as MIR's `verify_array_op` judges one. Each rule has a refused case,
`tests/dialect_verifier/pop/array_{create,repeat,get,replace}_*`:

| Rule | Op | Check |
|---|---|---|
| AC1 | `pop.array_create` | the result is a `!pop.array` |
| AC2 | `pop.array_create` | its size is known (`ArrayKnownSize`) |
| AC3 | `pop.array_create` | it passes one operand per element |
| AC4 | `pop.array_create` | each operand is the element (`ArrayElementType`) |
| AR1 | `pop.array_repeat` | the result is a `!pop.array` |
| AR2 | `pop.array_repeat` | it has an operand unless the array has no element |
| AR3 | `pop.array_repeat` | each operand is the element (`ArrayElementType`) |
| AG1 | `pop.array_get` | the operand is a `!pop.array` |
| AG2 | `pop.array_get` | the op carries a parameter expression `index` |
| AG3 | `pop.array_get` | the index is an `index` (or MIR's `Int`) (`AttrOfType<Index>`) |
| AG4 | `pop.array_get` | a known index into a known size is in bounds, not below zero |
| AG5 | `pop.array_get` | the result is the element (`ArrayElementType`) |
| AP1 | `pop.array_replace` | operand 1 is a `!pop.array` |
| AP2 | `pop.array_replace` | the result is its array's type (`AllTypesMatch`) |
| AP3 | `pop.array_replace` | the op carries a parameter expression `index` |
| AP4 | `pop.array_replace` | a known index into a known size is in bounds |
| AP5 | `pop.array_replace` | the value is the element (`ArrayElementType`) |

`dialect_census --calls`, its registered parts now holding the array
ops, round-tripped every array op of the corpus but the 5
`array.create`s in bodies R3089 and R2327 fail first: 1,826 of 1,831
`array.create`s in 518 fixtures, 333 `array.get`s in 41, 22
`array.repeat`s in 10, and 4 `array.replace`s in 4, none refused or
invalid. Bodies round-tripped exactly stayed 18,153 of 18,186. The census
counted the forms:

- `array.create`: all 1,831 of a known size with one operand per
  element, each of the 4,618 operands at its element type;
- `array.get`: 330 of a known size (326 at a `Const::Int`, 3 at a
  `Const::Param`, 1 at a `Const::Value`) and 3 of an open size;
- `array.repeat`: 15 of a known size and 7 of an open size;
- `array.replace`: 3 of a known size and 1 of an open size, each at its
  array's type.

With the array ops the whole-program round trip (`dialect_census
--round-trip`) passes on 707 of the 2085 counted fixtures, up from 574.
Three fixtures the array ops complete fail a constant's rule instead:
`bracket_capitalized_display_element.mojo` R3089's, and
`simd_length_parameter_default.mojo` and `value_pack_bracket_spread.mojo`
R2327's (§Constants). `tests/dialect_test.rs` round-trips
three fixtures' array ops and one whole program through `Compiler`.

## Compile-time ops

R3060 landed MIR's compile-time family (`crates/mojito-dialect`:
`kgen::comptime` and the compile-time arms of `import` and `export`).
A rebind and an assertion are upstream's ops. A construction of a type
parameter or of a type a parameter expression denotes was a gap
(`mojito.type_construct`, `mojito.type_construct_expr`) until R3117
made it what upstream's sema builds: the `kgen.call_param` of the
initializer's `#kgen.get_witness`, with no receiver (§Calls).

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `kgen.rebind` | `KGEN_RebindOp` | `value.rebind` | — |
| `kgen.param_assert` | `KGEN_ParamAssertOp` | `comptime.assert` | `cond`, an `hlcf.comptime_if` condition's attribute; `message`, a constant, absent when the source spells none; `mojito_message_form`; `mojito_spliced` |

- **Rebind.** Upstream declares `kgen.rebind` `Pure` and verifies nothing
  of its two types: elaboration fails an instance where they differ, as
  MIR's elaborator does. 42,333 of the corpus's rebinds change their
  type, so the op checks only its one operand and one result.
- **Message.** A `Const::Str` message is a constant typed `!kgen.string`
  over its value, and a parameter message its own expression, typed by
  its meta-type: `StaticString` or `String`, which `is_message` accepts
  as a gap where upstream's message is a `!kgen.string` (R3098). Its
  `Const` form rides in `mojito_message_form` (R3093).
- **Effects.** A rebind is pure and dead when unread. An assertion fails
  the instance, so it is kept.

Each rule has a refused case, `tests/dialect_verifier/kgen/{rebind,param_assert}_*`:

| Rule | Op | Check |
|---|---|---|
| — | `kgen.rebind` | one operand and one result |
| PA1 | `kgen.param_assert` | it carries a parameter expression `cond` |
| PA2 | `kgen.param_assert` | the `cond` is a `!kgen.scalar<bool>` (or MIR's `Bool`) (`AttrOfType<BoolScalar>`) |
| PA3 | `kgen.param_assert` | a `message` is a parameter expression typed `!kgen.string`, or a `StaticString` or `String` gap (`AttrOfType<KGEN_StringType>`) |

`dialect_census --calls`, its registered parts now holding the
compile-time ops, round-tripped every compile-time op of the corpus but
those in bodies R3089 fails first: 43,622 of 43,718 `value.rebind`s in
1,240 fixtures, 15,988 of 16,020 `comptime.assert`s in 1,255, all 67
`type.construct`s in 37, and 4 of 5 `type.construct_expr`s in 3, none
refused. Bodies round-tripped exactly stayed 18,153 of 18,186. The census
counted the forms:

- `value.rebind`: 1,064 at their own type, 321 alike once origins erase,
  and 42,333 to another type;
- `comptime.assert`: 15,968 with a `Const::Str` message, 23 with a
  parameter message, and 29 with none; 15,951 spliced in; every value a
  `Const::Param` but 39 `Const::Bool`s;
- `type.construct`: 33 with no argument and 16 with one keyword, each at
  its binder's `kgen.param`, and 18 of a pack element by register, at a
  dependent type;
- `type.construct_expr`: all 5 of a dependent type, at that type.

With the compile-time ops the whole-program round trip (`dialect_census
--round-trip`) passes on 767 of the 2085 counted fixtures, up from 707.
Two fixtures the compile-time ops complete read an operand no
instruction defines instead (R1263):
`always_inline_forward_unused_argument.mojo` and
`constructor_reads_no_struct_parameter.mojo`. `tests/dialect_test.rs` round-trips six
fixtures' compile-time ops and two whole programs through `Compiler`.

## SIMD

R3061 landed MIR's SIMD family (`crates/mojito-dialect`: `pop::simd`,
and the SIMD arms of `import` and `export`). Each MIR form is the
upstream op of its name, its operands upstream's `!kgen.simd` types, so
the family has no gap op.

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `pop.simd_splat` | `POP_SIMDSplatOp` | `simd.make` of one element | — |
| `pop.cast` | `POP_CastOp` | `simd.cast` | `fastmathFlags`, as a lane op's; `mojito_fastmath_form` |
| `pop.bitcast` | `POP_BitcastOp` | `simd.bitcast` | — |
| `pop.simd_shuffle` | `POP_SIMDShuffleOp` | `simd.shuffle` of two operands | `mask`: a constant `!pop.array<n, index>` of its lanes, or a template's parameter expression |
| `pop.simd_select` | `POP_SIMDSelectOp` | `simd.select` | — |
| `pop.simd_extractelement` | `POP_SIMDExtractElementOp` | `simd.extract` | — |
| `pop.simd_insertelement` | `POP_SIMDInsertElementOp` | `simd.insert` | — |
| `pop.simd_reduce_and`, `pop.simd_reduce_or` | `POP_SIMDReduceAndOp`, `POP_SIMDReduceOrOp` | `simd.reduce and`, `simd.reduce or` | — |

- **Slots.** A `simd.make`'s, a `simd.cast`'s, and a `simd.bitcast`'s
  `dtype` and `width` are its result type's slots, as lowering builds
  them, so the op keeps none and export reads them back from the result.
  Import refuses one whose slots differ.
- **Operands.** An insert's are upstream's order, the vector, the value,
  then the position. A shuffle's mask is upstream's `AttrOfType<
  POP_ArrayType>`: a known mask a constant `!pop.array<n, index>` of
  `index` lanes, and a template's its own expression, which the
  elaborator closes per instance. A template's mask that is itself a
  constant is refused, as export would read it back as a known one.
- **Effects.** Upstream declares every op `Pure`. Each op declares its
  MIR core row's effects: `MAY_TRAP` for a lane read, a lane write, and a
  shuffle, whose rows keep a lane bound check, and none for the rest. None
  is kept when nothing reads it.

Each op verifies upstream's rule. A width or dtype a template's parameter
leaves open is judged by the instance that closes it, except where
upstream compares the two slots as spelled. Each rule has a refused case,
`tests/dialect_verifier/pop/{simd,cast,bitcast}_*`:

| Rule | Op | Check |
|---|---|---|
| SP1 | `pop.simd_splat` | the result is a `!kgen.simd` of no negative size |
| SP2 | `pop.simd_splat` | the scalar is a lane of the result's dtype (`SIMDSizeOneOfSameDType`) |
| CA1 | `pop.cast` | both sides are `!kgen.simd` of bool, index, integral, or float lanes (`UnboundOrBoolOrIndexOrArithmeticSIMD`) |
| CA2 | `pop.cast` | both widths are one slot (`CastOpInterface`) |
| BC1 | `pop.bitcast` | both sides are `!kgen.simd` of bool, index, uindex, integral, or float lanes (`UnboundOrBoolOrArithmeticSIMD`, whose `KGENDType::isArithmetic` admits index) |
| BC2 | `pop.bitcast` | closed sides hold as many bits |
| SH1 | `pop.simd_shuffle` | both operands are one `!kgen.simd` type (`AllTypesMatch`) |
| SH2 | `pop.simd_shuffle` | it carries a `!pop.array` `mask` (`AttrOfType<POP_ArrayType>`) |
| SH3 | `pop.simd_shuffle` | the result's dtype is the operands' |
| SH4 | `pop.simd_shuffle` | a known mask has a lane per result lane |
| SH5 | `pop.simd_shuffle` | each known mask lane is within both operands' lanes |
| SS1 | `pop.simd_select` | both cases are the result's `!kgen.simd` type (`AllTypesMatch`) |
| SS2 | `pop.simd_select` | the condition is `bool` lanes of the result's width (`TypesMatchWith`) |
| EE1 | `pop.simd_extractelement` | the vector is a `!kgen.simd` |
| EE2 | `pop.simd_extractelement` | the position is a `!kgen.scalar<index>` (`IndexScalar`) |
| EE3 | `pop.simd_extractelement` | the result is a lane of the vector's dtype (`SIMDSizeOneOfSameDType`) |
| IE1 | `pop.simd_insertelement` | the result is the vector's `!kgen.simd` type (`AllTypesMatch`) |
| IE2 | `pop.simd_insertelement` | the value is a lane of the vector's dtype (`SIMDSizeOneOfSameDType`) |
| IE3 | `pop.simd_insertelement` | the position is a `!kgen.scalar<index>` (`IndexScalar`) |
| RD1 | reductions | the vector is a `!kgen.simd` of bool or integral lanes |
| RD2 | reductions | the result is a lane of its dtype (`SIMDSizeOneOfSameDType`) |

`dialect_census --calls`, its registered parts now holding the SIMD ops,
round-tripped every SIMD op of the corpus but those in bodies R3089 and
R2327 fail first: 14,635 of 14,667 `simd.select`s in 1,195 fixtures,
13,772 of 13,804 `simd.cast`s in 1,106, 530 of 532 `simd.insert`s in 160,
all 146 `simd.extract`s in 58, 107 `simd.make`s in 44, 67
`simd.reduce`s in 13, 52 `simd.shuffle`s in 15, and 20 `simd.bitcast`s in
5, none refused or invalid. Bodies round-tripped exactly stayed 18,153 of
18,186. The census counted the forms:

- `simd.make`: all 107 of one element, a lane of the result's dtype, at
  the result's slots;
- `simd.cast`: all 13,804 at the result's slots and between equal
  widths, 13,769 with fast-math flags;
- `simd.bitcast`: all at the result's slots, 11 between closed types;
- `simd.shuffle`: all of two operands with the result's dtype, 12 of a
  known mask and 40 of a template's;
- `simd.select`: 14,435 of a `!kgen.scalar<bool>` mask, the rest of
  wider `bool` lanes, each mask at its result's width and each case at
  its result's type;
- `simd.extract` and `simd.insert`: every position a
  `!kgen.scalar<index>`, every lane of the vector's dtype;
- `simd.reduce`: 14 `and`s and 53 `or`s, 58 of `bool` lanes of a known
  width, 7 of a parameter's width, and 2 of a parameter's dtype, each
  into a lane of its dtype.

With the SIMD ops the whole-program round trip (`dialect_census
--round-trip`) passes on 1,027 of the 2085 counted fixtures, up from 767,
and 1,044 are refused naming R3062's ops. Of the 265 fixtures the SIMD
ops were to complete, five fail a constant's rule instead (P2): R3089's
`reflection_field_name_materialize.mojo`, and R2327's
`comptime_slice_application.mojo` and `math_polynomial_evaluate.mojo` (a
`Span` keeping its callee's origin binder) and
`method_overload_parameter_pack.mojo` and
`value_pack_typed_by_type_param.mojo` (a `ParamList[T]` typed
`$variadic[T]`). `tests/dialect_test.rs` round-trips ten
fixtures' SIMD ops and two whole programs through `Compiler`.

## Foreign

R3062 landed MIR's atomics, external calls, and LLVM intrinsic calls
(`crates/mojito-dialect`: `pop::atomic`, `pop::call`, the
`mojito::foreign` gaps, and the foreign arms of `import` and `export`).
With them every form `elaborated_mir`'s own bodies hold has an op, and
the registry refuses only the forms it never holds.

| Op | Upstream | MIR | Attributes |
|---|---|---|---|
| `pop.load`, `pop.store` carrying an `ordering` | `POP_LoadOp`, `POP_StoreOp` | `atomic load`, `atomic store` | `ordering`; `syncscope` |
| `pop.atomic_rmw` | `POP_AtomicRMWOp` | `atomic rmw.*` | `bin_op` (`#pop.bin_op`); `ordering`; `syncscope` |
| `pop.atomic_cmpxchg` | `POP_AtomicCmpXchgOp` | `atomic cmpxchg`, `atomic cmpxchg.weak` | `success_ordering`, `failure_ordering`; `syncscope`; `weak` |
| `pop.fence` | `POP_FenceOp` | `atomic fence` | `ordering`; `syncscope` |
| `pop.external_call` | `POP_ExternalCallOp` | `external_call` | `func`, a `!kgen.string` constant |
| `pop.call_llvm_intrinsic` | `POP_CallLLVMIntrinsicOp` | `llvm.intrinsic` | `intrin`; `hasSideEffects`; `expandPackOperandIdx`, MIR's `spread` |

- **Orderings.** A closed ordering is upstream's
  `#pop.atomic_ordering<…>`, and a template's is its parameter expression
  over `Ordering.__mlir_attr()`, typed `!kgen.deferred`, which the
  elaborator closes per instance. Every corpus atomic in
  `elaborated_mir` spells its ordering and scope as an expression.
- **Results.** A store, a fence, and a `void` external call or
  result-less intrinsic call yield nothing upstream, and since R3120
  MIR's instruction has no destination either, so the op has no result
  and no gap. Where the expression's `None` value is read, MIR holds a
  `const none` after the op, as upstream installs the `None` parameter
  value; the census found none of them read.
- **Flags.** A closed `hasSideEffects` is upstream's `i1`; another
  constant is a constant typed `i1` with its form gap.
- **Elements.** An atomic's value, result, or compared value is held at
  its address's element as MIR's `atomic` reads it
  (`verify::atomic_holds`, `pop::memory::atomically_held`): accessed as
  the element, or the element's storage. The pin's `Atomic.store` stores
  a `Scalar`'s `_mlir_value` through `ptr._get_kgen_pointer()`, a
  `!kgen.pointer` to the `Scalar`, which upstream's `LowerLIT` flattens to
  that storage; MIR keeps the nominal struct (R3096). A plain `pop.store`
  or `pop.load` compares its element as `accessible_as` does.
- **Effects.** Each atomic declares MIR's `atomic` row's effects (reads
  and writes), which an atomic `pop.load` or `pop.store` answers in its
  dead-code test; an external call declares `external_call`'s (any), and
  an intrinsic call may only trap under a closed false flag, as MIR's
  `llvm.intrinsic` row says.

Each op verifies upstream's rule; an ordering, a dtype, or a width a
template's parameter leaves open is judged by the instance that closes
it. Upstream's atomic rmw and cmpxchg rules on orderings are LLVM's,
which the pin reaches only in translation, so the ops leave them to
`check-llvm-translation`. Each rule has a refused case,
`tests/dialect_verifier/pop/{load,store,atomic,fence,external_call,call_llvm_intrinsic}_*`:

| Rule | Op | Check |
|---|---|---|
| AL1 | `pop.load` | an atomic load's closed ordering is one a load takes, and a `syncscope` sits beside an atomic one (upstream's verifier) |
| AS1 | `pop.store` | an atomic store's closed ordering is one a store takes, and a `syncscope` sits beside an atomic one |
| SC1 | atomics | a `syncscope` is a `!kgen.string` constant (`AttrOfType<KGEN_StringType>`) |
| AO1 | atomics | a closed ordering is a `#pop.atomic_ordering<…>`, as the property takes no other attribute |
| RM1 | `pop.atomic_rmw` | it carries its `bin_op` and `ordering` |
| RM2 | `pop.atomic_rmw` | the value is the address's element (`PointerElementType`) |
| RM3 | `pop.atomic_rmw` | the result is the value's type (`AllTypesMatch`) |
| RM4 | `pop.atomic_rmw` | the value is an index, integral, or float `!kgen.scalar` (`UnboundOrArithmeticScalar`) |
| CX1 | `pop.atomic_cmpxchg` | it carries both orderings |
| CX2 | `pop.atomic_cmpxchg` | both values are the address's element (`PointerElementType`) |
| CX3 | `pop.atomic_cmpxchg` | both values are one type (`AllTypesMatch`) |
| CX4 | `pop.atomic_cmpxchg` | the values are an index or integral `!kgen.scalar` (`UnboundOrIndexOrInt`) |
| CX5 | `pop.atomic_cmpxchg` | the result is a `!kgen.struct` of the element and a `!kgen.scalar<bool>` (`TypesMatchWith`) |
| FE1 | `pop.fence` | it carries its `ordering` |
| FE2 | `pop.fence` | a closed ordering is acquire, release, acq_rel, or seq_cst (upstream's verifier) |
| EC1 | `pop.external_call` | its `func` is a closed `!kgen.string` (`AttrOfType<KGEN_StringType>`) |
| EC2 | `pop.external_call` | it yields at most one result (`Optional<AnyType>`) |
| LI1 | `pop.call_llvm_intrinsic` | its `intrin` is a `!kgen.string` constant (`AttrOfType<KGEN_StringType>`) |
| LI2 | `pop.call_llvm_intrinsic` | it carries its `hasSideEffects` (`AttrOfType<I1>`) |
| LI3 | `pop.call_llvm_intrinsic` | `expandPackOperandIdx` names an operand (`verifyPackOperand`) |
| LI4 | `pop.call_llvm_intrinsic` | that operand is a `!kgen.struct` (`verifyPackOperand`) |
| LI5 | `pop.call_llvm_intrinsic` | it yields at most one result (`Optional<AnyType>`) |

`dialect_census --calls`, its registered parts now holding the foreign
ops, round-tripped every foreign op of the corpus but those in bodies
R3089 and R2327 fail first: 13,078 of 13,110 atomics in 1,007 fixtures,
all 123 external calls in 42, and all 76 intrinsic calls in 13, none
refused or invalid. The census counted the forms:

- `atomic`: 6,554 fences and 6,556 `rmw.sub`s, each at a template's
  ordering and scope, each `rmw.sub` through a `!lit.ref` of its value's
  type and into it, each fence's `NoneType` register unread;
- `external_call`: 72 with a result and 51 `void`, none of whose
  registers is read;
- `llvm.intrinsic`: 72 named by a template's expression and 4 by a
  closed string, every flag a closed `Bool`, 71 spreading a pack, and 2
  yielding nothing, unread.

With the foreign ops the whole-program round trip (`dialect_census
--round-trip`) passes on 2,055 of the 2085 counted fixtures, up from
1,027, and none is refused naming a family. The other 30 fail rules
filed before: 11 read a register no instruction defines (R1263), 13 a
compile-time string list typed as the `Array` it materializes as
(R3089), and 6 a kept compile-time register typed by its callee's
parameter (R2327). `tests/dialect_test.rs` round-trips five fixtures'
foreign ops and a printing program whole through `Compiler`.

## Verification per slice

- `cargo build`, and `cargo build --features pliron-dialect`.
- The AGENTS.md Clippy command, which lints `mojito-dialect` with the rest
  of the workspace.
- The slice's named tests (`cargo nextest run -p mojito-dialect`) and the
  isolation test (`cargo nextest run --test backend_isolation_test`).
- The heavy sweep and the full suites are the nightly gate's.
