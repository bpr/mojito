# Mojito Roadmap

The single task tracker: an ordered checklist of **unfinished** work we
intend to do. Two kinds of entry leave this file. Completed work goes to the
supported surface in [`docs/features.md`](features.md), user-visible history
in [`CHANGELOG.md`](../CHANGELOG.md), and lasting design invariants in
[`docs/architecture.md`](architecture.md). Work we have decided *not* to do —
deferred options, capabilities kept on purpose, and limits that match
upstream — goes to [`docs/non-goals.md`](non-goals.md). North star:
self-hosting, and an implementation that resembles Mojo's own as closely as a
small compiler can — prefer the smallest honest language change that unlocks a
real library pattern, with positive and negative tests. The architectural
distance from Mojo is a gap to close in stages
([`docs/architecture.md`](architecture.md)), not a divergence we have
accepted.

Every entry carries a stable ID (`R12`). An ID is issued once, by
`scripts/roadmap.py new-id`, and is never renumbered or reused, so cite an
entry anywhere — another entry, a probe, a plan, a commit — by its ID. Work
is grouped into tracks, one per heading below, each named by its `Track:`
slug. An entry's position in its track is its priority, and nothing else.

Each entry's **Depends on** bullet names the IDs it needs, or `nothing`. An
entry that merely makes another one easier counts as a dependency, and an ID
no longer on the roadmap counts as done. The work order is computed, never
maintained by hand: `scripts/roadmap.py list [--track T]` walks the open
entries top-down and puts each one's open prerequisites, from any track,
immediately before it, and `scripts/claude_loop.py` follows that order. So
landing, filing, or moving an entry edits that entry alone. The **Model:**
bullet is an estimate, not a sort key. An entry marked *(standing)* is
guidance kept in view, never scheduled.

Next free ID: **R3909**.

## Ordered Work

### Mojo's Pipeline Order: Parametric MIR And One Elaborator

Track: `pmir`.

Mojo checks a parametric body once, keeps it as parametric IR, checks
lifetimes on that IR, and instantiates everything in one elaborator. Mojito
checks every body once, with its parameters symbolic, and `native::mono`
instantiates every generic body below the MIR waist for both backends; the
VM runs concrete MIR only. The staged plan that closed the gap is
[`docs/parametric-mir-plan.md`](parametric-mir-plan.md); the stage each entry
belongs to is named in its title.

Scope: what remains of the plan's stages, and what the pipeline order still
leaves to close. A defect found on the way is filed by its kind; a
divergence from the pin goes to a catch-up track, however small.

Upstream also shrinks each generic body before it instantiates anything,
and Mojito does not yet. The entries below are that stage, staged in
[`docs/pre-elaboration-optimization-plan.md`](pre-elaboration-optimization-plan.md),
which names the upstream pass each one follows. Each is measured by the
`measure` track's counters and checked by its on/off differential.

Upstream's elaborator also never infers a binding: each call names its
callee with the complete parameter application, which it substitutes.
R2625–R2640 stage that, in
[`docs/call-application-plan.md`](call-application-plan.md), one entry per
slice.

MIR's slot ops lower to upstream's stack allocations, GEPs, loads, and
stores in R2866–R2874, one entry per slice of
[`docs/memory-lowering-plan.md`](memory-lowering-plan.md).

Matching the pin's `inline_cost` prices operation for operation is not
this track's work. Those entries live in `measure` (prices and the
unexplained first- and second-run rules) and `mojo-shape` (built-ins the pin
spells as library calls). A session that finds a new price gap files it
there, never here.

### Measure Instantiation And Test The Passes That Shrink It

Track: `measure`.

How much generic instantiation multiplies a program, and proof that a pass
which shrinks it changes no program's behavior. The passes it serves are in
the `pmir` track, staged in
[`docs/pre-elaboration-optimization-plan.md`](pre-elaboration-optimization-plan.md).

- [ ] **R2895 An erased (`_REMOVED_ARG`) instance bound to two of its
  caller's instances keeps its erased struct type, so one operand still
  converts**

  The inliner's splice types an erased callee's struct as the caller's
  instance only when every binding of that struct names one instance.
  - Cause: Mojito's lowered struct types are nominal, where the pin's
    `LowerLIT` makes each struct its fields' `!kgen.struct`, one type for
    every instance agreeing on its fields.
  - Probe: concrete `String.rstrip$ov$StringSpan…` of
    `assets/ok/path_operations.mojo` keeps one `pointer.convert` from
    `!lit.ref<StringSpan[False]>` to
    `!kgen.pointer<StringSpan[_REMOVED_ARG]>`, since its callee takes both
    its own erased span and a concrete one.
  - Probe: `StringLiteral.__lt__` and its siblings, erased, stay
    `StringSpan[_REMOVED_ARG]` when `main` of
    `assets/ok/string_literal_dunders.mojo` inlines them with a
    `StringSpan[True]`, since each body already converts the literal's own
    `StringSpan[False]` to that erased type.
  - Lever: let `sroa`, `mem-2-reg` (the `typed` test of `promotable` in
    `crates/mojito-dialect/src/transforms/mem_2_reg.rs`), and
    `canonicalize`'s round-trip fold take an erased instance and one it
    agrees with (`type_facts::erased_instance_of`) as one type.
  - Found while landing R2893 (2026-12-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3730 A spliced body keeps its instance's origins, so `cse` keeps two
  addresses of one field**

  - Example: `main` of `assets/ok/pointee_places_at_pointer_origin.mojo`. The
    spliced `append` and an indexing of the same list each address field 0 of
    one `List[Pointer[Int, _]]`.
  - Cause: the two addresses have two result types, which differ only in the
    origin the pointer names: a static constant's in one, a local's in the
    other.
  - Find out what the pin's `CSE` compares at that point before choosing a fix.
    Upstream's `LowerLIT` has erased the origins by then.
  - No program's output is known to depend on it.
  - Found while planning R3559 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2523 Concrete instructions grew by 306273 instructions (+5.48%) over batch 4**

  The elaborated corpus grew past `scripts/run-batches`' `--max-growth`, and the growth was accepted into the baseline.
  - Concrete instructions went from 5588998 to 5895271.
  - Largest per-fixture growth: `benchmarks/compile/collections_many.mojo` +10117, `assets/ok/nested_operands_type_once.mojo` +4345, `assets/ok/for_destructuring_targets.mojo` +2519, `assets/ok/simd_reductions_int.mojo` +1786, `assets/ok/simd_reductions_float.mojo` +1748, `assets/ok/iterator_bounds.mojo` +1741, `assets/ok/template_method_subscripted_receiver.mojo` +1728, `assets/ok/comptime_for_tuple_elements.mojo` +1669, `assets/ok/comptime_for_display_over_binder.mojo` +1454, `assets/ok/comptime_for_named_collection.mojo` +1410.
  - Batch entries: R2024 R2207 R2208 R2210 R2211.
  - Commits since the last baseline refresh: `c84a82bf3..HEAD`.
  - Ratchet log: `target/run-batches/20261120-073546/batch4-ratchet-repair2.log`.
  - Accepted into the baseline by `scripts/run-batches`; fix it in a regressions pass (fix the pass that stopped folding, not the lowering).
  - Filed by `scripts/run-batches` (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2522 1 fixture stopped elaborating after batch 4**

  The instantiation ratchet finds `assets/ok` fixtures that elaborated at the last baseline and now fail to compile; the baseline records them as failed, so this entry is all that tracks them.
  - Probe: `assets/ok/list_contiguous_slice_view.mojo` (failed: run error: Elaboration error: unsupported concrete MIR that does not verify after the post-elaboration pipeline: MIR function 'main': binding of Span$mono$Vfalse$TInt[false, Int] to a slot of type Span$mono$Vtrue$TInt[true, Int]).
  - Ratchet log: `target/run-batches/20261120-073546/batch4-ratchet-repair2.log`.
  - Filed by `scripts/run-batches` (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2465 Concrete instructions grew by 671027 instructions (+13.81%) over batch 3**

  The elaborated corpus grew past `scripts/run-batches`' `--max-growth`, and the growth was accepted into the baseline.
  - Concrete instructions went from 4859573 to 5530600.
  - Largest per-fixture growth: `benchmarks/compile/collections_many.mojo` +3732, `assets/ok/path_operations.mojo` +2653, `assets/ok/file_handle_roundtrip.mojo` +2076, `assets/ok/index_list.mojo` +2073, `assets/ok/tempfile_mkdtemp.mojo` +1980, `assets/ok/simd_pow_dunders.mojo` +1859, `assets/ok/file_descriptor_stdout_order.mojo` +1750, `assets/ok/simd_symbolic_surface.mojo` +1749.
  - Batch entries: R2203 R2204 R2205 R2206 R1665 R2196.
  - Commits since the last baseline refresh: `cfae748c2..HEAD`.
  - Ratchet log: `target/run-batches/20261120-073546/batch3-ratchet-repair1.log`.
  - Accepted into the baseline by `scripts/run-batches`; fix it in a regressions pass (fix the pass that stopped folding, not the lowering).
  - Filed by `scripts/run-batches` (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2193 Concrete instructions grew 4.49% over batches 5 to 7**

  The elaborated corpus grew from 4,572,727 to 4,778,195 concrete
  instructions (+205,468) between the batch-4 baseline (d024d953f) and
  the batch-7 refresh, across 1,736 shared fixtures, 1,733 of which moved.
  - Concrete functions grew 66,678 to 77,086, and generator instances
    47,067 to 57,438. Template instructions fell 2,086,690 to 2,047,866,
    so the growth is in instances, not in templates.
  - Largest per-fixture growth: `benchmarks/compile/collections_many.mojo`
    +7,320, `list_from_iterable` +1,441, `template_method_pack_struct`
    +1,315, `list_contiguous_slice_view` +1,154,
    `display_argument_built_at_call_setup` +882,
    `template_method_subscripted_receiver` +828,
    `template_method_value_parameter` +803,
    `simd_parameter_default_construction` +790, `comptime_collections`
    +779, and `capturing_lambda_array_display` +739 (all under
    `assets/ok/` but the first).
  - Suspected cause: the by-address calling changes (R1918, R1920, R2180,
    R1420, R1438) add `ref.make`s, result slots, and error-slot traffic
    that SROA, Mem2Reg, and Canonicalize do not yet fold, and more
    instances survive because a callee's address operands keep it apart.
  - Lever: compare the top fixtures' `run --timings` counters at each
    commit after d024d953f, find the pattern the cleanup passes leave,
    and teach the pass to fold it, with a case under
    `tests/dialect_passes/`.
    Keep the lowering, which follows upstream.
  - The growth is accepted in `benchmarks/instantiation.tsv`, so the
    ratchet measures from the larger total. Refresh it again when a fix
    shrinks the total.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2214 Concrete instructions grew 1.49% in batch 8**

  The elaborated corpus grew from 4,789,227 to 4,860,575 concrete
  instructions (+71,348) between the batch-7 baseline (c65a41f57) and
  batch 8's head (6877d13be), across 1,742 shared fixtures, 1,634 of which
  moved.
  - Unlike R2193's growth, this is in the templates: generator
    instructions grew 2,054,121 to 2,106,412 (+52,291) while generator and
    instance counts fell by 19.
  - Largest per-fixture growth, all under `assets/ok/`:
    `display_argument_built_at_call_setup` +510,
    `template_method_bound_display_argument` +371, `simd_cast_matrix`
    +333, `simd_shifts_masked` +333, `simd_reductions_int` +319,
    `display_element_read_at_construction` +316, `simd_dtypes_int_lanes`
    +316, `template_method_subscripted_receiver` +316,
    `simd_floordiv_mod` +308, and `llvm_intrinsic_math` +290.
  - Suspected cause: the declared `VariadicPack` and `VariadicList`
    members replacing builtins (807c45c40, a2f187b81, 6877d13be), whose
    bodies every `print` and `*xs` call now carries until the cleanup
    passes fold them.
  - Lever: compare a top fixture's `run --timings` counters at each
    commit after c65a41f57, then fold what the bundled members leave
    behind in the pass that should remove it. Keep the declared members,
    which follow upstream.
  - The growth is accepted in `benchmarks/instantiation.tsv` (2026-11-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3837 Concrete instructions grew 0.25% while origins and parameters
  became typed attributes**

  `benchmarks/instantiation.tsv` grew by 12454 instructions (4959067 to 4971521)
  over the 2174 fixtures it shares with its last refresh, and 61 functions.
  - Range: `0dc99c07a` (2026-12-29) to `1284751e6` (2026-12-30).
  - 8699 of them come from fixtures with no new function, two to ten each, so a
    few library bodies every program instantiates grew.
  - `tuple_display_collector_call` (+1174) and `generic_struct_instance_dispatch`
    (+588) gained four functions each. The first suspect is R3817, which gives a
    positional collector's elements an origin parameter of the callee's own, so
    calls that shared an instance may no longer do so.
  - Start by comparing the functions `mojito run --timings` counts for those two
    before and after `cdc3f6e9e`.
  - Found by the gate run of 2026-12-30, and accepted into the baseline.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2228 Concrete instructions grew 0.41% with the upstream `DType`
  members**

  The elaborated corpus grew from 4,866,660 to 4,886,656 concrete
  instructions (+19,996) between the batch-8 baseline (295fc7a83) and
  e0da69fc1, across 1,745 shared fixtures, 43 of which moved.
  - Generator instructions grew by about as much (+20,644 in the gate's
    run).
  - Largest per-fixture growth, all under `assets/ok/`:
    `dtype_runtime_surface` +1218, `dtype_library_struct` +1159,
    `leading_dot_parameter_default` +1134, `float16_semantics` +577, and
    a run of +574 over fixtures that print or compare a `DType`
    (`index_list`, `simd_display_builtins`, `simd_write_members`).
  - Suspected cause: 1043bc9fa made every upstream `DType` member a
    `Dtype`, so `DType`'s name, comparison, and predicate members now
    switch over 31 codes instead of 14.
  - Lever: fold a `DType` member applied to a closed dtype at elaboration,
    as upstream folds `DType`'s `@always_inline` members over a constant.
    Keep the members, which follow upstream.
  - The growth is accepted in `benchmarks/instantiation.tsv` (2026-11-15).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2030 The elaborator's cost grows with a template's
  `inlined_cf_scope` wrapper regions and superlinearly with its length**

  Upstream also erases an inlined body's wrapper only after elaboration,
  in `AutomaticInline`'s SimplifyCF, so the elaborator must handle those
  regions cheaply rather than have them removed early.
  - Probe: removing only the builtin callees' wrappers before elaboration
    cut `prepare.elaborate` from 246 to 161 ms on 400 scalar `a < b` sites
    (template blocks 458 to 231, concrete instructions unchanged).
  - Probe: a bare `print` of an `Int` falls from 129 to 116 ms the same way.
  - That removal is not the fix: it breaks `assets/ok/simd_round_members.mojo`,
    since `native::mono::select::tail_asserts` relies on the wrapper to skip
    an inlined callee's assert in a dead tail.
  - Probe: 800 calls of a `@no_inline` function take 274 ms of `elaborate`
    self time against 115 ms at 100, with nothing inlined.
  - Lever: add sub-spans under `elaborate`, then find the per-region or
    per-instruction work in `native::mono` that scales with nesting depth or
    block length.
  - Generator: `N` lines of `if a < b: n += 1` (or `if f(a, b): n += 1`
    with `f` `@no_inline`) in a `main` over `var a = 3`, `var b = 7`.
  - Found while landing R1575 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2031 `drops.elaborate` is quadratic in a block's length**

  Drop elaboration's time grows with the square of the instructions in one
  block, whether or not anything is inlined.
  - Probe: 800 calls of a `@no_inline` function take 67 ms, against 2 ms
    at 100.
  - Probe: 800 scalar `a < b` sites take 128 ms, against 4 ms at 100.
  - Generator: as R2030's.
  - Lever: find the per-instruction scan in drop elaboration
    (`check_lifetimes/destructors.rs` and `destructors/splice.rs`) that
    walks the whole block, and make it incremental. The probes' times
    were MIR's deleted copy's.
  - Found while landing R1575 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2227 `elaborate` self time over a nested tuple display varies
  severalfold from run to run**

  The same binary elaborates `var t = ((((9, 1), 1), …), 1)` in about 2 s on
  most runs and 4 to 30 s on others, with identical counters.
  - Probe: sixteen levels in `main` (then `print(1)`) took 1.9 to 9.2 s
    over fourteen debug runs, on master and with R137's change alike.
  - Probe: twenty-four levels took 2.4 to 16.8 s, and five of five runs
    under lldb finished fast.
  - The slow times come in near multiples of a fast run (3.7, 5.6, 9.2 s),
    as if part of the elaboration repeated.
  - Nested generic structs (`W[W[…]]`) and nested lists of the same depth
    elaborate in steady time.
  - Lever: add sub-spans under `elaborate` (as R2030 asks), then find the
    hash-ordered worklist or lookup in `native::mono` whose order changes
    the work.
  - Found while landing R137 (2026-11-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3022 A `FloatLiteral` argument costs one more at the pin's first
  run than in `inline_cost`**

  A call passing a `FloatLiteral` that the callee converts with
  `pop.float_literal_convert` prices one below the pin, even through a
  concrete `nodebug` callee, and `SIMD.__init__(FloatLiteral)` one more
  beyond that.
  - Harness: the M/H one (R3009), `target/probes/R3018/price.py`.
  - Probes, pin then Mojito: a `nodebug` `flA(value: FloatLiteral) ->
    Float64` building `Float64(mlir_value=
    __mlir_attr[#pop<float_literal_convert<value.value>>])` 6 and 5; a
    `@__transparent_wrapper` `FW` whose `nodebug` initializer does the
    same 6 and 5; `flA` over `[dt]` 8 and 7.
  - Probes through `SIMD.__init__(FloatLiteral)`, pin then Mojito:
    `sinkf(1.0)` 10 and 8, `sinkf(x + 1.0)` 20 and 18, `sinkf(max(x,
    1.0))` and `sinkf(min(x, 1.0))` 20 and 18.
  - Ruled out: `_simd_construction_checks` (a generic `nodebug` calling
    it prices 0 and 0) and the `self = Self(..)` storage (`FW` prices as
    `flA` does).
  - Lever: the operation the pin's splice keeps for the literal argument,
    then `SIMD.__init__(FloatLiteral)`'s extra one, priced in
    `inline_cost` (`crates/mojito-dialect/src/transforms/inline_cost.rs`).
  - Found while landing R3018 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3014 A generic callee returning its `mut` parameter's value
  costs one more in `inline_cost` than at the pin's first run**

  `var s = x` passed to a `nodebug` `gget[dt](mut a: Scalar[dt]) ->
  Scalar[dt]: return a` prices one above the pin. Its concrete twin
  `cget(mut a: Float64)` prices as at the pin, and so does `return a + a`.
  - Harness: the M/H one (R3009), `target/probes/R3019/price.py`.
  - Probe, pin then Mojito: `return gget(s)` 7 and 8.
  - Suspect: `binder_rebinds` charges returning a loaded value as a
    computed one, where the pin's splice may return the parameter's
    value as it passes it through.
  - Lever: probe a generic `return a` over a `read` and a `ref`
    parameter, then price the loaded return in `binder_rebinds`
    (`crates/mojito-dialect/src/transforms/inline_cost.rs`).
  - Found while closing R3009 (2026-12-09), narrowed by R3019.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2107 The pin's first `InlineParametric` does not splice a
  callee whose body calls a plain callee it refuses for size, by a rule not
  yet known**

  At the pin, a `nodebug` `other(x)` holding `sink(d2s(x))` stays a call in
  the first-run body of the `leaf` that calls it, and so does a plain `P2`
  holding two such calls. Mojito splices both there.
  - Harness: R2108's. `d2s(x)` is `e1(x) + e1(x + 1)`, with `e1(x)` `x +
    1`. The pin's first run refuses `d2s` for size, its second admits it.
  - Evidence: `other` + `other2` (`sink(d2s(x + 5))`) in `leaf` is KEPT,
    yet `other3` (three `sink(d2s(..))`) is INLINED at any size. Only if
    the first run leaves `other`, `other2`, and `other3` unspliced does
    the second run splice two sites into `leaf` in the one case and one
    in the other.
  - `leaf` itself is such a callee: the pin decides it only in its second
    run, while Mojito's first run splices it into `gen` though it still
    calls the refused `W`.
  - The rule is not "a body still holding a refused call stays a call". A
    `leaf` holding `sink(BIG(x))`, with `BIG` forty `s += x` refused by
    both runs, is inlined in the second run. Wrapping it in a `nodebug`
    `ob(x)` never counts as a site.
  - So the rule separates `d2s` (refused once) from `BIG` (refused twice).
    Either the first run splices `ob` but not `other`, or neither, and a
    second-run splice bringing in no newly admitted body is not counted.
  - Pin probes to tell these apart: a plain `leaf` priced just under the
    bound in the second run holding one `ob` versus one `other`, `other`
    around a callee refused for a cycle rather than for size, and `d2s`
    reached through a `nodebug` intermediary.
  - Lever: the admission in `splice_call` or the read in `readable`
    (`crates/mojito-dialect/src/transforms/inline_parametric.rs`), given a
    record of what the callee's own run refused. `PackageCallees::staged`
    (`transforms/callees.rs`) reads a package callee as its own first run
    left it (`PackageBodies::generators_at`, `crates/mojito-dialect/src/package.rs`), but no record of what that run
    refused.
  - Pin it with an `assets/type_error` fixture through R2108's trace.
  - Depends on R3011 (a package body's first-run state).
  - Model: Opus, Not Planned.

- [ ] **R2108 The pin keeps a `nodebug` callee its second
  `InlineParametric` spliced two plain callees into, when its caller
  reaches a cycle, by a rule not yet known**

  The pin keeps an instance of a `nodebug` `leaf[n]` that
  `inline-parametric` inlines here. `leaf` reaches no cycle, so R924's
  reach rule does not explain it. Only the pin's trace differs. No output
  does.
  - Skeleton: `@no_inline sink(a: Int)`. The `nodebug` `rec[t]` calls
    `rec[1](x)` under `comptime if t == 0`. `leaf[k]` holds `comptime
    assert k < 3`, then the body below. `gen[n]` holds `_ = rec[1](x)` and
    `leaf[n](x)`, and `main` prints `gen[5](1)`. KEPT means the pin's trace
    carries `("k": 5)`. Pin: `1.3.0.dev2026110105` (`docs/mojo-nightly.md`).
  - Mojito's trace names `gen` in every probe because its first run
    already splices `leaf` into `gen`, so its second run never decides
    `leaf`. The pin decides it in its second run.
  - Working rule, three conditions. (a) The second run splices at least
    two call sites into `leaf`. (b) `leaf`'s price after those splices
    reaches a threshold of about half `INLINE_SIZE_BOUND`. (c) `leaf`'s
    caller reaches a cycle of followed calls and lies on none.
  - Rows for (a) and (b), with `W(x)` `var s = 0; s += x + 1; return s`
    and "+k" for k extra `sink(x)` in `leaf`. `sink(W(x + i))` ×3 is
    KEPT, ×2 INLINED, ×2 +4 KEPT, ×2 +3 INLINED. `sink(W(x))` ×3 is
    INLINED and ×3 +2 KEPT. `W` with `d2s` is INLINED at +0 and KEPT at
    +1. `d2s` ×2 is KEPT. `W` ×1 is INLINED at +6, +10, +40.
  - Fitting an additive size to those flips, in units of one `sink(x)`:
    `sink(W(x + i))` costs 5, `sink(W(x))` 4, `sink(d2s(x + i))` 8, and
    the threshold is about `leaf`'s base + 14.
  - Rows for (c). `gen` reaching `rec` through a plain `@always_inline` or
    `nodebug` intermediary, or holding it after `leaf[n]`, is KEPT, and so
    is a `gen` itself `@always_inline` or `nodebug`. `rec` reached through
    `@no_inline` or a self-recursive plain `def`, `gen` calling itself,
    `rec` in `main`, or no `rec` is INLINED. A `gen` holding `_ = BIG(x)`,
    refused for size, is INLINED: the condition is about cycles.
  - R924's `print()` probe is this shape: `print`'s literal defaults are
    plain `StaticString` conversions.
  - Explain before matching. Only `-O3` shows the effect, and the pin's
    IR is not observable. Its binary names `kgen.recursive_inlined_form`
    and MLIR's `!inline_history`, which may carry condition (c). Its pass
    timing shows `ApplyInliner` just before the second `InlineParametric`.
  - Lever: the reach test of `program_readable`
    (`crates/mojito-dialect/src/transforms/inline_parametric.rs`), and
    `PackageCallees::readable`'s `PackageCycles::Reached` arm
    (`transforms/callees.rs`) for a package callee.
  - It needs a caller-side reach set over every row, which `bottom_up`
    lacks (its `reaching` holds followed rows only), and a count of the
    sites spliced since the last `mem-2-reg`, the length of the run's
    records (`InlineParametricRun::fresh`).
  - Fixture: an `assets/type_error` twin of
    `always_inline_nodebug_reaches_cycle_kept.mojo` with `sink(W(x + i))`
    ×2 +4, beside its INLINED counterpart at +3.
  - Depends on R2107 (which sites the second run splices) and R2057
    (second-run prices of cleaned bodies).
  - Model: Opus, Not Planned.

### Native Backend

Track: `native`.

The ABI-bump collector is last whatever else moves, because it batches every
change that needs a new `MJRT_ABI_VERSION`.

- [ ] **R2325 The native backend's contextual-rejection test expects a
  diagnostic the lowering through the dialects does not give**

  `pliron_backend_test::unsupported_constructs_produce_contextual_diagnostics`
  asserts its one case, `sp(q[])` over a SHARED `Pointer` (R2432), names
  `AddressSpace.shared`, "`ref` or `mut` argument", and `R2432`. The
  lowering through the dialects refuses it without naming any of them.
  - Probe: `run --backend pliron` on the case with a `main` stops with
    "unsupported the argument 0 of a call in `main`, whose type converts
    to other than the one the call passes", where the VM prints `6`.
  - Site: `pass_at` in
    `crates/mojito-pliron/src/kgen_to_llvm/lower_kgen_to_llvm/calls.rs`.
  - Fix: refuse a `ref` or `mut` argument in a non-generic space by name
    there, as `lower_global_pop_to_llvm/externs.rs` does at the C
    boundary (R2432), or retarget the test's phrases.
  - Found while landing R2321 (2026-11-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2434 A reference the emitter forms over a place drops the place's
  address space**

  `ref.make` over a place reached through a pointer in
  `AddressSpace.shared` types its register as a generic `ref`, where
  upstream's `!lit.ref` carries the place's space.
  - Probe: `sp(q[])`, with `q` a SHARED `Pointer[Int]` and
    `def sp[a: AddressSpace](ref[_, a] x: Int)`, gives `%r8: ref {referent:
    Int, ...}` with no `address_space` in `emit-mir`. The checker deduces
    `a = SHARED` from the same place.
  - Native lowering builds that register's value as `ptr addrspace(3)`, so
    Pliron reads a lowered value's space rather than the register type
    (`emit.rs::require_generic_at_boundary`).
  - Cause: `place_handle_ty` (`crates/mojito-dialect/src/place.rs`) and the
    emitter's other builders of a `RefType` leave the space generic.
  - Lever: give a handle the space of the last pointer or reference its
    place goes through, as `Checker::place_address_space` does for the
    checker.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2432 A `ref` parameter or `ref` result in a non-generic address
  space has no MIR space, so Pliron rejects it at the call boundary**

  Natively, a `ref`/`mut` argument, a `ref` result, an indirect-call `ref`
  contract, or an `external_call` pointer in `AddressSpace.shared` fails
  with "... whose native ABI records no address space (R2432)". The pin
  passes and returns `ptr addrspace(3)` there.
  - Probe: `@no_inline def get(self) -> ref[Self.o, Self.a] Int` over a
    SHARED `Pointer` field, then `print(w.get())`, prints `3` at the pin
    and on the VM.
  - Probe: `@no_inline def sp[a: AddressSpace](ref[_, a] x: Int)` called as
    `sp(q[])` over a SHARED pointer prints `6` at the pin.
  - Probe: `@no_inline def bump[a: AddressSpace](mut x: Int)` called as
    `bump[AddressSpace.shared](q[])` prints `4` at the pin. How the pin
    lowers that `mut` argument is not yet probed with `--emit llvm`.
  - Pinned by `pliron_backend_test::unsupported_constructs_produce_contextual_diagnostics`.
  - Cause: a declaration's `ref` argument and `ref` result types hold
    their space, which the native signature does not read.
  - Lever: `module_env.rs::declare_function`, the call operands, closure
    thunks, and the `calls.rs` contract ABI read the space off the declared
    `!lit.ref`.
  - Depends on R2434 (a caller's register must carry the space it passes).
  - Model: Opus, Planned.

- [ ] **R2093 Natively, a typed error with fields raised across a call
  stops the backend**

  Problem: a `@no_inline def f(x: Int) raises Bad -> Int` that raises
  `Bad(x)`, a struct with one `Int` field, caught by `try: print(f(1))
  except e: print(e.code)` stops natively with "unsupported an error slot
  in `f` of a typed error `Bad` with fields, which the outcome carries no
  value of (R2093)", where the VM and the pin print `1`.
  - Site: `held_error` in
    `crates/mojito-pliron/src/kgen_to_llvm/lower_kgen_to_llvm.rs` refuses
    a raise edge into, or an error return out of, the slot of a typed
    error with fields, where it lands a fieldless one (R3209).
  - Cause: the outcome's `MjError` takes only an `Error`, a `String`, or
    a fieldless error, so the error payload must become the function's
    error type, as upstream's by-reference error argument is
    (`native::layout::outcome_layout`, `docs/native-abi.md` §Errors).
  - A raise that inlines into its handler never crosses an outcome and
    runs natively.
  - Probe: `@no_inline def f(x: Int) raises IOError: raise
    IOError(.not_found, "nope", operation="open")` stops natively in `f`
    the same way, even when its caller `def g(x: Int) raises: f(x)`
    converts the error to `Error`, where the VM and the pin print `open:
    nope`.
  - Probe: `tests/dialect_lowering_test.rs`
    `a_native_compile_through_the_dialects_refuses_by_name` pins the
    refusal over `TYPED_ERROR_PROGRAM`, and must take another refusal
    once this lands.
  - Probe: `tests/evaluator_test.rs`
    `try_binds_the_typed_common_type_its_raises_unify_to` and
    `typed_except_clauses_route_errors_with_fields` already run natively,
    their raises inlined. Move them into
    `assets/ok/try_unifies_raised_error_types.mojo` and
    `assets/ok/try_typed_except_clauses.mojo` with this entry.
  - Found while landing R1152 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1450 An `Int`-literal constant two inlined instances share
  fails native verification**

  `assets/ok/simd_symbolic_surface.mojo` stops in the native backend
  ("builtin.integer or its vector element type does not implement
  interface", at its `inferred_lane(Float32(1.5), Float32(2.0))` call),
  where the VM prints its golden and the parity manifest says
  `exe-differential`.
  - It fails at HEAD before R662 too.
  - Concrete `main` has one `const int_literal(1)` register that the
    inlined `Int32` and `Float32` bodies of `a * b + 1` both add, so the
    `Float32` add reads an integer constant.
  - It takes both instances of `inferred_lane[dt]` and of a second
    generic (`rebound[dt]`, whose `comptime lane = dt` body adds
    `Scalar[lane](1)`) to show; either call pair alone runs.
  - Lever: find the pass that shares the literal across the two bodies
    (`cse` after `automatic-inline` is the first suspect), or type the
    literal at each use as upstream's literal conversion does.
  - Probe: `print(v[2])` over an `int32` vector, then `f[3] *= 2` over a
    `float32` one, fails the same way with no generic at all: `cse` merges
    the index `2` and the multiplier `2` into one `int_literal(2)`, and
    Pliron's `reg_value` caches a pending literal at its first use's type
    (`cache_lazy`), so the `float32` multiply reads an `Int`.
  - Found while landing R662 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1706 An `OptionalReg` over a parametric function type has no
  native layout**

  `var o: OptionalReg[_B] = None` over `comptime _B = def[dtype: DType,
  width: SIMDLength, //](SIMD[dtype, width], SIMD[dtype, width]) thin ->
  SIMD[dtype, width]` prints `False` on the VM and at the pin, and is
  rejected natively with "type has no native layout yet".
  - `docs/native-abi.md` gives a generic function's type no representation, so
    `Variant[NoneType, G]` has no layout.
  - Upstream lays out a `!kgen.generator` value. A layout for one here is
    the lever.
  - A `comptime if` over such a value folds on the VM's compile-time
    evaluation and already runs natively (`assets/ok/std_plugin_hooks.mojo`).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1265 pliron 0.20.0's DCE panics when it queues one block
  argument twice**

  pliron's `DCEPass` queues each operand of an erased op or dead block
  argument once per occurrence, and erasing a block argument a second time
  panics in `Value::find_index`.
  - A dead phi whose edges carry one block argument twice, which
    `mem-2-reg`'s region values now leave in `match` lowering
    (`assets/ok/match_sequence_fixed_length.mojo`), was the first shape.
  - Mojito's `EraseDeadBlockArgs` (`crates/mojito-pliron/src/pipeline.rs`)
    erases every dead argument before DCE runs, so none starts the chain.
  - A dead op with one block argument as two operands, or a dead argument
    an erased op exposes whose edges repeat a block argument, still
    panics.
  - The maintainer fixed it upstream as #332 (2026-12-12). No release
    carries it yet.
  - Done when a Pliron release carries the fix and Mojito moves to it.
    The entry then asks whether `EraseDeadBlockArgs` is still needed.
  - Found while landing R927 (2026-10-21).
  - Waits on a Pliron release carrying #332.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3109 `index` is the gap type `mojito.index`, since Pliron 0.20.0
  has no builtin `index`**

  Mojito builds only against a Pliron release, so the dialect types
  `IndexType` as its own `mojito.index` (`crates/mojito-dialect/src/mojito.rs`),
  where upstream's is MLIR's builtin `index`.
  - Upstream has no fix proposed. The owner's branch for one was deleted
    on 2026-12-12.
  - Done when a Pliron release carries `builtin.index` and Mojito moves to
    that release. Then use `pliron::builtin::types::IndexType` and delete
    `mojito.index`.
  - The same move brings two `master` API changes the dialect was ported
    off on 2026-12-12: `SideEffects::has_self_side_effects` (#319) for
    `has_side_effects`, and `Operation::new_op` (#310) inside
    `hlcf::ops::new_op`.
  - Waits on a Pliron release with a builtin `index` type.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3162 Natively, code inlined from a library callee is located at
  the call, not at its own `std` lines**

  The backend locates only the sources `CompileOptions.sources` names, and
  the CLI passes the main file alone. A frame of an op's call-site chain
  whose span lies in a `std` file does not locate, so its code sits at the
  call. The pin keeps such frames under `inlinedAt`, at their
  `Mojo/stdlib/std/...` lines.
  - Probe: `emit-mir` of `assets/ok/always_inline_small_calls.mojo` shows
    `callsite { callee: "StringSpan.__init__…" }` frames in `std` files
    inside `print`, and `llvm-dwarfdump --debug-info` of its exe has no
    inlined subroutine for them.
  - Lever: register the compilation's source texts (`Compiler`'s
    `SourceTexts`, the bundled `std` included) in `CompileOptions.sources`
    under package-relative labels, so `dwarf_file_label` embeds no build
    path.
  - Found while landing R1074 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3163 Natively, a subprogram is named by its symbol, where the pin
  names it by its source name at its `def` line**

  The pin's `DISubprogram` for a plain `@always_inline` `plain` is
  `name: "plain"` with the mangled `linkageName` and its `def` line, for
  the function and for each of its inlined frames. Mojito's function
  subprogram is `mj_plain` at its first located op's line. An inlined
  frame's is the MIR symbol at line 0 with no linkage name.
  - The function half is Mojito's: give each `llvm.func` a `Named`
    location of its source name over its `def` span. pliron-llvm reads it
    as the subprogram's name and line, the symbol as its linkage name.
  - The lowering through the dialects needs the same: the importer leaves
    a `kgen.func` unlocated, and `convert-debuginfo-to-llvm` drops a
    `Named` location outside an inlined frame.
  - The inlined half is pliron-llvm's: `inlined_subprogram` makes the
    subprogram at line 0 without a linkage name. It needs a Pliron change
    and release (`docs/pliron-future.md`, "Pliron-side work").
  - Probe: `llvm-dwarfdump --debug-info` of the exe of
    `assets/ok/always_inline_small_calls.mojo`.
  - Found while landing R1074 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3164 Natively, a plain `@always_inline` splice leaves no
  instruction at its call at `-O0`**

  The pin emits `call void asm sideeffect "nop"` at the call's location
  for each plain splice at `-O0`, and none for a `nodebug` one. Mojito
  emits nothing there, so a line whose only call was a folded plain
  splice has no instruction to break on.
  - Probe: `clamp(5, 1, 3)` folds to a constant in Mojito and at the pin
    (`assets/ok/always_inline_small_calls.mojo`), and only the pin's
    `nop` is left at the call.
  - Lever: find the upstream op that leaves the marker at a splice, splice
    it at the call, and lower it to the `nop`.
  - Found while landing R1074 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3165 Natively, a call is located at its callee's name, where the
  pin locates it at its `(`**

  For `sink(plain(7))` the pin's call column is that of the `(` after
  `plain`, and Mojito's is that of `plain`, the start of the call
  expression.
  - A call op's location is its call expression's span, which starts at
    the callee.
  - Lever: locate a call op at its argument list's `(`, after checking
    what reads the op location's start.
  - Probe: `DW_AT_call_column` of an inlined `plain` in
    `llvm-dwarfdump --debug-info`, against the pin's `-g1` output.
  - Found while landing R1074 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R987 Native code drops every function's inline level**

  A `nodebug`, `builtin`, or `always` callee the elaborator leaves as a
  call, such as `List.__len__` reached through `len`, stays an ordinary
  LLVM call, and a `never` callee is not marked `noinline`.
  - The concrete program still holds 868 `List.__len__` and 523
    `Span.__len__` instances, reached through trait-bound calls that only
    the elaborator resolves.
  - Confirm the attributes the pin's LLVM IR carries for each level, then
    emit them from the declaration's `inline` in Pliron's function
    lowering.
  - Done when a `--backend pliron` `.ll` of a `len(xs)` probe marks
    `List.__len__` as the pin does and the parity lane is unchanged.
  - Found while landing R939 (2026-10-15).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2039 Natively, scalar `Float32` and `Float16` arithmetic computes
  at f64 and rounds, where upstream emits it at the lane width**

  `Site::binary`
  (`crates/mojito-pliron/src/kgen_to_llvm/lower_pop_to_llvm/arith.rs`)
  widens a scalar `Float32` or `Float16` `+`, `-`, `*`, or `/` to f64,
  operates, and truncates, while the pin writes one `fadd float`. A `pop`
  op's fast-math flags land on the f64 instruction.
  - The result is the same: f64 holds more than twice either lane's
    precision plus two bits, so a basic operation rounded twice equals one
    rounded once. This is shape, not semantics.
  - The same function already computes `Float32` vectors at the lane
    width. `Float16` vectors widen too.
  - Probe: `compile --backend pliron --emit ll` over `@no_inline def
    add32(a: Float32, b: Float32) -> Float32: return a + b` writes
    `fpext`, `fadd double`, `fptrunc`, where the pin writes `fadd float`.
  - Probe: the same over `Float16` lowers through `double`, where the pin
    writes `fadd half`.
  - Found while landing R1600 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2059 A run-time `llvm.trap` has no outcome in the native
  runtime-error contract**

  A program reaching ``__mlir_op.`llvm.intr.trap`()`` (upstream's
  `_abort_base`) crashes at the pin with "execution crashed". The VM reports
  it as `RuntimeError::Abort("trap")`, while the native program dies by
  LLVM's trap signal, so no `assets/runtime_error` fixture can pin it.
  - The parity sweep (`tests/heavy/main.rs`) maps a VM `Abort` to
    `TrapCategory::Abort` and asserts that category's exit code and
    message, but a signal leaves no exit code.
  - `TrapCategory` (`crates/mojito-pliron/src/lib.rs`) and
    `docs/native-abi.md` have no hardware-trap outcome, and `RuntimeError`
    no variant for one.
  - Fix: give the VM a trap error, the contract a signal-terminated
    category the sweep accepts, then add the fixture with its parity and
    `assets-mojo-errors.tsv` (`trap agree`) rows.
  - Probe: `from std.os.os import _abort_base`, a `pick(n: Int) -> Int`
    returning `n` when positive and ending in `_abort_base()`, and `main`
    printing `pick(2)` then `pick(0)`.
  - Probe: the same `pick` ending in `std.os.abort()`, upstream's
    no-argument `abort`, which traps through `_abort_base()`.
  - Found while landing R799 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3633 `mojito compile` has no `--sanitize address`, so nothing
  reports a native read of freed memory through a plain `p[]`**

  The pin's `mojo build --sanitize address` stops on such a read with
  `heap-use-after-free`. An ordinary build checks nothing on either side,
  which stays as it is (`docs/non-goals.md`, "The native backend does not
  check a plain `p[]` of a freed pointer").
  - Probe: `assets/runtime_error/allocation_use_after_dealloc.mojo` prints
    a value natively, even linked by `write_executable_sanitized`
    (`crates/mojito-pliron/src/emit.rs`).
  - Two causes, and the probe is caught only with both fixed (tried by hand
    on its LLVM text, 2026-12-25).
  - No function carries LLVM's `sanitize_address` attribute, so clang
    instruments no generated code. Upstream adds it to every defined
    function (`attachInstrumentationAttributes`, `ObjectCompiler.cpp`).
    `stamp_target_attributes`
    (`crates/mojito-pliron/src/lower/module_env.rs`) is the matching site.
  - The runtime holds a freed block in its own quarantine (`retire`,
    `crates/mojito-runtime/src/lib.rs`), so AddressSanitizer never sees the
    free. A sanitized program must release it at once, as upstream's
    startup switches to the system allocators
    (`KGEN_CompilerRT_SetAsanAllocators`).
  - Prefer a runtime that detects AddressSanitizer itself: a new exported
    symbol needs an `MJRT_ABI_VERSION` bump, which belongs to R18.
  - The flag also defines `__SANITIZE_ADDRESS` as `1`, and every other
    build defines it as `0`. The pin's `std.sys.compile.SanitizeAddress`
    reads it, and Mojito's library has no such constant yet.
  - Reject `--sanitize thread`, and the flag on `run`: the pin's `mojo run`
    accepts it and then fails to link.
  - The heavy sweeps' sanitized runs share this link, so today they check
    the runtime's allocations and no generated load or store. Run them
    once instrumented, and file what they find by cause.
  - Their runtime-error half expects Mojito's trap and no AddressSanitizer
    report, so a use after free there needs a new expectation.
  - Test: the probe, built with the flag, reports `heap-use-after-free`,
    and a program that frees correctly runs clean.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R936 A program cannot declare a native root with `@export`**

  Upstream's `@export` marks a function as a root of its
  `EliminateDeadSymbols`, but Mojito rejects the decorator.
  - A native entry compiled by name (the scalar sweep's `compute`) stays
    live, and is a root of the elaboration, only because its caller passes
    `Compiler::with_exports`.
  - Confirm at the pin which `@export` spellings it accepts, then accept
    those, record the flag on the function's declaration, and root the
    pass and `kgen::module::elaboration_roots` at it as well as at the
    compilation's exports.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3143 Natively, a stack allocation's lifetime markers lower to
  nothing, where the pin emits LLVM's lifetime intrinsics**

  MIR's `pop.stack_alloc.lifetime.start` and `.end` (R3119) reach the
  native backend, whose `lower-pop-to-llvm` drops them (`Form::LifetimeMarker`
  in `crates/mojito-pliron/src/kgen_to_llvm/lower_pop_to_llvm/memory.rs`),
  so every alloca lives its whole frame. The pin's `pop` lowering emits
  `llvm.lifetime.start` and `llvm.lifetime.end` for them, which lets
  LLVM's stack coloring overlap allocations whose lifetimes do not.
  - Probe: `mojito compile --backend pliron --emit ll` over a body with
    two variables whose lifetimes do not overlap has no
    `llvm.lifetime` call.
  - Lever: lower each marker to the intrinsic over each operand's
    alloca, with the alloca's size, and gate the parity sweep at
    `--native-opt release`, where stack coloring runs.
  - Precondition: every allocation that holds a value has a start
    before it, or no marker at all (R3144).
  - Found landing R3119 (2026-12-14).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on R3144.
  - Model: Opus, Not Planned.

- [ ] **R3733 Natively, each checked pointer access scans the runtime's whole
  allocation table**

  `mjrt_pointer_status`, `mjrt_alloc`, and `mjrt_free`
  (`crates/mojito-runtime/src/lib.rs`) search `ALLOCATIONS`, 16,384 slots, from
  end to end, so a program pays for the table's size and not for what it
  allocated.
  - Measured with the table empty: 10 us a `mjrt_pointer_status` call in the
    release runtime, and 183 us in the dev one.
  - Probe: `total += String(i).byte_length()` over `range(20000)` allocates
    nothing and runs for 146 s natively, with the dev runtime.
  - Fix: find the record by address, in an ordered index that stays out of the
    process heap, as the table does. Stopping at the last slot used is a first
    step, and is enough for the probe.
  - The exported functions keep their signatures, so no `MJRT_ABI_VERSION` bump
    is needed.
  - Found when `pliron_backend_test` timed out in `scripts/smoke --suites` on a
    busy machine (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R18 Native runtime ABI bump: land every change that needs a new
  `MJRT_ABI_VERSION` together**

  Problem: each item below changes the native runtime ABI, so it needs an
  `MJRT_ABI_VERSION` bump and a normative `docs/native-abi.md` decision.
  They ship as one bump rather than one each.
  - Vector arguments and results never reach a register. A multi-lane
    SIMD value passes by pointer and returns through the sret
    out-pointer, so the caller's argument slot and the callee's result
    slot are addresses and never promote.
  - Local slots do promote, so that cost is confined to call boundaries:
    a `SIMD`-taking kernel reloads its parameter from memory.
  - The fix is to classify multi-lane SIMD as an LLVM vector in the
    function signature. Design record:
    `docs/notes/native-simd-pliron-assessment.md` §Recommended
    Representation Boundary.
  - The lane-index trap has no category of its own. An out-of-range lane
    index exits natively with the `unhandled error` category, while the
    VM raises `SIMD lane index … out of range`.
  - The fix is a dedicated trap category in `mojito-runtime`. Until then
    the parity harness cannot map the VM error, so the trap is pinned by
    `tests/pliron_opt_regression_test.rs` instead of an
    `assets/runtime_error` fixture.
  - Lifecycle trace kind 2 (`rt_abi::TRACE_CONSUME`) has no emitter
    since `lower-lit` erases `consume.var` (R2830): retire it from
    `rt_abi.rs`, `mojito-runtime`'s `trace_kind_name`, the `mjrt_trace`
    row of `docs/native-abi.md`, and its `tests/native_abi_test.rs` pin.
  - Trap category 2 (`rt_abi::TRAP_POW_EXPONENT`) has no emitter since
    `**` became `SIMD.__pow__`'s body: retire its runtime message row,
    its `docs/native-abi.md` entry, and its `tests/native_abi_test.rs`
    pin.
  - Three runtime rows are dead code the bump should delete:
    `mjrt_fmt_i64`, `mjrt_fmt_u64` (integer display moved to the bundled
    `_int_digits`/`_uint_digits` Mojo bodies, 2026-09-12) and
    `mjrt_repr_string` (`repr` of a String moved to the compiled
    `String.write_repr_to`, same day). Nothing emits calls to them; the
    rows, the runtime implementations, and their `docs/native-abi.md`
    entries all go together.
  - `mjrt_read_line` and `mjrt_write_stdout` have no caller since `input`
    became the library body over libc `read` (R2728): delete both rows,
    their runtime implementations, the stdin-failure trap category, and
    their `docs/native-abi.md` entries.
  - R1799 already moved a one-field `TrivialRegisterPassable` struct's
    signature classification to its field (`docs/native-abi.md`
    §Calling convention) without a version bump, since only
    generated code meets it. The bump records that rule change too.
  - A multi-lane `SIMD` lays out aligned like one lane
    (`docs/native-abi.md` §Layout, `LayoutCx::layout_of`), where the pin
    lays it out as LLVM's vector type: `align_of[SIMD[DType.float32,
    4]]()` is `4` against the pin's `16`, and `size_of` of a struct `{UInt8,
    SIMD[DType.float32, 4]}` is `20` against `32`.
  - Probe: `size_of[SIMD[DType.float32, 3]]()` is `12`, where the pin
    prints `16`: LLVM pads a `<3 x float>` to its 16-byte alignment, the
    next power of two of its 12-byte store size.
  - The fix aligns a multi-lane `SIMD` as its LLVM vector, which moves
    every struct layout holding one.
  - R2600 changed `mjrt_read_line`'s contract without a version bump: its
    `MjString` is now the library's owned form, `cap` the buffer's 8-byte
    units flagged `MJ_STRING_FLAG_IS_REF_COUNTED` over a buffer rounded up
    to 8 bytes (`docs/native-abi.md` §The runtime library).
  - An older runtime's `cap == size` reads as a static String, which is
    never freed. The bump records that rule change too.
  - A later task that needs an ABI bump joins this entry rather than
    getting its own.
  - The signature classification changes the native calling convention itself,
    and the ABI version, `docs/native-abi.md`, the runtime, and the parity
    harness all move together.
  - Depends on nothing. Every later change that needs an ABI bump joins this
    entry instead of waiting on it.
  - Model: Opus, Planned.

- [ ] **R2032 Natively, a raising initializer read as a function value
  is unsupported**

  Problem: `var e: def(Int) thin raises -> E = E.__init__` then
  `print(e(2).a)`, over `__init__(out self, k: Int) raises`, prints `2` on
  the VM and at the pin, while the native backend reports "a function value
  of the raising initializer `E.__init__`".
  - An initializer's `out self` is the value's result, so the `invoke`
    thunk (`ensure_thunk`, `emit_thunk_body` in
    `mojito-pliron/src/lower/support.rs`) passes its out-pointer as the
    receiver (`ThunkReceiver`).
  - A raising initializer returns a tagged outcome whose ok payload is
    `None`, while the function type's outcome carries the struct inline.
  - Lever: give the thunk its own target outcome, point the receiver at
    the contract outcome's ok slot, and copy the tag and error across.
  - The rejection is in `check_contract_target`
    (`mojito-pliron/src/lower/calls.rs`).
  - Found while landing R1796 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R435 Natively, `Error` over a local `comptime` string is
  unsupported**

  Problem: `comptime msg = "boom"` then `raise Error(msg)` runs on the VM
  and at the pin, while the native backend reports "unsupported string value
  in register".
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3671 A native build does not know the CPU `razorlake`**

  The pin's LLVM (`db883809348f`, past the 23.1 release) lists one x86 CPU
  that Mojito's LLVM 23.1.8 does not. `scripts/gen-x86-cpu-table` leaves it
  out and says so, so `--target-cpu razorlake` is refused.
  - `Host.cpp` at that commit also returns `razorlake` for Intel family 18
    or later models `0x6`, `0x7`, `0x9`, and `0xa`. `x86_host.rs` needs the
    same arm. No other x86 name changed.
  - With an LLVM that has it, regenerate the table and add the arm.
  - Found at the 2026-12-25 re-pin.
  - Waits on an LLVM release with `razorlake` that Pliron's LLVM backend
    builds against.
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Pliron Dialects Shaped Like Upstream's

Track: `dialect`.

Step 2 of `docs/pliron-future.md`: Pliron dialects shaped like upstream's
`hlcf`, `kgen`, `lit`, and `pop`, built as a shadow beside MIR and checked by
round trip until the emitter built them (R3286) and R3508 deleted the round
trip. The plan is
`/home/bpr/claude/plans/mojito/hlcf-dialect-plan.md`. The decisions and exit
criteria are in `docs/notes/hlcf-dialect.md`, and the dialects live in the
LLVM-free `crates/mojito-dialect`, a required dependency since R3256.

Where the ops' shape differs from upstream's, they carry the difference as a
`mojito` op, type, or attribute, listed in the note's §Gaps. An entry that
closes a gap goes on the `mojo-shape` track, never this one.

An entry's counts credited to `dialect_census` were taken over the corpus by
a tool R3508 deleted, on the date they carry. Count an op again with
`mojito emit-dialect` over `assets/ok`.

Step 2's exit criteria 1 and 2 are met: every `assets/ok` fixture
round-trips (R3111), and every op names a malformed-op test (R3183).
Step 3 is the `lowering` track.

- [ ] **R3182 The inventory's reverse check reads op names from source,
  since Pliron 0.20.0 lists no dialect's ops**

  `every_registered_op_has_an_entry` (`crates/mojito-dialect/src/inventory.rs`)
  collects the crate's whole string literals that parse as a registered op
  of a Mojito dialect, because Pliron 0.20.0 keeps a dialect's op table
  crate-private.
  - An op whose name the source does not spell as one literal (built by
    `concat!`, say) would escape it. None does today.
  - `Dialect::get` and `Dialect::op_ids` (pliron#331) are on Pliron master,
    not in a release.
  - In 0.20.0 a `Dialect`'s `ops` is `pub(crate)`, and the public
    link-time slices (`CONTEXT_REGISTRATIONS`, `OP_INTERFACE_VERIFIERS`)
    hold registration functions and Rust type ids, not op names. No public
    route replaces the source scan.
  - Done when Mojito moves to a release carrying #331: the test compares
    `DIALECT_OPS` with the `op_ids` of every dialect in `DIALECTS`, and
    drops the source scan and the parser probe.
  - Waits on a Pliron release carrying #331.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3158 Pliron's symbols are identifiers and its blocks carry one
  location, so the dialect keeps `mojito_symbol` and fuses argument
  locations**

  MLIR's `sym_name` is any string, and each block argument has its own
  location. Pliron 0.20.0 has neither, so a generator's MIR symbol rides
  beside its legalized `sym_name` as `mojito_symbol`, and a block's one
  location fuses one span per argument
  (`crates/mojito-dialect/src/location.rs`).
  - Upstream has no fix proposed for either (`docs/pliron-future.md`,
    "Pliron-side work", items 5 and 6).
  - Upstream `master` (`c5276ff`, 2026-12-15) has neither:
    `BlockArgument` holds no `Location`, and
    `SymbolOpInterface::get_symbol_name` returns an `Identifier`
    (`[a-zA-Z_][a-zA-Z0-9_]*`). The stand-ins are in place, so no
    Mojito-side work remains until then.
  - Done when a Pliron release carries string symbol names and
    per-argument locations and Mojito moves to it. Then delete
    `mojito_symbol` and the fused block location.
  - Waits on a Pliron release with string symbol names and per-argument
    block locations.
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Lower The Dialects To LLVM Through Pliron Conversions

Track: `lowering`.

Step 3 of `docs/pliron-future.md`: upstream's `LowerToLLVMPipeline` as
Pliron dialect conversions, from the concrete program as `kgen.func` ops to
Pliron's `llvm` dialect. The decisions, exit criteria, and slices are in
`docs/notes/dialect-lowering.md`. The lowering through the dialects is the
production path since R3255 and the only native lowering since R3257.

Where concrete MIR's shape differs from upstream's, a `lowering` session
carries the difference as a `mojito` op, type, or attribute and lists it in
`docs/notes/hlcf-dialect.md` §Gaps, as the `dialect` track does. A MIR
change that would close a gap goes on the `mojo-shape` track and is never a
Depends of an entry here, unless the round trip or the lowering cannot
pass without it.

Its legality check stands in for the maintainer's `check_dialect_legality`
(pliron#337, merged 2026-12-14), a `DialectLegality` walk of ops, types,
and attributes run after a conversion or as a `LegalityCheckPass`, until a
release carries it.

- [ ] **R3223 Pliron does not unique locations, so the lowering's ops hold
  `#mojito.uniqued_loc`**

  MLIR uniques every location in its context. A Pliron 0.20.0 op owns its
  `Location`, call-site chain included, so the import for the lowering
  gives each op a fused location whose one attribute is a key into the
  context (`mojito_dialect::location::uniqued`), and
  `convert-debuginfo-to-llvm` gives each op the owned location pliron-llvm
  reads.
  - `docs/pliron-future.md`, "Pliron-side work", item 8, has the request.
  - Probe: `convert-debuginfo-to-llvm` takes 27 ms on `trait_defaults`
    ×16, 0.05 of the MIR lowering, most of it copying locations out.
  - Done when a release uniques them: delete `UniquedLocAttr`,
    `LocationUniquer`, `uniqued`, and `uniqued_copy`, and its row in
    `docs/notes/hlcf-dialect.md` §Gaps.
  - Waits on a Pliron release with uniqued locations.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3342 The lowering moves a whole vector by `llvm.memcpy`, so a
  multi-lane slot is never promoted at `-O0`**

  The deleted MIR-to-LLVM lowering loaded and stored a `SIMD` value whole,
  so `mem2reg` promoted its slot and a loop carried the vector in a `phi`.
  The lowering through the dialects copies it with `llvm.memcpy`, which
  `mem2reg` does not promote, so the vector stays in memory at `-O0`.
  - The copies are a region argument's `Carrier::Aggregate` in `bind` and
    `edge_operands` (`crates/mojito-pliron/src/kgen_to_llvm/lower_control_flow.rs`).
    A vector is a first-class LLVM type, so it can move by `load` and
    `store`, or as a block argument.
  - Probe: `cargo nextest run --features backend-pliron
    simd_slots_promote_at_o0 -- --ignored`
    (`tests/pliron_backend_test.rs`).
  - Found while landing R3257 (2026-12-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3343 The lowering through the dialects emits no lifecycle trace
  events**

  With lifecycle tracing on, the VM records each drop, raise, and catch,
  and the deleted MIR-to-LLVM lowering emitted the same events from
  its drop and error sites, so a native run's trace matched the VM's. The
  lowering through the dialects emits none, so the trace comparison has
  nothing to compare.
  - `CompileOptions::trace_lifecycle` (`crates/mojito-pliron/src/lib.rs`)
    is read by no lowering. The sites that would emit `mjrt_trace` are a
    drop in `lower_kgen_to_llvm/drops.rs` and the raise and catch
    lowering in `lower_kgen_to_llvm/calls.rs` and `lower_control_flow.rs`,
    all under `crates/mojito-pliron/src/kgen_to_llvm/`.
  - Probe: `cargo nextest run --features backend-pliron
    lifecycle_event_traces_match_the_vm -- --ignored`
    (`tests/pliron_backend_test.rs`).
  - Found while landing R3257 (2026-12-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3199 The legality check is Mojito's own walker, where upstream's
  is Pliron's `check_dialect_legality`**

  pliron#337 adds `DialectLegality` and `check_dialect_legality`, merged on
  master after 0.20.0.
  - Replace `mojito_dialect::dialect_legality`, a port of #337 that R3187
    added with its names, signatures, and messages, by Pliron's module:
    the change is the import in `mojito-pliron`'s `kgen_to_llvm` and its
    `legality.rs`.
  - Waits on a Pliron release carrying #337.
  - Depends on R3187.
  - Model: Opus, Not Planned.

- [ ] **R3291 The dialect ops are defined by hand, where upstream's are
  generated from ODS definitions**

  A generator would write 110 ops, 119 attributes, and 29 types (2027-01-01).
  It would save about 3,000 lines while Mojito holds it, and about 5,500 once
  Pliron does (`docs/notes/dialect-lowering.md` §Definition generator).
  - The part that needs no generator landed on 2027-01-01: interfaces are
    registered, and effects declared, by `macro_rules!` tables.
  - Check first what the release changes in `pliron-derive`, then plan the
    generator and file its slices. It belongs in Pliron if the maintainer takes
    it (`docs/pliron-future.md`, "Recommendation for dialect definitions").
  - The same plan weighs the generator against `macro_rules!` definitions,
    which need no build step.
  - Waits on a Pliron release with bytecode.
  - Depends on R3266 (the last of W3's new ops), R3287 (what is left above
    `lit` once W4 has landed).
  - Model: Opus, Not Planned.

### Move The Waist To The Dialects

Track: `waist`.

Step 5 of `docs/pliron-future.md`: the passes, the elaborator, the VM, and
the ownership checks move from MIR to the dialects, from the native lowering
upward, until the checked program lowers straight to `lit` and nothing is
imported from MIR. The design, the decisions, and one table per stage are in
[`docs/pliron-backend-pivot-plan.md`](pliron-backend-pivot-plan.md), and each
entry names its slice there.

- Stage W1 has the elaborator hand the lowering `kgen.func` ops. The import
  of concrete bodies ended at R3250. R3251 recorded step 3's measurement
  without it. Its limits are not a gate (the owner, 2026-12-18), and
  R3329 found what is left inherent to rewriting in place
  (`docs/non-goals.md`).
- W2 moves the passes over generators, W3 ownership and drops, and W4 the
  lowering of the checked program. W5 alone needs a Pliron bytecode.
- This track holds W1 to W3. W4 is the `waist-w4a`, `waist-w4b-methods`,
  `waist-w4b-closures`, `waist-w4b-collectors`, `waist-w4b-operands`,
  `waist-w4c`, `waist-w4c-tests`, and `waist-w4d` tracks,
  and W5 the `waist-w5` track, so each loop run lands in a day.
- W6 to W10 replace the checked program and its types with the dialects'
  own, in 14 tracks, `waist-w6a` to `waist-w10b`. The owner approved their
  crate edges on 2026-12-25 (decision 10 of the plan). From W9.18 on they need
  packages that hold ops (R3290).
- A slice ports one pass or construct and moves the import above it, so the
  path stays whole and its object files can be compared with the MIR path's.
  "Unchanged" means byte-identical at `O0` over the session's chosen
  fixtures. `tests/heavy/dialect_path.rs` covers the corpus in the nightly
  gate.
- Since R3263 (2026-12-20) every pass after `lower-lit` runs on the
  dialects alone, its golden cases dialect text under
  `tests/dialect_passes`.
- Since R3256 (2026-12-19) the default build holds `pliron`, never LLVM,
  and `run` executes the elaborator's `kgen.func` ops; MIR is the
  pre-elaboration waist (`docs/architecture.md`, "Native Backend
  Contract").

A MIR shape that differs from upstream's crosses as a `mojito` gap, as in the
`dialect` track. A change that would close one goes on the `mojo-shape`
track.

### Move The Waist: Lower The Checked Program To `lit`, Part 1

Track: `waist-w4a`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, its first half: the
dialects stop depending on MIR (R3386, R3387, R3390), and statements,
control flow, assignments,
expressions, accesses, and constructions lower from the checked program to
`lit`. The `waist` track's intro holds the stage's rules. The stage is split
into four tracks so each loop run lands in a day.
Its last entry, the names a `match` aliases to another slot, landed as R3424
(2026-12-23).

### Move The Waist: Lower The Checked Program To `lit`, Part 2a: Method Calls

Track: `waist-w4b-methods`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, the method calls R3282
left: since R3282 (2026-12-21) the emitter builds a call of the method the
check resolved, its operator dunders included, as the `kgen.call`
`call_resolved_methods` makes of the lowering's `call.method`. The labels
and counts below are the R3282 census's, over 14,741 corpus bodies. The
`waist` track's intro holds the stage's rules.
Its last entry, a chained comparison's computed middle, landed as R3432
(2026-12-23).

### Move The Waist: Lower The Checked Program To `lit`, Part 2c: Closures

Track: `waist-w4b-closures`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, the closures R3284 left
(slices W4.9a to W4.9f): since R3284 (2026-12-22) the emitter emits each
closure without storage where its declaration stands, as upstream's
`ClosureEmitter` does (`crates/mojito-emit/src/closures.rs`), its lifted
body beside the enclosing one (`emit_unit`), and calls it by
name or reads it as its `mojito.closure_make`. The analysis both read is
`mojito_emit::closure_analysis`. A capturing closure's storage is built, called, and
read in the enclosing body since R3448 (2026-12-23,
`crates/mojito-emit/src/closure_storage.rs`), and its lifted body, the
storage's method, is framed there since R3449 (2026-12-23). The enclosing
binders a storage declares as its own move to it in the emitted ops since
R3450 (2026-12-23), by the rule MIR's lowering applies
(`mojito_emit::storage_binders`). The storage's synthesized members and its
`__call__` witness are emitted beside the method since R3451 (2026-12-23,
`crates/mojito-emit/src/storage_members.rs`), and a function inflated where
it binds a `def(...)` bound since R3452 (2026-12-23), so no closure
construct is left out. Each closure and storage is declared before any body
since R3453 (2026-12-23, `mojito_emit::declare::nested`). The R3284 census is
`target/probes/r3284x/c2.tsv`.

### Move The Waist: Lower The Checked Program To `lit`, Part 2b: Variadic Collectors

Track: `waist-w4b-collectors`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, the collectors R3417
left: since R3417 (2026-12-22) the emitter builds the `read`
`VariadicPack` a direct call passes its callee's `*args`
(`crates/mojito-emit/src/collectors.rs`), over the rules it shares with
the lowering's fill (`mojito_emit::collector_rules`). The labels and counts
below are the R3417 census's, over 14,741 corpus bodies. The `waist` track's
intro holds the stage's rules.
Its last entry, a pack element an operator computes, landed as R3441
(2026-12-23).

### Move The Waist: Lower The Checked Program To `lit`, Part 2c: Operand Residue

Track: `waist-w4b-operands`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`: operand shapes the
R3417 census reached once `print`'s pack was emitted, where the emitter's
ops differ from the lowering's and the emitter refuses them. The `waist`
track's intro holds the stage's rules.
The seven shapes that read or anchored a value where the lowering does not
landed as R3463, and the stage's small leftovers as R3464 (2026-12-23).
Its last entry, a memory-only `and`/`or` received by address, landed as
R3465 (2026-12-23).

### Move The Waist: Lower The Checked Program To `lit`, Part 3

Track: `waist-w4c`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, its third part, after the
`waist-w4b` tracks. Since R3286 (2026-12-23) the emitter (`crates/mojito-emit`)
builds every body `run` and the package hold, and the lowering to MIR is
deleted. Since R3499 (2026-12-23) a program's own bodies stay in the module the
emitter built until they run, and since R3500 (2026-12-24) a package's bodies
are ops in the package's own context. Since R3504 (2026-12-24) an artifact is
written and read as ops. Its last entry, the elaborator's constructions written
as ops, landed as R3501 (2026-12-24), and MIR's own crate was deleted with
R3510 (2026-12-24). The `waist` track's intro holds the stage's rules.

### Move The Waist: The Front End's And The Backend's Tests Read Ops

Track: `waist-w4c-tests`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, slice W4.11i: the tests that
asserted on MIR assert on ops. A test of what the emitter builds is a case of
`tests/emission/`, in the shape of upstream's `Mojo/test/mojo-parser`: a Mojo
program with the ops it expects written beside it
(`tests/emission/README.md`). The 193 tests of `tests/mir_test.rs`, now
deleted, were ported on 2026-12-24 (R3507, R3511, R3512), and the front
end's others, the elaborator's unit tests, the LLVM lowering's, and the dialect
crate's that day (R3513, R3515 to R3520). A test that asks what functions a
program defines or calls reads its module (`tests/module_ops/mod.rs`).

- [ ] **R3535 A test expects a refusal its fixture no longer makes**

  `elaborating_refuses_an_application_reaching_a_refused_instance`
  (`tests/dialect_test.rs`) fails: `comptime_local_display_applications.mojo`
  elaborates with no refusal, where the test expects "the application of
  `$comptime$main$c…` … which is refused".
  - Find what made the reached instance elaborate. If no program reaches the
    refusal, delete the test, and the refusal with it if it is unreachable.
    Otherwise name a fixture that does.
  - Found while landing R3524 (2026-12-24), and failing before it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Move The Waist: Plan What Is Left Above `lit`

Track: `waist-w4d`.

Stage W4 of `docs/pliron-backend-pivot-plan.md`, its last slice, after
`waist-w4c`: plan what the checked program and its types still hold
beside `lit`. It is a track of its own because its plan files new stages.
The `waist` track's intro holds the stage's rules.
Its one entry landed as R3287 (2026-12-24), which filed stages W6 to W10.

### Dialect Types Below The Check: Foundations

Track: `waist-w6a`.

Stage W6 of `docs/pliron-backend-pivot-plan.md`, its first part. A type is a
Pliron type once the emitter has built it, yet the passes, the verifiers, the
elaborator, and the backends turned it back into a `Ty` to read it. Upstream
has one type. The stage's last entry landed as R3565 (2026-12-27).

- What everything else reads moves first: types, declarations, parameters,
  constants, and places. Then the rules (`waist-w6b`), then the passes and the
  elaborator that ask them (`waist-w6c`), then the backends (`waist-w6d`).
- A caller above the seam that still holds a `Ty`, as the emitter does,
  imports it first.
- A slice leaves the emitted module's text and the object files unchanged. The
  one exception is the order of a commutative operator's operands.
- A slice records its cost and is never gated on it. Only a slowdown of
  several times stops the stage.
- The first entry of each part corrects the part's other entries.

### Dialect Types Below The Check: Rules And Verifiers

Track: `waist-w6b`.

Stage W6 of `docs/pliron-backend-pivot-plan.md`, its second part: the rules
the emitter, the passes, and the backends share. The `waist-w6a` track's intro
holds the stage's rules.

- A rule moves after the rules it reads.
- A rule that takes `Declarations` takes the module's symbol table instead,
  through the lookups of R3540 (W6.3) and R3541 (W6.4). The emitter declares
  before it emits, so its module has the declarations.

### Dialect Types Below The Check: The Passes And The Elaborator

Track: `waist-w6c`.

Stage W6 of `docs/pliron-backend-pivot-plan.md`, its third part. The
`waist-w6a` track's intro holds the stage's rules.

### Dialect Types Below The Check: The Backends

Track: `waist-w6d`.

Stage W6 of `docs/pliron-backend-pivot-plan.md`, its last part. The
`waist-w6a` track's intro holds the stage's rules. Its last entry landed as
R3565 (2026-12-27).

### The Check Types With The Dialects' Types: Foundations

Track: `waist-w7a`.

Stage W7 of `docs/pliron-backend-pivot-plan.md`, its first part. Upstream's
parser types a program with the dialects' own types, behind a thin wrapper
(`ASTType`). Mojito's checker has a lattice of its own, which the emitter
copies.

- The seam moved up through the emitter and the checker and is gone since R3784
  (2026-12-29). The Rust types it converted are gone since R3586 (2026-12-29),
  so a type, a parameter, a value, and an origin each have one form.
- A slice leaves the checker's diagnostics and the emitted module's text
  unchanged.
- The first entry of each part corrects the part's other entries.
- The checker borrows the compile's one Pliron context, `Checker`'s `ctx`,
  since R3566 (2026-12-27), and a checked fact may name a dialect's type since
  R3567, whose crate sits above the dialects.
- The checker reads a dialect's type through `AstType`
  (`crates/mojito-checked/src/ast_type.rs`), upstream's `ASTType`, since R3568
  (2026-12-27). It decides conversions and callable contracts there too since
  R3570 (2026-12-28).
- A package holds what its declarations' ops hold as the dialects do since
  R3571 (2026-12-28), read into each context on first use
  (`mojito_dialect::bytecode`).
- A compile emits its program into one context, and its module is read once,
  since R3735 (2026-12-28), the last entry of this part.

### The Check Types With The Dialects' Types: Expressions And Facts

Track: `waist-w7b2`.

Stage W7 of `docs/pliron-backend-pivot-plan.md`, the end of its second part. The
`waist-w7a` track's intro holds the stage's rules.

- A type expression, an expression, a call, and a checked fact hold their types
  as handles, and a declaration's parameter list is its generator (R3749,
  2026-12-28; R3750 and R3774, 2026-12-29).
- A lowered declaration's types are handles beside the facts no context owns
  (R3762, 2026-12-29).
- A declaration table's row holds each type as an `AstType` alone, and no file of
  the checker names a `Ty` outside its tests, since R3761 (2026-12-29), the last
  entry of this part.

### The Check Types With The Dialects' Types: Origins And Parameters

Track: `waist-w7c`.

Stage W7 of `docs/pliron-backend-pivot-plan.md`, its last part: the checker's
some 1,800 mentions of an origin, and what still holds a parameter or a value as
a Rust value. The checked facts hold the dialects' attributes (R3585,
2026-12-29), and so does a lowered declaration (R3781, 2026-12-29). The rules of
the dialects build the types they name (R3782, 2026-12-29), and
`mojito-comptime` names none of the lattice (R3783, 2026-12-29). Nothing makes a
node of a Rust type, parameter, value, or origin, or the reverse (R3784,
2026-12-29), and those Rust types are deleted (R3586, 2026-12-29). The
`waist-w7a` track's intro holds the stage's rules.

- A parameter expression is an attribute class behind the interface
  `ParameterAttr`, as upstream's are, since R3587 (2026-12-29). A reference to a
  parameter and an unknown value have their classes, and so do the expressions
  over a parameter list since R3786 (2026-12-29), and an operator, an
  application, and an identity since R3787 (2026-12-29), and 15 operations
  upstream has a class for since R3788 (2026-12-29), and the operators over
  literals, a negation, and a difference since R3802 (2026-12-29). An
  exclusive-or and a lane comparison have upstream's opcodes since R3803
  (2026-12-29), and a `//`, `%`, or `**` of an `Int` is the application of its
  dunder since R3804 (2026-12-29). A type, a struct value, a field's read, a
  partial binding, a conformance, and each reflection query have theirs since
  R3789 (2026-12-30), and a type's member, which now names the trait that
  declares it, since R3808 (2026-12-30), and an origin since R3790 (2026-12-30).
  A constant has its own class since R3795 (2026-12-31).
- An entry that adds or removes a class raises the artifact's and the package's
  version, since both spell each class by its name.
- An origin is a class of its kind (R3790, 2026-12-30), the last entry of this
  part.

### Every Compile-Time Value Is An Attribute Class

Track: `waist-w7d`.

Stage W7 of `docs/pliron-backend-pivot-plan.md`, after its last part. A closed
value is an attribute of the class upstream has for its kind since R3795
(2026-12-31), the last entry of this part.

- A class is as R3587 (2026-12-29) made the leaves: a struct that is a
  `ParameterAttr` (`crates/mojito-dialect/src/kgen/attr_interfaces.rs`), behind
  the handle `ParamKey`.
- An entry that adds or removes a class raises the artifact's and the package's
  version, since both spell each class by its name.

### The Check Emits: Bodies And Statements

Track: `waist-w9a`.

Stage W9 of `docs/pliron-backend-pivot-plan.md`, its first part. Upstream's
parser emits a statement's ops as it checks it, and so does Mojito since R3884
(2027-01-01), the last entry of this part (`checker/open_body.rs`).

- The unit handed to the emitter shrinks: a body (since R3868), a statement
  (since R3884), then an expression.
- A simple statement is emitted where its check ends. A compound one is opened at
  its first suite, entered a suite at a time, and closed.
- A statement is final when its check ends since R3869 (2026-12-31).
- A case's commands are planned before its body since R3880 (2027-01-01), and the
  cases of a `match` are checked in the order they are emitted.
- A raise inside a `try` keeps its error in a slot of its own type since R3879
  (2026-12-31), and the handler that takes it converts it after the body.
- A package's bodies come from their checked nodes through the same entry
  points until packages hold ops (W5).
- A straight-line statement is built from its checked node since R3597
  (2026-12-31), an `if`, a loop, a `guard`, and a comprehension's clauses
  since R3598 (2026-12-31), a `try` and a `with` since R3599 (2026-12-31), a
  `match` and every `case` condition since R3600 (2026-12-31), and a `comptime
  if`, `for`, `match`, and `assert` since R3601 (2026-12-31).
- The emitter numbers a body's slots itself since R3602 (2026-12-31), a nested
  function's and a thunk's included, and `mojito-hir` is gone (R3603).
- Each slot is numbered, typed, and declared at its statement since R3874
  (2026-12-31). The order is the one the values are destroyed in, so a slice
  leaves the emitted module's text unchanged, unless it moves a construct to
  upstream's order, as R3869 moved a loop's `else`.
- A body finds each closure and lifted function at the statement that holds it
  since R3881 (2027-01-01).
- A statement is sealed, its closures lifted, and the functions it nests declared
  before the next one since R3882 (2027-01-01).
- The emitter holds nothing of the checked program between two steps of a body since
  R3883 (2027-01-01). A compound statement opens its op, enters each suite, and closes
  (`crates/mojito-emit/src/suites.rs`).
- A nested `def`'s statements are sealed, lifted, and declared one at a time since
  R3896 (2027-01-01), and emitted so since R3897 (2027-01-01).
  A lambda's body is taken whole with the statement that holds it (R3613, R3614).

### The Check Emits: An Expression Is Final When Its Check Ends

Track: `waist-w9b`.

Stage W9 of `docs/pliron-backend-pivot-plan.md`, its second part. A checked
node takes facts after its own check ends, from whatever consumes it, so its
op cannot be built until the statement is done. Upstream's value is final, and
its consumer converts it.

- The rule is that a node whose check has ended takes no fact. A debug build stops
  on a late write since R3604 (2027-01-01) (`checker/emit/checks.rs`), and no fact is
  exempt since R3610 (2027-01-01).
- What a consumer makes of a value is held beside its node, as a `ValueUse`
  (`mojito-checked/src/emitted.rs`), since R3604: its conversion, a copy, a borrow,
  and a temporary's slot since R3605 (2027-01-01), the interiors a write to the
  place ends since R3606 (2027-01-01), how a call takes it since R3607
  (2027-01-01), a consumed receiver's copy since R3608 (2027-01-01), a store
  through its subscript and a condition's test of it since R3609 (2027-01-01), and
  the construction made of a display since R3610 (2027-01-01). A use is erased where
  its value's record is, and is final when its consumer's statement ends.
- A closure's storage is built after its body since R3611 (2027-01-01), as upstream's
  `constructClosure` builds it. A capture its list does not name is bound at the first
  statement that names it.

### The Check Emits: Operands Are Values

Track: `waist-w9c`.

Stage W9 of `docs/pliron-backend-pivot-plan.md`, its third part. Upstream
emits an operand once, as a value in some class (`IRValues.h`), and its
consumer asks the value for the category it needs. Mojito's consumers look
back into the operand's checked nodes to decide how to build it, and move ops
to load it later.

- Every producer gives its value in upstream's classes since R3612 (2027-01-01):
  `AnyValue` and `Operand` (`mojito-emit/src/values.rs`), by
  `Emitter::emit_expr`, loaded by `Emitter::emit_load`. Its consumers still ask for a
  loaded value (`Emitter::operand`). Each entry here moves one family of them.
- None of these needs packages to hold ops.

- [ ] **R3902 A call converts an argument where it is written**

  Slice W9.17b of `docs/pliron-backend-pivot-plan.md`.
  - `rr(a(1), n(2))`, whose first parameter takes an `A` by an `@implicit` conversion,
    prints `A 1`, `n 2`, `W from 1` at the pin, and `A 1`, `W from 1`, `n 2` in
    Mojito. When the later argument raises, Mojito has built a `W` the pin never
    builds.
  - Upstream emits every operand first, in source order. It then converts, copies, and
    defaults by parameter (`emitArgValues`), and loads last.
  - Take each written operand as an `Operand` (`Emitter::emit_expr`), then go over the
    callee's parameters twice, in the order `filled` has.
  - Sites: `calls.rs`, `callables.rs`, `nested_call` in `closures.rs`,
    `conversions.rs`, `collectors.rs`, `keyword_collectors.rs`, `defaults.rs`, and the
    calls of `address_ops.rs`, `variant_ops.rs`, and `mlir_ops.rs`.
  - Trap: a source that owns storage lives across the later arguments, which may
    raise, so it must be in its call-result slot by then.
  - Probes: `conv_order`, `more_order`, `raise_order`, and `own_order` in
    `/home/bpr/claude/probes/r3612`, each beside the pin's output. No corpus program
    tests this order, so the first three become fixtures.
  - R689 is this entry's too. Try the probes of R691, R715, R3425, and R3487, and
    delete each entry whose probes pass.
  - Done when no argument's ops are moved, and the first three probes print what the
    pin does.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3903 A receiver and an operator's operands are read through their
  trees**

  Slice W9.17c of `docs/pliron-backend-pivot-plan.md`.
  - `methods.rs` and `operators.rs` ask what an operand is from its tree: `receiver`,
    `setup_receiver`, `consuming_receiver`, `chain_link`, `contains_call`,
    `bool_call`, `conditional`, and `short_circuit`. Ask its value's class.
  - `own(x if c else y, n(4))` copies in the arm, before `n 4`. The pin copies at the
    call. Upstream's conditional over two places is a reference
    (`mergeCValuesAcrossIfLikeOp`), which its consumer copies.
  - Probe: `cond_val` in `/home/bpr/claude/probes/r3612`.
  - `Emitter::apply_use` refuses a copy over a conditional. It goes once the
    conditional is a place.
  - `rooted_at_value` and `rooted_at_literal` (`walruses.rs`) tell a literal's field
    from a temporary's, which only `receiver` and `member_value` ask.
  - Done when `receiver_core`, `setup_operand`, `tested_operand`, and
    `rooted_at_value` are gone.
  - Depends on R3902 (W9.17b).
  - Model: Opus, Planned.

- [ ] **R3904 A subscript's receiver and indexes are read through their trees**

  Slice W9.17d of `docs/pliron-backend-pivot-plan.md`.
  - `subscripts.rs`: emit the receiver and each index as an `Operand`, and load them
    at the accessor's call.
  - An index no accessor takes at run time is never built. `retire_unpassed` removes
    it today, which is R3423.
  - Done when no read of a subscript uses `CallSetup`. Stores still do.
  - Depends on R3903 (W9.17c).
  - Model: Opus, Planned.

- [ ] **R3905 A store through an accessor pair holds loaded values**

  Slice W9.17e of `docs/pliron-backend-pivot-plan.md`.
  - Upstream's `SubscriptDLValue` holds its receiver and indexes unloaded, and calls
    its getter at each load and its setter at the store. Add `DLValue` to `AnyValue`
    (`values.rs`), over `SubscriptDLValue`.
  - Sites: `stores.rs`, `write_backs.rs`, `walruses.rs`, and `destructuring.rs`. The
    target's operands come before the right-hand side.
  - R1625, R1626, R3467, and R3893 are this entry's too. Try R3462's probes. R3466
    also needs the check, and stays.
  - Probe: `place_order` in `/home/bpr/claude/probes/r3612`.
  - Done when `CallSetup`, `AwaitedSetup`, `walrus_destinations`, and
    `pending_write_backs` are gone, and `place_order` prints what the pin does.
  - Depends on R3904 (W9.17d).
  - Model: Opus, Planned.

- [ ] **R3906 A value's loans are found by walking its expression again**

  Slice W9.17f of `docs/pliron-backend-pivot-plan.md`.
  - `loans.rs`, `view_loans`, `conversion_view_loans`, `reference_places`, and
    `place_chain` walk the tree when a consumer stores the value. Each producer puts
    its loans on the value as it makes it.
  - Probe: `bump(pick(xs[0]))`, where `pick` returns a reference to its argument. The
    emitter ends what `bump` writes after `pick`, the argument's own op
    (`evaluation_invalidation`, `calls.rs`), and not after `bump`. No program is known
    to tell the two orders apart.
  - The seal puts `ValueUse::written` on the value's own node (`append_written`,
    `emitted/seal.rs`). Put it on the use, or on a store's statement, and let the
    consumer end it. Then `called`, `call_sites`, `evaluation_invalidation`,
    `core_invalidation`, and `Load::Element` go.
  - `Emitter::place` and `Emitter::lvalue` are one function in two modes (`Reach`,
    `places.rs`), since `loans.rs` wants a place with no op built. `place` and `Reach`
    go with it.
  - Trap: loans are found after later operands have run. Assert in a debug build that
    both moments give the same loans before the old one goes.
  - Done when `loans.rs` names no node, and the interiors end after `bump`.
  - Depends on R3905 (W9.17e).
  - Model: Opus, Planned.

- [ ] **R3907 A statement hands the emitter a tree of its expression**

  Slice W9.17g of `docs/pliron-backend-pivot-plan.md`.
  - Sites: `stmts.rs`, `iteration.rs`, `comprehensions.rs`, `control_flow.rs`,
    `patterns.rs`, and `thunks.rs`, whose `display_values` holds a tree and can hold a
    node's id.
  - `Operand` keeps its tree only for consumers that still ask it.
  - Done when `expr_tree.rs` is deleted.
  - Depends on R3906 (W9.17f).
  - Model: Opus, Planned.

- [ ] **R3908 An expression's captures, closures, and lifted functions are
  found before it is emitted**

  Slice W9.17h of `docs/pliron-backend-pivot-plan.md`.
  - Four passes walk the nodes first: `named_bindings` (`closure_storage.rs`),
    `take_expression` and `take_statement` (`closures.rs`), the same two and
    `bindings_read` (`comptime_thunks.rs`), and `BodyDeclaration::{statement,
    expression}` (`declare/nested.rs`).
  - Upstream adds a capture at its first use (`addCaptureValue`), and emits a lambda
    where it reaches it. Find each where `Emitter::emit_expr` does.
  - Trap: a lambda in a compile-time argument is never reached
    (`emit_unreached_closures`), and a lifted function must be declared before the op
    that names it. If the declarations need a walk of their own, file that as a
    divergence.
  - Done when only `exprs.rs` names `CheckedExpr`, `CheckedOp`, or `tables.expression`
    in `mojito-emit`. A statement's step still reads its own `CheckedStmt`, until
    R3616.
  - Depends on R3907 (W9.17g).
  - Model: Opus, Planned.

### The Check Emits: Expressions

Track: `waist-w9d`.

Stage W9 of `docs/pliron-backend-pivot-plan.md`, its last part: the check
emits each expression, and the checked program is deleted. It needs packages
to hold ops, since an importer emits a package's bodies from its checked nodes
today.

- [ ] **R3613 An expression typed only to be evaluated leaves records to
  erase**

  Slice W9.18 of `docs/pliron-backend-pivot-plan.md`.
  - Emit it into a temporary block, read the block, and erase it, as
    upstream's `emitExpressionWithoutEvaluatingIt` does.
  - Sites: the 50 calls of an evaluation or a probe, most in `constraints.rs`,
    `statements.rs`, and `comptime_validation.rs`.
  - `Emitter::reopen` lets a checked expression be checked again. Its one caller is
    the end of an evaluation (`close_evaluation`), so it goes too.
  - Done when `probe.rs` and the emitter's undo log are deleted.
  - Depends on R3908 (W9.17h), R3290 (packages hold ops).
  - Model: Opus, Planned.

- [ ] **R3614 An expression is emitted when its statement ends**

  Slice W9.19 of `docs/pliron-backend-pivot-plan.md`.
  - Emit each expression of a source program when its check ends. A fact its
    parent reads comes from the value it returns.
  - Done when the check of a source program builds no expression node.
  - Depends on R3613 (W9.18).
  - Model: Opus, Planned.

- [ ] **R3615 A package's build seals checked nodes for its importers**

  Slice W9.20 of `docs/pliron-backend-pivot-plan.md`.
  - The build's check emits its bodies into the `lit.package` it writes.
  - Delete `emitted/seal.rs` (2,310 lines), `unit.rs`, `closure_uses.rs`, and
    the build's second emission (`library_bodies`, `src/package.rs`), which
    reads the assembled program to compare the packaged bodies with.
    R561 and R611 go with the nodes that named a check's owners.
  - Done when a package holds no checked node.
  - Depends on R3614 (W9.19).
  - Model: Opus, Not Planned.

- [ ] **R3616 The checked program's node tables have no reader left**

  Slice W9.21 of `docs/pliron-backend-pivot-plan.md`.
  - Delete `NodeFacts`, `EmittedNodes`, `CheckedTables`, `CheckedOp`, and
    `fact_store.rs`. `CheckedProgram` keeps the declarations until
    `waist-w10b`.
  - Invariant 4 of `AGENTS.md` then names the module, not the checked program.
  - Done when an expression has one form after the check, its ops.
  - Depends on R3615 (W9.20).
  - Model: Opus, Not Planned.

### Declarations Are Ops

Track: `waist-w10a`.

Stage W10 of `docs/pliron-backend-pivot-plan.md`, its first part. Upstream's
declaration is an op, and a small object beside it (`ASTDecl`) resolves its
signature and body on demand. Mojito's checker has a table for each kind of
declaration, and the emitter writes the ops from them later.

- A slice leaves the emitted module's text unchanged.

- [ ] **R3617 A struct is a row of the checker's `StructInfo`, copied into its
  `lit.struct_decl` later**

  Slice W10.1 of `docs/pliron-backend-pivot-plan.md`.
  - Create the op when the struct's shell registers, with a `StructDecl`
    wrapper that reads its parameters, fields, and members from the op.
  - Correct the entries of `waist-w10a` and `waist-w10b`.
  - Done when `StructInfo` holds nothing the op holds.
  - Depends on R3616 (W9.21).
  - Model: Opus, Planned.

- [ ] **R3618 A trait is a row of the checker's `TraitInfo`**

  Slice W10.2 of `docs/pliron-backend-pivot-plan.md`.
  - As R3617 (W10.1), over `lit.trait_decl`.
  - Done when `TraitInfo` holds nothing the op holds.
  - Depends on R3617 (W10.1).
  - Model: Opus, Not Planned.

- [ ] **R3619 A function's signature is a row of the checker's tables**

  Slice W10.3 of `docs/pliron-backend-pivot-plan.md`.
  - Create the `lit.fn` op when the signature registers. The body's check
    fills its region.
  - Sites: `MethodTable`, `MethodSig`, and the module functions'
    `DeclarationTable`.
  - Done when a call reads its callee's signature from the op.
  - Depends on R3618 (W10.2).
  - Model: Opus, Planned.

- [ ] **R3620 A `comptime` alias is a row of the checker's tables**

  Slice W10.4 of `docs/pliron-backend-pivot-plan.md`.
  - As R3617 (W10.1), over `lit.alias_decl`, for a module's alias and a
    struct's.
  - Done when an alias is read from its op.
  - Depends on R3618 (W10.2).
  - Model: Opus, Not Planned.

- [ ] **R3621 A conformance is recorded in a table, then written as an op**

  Slice W10.5 of `docs/pliron-backend-pivot-plan.md`.
  - Build the `kgen.conformance` and its witnesses where the check proves the
    conformance.
  - Done when `ConformanceFacts` and `DeclarationTables` are deleted.
  - Depends on R3619 (W10.3), R3620 (W10.4).
  - Model: Opus, Not Planned.

- [ ] **R3622 A package's declarations are read from their own table format**

  Slice W10.6 of `docs/pliron-backend-pivot-plan.md`.
  - `interface.rs` (2,251 lines), `mojito-dialect`'s `package_declarations.rs`
    (1,859), and `mojito-checked`'s `package.rs` (275) decode rows or look a
    name up in them. Read the declaration from the `lit.package` on first
    lookup, as upstream's importer does. `kgen::module::load_package` imports
    every struct, trait, and function of the package at once, which this
    replaces.
  - A `_REMOVED_ARG` clone is no package record, so it is declared apart
    (`kgen::module::declare_package_function`).
  - Done when the three files are deleted.
  - Depends on R3621 (W10.5).
  - Model: Opus, Planned.

### Declarations Are Resolved On Demand

Track: `waist-w10b`.

Stage W10 of `docs/pliron-backend-pivot-plan.md`, its last part. Upstream
collects a file's names, then resolves a signature or a body when something
needs it (`LazyParsing.md`), with no pass over the syntax before the check.

- [ ] **R3623 Derived methods are written as syntax before the check**

  Slice W10.7 of `docs/pliron-backend-pivot-plan.md`.
  - `mojito-comptime`'s `synth.rs` (724 lines) writes `copy`, `__hash__`,
    `__eq__`, `write_to`, and `write_repr_to` as syntax. Emit each where the
    conformance needs it, as upstream's `StructEmitter` does.
  - Done when `synth.rs` is deleted.
  - Depends on R3622 (W10.6).
  - Model: Opus, Planned.

- [ ] **R3624 An argument's unbound parameters are written into the syntax
  before the check**

  Slice W10.8 of `docs/pliron-backend-pivot-plan.md`.
  - `auto_parameterize` (1,841 lines with its submodule) adds the parameters.
    Add them when the signature resolves, as `Signatures.cpp` does.
  - Done when it is deleted.
  - Depends on R3622 (W10.6).
  - Model: Opus, Planned.

- [ ] **R3625 A pass rewrites a program's syntax before the check**

  Slice W10.9 of `docs/pliron-backend-pivot-plan.md`.
  - What is left of `mojito-comptime`: `rewrite.rs`, `elab.rs`, `params.rs`,
    and `pack_qualification.rs`. Each rewrite becomes a decision of the check.
  - Done when `mojito-comptime` is gone from the workspace.
  - Depends on R3623 (W10.7), R3624 (W10.8).
  - Model: Opus, Planned.

- [ ] **R3626 A declaration read too early is typed twice**

  Slice W10.10 of `docs/pliron-backend-pivot-plan.md`.
  - `demand.rs` abandons an attempt that met a pending declaration, resolves
    it, and types the item again. Resolve it at the lookup, as upstream's
    `resolveSignature` does.
  - A builtin's body folds the same way (R2052).
  - Done when `DemandDriver` retries nothing.
  - Depends on R3625 (W10.9), R2052.
  - Model: Opus, Planned.

- [ ] **R3627 The check hands the compiler a `CheckedProgram` beside its
  module**

  Slice W10.11 of `docs/pliron-backend-pivot-plan.md`.
  - Return the module alone. Upstream's parser returns its `ModuleOp`.
  - Update `AGENTS.md`'s invariants 3 to 5, `docs/architecture.md`, and
    `docs/symbol-map.md`.
  - Done when `CheckedProgram` and `mojito-checked` are deleted.
  - Depends on R3626 (W10.10).
  - Model: Opus, Not Planned.

- [ ] **R3628 A file is parsed to a whole tree of statements before any is
  checked**

  Slice W10.12 of `docs/pliron-backend-pivot-plan.md`.
  - Upstream has no tree of statements. `ParserStmts.cpp` emits each as it
    parses it, and only an expression has a tree (`ExprNode`), which lasts
    until it is emitted.
  - This entry is the planning alone: read what still walks a body's syntax
    more than once, write the stage that ends it, and file its entries.
  - Done when the plan is written and its entries are filed.
  - Depends on R3627 (W10.11).
  - Model: Opus, Planned.

### Move The Waist: Packages Hold A `lit.package`

Track: `waist-w5`.

Stage W5 of `docs/pliron-backend-pivot-plan.md`. It waits on the Pliron
bytecode the maintainer is building for Mojito's needs. The `waist` track's
intro holds the stage's rules.

- [ ] **R3288 A precompiled package holds checked syntax, where upstream's
  holds its `lit.package` as bytecode**

  Slice W5.1 of `docs/pliron-backend-pivot-plan.md`.
  - Write and read a `lit.package` op, each body as checked and before the
    lifetime check, beside today's format (`src/package.rs`).
  - Text is not a stand-in. Parsing it costs eleven times printing it
    (`docs/pliron-future.md`, "Pliron-side work").
  - Pliron's bytecode replaces `mojito_dialect::bytecode`, Mojito's own, and
    the `DeclarationForms` a declaration's record holds for its ops.
  - Done when the standard library round-trips through it.
  - Waits on a Pliron release with a bytecode.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3456 An artifact is read from text, which costs three times
  format 1's read**

  An artifact module is parsed by Pliron's text parser
  (`dialect::artifact::read_artifact`), as upstream would read bytecode.
  - In release, `exec` of hello_world's artifact takes about 0.45 s,
    against 0.14 s for format 1. In debug, the write costs 2.0 to 2.7 s and
    the read 2.6 to 8.2 s per fixture.
  - The corpus `artifact::` group pays both for each of about 2,100
    fixtures in the nightly gate.
  - Write and read the artifact as Pliron bytecode, as R3288 will a
    package, and raise its version.
  - Done when `emit-mir` writes bytecode, `exec` reads it, and the time
    of `exec` of hello_world's artifact is recorded against format 1's.
  - Waits on a Pliron release with a bytecode.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3289 A package body is lowered from its syntax when the elaboration
  first reaches it**

  Slice W5.2 of `docs/pliron-backend-pivot-plan.md`.
  - Load one body of a `lit.package` on first use, as upstream materializes
    one, in place of the checked syntax units.
  - Done when `benchmarks/compile/hello.mojo` reads only the bodies it
    reaches, in no more time than today.
  - The finished stages (`dialect::package::FinishedPipeline`) are ops since
    R3500.
  - The seam it replaces is `dialect::package::UnitEmission`, which decodes and
    emits a unit.
  - Depends on R3288 (W5.1).
  - Model: Opus, Not Planned.

- [ ] **R3522 A package's bodies are finished in a context of their own,
  where upstream materializes them into the program's**

  Since R3500 the package's one context holds its bodies as ops
  (`dialect::package::PackageBodies`), and a program clones each it reaches
  into its own.
  - Hold them in the program's context, and clone within it.
  - The elaborator asks for a callee's header where it holds no context
    (`Headers::get`, from `Specializer::{removed_params, reduces,
    removes_receiver}`). Make a header a `Blocker`, or pass the context down.
  - Done when a compile has one context.
  - Depends on R3515.
  - Model: Opus, Planned.

- [ ] **R3290 Two package formats are written and read**

  Slice W5.3 of `docs/pliron-backend-pivot-plan.md`.
  - Delete the old one, raise the package version, and update
    `docs/architecture.md`.
  - Done when one format remains.
  - Depends on R3289 (W5.2).
  - Model: Opus, Not Planned.

### Struct Field Defaults

Track: `field-defaults`.

A struct field may declare a default value at the `1.4.0.dev2026122505` pin.
Upstream calls it a prototype that its team will discuss after the holidays
(`Mojo/proposals/struct-field-defaults.md`), so read the proposal again at
the pin of the day before starting.

- [ ] **R3634 A struct field cannot declare a default value**

  `var retries: Int = 3` in a struct body gives the field a default since
  upstream `04342f9c96a` (2026-12-23). Mojito parses the value and throws it
  away, so an `__init__` that leaves the field alone is "'self.retries' is
  uninitialized at return from this function", and `var x: Int = "no"` is accepted.
  - The default is a compile-time expression. It may name `Self`'s parameters
    and call functions, and may not name `self` or another field ("use of
    unknown declaration 'self'").
  - The pin's other errors: "cannot call raising function in field
    initializer", and "cannot implicitly convert 'StringLiteral["no"]' value
    to 'Int'". A trait still rejects `var`.
  - Every handwritten `__init__` starts with the defaults set, so its body may
    read or overwrite them. A raise from the body destroys them.
  - Copy and move initializers get no defaults ("'self.value' is uninitialized
    at the implicit return from this function"), and one that delegates (`self
    = Self(7)`) sets none of its own.
  - A struct with neither an `__init__` nor `@fieldwise_init` still has no
    `T()`.
  - The parser drops the value in the `Token::Var` arm of the struct body
    (`crates/mojito-parser/src/parser/items.rs`). `docs/grammar.md`'s `field`
    rule comes first.
  - Upstream: `Mojo/proposals/struct-field-defaults.md`, which calls the
    design a prototype to be discussed after the holidays, and the tests
    `Mojo/test/mojo-parser/decls/structs.mojo` and
    `Mojo/test/mojo-integration/mojo_throwing_init.mojo`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3635 A field with a default must still spell its type**

  `var retries = 3` infers the field's type at the pin. Mojito reports "Fields
  require a type annotation".
  - The type is the materialized one: `3` is an `Int`, `1.5` a `Float64`,
    `"x"` a `String`, `[1, 2]` a `List[Int]`, and `(1, "a")` a `Tuple[Int,
    String]`.
  - The field's type is then known only after its default is checked, so other
    declarations that read the field wait for it.
  - Found at the 2026-12-25 re-pin.
  - Depends on R3634.
  - Model: Opus, Not Planned.

- [ ] **R3636 `@fieldwise_init` does not make a defaulted field's argument
  optional**

  At the pin the synthesized initializer gives each defaulted field a default
  argument (`04342f9c96a`, relaxed by `7055fea5301`).
  - Every argument is positional or keyword, unless a field without a default
    follows one with a default. Then the first defaulted field and all fields
    after it are keyword-only.
  - Probe: `Options(retries = 3, verbose = False, name: String)` as fields
    takes `Options(name="x")`, and rejects `Options(1, True, "x")`.
  - The proposal's text and the test
    `Mojo/test/mojo-parser/decls/structs.mojo` give the full rule.
  - Found at the 2026-12-25 re-pin.
  - Depends on R3634.
  - Model: Opus, Not Planned.

- [ ] **R3637 A field default an `__init__` always overwrites must not be
  built**

  The pin never materializes a default that every path of the initializer
  overwrites before reading, so the default's constructor and destructor do
  not run.
  - Probe: a defaulted field `var a: L = L(10)` whose `__init__` sets `self.a
    = L(2)` prints no `drop 10`, where `L` prints from its destructor. A
    sibling field left alone prints its own.
  - A default overwritten on one path only is built, and destroyed by the
    assignment.
  - Found at the 2026-12-25 re-pin.
  - Depends on R3634.
  - Model: Opus, Not Planned.

- [ ] **R3638 A derived `Defaultable` does not use a field's default**

  Since upstream `05b155f2015` the synthesized `__init__()` of a `Defaultable`
  struct sets each field to its declared default, and calls the field type's
  own `__init__()` only for a field without one.
  - Probe: `struct D(Defaultable): var a: Int = 42` beside `var b: Int` prints
    `42 0` for `D()`.
  - A field with neither gives "Could not derive Defaultable for D - member
    field `b: ND` does not implement Defaultable".
  - Found at the 2026-12-25 re-pin.
  - Depends on R3634.
  - Model: Opus, Not Planned.

- [ ] **R3639 Reflection cannot read a field's default**

  `reflect[T].field_default[idx]` is a compile-time `Optional` holding the
  field's default at the pin (`39b636307f2` and `00d97ddd670`).
  - It is `.none` for a field without one, and a default that is itself `None`
    gives `.some(.none)`.
  - Upstream's `Reflected` builds it from `_has_field_default` and
    `_field_default_value` (`Mojo/stdlib/std/reflection/reflect.mojo`).
  - Found at the 2026-12-25 re-pin.
  - Depends on R3634.
  - Model: Opus, Not Planned.

### Catch Up To Current Mojo: Ownership, Origins, And Destruction

Track: `ownership`.

Every catch-up track closes a gap between Mojito and the pinned Mojo. Within the track, an entry Mojito runs to a wrong result, or accepts where the pin rejects, comes first; then one it rejects where the pin runs it; then a verdict that is right with the wrong words.

- [ ] **R3768 A `ref[Self.o]` argument is not checked against the
  receiver's origin**

  A method argument typed over its struct's origin binder takes a place of any
  origin, so a pointer to a dead local escapes. The pin rejects the call:
  "operand origin 'origin_of(y)' doesn't match expected origin
  'origin_of(x)'".
  - Probe: `def put(self, ref[Self.o] x: Int) -> Pointer[Int, Self.o]: return
    Pointer(to=x)` on `struct S[o: ImmOrigin]`. With `s = S(x)`, `q =
    s.put(y)` over a `y` of an inner scope, then `print(q[])` after it, runs
    here.
  - Probe: the same with a result `ref[Self.o] Int`, as `print(s.same(y))`.
  - A construction does check it (`Checker::bind_constructor_origins`,
    `checker/origins/construct.rs`), as does a method argument of type
    `Pointer[Int, Self.o]`.
  - Lever: `MethodInstantiation::references` (`checker.rs`) gives the call each
    origin parameter bound before its operands are read. Bind the struct's from
    the receiver's instance there (`StructInfo::instance_substitution`), and
    `Checker::solve_call_origins` compares it with the place's.
  - Found while landing R589 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3769 A reference into an owned argument is usable after the call**

  `ref r = f(xs^)` over `def f(var x: List[Int]) -> ref[x] List[Int]: return
  x`, then `print(len(r))`, prints the length. The pin reports "use of
  uninitialized value 'xs'", since the call consumed what `r` refers to.
  - Probe: `print(len(s.take([1, 2, 3])))` over `def take(self, var other:
    List[Int]) -> ref[other] List[Int]`, where the pin names
    '(expression temporary)'.
  - Lever: the call's result borrows the moved place, so `check-lifetimes`
    must count its uses as uses of that place.
  - Found while landing R589 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3683 A comprehension assigned over its own source runs**

  `values = [v + 1 for v in values]` is "use of invalidated interior
  reference 'values["element"]'" at the pin, whose destination is initialized
  before the comprehension runs. Mojito builds the list first and stores it
  after, so the program prints its length.
  - Upstream pins the rejection in `comprehension_reassign`
    (`Mojo/stdlib/test/collections/compile_fail/list_interior_origin_invalidation.mojo`)
    and tracks it as its own issue, MOCO-5404.
  - Lever: `crates/mojito-emit/src/comprehensions.rs`, which would build the
    result in the assigned place as the pin does. The new value then replaces
    the old one before the iterator reads it.
  - Found while landing R3641 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3684 Reading a field that names no origin is rejected on a stale
  view**

  `print(s.n)` over a user view with an `Int` field `n` runs at the pin after
  the viewed list grows, since only the field that names the origin is stale.
  Mojito reports "use of invalidated interior reference 'l["element"]'".
  - Probe: `struct V[mut: Bool, //, o: Origin[mut=mut]]` holding `p:
    Pointer[Int, Self.o]` and `n: Int`, built as `V(l.unsafe_ptr(), 7)`, then
    `l.append(4)` and `print(s.n)`. The pin prints 7.
  - Cause unverified: the interior check of `check-lifetimes` appears to read
    the loans of the whole variable, not those of the field the use names.
  - Found while landing R3641 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3685 `type_of` over a call that borrows a parameter is rejected in a
  signature**

  `def f(l: List[Int]) -> type_of(Span(l))` stops with "failed to infer
  parameter 'origin_of(_mlir_origin)'". The pin runs it.
  - Probe: `def h(ref l: List[Int]) -> type_of(l.__reversed__())` stops with
    "no overload matches the supplied arguments", as does its form generic
    over the element type.
  - A call that borrows nothing (`type_of(l.copy())`) runs.
  - Cause unverified: a parameter appears to lend no place while its
    signature resolves, so a `ref` binder of the call stays unsolved.
  - On landing, `reversed` over a `List` (`stdlib/std/builtin/reversed.mojo`)
    takes upstream's result type, `type_of(value.__reversed__())`.
  - Found while landing R3641 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3775 A pointer type cannot name an origin parameter of an argument**

  `def take(a: S, b: Pointer[Int, a.o]) -> Int` over `struct S[o: ImmOrigin]`
  stops with "unsupported feature: the origin origin#1 of unknown mutability as
  a pointer's origin". The pin runs it.
  - Cause: `Checker::pointer_origin_arg` (`checker/type_resolution.rs`) takes the
    origin from `resolve_origin_param_arg`, which answers no mutability for a
    parameter read off an argument.
  - The lever: the mutability is what the argument's struct declares for the
    parameter, at that argument's own arguments.
  - Found while landing R3750 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3642 A `var` pattern binding does not move out of a nested tuple, a
  struct field, or a union payload**

  Since upstream `2023fc65fc4` and `9c3e11b7522` an unguarded `var` binding
  under an owned subject takes its element, however deep. Mojito reports
  "cannot copy non-Copyable type", or copies.
  - With `L` printing from its destructor, the pin prints `drop 2`, `drop 3`,
    `got 1`, `drop 1`, `end` for `case (var a, (_, _))` over nested tuples,
    and `drop 2`, `got 1`, `drop 1`, `end` for `case {x = var a, y = _}`.
  - A union case `case .pair(var a, var b)` moves both payload elements.
  - List and dictionary patterns do not move at the pin either.
  - `assets/type_error/match_rvalue_tuple_nested_var_not_copyable.mojo` runs
    at the pin (a `divergence` row), and
    `assets/ok/match_rvalue_tuple_var_bindings_take.mojo` prints four copies
    the pin no longer makes.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3645 A case guard may mutate the match subject**

  Since upstream `a2833135ea0` a guard runs in a read-only access scope of the
  subject, and a mutation there is "cannot mutate origin 's' in a read-only
  access scope". Mojito accepts it and fails at run time with "read of
  uninitialized memory".
  - The scope is an op, `lit.access.scope` (`0b62baf9019`), which upstream's
    `CheckLifetimes` enforces.
  - A guard that passes a mutable view of the subject is rejected too. `case
    [head, *tail] if len(tail) > 10` over a mutable `List` fails at the pin,
    so `assets/ok/sequence_starred_forms.mojo` is ledgered here.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3680 A `ref[t[0]]` result returns any element of `t`**

  `def pick(ref t: Tuple[Int, Int]) -> ref[t[0]] Int: return t[1]` runs, where
  the pin says "cannot return reference with incompatible origin:
  'origin_of(t[1])' vs 'origin_of(t[0])'".
  - Cause: `Checker::clause_place` (`checker/origins/clause.rs`) lowers a subscript
    in a `ref` clause to an `AnyIndexOriginAttr`, whatever its index, and
    `origin_is_declared` lets that stand for any element.
  - The lever: a tuple subscript in a clause is the element its accessor
    returns, an `OriginElementAttr`, as in a body
    (`Checker::subscript_reference`). `ref[origin_of(t)._get_element[0]]`
    already lowers so.
  - Probe: `ref[t[j]]` over an index parameter `j`, returning `t[i]`.
  - Probe: `ref[self.t[0]]` on a method, returning `self.t[1]`.
  - Found while landing R3646 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2940 A temporary a `ref` keeps alive is destroyed out of the
  pin's order beside a local that dies at the same point**

  Drop elaboration orders the deaths at one point differently from
  upstream's destructor insertion when one of them is a materialized
  temporary a `ref` binding extends. The order is reversed in both
  directions, so the rule is not simply reverse declaration order.
  - Probe: `ref a = make(1)` then `var b = D(2)` and `print(a.v, b.v)`,
    where `D.__deinit__` prints. The pin prints `del 2` then `del 1`;
    Mojito prints `del 1` then `del 2`.
  - Probe: `(ref c, var d) = (D(3), D(4))` with `D` `ImplicitlyCopyable`,
    then `print(c.v, d.v)`. The pin destroys the hidden tuple (`del 3`,
    `del 4`) before the copied `d`; Mojito destroys `d` first.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3629 `Pointer(to=xs[0])` over a `Span` of an origin parameter
  reads its pointee as a reference to a reference**

  Problem: in `def join[o: ImmOrigin](xs: Span[String, o])`,
  `var p = Pointer(to=xs[0])` then `out += p[]` fails with "`kgen.call` of
  `String.__iadd__` receives argument #0 by address, but is passed a
  ref[ImmUntrackedOrigin] ref[ImmUntrackedOrigin] StringSpan[false] value".
  The pin runs it.
  - The same body runs where `xs` is a local `List[String]`.
  - Workaround: annotate the pointer (`var p: Pointer[String, o] = ...`).
  - Lever: the emission of `p[]` where the `String` converts to the
    `StringSpan` that `__iadd__` takes.
  - Found while fixing the gate (2026-12-24), and failing before it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3679 An implicitly converted argument is judged to alias its source**

  `f(s, s)` over `f(mut a: String, b: Optional[String])` runs at the pin and
  is an aliasing error here. The conversion builds a temporary, which is what
  the call borrows, and the source is read before the call.
  - Cause: `Checker::own_places` (`checker/origins/exclusivity.rs`) takes the
    argument's own place whatever its conversion.
  - Only a parameter borrowed in storage shows it. One borrowed in a register
    (`b: Float64` from an `Int`) already aliases nothing.
  - `record_argument_borrows` already treats a converted place as a temporary.
    A free call records its conversions before the rule runs, a method call
    after it (`record_selected_method_conversions`).
  - Origins the converted value carries (`StringSpan` from a `String`) must
    still be judged.
  - Found while landing R3644 (2026-12-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3676 Two arguments at one origin parameter are not judged to alias**

  In `def f[o: MutOrigin](ref[o] a: Int, ref[o] b: Int)`, the body's
  `swap_add(a, b)` over two `mut` parameters is accepted. The pin rejects it
  with "aliasing values passed mutably to 'a' argument and passed mutably to
  'b' argument in 'swap_add' call", since both places are at `o`.
  - Cause: `ArgumentAccess` (`origins/exclusivity.rs`) holds places of
    owners alone. `Checker::record_origin_places` drops an origin
    parameter, and `Checker::designated_places` gives a `ref[o]` parameter a root of its
    own.
  - Probe: `ref r = p[]` and `ref k = q[]` over two `Pointer[Int, o]`
    parameters, then `swap_add(r, k)`.
  - Probe: `self.f(self.p)` in a method of `struct S[m: Bool, //, o:
    Origin[mut=m]]` with `var p: Pointer[Int, Self.o]`, over `def f[t:
    Origin[mut=Self.m]](self, q: Pointer[Int, t])`, is accepted. The pin rejects
    it: "aliasing values passed mutably to 'self' argument and passed mutably to
    'q' argument".
  - Found while landing R2941 (2026-12-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3677 A closure's captures are not judged beside the arguments of its
  own call**

  `f(x)` over `def f(mut k: Int) {mut x}` is accepted. The pin rejects it with
  "aliasing values passed mutably to '' argument and passed mutably to 'k'
  argument in '__call__' call", since the closure is the call's receiver.
  - Probe: `{imm x}` beside `mut k: Int`, and `{mut x}` beside `k: String`,
    are rejected at the pin too. `{mut x}` beside `k: Int` runs.
  - Probe: `f(r)` under `ref r = x` is the same error.
  - Probe: `b = f()` over a `Movable where False` `b` that `f` captures
    `{imm b}` is "aliasing values passed immutably to '' argument and
    constructed as a result in '__call__' call" at the pin (`mutably` over
    `{mut b}`).
  - Cause: the call is judged as a free call, with no receiver, so the
    origins the closure's storage type carries are never recorded
    (`Checker::check_argument_origin_exclusivity`).
  - The same accesses invalidate at the pin, so `def grow() {mut l}:
    l.append(3)`, `ref r = l[1]`, `grow()`, `print(r)` is rejected there.
    Here it stops in the VM with "use after Pointer deallocation". A view
    `Span(l)` read after `grow()` is the same.
  - Probe: `look()` over a closure capturing `{var p}`, a struct holding
    `Pointer(to=l)`, invalidates `r` at the pin and not here.
  - `run(grow)`, and a closure called through `var g = add`, are caught.
  - Probe: `xs.append(3)` between the declaration of `get`, over `{var s}` with
    `s = Span(xs)`, and `print(get())` is "use of invalidated interior
    reference" at the pin. Here it stops in the VM the same way
    (`target/probes/r3753/p/c2.mojo`).
  - Probe: `call(get, l)` over `call[F: def() -> Int](f: F, mut l: List[Int])`,
    with `get` capturing a view into `l`, is rejected as aliasing at the pin
    (`target/probes/r3753/p/d7.mojo`).
  - Found while landing R2941 (2026-12-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3678 A conditional expression over a type that cannot be moved is
  accepted**

  `var b = mk(1) if c else mk(2)`, over a struct declared `Movable where
  False`, runs in Mojito. The pin rejects each arm with "cannot transfer value
  into destination, because 'Buf' doesn't conform to 'Movable'".
  - Cause: the check never asks that an owned arm's type is movable, though
    the arm's value is moved into the expression's own result.
  - Probe: the line above.
  - Probe: `b = rebuild(b) if c.n == 1 else rebuild(c)` is the same error at
    the pin.
  - `Checker::is_movable` answers for the type.
  - Found while landing R3643 (2026-12-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3828 A field of a conditional between two places frees the place's
  storage**

  `for v in (x if c else y).cells: print(v)`, over two structs with a `List` field,
  prints the elements and then stops with "use after Pointer deallocation" at the
  next read of `x.cells`. The pin runs it.
  - `for v in x if c else y` over two lists runs, so the field below the
    conditional is what loses the borrow.
  - Probe: `ref r = (x if c else y).cells`, then `print(r[0])` and a later read of
    `x.cells`, stops the same way.
  - The conditional's result is a reference to a place
    (`Checker::selected_reference`), and the field access takes it for an owned
    temporary.
  - Found while landing R3824 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3400 A whole assignment to a `ref` loop binding fails the import
  with an untyped slot**

  `for ref x in l: x = 0` over a `List[Int]` stops with "`main` types
  each of its 13 slots and no other" (`keeps_slots`,
  `crates/mojito-dialect/src/import.rs`), where the pin runs it and
  `print(l[0])` prints `0`.
  - `x += 1` in the same loop runs, and so does `ref y = l[0]; y = 5`.
  - The write goes through `bind`'s runtime-alias branch
    (`binding_reference`, `destroy_pointee`) for the loop's
    `BorrowReference` binding, whose slot MIR leaves untyped; which slot,
    and why, is this entry's first question.
  - Probe: the loop above in `main`, and the same in `def g(mut l:
    List[Int])`.
  - Probe: a `for var x in l:` target over a reference-yielding iterator
    (`CopyReference`) assigned whole, `x = 1`, stops the same way ("7
    slots"), where the pin prints after a dead-store warning; `x += 1`
    there runs. A `List[String]` source stops with 9 slots.
  - Found while landing R3278 (2026-12-21).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3038 A display of origin-carrying elements at a parametric
  field's type is rejected**

  At the pin, `@fieldwise_init struct Holder[o: MutOrigin]` with `var
  items: List[StringSlice[Self.o]]`, constructed as
  `Holder[origin_of(s)]([StringSlice(s), StringSlice(s)])`, prints `2
  hello`. Mojito reports "invalid call to 'List': no constructor overload
  matches the supplied arguments": the element's origin is not identified
  with the field's `Self.o` as the bracket binds it.
  - Probe: the `Holder` call above
    (`target/probes/r3029/src/fieldmut1.mojo`).
  - Probe: the `ImmOrigin` variants, and a `def show[o:
    ImmOrigin](xs: List[StringSlice[o]])` argument
    (`target/probes/r3029/src/fieldref.mojo`, `slice_conv.mojo`), are
    rejected the same way, where the pin converts the mutable slice and
    prints `2 hello` and `1 hello`.
  - Found while planning R3029 (2026-12-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3691 An emitted function does not carry the origin accesses it
  declares**

  A signature's `__accesses(...)` clause and nested-origin decorators reach
  the checker's `AccessContract` and stop there, so no pass can check a body
  against them.
  - Upstream keeps the contract on the function type (`FnOriginMetadataAttr`).
  - Lever: a part of `FnOriginMetadata`
    (`crates/mojito-dialect/src/lit/signature.rs`) that the emitter's
    declarations fill from the checked signature. The contract is
    already the dialects' (`AccessContract`, in the same file).
  - The part must print nothing at its default. About 1,700 files under
    `tests/` and `assets/` print this metadata inside a function type.
  - Test: a `tests/emission/` case over a `Pointer` comparison, and a
    dialect round trip of a `none`, an `imm`, and a projected `mut`.
  - Check the arguments a call takes by value: `CallReferences::owner`
    (`origins/references.rs`) knows no implicit origin of one, so a contract
    naming its storage would refine nothing. No signature spells that today.
  - Found while landing R2959 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3686 A function's body is not checked against the origin accesses it
  declares**

  A program's own function that names an origin in `__accesses(...)` is
  refused as unsupported, because Mojito cannot check its body as the pin
  does.
  - Upstream: `CheckLifetimes.cpp`'s `FunctionAccessContract`,
    `checkAccesses`, and `diagnoseAccess`.
  - Lever: a module of `transforms/check_lifetimes/` that judges every load,
    store, initialization, move, and inserted destruction by the origin of
    its reference operand's type. `loans.rs` classifies the ops, but skips an
    access through a reference register, which this needs.
  - Refuse a call that reaches a restricted origin as unsupported (R3687).
  - Then lift the gate in `Checker::access_contract`
    (`checker/origins/accesses.rs`) and turn the checker test
    `a_programs_function_may_not_refine_the_origins_it_accesses_yet` around.
  - Probe (runs, `1`): `def f[o: MutOrigin](p: Pointer[Int, o], mut x: Int)
    __accesses(none o): x += 1` called as `f(Pointer(to=x), x)`. With
    `imm o` it is an aliasing error. Both verdicts are right with the gate
    off.
  - Probe (runs): `def rd(mut l: String, r: String) __accesses(imm l)`
    called as `rd(s, s)`.
  - Probe (aliasing error): `def upd(mut l: P, mut r: P) __accesses(mut l.a,
    mut r.b)` called as `upd(p, p)`, since both sets land on `l`.
  - Probe: `v = 1` under `def bad(mut v: Int) __accesses(imm v)` is "function
    access contract does not permit mutating origin 'v'".
  - Probe: `return self.p[]` under `def bad(self) -> Int __accesses(none
    self.origin)` is "... does not permit reading origin 'origin'".
  - Bundled bodies are checked too. A failure means the body differs from the
    pin's (`_SpanIter.__len__` reads `len(self.src)` where the pin reads
    `self.src._len`): fix the body, never exempt it.
  - Probe, unrun: a set over a type's origin also drops an access whose
    declared type names another argument's storage (`origin_of(x)`), where
    upstream's `formalImplicitRoot` test keeps it.
  - Found while landing R2959 (2026-12-26).
  - Depends on R3691.
  - Model: Opus, Planned.

- [ ] **R3687 A call inside a function that declares its origin accesses is
  refused**

  Once bodies are checked, a call that reaches a restricted origin is judged
  by its own callee's contract at the pin, and Mojito refuses it.
  - Upstream: `checkFunctionAccess`, and `checkInsertedAccesses` for the copy
    and destructor calls the pass inserts.
  - Lever: specialize the callee's contract from the origin arguments its
    symbol lists, at `kgen.call`, the indirect and parameter calls, and
    `mojito.call_method`.
  - An argument declared `none` is then no use of its place, for loans and
    uses alike.
  - Probe: `Int(self.p)` under `__accesses(none Self.origin)` is "does not
    permit mutating origin" at the pin, since the generic initializer
    declares nothing.
  - Found while landing R2959 (2026-12-26).
  - Depends on R3686.
  - Model: Opus, Planned.

- [ ] **R3692 A call whose callee declares `imm` or `none` over an argument
  still invalidates references into it**

  At the pin, `peek(xs)` over `def peek(mut xs: List[Int]) __accesses(imm
  xs)` keeps a live `ref r = xs[0]` valid. Mojito reports "use of invalidated
  interior reference 'xs["element"]'", as it does without the clause.
  - Sites: `origins/solve.rs`, `method_calls/receiver_effects.rs`,
    `inference.rs`, `intrinsic_receivers.rs`, and `indexing.rs`, which record
    an invalidation from the argument's convention alone.
  - Lever: read the callee's bound `AccessContract` there, as
    `Checker::effective_call_accesses` (`origins/exclusivity.rs`) does.
  - `check_mutable_receiver_carried_aliases` (`origins/result_alias.rs`)
    ignores the contract the same way.
  - Found while landing R2959 (2026-12-26).
  - Depends on R3686 (no program can declare such a callee before it).
  - Model: Opus, Planned.

- [ ] **R3688 A function type or a trait method cannot declare the origins it
  accesses**

  `f: def(mut x: Int) thin __accesses(imm x)` is a parse error and a clause on
  a trait method is refused, where the pin accepts both and compares them
  with the function or method that stands for them.
  - Lever: `FunctionTypeExpr`, `parser/types.rs`, and `FuncType`, which gets the
    `AccessContract` beside `transfers`. It stays out of mangled names.
  - A narrower function stands for a wider one, never the reverse:
    `coerces`, `callable_bound_accepts`, and `method_satisfies_requirement`,
    after `ParamMatcher.cpp`'s `areArgumentAccessesSubtype`.
  - Probe: `app(mk, x)` over that `f` and `def mk(mut x: Int): x += 1` is
    "function may exceed the permitted accesses for argument 'x'". The
    decorators' texts are "function may mutate nested origins" and "function
    may access nested origins".
  - Probe: a `mut x` witness of `def bump(mut self, mut x: Int)
    __accesses(imm x)` is a conformance error, and the clause on the witness
    alone runs.
  - Found while landing R2959 (2026-12-26).
  - Depends on R3686 (the accepted probes define functions with bodies).
  - Model: Opus, Planned.

- [ ] **R3689 Synthesized members and closures do not infer their origin
  accesses**

  The pin gives a synthesized copy, move, or fieldwise initializer, and a
  closure's capture initializer, the narrowest contract its fields allow.
  Mojito leaves each unrestricted.
  - Upstream: `StructEmitter.cpp`'s `synthesizeMethodInStruct` and
    `refineSynthesizedLifecycleAccess`, and `ClosureEmitter.cpp`'s
    `getCaptureInitializerAccess`.
  - Probe, to be run at the pin first: a fieldwise struct holding a
    `Pointer[Int, o]`, copied while an interior reference into `o`'s owner is
    live.
  - Found while landing R2959 (2026-12-26).
  - Depends on R3687.
  - Model: Opus, Planned.

- [ ] **R3690 `__accesses(nested_origins=…)` has no mode to name**

  The pinned compiler parses `nested_origins=.read_none`, but its library
  declares no `NestedOriginAccess` type, so every use is an error there and
  here (`assets/type_error/accesses_nested_origins_mode.mojo`).
  - With the type: the checked modes, a mode that is a parameter, and
    `len_nested_access` on `Sized`. Upstream has them only in its test
    package, `Mojo/test/test-packages/std/builtin/stubs.mojo`.
  - Found while landing R2959 (2026-12-26).
  - Waits on a pin whose library declares `NestedOriginAccess`.
  - Depends on R3687.
  - Model: Opus, Planned.

- [ ] **R3693 A static call does not infer its struct's origin from a
  pointer argument**

  `S.go(Pointer(to=x))` over `struct S[origin: MutOrigin]` with a static
  `go(p: Pointer[Int, Self.origin])` prints `3` at the pin and is "no overload
  matches the supplied arguments" here.
  - `S[origin_of(x)].go(Pointer(to=x))`, a `ref[Self.origin] x: Int`
    parameter, and a type parameter (`go(x: Self.T)`) all infer.
  - Likely cause: `Checker::infer_struct_static_call`
    (`checker/method_calls/statics.rs`) solves the parent's type and value
    parameters, but binds its origins in `finish_static_call`, after
    `score_method_call` compared the pointer against the open binder.
  - Found while landing R2959 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3694 `Span` has no consuming `__iter__`**

  The pin's `Span` has `__iter__(var self) -> Self.IteratorOwnedType
  __accesses(none Self.origin)` beside the borrowing one, and a temporary or
  a transferred span selects it. Mojito has the borrowing one alone.
  - The bundled borrowing `__iter__` declares `__accesses(none Self.origin)`
    in the meantime, which the pin's does not, so that
    `var it = Span(l).__iter__()` keeps `ref r = l[0][1]` valid. The clause
    goes when this lands, and `s.__iter__()` over a named span then
    invalidates `r`, as at the pin.
  - What stops the port: `for x in Span(l)` over it fails in the VM with "use
    after Pointer deallocation". The iterator a consuming `__iter__` returns
    does not carry the loans its receiver carried, so `l` dies before the
    loop. Naming the concrete iterator type in the result does not help.
  - Probe: `var it = s^.__iter__()` as the last use of `l`, then `for x in
    it`.
  - Probe: `s^.__iter__()` over `var s = Span(l)`, with `ref r = l[0][1]`
    read after it, is rejected at the pin and runs here.
  - `downcast` is not in the bundled library. `List`'s consuming `__iter__`
    states the bound with `where conforms_to(...)` instead.
  - Found while landing R2969 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3695 A `for` loop's `__iter__` and `__next__` calls do not invalidate
  references into what they access**

  `for q in ps` over a list of `Pointer(to=l)` keeps `ref r = l[1]` live. The
  pin counts the loop's `__iter__` as a mutable access of `l`, since the
  list's type names it, and rejects the later `print(r)`.
  - Probe: a comprehension over `ps`, a user iterable holding a pointer, and
    `for x in s` over `var s = Span(l)` with `ref r = l[0][1]` are rejected
    at the pin alike.
  - Probe: `for x in Span(l)` and `for x in Span(l).__iter__()` run at the
    pin, through the consuming `__iter__`.
  - Lever: `struct_iteration_protocol` asks
    `Checker::effective_call_accesses` about the `__iter__` it selects, and
    `IterationProtocol` carries the result to the emitter's `prepare` call. A
    prototype of about 40 lines gave the pin's verdicts. `__next__` needs the
    same on `CheckedIteratorCall`.
  - Found while landing R2969 (2026-12-26).
  - Depends on R3694 (or `for x in Span(l)` is falsely rejected).
  - Model: Opus, Planned.

- [ ] **R3696 A call taking a function's own origin parameter does not
  invalidate references below it**

  Inside `def f[o: MutOrigin](p: Pointer[List[Int], o])`, `ref r = p[][1]`
  stays live across `g(p)`. The pin rejects the later `print(r)` with "use of
  invalidated interior reference 'o._mlir_origin["element"]'".
  - Probe: the same over a `ref[o] l: List[Int]` parameter and
    `g(Pointer(to=l))`, a method whose reference goes through `self.p[]`, and
    a binder spelled `o: Origin[mut=m]`.
  - Probe: `var s = p[][0:1]`, `p[].append(2)`, `print(len(s))` inside the
    same function is rejected at the pin and runs here (found while landing
    R3486).
  - Cause: `Checker::origin_places` gives an origin parameter no place,
    while `r` is rooted at the parameter `p`.
  - Found while landing R2969 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3697 The left operand of a built-in operator is read before the right
  one is evaluated**

  `ref r = l[1]` then `print(r + grow(l))`, where `grow` appends to `l`, runs.
  The pin passes `r` by reference and reads it at the call, after `grow`, so
  it reports "use of invalidated interior reference 'l["element"]'".
  - Probe: `a.get() + r`, whose left operand is the call, is caught.
  - Found while landing R2969 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3698 An implicit copy or conversion of a value holding a mutable
  origin does not invalidate that origin's interiors**

  The pin makes a call of each, and the call accesses the origin mutably, so
  `ref r = l[1]` is stale after it. Mojito keeps `r` live.
  - Probe: `var b = a`, where `a` holds a `Pointer(to=l)` and its struct
    writes its own copy initializer.
  - Probe: `im(p)` over `var p = Pointer(to=l)` and `def im[o: ImmOrigin](p:
    Pointer[List[Int], o])`. The pin rejects `r` at the conversion.
  - Probe: `var b = a` over a struct with a synthesized copy runs at the pin
    and must keep running.
  - Sites: the copies the emitter makes for a read of a place, and the
    `call_op`s of `mojito-emit/src/conversions.rs`.
  - Found while landing R2969 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3699 Dereferencing a pointer's copy makes no copy call**

  `print(p.copy()[][0])` over `var p = Pointer(to=l)` keeps `ref r = l[1]`
  live, where the pin's copy call takes `p`, whose type names `l` mutably, and
  invalidates `r`.
  - Probe: `print(p.copy()[])` then `print(p[])` over a pointer at a mutable
    `._subtree` origin is rejected at the pin and runs here.
  - `var q = p.copy()` is right in both shapes.
  - Found while landing R2969 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3700 One argument whose type names overlapping mutable origins is not
  judged against itself**

  `w.f()` over `var w = W[origin_of(l), origin_of(l[0])]()` and `struct W[a:
  MutOrigin, b: MutOrigin]` runs. The pin rejects it with "aliasing values
  passed mutably to 'self' argument and passed mutably to 'self' argument in
  'f' call".
  - Lever: `Checker::check_argument_origin_exclusivity`
    (`origins/exclusivity.rs`) compares only accesses of different arguments.
  - Found while landing R2969 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3701 A struct at `ImmOrigin(origin_of(a))` does not match an
  `ImmOrigin` binder**

  `put(k)` over `def put[o: ImmOrigin](k: Keep[o])` and `var k =
  Keep[ImmOrigin(origin_of(a))](1)`, where `a` is a mutable local, is
  rejected with "expected Keep, found Keep". The pin runs it.
  - Probe: `Keep[origin_of(a)](1)`, without the cast, runs.
  - Probe: `put[ImmOrigin(origin_of(a))](k)` is rejected the same way.
  - Probe: `feed(l, Pointer(to=a))` over `def feed[o: ImmOrigin](mut items:
    List[Pointer[Int, o]], p: Pointer[Int, o])` and a list of
    `Pointer[Int, ImmOrigin(origin_of(a))]` is "arguments bind conflicting
    origins for parameter 'items'".
  - Probe: `Bag[ImmOrigin(origin_of(a))]([])` over a field
    `List[Pointer[Int, Self.o]]` is "expected a pointer whose origin is the
    supplied 'o' argument". R3038 has the same shape over a display with
    elements.
  - Probe: `put(b, Pointer(to=a))` over `def put[o: Origin[mut=False]](mut b:
    Bag[o], p: Pointer[Int, o])`, `struct Bag[o: Origin[mut=False]]`, and `var
    b = Bag(Pointer(to=a))` is "arguments bind conflicting origins for
    parameter 'b'", with no cast in the program. It runs through `var f =
    put[origin_of(a)]`.
  - Found while landing R3486 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3702 A slice of a reference-returning call's result does not run**

  `one(l)[1:]` over `def one(ref a: List[Int]) -> ref[a] List[Int]` checks,
  then fails in elaboration: "`kgen.call` of `one$mono` returns a
  List$mono$TInt[Int], but its callee returns a reference to
  List$mono$TInt[Int]". The pin runs it.
  - Probe: `one(s)[byte=1:]` over a `String` fails the same way.
  - `one(l)[1]` and `len(one(l))` run, so the slice's receiver is the site
    that types the call's result as a value.
  - Found while landing R3486 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2094 A loan named only inside a type argument does not follow a
  move or copy of its holder**

  `var m = map(l, inc)` then `for e in m^:` (or `m.copy()`, or a `for`
  over `map(l, inc)` itself), with no later use of `l`, frees `l` before
  the loop reads it: the VM stops with "invalid reference projection
  Field("data") on <moved>", natively "use after Pointer deallocation",
  where the pin keeps `l` alive and prints `2 3 4`.
  - `m`'s type is `_MapIterator[Int, _ArrayIter[Int, origin_of(l)],
    F]`, `F` the type `inc` inflates to: the loan on `l` is spelled by an origin nested in a type
    argument, not by `_MapIterator`'s own origin tail, a reference, or a
    pointer.
  - The call's transfer keeps `l` alive while `m` itself is read
    (`next(m)` twice runs); a move, a copy, or the borrowed loop's
    `self.copy()` hands the value to a binding that carries no loan.
  - A user struct holding `iter(l)` directly (`var h2 = h^` over
    `H(iter(l))`) keeps it, since its construction aggregates the
    argument's origins.
  - The loop's `IterationProtocol::source_retained` reads the iterator's
    declaration (an origin parameter, a reference or pointer field), so it
    misses an origin carried by a type argument the same way
    (`docs/architecture.md`, borrowed iteration).
  - Probe: `for e in map(l, inc): print(e)` with no later use of `l`.
  - Probe: `var m = map(l, inc); var c = m.copy(); print(next(c))`.
  - Probe: `for e in map(l, S.inc)` over a `@staticmethod`, the same way.
  - Found while landing R1411 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R473 A discard `_ = e` binds its value into a slot, so a place is
  copied or moved into it**

  Problem: over a `Copyable`-only `Q` printing in its destructor, `var x =
  Q(1, "y")` then `_ = x` is rejected ("cannot be implicitly copied …
  (discard assignment)"), where the pin runs it and prints `del 1`.
  - The checker's discard arm (`StmtKind::Assign` with `_` in
    `checker/statements.rs`) calls `check_consuming`, so the value must be
    copyable or transferred.
  - The emitter binds the discard's value into a fresh `$discard_s` slot
    (`Discard::Bound`, `mojito-checked/src/checked.rs`), so a place's value is copied, or moved at its
    last use, into storage that dies at once.
  - The pin's discard takes nothing from a place, which dies at its last
    use as usual.
  - Probe: over `xs: List[D]` (`D` only `Copyable`, printing its copy and
    destructor), `_ = xs.__getitem__(0)` prints `copy 1`, `del 1`, where the
    pin prints nothing, and `_ = xs[0]` is rejected as above.
  - Probe: over an `ImplicitlyCopyable` `C` printing its move initializer
    and destructor, `_ = w` at `w`'s last use prints `move 3`, `del 3`,
    where the pin prints `del 3` alone.
  - An `ImplicitlyCopyable` `_ = x` at `x`'s last use prints one `del`, as
    at the pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1446 A move into a variable that dies unread still runs the move
  initializer**

  Problem: `var u2 = t2`, with `u2` never read and `t2` dying there, prints
  `move 2`, `del 2` over an `ImplicitlyCopyable` `C` printing its move
  initializer and destructor. The pin warns that `u2` is never used and
  prints `del 2` alone.
  - Copy elision already turns the copy into `t2`'s move.
  - No rule deletes a move into a slot that is destroyed before any read.
    `delete_dead_copies` (`check_lifetimes/copy_destroys.rs`) deletes only
    a copy whose one use is the `drop.reg` right after it.
  - The fix is that rule's slot form: a `var.store` of a moved value whose
    slot's next use is its drop becomes the source's own drop.
  - Found while triaging R473 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R731 A transferred call temporary skips the move initializer the
  pin runs**

  Problem: `var a = mk()^`, over an `M` whose move initializer adds 1000,
  prints `a 5`, where the pin prints `a 1005`.
  - Probe: a value written through a reference from a temporary is
    relocated by `ref.write`/`place.store`, where the pin moves the
    temporary in with the move initializer. `d = make_raising(4)` over
    `mut d: D` prints `del 5` with no `move 4` after it.
  - Probe: `r = r.copy()` and `r = D(copy=x)` through `ref r = x` print
    `copy 1`, `del 1` with no `move 1`; the initializer borrows the
    destination, so the pin fills a temporary.
  - Probe: `r = D(7) if c else D(8)` through `ref r = x` moves the arm's
    value inside the arm (`move 7`) before `del 6`, where the pin prints
    `init 7`, `del 6`, `move 7`.
  - Found while landing R723 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R738 A field transfer into a binding skips the move initializer
  the pin runs**

  Problem: `var t = self.b^` in a `deinit self` method, over an `M` field
  whose move initializer adds 1000, prints `t 2`, where the pin prints
  `t 1002`.
  - The field's `MovePlace` relocates the bytes on both backends.
  - A field transfer an owned parameter takes (`take(self.a^)`) already
    matches the pin, which runs no move initializer there.
  - Found while landing R730 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1047 A field move names no move constructor; the backends
  relocate its bytes**

  `place.move` of a struct-typed field (`self.c = existing.c^`) carries no
  `constructor`, so the VM transfers the value and Pliron copies the bytes,
  where upstream's move insertion calls the field's `__moveinit__`.
  - Probe: `var u = t^`, over a `T` holding a `C` whose move initializer
    adds 100, prints `move / 101`, where the pin prints `move / move / 201`:
    `T`'s synthesized `__moveinit__` (R1044) runs, and its `place.move` of
    `c` runs no `C.__moveinit__`.
  - A hand-written `__moveinit__` spelling `self.c = existing.c^` skips it
    the same way.
  - Probe: `var h = g^` over `def g() {var t^} -> Int` and a `Tracked`
    whose move initializer prints prints nothing, where the pin prints
    `move 3`: the closure storage's synthesized `__moveinit__` moves its
    field the same way.
  - Name a `constructor` on `place.move` as R1017 did for `var.use move`,
    respell it in `Specializer::name_lifecycle_calls`, and run it in both
    backends.
  - Found while landing R1017 (2026-10-16); the cause was named while
    landing R1044.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R732 A `@fieldwise_init` construction stores its `var` arguments
  without the fields' move initializers**

  Problem: `P(M(3), M(4))` over `@fieldwise_init struct P` with two `M`
  fields leaves them `3` and `4`, where the pin runs `M`'s move
  initializer into each and leaves `1003` and `1004`.
  - Found while landing R723 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3887 An error no handler reads is destroyed after the values that die
  with it**

  A caught error whose clause does not bind or read it dies where it is raised.
  The pin destroys it first there, and Mojito last.
  - Probe: `var t = N(7)`, then `try: fa(N(2), True); print(t.n)` and `except:
    print("caught")`, where `fa` raises an `AErr` and both structs print in
    `__deinit__`. The pin prints `~N 2`, `~AErr`, `~N 7`, `caught`. Mojito
    prints `~N 2`, `~N 7`, `~AErr`, `caught`.
  - Probe: the same where the clause converts the error, to `BErr` from `AErr`.
    The pin destroys the converted `BErr` before the `AErr` it read, and Mojito
    after it.
  - Site: the drops `check-lifetimes` places on the edge a `lit.try_raise` takes
    (`mojito-dialect/src/transforms/check_lifetimes/destructors/`).
  - Found while landing R3879 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R828 A `for` loop's iterator outlives its last `__next__` on a
  `return` path**

  Problem: `for x in Tracked(1): try: if x == 2: return x finally: ...`
  prints `returning 2`, `iter dropped at 3`, where the pin destroys the
  iterator first.
  - HIR lists the loop's binding, iterator, and owned source on the return
    (`Cfg::ret`), and MIR keeps them alive to it with `lifetime.keep_alive`
    (`instruction.rs`).
  - Removing the keep-alives breaks every `Dict` fixture: a reference the
    loop yields holds no loan on the loop's source, so `Dict._find_index`
    reads a dead `List`.
  - Fix: the loop binding's reference establishes a loan on the iterator's
    roots, then the keep-alives and HIR's loop-owned list go.
  - Since R884 the `finally` is copied before the return's keep-alives, so
    its copy can read what the loop yields: the iterator now dies after
    the `finally` (`returning 2`, `finally 2`, `iter dropped at 3`), where
    the pin prints `iter dropped at 3` before `returning 2`.
  - Probe: `for var item in items^:` over `List[Item]` with `try: if
    item.value == 2: return item.value finally: print(...)` prints
    `finally 2`, `drop 2`, `drop 3`, where the pin's `_ListIterOwned`
    destroys the tail first (`drop 3`, `finally 2`, `drop 2`).
  - Found while landing R826 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R718 A struct prefix operator's operand lives as long as its
  result**

  Problem: `print((-S(16)).get())` prints `del -16`, `del 16`, where the
  pin prints `del 16`, `del -16`.
  - A struct `UnOp` is missing from `call_result` in
    `RegisterLoanStep::new` (`register_loans.rs`), so its result register
    inherits the operand slot's provenance.
  - A discarded `-S(16)` statement matches the pin only by this accident:
    once the operand dies at the dunder's return, the statement's result
    must be bound in place (`produced_in_place`) to keep dying first.
  - Found while landing R714 (2026-10-13).
  - Depends on R719.
  - Model: Opus, Not Planned.

- [ ] **R715 A transferred temporary at a read parameter is not
  built**

  Problem: `f(S(20)^)` over `def f(s: S)` stops with "`main`: place.Call is
  not emitted yet", where the pin prints `f 20, del 20`.
  - The emitter reads a `^` argument by address through its operand's
    place (`Emitter::lvalue`), and a temporary has none.
  - Lever: hold the transferred temporary in a slot the call reads and
    destroys, as an argument without the `^` is
    (`Emitter::temporary_operand`).
  - Found while landing R713 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R689 A direct call's keyword arguments are set up in source order,
  not parameter order**

  Problem: `own2f(y=d2, x=d3)` over `def own2f(var x: D, var y: D)`, with a
  printing copy initializer, prints `copy 3` then `copy 2` at the pin and
  `copy 2` then `copy 3` in Mojito.
  - A method call orders its setup reads by its `CheckedCallContract`
    (`close_setup`); a direct call carries no contract, so its reads
    keep source order.
  - The Mojo-shaped fix records the `mojito_ast::call` binding's slot order
    on the checked direct call, as a checked fact rather than a MIR
    re-binding.
  - A direct call's `CheckedCallee::conventions` already lists its
    arguments in slot order (`argument_conventions`,
    `checker/places.rs`), the record `close_setup` could order by.
  - A full contract on a direct call, a construction, and a read builtin
    would also retire `conventions`, which stands in for its `arguments`
    today (`Node::argument_binding`).
  - Found while landing R681 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R680 A mutable reference result through a function value is not
  an assignment target**

  Problem: `var f = field; f(w) = 7` over `def field(mut w: W) ->
  ref[origin_of(w.t)] Int` prints `7` at the pin, but Mojito rejects it:
  "expression must be mutable in assignment ('immutable reference returned
  by call 'f()'')".
  - A nested `def inner(mut w: W) -> ref[origin_of(w.t)] Int` with
    `inner(w) = 7` is rejected the same way, where the pin accepts it.
  - The rejection comes from the call-as-place arm in
    `crates/mojito-checker/src/checker/indexing.rs` (the "immutable
    reference returned by {callee}" site): an indirect call's reference
    result resolves as immutable even when its contract's `ref_return`
    names a `mut` parameter.
  - When it lands, add both cases to an `assets/ok` fixture and run it
    natively too.
  - Probe: a module-level `def fa(mut p: P) -> ref[p.a] Int` called
    directly, `fa(p) = 7`, and as a destructuring leaf, `(fa(p), m) = (5,
    6)`, are rejected the same way; the pin prints `7`, and `5 6` for the
    pair.
  - Found while landing R676 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1878 A `ref` binding of a call's reference result holds no loan
  against a move of its origin**

  `ref a = fr(p)` over `def fr(ref s: P) -> ref[s] P`, then `var b = p^`
  and a write through `a`, fails MIR verification after `sroa` ("drop.var
  of slot $v0 ('p') that some path reaching it does not hold"), where the
  pin reports "use of uninitialized value 'p'" at the write.
  - `ref a = p.x` in the same program gets the pin's diagnostic, so the
    gap is the hidden handle slot a call's reference result binds through
    (`Lower::reference_result_place`, `mojito-emit/src/calls.rs`): the
    moves analysis does not see `a`'s later use as a use of `p`.
  - Probe: `ref y = read(x)` over `def read(ref x: String) -> ref[x]
    String`, then `take(x^)` and `print(y)`, fails at run time with
    `invalid reference projection Field("data") on <moved>`, where the pin
    reports "use of uninitialized value 'x'". The binder form
    (`read[o: ImmOrigin](r: Pointer[String, o])` over `Pointer(to=x)`)
    does the same.
  - The program is rejected either way; the phase and the message are
    wrong.
  - Probe: the same with `ref a = reflect[P].field_ref[0](p)` and `a = 5`
    fails the same way.
  - Found while landing R77 (2026-11-03).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R691 An accessor chain over a temporary is read where it is
  written, not at call setup**

  Problem: `two(ident(Span(xs))[0], bx(xs))`, with `bx(mut l)` adding 100
  to `l[0]`, prints `two 101 0` at the pin and `two 1 0` in Mojito: the
  element is read before the later argument writes it.
  - R685 reads a reference-result operand at its call's setup only when
    its accessor chain roots at a named place (`setup_reference` in
    `mojito-emit/src/calls.rs`): the VM resolves a view's
    referent through the receiver, and a temporary receiver's slot dies at
    its last use.
  - The anchor's loan excludes nothing, so the read placement is the
    whole divergence.
  - Found while landing R685 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R673 A read register-passable value's origin is accepted outside a
  result**

  Problem: `def g(items: Int, ref[origin_of(items)] other: Int) -> Int`
  checks and runs, but the pin rejects it: "value of type 'Int' doesn't
  have a memory origin in origin specifier".
  - The pin rejects `origin_of(p)` over a read trivially register-passable
    `p` in any origin position, a body-local annotation included; a result
    is already judged by `Checker::check_result_origins`
    (`crates/mojito-checker/src/checker/origins/sig.rs`).
  - The lever: judge every origin specifier's `origin_of` place the same
    way, at `Checker::clause_place` (`origins/clause.rs`, whose arguments with
    no origin already are) and the body's origin resolution, with
    `Checker::register_passability`.
  - Probe: a call bracket's origin argument over a read `x: Int`
    (`is_mut[o=origin_of(x)]`, `f[ImmOrigin(origin_of(x)), 3]`) checks and
    runs, where the pin rejects it with the same message
    (`Checker::explicit_origin_argument`).
  - Probe: a struct's origin argument over a read `x: Int`
    (`Bag[origin_of(x)](x)` for `struct Bag[m: Bool, //, o: Origin[mut=m]]`)
    checks and runs, where the pin rejects it with the same message.
  - Found while landing R668 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1066 A result `ref [x]` over a read register-passable parameter
  is accepted**

  `def get(x: Int) -> ref [x] Int: return x` checks and runs, but the pin
  rejects it: "value of type 'Int' doesn't have a memory origin in origin
  specifier".
  - `Checker::check_result_origins` already rejects the
    `ref [origin_of(x)]` spelling of the same result
    (`assets/type_error/result_origin_read_register_passable.mojo`); the
    bare-place shorthand `[x]` escapes it.
  - The lever: judge a shorthand origin place as `origin_of` of it, with
    `Checker::register_passability`.
  - Done when the shorthand is rejected with the pin's message and a
    `type_error` fixture pins it.
  - Found while landing R953 (2026-10-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R355 A view element moved by `Tuple.reverse` or `Tuple.concat`
  loses its loan on the storage it views**

  Problem: `var t = Tuple(Span(xs), 1)`, `var r = t.reverse()`,
  `xs.append(3)`, then `print(len(r[1]))` runs, where the pin reports "use of
  invalidated interior reference 'xs["element"]'".
  - The transforms write their named result through pointers, which records
    no origin for the caller to keep, so the result carries no loan on `xs`.
  - The result's type names the origin, and `Emitter::method_loans`
    (`crates/mojito-emit/src/loans.rs`) reads only the type of a method that
    records a view result.
  - Without the append the program prints, as at the pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1497 An associated projection's abandonment is not asked of its
  bound**

  Problem: `_ = s.get()` in `def g[T: Source](mut s: T)`, where `Source`
  declares `comptime Element: Movable` and `def get(mut self) ->
  Self.Element`, runs in Mojito, where the pin rejects it:
  "'(expression temporary)' abandoned without being explicitly destroyed:
  unhandled explicitly destroyed type 'AnyType'".
  - `TypeDeclInfo::destructor_for_type`
    (`crates/mojito-dialect/src/lit/type_decl_info.rs`) answers a type
    parameter, not a `ParamType` rooted at one, which upstream's
    `getDestructorForType` refines and judges as an archetype.
  - Asking it today breaks the bundled `paramfor_*` stubs
    (`std/builtin/_stubs.mojo`), whose `var elem = result.__next__()` is
    `Deinitable` at the pin only through `where
    conforms_to(IteratorType.Element, Movable & Deinitable)`, which needs R792.
  - It also breaks generic borrowed loops while the bundled `Iterable`
    declares an `Element` upstream does not.
  - The lever: its `composition`, which asks nothing of an `Assoc`.
  - Probe: `x.first() > y.first()` in `def bigger[C: Holder](x: C, y: C)`,
    for `comptime Elem: Comparable & ImplicitlyCopyable` in `trait Holder`,
    runs in Mojito, where the pin rejects both operand temporaries
    ('Comparable').
  - Probe: `var e = s.get()` over the same `Source` is accepted, where the
    pin reports `'e'` abandoned ('AnyType').
  - Probe: `for x in items` in `def total[C: Iterable](items: C)` runs,
    where the pin rejects the `__next__` result at `items` ('AnyType').
  - Probe: a `ref[o]` result over an origin binder only the bracket
    binds does the same: `ref r = get[origin_of(y)](Pointer(to=x))` over
    `def get[o: MutOrigin, po: MutOrigin](p: Pointer[Int, po]) -> ref[o]
    Int`, then `var z = y^` and `print(r, len(z))`, fails MIR
    verification; the method form `h.get[origin_of(y)]()` does too.
  - Probe: `moving_an_iterable_while_its_generic_iterator_lives_rejects`
    (`tests/vm_test.rs`) discards an `Element: Movable` with `_ =
    it.__next__()`; give it a non-discarding read when this lands.
  - Depends on R792, R669.
  - Model: Opus, Not Planned.

- [ ] **R1500 An owned capture is a closure-local snapshot, where
  upstream's is a field of the storage its body takes**

  A `{var s}` or `{s^}` capture is a field of the closure's storage, which
  upstream's body takes as its first argument: the body may write it, and a
  `^` out of it must be refilled before return ("'(positional-only argument
  # 0).s' is uninitialized at return from this function").
  - Mojito binds an owned capture as an immutable local of the body
    (`check_capture_access`, `checker/scopes.rs`), so a write is rejected.
  - `transfer_verdict` admits `s^` out of an owned capture as a place
    move, as upstream does, but MIR then fails to verify ("drop.var of slot
    ... that some path reaching it does not hold").
  - Probe: `def inner() {var s} -> String:` whose body runs `var r = s^`,
    `s = String("b")`, `return r^` prints `a` at the pin; Mojito says
    "expression must be mutable in assignment".
  - Probe: the same body with `return s^` alone (also under `{s^}`): the
    pin reports the uninitialized storage field, Mojito fails MIR
    verification.
  - Probe: `var n = 1`, then `def f() {var n}: n += 1`, which the pin
    accepts for a trivially copied value too since `79a3c30cca1`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R740 A list display of a transferred element runs the move
  initializer twice**

  Problem: `[a^]`, over an `M` whose move initializer adds 1000, prints
  `l 2001`, where the pin prints `l 1001`.
  - The literal initializer moves each element once, through upstream's
    `consume_elements` (R2732), so the extra move is the call's: the
    transferred `a` appears to be moved into the owned collector's
    argument storage, where the pin's call moves it in no move
    initializer.
  - `[M(copy=a)]` now prints `l 2001`, as the pin does, and
    `[mk(1), mk(2)]` prints `1001`.
  - Found while landing R730 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1232 A sequence store's nested tuple element followed by a `try`
  that redeclares its leaves fails MIR verification**

  Problem: `[(ref a, ref b), _] = t` inside an `if`, then
  `try: [ref a, ref b] = s`, fails with "drop.var of slot ...
  ('$elem...') that some path reaching it does not hold", where the pin prints
  `1 2` and `5 6`.
  - The nested tuple element is read into a hidden `$elem<id>`
    (`read_into_hidden` in `checker/destructure.rs`) whose drop is
    elaborated on a path the `try` region's cleanup already ended.
  - Probe: `conformance/probes/sequence_nested_ref_redeclared_in_try.mojo`.
  - Found while planning R1138 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1240 A getter on a field of a read-only `match` anchor conflicts
  with the anchor**

  Problem: `match w: case W(l=[a, b])` and `case W(o=.Some(x))` over a
  place `w` fail with "access to 'w.l' conflicts with live reference
  '$match<id>'", where the pin runs both.
  - No case binds by `ref` or `as`, so the anchor `ref $match<id> = w` is
    declared immutable (`anchor_subject`, `checker/patterns.rs`); the `ref self` `List.__getitem__` on
    `$match<id>.l` then counts as a write through it, since
    `mojito_dialect::loan_lattice::convention_access` treats every `ref`
    receiver as a write, and `access_conflict` rejects a write through an
    immutable reference. The loan check (`check_lifetimes/loans.rs`) reads that
    rule.
  - The anchor's loan itself excludes nothing since R1082, so this
    through-reference rule is the whole rejection.
  - With a `ref` binding in any case the anchor stays mutable and the same
    reads run, and a getter on the anchor itself (`$match<id>[0]`) runs.
  - Probe: `conformance/probes/match_field_getter_read_anchor.mojo`.
  - Found while landing R1133 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R54 A list display passed to a `ref` parameter is not materialized**

  Problem: a list display converted at a `ref` parameter fails where the
  pin materializes it and binds the parameter to the temporary, as it
  already does for a literal (`assets/ok/literal_to_ref_parameter.mojo`).
  - Probe: `h([1, 2, 3])` over `def h(ref a: List[Int])`,
    and `Span([1, 2, 3]).__len__()` through `Span`'s `List` constructor
    (which the pin selects for a display), fail the verifier ("write-back
    parameter 0 of 'h' has no caller place"). `var s = Span([1, 2, 3])`
    reports "no field 'size'", and `len(Span([1, 2, 3]))` says `Span[Int]`
    is not `SizedRaising`. The pin prints `3` for each (found while
    landing R1725, 2026-10-30). On 2026-11-17 `h([1, 2, 3])` reported
    "argument 0 of 'h' is received by address but passes a List[Int]
    value" instead.
  - It materializes through the same fallback divergence R169
    (`ref-binding-register-value`) wants narrowed, so the two answers must
    agree.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R93 A loan-carrying element read out of a list does not keep its
  loans**

  Problem: `var x = spans[0]` over `var spans: List[type_of(Span(local))] =
  [Span(local)]`, then `local.append(1)` and `print(x[0])`, stops the VM with
  "use after Pointer deallocation". The pin refuses it with "use of invalidated
  interior reference 'local["element"]'" (asked 2026-12-30).
  - `spans.pop()` and `spans[0].copy()` do the same at both.
  - The element's type names the interior `local["element"]`, but the read
    records no loan for it. A result's loans come from a view-result adjustment,
    and an element is not a view of its container.
  - A use of `spans` itself after the `append` is refused, as at the pin.
  - An element whose type names `local` whole is right already: moving the
    source of a `Pointer` read out of a list is refused.
  - Lever: read a value's loans off its type, interiors included, as upstream's
    `checkOriginAccesses` (`CheckLifetimes.cpp`) does. R2461 is the same rule for
    a call's result.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R94 A pointer field of a struct read out of a list cannot be
  subscripted through**

  Problem: `var x = boxes[0].copy()` (or `boxes.pop()`) over `boxes:
  List[RefBox[origin_of(local)]]`, whose `RefBox` holds `var value:
  Pointer[List[Int], Self.origin]`, then `print(x.value[][0])`, stops with
  "vm: checked nominal subscript receiver is None".
  - The same read on a `RefBox` built directly runs.
  - Not yet checked against the pin, which is expected to print the element.
  - Found while closing `List.pop`'s view-result disagreement (2026-09-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R674 A parameter annotation cannot name an earlier parameter's
  origin**

  Problem: `def f[T: Copyable](items: T, s: Span[Int, origin_of(items)]) ->
  Int` is rejected with "Undefined variable 'items'", where the pin accepts
  it.
  - The same error rejects a named `out` result annotation
    (`out r: Span[Int, origin_of(items)]`), which the pin rejects for a
    different reason: "cannot return 'items's origin, because it might
    expand to a RegisterPassable type".
  - Parameter annotations resolve before the parameters are in scope.
  - Once the names resolve, `Checker::check_result_origins`
    (`crates/mojito-checker/src/checker/origins/sig.rs`) already judges the
    named result, so the `out` case should then report the pin's text.
  - Found while landing R668 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R103 A tuple literal holding a pointer to a local is rejected**

  Problem: `var p = (Pointer(to=x), 2)` is rejected with "not a
  compile-time value: type pack contains a type which cannot be
  materialized in source"; the pin prints `p[1]`.
  - `(Span(xs), Span(xs))` over a read parameter materializes, so the
    pointer's origin spelling is the likely difference.
  - `conformance/probes/tuple_literal_pointer_to_local.mojo` pins it.
  - Found while judging variadic elements in argument exclusivity
    (2026-09-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R104 A type mismatch between two loan-carrying types prints them
  alike**

  Problem: `two(Span(xs), Span(ys))` over `def two[T: Copyable](a: T, b:
  T)` or `(*args: T)` is rejected, as the pin rejects it, but with "type
  mismatch for type parameter 'T': expected Span[Int], found Span[Int]".
  - The pin names the origins: "cannot be converted from 'Span[Int,
    origin_of(ys)]' to 'Span[Int, origin_of(xs)]'".
  - A type's display drops a struct's origin arguments, so every mismatch
    that differs only in an origin reads as no mismatch at all.
  - Found while binding a homogeneous `*args` element's origins
    (2026-09-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R114 An implicit conversion through a consuming constructor copies a
  parameter-typed place**

  Problem: `self.keep(self.item)` with `keep(self, box: Wrapper[Self.T])` and
  `@implicit def __init__(out self, var value: Self.T)` runs for
  `T: Copyable`, copying a `List[Int]` implicitly, where the pin rejects the
  declaration.
  - The pin reports "value of type 'T' cannot be implicitly copied, it does
    not conform to 'ImplicitlyCopyable'".
  - Mojito's check of the method records no copy at the conversion's
    consuming parameter.
  - Probe: `conformance/probes/consuming_conversion_copies_parameter.mojo`.
  - Found while the template's MIR replaced per-instance method clones
    (2026-10-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R129 A conditional `__deinit__` is accepted where the struct's
  `Deinitable` conformance is unconditional**

  Problem: `def __deinit__(deinit self) where IsTriviallyDeinitable[Self.T]`
  in `struct Holder[T: Copyable & Deinitable](Copyable, Movable)` runs in
  Mojito, and the pin rejects the struct: "'Holder[T]' does not implement
  all requirements for 'Deinitable' ... lacking evidence to prove
  correctness".
  - The elaborator leaves the `__deinit__` out of `Holder[String]`, whose
    clause fails, so that instance is destroyed without it. Natively its
    `String` leaks.
  - `verify_builtin_conformance` (`checker/traits.rs`) answers `Deinitable`
    with `true`. It never compares the `__deinit__`'s `where` clause with
    the conformance's condition, as `method_satisfies_requirement_under`
    does for a declared requirement's availability.
  - The pin reports the unproven clause as "lacking evidence": ask
    `Checker::struct_conformance`, which answers unknown for it.
  - Probe:
    `conformance/probes/conditional_deinit_without_conditional_conformance.mojo`.
  - Depends on R1364.
  - Model: Opus, Not Planned.

- [ ] **R302 A linear `Dict.deinit_with` leaks its emptied entries list,
  and the closure that would free it cannot enter the stdlib package**

  Problem: `Dict[Int, Conn].deinit_with` over a linear `Conn` pops every
  entry and leaves `entries`, an empty `List[DictEntry[Int, Conn]]`, to the
  `deinit self` residual teardown, so `--backend pliron` leaks its buffer.
  - That list's `__deinit__` is conditional on a `Deinitable` element, so the
    elaborator rightly mints none and concrete MIR never frees the buffer.
  - The checker accepts that residual destruction, as the pin does.
  - `StringDict.deinit_with` (`stdlib/std/collections/string_dict.mojo`)
    has the same shape.
  - The lever: `def forward(var entry: DictEntry[...]) {elt_handler}:
    entry^.reap_with(elt_handler)`, then `self.entries^.deinit_with(forward)`.
    It runs on the VM and natively and frees the buffer.
  - The stdlib package refuses it. `declared_overloads`
    (`mojito-dialect/src/declaration.rs`) counts the closure storage's
    synthesized fieldwise constructor, which the check's
    `OverloadSets::scan` never sees, and a declaration record holds only its
    own struct (`LoweredDeclaration::refuse_unjoinable`, `join`).
  - The fix: leave closure storage out of `declared_overloads`, and let a
    record carry the storage structs nested in its declarations, each named
    by its own directory row.
  - Probe: `assets/ok/dict_insert_linear_capable.mojo`, counted with
    `MOJITO_RT_DBG_POINTERS=1` (14 allocations, 13 frees).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3469 A reference read out of a value getter's result outlives
  it**

  Problem: `var y = s[0].q[0]` over a value `__getitem__` returning a struct
  with a `List` field stops with "use after Pointer deallocation", where the
  pin prints the element.
  - Drop elaboration destroys both the getter's result and `s` before the
    element is read, so the element's reference holds neither. `mk().q[0]`
    over a function's result reads correctly.
  - The likely lever is the owner the check names for such a temporary
    (`temporary_owner`, `checker/origins/actuals.rs`), beside
    `is_owned_subscript`. It is not traced further.
  - Probe: `print(s[0].q[0])`
    (`/home/bpr/claude/probes/r3458/y/tmp_field_index.mojo`).
  - Found while landing R3458 (2026-12-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R304 A view copied out of a reference result carries no loan on the
  storage it views**

  Problem: `var v = first.value()` over `first = it.peek_next()` of a
  `String`'s codepoint iterator binds a `StringSpan` whose loan on the string
  is lost, so drop elaboration destroys the string first and `String(v)`
  stops with "use after Pointer deallocation"; the pin prints `h`.
  - The binding's loans come from `aggregate_borrows`, which sees no borrow
    for a value copied out of `Optional.value()`'s reference result.
  - Passing the same value straight to `print` works only because a view
    argument stays in its register (`Flatten::operand_expr_c`).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R353 A `Pointer` to a tuple element does not bind at the tuple's
  annotated origin**

  Problem: `var p: Pointer[Int, origin_of(t)] = Pointer(to=t[0])` stops with
  "type mismatch for variable 'p'", naming two origins that print alike,
  where the pin prints the element.
  - The pointer's origin is the element's place, which the annotation's
    origin of the whole tuple should admit.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1298 A pointer to an element a runtime index reaches through
  `__getitem__` fails MIR verification**

  Problem: `Pointer(to=l[i])` over a `List[Int]` or a `Span` fails with
  "dynamic element projection requires checked indexed storage, got
  List[Int]", where the pin prints the element.
  - The checker takes the syntactic `l[i]` as an index projection of the
    struct itself rather than the place the selected `__getitem__`'s
    reference names; a constant index into compiler-private storage
    (`Tuple`'s `self[i]`) is the only shape that works.
  - Probe: `conformance/probes/pointer_to_runtime_subscript.mojo`.
  - Probe: the bundled `VariadicList.__deinit__` reaches each element
    pointer through its span (`elements[unsafe_offset=i]`) where upstream
    writes `Pointer(to=self[i])`.
  - Probe: a constant index fails the same way over an `Array`:
    `Int(Pointer(to=a[1])) - Int(Pointer(to=a[0]))` over `var a: Array[Int,
    3] = [1, 2, 3]` reports "dynamic element projection requires checked
    indexed storage, got Array[Int, 3]", where the pin prints `8`.
  - Found while landing R743 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1305 A reference returned through a pointer a call yields fails
  MIR verification**

  Problem: `return self.ptr()[unsafe_offset=i]` from a `-> ref[...] Int`
  method fails with "register has no checked type" for the reference's
  `ref.make`, whose place is rooted at an untyped slot holding the call's
  result, where the pin prints the element.
  - The same pointer bound to a local first (`var p = self.ptr(); return
    p[unsafe_offset=i]`) runs.
  - Probe: `conformance/probes/reference_through_call_result_pointer.mojo`.
  - Probe: the bundled `VariadicList.__getitem__` binds its span's pointer
    before indexing it, where upstream returns
    `self._value.unsafe_ptr()[unsafe_offset=idx][]`.
  - Found while landing R1073 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3770 A `ref` clause's mutability cast is held beside its origin, not
  in it**

  `def g[o: Origin, //](ref[ImmOrigin(o)] b: Int) -> Int` over a mutable `x`
  runs, where the pin rejects `g(x)`: "value passed to 'b' cannot be converted
  from 'Int' to ref 'Int'".
  - Cause: `Checker::lower_ref_clause` (`checker/origins/clause.rs`) types the
    argument over `o` itself, with the cast's `mut` as the reference's
    mutability, so the call infers `o` from it. Upstream's origin is the cast
    (`#lit.origin.mutcast`), over which nothing infers `o`.
  - Lever: give the clause `origin::mut_cast`, and let a cast through
    `OwnBinders::origin` (`traits_support.rs`), `CallReferences::is_self_rooted`
    (`origins/references.rs`), and `instantiate_bound_origin`.
  - `Checker::check_reference_operand` (`origins/solve.rs`) then needs no test
    of the clause's own mutability.
  - Found while landing R3765 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3771 A `ref` clause that calls a method is matched by its shape, not
  typed as an expression**

  `Checker::delegated_call_origin` (`checker/origins/binders.rs`) reads a clause
  such as `ref[self.items.at()]` from the callee's one `ref`-returning overload
  and refuses any other. Upstream's `processRefOriginSpecifier` emits the
  operand as any expression and takes the origin of the reference it is.
  - Probe: a clause over a method with two `ref`-returning overloads.
  - Probe: a clause over a free function's call, `ref[pick(a)]`, which is
    "origin clauses must name origins or parameter places".
  - Lever: declare the arguments typed so far where `infer` reads names, and
    infer the operand there. `Checker::clause_place` already reads a local of
    the function around the signature so.
  - Found while landing R3765 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3772 A body cannot dereference a pointer over an interior its own
  parameter tags**

  `return p.unsafe_origin_cast[o._get_owned_interior[n]]()[]` over
  `n: StringLiteral` is rejected ("interior origin name must be a string
  literal, it cannot be parametric when used"), where the pin runs it and
  prints 1.
  - Cause: `reject_parametric_interior` (`checker/call_inference.rs`) refuses
    every call whose result names such an interior. Upstream's
    `checkInteriorOriginName` (`CheckLifetimes.cpp`) refuses only an interior
    the body tracks, once it is used.
  - Lever: move the rule to `check-lifetimes`, over the interiors it tracks.
  - Probe: the same body in a method over the struct's tag, `Self.tag`.
  - Found while landing R3765 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1299 `origin_of` over origin values is rejected**

  Problem: `-> ref[origin_of(Self.origin, self_origin).unsafe_mut_cast[
  Self.mut]()] Int` stops with "Undefined variable 'Self'", where the pin
  prints the element.
  - `origin_of` reads its arguments as places. Upstream's also takes
    origin values and unions them, and the clause's `unsafe_mut_cast`
    already lowers (`assets/ok/origin_unsafe_mut_cast.mojo`).
  - It is upstream's `VariadicList.__getitem__` result, so the bundled one
    returns `ref[origin_of(self)]`.
  - Probe: `conformance/probes/variadic_list_getitem_origin.mojo`.
  - Probe: `def g[o1: Origin, o2: Origin](p: Pointer[Int, origin_of(o1, o2)]) ->
    Int` stops with "Undefined variable 'o1'". A result `Pointer[Int,
    origin_of(o1, o2)]` does too.
  - Probe: `mut bag: Bag[origin_of(p, q)]`, filled from a `Pointer[_, p]` or a
    `Pointer[_, q]`, stops the same way. The pin runs it and keeps both sources
    alive while `bag` lives (R3588).
  - Found while landing R743 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3536 A trailing comma in a `ref[...]` origin list is rejected**

  `def pick(ref a: Int, ref b: Int) -> ref[a, b,] Int` stops at the `]` with
  "Expected an expression", where the pin accepts the comma, as Mojito does
  in `origin_of(x, y,)`.
  - `parse_optional_origin_specifier`
    (`crates/mojito-parser/src/parser/items.rs`) reads another origin after
    every comma. An argument's `ref[a, b,] x` takes the same path.
  - Found while landing R3512 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1952 `StringSpan`'s canonicalizing constructor
  `__init__(other: StringSpan, out self: StringSpan[ImmOrigin(other.origin)])`
  is not declared**

  `StaticString(P)` over a `StaticString` parameter or local is rejected
  ("expected a reference whose origin is the supplied 'origin'
  argument"), where the pin prints it through that `@implicit` constructor.
  - Declaring it verbatim in `std/string.mojo` fails to package: a bare
    `StringSpan` parameter type inside the struct's own declaration is
    "expects 0 type argument(s), got 1", and the result type's
    `ImmOrigin(other.origin)` reads an argument's origin parameter.
  - Probe: `def f[P: StaticString](): print(StaticString(P))`, and
    `comptime assert True, StaticString(P)`; both print or pass at the pin.
  - Probe: upstream `Span`'s `@implicit __init__(other: Span, out self:
    ImmSpan[other.T, other.origin])`, and any `out self: V[other.T,
    ImmOrigin(other.o)]` over a bare `other: V` ("type 'V' expects 1 type
    argument(s), got 2"); the bundled `Span` spells it over its own origin
    binder (`other: Span[Self.T, o], out self: Span[Self.T,
    ImmOrigin(o)]`) until this lands.
  - Found while landing R1881 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R696 A reference argument invalidated by a later argument is
  rejected where the pin runs the call**

  Problem: `two(d["k"], d.pop("k"))` and `(d["k"], d.pop("k"))` are
  rejected as a use of an invalidated interior reference `d["value"]`,
  where the pin compiles them and raises `DictKeyError` at run time.
  - The rejection comes from the R685 setup read of a reference result
    (`setup_reference`), which a display joined in R686.
  - `two(lst[0], bl(lst))` over a `List` is rejected at the pin too, so
    the difference is specific to how the pin's `Dict` lookup reads.
  - Found while landing R686 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1212 A dereference of a pointer an ordinary call returns is not a
  place**

  Problem: `bump(idp(p)[])` over `def idp[o: MutOrigin](v: Pointer[Int, o])
  -> Pointer[Int, o]` fails with "write-back parameter 0 of 'bump' has no
  caller place", and `ref r = idp(p)[]` then `r = 11` leaves `x` at `7`,
  where the pin writes through both.
  - The `ref` binding copies silently: `origin_place` has no place for the
    call, so `materialized_reference_actual` materializes the pointee.
  - A pointer formed in place (`Pointer(to=x)[]`, an origin cast, an
    offset) takes a hidden holder slot in `materialize_temporary_holder`;
    an ordinary call's pointer result cannot yet.
  - Cause: MIR's `$mat_r` slot (`temporary_slot`) loans what
    `aggregate_borrows_unmaterialized` finds, which misses the owner loan
    the read path's `$ptr_tmp_r` slot (`temporary_pointer_deref`)
    establishes. Materializing the call drops that loan, and
    `assets/ok/call_result_pointer_deref_keeps_owner.mojo` prints `None`.
  - Fix: one slot that carries the pointer's loans for reads and places
    alike.
  - Probe: `return self.ptr()[]` under `-> ref[self.x] Int` also needs
    R1213.
  - Found while landing R679 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1213 A method's pointer result over a field of `self` borrows
  the whole receiver at the call**

  Problem: `def ptr(ref self) -> Pointer[Int, origin_of(self.x)]` then
  `var p = s.ptr()` and `poke(s.y, p)` over `poke(mut y: Int, p:
  Pointer[Int, _])` is rejected as aliasing `s.y`, where the pin prints
  `4`: the call's result is at `origin_of(s)`, not `s.x`.
  - `var p = s.ptr(); print(p[])` runs, since R2928 converts the body's
    `Pointer(to=self.x)` to the widened signature origin.
  - Cause: a receiver pointer origin (`SelfOriginAttr`, projected by
    `OriginFieldAttr`) carries interior tags but no field path, so the
    signature widens `origin_of(self.x)` to the whole receiver
    (`explicit_origin_argument`, `origins/binders.rs`).
  - Probe: under a declared `ref[o] self` the same `poke(s.y, p)` is
    rejected the same way: the signature widens the field to `o`
    (`clause_bound_place`, `origins/ref_params.rs`), where the pin reads
    `o.x`. An origin parameter carries no field path either.
  - Found while landing R679 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R678 A callee's returned reference register is typed mutable and
  untracked**

  Problem: in `def field(w: W) -> ref[origin_of(w.t)] Int: return w.t`, MIR
  types the `ref.make` register as `ref { Int, origin_untracked { mutable:
  true }, mutable }`, where the declared result is an immutable reference
  rooted at `w.t`.
  - Callers are unaffected, because the call site re-derives the origin
    from the contract.
  - It is a verifier-facing inaccuracy in `ref.make` typing.
  - Found while landing R672 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1323 A pointer cast to an unsafe any-origin keeps no owner alive**

  `Pointer(to=x).unsafe_origin_cast[MutUnsafeAnyOrigin]()` stored in a
  struct and read after `x`'s last use reads a destroyed `x`: the VM traps
  with "field access on non-struct <moved>", where the pin keeps every owner
  alive to the end of the scope and prints its value.
  - Natively the same program reads freed storage.
  - Probe: the `rebinding_reference_aggregate_releases_each_owner_generation_once`
    program of `tests/drops_test.rs` with each `Borrowed(Pointer(to=x))`
    spelled through that cast.
  - Probe: the same test as written (an implicit conversion to
    `Borrowed[MutUnsafeAnyOrigin]`) and
    `branch_rebinding_reference_aggregate_does_not_double_drop_owners`,
    both `#[ignore]`d on this entry.
  - Found in the 2026-10-24 overnight-gate triage.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2389 An `Origin` construction from a raw origin read is not an
  origin argument**

  `S[ImmOrigin[_mlir_origin=o._mlir_origin]()]` over `struct S[o:
  ImmOrigin]` is rejected ("expected origin_of(place) or a builtin Origin
  value, found a runtime value"), where the pin reads it as the origin
  `ImmOrigin(o)`.
  - `origin_construction_attribute` (`checker/origins/binders.rs`) reads
    only an `Origin[_mlir_origin=__mlir_attr[…]]()` construction, so a
    construction over a raw read (`X._mlir_origin`) or a raw binder names
    no origin.
  - The comptime alias `comptime O = ImmOrigin[_mlir_origin=
    origin_of(x)._mlir_origin]` already resolves; only the construction
    `O()` as an origin value does not.
  - Probe: the struct slot above, inside `def f[o: MutOrigin](ref[o] x:
    Int)`.
  - Probe: `var a: Pointer[Int, Origin[_mlir_origin=r]()]` in `def g[r:
    _LitOriginTypeOfMut[False]](x: Int)` is "type mismatch for
    Pointer origin … found a runtime value"; the pin runs it.
  - Found while landing R2386 (2026-11-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2387 A returned reference's mutability is not checked against
  the `ref` result's**

  `def h[o: ImmOrigin](ref[o] x: Int) -> ref[o.unsafe_mut_cast[True]()]
  Int: return x` is accepted, where the pin rejects it: "cannot return
  reference with incompatible origin mutability: 'False' vs 'True'".
  - The same holds without a cast: `def k(x: Int) -> ref[MutAnyOrigin]
    Int: return x` checks, and its call then fails in the VM ("stale
    reference to frame").
  - The return check compares the returned place against the declared
    origin, never the declared mutability (`ReturnRefContract::result`).
  - Probe: both functions above, each printing `h(x)` or `k(x)` from
    `main`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2616 A `ref[self.p.origin]` result returning a dereference of
  that pointer is rejected**

  `def count(self) -> ref[self.p.origin] Int: return
  self.p.unsafe_offset(8).unsafe_bitcast[Int]()[]`, over a field `var p:
  Pointer[Byte, MutUntrackedOrigin]`, is rejected with "cannot return
  reference with incompatible origin: the returned place lies within the
  declared origin but is not that origin", where the pin runs it.
  - The pointee of a pointer whose origin is the declared origin is that
    origin's memory, not a place inside the receiver.
  - Probe: a struct `Box` holding that field over a 16-byte `alloc`,
    whose `main` stores `5` at offset 8, runs `b.count() += 1`, and
    prints `b.count()`. The pin prints `6`.
  - Probe: upstream's `String._refcount`, a `ref[self._ptr_or_data.origin]
    Atomic[Int]` (R2615 has the restore).
  - Probe: `assets/ok/generic_function_origin_binder.mojo`'s `first_ref`,
    returning `s[0]` over `s: Span[T, o]` as `ref[o] T`, fails the same
    way at `beeb0dfc6` (found while landing R2646).
  - Probe: `assets/ok/origin_binder_mutable_ref_result.mojo`'s `at_span`
    and `assets/ok/temporary_span_reference_result_store.mojo` fail the
    same way, the returned origin `o` projected to its `element` interior
    (found while landing R2652).
  - Probe: `def f(p: Pointer[S, _]) -> ref[p.origin] Int: return p[].a`,
    and `return p[]` under `ref[p.origin] S`, are rejected with "returned
    reference escapes storage outside its declared origin", where the pin
    runs both (found while landing R3486).
  - Found while landing R2604 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2381 `Origin` declares no `equals` or `contains` predicate**

  Upstream's `Origin.equals[rhs]` and `Origin.contains[element]` are
  `#lit.origin.eq` predicates, legal only in `where` clauses, and
  `std.origin` declares neither.
  - Upstream's `Pointer._OriginCastType … where O.contains[Self.origin]`
    uses them.
  - Probe: `def k[o: Origin[mut=False]]() -> Bool: return o.equals[o]`
    is "type 'Origin[false]' has no field 'equals'"; the pin prints `True`
    for `k[ImmStaticOrigin]()`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2384 A named origin whose `mut` is symbolic is rejected**

  `S[UntrackedOrigin[mut=m]]()` inside `def f[m: Bool]()` is rejected ("a
  raw origin attribute whose mutability is symbolic"), where the pin
  accepts it.
  - Every origin (`mojito-dialect/src/lit/origin_attrs.rs`) holds an
    `!lit.origin` type, whose `OriginMutSlot` can be an expression, but
    `Checker::named_origin_value` reads only a closed one.
  - The bundled `Pointer.as_unsafe_any_origin` needs it
    (`UnsafeAnyOrigin[mut=Self.mut]`).
  - Probe: declare `as_unsafe_any_origin` in `std/memory/pointer.mojo`;
    `print(Pointer(to=x).as_unsafe_any_origin()[])` then prints `5`, as
    at the pin.
  - Probe: the bundled `CStringSpan` omits upstream's
    `as_unsafe_any_origin`, which calls the pointer's
    (`stdlib/std/string.mojo`).
  - Lever: read the symbolic mutability into the origin's type, as a pointer's
    is.
  - Probe: the line above.
  - Depends on R2422, R2420 (the declared member resolves).
  - Model: Opus, Not Planned.

- [ ] **R2391 A raw origin is no compile-time value**

  `comptime r = Self.o._mlir_origin` over `struct S[o: ImmOrigin]` is
  rejected ("a raw origin of type 'LITImmOrigin' as a compile-time value
  (R2391)"), where the pin accepts it.
  - No constant is an origin, so `X._mlir_origin` reads
    only inside an origin slot, and a raw binder (`DeclExtra::Origin`'s
    `lit`) is a slot filler, not a value.
  - Lever: a value of type `LITOrigin[m]` whose node holds an `Origin`,
    read from the `_mlir_origin` argument of the operand's type, so
    `Origin[_mlir_origin=r]` can read it back.
  - Probe: the struct member above.
  - Probe: `comptime r = ImmStaticOrigin._mlir_origin; comptime O =
    Origin[_mlir_origin=r]; print(O.mut)` is "type 'Origin[false]' has no
    field '_mlir_origin'"; the pin prints `False`.
  - Found while landing R2344 (2026-11-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2392 `origin_of(x)` is not an expression of type `Origin`**

  `comptime O = origin_of(x); print(O.mut)` in a function is rejected
  ("Undefined variable 'origin_of'"), where the pin prints `True`.
  - `origin_of` resolves only inside origin slots, `ref[...]` clauses,
    and pointers.
  - Lever: type `origin_of(place)` as `Origin[mut=<the place's
    mutability>, _mlir_origin=<the place's origin>]`; it lowers to
    `struct.create` like any `Origin` value.
  - Probe: the line above in `main` over `var x = 1`.
  - Probe: `comptime e = ImmOrigin(origin_of(x)); print(e.mut)` in `main`
    over `var x = 1` is "no constructor overload matches"; the pin prints
    `False`.
  - Probe: declare upstream's second
    `Pointer._get_ref_with_unsafe_interior_origin[name](self, ref base:
    Some[AnyType])` overload verbatim in `std/memory/pointer.mojo`. Its
    body's `comptime res_origin =
    origin_of(base)._get_owned_interior[name]` stops the library
    packaging with this error. Then
    `q.unsafe_ptr()._get_ref_with_unsafe_interior_origin["element"](l)`
    over two distinct lists, with `s += 5` through the result, prints `12
    12` for `q[0]` and the result, as at the pin.
  - Found while landing R2344 (2026-11-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3484 A nested `def`'s `ref[o]` clause cannot name an enclosing
  origin parameter**

  In `def refs[o: MutOrigin](ref[o] xs: Int, k: Int)`, a nested `def pick(i:
  Int) {mut xs, k} -> ref[o] Int: return xs` is rejected ("Undefined
  variable 'o'"), where the pin prints `6` for `pick(0) = 5` and `pick(0) +
  k` over `k = 1`.
  - Only the `ref[...]` clause of the nested signature fails. A nested
    `Pointer[Int, o]` annotation, and `o` named in the nested body, run.
  - Probe: `def pick(ref[o] y: Int) -> Int`, with no capture list, fails
    alike, where the pin prints `4` for `pick(xs) + k` over `3` and `1`.
  - Once it checks, it is the first closure whose `__call__` witness
    returns a reference (`mojito_emit::closure_analysis::forwarded_reference`). Pin
    it beside `emits_storage_members` (`tests/emit_test.rs`).
  - Found while landing R3451 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2393 An origin slot does not read a local `comptime` origin
  value**

  `comptime O = o; var p: Pointer[Int, O] = Pointer(to=x)` in `def h[o:
  ImmOrigin](ref[o] x: Int)` is rejected ("Undefined variable 'O'"),
  where the pin prints `3` for `h(x)` over `x = 3`.
  - The origin-slot readers (`resolve_origin_param_arg`,
    `explicit_origin_argument`, `named_origin_value`) recognize only
    binder names and declared module values.
  - Lever: read any compile-time value of `Origin` type through its
    type's `_mlir_origin` argument, as upstream does; find the sites with
    `rg -n "enclosing_origin_type_param|named_origin_value"
    crates/mojito-checker/src`.
  - Probe: the shape above.
  - Found while landing R2344 (2026-11-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2944 A temporary `match` subject is destroyed before a case's
  `var` binding that dies at the same use**

  `match loud(): case (var x, ref y): print(x.v, y.v)`, with `loud() ->
  Tuple[Loud, Loud]` over `Loud(4), Loud(5)` that print when destroyed,
  prints `del loud 4`, `del loud 5`, `del loud 4` after the body, where
  the pin destroys `x` first and prints `4`, `4`, `5`.
  - The hidden `var $match<id>` anchor and `x` both die at the `print`;
    the pin destroys them in reverse declaration order, as it does two
    locals, and Mojito destroys the anchor first.
  - Probe: the shape above; with no `ref` binding the case takes the
    subject apart (R2906) and the order already matches.
  - Found while landing R2906 (2026-12-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2964 An augmented assignment to a reference a `mut self` call
  returns is rejected as a use of an invalidated interior reference**

  `d.get_or_insert("b", 0) += 1` over a `Dict[String, Int]` is rejected
  with "use of invalidated interior reference 'd["value"]'", where the pin
  runs it and `d` holds `{b: 1}`.
  - `ref r = d.get_or_insert("b", 0); r += 1` runs on both sides, so the
    gap is the augmented assignment's own reading of its target.
  - The call's `mut self` access of `d` appears to invalidate the
    interior reference it returns before `__iadd__` reads it.
  - Probe: the line above, and the same over the deprecated
    `setdefault`.
  - Found while landing R2918 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3373 A move of an owner a live reference still reads reports a
  loan conflict where the pin reports a use of the uninitialized owner**

  The check of loans of places rejects the end of a value a live
  whole-place loan keeps alive as "access to 'x' conflicts with live
  reference 'r'". Upstream has no loan check: `CheckLifetimes` keeps a live
  reference's origin alive, and reports the later use through it as a use
  of the uninitialized owner.
  - Fixture: `assets/ownership_error/capturing_lambda_display_moved_capture.mojo`.
    Mojito says `access to 'label' conflicts with live reference
    'measure'`. The pin says `use of uninitialized value 'label'`
    (`conformance/assets-mojo-errors.tsv`, the rejection agrees).
  - Probe: the program of
    `tests/vm_test.rs::moving_an_iterable_while_its_generic_iterator_lives_rejects`,
    which reports `access to 'items' conflicts with live reference 'it'`
    at the move of `items`.
  - Lever: the scan of moves (`check_lifetimes/moves.rs`) reads, at each
    read of a reference, the owner places its whole-place loans name, as
    upstream's origin liveness does. The end-of-value branch of
    `access_conflict` (`mojito_dialect::loan_lattice`) then goes.
  - Depends on R3275 (one copy of the check).
  - Model: Opus, Planned.

### Catch Up To Current Mojo: Calls, Overloads, Conversions, And Traits

Track: `calls`.

Within the track, an entry Mojito runs to a wrong result, or accepts where the pin rejects, comes first; then one it rejects where the pin runs it; then a verdict that is right with the wrong words.

- [ ] **R3823 A call infers no origin parameter from a function's type**

  `def app[z: MutOrigin](f: def(Pointer[Int, z]) thin -> Int) -> Int`, called as
  `app(f)` over an `f: def(Pointer[Int, w]) thin -> Int`, is refused with "type
  mismatch for argument to 'app'", where the pin infers `z` as `w` and runs it.
  - An argument that lends `z` (`p: Pointer[Int, z]`) binds it, and the function
    type then takes the binding.
  - Probe: `app(get[origin_of(x)])` over `get[w: MutOrigin](p: Pointer[Int, w])`
    is refused the same way.
  - Lever: `bind_callable_tail_pattern` (`checker/origins/construct.rs`) descends
    applications, references, and tuples. A function type's arguments and result
    are the parts it leaves out. A part that names the function type's own
    parameter binds nothing.
  - Found while landing R3818 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3839 A callable bound that names an origin parameter refuses every
  closure over that origin**

  `def apply[o: Origin[mut=False], //, F: def(Pointer[Int, o]) -> None](f: F, p:
  Pointer[Int, o])`, called with a closure whose argument is `Pointer[Int,
  ImmOrigin(origin_of(a))]` and a `p` over the same origin, is refused with
  "declared callable contract ... is incompatible". The pin prints `1 3`.
  - The contract in the error still names `o`, though `p` lends it. `o` bound
    explicitly (`apply[ImmOrigin(origin_of(a))](f, p)`) is refused too.
  - Site: `validate_callable_parameter_bounds` (`checker.rs`), whose contract
    `Solutions::of_instance` closes. Why `o` stays open there is not verified.
  - A type parameter closes: the same program over `F: def(List[T]) -> None`
    runs, and so does a bound with an origin parameter of its own (`F: def[u:
    ImmOrigin](Pointer[Int, u]) -> None`).
  - Probe: `F: def(mut Bag[o]) -> None` over a closure that captures a pointer
    and stores it in the bag. The pin keeps the source alive while the bag
    lives.
  - Found while landing R3588 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3840 `.copy()` of a pointer that a list subscript names fails in the
  emitter**

  `var x = ps[0].copy()` over `ps: List[Pointer[Int, ImmOrigin(origin_of(a))]]`
  stops with "invalid checked program: `main`: call.reference_result is not
  emitted yet". The pin prints `5` for `x[]` over `var a = 5`.
  - `p.copy()` over a local `p` runs, and so does `spans[0].copy()` over a list
    of `Span`s.
  - Found while landing R3588 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3647 A lambda must parenthesize and type its arguments**

  Since upstream `86d0009412c` and `28cb48e539a`, `lambda x, y: x + y` and a
  partly typed `lambda (x, y: Int): ...` take the missing types from the
  context. Mojito reports "unparenthesized lambda arguments are not
  supported".
  - Without a context that gives the types, the pin reports "lambda is not
    fully typed, add missing type annotations on arguments and parameters".
  - The design is `Mojo/proposals/partially-untyped-lambda.md`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3648 A lambda's result type and `raises` are not inferred from its
  body**

  With no `->`, the pin infers the result type from the lambda's expression
  (`90f6d5c1e80`), and with neither `->` nor `raises` it infers `raises` too
  (`9dc0142a266`). Mojito fixes an omitted result to `None`.
  - Several raised error types unify to `Error`.
  - Probe: `var f = lambda (x: Int): x + 1` then `print(f(2))` prints `3` at
    the pin.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3649 An assignment through a reference-returning call evaluates its
  right side first**

  In `get(s) = level()` the pin calls `get` before `level` since
  `d82912a5247`. Mojito calls `level` first.
  - Probe: with each function printing its name, the pin prints `get`, then
    `level`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3650 A function type cannot take a `mut *args` pack**

  `f: def(mut *args: *Ts) thin -> None` is a parameter type at the pin, and a
  function with separate `mut` arguments converts to it (`62759cd0fb4`).
  Mojito's parser reports "a function-type parameter name must be an
  identifier".
  - Probe: `def call[*Ts: AnyType](f: def(mut *args: *Ts) thin -> None, mut
    *args: *Ts)` calling `f(*args)`, given a `bump` that adds one to each of
    two `mut` integers, leaves `2 3` for `call(bump, x, y)` over 1 and 2.
  - Upstream's test is
    `Mojo/test/mojo-integration/variadic_splat_thin_fn_conversion.mojo`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3651 `P.__init__` of a `@fieldwise_init` struct has the wrong
  function type**

  The synthesized initializer takes its arguments as `var`, so the pin types
  `P.__init__` as `def(var x: Int, var y: Int) thin -> P` and rejects it for
  `def(Int, Int) thin -> P`. Mojito does the opposite.
  - `assets/ok/initializer_value.mojo` is ledgered here. A handwritten `def
    __init__(out self, x: Int)` still converts to `def(Int) thin -> Q` on
    both.
  - Mojito's error prints the two types alike, since it leaves out the `var`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3886 An error a `finally` raises overwrites the pending one without
  destroying it**

  When a `finally` raises while an error of its own type is pending, the new
  error is stored over the old one. The old error is never destroyed, and the
  new one is destroyed twice.
  - Upstream puts the body of a raising `finally` in a `try` of its own, so its
    errors have slots apart from the pending one's, and forwards each to the
    enclosing context (`handleRaisingFinallyRegion`, `ParserStmts.cpp:3844`).
  - Probe: with `BErr` a struct of one `String` field whose `__deinit__` prints,
    `try: try: raise BErr("a") finally: raise_b()` in an outer `except e:
    print("caught", e)`, where `raise_b` raises `BErr("b")`. The pin destroys
    each error once. Mojito prints the line of `b` twice and none for `a`.
  - Probe: the same where the pending error is an `AErr` the outer clause
    converts to `BErr`.
  - Lever: `Emitter::forwarding_handler` and `RaiseContext`
    (`mojito-emit/src/try_stmt.rs`) already build such a `try`. The check must
    also collect what a `finally` raises apart from the rest
    (`Checker::forward_try_errors`, `checker/try_stmt.rs`).
  - Found while landing R3879 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3630 A function with a bare `ref` parameter does not conform to a
  `def(ref ...)` bound**

  Problem: `pick(ref a: Pair, b: Int) -> Int` passed to
  `use[F: def(ref p: Pair, q: Int) -> Int](f: F, ref p: Pair)` is refused
  with "declared callable contract ... is incompatible". The pin runs it.
  - Cause: the function declares the `x_is_mut` and `x_is_origin` binders of
    its `ref`, and the function type declares none. Upstream's function type
    declares them too, so the two are generators of one shape.
  - Here a function type types a bare `ref x` over an implicit origin of its
    own at an unsolved mutability instead
    (`ImplicitOrigins::with_bare_references`,
    `crates/mojito-checker/src/checker/origins/sig.rs`).
  - A struct whose `__call__` takes the same parameters does conform:
    `infer_bare_references` (`checker/origins/references.rs`) retypes the
    method the same way.
  - Lever: declare the two binders on the function type, as
    `ast::ref_binder_names` spells them for a `def`, then delete both
    functions.
  - Probe: `struct Good(def(ref first: Pair) -> ref[first.left] Int)`, which
    runs today and at the pin, must keep running.
  - Found while fixing the gate (2026-12-24), and failing before it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3632 A nest of run-time operators with the call on its right
  checks in time exponential in its depth**

  Problem: `2.0 * (2.0 * (... f(1.5)))` takes about six times longer per
  level: 0.2 s at four levels, 7.5 s at six. The left nest
  `((f(1.5) * 2.0) * 2.0)` stays at 9 ms.
  - The same holds over a local (`2 * (2 * n)`, 0.9 s at six levels) and
    for `+`.
  - Probe: nested conversions (`Int(Float64(Int(...)))`) take about three times
    longer per level, 4.5 s at five levels (2027-01-01).
  - It is as slow on 2026-12-11, so it is not what slowed
    `nested_overloaded_operator_folds.mojo` until 2026-12-24.
  - Lever: `infix_value` in
    `crates/mojito-checker/src/checker/constraints.rs` and its callers,
    which build a right operand more than once.
  - Done when a fixture of twelve levels checks in under a second.
  - Found while fixing the gate (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2958 A call passing `__list_literal__` binds its callee's
  `__literal_size__` only through a refined `out self` type**

  At the pin, a call passing the keyword `__list_literal__` binds the
  callee's own `__literal_size__` to its positional count, the receiver
  included, overriding an explicit binding, whatever the callee's
  signature. Mojito binds it only in `solve_refined_construction`, where
  an initializer's `out self` type names it, as `Array`'s does
  (`Array[Self.T, __literal_size__]`), so any other type's
  `__init__[*, __literal_size__: Int](out self, *elems: T,
  __list_literal__: NoneType)` matches no display.
  - Probe (wrong result): `def k[*, __literal_size__: Int](*xs: Int,
    __list_literal__: NoneType) -> Int: return __literal_size__`;
    `k[__literal_size__=5](1, 2, 3, __list_literal__=None)` prints `3` at
    the pin and `5` in Mojito (`target/probes/r3030/src/ls7.mojo`).
  - Probe: the same `g(1, 2, 3, __list_literal__=None)` prints `3` at the
    pin; Mojito cannot infer `__literal_size__` (`ls3.mojo`).
  - Probe: a method `m[*, __literal_size__: Int](self, *xs: Int,
    __list_literal__: NoneType)` called `w.m(1, 2, 3, 4,
    __list_literal__=None)` prints `5` at the pin, counting the receiver;
    Mojito matches no overload (`ls6.mojo`).
  - Probe: `var v: V = [1, 2, 3]` over a struct `V` declaring that
    initializer beside a plain `__init__(out self, *elems: Int)` prints
    `30` for `self.n = __literal_size__ * 10` at the pin, where Mojito
    reports "no constructor overload matches the supplied arguments".
  - Probe: the pin's `SIMD` splits its element-list initializer in two: a
    plain `*elems` one, and that literal one, whose `comptime assert
    __literal_size__ == Int(Self.length)` rejects a display of the wrong
    length at compile time. The bundled `stdlib/std/simd.mojo` keeps the
    previous pin's single initializer with `__list_literal__: NoneType =
    None`.
  - Probe (wrong result): beside `def area(s: Some[Sized]) -> Int`, a
    `def area(x: Int) -> Int` makes `print(area([1, 2]), area([1, 2,
    3]))` print `1 1`. Both pick the `Int` overload, so the display builds
    a `SIMD[int, 1]`. The pin rejects it with "expected 1 elements in the
    SIMD list literal, found 2". Mojito's runtime `assert` is off by
    default and the initializer copies only `elems[0]`
    (`target/probes/ovl/a.mojo`, found writing the internals book).
  - Probe (wrong result): over a struct `P` with `__add__(self, o: List[Int])`,
    `p + [[1, 2], [3]]` builds each inner display as an `Int` and runs. The pin
    rejects it with "expected 1 elements in the SIMD list literal, found 2". A call
    `f([[1, 2], [3]])` at a `List[Int]` does the same. The operator was rejected
    before R3610 (2027-01-01), for its default type.
  - The pin prints the binding as a keyword of the initializer
    (`Array[__literal_size__=Int(2)](…)`), so it is a callee parameter
    the call binds, not a type argument.
  - Sites: the count pair `solve_refined_construction`
    (`checker/declarations.rs`) puts first, which the unrefined
    initializer, free-function, and method solves lack.
  - Found while landing R2917 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3042 A refined initializer does not solve a struct binder from
  its collector's elements**

  `Array(1, 2, 3, __list_literal__=None)` prints `3 3` at the pin, which
  deduces `Self.T` from the `var *elems: Self.T` collector. Mojito reports
  "cannot infer type parameter 'T' of 'Array' from the arguments".
  - Probe: the line above, and `Array(s, String("y"),
    __list_literal__=None)`, printing `x x` (`target/probes/r3030/src/m4.mojo`).
  - Probe: a user `S2[T, n]` whose refined literal initializer takes
    `var *elems: Self.T`, called `S2(7, 8, __list_literal__=None)`,
    prints `2 2` (`p2.mojo`).
  - `Array[Int](1, 2, 3, __list_literal__=None)` runs (`p1.mojo`), and no
    display reaches the gap: an uncontextualized display merges its
    elements and constructs at `Array[T, n]`.
  - Site: `solve_refined_construction` (`checker/declarations.rs`). The
    collector's overflow does reach its argument pairs, so the cause is
    not yet located there.
  - Found while landing R3030 (2026-12-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3421 A `Pointer` subscript at a struct `Indexer` fails MIR
  verification**

  `p[o]` over `p: Pointer[Int, MutUntrackedOrigin]` and `o` a struct
  conforming to `Indexer`, or a type parameter bound by it, stops with
  an internal "invalid checked program" error. The pin prints `6 7` for
  both probes, with a deprecation warning asking for `unsafe_offset=`.
  - Probe: a memory-only `Offset` (`target/probes/r3412/indexof_mem.mojo`)
    fails with "receiver of 'Offset.__mlir_index__' is received by
    address but passes a Offset value", and the same for the generic
    `I`.
  - Probe: a `RegisterPassable` `Offset`
    (`target/probes/r3412/indexof_rp.mojo`) fails with "pointer
    conversion from ref[ImmUntrackedOrigin] Int to
    `!kgen.pointer<Offset>` changes the element type" in the concrete
    `at`.
  - Since R3286 (2026-12-23) the emitter refuses both probes. It does not
    build `index_of` and `int_from_index`, the only places the check records
    `IndexOf` (`checker/indexing.rs`, a `Pointer` or variadic-pack
    subscript).
    - Build the receiver as the emitter's `member_call` builds one, with
      `receiver_by_address` (`crates/mojito-emit/src/methods.rs`).
    - Both subscripts return a reference, so the emitter reaches them
      once R3415 lands.
  - Done when both probes print `6 7`, and their bodies emit as they
    lower (`tests/emit_test.rs`).
  - Depends on R3415.
  - Model: Opus, Not Planned.
- [ ] **R2947 A bare `raise` in an `except` clause does not parse**

  The pin re-raises the error the enclosing handler caught
  (`parseRaiseStmt`'s `caughtErrorVarDecl`, `ParserStmts.cpp:1705`), where
  Mojito's `raise` statement requires an operand.
  - Probe: `def run() raises: try: fa() except AErr as e: print("in", e);
    raise`, where `fa` raises `AErr(1)`, caught in `main` by `except e:
    print("outer", e)`: the pin prints `in AErr(code=1)` and `outer
    AErr(code=1)`; Mojito stops at the parse ("Expected an expression").
  - The raise moves the handler's error slot, which every handler has
    (its binding's, or a `$try_error<N>` for one without a binding),
    so a bare `raise` re-raises the handler's own type, routed like any
    raise of it.
  - Outside an `except` the pin rejects it; update `docs/grammar.md` first.
  - Found while landing R2899 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2948 A `try` whose body raises nothing does not warn that its
  `except` logic is unreachable**

  The pin warns `'except' logic is unreachable, try doesn't raise an
  exception` beside the clauses' `unreachable 'except' clause` warnings,
  located at the first expression of the first handler; Mojito emits only
  the clause warnings.
  - Probe: `assets/ok/try_unreachable_except_warnings.mojo`'s
    `nothing_raises`, whose pin run prints the warning at the handler's
    `print` argument (35:15); `tests/compiler_test.rs`
    `compiler_reports_unreachable_except_clauses` pins Mojito's three.
  - The pin also warns for one untyped clause (`try: print("x") except e:
    print(e)`), which warns nothing else.
  - The warning rides the checked warning channel
    (`NodeFacts::statement_warnings`), recorded by `Checker::check_try`
    when the body has no raise site.
  - Found while landing R2899 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3027 A free function cannot overload on `read` or `mut` versus
  `ref` alone**

  The pin accepts two free functions that differ only in one parameter's
  convention, `read` or `mut` against `ref`, and the `ref` ranking selects
  between them. Mojito rejects the second as "'f' is already declared in
  this scope", or declares both under one symbol.
  - Probe: `f[T](x: T)` beside `f[T](ref x: T)`, and `f[S](x: S)` beside
    `f[S](ref x: S)` over a `String` place and an rvalue: the pin prints
    `read` each time (`target/probes/R3021/r_b.mojo`, `r_h.mojo`).
  - Probe: `f[S](mut x: S)` beside `f[S](ref x: S)`, in either order: the
    pin prints `mut` (`r_i.mojo`, `r_n.mojo`).
  - Probe: `f(ref x: Int, y: Int)` beside `f(x: Int, ref y: Int)`: the pin
    reports `f(i, i)` ambiguous (`r_k.mojo`).
  - Probe: `f(s.v)` over `def f(ref x: Int)` beside `def f(x: Int)`: the
    pin calls the read one.
  - Probe: `f(x: Int)` beside `f(ref x: Int)` is admitted in either
    order, but both lower to `f$ov$Int`. Read first runs the `ref` body
    (`target/probes/R3021/r_e.mojo`). Ref first fails MIR verification
    ("is received by address but passes a Int value",
    `target/probes/R3021b/r_e2.mojo`). The pin prints `read` for both.
  - Cause: the redeclaration check and the overload symbol
    (`mojito-symbol/src/symbol.rs`) tell apart only an owned (`var`)
    parameter, not a `ref` one.
  - R64 is the same gap for methods.
  - Found while landing R3021 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2458 An explicit `_` call parameter for a defaulted parameter
  is not its default**

  `f[_](1)` over `def f[n: Int = 3](x: Int) -> Int: return n + x` fails
  with "cannot infer type parameter 'n' of 'f' from the arguments", where
  the pin takes the default and prints `4`.
  - Upstream's `_` unbinds the parameter explicitly, so an argument or
    the declared default then binds it; Mojito's call binding reads `_`
    as a value it must infer.
  - Probe: the shape above.
  - Probe: `Pointer(to=x).unsafe_address_space_cast[_]()` fails with "no
    overload matches the supplied arguments", where the pin takes the
    default `target` and prints the pointee.
  - Found while landing R2410 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2194 A `ref.make` of a call argument claims a permission its source lacks**

  Three `assets/ok` fixtures stopped compiling between the batch-4 and
  batch-7 instantiation baselines with "MakeRef destination recovers
  permission unavailable through its source capability".
  - `for_destructuring_lifetimes.mojo`, `for_destructuring_targets.mojo`,
    and `match_enum_cases_optional.mojo`
    fail in `main` after the
    pre-elaboration `inline-parametric` pass, and every later pass repeats
    the finding.
  - A fourth, `view_temporaries.mojo`, which failed in the
    `Point.write_to` instance after the post-elaboration pipeline, runs
    again since R2168 types an overloaded call's nested arguments once.
  - Suspected cause: R1920 (98f73647c) or one of the receiver-by-address
    changes before it (R1918, R2180) lowers a `mut`/`ref` or by-address
    argument as a `ref.make` of a place reached only through a read-only
    reference, and the inliner keeps that reference when it binds the
    callee's parameter.
  - First step: bisect the four fixtures over the commits after d024d953f.
  - Found by `scripts/instantiation-report --check` after batch 7
    (2026-11-14). The refreshed baseline records them as failed rows, so
    the ratchet no longer reports them.
  - Probe: `assets/extensions/ok/match_enum_tag_clusters.mojo` fails the
    same way in `main` after `inline-parametric` (seen at 1272f815c,
    2026-12-02).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2195 A pointer passed to a `mut` parameter is passed as a value**

  `assets/ok/mut_pointer_parameter_reassign.mojo` stopped compiling: the
  verifier rejects `main` with "argument 0 of 'write_back' is a `mut` or
  `ref` parameter but passes a Pointer[Int, ...] value" (now "is received
  by address but passes a …"), beside "MakeRef
  destination targets Int, incompatible with place storage Pointer[Int,
  ...]".
  - The `ref.make` for the argument is typed as the pointee rather than the
    pointer slot, so the call passes the loaded pointer instead of the
    slot's address.
  - Suspected cause: R1920 (98f73647c), which made a `mut`/`ref` argument
    its place's address and added the verifier rule, meets R1269
    (79d431aa3), which made a slot holding a pointer the pointer rather
    than its pointee.
  - Found by `scripts/instantiation-report --check` after batch 7
    (2026-11-14). The refreshed baseline records it as a failed row, so
    the ratchet no longer reports it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2089 A conformance's constraint need not imply its ancestors'**

  Problem: `struct S(Derived, Base where False)`, where `trait
  Derived(Base)`, compiles, where the pin rejects it with "constraint for
  'Derived' does not imply constraint for ancestor trait 'Base';
  strengthen the derived constraint by adding the ancestor's constraint
  with 'and'".
  - A conformance list is never checked for a refined trait whose
    condition is weaker than an ancestor's own entry in the list; the
    conditions are only read back per trait (`struct_conformance_conditions`,
    `checker/traits.rs`).
  - Probe: `assets/type_error/owned_iteration_linear_user_iterator.mojo`
    declares `Drain(Iterator, Deinitable where False, Movable)`, which the
    pin rejects at the list since `Iterator` refines `Deinitable` (R669),
    and Mojito rejects only at the owned loop; its `expect` line should
    move to the pin's words.
  - Probe: `struct S(ImplicitlyCopyable, not Copyable)` is accepted, where
    the pin says "trait 'ImplicitlyCopyable' requires ancestor trait
    'Copyable', which is opted out with 'not'; remove one of the entries";
    `enum E(ImplicitlyCopyable, not Copyable)` is the same list.
  - Found while landing R669 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2090 A trait's associated type does not meet its own bound in
  the trait's signatures**

  Problem: `def take(self, b: Box[Self.Element]) -> Int` in `trait Src`,
  for `comptime Element: Movable` and `struct Box[T: AnyType]`, is
  rejected with "type 'Self.Element' for parameter 'T' does not conform to
  trait 'AnyType'", where the pin accepts it.
  - The struct application's bound check does not read `Self.Element`'s
    declared bound (`Movable`) from the trait's associated-member
    declaration, so even `AnyType` fails; a `def f[E: Movable](b: Box[E])`
    over a function binder checks.
  - `List[Self.Element]` checks, so `List`'s path differs from a user
    struct's.
  - Probe: `Optional[Self.Element]` as a trait method's result fails the
    same way, which blocks upstream's `Iterator.nth` (R2091).
  - Found while landing R669 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1172 Overloads that differ only in compile-time parameter types
  collapse to the last one**

  Problem: `g[DType.int8]()` over `def g[d: DType]() -> Int: return 1`
  beside `def g[n: Int]() -> Int: return 2` prints `2`, where the pin
  prints `1`.
  - A free function's lowered name spells its run-time signature only
    (`overload_support::callable_lowered_name`), so the two
    declarations share one symbol and the later replaces the earlier.
  - A trait-valued overload (`g[Tr: type_of(AnyType)]` beside
    `g[n: Int]`) shares it: `g[Copyable]()` prints `2`, the pin `1`.
  - Upstream selects among such overloads by the bracket arguments'
    types, as it selects among run-time signatures.
  - Probe: `def f[w: W]()` beside `def f[n: Int]()`, `W` with an
    `@implicit __init__(out self, value: Int, /)` storing `value * 2`, the
    first returning `w.v` and the second `n + 100`: `f[W(3)]()` and
    `f[n=4]()` fail MIR verification on the shared `f$ov$`. The pin prints
    `6 104`. `f[3]()` is ambiguous at both.
  - Overloads that differ only in their `where` clause share the cause.
    Probe: `def p[n: Int]() -> Int where n >= 0` returning `1` beside
    `... where n < 0` returning `2`: `print(p[3](), p[-3]())` prints `2 2`,
    where the pin prints `1 2`.
  - Probe: the same pair as methods of one struct is rejected ("'p' is
    already declared in this scope"), since `same_method_shape`
    (`checker/traits.rs`) compares run-time signatures only.
  - Probe: `struct Box[U](T)` declaring `def f(self) -> Int where
    conforms_to(Self.U, Writable)` beside `def f(self) -> Int` for `trait
    T`'s `f` is rejected the same way; the pin declares both and rejects
    the conformance as ambiguous, which `verify_conformance`'s undecided
    candidate rule already gives once the pair declares.
  - Upstream's `IntLiteral.__pow__` is such a pair (R1821).
  - Probe: `var g = f[4]; print(g(1))` over `def f[n: Int, m: Int](x: Int)` and
    `def f[n: Int](x: Int) -> Int: return n * x`. The brackets select the
    second, and the elaborator then "cannot resolve parameter `m`". The pin
    prints `4`.
  - Probe: one struct conforming to `trait G` with `__getitem__[a:
    AddressSpace](ref[_, a] self, i: Int) -> Int` and `trait H` with
    `__getitem__[m: Bool, //, o: Origin[mut=m]](ref[o] self, i: Int) ->
    Bool`, declaring both, and `x[5]` through each bound. It fails the
    checked program, since both are `S.__getitem__$ov$Int` ("parameter
    constant names parameter `m` ... that no enclosing declaration
    binds"). The pin prints `6`, then `True` and `False`.
  - Found while planning R1166 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1625 A written-back subscript is loaded once where an augmented
  store loads it twice**

  Problem: an augmented store whose place is rooted in a value
  `__getitem__` with a `__setitem__` calls the getter once, before its
  right-hand side, where the pin calls it after the right-hand side, once
  for the load and again for the store.
  - Cause: MIR flattens a place once per statement, so the write-back
    temporary `write_back_place` (`mojito-emit/src/write_backs.rs`) makes
    serves both the read and the write.
  - Upstream's `SubscriptDLValue` reloads its base at every access: the
    load of the augmented place and its store each call the getter.
  - Lever: split the write-back into its once-evaluated operands and a
    getter call the augmented paths (the projected-place arm of
    `instruction`'s `AugAssign`, `lower_augmented_index`,
    `lower_augmented_in_place`) emit once for the load and once for the
    store.
  - Probe: `s[idx(0)].x += rhs(4)`, `s` with a printing value getter and
    setter, prints `idx`, `rhs`, `get 0`, `get 0`, `set 0` at the pin,
    while Mojito prints `idx`, `get 0`, `rhs`, `set 0`.
  - Probe: `o[0][0] += 3`, both levels a value getter and a setter, prints
    `get`, `get`, `inner set`, `set` at the pin, while Mojito prints one
    `get`.
  - The same reload is missing where no store follows. `w[1] or w[2]` calls the
    getter to test its left operand and again for the value at the pin. Mojito
    calls it once and moves the tested value. `w[3] if b else w[4]` loads the
    arm straight into the result at the pin, where Mojito moves it. A type with
    no setter does as Mojito does at both.
  - Probe: `var x = w[1] or w[2]`, `w` with a value getter and a setter over an
    `F` whose getter and destructor print, prints `get 1`, `del 1`, `get 1` at
    the pin, while Mojito prints `get 1`.
  - The same reload is missing from a plain nested write-back, `s[0, 1][2].x
    = 7` or `s[0, 1][2].bump(7)`: the pin calls the outer getter once to
    load the inner element and again before the inner setter stores.
  - Probe (wrong result): `h[idx(0)].a, h[idx(1)].b = (3, 4)` over a getter
    returning one shared `Q` prints `3 4` at the pin, which loads and stores
    each leaf in turn. Mojito loads both first, so the second store undoes
    the first (`3 0`).
  - The emitter forms, loads, and stores a `SubscriptDLValue` in three steps
    (`subscript_dlvalue`, `load_subscript`, `store_subscript` in
    `crates/mojito-emit/src/stores.rs`), the split the lever asks for. The
    lowering changes with it.
  - Probes: `aug_field`, `aug_nested`, `nested_bump`, `nested_field`,
    `strkey`, `destr` (`/home/bpr/claude/probes/r3458/x`) and `destr_same`
    (`z`).
  - Found while landing R1503 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3893 An accessor pair whose index parameters differ refuses a display
  index**

  `g[[1, 2, 3]] += 1`, where `__getitem__` takes a `List[Int]` and `__setitem__` a
  `Span[Int, _]`, stops with "invalid checked program: `main`: aug.held_index is not
  emitted yet". The pin prints `11`.
  - At the pin the operand keeps its elements, evaluated once, and each accessor's
    call constructs its own argument from them (`InitializerUValue`).
  - Cause: the emitter holds one index for both calls, built at the getter's
    parameter, and adapts it to the setter's. The check already records a construction
    for each accessor.
  - Sites: the two refusals of `held_index` (`crates/mojito-emit/src/stores.rs`).
  - Probe: the program above, with `self.n = v * 2 + len(k)` in the setter and
    `self.n + len(k)` in the getter.
  - Probe: `grow(g[[1, 2, 3]])` over the same pair, with `grow(mut x: Int)` adding
    100, prints `209` at the pin.
  - Found while landing R3610 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1626 A store through a projected place evaluates its right-hand
  side before the place's operands**

  Problem: `ps[idx(0)].x = rhs(5)` over a `List[P]` prints `rhs` before
  `idx`, while the pin evaluates the target's operands first and prints
  `idx`, `rhs`.
  - Cause: `store_into` (`mojito-emit/src/stmts.rs`) lowers the value
    (`lower_assignment_value`) before it flattens the place, while a
    nominal subscript store (`subscript_store`) already evaluates
    its receiver and indices first.
  - Upstream's `emitAssign` forms the target's lvalue before it emits the
    right-hand side, then stores.
  - Probe: the same store through a value getter with a setter,
    `s[idx(0)].x = rhs(5)`, prints `rhs`, `idx`, `get 0`, `set 0` where the
    pin prints `idx`, `rhs`, `get 0`, `set 0`.
  - Probe: `s[s.w.n].x = s[2].x`, both through a value getter, calls the
    getter for the right-hand side after the target's (`get 5`, `get 2`) at
    the pin and before it in Mojito
    (`/home/bpr/claude/probes/r3458/z/selfm.mojo`).
  - Found while landing R1503 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3466 A field of a value getter's result is no lvalue of its own**

  Problem: `bumpx(s[0].x, 2)` over `def bumpx(mut x: Int, n: Int)`, `s` with
  a value getter and a setter, stops with "invalid checked program: argument
  0 of 'bumpx' is received by address but passes a Int value", where the pin
  loads the field, calls `bumpx`, and stores it back.
  - Upstream's member of a `SubscriptDLValue` is a dynamic lvalue too: its
    load copies the field out of the loaded element, and its store writes the
    field and then the element.
  - Cause: `bind_mutable_subscript_arguments` (`checker/places.rs`) records a
    write-back for an argument that is the subscript itself, not for a member
    chain over one.
  - Probe (accepted, the pin rejects): `s[0, 1].p.bump(7)`, `s[0, 1].p.x =
    7`, `s[0, 1].p += 3`, and `s[0].q.append(4)`, whose field is not
    `ImplicitlyCopyable`, are "value of type 'P' cannot be implicitly copied"
    at the pin, since the field's load copies it.
  - Probes: `fieldarg`, `args2`, `deep_bump`, `deep_field`, `aug_deep`, and
    `lst` (`/home/bpr/claude/probes/r3458/x`).
  - Found while landing R3458 (2026-12-22).
  - Depends on R1625.
  - Model: Opus, Not Planned.

- [ ] **R3467 A value getter's result given to a `ref` parameter is computed
  before the later arguments**

  Problem: `bumpr(s[idx(0)], rhs(1))` over `def bumpr(ref p: P, n: Int)`
  prints `idx`, `get`, `rhs`, while the pin prints `idx`, `rhs`, `get`.
  - Upstream loads a `SubscriptDLValue` where the call uses it, at its setup,
    whatever the parameter's convention.
  - Cause: `Emitter::setup_reference` (`mojito-emit/src/calls.rs`) awaits a
    written-back subscript, which only a `mut` argument is.
  - Probe: `/home/bpr/claude/probes/r3458/x/refarg.mojo`.
  - Found while landing R3458 (2026-12-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1628 A temporary passed to a `mut` parameter is accepted**

  Problem: `bump(five())` over `def bump(mut x: Int)` passes the check and
  fails MIR verification ("write-back parameter 0 of 'bump' has no caller
  place"), where the pin rejects it ("value passed to mutable argument 'x'
  must be mutable").
  - Cause: a call's `mut` arguments are checked for a `^` transfer
    (`reject_transfer_into_mutable`, `checker/places.rs`) and, since
    R1503, for a value subscript (`bind_mutable_subscript_arguments`), but
    not for being a place at all.
  - Lever: require `designates_place` (or a mutable reference result) of
    every `mut` argument beside those two checks.
  - Probe: at compile time, `g[bc(String("ab"))]()` over `def bc(mut s:
    String) -> Int` fails the verifier in the lifted thunk ("write-back
    parameter 0 of 'bc' has no caller place"), where the pin rejects it
    the same way. No compile-time application takes a `mut` parameter.
  - Probe: `a < b < S(3)` and the lone `a < S(3)` over `__lt__(self, mut
    o: Self)` fail MIR verification ("argument 0 of 'S.__lt__' is
    received by address but passes a S value"); the pin rejects both
    ("value passed to mutable argument 'o' must be mutable").
  - Probe: `m(c)`, `m(d)`, `m(M)`, and `m(5)` over `def m(mut x: Int)`,
    with a local `comptime c = 5`, a local `comptime d: Int = 5`, and a
    module `comptime M = 5`: `m(c)` and `m(5)` fail MIR verification
    ("received by address but passes a Int value"), `m(d)` and `m(M)`
    run; the pin rejects all four. A compile-time binding's read is a
    parameter constant, a temporary like any other.
  - Found while landing R1503 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2331 An immutable place passed to a `mut` parameter is
  accepted**

  Upstream's call binding requires a mutable place of every `mut`
  argument, so a read parameter or a field of one cannot be lent
  mutably. Mojito's checks beside `reject_transfer_into_mutable`
  (`checker/places.rs`) judge a `^` transfer and a walrus, never the
  place's mutability.
  - Probe: `g(b)` over `def g(mut o: S)`, inside `def f(b: S)`: Mojito
    runs it; the pin rejects it ("value passed to mutable argument 'o'
    must be mutable").
  - Probe: `a.m(b)` over `def m(self, mut o: Self)`, and `g(b.v)` over
    `def g(mut o: Int)`, with `b` a read parameter: accepted likewise.
  - Probe: the lone `a < b` and the chain `a < b < c`, with `b` a read
    parameter, over `__lt__(self, mut o: Self)`: Mojito runs both and
    writes through `b`; the pin rejects both.
  - R1628 is the same rule for a temporary; both belong beside
    `reject_transfer_into_mutable`, enforced sites-first across every call
    form.
  - Found while landing R2322 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1962 A merge of two pointers, spans, or string slices of
  different origins is rejected, where upstream's `__merge_with__` unions
  them**

  Problem: `Pointer(to=a) if c else Pointer(to=b)` stops with "value of
  type 'Pointer[Int, origin@…]' is not compatible with value of type
  'Pointer[Int, origin@…]'", where the pin prints `1`.
  - Cause: `Checker::common_type` (`checker/operators.rs`) models
    upstream's `findCommonType` without its third step, a type's
    `__merge_with__[other_type]` conversion, and its second, the
    meta-type bound merge.
  - Upstream's `Pointer`, `Span`, and `StringSlice` declare
    `__merge_with__`, whose result origin is `origin_of(Self.origin,
    other_type.origin)`; the bundled ones declare none.
  - Probe: `StringSlice(s1) if c else StringSlice(s2)` over two `String`
    locals fails the same way ("'StringSpan' is not compatible with
    'StringSpan'"); the pin prints `x`.
  - Probe: `Span(l1) if c else Span(l2)` over two lists fails the same
    way; the pin prints `2`.
  - Probe: a user `ref`-field struct with no `__merge_with__`, `H(s) if c
    else H(t)`, is "'H[true]' is not compatible with 'H[true]'", printing
    both types alike, and `H(s) or H(t)` types as `Bool` ("type 'Bool' has
    no field 'r'"); the pin's verdict on either is unchecked (found while
    landing R2527).
  - Probe: `print(StringSlice(a) or StringSlice(b))` over two `String`
    parameters types the `or` as `Bool` and prints `True`, where the pin
    prints the selected slice (`xy`). This one is a wrong result, not a
    rejection. Over the same `String` twice, both print the slice
    (`target/probes/r3416x/andor3.mojo`, found while landing R3416).
  - Probe: the same expression over an immutable `a` and a mutable `b`, whose
    union casts each member to immutable, prints `False` for its `.mut` at the
    pin (found while landing R3824).
  - Found while landing R1848 (2026-11-06).
  - A `Pointer` holds a union origin (R2429), but the bundled
    `Pointer.__merge_with__` still cannot be declared: its result
    `origin_of(Self.origin, other_type.origin)` is `origin_of` over origin
    values (R1299), and its `other_type: type_of(Pointer[Self.T,
    origin=_, …])` bound is a struct metatype (R1176).
  - Depends on R2429, R1299, R1176.
  - Model: Opus, Not Planned.

- [ ] **R2020 A module `comptime` constant annotated `Int` over a
  `SIMDLength` constant reads as the `SIMDLength`**

  `comptime W: SIMDLength = 4` then `comptime N: Int = W` fails at each
  read of `N`, where the pin binds the lane count.
  - `fold_module_constant` (`checker/constraints.rs`) folds both to the
    literal `4`, dropping `W`'s `SIMDLength` annotation, so `N` checks as
    an `Int`.
  - A read of `N` still lowers its initializer `W`, a `SIMDLength`, not the
    lane count the `Int` slot binds through `Checker::simd_length_lanes`,
    as R1687's local binding now does.
  - Probe: `print(N)` stops with "MIR function 'main' block 0: binding of
    SIMDLength to a slot of type Int"; the pin prints `4`.
  - Probe: `print(N * 2)` stops with "unsupported monomorphizing
    `SIMD.__mul__`: expected `SIMD[dtype, length]`, found `SIMDLength`";
    the pin prints `8`.
  - Found while landing R1687 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3719 A module `comptime` alias cannot be annotated with a type naming its
  own parameters**

  `comptime mk[n: Int, m: Int]: S[n] = S[n](m)` is rejected, where the pin
  accepts it. The same declaration as a struct's member runs.
  - `Checker::check_generic_comptime_alias` (`checker/statements.rs`) resolves
    the annotation through `ct_member_req_from_anno` before it brings the
    alias's parameters into scope.
  - Probe: `comptime v = mk[3, 4]` stops with "Undefined variable 'n'", as do a
    partial binding `mk[3, _]` at module scope and `mk[Self.a, _]` in a struct.
    The pin builds the `S[3]`.
  - Probe: `comptime g[T: Copyable, x: Int]: Optional[T] = None` stops with "not
    a compile-time Int constant: T"; the pin's `Bool(g[Int, 2])` is `False`.
  - Found while landing R3545 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2150 A struct field of a thin function type is rejected**

  `var f: def(Int) thin -> Int` in a `@fieldwise_init` struct reports "a
  'def(...)' type names a trait in the type of struct field 'f'", where
  the pin stores the function and prints `9` for `W(sq).f(3)`.
  - `reject_stored_callable_type` (`checker/type_resolution.rs`) rejects
    every `def(...)` field type; only a non-`thin` one names a trait.
  - Found while planning R1707 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2151 A `def` returning a thin function is rejected as a closure
  escape**

  `def pick() -> def(Int) thin -> Int: return sq` reports "closures cannot
  escape their defining scope (downward funargs only)", where the pin
  returns the function and prints `25` for `pick()(5)`.
  - A module function's value captures nothing, so returning it escapes
    nothing. R83 covers only a parametric function's message.
  - Probe: `return transform` over an overloaded `transform` whose
    `def(Int) thin -> Int` candidate the return type selects; the pin
    returns that candidate. The return type selects it here too
    (`Checker::selected_overload`), and the return check then rejects it as
    it does any function.
  - Found while planning R1707 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1294 A temporary iterable takes the borrowed `__iter__` where
  the pin calls its `__iter__(var self)`**

  Problem: `for x in Bag(1)` over a `Bag` declaring both `__iter__(ref
  self)` and `__iter__(var self)` prints from the borrowed one, where the
  pin calls the owned one.
  - Upstream's `emitForStmt` calls `__iter__` on the source as an ordinary
    method call, whose overload resolution ranks `var self` first for an
    rvalue receiver.
  - Mojito's checker picks the iteration mode from the source's spelling,
    owned only for a `^` transfer (`iteration_protocol` in
    `checker/iteration.rs`), and selects among the conventions that mode
    allows.
  - `loop_site_protocol` already takes `__iter__(var self)` for a
    temporary whose borrowed `__iter__` does not apply (`for e in
    map([1, 2], f)`); the ranking where both apply is what remains.
  - Ordinary methods overloaded on their receiver convention are rejected
    instead ("'get' is already declared in this scope"), where the pin
    runs `Bag(1).get()` through `get(var self)` and `b.get()` through
    `get(ref self)`.
  - Probe: the loop above, each `__iter__` printing its convention.
  - Probe: `Bag(1).get()` and `b.get()` over `get(ref self)` beside
    `get(var self)`.
  - Found while landing R1290 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1502 `StringLiteral` is not `TrivialRegisterPassable`**

  Upstream declares `StringLiteral` `TrivialRegisterPassable`, but the
  checker's `is_trivial_register_passable` answers no for a
  `StringLiteral[v]` application. A `Pointer` already conforms.
  - Probe: `conformance/probes/builtin_trivial_register_passable.mojo`.
    The pin prints `7 a`. Mojito infers `keep("a")` at `String`; with
    `keep("a")` replaced by `0` it prints `7 0`, as the pin does.
  - So `transfer_verdict` (`checker/places.rs`) judges `p^` of a pointer a
    place move, and MIR `transfer` (`mojito-emit/src/exprs.rs`) still copies
    one out of a `mut` parameter by `owns_droppable_storage`. Once the
    predicate answers yes, delete that fallback so lowering reads the
    verdict alone.
  - Check the predicate's other callers: `fieldwise_conventions` (a pointer
    field's fieldwise parameter becomes `read`), `origins/sig.rs`'s
    `NoMemoryOrigin`, and `patterns.rs`'s `ref` binding.
  - Probe: a thin function and a closure's storage whose captures are
    trivial conform to `TrivialRegisterPassable` (R1584), but
    `is_trivial_register_passable` still answers no for both: `var g =
    f^; print(g(1), f(2))` over `var f = inc` reports "use of
    uninitialized value 'f'", where the pin warns the transfer has no
    effect and prints `2 3`.
  - Found while landing R1367 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1224 A sequence target inside a tuple target is rejected**

  Problem: `var ([a, b], c) = (values.copy(), 3)` is rejected ("a sequence
  target inside a tuple target"), where the pin runs it and prints
  `1 2 3`.
  - The tuple extraction plan (`destructure_elements` in
    `checker/destructure.rs`) stores every leaf as one MIR-lowered plan,
    but a nested sequence target is R1136's checked desugar, a raising
    length check and per-element calls.
  - Upstream's `TupleDLValue` stores each element into its destination in
    order, so the nested list's length check runs before later siblings
    are stored; the plan must sequence its stores around it, or a tuple
    holding a sequence target must desugar whole.
  - R1374 makes each leaf store through its own destructuring lvalue, the
    path a nested sequence target's store takes in place of the one plan.
  - Stop: the shape above runs, a wrong inner length raises before `c` is
    stored, and a non-raising context rejects.
  - Found while planning R1136 (2026-10-20).
  - Depends on R1374.
  - Model: Opus, Not Planned.

- [ ] **R1242 Dead regions after an always-completing case, condition, or
  never-returning call do not warn**

  Problem: the pin warns `unreachable code after match case that always
  completes`, `unreachable code after match that always completes`, and
  `'if' condition always evaluates to 'True'; 'else' branch is
  unreachable`, where Mojito warns nothing.
  - Upstream's `LowerSemanticCF` (`markRegionDeadDueToConstantCond`)
    walks the structured regions, marks a region dead once an earlier case
    always completes or a condition folds, and warns at its first
    statement.
  - Mojito's `lower-semantic-cf` (`transforms/lower_semantic_cf.rs`) marks
    the same regions dead and erases the same code, but has no way to warn;
    only the checker's coverage warnings reach `CheckedProgram::warnings`.
  - Probe: `case _ | True:` then `case False:` over a `Bool` warns at the
    `True` alternative; the `else` of `if case (x, y) = (1, 2)` warns after
    the irrefutable condition; `if True: ... else: ...` warns at the
    condition.
  - Probe: `case 1`, then `case 1 if c`, and a repeated tuple case of an
    11-`Bool` product, warn at the second case's residual in its cluster's
    arm.
  - Probe: `guard case (a, b) = p else: return 0` over a `Tuple[Int, Int]`
    warns `unreachable code after match that always completes` at the
    `else` block's `return`, the irrefutable pattern's dead else region.
  - Probe: `abort("no")` followed by `print("dead")` warns `unreachable
    code after function that never returns` at the `print`, where Mojito
    erases the dead statement silently (`CheckedTables::live_statements`,
    found while landing R50, 2026-11-08).
  - Found while landing R1134 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1222 `== literal` in a case pattern does not warn that `==` is
  redundant**

  Problem: `case == 2:` and `case 1 | == 3:` run without a diagnostic,
  where the pin warns "'==' is redundant when matching a literal; remove
  it" at the `==`.
  - Upstream's `UnaryOpNode::buildCheckList` (`ExprPatterns.cpp`) warns
    when the operand, parentheses stripped, is a `Bool`, integer, float,
    or string literal. `== k` does not warn.
  - The warning applies at any depth: inside a tuple, a sequence element,
    or a `|` alternative.
  - The lever is `build_check_list`'s `Equal` arm (`checker/patterns.rs`),
    recording a `Warning` as the coverage warnings do.
  - Upstream warns while it builds the case's commands, so the warning
    goes before the match's coverage warnings in `match_warnings`
    (`check_match_cases`).
  - Add the cases to `assets/ok/match_coverage_warnings.mojo` or a sibling
    fixture that pins warnings.
  - Found while planning R1135 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1243 A starred sequence pattern in `comptime match` is rejected**

  Problem: `case [first, *_]` and `case [first, *rest]` over a compile-time
  `List` are rejected ("a starred sequence pattern in 'comptime match'"),
  where the pin binds the star to the subject's slice and prints `1`.
  - The cause is the compile-time mode of `sequence_check_list`
    (`checker/patterns.rs`): a path is its expression over the subject,
    and no compile-time value spells the slice, a `Span[T,
    ComptimeOrigin]` over the compile-time list.
  - The pin fails only where the slice crosses to run time: `len(rest)`
    in the body is "cannot materialize compile-time value of type
    'Span[Int, ComptimeOrigin]' to a runtime value".
  - Lever: spell `Step::SequenceSlice` in compile-time mode, bind the star
    as `comptime rest = subject[1:]`, and reject its runtime read with
    the pin's text.
  - Found while landing R1139 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1246 Bare and `ref` bindings in `|` alternatives are rejected**

  Problem: `case (x, 2) | (1, x)` over `(1, 5)` is rejected ("a bare or
  'ref' binding in a '|' alternative"), where the pin binds `x` as one
  immutable reference to whichever element matched and prints `5`.
  - Only `var` bindings join today (`Join` in `checker/patterns.rs`): the
    first alternative declares, the later ones assign one slot.
  - Upstream's `emitOr` declares each bound name before the alternatives
    and initializes it in every arm (`initOrBindings`), so a reference
    join holds the union of the alternatives' loans.
  - Lever: the runtime-handle representation (`runtime_aliases` in
    `mojito-emit/src/stmts.rs`) in every alternative, since a static alias names
    one place.
  - `docs/features.md`'s `match` row names this entry.
  - Found while landing R1140 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1119 `Defaultable` supplies a default `__init__()`**

  Problem: a struct that conforms to `Defaultable` without writing an
  initializer is rejected ("struct 'S' has no constructor"), where the pin
  synthesizes `__init__()` through reflection, default-constructing each
  field, whenever every field is `Defaultable`.
  - Lever: a trait default body for `Defaultable.__init__` over
    `reflect[Self]`'s fields, the way the `Hashable`/`Writable` defaults
    read them.
  - The default body goes in the bundled declaration
    (`stdlib/std/builtin/value.mojo`), whose `__init__` is a requirement
    until then.
  - The synthesized `__init__` must be the member the struct's
    `Defaultable` witness table records, since `T()` at a struct names
    that witness (`Declarations::default_initializer`).
  - Probe: the bundled `DefaultHashBuilder` (`std/hash/hasher.mojo`)
    writes an empty `__init__` that upstream's leaves to `Defaultable`.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R503 A call through a callable local reads a same-spelled
  sibling's slot**

  Problem: two sibling `if c:` blocks binding `var l = one` and
  `var l = two`, each followed by `print(l())`, print `1` and `1`, where
  the pin prints `1` and `2`.
  - In MIR the second `call.indirect`'s callee is `var.use` of the first
    `l`'s slot, while its own `var.store` went to a fresh slot: the callee
    slot is picked by spelling, not by the checked binding.
  - The same two arms in a kept `comptime if n == 0` of a generic `def`
    fail with "'None' is not callable", and in a `comptime for` with a
    `comptime if i == 0` arm they print `1 1`.
  - Found while landing R329 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3494 A nested function's default that reads a `comptime for` index
  fails at the call**

  Problem: `def a(y: Int = i) -> Int` inside `comptime for i in range(3)`,
  called as `a()`, stops with "the default of 'y' reads `$iter`, which the
  call binds no argument for". The pin prints `3` for the sum of the calls.
  - A call through a value (`var r = a; r()`) fails the same way.
  - Cause: `bindings_of` (`crates/mojito-emit/src/call_defaults.rs`) binds the
    callee's own binders, its struct's, and its enclosing function's. The
    index of a `comptime for` around the function is none of these.
  - Lever: bind the loop's binder in scope at the call to itself, as the
    enclosing function's binders are.
  - Probes: `m3.mojo` (direct call) and `m4.mojo` (through a value) in
    `/home/bpr/claude/probes/r1084/fx`, each `.pin` beside it.
  - Found while landing R1084 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3495 A nested function's default cannot call the enclosing
  function's callable parameter**

  Problem: `def a(x: Int = f(2)) -> Int` inside `def fpar[f: def(Int) thin
  -> Int]() -> Int` stops with "`$default$fpar$a$x` calls
  `__trait_dispatch.__call__$ov$Int`, which no declaration declares". The pin
  prints `4` over `dbl`.
  - The default's body becomes a function of its own
    (`Emitter::emit_defaults`), and its call of `f` keeps the dispatch symbol
    of the callable contract, where a call of `f` in `fpar`'s own body
    resolves.
  - Probe: `k9.mojo` in `/home/bpr/claude/probes/r1084/fx`.
  - Found while landing R1084 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3899 A nested `def` cannot be the default of a callable parameter of
  another one**

  Problem: `def inner(z: Int, f: def(Int) thin -> Int = helper) -> Int`, beside a
  nested `def helper(y: Int) -> Int`, stops with "expr.name is not emitted yet". The
  pin runs it.
  - The default is lifted to a function of its own, which registers none of the
    closures around it (`declare_nested` passes `declare_thunk` no callables). A
    reference to a capture-free `def` is a constant and needs no lifted function.
  - Probe: `d1.mojo` in `/home/bpr/claude/probes/r3896`, that program. The pin prints
    `8`.
  - Probe: `d2.mojo` there, the same default of a compile-time parameter, `def
    inner[f: def(Int) thin -> Int = helper](z: Int)`. It fails in the check, with
    "'helper' has type def(Int) thin -> Int and is not callable". The pin prints `8`.
  - Found while planning R3896 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1493 An `IsTrivially*` over a symbolic struct is false, not
  unknown**

  `trivial_lifecycle` (`checker/traits.rs`) answers a Bool, and its field
  recursion over a type parameter is `false`, where upstream's
  `IsTrivially*` over a struct whose fields name an archetype stays
  un-foldable and is judged against the scope's assumptions.
  - So `where IsTriviallyDeinitable[Box[T]]`, called from a generic body,
    reports "violated constraint" where the pin says "lacking evidence to
    prove correctness".
  - `constraint_proposition`'s `Trivial` arm (`constraints.rs`) already
    keeps an archetype operand as its `TypeIsTrivialAttr` atom; only a
    struct operand folds through the Bool.
  - The lever: `trivial_lifecycle` answers a
    `mojito_dialect::conformance::Conformance`, a field over an archetype
    being unknown, and the `Trivial` arm keeps an unknown struct operand as
    its atom over `conformance_subject`, as the `Conforms` arm does.
  - Probe: `struct Box[T: Copyable & Deinitable](Copyable)` holding a
    `Self.T`, `def g[T: Copyable & Deinitable]() where
    IsTriviallyDeinitable[Box[T]]`, and `g[T]()` from `def f[T: Copyable &
    Deinitable]()`. The pin says "lacking evidence", Mojito "violated
    constraint".
  - Found while landing R1364 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3681 A `where` clause that follows from two assumptions together is
  not proven**

  `need[A, B]()` over `where A == B`, called under `where A == C and B == C`,
  is "lacking evidence to prove correctness", where the pin runs it. Mojito
  reads the assumptions one at a time.
  - Upstream folds them into one set (`insertClause`,
    `KGENDialect/PropositionFold.cpp`), which merges overlapping equalities
    and finds contradictions. Mojito keeps a list, and `entailed_by`
    (`checker/constraints.rs`) looks each proposition up in it.
  - Probe: the same over `Int` parameters, `where a == c and b == c`.
  - Probe: under `comptime if j == 0` and a nested `comptime if j != 0`, the
    pin proves any clause, since the scope contradicts itself.
  - Found while landing R3646 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1494 A conformance boundary's premise is a second assumption
  channel**

  A conditional conformance's `where` premise reaches its conformance check
  as an explicit `assumption: Option<&ConstraintPayload>` argument
  (`is_copyable_under_assumption`, `conforms_to_under_assumption[_inner]`,
  `eval_constraint_under_assumption`, `verify_builtin_conformance`,
  `ct_member_satisfies`, `struct_copyable_conformance_ok`,
  `struct_implicitly_copyable_conformance_ok`, all `checker/traits.rs`),
  where upstream passes it as `additionalAssumptions` to the one
  `doesConformTo` (`canDischargeConstraintsInScope`, `Constraints.cpp`).
  - The lever: push the premise's facts (`guaranteed_facts`) and residual
    conjuncts as one level of `Checker::assumptions` and ask
    `Checker::conformance`. The `_under_assumption` family goes.
  - Probe: R1412's library struct whose conditional `ImplicitlyCopyable`
    holds only under its premise; expect it to shrink.
  - Found while landing R1364 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R792 `conforms_to` takes only a parameter name and one trait**

  Problem: `where conforms_to(IteratorType.Element, Movable & Deinitable)`
  is rejected with "conforms_to requires a parameter name", where the pin
  accepts a projection subject and a trait composition.
  - The bundled `std/builtin/_stubs.mojo` omits upstream's clause on
    `paramfor_has_next` and `paramfor_next_iter` for this reason. Restore
    it when this lands.
  - Probe: `where conforms_to(IterableType.IteratorType[
    origin_of(iterable)].Element, Boolable & Deinitable)`, the clause of
    upstream's `Iterable` overloads of `any` and `all` (R1605), rejects
    with "conforms_to requires a parameter name".
  - The constraint compiler is `compile_generic_constraint`
    (`crates/mojito-checker/src/checker/constraints.rs`).
  - Probe: `comptime if conforms_to(T.E, Writable):` over a projection is
    rejected as "conforms_to takes a type as its first argument"; the pin
    accepts it, as it does the `where` spelling.
  - Probe: `def count[T: Iterable](a: T) -> Int where
    conforms_to(T.IteratorType[origin_of(a)].Element, Deinitable)`, which
    the pin needs to destroy each element of a `for _ in a`, is rejected
    with "Undefined variable 'a'"; over `T.IteratorType[MutAnyOrigin]` it
    is "conforms_to requires a parameter name".
  - The bundled `List.__init__` from an iterable
    (`stdlib/std/collections/list.mojo`) omits upstream's `where
    conforms_to(IterableType.IteratorType[origin_of(iterable)].Element,
    Copyable)`. Restore it when this lands.
  - Once a projection subject enters the assumption store,
    `Checker::refined_bound` must refine a projection by a fact stated of
    it, not only by its base's refined bound (`binder_fact` matches a
    binder or a pack today).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R726 A constructor with its own origin parameter matches no
  overload over a struct argument**

  Problem: `C(xs, RefBox(Pointer(to=ys)))` over `def __init__[o:
  Origin[mut=True]](out self, mut xs: List[Int], b: RefBox[o])` prints
  `2` at the pin; Mojito rejects it: "no constructor overload matches
  the supplied arguments".
  - On a generic `C[T]` it fails instead with "expected RefBox, found
    RefBox".
  - The same signature as a free function binds `o` and runs.
  - Until it is fixed, the carried-origin constructor shape
    `C(xs, RefBox(Pointer(to=xs)))`, which the pin rejects as "... 'b'
    argument in 'C' initializer call", has no `assets/type_error/`
    fixture: add it with this fix.
  - Found while planning R721 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R592 A module `comptime` alias read from a module still loading is
  undefined**

  Problem: when a module reads a `comptime` alias of a module that is
  still loading (an import cycle), the alias is undefined, where the pin
  resolves it.
  - Linking binds the name, but the check binds a module constant at its
    statement in the source-order walk. A module function is declared
    ahead of every body; a constant is not.
  - Probe: moving `std/math/__init__.mojo`'s `from std.utils.numerics
    import …` ahead of `.constants`, upstream's position, stops packaging
    with "Undefined variable '__module$std$$plugin$$impl$CurrentPlugin'":
    `std.math.math` reads `CurrentPlugin` while `std._plugin` is loading.
    Restore upstream's order when this lands.
  - Probe: `std/builtin/rebind.mojo` spelling upstream's `import
    std.memory` and `std.memory.forget_deinit(src^)` stops packaging with
    "not a compile-time Int constant: unsupported associated comptime
    member access": `std.memory.unsafe` imports `std.sys`, whose `info`
    imports `List`, whose `List(iterable)` imports `rebind_var`. The module
    imports `std.memory.memory` instead; restore upstream's import when
    this lands.
  - Probe: `stdlib/std/string.mojo` importing `std.sys.info.bit_width_of`
    for `String.FLAG_IS_REF_COUNTED` stops packaging with "not a
    compile-time Int constant: not an associated comptime expression":
    `std.sys.info` imports `std.string`. The flag spells the width `64`;
    restore upstream's `bit_width_of[DType.int]()` when this lands.
    `String.REF_COUNT_SIZE` likewise spells `8` for upstream's
    `size_of[Atomic[Int]]()`.
  - Probe: `stdlib/std/string.mojo`'s `from std.atomic import Atomic`
    stops packaging with "'__module$std$atomic$atomic$Ordering' value has
    no attribute 'SEQUENTIAL'" unless the prelude loads `std._plugin`
    first: `std._plugin._trait` reads `Ordering.sequential` while
    `std.atomic` is loading. Drop the prelude's leading `import
    std._plugin` when this lands.
  - Probe: within one module, a struct method's parameter default naming
    a module constant (`def load[o: O = _D]()` beside `comptime _D =
    O.B`) fails with "unknown type '_D'", and `comptime _D = O(5)` with
    "not a compile-time Int constant": struct method signatures register
    before the walk binds the constant. A free function above the
    constant fails the same way.
  - Probe: `std/atomic/atomic.mojo`'s `Atomic` methods default their
    orderings to `_DEFAULT_MEMORY_ORDERING` and
    `CurrentPlugin.default_atomic_ordering` (through
    `_DEFAULT_ARITHMETIC_ORDERING`); the bundled module spells
    `Ordering.sequential` in their place, since the first is a module
    constant and the second reads `std._plugin` while it is loading
    ("not a compile-time Int constant: unsupported associated comptime
    member access"). Restore upstream's defaults when this lands.
  - Probe: a run-time parameter's default naming a struct-valued module
    constant declared below its function (`def f(x: FD = later)` above
    `comptime later = FD(1)`) fails with "Undefined
    variable 'later'"; the same program with the constant first prints
    `1`.
  - Probe: `std/hash/hash.mojo`, `std/hash/_ahash.mojo`, and
    `std/builtin/debug_assert.mojo` spell `Pointer[…, _]` where
    upstream's spell `ImmPointer[…, _]`: importing `ImmPointer` into any two
    of them stops packaging with "Undefined variable
    '__module$std$sys$$io$stdout'", since the new cycle puts `std.io.io`'s
    `print`, whose `file` defaults to `stdout`, ahead of `std.sys._io`.
    Restore `ImmPointer` when this lands.
  - Found while landing R551 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2615 A method signature naming a struct whose parameter default
  converts to a type of a module still loading stops packaging**

  Problem: a `String` method whose signature names `Atomic[Int]` stops the
  bundled library from packaging with "type mismatch for default for
  parameter 'scope': expected StringSpan[false], found \"\"", where the pin
  compiles upstream's `String`.
  - `Atomic`'s `scope: StaticString = ""` default converts the literal
    through `StaticString`'s initializer while `std.string`, which declares
    `StaticString`, is still loading. The same `Atomic` in a method body
    checks.
  - Probe: upstream's `String._refcount(self) -> ref[self._ptr_or_data.origin]
    Atomic[Int]` in `stdlib/std/string.mojo`. `_is_unique` and `_add_ref`
    view the count in place instead; restore `_refcount` and their calls
    of it when this and R2616 land.
  - Found while landing R2604 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R942 A `@staticmethod` trait requirement is rejected**

  Problem: `trait T:` declaring `@staticmethod def make() -> Int: ...` is
  valid at the pin, and upstream's std uses it (`UnsafeNicheable`,
  `DevicePassable`), but Mojito rejects it.
  - The parser requires `self` first in a trait method, so a static
    requirement is a parse error, and the checker rejects
    `@staticmethod` on a trait method as unsupported.
  - A requirement needs a static shape in `TraitRequirement`, conformance
    matching against a struct's `@staticmethod`, and `T.make()` dispatch
    over a bound binder.
  - Probe: the bundled `Array`, `Optional`, `OptionalReg`, `Span`, and
    `StaticTuple` omit upstream's `DevicePassable` conformance, a trait
    with `@staticmethod` requirements; `StaticTuple` also omits
    `_to_device_type` and the static `get_type_name`.
  - Probe: the bundled `CStringSpan` omits upstream's `UnsafeNicheable`
    conformance and its static `niche_count` (`stdlib/std/string.mojo`).
  - Probe: a trait requiring `@staticmethod def __getattr_param__[name:
    StaticString]() -> Int`, read as `T.ab` over `T: HasStatic`, runs
    through the hook at the pin.
  - Probe: the dialect's `lit.fn` gives every requirement a receiver
    (`requirement_declaration` in `crates/mojito-dialect/src/lit/traits.rs`),
    so a static one needs its `TraitRequirement` flag to cross.
  - Found while landing R914 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1928 An instance call in a parameter context does not resolve
  to the receiver type's static overload**

  `comptime for i in range(s.__len__())` over `var s = S[3](7)`, `S` a
  `RegisterPassable` struct declaring both `@staticmethod def __len__()`
  and `def __len__(self)`, is rejected with "cannot use a dynamic value in
  'for' iterator expression", where the pin selects the static overload,
  warns that `s` is unused, and prints `0 1 2`.
  - The pin's rule: in a parameter context, an instance call through a
    dynamic register-passable receiver selects a matching zero-receiver
    `@staticmethod` overload and never evaluates the receiver.
  - Mojito answers it only for the bundled `VariadicPack`'s `__len__()`
    (`Checker::collector_pack`, `intrinsic_receivers.rs`), as the pack's
    length query.
  - Lever: rank the static overload in method resolution when the call
    is checked in a parameter context, then retire the `VariadicPack`
    special case.
  - Found while landing R1921 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1161 `@align(n)` on a struct is rejected**

  Problem: `@align(16)` on a struct is reported as an unsupported
  decorator, where the pin raises the struct's alignment and size
  (`size_of[A]()` prints `16` for one `Int` field).
  - `checker/decorators.rs` validates the argument count and then rejects
    the decorator.
  - Layout alignment is not a declaration fact `mojito_dialect::layout`
    reads, nor one the VM's size queries see.
  - Probe: `conformance/probes/decorator_align.mojo`.
  - Found while landing R192 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1162 `@unavailable` on a method is rejected**

  Problem: `@unavailable` on a struct or trait method is reported as an
  unsupported decorator, where the pin accepts the declaration and rejects
  each use with the decorator's message.
  - The function half landed with R988: `checker/decorators.rs` returns
    the mark through `DecoratorFacts`, `CallableOriginSignature` carries
    it to overload selection, and `CheckedDef::unavailable` keeps the
    body out of lowering. A method needs the same mark on its
    `MethodSig`, beside the overload selection of a method call.
  - Upstream marks `String`'s and `StringSlice`'s `__len__` and
    `Pointer.__bool__` this way.
  - Probe: a nested `@unavailable` `def` is accepted but still lowers its
    `...` body inside its enclosing function (`Emitter::closure_declaration`).
  - Probe: a `pass` body is accepted, where the pin wants `...`
    ("unexpected function body in @unavailable function declaration, use
    '...'"): the parser reads `...` as `StmtKind::Pass`.
  - Found while landing R192 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1163 `@fieldwise_init("implicit")` is rejected**

  Problem: `@fieldwise_init("implicit")` is reported as unsupported, where
  the pin makes the synthesized fieldwise initializer `@implicit`, so
  `var s: S = 3` runs for a one-field struct.
  - The parser's `fieldwise_init` flag carries no implicit bit, and the
    synthesized `__init__` carries no `@implicit` decorator.
  - The lever is the synthesized `S.__init__`
    (`declare::fieldwise_declaration` in `crates/mojito-emit`): mark it
    implicit, and let the implicit-conversion lookup find it as it finds a
    written `@implicit` constructor.
  - Probe: `conformance/probes/fieldwise_init_implicit.mojo`.
  - Found while landing R192 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1164 The check emits none of the pin's decorator warnings**

  Problem: the pin warns at each use of a `@deprecated` declaration (with
  its message or its `use=` replacement), and at an `@export` without an
  `abi()` effect, where Mojito prints nothing.
  - The checker's warning channel already carries the match-coverage
    warnings the CLI prints.
  - `checker/decorators.rs` accepts both decorators silently.
  - Probe: `conformance/probes/decorator_warnings.mojo`.
  - Probe: `p + 1` over a `Pointer` calls upstream's
    `@deprecated(use=unsafe_offset)` `__add__` silently, where the pin
    warns "'__add__' is deprecated, use 'unsafe_offset' instead".
  - Probe: `p[0]` over `Pointer(to=x)` warns at the pin that positional
    `__getitem__` is deprecated, where Mojito's call of it is silent.
  - Probe: an explicit `p.__getitem__(1)` over `l.unsafe_ptr()` calls the
    deprecated positional getter silently, where the pin warns "positional
    `__getitem__` is deprecated, use `unsafe_offset=` instead".
  - Found while landing R192 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1165 A trait method's caller-contract decorators are rejected**

  Problem: `@__unsafe_nested_origins_read_only`, and `@implicit` on an
  `__init__` requirement, are accepted on a trait method at the pin, but
  Mojito reports each as unsupported.
  - `checker/decorators.rs` accepts only the inline levels and the
    documentation decorators at the trait-method site.
  - A requirement would need to carry the contract, and conformance would
    need to compare it with the implementing method's, as R3688 does for the
    `__accesses(...)` clause.
  - `@staticmethod` there is R942, and `@export` R936.
  - Probe: `conformance/probes/trait_method_decorators.mojo`.
  - Found while landing R192 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R25 A user `Hasher` cannot spell `update` the way the pin requires**

  Problem: the `26cfe94f40` pin's `Hasher` requires
  `update(mut self, value: ImmSpan[Byte, _])`, and Mojito requires
  `_update_with_bytes(mut self, Span[Byte, _])` beside
  `update(mut self, Some[Hashable])`. A conformer cannot satisfy both.
  - The pin rejects `assets/ok/hasher_user_conformer.mojo` and
    `assets/ok/dict_hasher_forwarding.mojo` with "does not implement all
    requirements for 'Hasher'"
    (`conformance/assets-mojo-rejects.tsv`, family `hasher-protocol`).
  - Upstream's migration for a *call* is `value.__hash__(hasher)`, which both
    compilers already run; the three fixtures that only called `update` were
    respelled that way at the re-pin.
  - A sized scalar or vector now answers `v.__hash__(hasher)` through the
    checker's builtin hashable-leaf arm (`method_calls/resolution.rs`), so the call
    side the rename needs exists; that leaf is still the checker's
    intrinsic, not a real `SIMD.__hash__` body.
  - Upstream also replaced the pointer-and-length `hash()` overload with
    `hash_bytes(ImmSpan[Byte])`, which lands in the same pass.
  - The levers are `stdlib/std/hash/` (the bundled `Hasher` declaration in
    `hasher.mojo`, `_ahash.mojo`, `_fnv1a.mojo`, plus every
    `hasher.update(...)` call site).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R37 A trivial value handed to a `var` parameter beside a pack is always
  ambiguous**

  Problem: `g(x, x + 1, x)` against `g[*Ts](a: Int, *rest: *Ts)` beside
  `g[*Ts](a: Int, var b: Int, *rest: *Ts)` prints `3` at the pin, while Mojito
  reports an ambiguous call.
  - The pin selects the first overload for `Int(2)`, `v^`, and `True`, the
    second for `x + 1`, and calls a bare `2` ambiguous. No rule was recovered.
  - `VariadicBinding::bind` marks the case undecided, and an undecided tie is
    reported ambiguous, so Mojito never selects a different overload than the
    pin.
  - A place argument is settled: the implicit copy costs and both print `2`.
  - Pinned by `conformance/probes/pack_overload_var_trivial_undecided.mojo`.
  - The plan must find the rule with more probes, or move the entry to
    `docs/non-goals.md` as a kept over-rejection.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R38 A trivial rvalue handed to a `var` parameter beside a read overload is
  accepted**

  Problem: `q(x + 1)` against `q(var a: Int)` beside `q(a: Int)` is "ambiguous
  call to 'q'" at the pin, while Mojito selects the `var` overload.
  - The pin accepts the literal `q(7)`, the place `q(x)` and the transfer
    `q(x^)` in the same program, so only the non-literal trivial rvalue is
    ambiguous. No rule was recovered.
  - This is the non-variadic sibling of R37, and the two
    disagree: beside a pack the pin calls a bare literal ambiguous, here it
    accepts one.
  - `ArgumentBinding`'s `undecided` bit models the pack rule and is deliberately
    kept off non-variadic candidates, since applying it would reject `q(7)`.
  - Pinned by `conformance/probes/overload_var_trivial_rvalue.mojo`.
  - The plan must find the rule with more probes, or move the entry to
    `docs/non-goals.md` as a kept divergence.
  - Depends on R37, where the `undecided` rule is modeled: this one reuses
    the rule that entry recovers, or is withdrawn with it.
  - Model: Opus, Planned.

- [ ] **R39 A list literal beside a `List` parameter and a pack is not ambiguous**

  Problem: `g(x, [1, 2], x)` against `g[*Ts](a: Int, *rest: *Ts)` beside
  `g[*Ts](a: Int, b: List[Int], *rest: *Ts)` prints `2` in Mojito, while the
  pinned Mojo reports "ambiguous call to 'g'".
  - Mojito charges the literal's conversion to the second overload only. A
    string literal is already charged on the pack side too
    (`pack_element_conversion_count`).
  - Charging a list literal one conversion on the pack side does not tie the
    candidates, so the regular binding costs something else first.
  - Mojito accepts a program the pin rejects, so this is a divergence.
  - Pinned by `conformance/probes/pack_overload_list_literal_ambiguity.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R44 A bound call's result converted at an annotated binding fails
  MIR verification**

  Problem: `var x: Optional[T] = v.copy()` in a generic `def` reports
  "register r1 has no checked type" for the `copy` call, where the pin runs
  it.
  - The same binding at a concrete type runs, and so does the result bound to
    an unannotated local first and then converted.
  - Probe: `conformance/probes/bound_call_result_converted_at_binding.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R52 A binder is not inferred through a converting argument**

  Problem: `boxed(value)` for `def boxed[U: Copyable & Deinitable](box:
  Wrapper[U])` and a `value: T` reports "cannot infer type parameter 'U' of
  'boxed' from the arguments", where the pin infers `U = T` through the
  `@implicit` constructor and runs it.
  - Inference matches an argument's own type against the parameter's before
    any conversion is considered, so a conversion can only reach a parameter
    whose binders are already fixed (a method's `Wrapper[Self.T]`, or a
    closed type).
  - Pinned by `conformance/probes/inferred_binder_through_conversion.mojo`.
  - Probe: in a parameter slot, `f[[Float64(1.0), 2.0, 3.0]]()` over `def
    f[dtype: DType, //, c: Span[Scalar[dtype], _]]()` prints `3` at the
    pin, and run-time `h([Float32(1.0), 2.0])` over `def h[dtype: DType](s:
    Span[Scalar[dtype], _])` prints `2`; both are "cannot infer type
    parameter 'dtype'" here. The pin binds `dtype` from the converted
    parameter before the run-time argument:
    `polynomial_evaluate[[Float32(1.0)]](Float64(2))` is rejected at `x`.
  - Probe: `first(s)` over `def first(a: IndexList) -> Int` and a
    `StaticTuple[Int64, 2]` prints `4` at the pin. On landing, restore
    upstream's `_int_tuple_compare[apply_fn](self.data, rhs.data)` in
    `IndexList`'s five comparisons (`stdlib/std/utils/index.mojo`).
  - Probe: `f(5)` over `def f[n: Int](w: W[n]) -> Int: return n` and
    `@implicit def __init__(out self: W[3], x: Int)` prints `3` at the pin,
    a value binder solved from a refined `out self`; here "cannot infer
    type parameter 'n'". An origin binder already solves so
    (`view_conversion_actual`, `checker/call_inference.rs`).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1774 An `@implicit` initializer over a type pack does not
  convert**

  `var t: IndexList[2] = (Int32(8), 9)` prints `(8, 9)` at the pin, through
  `IndexList`'s `@implicit __init__[*Ts: Movable & Intable](out self, elems:
  Tuple[*Ts])`. Mojito reports a type mismatch.
  - Cause: `Checker::conversion_constructor_parameter` and
    `solve_constructor_own_params` (`checker/declarations.rs`) solve a
    constructor's own binders from a plain pattern only, never a
    `Tuple[*Ts]` pack pattern from the source tuple's element types.
  - The explicit `IndexList[2]((Int32(8), 9))` checks, and a non-pack
    `@implicit __init__[T: Intable]` converts.
  - Probe: `take((1, 2, 3))` against `def take(a: IndexList[3])`.
  - Found while landing R1674 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1787 A bare parametric struct annotation on an initialized local
  does not infer its parameters from the initializer**

  Problem: `var x: W = W[3]()` over `struct W[v: Int]` reports "cannot
  infer type parameter 'v' of 'W' from the arguments", where the pin
  infers `W[3]` and prints `3` for `print(x.v)`.
  - The annotation resolves through `resolve_storage_annotation` under
    `StorageStrictness` as the struct with its parameters unbound, before
    the initializer's type is known.
  - Probe: `var x: IntLiteral = 3` reports the same "cannot infer type
    parameter 'value' of 'IntLiteral'", where the pin says "cannot
    implicitly convert 'IntLiteral[3]' value to 'IntLiteral[_]'"
    (`assets/type_error/int_literal_local_not_concrete.mojo`,
    `float_literal_local_not_concrete.mojo`). Once the rule infers, those
    two fixtures take the pin's text.
  - Probe: `var t: StringLiteral = s` over a `String` reports the same,
    where the pin says "cannot implicitly convert 'String' value to
    'StringLiteral[_]'" (`assets/type_error/nominal_string_default_rebind.mojo`),
    and `var b: StringLiteral = "q"` is "cannot implicitly convert
    'StringLiteral["q"]' value to 'StringLiteral[_]'" at the pin.
  - Found while landing R1780 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2095 A `comptime` binding annotated with an explicit `_` hole
  reports a failed inference, where upstream rejects the annotation**

  Problem: `comptime y: W[_] = W[1]()` over `struct W[v: Int]` reports
  "cannot infer type parameter 'v' of 'W' from the arguments", where the
  pin says "cannot construct a value with parametric type: 'W[_]'".
  - Cause: `Checker::unconstructible_comptime_annotation`
    (`checker/type_resolution.rs`) recognizes only the bare spelling. A
    hole resolves through `resolve_use_params` as an inference slot, which
    a `comptime` binding never fills.
  - Probe: `comptime y: P[1, _] = P[1, 2]()` over `struct P[a: Int, b:
    Int]`, which the pin rejects as "cannot construct a value with
    parametric type: 'P[Int(1), _]'".
  - Found while landing R1857 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R53 A list literal does not reach a `List` built over a binder**

  Problem: `count([1, 2])` for `def count[T: …](extra: List[T])` reports
  "cannot infer type parameter 'T' of 'count' from the arguments", and
  `Bag[Int]([1, 2])` for a fieldwise `var extra: List[Self.T]` reports
  "type mismatch for field 1 of 'Bag': expected List[Int], found List[T]";
  the pin runs both.
  - The literal is typed at the declared `List[T]` without its binder solved
    or substituted, so the field case fails even with `T` given explicitly.
  - Pinned by `conformance/probes/list_literal_to_generic_list.mojo`.
  - Found while deriving another struct's overloaded method; not root-caused.
  - Depends on R52, which lets a binder be solved through a conversion; the
    literal's element type reaches `T` the same way.
  - Model: Opus, Not Planned.

- [ ] **R537 A list display of `Pointer` elements does not reach a constructor over the struct's origin parameter**

  Problem: `PtrList([Pointer(to=left)])`, whose `__init__` takes `var values: List[Pointer[Int, Self.o]]`, is rejected with "no constructor overload matches the supplied arguments"; the pin prints `6 6` after `pl.values[0][] += 2`.
  - The `Tuple` form, `PtrTuple((Pointer(to=left), Pointer(to=right)))`, runs.
  - The display's element is likely checked against the field type before the origin parameter is solved.
  - Found while planning R529 (2026-10-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2004 An explicit `f.__call__(x)` on a `def(...)`-bound value is
  rejected, and the checker does not spell `f(x)` as that call**

  `return f.__call__(x)` in `def apply[F: def(Int) -> Int](f: F, x: Int)`
  fails "type 'F' has no method '__call__'", where the pin reads the bound
  as a trait whose one requirement is `__call__` and prints `15`, `10`, `8`
  for a callable struct, a function, and a `{imm k}` closure.
  - The method lookup (`lookup_trait_methods`, `resolve_bound_method` in
    `checker/method_calls/resolution.rs` and `checker/traits.rs`) should
    synthesize the requirement's `MethodSig` from the `callable_bound`;
    its `method_lowered_name("__trait_dispatch", …)` must equal
    `mojito_dialect::mangling::contract_target`.
  - Then `infer_call_method` drops its `callable_bound: None` restriction,
    so the checker spells `f(x)` as `f.__call__(x)`, as upstream's
    `CallNode` does, and the emitter's `value_target`
    (`mojito-emit/src/callables.rs`) goes.
  - That moves `infer_call`'s effect recording
    (`record_call_environment_effects`) onto the method path, which the
    `assets/type_error` capture fixtures pin.
  - Probe: the shape above.
  - Found while landing R1933 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2006 A struct field of a `def(...)`-bound type is rejected as
  non-`Deinitable`**

  `struct Holder[F: def(Int) -> Int]` with `var f: Self.F` fails "field
  'f' has non-'Deinitable' type 'F'", where the pin accepts it and
  `Holder(twice).run(4)` calling `self.f(x)` prints `8`.
  - The field rule in `checker/traits.rs` reads only the parameter's
    trait bounds; a `def(...)` bound's function-type trait implies
    `Deinitable` at the pin.
  - This also blocks reaching the emitter's field-invocation route of a
    bound call (`value_call`) from source.
  - Probe: the shape above.
  - Probe: `var f = twice; Holder(f)` must then be rejected, as the pin
    does ("no matching function in initialization"), which the generic
    construction's `callable_bound_argument` should already do.
  - Found while landing R1933 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3873 A value of a function's own type is not called outside the code
  that is generic over it**

  Problem: for a struct `Two[F: (def(Int) -> Int) & ImplicitlyCopyable]` with a
  field `var a: Self.F`, whose initializer stores its `var a` argument,
  `h.a(1)` in `main` over `var h = Two(twice)` is refused with "type
  'Two[$inflated$…[twice]]' has no method 'a'". The pin prints `2`.
  - Outside the struct the field's type is the one struct `twice` inflates to.
    The pin reads that struct as conforming to the `def(...)` trait, so a call of
    such a value is a call of its `__call__`. Mojito calls a value through a
    `def(...)` bound alone (`Checker::infer_call_method`,
    `checker/call_inference.rs`).
  - Inside the struct's own methods `self.a(1)` runs, since the field's type is
    still the bounded parameter there.
  - Probe: `var f = h.a; print(f(1))` checks, and the elaborator then refuses a
    `kgen.call_indirect` whose callee is the inflated struct. The pin prints `2`.
  - Found while landing R3868 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3738 A function's name passed to a `read` parameter of a generic
  type is taken for a place**

  Problem: `count(inc)` over `def count[T: AnyType](x: T) -> Int` and a function
  `inc` stops with "invalid checked program: `main`: expr.name is not emitted
  yet". The pin prints the call's result.
  - Such a parameter is passed by address, so the emitter lends the operand's
    slot (`Emitter::retained_operand`, `mojito-emit/src/calls.rs`), and a
    function's name has none (`Emitter::local_slot`, `exprs.rs`).
  - `var f = inc; count(f)` runs, and so does `count(inc)` where the parameter
    is `var x: T`.
  - Lever: a name that reads as a function (`Emitter::function_name`) is an
    operand with no place, which `materialize_operand` gives a temporary, as
    upstream's `emitMBValue` does.
  - Probe: `Holder(inc)` over `def __init__(out self, v: Self.T)` in
    `struct Holder[T: ImplicitlyCopyable & Deinitable]`.
  - Probe: the name of a nested `def` that captures nothing fails the same way.
  - Probe: `count(scaled[4])` over `def scaled[n: Int](x: Int) -> Int`, with a
    second `scaled` or without, and `g(inc)` over `def g(ref h: def(Int) thin ->
    Int)`. An overloaded name at that `ref h` stops in the check, "failed to
    infer parameter '$h_is_mut'". The pin runs all three.
  - Found while landing R3736 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3739 A call through a field that holds a function cannot leave an
  argument out**

  Problem: `h.v()` over `struct Holder[T: ImplicitlyCopyable & Deinitable]` with
  `var v: Self.T`, holding `def inc(v: Int = 4) -> Int`, stops with "invalid
  checked program: `main`: call_value.omitted is not emitted yet". The pin
  prints `5`.
  - `h.v(1)` runs, and so does `var f = h.v; f()`.
  - Cause: the emitter fills a call's omitted arguments from the function that
    declares them (`Emitter::filled_defaults`), and this call reaches it with
    none (`mojito-emit/src/callables.rs`), though the field's type names it
    (`PogDefault::Declared`).
  - Found while landing R3736 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3496 `type_of(f)` over a function is a plain function type, not
  `f`'s own**

  Problem: `var r: type_of(use) = use2` over two functions of one signature
  runs and calls `use2`. The pin rejects it ("cannot implicitly convert 'def
  use2(y: Int) thin -> Int' value to 'def use(x: Int) thin -> Int'").
  - At the pin `type_of(use)` is the type of the function itself, which only
    `use` has, and a value of it converts to a plain function type.
    Mojito types it as the function's signature.
  - `type_of(use) == type_of(use2)` is already `False`, as at the pin's
    distinct types.
  - Probe: `a9.mojo` in `/home/bpr/claude/probes/r1084/fx`.
  - Found while landing R1084 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2990 A struct field of a `def(...) thin` type is rejected**

  `var f: def(Int) thin -> Int` as a field fails "a 'def(...)' type names
  a trait in the type of struct field 'f'", where the pin accepts it.
  - `reject_stored_callable_type` (`checker/type_resolution.rs`) rejects
    every `FuncType`, though only a bare `def(...)`, with no `thin`,
    names a trait.
  - Probe: `struct Op(TrivialRegisterPassable)` with that field, a
    `def run(self, x: Int) -> Int: return self.f(x)`, and `var op =
    Op(dbl); var op2 = op; print(op2.run(21), op.run(4))` prints `42 8`
    on the pin.
  - `TypeDeclInfo::copy_is_identity` already answers yes for such a
    struct, since a thin function value is register-passable trivial.
  - Found while landing R1468 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3043 A function value's `copy()` in a generic body fails at
  elaboration**

  A collection of function values whose generic code copies an element
  stops at elaboration, where the pin copies the function value.
  - Probe: `var l: List[_] = [f]; var m = l.copy(); print(len(m),
    m[0]())` prints `1 1` on the pin. Mojito reports
    "`List.__copyinit__` … keeps the method call `copy`, which elaboration
    names as the call of its method".
  - Probe: the spelled `Dict(keys=[1], values=[f], __dict_literal__=None)`
    fails the same way in `Dict.__init__`, whose `values[i].copy()`
    copies each value.
  - Probe: `var d = {1: f}` and `var d: Dict[Int, _] = {1: f}` print `1`
    on the pin. Mojito rejects both early, by the callable check in
    `infer_initializer_list` (`checker/initializer_list.rs`), which this
    entry's landing deletes.
  - Lever: a `def(...) thin` type's `copy` resolves to no method after
    monomorphization; it needs the trivial copy a thin function value's
    `Copyable` conformance provides.
  - Found while planning R3032 (2026-12-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1515 A bracket followed by a call is fused into the call's
  parameter list**

  `x[args](...)` parses as one `Call { name, param_args }` or `Invoke {
  callee, param_args }` (`parse_bracket_suffix`, `parser/suffix.rs`),
  where upstream builds a `CallNode` over a `SubscriptNode` and the
  subscript is classified by its base before the call.
  - Probe: `print(t[1](4))` over `var t = (inc, inc)` prints `5` at the
    pin; Mojito reports "'t' has type Tuple and is not callable".
  - The checker re-dispatches a fused bracket as an element call only over
    a struct declaring `__getitem__` (`infer_call`,
    `checker/call_inference.rs`, and the `Invoke` arm of
    `checker/inference.rs`).
  - The lever: the parser keeps the subscript as the callee, and a callee
    that `Checker::bracket_callable` answers is the parameter application
    it is already spelled as; any other is the subscript's value, called.
  - Found while landing R1371 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1467 A call selecting `String`'s `Self`-typed `__eq__`/`__ne__`
  names an overload that was never lowered**

  The check records `String.__eq__$ov$String` for `a == b` (and
  `a.__eq__(b)`) over two `String`s, where the lowered declaration is
  `String.__eq__$ov$Self`; `__ne__` is the same.
  - The elaborator finds the declaration only through
    `symbol::resolve_callable_symbol`'s `Self`-shaped arity fallback,
    reached from `symbol::resolve_method_symbol`.
  - A struct of the program's own spells the selection right: `P == P` over
    `def __eq__(self, other: Self)` beside `def __eq__(self, other: Int)`
    records `P.__eq__$ov$Self`.
  - Probe: `print(a == b, a != b)` over two `String` values; done when
    `cargo run -- emit-mir` on it names no `String.__eq__$ov$String` or
    `String.__ne__$ov$String`.
  - Lever: spell the selection with the qualifier the selected signature
    carries (`MethodSig::overload`), as its declaration is lowered. The
    `Self`-shaped fallback then goes, and `resolve_method_symbol` becomes an
    exact lookup.
  - Found while landing R1281 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R55 A call through a `ref` to a callable value is rejected**

  Problem: `for f in fns: print(f(5))` and `ref g = fns[0]; print(g(1))` run at
  the pin over a function display, while Mojito reports "'f' has type ref
  def(Int) thin -> Int and is not callable".
  - Both thin and capturing elements are affected.
  - The indexed call `fns[0](5)` already works through element-call dispatch.
    A `ref`-typed callee has no such path.
  - Probe: `for f in fs: f()` in `def run[*fs: def() thin -> None]()` over
    `run[a, b]()` reports "'f' has type ref def() thin -> None and is not
    callable", where `fs[i]()` in a `comptime for` prints `a` and `b`
    (found while landing R1874, 2026-11-05).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3497 The type of a function taking `*args` does not name the
  collector**

  Problem: `total if c else count` over `def total(*xs: Int) -> Int` and
  `def count(*ys: Int) -> Int` is accepted. The pin rejects it ("ambiguous
  merge: left value has type 'def total(*xs: Int) thin -> Int'"), as it does
  two functions whose ordinary parameters differ in name.
  - Cause: `FuncType` (`crates/mojito-dialect/src/kgen/types.rs`) names its
    ordinary parameters and neither collector, where upstream's function type
    names every argument.
  - A diagnostic of a call through a held function says `args` for the
    collector's name for the same reason: the check looks the name up by the
    callee's name (`Checker::collector_names`), which a local is not. The
    table goes once the type holds the name.
  - Probe: `merge_names.mojo` in `/home/bpr/claude/probes/r3474/fx`.
  - Found while landing R3474 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3475 A `@fieldwise_init` construction does not infer a `def(...)`
  bound from a function**

  Problem: `Holder(inc)` over `@fieldwise_init struct Holder[F: def(Int) ->
  Int](Movable)` with `var f: Self.F` is rejected with "requires one
  monomorphic callable type or nominal callable conformance", where the pin
  constructs it and `h.f(3)` prints `4`.
  - The same struct with `def __init__(out self, var f: Self.F)` written out
    works, and so does `Holder[F](f^)` at an explicit parameter.
  - Suspected cause: the error names the thin function type, so the
    synthesized initializer's inference seems to bind `F` to it, where a
    declared initializer's binds the function's inflated type.
  - Found while landing R3413 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3487 A function call moves a collected `x^` before it copies the
  `x` written ahead of it**

  Problem: `kw(p=t, s=t^)` over `def kw(var **kw: String) -> Int` stops with
  "use of uninitialized value 't'", where the pin prints `2`.
  - A method's `**kwargs` runs it (`S().kw(p=t, s=t^)`), and so does an
    owned `*args` (`own(t, t^)`).
  - Cause: a method call's contract lists each collected keyword as an owned
    argument (`checked_call_arguments` in
    `crates/mojito-checker/src/checker/method_calls/call_contract.rs`). A
    direct call's lists only its positional ones (`gathered_at_elements`,
    passed to `stash_direct_call`). The lowering therefore reads `t^` as a
    move made where it is written, and copies `t` at the call.
  - Lever: list the collected keywords in the direct call's contract, at
    their element's type.
  - Probe: `order_static`, `order_init` (`S(p=t, s=t^)`), and `order_value`
    (a function parameter, a `def(...)` bound, and a closure) in
    `/home/bpr/claude/probes/r3440/fx`, which fail the same way.
    `order_method` runs.
  - Found while landing R3440 (2026-12-23).
  - Done when each probe prints what the pin does.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3488 A `**kwargs` value must be `Copyable`**

  Problem: `def f(var **kw: Box)` over a `Movable` struct `Box` is rejected
  with "keyword collector 'kw' is materialized as StringDict[V], whose
  current storage is copy-based", where the pin runs `f(p=a^, z=Box(9))`.
  - Suspected cause: the check is stale. `StringDict` is declared over `V:
    Movable`, and its `_insert` takes the value owned and requires only
    `Deinitable`, but `Checker::kwargs_collector_ty`
    (`crates/mojito-checker/src/checker.rs`) still asks for `Copyable`.
  - Probe: `/home/bpr/claude/probes/r3440/fx/kept.mojo`, whose destructor
    prints when each value dies.
  - Found while landing R3440 (2026-12-23).
  - Done when the probe prints what the pin does on both backends.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3489 A function type cannot declare `*args`**

  Problem: `def bound[F: def(*xs: Int) -> Int](f: F) -> Int` over `f(1, 2)`
  is a parse error ("a function-type parameter name must be an identifier"),
  where the pin prints `2` for a function counting its arguments.
  - The unnamed `def(*Int)` is read as a pack spread and rejected too, with
    "'Self.*Int' is not a type parameter of the enclosing struct".
  - Cause: the function-type parser
    (`crates/mojito-parser/src/parser/types.rs`) reads `**` but no `*`
    collector, and `AstType::callable_bound_accepts`
    (`crates/mojito-checked/src/ast_type/conversions.rs`) refuses a contract
    holding one.
  - Probe: `/home/bpr/claude/probes/r3440/fx/bound2.mojo`.
  - Found while landing R3440 (2026-12-23).
  - Done when the probe prints what the pin does on both backends.
  - Depends on R3474 (a function type holding a collector lowers).
  - Model: Opus, Not Planned.

- [ ] **R2033 A `read` function does not convert to a function type
  taking `var`**

  Problem: `var a: def(var Int) thin -> Int = rd`, over `def rd(x: Int)
  -> Int`, is rejected with "expected def(Int) thin -> Int, found def(Int)
  thin -> Int", where the pin prints `2`.
  - Upstream converts a function value whose parameter is `read` to a
    type taking that parameter `var`: a callee that only reads accepts an
    owned argument. The reverse (`def(var x: Int)` to `def(Int)`) is
    rejected, as Mojito does.
  - The `Func` arm of `AstType::coerces`
    (`mojito-checked/src/ast_type/conversions.rs`) demands
    `conventions == to_conventions`.
  - Lowering must then pass the caller's owned argument to a `read`
    callee and destroy it after the call, on the VM's `CallIndirect` and
    in Pliron's `invoke` thunk.
  - Probe: `var b: def(var Int) thin -> G = G.__init__` over
    `@fieldwise_init struct G(Copyable): var x: Int` fails the same way,
    and `def(var x: Int) thin -> F[3] = F[3].__init__` over a parametric
    `@fieldwise_init struct F[n: Int]` does too, where the pin runs both
    (found while landing R1794, 2026-11-08).
  - Probe: `CompilationTarget.unsupported_target_error`
    (`stdlib/std/sys/info.mojo`) spells its lambda `lambda (var n: String)`
    where the pin's takes `n: String`, which `Optional.map`'s `def(var
    Self.T) -> To` bound rejects here (found while landing R2919,
    2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2965 A trait default whose `Some[def(...)]` parameter names an
  associated type cannot be called on a conformer**

  A trait default taking `folder: Some[def(var A, var Self.Element) ->
  A]` checks, but `K(4).go(0, add)` on a conformer whose `Element` is `Int`
  is "no overload matches the supplied arguments", where the pin runs it.
  - The same default over `Some[def(var A, var Int) -> A]` runs, and so
    does a struct method naming `Self.Element` in the same bound.
  - The conformer's wrapper forwards through its trait's member
    (`forwarding_statement`, `checker/trait_defaults.rs`), and the
    resolved signature (`requirement_at`, `checker/traits.rs`) copies the
    requirement's `declared` binders without resolving the associated
    type inside a hidden `Some` binder's callable bound.
  - Probe: upstream's `Iterator.fold`, which `stdlib/std/iter.mojo` does
    not declare for it. Declared, every bundled conformer's call is "no
    overload matches", and the library does not package.
  - Found while landing R2919 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R61 A leading-dot static call cannot take its struct's parameters
  from the expected type**

  Problem: `return .start(n)` against an expected `Counter[Self.T]` fails
  with "cannot infer type parameter 'T' of 'Counter' from the arguments",
  where the pin runs it.
  - The contextual root is rewritten to the expected type's head name alone
    (`with_contextual_root`), so the call can solve the parameters only from
    its arguments.
  - Spelled `Counter[Self.T].start(n)` it runs on both.
  - Pinned by `conformance/probes/contextual_static_expected_parameters.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R63 An exact constructor overload loses to its generic sibling as
  ambiguous**

  Problem: `Tag[Int](3)` on a struct declaring `__init__(out self, n: Int)`
  beside `__init__(out self, n: Self.T)` prints `int` at the pin, while
  Mojito reports "invalid call to 'Tag': ambiguous overloaded constructor
  call".
  - Upstream picks the more specific signature. Mojito's construction
    selection scores the substituted `Self.T` parameter as an equal match
    (`select_method_overload`, `checker/declarations.rs`).
  - Every constructor candidate is ranked now, generic or not, so specificity
    can be one more rank term.
  - Such a family is also the one shape that collapses on the instance, so
    its constructor clone family stays withdrawn.
  - Found while closing the overloaded-constructor-family item; no fixture
    pins it yet.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R64 Methods cannot overload on the parameter convention alone**

  Problem: `m(self, var a: String)` beside `m(self, a: String)` prints `2`
  then `1` at the pin, while Mojito reports "'m' is already declared in this
  scope". A free function accepts the same pair.
  - `same_method_shape` (`checker/traits.rs`) compares parameter types and
    ignores conventions, so the second declaration reads as a redeclaration.
  - The lowered method name has no owned-parameter qualifier either, so the
    two would collide even if the checker admitted them.
  - Ranking already decides such a pair: the place costs the `var` candidate
    a copy, and an owned argument selects it at the tie.
  - Pinned by `conformance/probes/overload_convention_only_method.mojo`.
  - Probe: a struct conforming to a trait requiring `def total(self, by:
    Int) -> Int` that also declares the rival `def total[o:
    Origin[mut=False]](self, ref[o] by: Int) -> Int`; the generic
    `self.entry.total(self.step)` over the conformer prints `4` at the pin.
    Its old test spelled the rival `by: ref[o] Int`, which no longer parses.
  - The plan must say what the lowered name gains, and whether trait
    requirements compare conventions the same way.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R67 A `mut self` witness does not conform to a read-`self`
  requirement**

  Problem: a struct declaring `def __hash__(mut self, mut hasher:
  Some[Hasher])` is rejected as not conforming to `Hashable` ("does not
  match the signature required by trait"), while the pin accepts the
  conformance and runs it.
  - Trait conformance compares the witness's receiver convention with the
    requirement's exactly.
  - A bound dispatch's derivation relies on that equality today: it admits
    a witness only with the requirement's own receiver convention
    (`template_facts/bound_dispatch.rs:witness_binders`), and must judge the
    receiver again once a `mut` witness conforms.
  - Pinned by `conformance/probes/mut_self_hash_witness.mojo`.
  - Probe: a struct conforming to `Iterable` with `def __iter__(self) ->
    Self.IteratorType[origin_of(self)]` (a read witness of the `ref self`
    requirement) is rejected the same way, where the pin prints `6` for
    `for x in Up(3): n += x` over an iterator counting to 3.
    `inline-parametric`'s `witness_instantiation` already drops the
    requirement's implicit pair for such a witness.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2141 A static of a parametric struct has no symbol in a
  compile-time callable slot**

  `run[P[4].st]()`, over `struct P[n: Int]` with a static `st` reading
  `Self.n`, stops elaboration with "value parameter `f` is not
  compile-time constant", where the pin prints `5`. Upstream's symbol
  reference names the struct's specialization and the static's together.
  - `Checker::static_value_symbol` (`checker/declarations.rs`) answers
    `None` for a parametric owner, so the slot falls back to a deferred value
    and the elaborator has nothing to bind.
  - `FuncSymbolAttr` has no receiver: it needs one, as
    `Const::FunctionInstance` holds (`static_value_receiver`), mapped
    through `Constant::of_param`, the specialization encoding's
    `C` code, and `substitute_func_ref`.
  - Probe: the program above, with `def run[f: def() thin -> Int]() ->
    Int: return f()`; the pin prints `5`.
  - Probe: the same static as a callable default (`f: def() thin -> Int
    = P[4].st`) and as a struct's callable argument (`S[P[4].st]`).
  - Probe: a module `comptime g = P[1].twice[5]` over `struct P[k: Int]`
    with `@staticmethod def twice[n: Int](x: Int) -> Int`, then `g(2)`,
    fails with "vm backend does not support the built-in or callee 'g'
    yet", where the pin prints `10`. A non-parametric struct's static
    folds to its symbol (`function_specialization_symbol`).
  - Probe: a generic static at a `def[...] thin` value binder,
    `apply_value[Ops[5].mul](a)` over `struct Ops[k: Int]` with a static
    `mul[w: SIMDLength]`, fails with "untyped variable slot ('Ops')" where
    the pin prints `[6, 9, 14, 21]`; the non-parametric `Plain.sub`
    already runs (`assets/ok/generic_function_value_binder.mojo`).
  - Found while landing R2110 (2026-11-12).
  - Depends on R2768 (a symbolic symbol becomes a parameter-expression
    argument).
  - Model: Opus, Not Planned.

- [ ] **R2142 A callable default cannot apply an earlier generic callable
  parameter**

  `def run[f: def[n: Int]() thin -> Int, g: def() thin -> Int = f[9]]()`
  is rejected with "'f' has type undefined and is not callable", where the
  pin prints `18` for `run[twice]()`.
  - `CallableDefaultPayload` (`mojito-dialect/src/kgen/pog.rs`) holds a
    function's symbol, an earlier parameter, or a conditional of those. It has
    no form for an application of an earlier binder.
  - `compile_callable_default` (`checker/declarations.rs`) reads `f[9]`
    as a function's specialization, and `callable_value_symbol` answers
    `None` for a binder.
  - Lever: the default holds the `#kgen.bind_params` `ParamKey` the
    check already builds for `f[9]` in a body, and the elaborator's
    `apply_defaults` (`native/mono/unify.rs`) folds it per instance.
  - Probe: the program above over `def twice[n: Int]() -> Int: return n
    * 2`.
  - Found while landing R2111 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3894 A display of mixed numbers is refused at a `Span` parameter**

  `s1([1, 2.5])` over `def s1(o: Span[Float64, _]) -> Int` is refused with "ambiguous
  merge: left value has type 'IntLiteral[1]'". The pin prints `2`.
  - Cause: the check gives the display its default type and then converts that to the
    `Span`. Upstream's `emitAsCValue` constructs the `Span` from the elements through
    its own list literal initializer. `[1, 2]` at a `Span[Int, _]` runs only since its
    default type holds the same element.
  - Probe: `s2([1, 2.5], 3)` over that function and an overload taking `(o:
    Span[Float64, _], y: Int)` prints the second argument at the pin. Mojito reports "no
    overload matches the supplied arguments".
  - Probe: the same argument of a method, a static method, and a constructor.
  - Probe: `a + [1, 2.5]`, `a += [1, 2.5]`, `a == [1, 2.5]`, `[1, 2.5] in a`, and
    `a[[1, 2.5]]`, each over a dunder taking a `Span[Float64, _]`.
  - Found while landing R3610 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R102 A method's `*Ts` pack does not take a `Span` argument**

  Problem: `S().show(Span(xs), 1)` over `def show[*Ts: Copyable](self,
  *args: *Ts)` is rejected with "'Span[_]' is not concrete, use '[]' to bind
  missing parameters"; the pin runs it.
  - The same pack on a module `def` takes the span.
  - Once it binds, argument exclusivity already judges the method's
    collected elements, and the pin rejects `S().show(Span(xs), Span(xs))`
    over a `var xs`.
  - `conformance/probes/method_pack_span_argument.mojo` pins it.
  - Found while judging variadic elements in argument exclusivity
    (2026-09-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1111 An overloaded `__getitem__` over a parameter-spelled type does
  not lower**

  `struct Cell[n: Int]` with `__getitem__(self, a: Arr[Self.n])` beside
  `__getitem__(self, s: Slice)` checks, and then `c[a]` fails with
  "subscript refers to undeclared method `Cell.__getitem__$ov$Arr$Vn`",
  where the pin runs it.
  - The subscript's selected target spells the overload key from the
    parameter type `Arr[Self.n]` (`$ov$Arr$Vn`), while the method's
    lowered symbol is keyed another way, so the checked program names a
    method no declaration has.
  - One `__getitem__` over `Arr[Self.n]` lowers and runs
    (`assets/ok/dunder_unused_argument_instances.mojo`).
  - Found while landing R1033 (2026-10-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R105 A plain overload beside a variadic one over the same element
  type stops at run time**

  Problem: `def total(by: Int)` beside `def total(*rest: Int)` checks, and
  then `total(3)` fails with "operator Add is not defined for Int and
  Tuple[Int]", where the pin prints both results.
  - Both overloads lower to `total$ov$Int`: the overload key spells a
    collector by its element type, so the MIR holds one function under two
    declarations (`emit-mir` reports "duplicate MIR function name").
  - Struct methods collide the same way; overloads that differ in arity or
    element type, or in a keyword-only name after the collector, do not.
  - The lever is `SignatureKey` (`crates/mojito-symbol/src/symbol.rs`),
    which must mark the collector on the declaration side and at every call
    side that builds a key (`method_lowered_name`, `callable_lowered_name`,
    `mojito_dialect::mangling::contract_target`).
  - Probe: `def f[a: Int](x: Int)` beside `def f[T: AnyType](x: Int)` fails
    MIR verification ("required compile-time value parameter 'a' is
    missing"), where
    the pin prints `4 101` for `f[3](1), f[String](1)`. The key spells the
    explicit compile-time parameter names only for an overload with no
    run-time parameter (`SignatureKey::with_parameter_names`, R1550), and
    never their kinds.
  - Probe: in `struct V[origin: ImmOrigin]`, `__eq__(self, rhs_same:
    Self)` beside `__eq__(self, rhs: V)` both key `__eq__$ov$Self`, since
    origins erase from the key, and the `rhs=` call fails "leaves out an
    argument the call cannot fill". The bundled `CStringSpan` declares
    only the `Self` overloads, so two views of different origins do not
    compare as at the pin (`stdlib/std/string.mojo`); on landing, take
    back upstream's pair.
  - Probe: a struct's `comptime ONE = P(Int(1))` over `__init__(out self,
    x: Int)` beside `__init__(out self, *xs: Int)`
    (`target/probes/R2741/p4.mojo`) fails "not an associated comptime
    expression". The member's call check resolves `P.__init__$ov$Int`,
    which names both overloads of the compile-time table, so neither is
    selected.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R108 The bundled `List` is not `Defaultable`**

  Problem: `Tuple[List[Int], Int]()` is rejected ("constraint declared here
  evaluated to False"), where the pin prints the empty list's length.
  - Upstream's `List` declares `Defaultable`. The bundled one declares an
    empty initializer and not the conformance.
  - `Dict` and `Set` are to be checked against the pin with it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R113 `==` through a bound reaches an `__eq__` over another type**

  Problem: `self.first == self.second` over `T: Equatable` stops in
  elaboration at `Pair[Money]` ("argument 0 of 'Money.__eq__' has type Money,
  declared Cents") when `Money` declares only `__eq__(self, other: Cents)`,
  where the pin prints True.
  - The pin takes `Equatable`'s default, the fieldwise comparison, as the
    witness. The declared `__eq__` serves only a direct `Money == Money`,
    which converts the operand.
  - Mojito synthesizes no default `__eq__`, so the witness is the declared
    one, whose parameter is another type.
  - Until the template served the instance, the clone check converted the
    operand and called the declared `__eq__`, which printed False where the
    pin prints True.
  - Probe: `conformance/probes/equatable_witness_of_another_type.mojo`.
  - Found while the template's MIR replaced per-instance method clones
    (2026-10-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2450 The iteration protocol reads no receiver `ref` clause**

  `for v in s` over `def __iter__[a: AddressSpace](ref[_, a] self) -> It`
  is rejected ("expected a borrowed '__iter__' method"), where the pin
  prints `1`.
  - Cause: `instantiate_iteration_method` (`checker/iteration.rs`)
    resolves the protocol methods by type, with no receiver expression,
    so it neither deduces a receiver clause's binders nor checks the
    iterable's place against the clause, as a method call now does
    (`Checker::check_receiver_ref`).
  - Probe: `for v in q[]` over a bare `ref self` `__iter__`, `q` a
    `global` pointer, is not checked against `AddressSpace.generic`.
  - Lever: pass the iterable expression from `loop_site_protocol` to
    `instantiate_method_generics` and the receiver check.
  - Found while landing R2412 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R283 Constructing a type parameter through a user trait's
  `__init__` requirement is unsupported**

  Problem: `return T(v)` in `def build[T: Make & Movable & Deinitable]`,
  where `trait Make` requires `def __init__(out self, v: Int)`, reports
  "unsupported feature", while the pin runs it.
  - The checker constructs a type parameter only through `()` and
    `Copyable`'s `copy=` initializer
    (`Checker::infer_type_param_copy_construction`).
  - The construction should bind its arguments to the bound trait's
    `__init__` requirement, and the elaborator respell it as the bound
    struct's constructor call, as `T(copy=x)` already is.
  - The ops already carry a bound's construction as upstream does, a
    receiverless `kgen.call_param` over the selected `__init__` witness,
    which `transforms::initializers` folds to the struct's member (R3117).
    What remains is the checker's resolution over the bound's `__init__`
    requirements.
  - Found while landing `T(copy=x)` (2026-10-04).
  - Probe: `conformance/probes/type_param_trait_init_requirement.mojo`.
  - Probe: `Self(7)` in a trait's default method reaches the same rejection
    through the `_Self` binder the default is checked over
    (`conformance/probes/trait_default_self_construction.mojo`).
  - Probe: `T.__init__[6]()` in `def make[T: K]() -> Int`, for `trait
    K(Deinitable)` requiring `def __init__[k: Int](out self)`, is rejected
    as unsupported ("a type parameter's construction"), where the pin
    prints `6` for `make[Q]()`. The explicit list rides
    `spelled_initializer_args` (`checker/initializer_list.rs`) and only a
    struct's `infer_construction_of` binds it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R284 A `@fieldwise_init` initializer does not satisfy a trait's
  `__init__` requirement**

  Problem: `@fieldwise_init struct A(Make, Movable)` with one `var v: Int`
  field reports "declares conformance to trait 'Make' but is missing method
  '__init__'" when `Make` requires `def __init__(out self, var v: Int)`,
  while the pin accepts the conformance. A requirement of a read `v: Int`
  is unmet at the pin too, since the synthesized parameter is `var`.
  - The conformance check does not see the synthesized initializer.
  - Found while landing `T(copy=x)` (2026-10-04).
  - Probe: `conformance/probes/fieldwise_init_satisfies_trait_init.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R409 A violated `where` clause is quoted from its folded
  constraint, not as declared**

  Problem: `v.set[Conn](Conn(4))` on a `Variant[Conn]` whose `Conn` is not
  `Deinitable` notes "expected 'conforms_to(Ts.values, Deinitable)'". The
  pin quotes the declared clause, `Self.Ts.all_conforms_to[Deinitable]()`,
  as "expected 'TypeList.all_conforms_to[Deinitable]()'".
  - The cause: `violated_constraint_reason` (`checker/generics.rs`) prints
    the `Display` of the folded `ConstraintPayload` (a `Conforms` over a
    `Values` list here),
    which keeps no trace of the clause's source expression.
  - Upstream's note prints the clause's own expression, rendering `Self.Ts`
    by its type, `TypeList`.
  - The lever: carry the declared clause on the constraint and quote it.
  - The pin's error line also differs: "no matching method in call to
    'set'", with a "candidate not viable: violated constraint" note.
  - `assets/type_error/variant_set_linear_alternative.mojo` expects only the
    note's prefix until this is fixed.
  - Probe: `unsafe_take_pointee()` through an `as_imm()` pointer notes
    "expected 'mut == true and 0 == address_space._value._mlir_value ==
    true and conforms_to(T, Movable)'", where the pin quotes "mut and
    (address_space == AddressSpace.generic) and conforms_to(T, Movable)"
    (found while landing R2467, 2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R420 A keyword call through a bound to a parameter a witness
  renames is rejected**

  Problem: `u.f(x=1, z=2)` through `U: T`, where a conformer declares
  `f(self, z: Int, x: Int)` for the requirement `f(self, x: Int, z: Int)`,
  fails with "binding 'x' of 'f' by name through a trait bound whose
  conformer renames it". The pin binds the keywords by the requirement's
  names and passes the values to the witness by position.
  - Probe: `conformance/probes/keyword_through_bound_renamed_witness.mojo`
    (the pin prints `312`).
  - The rejection is `Checker::reject_renamed_bound_keywords`
    (`checker/method_calls/resolution.rs`).
  - The cause: MIR keeps the call's keywords by name on its `call.method`
    to `__trait_dispatch.f$ov$Int$Int`, and `native::mono` binds them
    against the witness `S.f` it resolves the dispatch to. Without the
    rejection the probe prints `321`.
  - The lever: lower a call through a bound positionally, in the
    requirement's parameter order the checked call binding already records.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R548 A homogeneous variadic cannot be forwarded with `*xs`**

  Problem: `return g(*xs^)` in `def f(var *xs: Int)`, where `g` takes
  `var *xs: Int`, runs at the pin, while Mojito reports "call spread
  outside a specialized type pack".
  - The rejection is the `ExprKind::Spread` arm of inference
    (`checker/inference.rs`): only a spread of a type pack has a rule.
  - A homogeneous collector is already the bundled `VariadicList[T,
    is_owned]` in its callee's body, and a whole type-pack spread already
    passes the caller's pack itself. The lever is the same pass-through for
    the caller's `VariadicList`.
  - Probe: a trait default `def sum(self, var *xs: Int) -> Int` inherited
    by a conformer, called as `A(1).sum(1, 2, 3)`, prints `6` at the pin.
    Mojito rejects it in `unforwardable` (`checker/trait_defaults.rs`),
    since the conformer's forwarding wrapper spells that spread.
  - Found while landing R544 (2026-10-09).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R549 A trait method with a named `out` result is never satisfied**

  Problem: a requirement `def named(self, out r: String): ...` and a
  conformer spelling the same method print the result at the pin, while
  Mojito reports "struct 'S' method 'named' does not match the signature
  required by trait 'T'".
  - `check_trait` (`checker/traits.rs`) keeps the `out` parameter among the
    requirement's regular parameters, while a struct method's signature
    returns it.
  - Found while landing R544 (2026-10-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R550 A refining trait cannot restate an inherited requirement**

  Problem: `trait D(A)` declaring `def a(self) -> Int: ...` that `A`
  already requires is accepted at the pin, while Mojito reports "'a' is
  already declared in this scope".
  - Found while landing R544 (2026-10-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R571 A conformer cannot inherit a trait default whose signature
  names an origin**

  Problem: a default `def pick(self, ref a: Int, ref b: Int) -> ref [a] Int`
  inherited by `struct S(T)` prints `4` at the pin for `S(1).pick(a, b)`,
  while Mojito reports that a wrapper over such a signature is not
  supported.
  - The check builds a conformer's wrapper from the default's resolved
    signature (`trait_defaults::default_wrappers`), and the method origin
    binders and origin clauses it would bind are erased from it.
  - `DefaultShape::unforwardable` rejects a receiver or parameter origin
    clause, a reference return, and an origin parameter.
  - Before R568 the cloned wrapper failed too, with "returned reference
    escapes storage outside its declared origin".
  - `DefaultShape::at_requirement` reads the forwarded binders off the
    requirement's classified list, so an origin binder and its `mut=`
    binder are already excluded from the forwarding call.
  - Found while landing R568 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3756 A tuple built with explicit element types does not type an
  argument at its own element**

  `Tuple[Int, List[String]](3, [])` fails with "cannot infer type parameter 'T'
  of 'Array' from the arguments", where the pin prints `3 0` for its element
  and the length of its list.
  - The bracket's types bind the pack, but an argument its collector takes is
    typed with no context.
  - The annotated form runs, `var t: Tuple[Int, List[String]] = (3, [])`. Its
    solve types each collected argument at its own pack element
    (`Checker::infer_construction_ranked`, `checker/declarations.rs`).
  - Probe: `Tuple[Int, Color](3, .blue)` reports "no contextual type is
    available here".
  - Probe: a user struct whose initializer takes `var *args: *Self.Ts`, built as
    `Held[Int, List[Int]](3, [])`, fails alike.
  - The probes are `b1.mojo` to `b3.mojo` in `target/probes/r3753/q`.
  - Found while landing R3753 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R416 A pack forwarded into a plain struct's own-pack `__init__` is
  rejected**

  Problem: `Sink(*a)` in a pack-keyed `def`, against `def __init__[*Ts:
  Writable](out self, *a: *Ts)`, fails with "no constructor overload
  matches the supplied arguments", where the pin runs it.
  - A direct `Sink(1, "x")` runs, so the constructor's selection does not
    bind a forwarded pack as a method call's does.
  - A constructor spread is a call, not a method call, so serving the
    spreading `def` once it checks is R316's.
  - Found while landing R256 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R593 A trait member applied to a conformer is rejected with the
  wrong words**

  Problem: `T.d[S](S(3))` stops with "Undefined variable 'T'", where the
  pin says "Direct access of trait members is not supported.".
  - `T.d(self)` already reports the pin's words
    (`assets/type_error/trait_member_direct_access.mojo`); the bracketed
    application takes another path.
  - Found while landing R551 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2092 A `for` loop's raising `__iter__` keeps its exact error
  contract**

  Problem: `for x in Src()` in a plain `raises` function, where
  `Src.__iter__` raises `StopIteration`, is rejected ("raising operation
  produces 'StopIteration', but this context propagates 'Error'"), where
  the pin runs it and an `except e:` around the call prints `caught
  StopIteration`.
  - The loop's protocol hands its raising calls to `Checker::require_error`
    without a node to record the conversion on (`checker/statements.rs`,
    the `for` arm, and the comprehension clauses in `checker/inference.rs`).
  - A call records its conversion with `Checker::require_call_error`, which
    MIR's error region runs (`Emitter::raise_edge`); the loop's
    `Emitter::get_iter` and `call_next` (`mojito-emit/src/stmts.rs`) take
    their error from the `IterationProtocol`, which carries none.
  - Lever: carry each raising protocol call's conversion in
    `IterationProtocol` and have both MIR calls register it.
  - A `__next__` raise never reaches the caller: the pin and Mojito both
    end the loop on it, whatever its type (R2689).
  - Found while landing R1152 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1250 A `match`'s pattern tests carry the statement's location**

  Problem: every test, path read, and binding a `match` or `case`
  condition synthesizes sits at the statement's source location, where
  upstream locates each command at its pattern (`cmd->expr`) and a
  cluster's elif condition at its group's first pattern.
  - `Synth::for_statement` (`checker/desugar.rs`) gives every node it
    builds the statement's span.
  - Only native line tables show it: a pattern test steps on the `match`
    line, and neither compiler's run-time error names a location.
  - Lever: a `Synth` per pattern for the commands it compiles, keeping
    syntax ids unique per statement.
  - Found while landing R1140 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1322 Slicing a list bound from a display is rejected**

  `var xs = [1, 2, 3, 4]` then `xs[1:3]` stops with "invalid call to
  '__getitem__': no overload matches the supplied arguments", where the pin
  slices it (`len(xs[1:3])` prints `2`).
  - A `List[Int]()` filled by `append` slices, so the display's inferred
    element type is the likely difference.
  - Found in the 2026-10-24 overnight-gate triage, beside
    `benchmarks/compile/collections_many.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1412 A struct field of a generic library type is not implicitly
  copyable under its struct's conditional `ImplicitlyCopyable`**

  `struct R[T, E](Copyable, ImplicitlyCopyable where conforms_to(T,
  ImplicitlyCopyable) and conforms_to(E, ImplicitlyCopyable))` with `var v:
  Variant[Self.T, Self.E]` is rejected ("field 'v' has type 'Variant[T, E]',
  which is not ImplicitlyCopyable"), where the pin runs it.
  - `struct_implicitly_copyable_conformance_ok` (`checker/traits.rs`)
    assumes the condition for a field of a parameter's type and for private
    storage over parameters, not for a library struct whose own conditional
    conformance the condition implies.
  - Found while landing `enum` (2026-10-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2082 A binary operator over a struct without its dunder reports
  Mojito's words**

  `S(1) == S(2)` over a struct declaring no `__eq__` reports "operator '=='
  is not defined for S and S" (`TypeError::BadOperator`), where the pin
  reports "'S' does not implement the '__eq__' method".
  - The pin names the left operand's type and the dunder it lacks; which
    wording it uses when only the reflected dunder exists is unprobed.
  - Probe: an `enum E(Copyable)` with `case a(Int)` and `E.a(1) == E.a(2)`.
  - Probe: `0 < c < b`, where `c`'s struct declares only `__gt__(self,
    other: Int)` and `b`'s `__gt__(self, mut other: C)`, so the second
    link's reflected call cannot take the first middle temporary: the pin
    reports the forward "'C' does not implement the '__lt__' method",
    Mojito "invalid call to '__gt__': value passed to a mutable argument
    must be mutable".
  - Probe: `Int + 1` reports "'AnyStruct[Int]' does not implement the
    '__add__' method", where the pin looks `__add__` up on `Int` and
    rejects the type as its `self`: "invalid call to '__add__': value
    passed to 'self' cannot be converted from type value 'Int' to an
    instance of 'Int'; did you mean to instantiate 'Int'?".
  - Probe: the annotation `def f(x: Int & Copyable)` reports
    "'AnyStruct[Int]' does not implement the '__and__' method", where the
    pin reports "invalid call to '__and__': value passed to 'self' cannot
    be converted from 'AnyStruct[Int]' to 'SIMD[dtype, length]'".
  - The `# expect:` lines of the `assets/type_error` fixtures that assert
    `is not defined for` move to the pin's words with the fix.
  - Found while landing R1413 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1750 An unknown name in an overloaded call's argument reports no
  matching overload**

  `h(Foo(1))` over two `h` overloads, with `Foo` undeclared, reports
  "invalid call to 'h': no overload matches the supplied arguments", where
  the pin reports "use of unknown declaration 'Foo'".
  - Cause: overload resolution judges each candidate's arguments and
    folds an argument's own error into the candidate's rejection, so an
    error no candidate can avoid reaches the user as a mismatch.
  - Probe: `c.append(Foo(1))` over a `List` reports the same mismatch.
  - Probe: `c.__getitem__(ContiguousSlice(None, 2, None))` without
    importing `ContiguousSlice` reports it, in a `comptime` binding and
    at run time alike.
  - Found while landing R1742 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2446 A call of an unknown name with keyword arguments reports
  that keyword arguments are unsupported**

  `Foo(to=x)` with `Foo` undeclared reports "invalid call to 'Foo':
  keyword arguments are not supported here", where the pin reports "use of
  unknown declaration 'Foo'".
  - Cause: the `_ if !kwargs.is_empty()` arm of `infer_unbound_call`
    (`checker/call_inference.rs`) runs before any check that the callee
    names a declaration, so an unknown callee reads as an unsupported call
    shape.
  - Probe: `UnsafePointer(to=x)`, which the pin no longer declares.
  - Probe: a positional `Foo(5)` reports "Undefined variable 'Foo'", the
    unknown-name rejection this arm should reach too.
  - Related to R1750, which folds the same error into an overload
    mismatch; the cause differs.
  - Found while landing R2416 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1776 A call's arguments are re-inferred for every overload
  candidate, so nested constructions cost candidates to the power of their
  depth**

  `c += Int(binary_fn(Scalar[DType.int64](a[0]), Scalar[DType.int64](b[0])))`
  in a function over `a: StaticTuple[Int64, _]` and a callable binder takes
  3 s in a debug `mojito check`; each piece alone takes milliseconds.
  - Cause: `infer_construction_of` (`checker/declarations.rs`) scores each
    `__init__` candidate by re-inferring every argument
    (`instantiate_method_generics`, `score_method_call`,
    `solving_argument_ty`), and the selected candidate re-runs, so an
    argument that is itself a construction is checked once per outer
    candidate: about 30 `SIMD` initializers per level.
  - Lever: infer each argument's bare type once per call and replay its
    journaled facts for later candidates, rather than re-checking the
    subtree.
  - Probe: upstream's `_int_tuple_binary_apply`
    (`stdlib/std/utils/index.mojo`) dominates that module's share of the
    package build.
  - Probe: `Int(Scalar[DType.int64](a.get[0]()))` alone takes 0.3 s.
  - Found while landing R1674 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2098 A bare `return` is not upstream's `return None`, so a
  result type that converts from `None` rejects it**

  At the pin a bare `return` in a function with a result returns `None`,
  converted to the result type as any returned value is. Mojito checks it
  as a `None` with no conversion site.
  - Cause: `StmtKind::Return(None)` carries no value expression, so the
    return check (`checker/statements.rs`) has nowhere to record the
    `@implicit` conversion and HIR/MIR lower no construction.
  - A named result (`out x`) keeps the bare `return` as it is, at the pin
    too.
  - Probe: `def k() -> NoneType: return` then `print(k())` prints `None`
    at the pin. Mojito: "type mismatch for return: expected NoneType,
    found None".
  - Probe: `def k() -> Optional[Int]: return` then `print(k().__bool__())`
    prints `False` at the pin, and fails the same way here.
  - Probe: `def k() -> Int: return` is rejected by both ("cannot
    implicitly convert 'None' value to 'Int'" at the pin).
  - Found while landing R2097 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2455 A conditional expression mixing a value and `None` does not
  convert to its expected `OptionalReg`**

  A trait's `comptime f[name: StaticString]: OptionalReg[AddressSpace] =
  AddressSpace(9) if name == "SCRATCH" else None` is rejected with "value
  of type 'AddressSpace' is not compatible with value of type 'None'",
  where the pin accepts it and `D.f["SCRATCH"]` holds `AddressSpace(9)`.
  - The conditional's arms are unified with each other before the
    expected type is consulted; the pin converts each arm to the expected
    `OptionalReg[AddressSpace]`.
  - This is the shape an upstream plugin's `address_space_fn` override
    takes.
  - Probe: the member above over a struct `D` conforming to the trait,
    read with `comptime if case .Some(v) = D.f["SCRATCH"]: print(v)`.
  - Probe: `var x: List[Int] = [1, 2, 3] if c else [4, 5]` runs at the pin, which
    builds each arm as a `List[Int]`. Mojito gives each display its default type
    first, and stops with "value of type 'Array[Int, 3]' is not compatible with
    value of type 'Array[Int, 2]'" (found while landing R3610, 2027-01-01).
  - Found while landing R2408 (2026-11-21).
  - Depends on R2454.
  - Model: Opus, Not Planned.

- [ ] **R2963 An `out` argument cannot name an address space**

  The pin's `Array.__init__[address_space: AddressSpace, //](out[address_space]
  self, *, uninitialized: Bool)` builds an array in any address space.
  Mojito's parser rejects the bracket after `out`, so the bundled
  initializer takes a plain `out self`.
  - Probe: `stdlib/std/collections/array.mojo`'s `uninitialized=`
    initializer, spelled as at the pin.
  - The lever is an address-space binder on the `out` convention, as `ref`
    already carries (`ref[origin, address_space] self`); update
    `docs/grammar.md` first.
  - Found while landing R2918 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2972 An overloaded call reports an argument's failed transfer as
  no overload matching**

  The pin reports `cannot transfer out of immutable reference` for `g(s^)`
  over a read parameter `s` against an overloaded `g`, and for
  `l.append(s^)`. Mojito reports "no overload matches the supplied
  arguments".
  - Upstream emits the transfer with the argument, before and apart from
    overload resolution, so its error is the call's whatever the
    candidates.
  - The free-function selection (`call_inference.rs`'s
    `CandidateOutcome::Argument`) treats only a compile-time crossing as
    failing every candidate alike; the four transfer verdicts of
    `places.rs`'s `transfer_verdict` belong there too.
  - The method selection (`mc_infer.rs`'s `selected_method`) has no such
    channel at all.
  - Probe: `conformance/probes/overloaded_call_transfer_out_of_read_parameter.mojo`.
  - Probe: `conformance/probes/overloaded_method_transfer_out_of_read_parameter.mojo`.
  - Probe: `for x in items: moved.append(x^)` over a borrowed `List[String]`
    reports "does not designate a value with an origin" at the pin.
  - Found while landing R2931 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3369 Nested overloaded calls through a scalar operator check in
  time exponential in their depth again**

  R2218 made `f(f(…f(1) + 1…) + 1)` over four `def f` overloads check in
  time linear in its depth, as upstream emits each operand once, but each
  level now costs about 2.4 times the one before, so
  `assets/ok/nested_overloaded_operator_folds.mojo` takes 2.5 minutes to
  `check` in release, where `docs/features.md` promises about a second.
  - Probe: `mojito check` of `print(f(f(…f(1) + 1…) + 1))` at depths 7 to
    10 takes 0.30, 0.64, 1.57, and 3.79 seconds in release.
  - Probe: each of the fixture's three nests alone (`+ 1`, unary `-`,
    and `2.0 *`) takes 15 seconds or more.
  - Lever: bisect from R2218's commit (`148df7eed`) for the change that
    types or folds an operand more than once.
  - Found while landing R3366 (2026-12-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Catch Up To Current Mojo: Compile-Time Parameters, Packs, And Reflection

Track: `comptime`.

Within the track, an entry Mojito runs to a wrong result, or accepts where the pin rejects, comes first; then one it rejects where the pin runs it; then a verdict that is right with the wrong words.

- [ ] **R3895 A dictionary display bound by an annotated `comptime` ignores the
  annotation's value type**

  `comptime c: Dict[Int, Float64] = {1: 2, 3: 4.5}` in a body stops with "the SIMD type
  must be floating point". The pin runs it, and `len(materialize[c]())` is `2`.
  - The same display passed to a `Dict[Int, Float64]` parameter of a compile-time call
    runs, and so does a `var` of that type.
  - A list display is constructed at its annotation (`comptime c: List[Float64] = [1,
    2.5]` runs). `evaluated_display_binding` (`checker/comptime_validation.rs`) leaves a
    `Dict` annotation out of that path, and types the entries without it.
  - Probe (wrong result): `comptime c: Dict[Int, Float64] = {1: 2, 3: 4}`, then
    `print(materialize[c]()[1])`, prints `2` in Mojito and `2.0` at the pin.
  - Probe: the line above.
  - Found while landing R3610 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3653 A conditional type does not refine under a short-circuit
  condition**

  `Int if a and b else String` resolves to its arm at the pin under `comptime
  if a and b`. Mojito reports that the conditional type "does not implement
  the '__add__' method".
  - Upstream keeps an ordered `and`/`or` as one attribute (`6ff7e066416`), so
    the two conditions compare equal.
  - Probe: `assets/type_error/conditional_type_short_circuit_condition.mojo`,
    a `divergence` row.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3870 A lambda in a module constant's value stops the check**

  `comptime F = lambda (x: Int) -> Int: x * 3` at module scope fails with
  "compiler invariant violated: lambda reached inference before scoped
  checking" (`checker/inference.rs`). A body's lambda has its hidden `def`
  checked in the body's scope first, and a module constant's has none.
  - Probe: that constant, then `print(F(3))` in `main`. The pin prints 9.
  - Probe: `comptime N = (lambda (x: Int) -> Int: x * 3)(4)`, then `print(N)`.
    The pin prints 12.
  - Probe: that lambda applied in a parameter default, `def once(x: Int = …)`,
    then `print(once())`. The pin prints 12. Mojito refuses it as unsupported
    (`reject_default_lambdas`), for the same lack of a scope.
  - Found while landing R3596 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3872 A module constant's call that omits a defaulted argument is applied
  to too few**

  `comptime A = later()` over `def later(x: Int = 4) -> Int` is refused in the
  elaborator: "unsupported compile-time application of `later` binds 0 of its 1
  parameters". The pin prints 4.
  - The constant's value applies `later` to no argument. A body's
    `comptime A = later()` applies it to the default and runs, as
    `comptime A = later(4)` does at module scope.
  - Probe: that constant, then `print(A)` in `main`.
  - Probe: `comptime A = later() + 1`.
  - Probe: that constant as a default, `def q(w: Int = A)` and a struct's
    `def __init__(out self, w: Int = A)`.
  - Add an `assets/ok` fixture.
  - Found while landing R3867 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3654 `Array` elements at different constant indices share one
  origin**

  Since upstream `97cefcf96fe` a compile-time index into an `Array` names that
  element's own origin, so `swap(a[0], a[2])` is legal.
  - The parametric form is `__getitem_param__`, as `Tuple` has.
  - The bundled `Array` also lacks `ptr()` (`88802b63eb9`), and the bundled
    library has no `swap`.
  - Probe: `swap_add(l[0], l[1])` over `var l = [1, 2]`, and
    `swap_add(r, l[1])` under `ref r = l[0]`, print at the pin. Mojito
    rejects both as aliasing.
  - Probe: the same over nested arrays, `swap_add(r[0], l[1][0])` under
    `ref r = l[0]`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3852 A named `i1` constant is refused at a `Bool` parameter**

  With `comptime k = True.__mlir_i1__()`, the call `f[k]()` over `f[b: Bool]`
  passes the check and stops in elaboration: "stays open in the instance". The
  pin prints `True`. The same value written at the call,
  `f[True.__mlir_i1__()]()`, runs.
  - The instance is named `Bool($comptime$k$module())`, so `Bool`'s implicit
    constructor wraps the constant's application before that is folded, and
    nothing folds the whole again.
  - Probe: `k` declared at module scope, and in `main`.
  - Probe: `k` as the argument of a struct's `Bool` parameter, and in a `where`.
  - Found while landing R3848 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3131 A closed pack's `values` is no member**

  `comptime L = Q[Int, String, Bool].Ts.values` then
  `TypeList[Trait=AnyType, L].length` fails with "type 'TypeList' has no
  field 'values'". The pin prints `3`.
  - A pack read through `Self` or a binder (`Self.Ts.values`,
    `Ts.values`) is its `TypeList`'s member, and runs.
  - Lever: the member read of a closed application's pack
    (`Checker::infer_member`, `checker/indexing.rs`), which reaches
    `TypeList` as a struct instead of the pack's `type_list_member`
    (`checker/constraints.rs`).
  - It also blocks the module-constant site of R3025's rule that a
    binding over a call takes the call's result type.
  - Probe: `target/probes/R3025/v9b.mojo` (pin `3`).
  - Probe: `target/probes/R3025/v9.mojo`, a module constant over the
    same list.
  - Found while planning R3025 (2026-12-13).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2961 An out-of-range `Tuple` index types as an unresolved
  `Ts[i]` rather than failing `__getitem_param__`'s constraint**

  `var t = (1, 2); print(t[2])` fails at the pin with "constraint failed:
  index is out of bounds", from the `comptime assert` the pin's
  `Tuple.__getitem_param__` now holds. Mojito types the result as the
  projection `Ts[2]` and fails later, at its first use.
  - Probe: `print(t[2])` reports "an element of 'values' with type
    'Ts[2]' does not conform to trait 'Writable'", and `var x = t[2]`
    reports "cannot copy non-Copyable type 'Ts[2]'".
  - Probe: `t[-1]` reports the same with `Ts[idx]`, where the pin
    reports "negative indexing is not supported, use e.g. `x[len(x) -
    1]`".
  - The bundled `stdlib/std/builtin/tuple.mojo` holds both asserts, so
    the lever is that a subscript's call instantiates
    `__getitem_param__[idx]` before its result type is read.
  - Found while landing R2917 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2949 A call concatenating an unpacked pack into a `mut` pack
  checks neither its mutability nor its aliasing**

  Once `mut *args: *Ts` parses (R1303), a call concatenating a read pack
  into it, or one aliasing the same pack twice, would be accepted, where
  the pin rejects both.
  - `take_mut(0, *read_pack)` is "cannot unpack a variadic pack into a
    call that requires a stricter mutability. Expected 'True', got
    'False'" at the pin: upstream's `CallParamInf::checkUnpackedPack`
    compares the packs' `elt_is_mutable`, which
    `Checker::check_unpacked_pack` (`checker/comptime_validation.rs`) does
    not.
  - `zero_pack(*pack, *pack)` and `zero_pack(pack[0], *pack)` inside a
    `mut *pack` body are "aliasing values passed mutably to 'pack'
    argument and passed mutably to 'pack' argument in 'zero_pack' call" at
    the pin: upstream's `ExclusivityChecker::checkArgument` treats an
    unpacked `!lit.ref.pack` segment as a `mut` access to the pack's
    origin. Mojito's `gathered_elements` (`checker/origins/exclusivity.rs`)
    gives an unpacked operand no access at all.
  - Probe: upstream's `fwd_mut` over `bump_all[*Ts: Bumpable](mut *args:
    *Ts)` in `Mojo/test/mojo-integration/variadic_pack_concat.mojo` prints
    `mut ends: Counter(n=11) Counter(n=21)` and `mut pack: Counter(n=2)
    Counter(n=3)` at the pin.
  - The pack the call builds is already mutable for a `mut` collector
    (`concatenates`, `mojito-emit/src/defaults.rs`).
  - Found while landing R2897 (2026-12-07).
  - Depends on R1303.
  - Model: Opus, Not Planned.

- [ ] **R2950 A call cannot unpack a pack that is not a collector
  parameter**

  `show(*first(seven))` over a temporary `VariadicPack` and `var copy =
  args.copy(); show(*copy)` fail with "call spread outside a specialized
  type pack", alone or among other operands, where the pin unpacks any
  `VariadicPack` value.
  - Cause: `Checker::forwarded_pack_operand`
    (`checker/comptime_validation.rs`) takes only an identifier naming a
    collector, and any other spread falls to `infer`'s `ExprKind::Spread`
    arm. Upstream's `emitUnpackedPackSegment` reads any `VariadicPack`
    operand's `_value` ("a temporary can be unpacked").
  - Probe: upstream's `fwd` in
    `Mojo/test/mojo-integration/variadic_pack_concat.mojo` prints
    `temporary: 7 1 a 2.5`, `copy: 1 a 2.5`, and `copy concat: 1 a 2.5 0`
    at the pin.
  - Probe: `count_pack[Int, Int](0, *copy_of_pack(seven))` runs at the
    pin, the temporary's closed list matching the bracket's. Mojito
    rejects every concatenation into a bracket-bound pack, which is right
    only for a collector parameter's open list.
  - Probe: `takes(0, *s)` over a `MyStruct` is "cannot unpack value of
    type 'MyStruct' into a variadic pack argument; expected a
    VariadicPack" at the pin.
  - Probe: `comptime n = count_pack(0, *copy_of_pack(1))` is
    "concatenating variadic packs is not supported in a parameter
    expression" at the pin.
  - The local copy also needs its destruction to elaborate (R2015).
  - Found while landing R2897 (2026-12-07).
  - Depends on R2015.
  - Model: Opus, Planned.

- [ ] **R2952 A `where` clause over a `Bool` binder holds `True == c`
  where upstream holds `c`**

  A Bool leaf's residual is `True == c`, so a declaration's own `where c`
  neither refines a conditional type `A if c else B` in its body nor
  proves another declaration's `where c`, which the pin does.
  - Probe: `def w[c: Bool](arg: Foo if c else Bar) where c: arg.foo()`
    runs at the pin and fails in Mojito with "type 'Foo if c else Bar'
    has no method 'foo'".
  - Probe: `def g[d: Bool](): w[d]()` over `def w[c: Bool]() where c`
    is "needs evidence for 'd'" at the pin and "cannot prove constraint
    'c == true'" in Mojito; the pin accepts `where d == True` as evidence
    for `where d`.
  - The residual comes from `constraint_verdict`'s `Eq` arm
    (`operator::infix`), where upstream folds `x == True` to
    `x` and `x == False` to `not x` for a `Bool` operand.
  - The fold reaches every residual `Eq` over a `Bool`, so it is a
    sites-first change (diagnostics, mangling).
  - Relates to R1718.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2022 A local `comptime` value does not shadow a module type of
  its name in a type annotation**

  Over a module `struct L[n: Int]`, `comptime L = TypeList.of[Trait=AnyType,
  Int, Bool]()` in `main` and `var b: L[1] = True` fail with "expected
  L[1], found Bool", where the pin reads the local and prints `True`.
  - A name resolves through the innermost scope at the pin, so the local
    binding hides the module struct in every position.
  - The builder's application arm (`Checker::type_application_value`,
    `checker/constraints.rs`) asks `applied_type` first and reads the
    name as a compile-time value only when no type has that name, so a
    module type wins over a local value.
  - A member read through the local (`var a: w.E`) already reads it,
    since `Checker::member_base` types the base as an expression
    (`assets/ok/local_comptime_member_base_shadows_type.mojo`).
  - Found while landing R1540 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2459 A `_` hole in a function type's parameter is not concrete**

  `def app(g: def(Span[Int, _]) -> Int)` fails with "'Span[_]' is not
  concrete, use '[]' to bind missing parameters", where the pin accepts
  the signature.
  - A function type's parameter types resolve at annotation depth two
    (`Checker::application_strictness`, `checker/type_resolution.rs`),
    so every hole in them is judged as a nested storage type's.
  - A `Pointer`'s bare `_` origin there is read as an unsafe-any
    provenance, so `def(Pointer[Int, _]) -> Int` already passes.
  - Probe: the `Span` shape above.
  - Probe: `def app(g: def(Pointer[Int, MutAnyOrigin, address_space=_])
    -> Int)` fails with "'Pointer[Int, MutUnsafeAnyOrigin,
    address_space=_]' is not concrete", where the pin accepts it.
  - Found while landing R2410 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1942 A lifted compile-time expression calling a local
  `comptime` closure fails in CTFE, where the pin runs it**

  A local `comptime` binding of a lambda is evaluated again in the
  prologue of each lifted function that reads it, so the lifted function
  calls the closure through a `def(...)` contract's indirect call, which
  VM CTFE does not run; upstream's binding is an alias of the closure
  itself, which the interpreter calls directly.
  - Probe: `comptime f = lambda (x: Int) {} -> Int: x * 2`, then
    `comptime w = f(21)` and `print(w)` in `main` fails with "unsupported
    VM CTFE failed for '$comptime$main$c0': ... callee
    '__trait_dispatch.__call__$ov$Int'"; the run-time `print(f(4))`
    alone prints `8`.
  - Lever: make the binding the closure's alias (the check's
    `denotes`), as a binding of an application already is, so the lifted
    function names the owner's lowered lambda instead of re-binding it.
  - Found while landing R1940 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1115 `where <cond> else "<message>"` is the preferred constraint
  message**

  Problem: `def foo[sc: Int]() where sc > 1 else "scaling factor must be
  greater than 1":` fails to parse ("Unexpected token Else: Expected ':'
  before the function body"), where the pin reads it as the preferred
  spelling of `where (sc > 1, "...")`, which it will deprecate over time.
  - A struct's conditional conformance takes the same tail:
    `Marker where conforms_to(T, Marker) else "Box[T] is a Marker only
    when T is"`.
  - Lever: `where_clause` reads an optional `else STRING` after its
    expression into the (condition, message) pair the tuple form fills.
  - `docs/grammar.md` first, then parser tests and fixtures beside the
    tuple-form ones.
  - Probe: the bundled `MaybeUninit` spells its three conditional
    conformances in the tuple form, where upstream's use `where ... else`.
  - Probe: the bundled `VariadicPack` declares `Copyable where not
    is_owned` without upstream's `else "Cannot copy an owned variadic
    pack."`.
  - Probe: the bundled `VariadicPack.consume_elements` spells upstream's
    `where (Self.is_owned) else "consume_elements may only be called on
    owned variadic packs"` in the tuple form.
  - Found at the 2026-09-21 re-pin and left unfiled; refiled at the
    2026-10-17 re-pin.
  - At `1.3.0.dev2026110105` `@explicit_destroy("<message>")` warns as
    deprecated. Upstream's `Tuple`, `Array`, `List`, `Dict`, and `Set` give
    the message on the conformance instead (`Deinitable where ... else
    "..."`), and it is reported when a value is abandoned for parameters
    that fail the condition. Respell the bundled library's
    `@explicit_destroy` uses the same way once this lands.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3757 A closure over a value whose origin's mutability is a parameter
  does not compile**

  `def go[m: Bool, //, o: Origin[mut=m]](v: Span[Int, o])` declaring `def get()
  {var v} -> Int: return v[0]` stops with "nested def `get`: the check recorded
  no enclosing binders for its closure storage". The pin prints the element.
  - `v: Span[Int, _]`, whose mutability is a binder of its own, fails the same
    way. A concrete mutability (`ImmOrigin`) runs.
  - Cause: the captured type names `m`, and the scope `closure_uses`
    (`crates/mojito-checked/src/closure_uses.rs`) searches holds the
    declaration's argument binders alone (`DeclaredParams::argument_view`),
    which leave out an origin's `mut=` binder.
  - Upstream's `usesFromAbove` finds every parameter the closure names, of any
    kind.
  - Probes: `p/d1.mojo`, `p/d5.mojo`, `p/c6.mojo`, and `q/a1.mojo` in
    `target/probes/r3753`.
  - Found while landing R3753 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3758 A type parameter's default that reads an earlier parameter is not
  bound at the call**

  `show[Int]()` over `def show[A: AnyType, T: AnyType = A]()` fails the
  dialects' verifier: "invalid use of parameter with no declaration `A` of
  `show`". The pin runs it.
  - The call's argument for `T` is the default as declared, still naming `A`.
    Upstream puts the arguments before it into a default.
  - The verifier runs in a debug build. A release build runs a body that does
    not use `T`, and stops in the elaborator on one that does ("unsupported
    unresolved type parameter `A`").
  - Probe: the defaults `List[A]`, and `Ts[0]` over an earlier `*Ts`, fail
    alike.
  - R972 is the like gap for a value parameter's default.
  - The probes are `d4.mojo` to `d7.mojo` in `target/probes/r3753/q`.
  - Found while landing R3753 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3759 A type parameter's default cannot be a member read**

  `def show[T: AnyType = Self.A](self)` in `struct One[A: AnyType]` is rejected
  with "type mismatch for type parameter default: expected a type, found a
  value", where the pin runs it.
  - Cause: `Checker::type_default_from_expr` (`checker/declarations.rs`) reads a
    name, a function type, or an application, and refuses any other expression.
    Upstream reads a default as an expression in a type context, as an
    annotation is read here (`emit_expr_type`).
  - Probe: `T: AnyType = Self.Ts[index]`, over the struct's pack, fails alike.
  - The probes are `q/d1.mojo` and `q/d3.mojo` in `target/probes/r3753`.
  - Found while landing R3753 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2026 A user pack struct's explicit copy initializer rejects
  `P[Int, String](copy=p)`**

  Over `struct P[*Ts: Movable]` declaring `__init__(out self, *, copy:
  Self)` that runs `self = Self(copy.n + 1)`, `P[Int, String](copy=p)` is
  rejected with "type mismatch for argument 'copy' to 'P.__init__':
  expected P[*Ts], found P[(Int, String)]", where the pin prints `4`.
  - The `copy` parameter's `Self` stays at the template's binders where
    the call binds the bracket's list; a struct that binds its pack
    element-wise (`Tuple`) is not affected.
  - Probe: the struct above with `var n: Int`, `def __init__(out self, n:
    Int)`, then `var p = P[Int, String](4)` and the copy.
  - Found while landing R341 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1120 `Tuple[]` in a parameter annotation is not the empty
  tuple's type**

  `def take(var t: Tuple[]):` is rejected with "'t' abandoned without being
  explicitly destroyed", where the pin binds `Tuple[]` to the zero-element
  tuple and runs it.
  - Cause: an empty argument list on a struct whose one parameter is
    variadic leaves the pack unbound, so the parameter's type is the
    auto-parameterized `Tuple[*$Ts_t]` (a type mismatch shows it), whose
    `Deinitable` condition is unproven. Upstream binds the pack to no
    types.
  - Probe: `def take(var t: Tuple[]): pass` called as `take(Tuple())`.
  - Probe: `def take(t: Tuple[]): var x: Int = t` names the type
    `Tuple[*$Ts_t]` instead of `Tuple[]`.
  - A result annotation (`def f() -> Tuple[]:`) and a local's
    (`var u: Tuple[] = Tuple()`) already work.
  - Found at the 2026-10-17 re-pin; restated while landing R2544
    (2026-11-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2096 A module alias of a bare parametric struct does not name
  the struct with its parameters unbound**

  Problem: `comptime A = W` over `struct W[v: Int]` fails with "cannot
  infer type parameter 'v' of 'W' from the arguments", where the pin binds
  `A` to `W` unapplied and prints `3` for `print(A[3]().v)`.
  - Cause: the alias body resolves as a concrete type when the alias
    registers, so a bare parametric struct meets inference with nothing
    to infer from. Upstream's alias holds the unbound `W[_]`, which a use
    applies or rejects.
  - Probe: `def g() -> A` over the alias above, which the pin rejects as
    "'A' is not concrete, use '[]' to bind missing parameters".
  - Found while landing R1857 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2744 A capture-free nested `def` passed as a function value to a
  compile-time call is no application**

  `g[ap(dbl, 4)]()`, over a nested `def dbl` in `main` and `def ap(f:
  def(Int) thin -> Int, x: Int) -> Int`, fails where the pin prints `8`. The
  same call over a module `def` runs, and so does the binder form
  `g[mk[dbl](4)]()` over `def mk[f: def(Int) thin -> Int](x: Int) -> W`.
  - The call compiles the argument `dbl` as a local binding
    (`applied_arguments`' `compiled`), not as its symbol
    (`Checker::nested_callable_symbol`), and fails "cannot use a dynamic
    value in type parameter".
  - Upstream's nested function is a symbol attribute in the parameter
    domain, as a module function is.
  - Probe: `target/probes/R2696/nested.mojo`.
  - Found while landing R2696 (2026-11-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2171 A compile-time call of a nested `def` the check cannot
  name ahead of its body's lift still applies a lifted thunk**

  The check lists a captureless nested `def` for compile-time application
  under the symbol it spells itself (`Checker::list_nested_application`),
  which it can only do where that symbol is decidable while the body is
  checked; elsewhere `first[mk()]()` denotes `$comptime$f$c<k>`, where the
  pin applies the nested function's generator.
  - Probe: a closure nested in a lambda applies a lifted thunk.
  - Probe: a `def` nested in a function over a pack or callable binder
    (`count[*Ts: AnyType]`) applies a lifted thunk: an application
    argument holds no such binder (`NestedScope::symbol`).
  - No output differs.
  - Found while landing R1693 (2026-11-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1688 A run-time call binding a struct-typed value pack from
  literals fails elaboration**

  `var u = StaticTuple[SIMDLength, 4].__init__[7, 2, 5, 0]()` fails
  elaboration with "cannot resolve parameter `*values`", where the pin
  prints `7` for `Int(u[0])`.
  - The `Int` element form runs, and so does the `SIMDLength` pack
    forwarded from a binder (`__init__[*mask]` in `def tup[*mask:
    SIMDLength]`).
  - The literals convert to `SIMDLength` through its `@implicit`
    initializer, and the call's pack keeps those applications, which the
    instance does not fold to values.
  - Probe: `comptime u = StaticTuple[SIMDLength, 4].__init__[7, 2, 5,
    0]()` fails the same way.
  - Probe: `first[StaticTuple[SIMDLength, 2].__init__[4, 1]()]()` over
    `def first[t: StaticTuple[SIMDLength, 2]]()` stops with "not an
    associated comptime expression", where the pin prints `4`. As an
    application's argument the pack must be one parameter expression, and
    no constant tuple holds the `SIMDLength(4)` applications. The `Int` form and the forwarded `[*mask]` apply.
  - Found while planning R1671 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2116 A value bound to a type parameter reports Mojito's own
  wording**

  `var x: List[None] = []`, `show[None]()` over `def show[T: AnyType]()`,
  and `comptime A = List[None]` are rejected with "type mismatch for …
  type argument: expected a type, found a value", where the pin says
  "'List' parameter 'T' has 'AnyType' type, but value has type 'None'"
  (with "invalid call to 'show': " before it for a call).
  - The lever: report a value bound to a type parameter through
    `TypeError::ParamValueType`, with the value's type as `found`, as
    R1511 does for a type bound to a value slot.
  - The fixtures to update are
    `assets/type_error/bracket_none_operand_is_a_value.mojo`,
    `bracket_none_type_annotation_is_a_value.mojo`, and
    `bracket_none_fused_call_is_a_value.mojo`.
  - Found while landing R1512 (2026-11-11).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R972 A generic caller omitting a parameter whose default reads
  an earlier one is rejected**

  `fwd[x]` whose body is `return default_only[x]()`, where
  `default_only[a: Int, b: Int = a]`, fails with "not a compile-time Int
  constant: default for parameter 'b'", where the pin prints `1`.
  - The same call from `main` with a literal argument works, so the
    default is evaluated before `a` is bound to the caller's symbolic `x`.
  - The default should stay a parameter expression over the caller's
    binders, as an explicit `default_only[x, x]()` does.
  - Probe: a struct-typed default over an earlier binder, `h[n: Int, w: W
    = W(n)]` or the converted `w: W = n` (`W`'s `@implicit __init__(Int)`
    storing `value * 2`), fails the same way in `default_argument` for
    `h[4]()`. The pin prints `8`.
  - Add the probe as an `assets/ok` fixture once it runs.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R527 An explicitly specialized generic `def` converts to a plain function type**

  Problem: `apply(ident[Int], 1)` against `cb: def(Int) -> Int` checks, then fails at run time with "'ident' is not callable"; the pin rejects the conversion.
  - The unspecialized `ident` is already rejected with the pin's message.
  - Reject the specialized form at the call argument the same way.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R531 The non-`Deinitable` field rule covers only a `Tuple` over a pack**

  Problem: a struct field of type `Tuple[*Self.Ts]` now needs a pack bound proving `Deinitable`, as at the pin, but a field of any other struct whose `Deinitable` conformance depends on its arguments is not checked.
  - The rule lives in `checker/traits.rs`.
  - Generalize it to the field type's conditional `Deinitable` conformance.
  - Probe: `struct Bag[T: AnyType]` holding `var items: List[Self.T]` is
    accepted, where the pin reports "field 'items' has non-'Deinitable'
    type 'List[T]'".
  - Probe: a closure's storage field is not checked either. `def show()
    {var x}` in `def f[T: ImplicitlyCopyable & Writable](x: T)` is
    accepted, where the pin reports "field 'x' has non-'Deinitable' type
    'T'" at the closure.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R770 A struct parameter expression as a method's bracket argument
  lowers as a run-time read of `self`**

  Problem: in `struct Holder[w: Int]`, `s.scale[Self.w + 1](5)` for a
  method `def scale[n: Int](self, value: Int)` fails MIR verification
  ("compile-time value parameter 'n' has register type Holder, declared
  Int"); the pin runs it.
  - A bare `Self.w` argument runs, and so does `scale_free[Self.w + 1](5)`
    for a free `def`.
  - So the method-call path lowers the compound argument's `Self` as the
    receiver register instead of the struct's parameter value.
  - Found while landing R590 (2026-10-13); HEAD before R590 fails the same
    way.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2172 An `@implicit` conversion default runs its constructor at each
  call; the pin evaluates it once at compile time**

  Problem: `conv(a: Int, l: Loud = 3)`, where `Loud`'s `@implicit __init__`
  prints `init`, prints `init 3` at each `conv(1)`, where the pin prints it
  once while compiling and its binary only destroys the value (`del 3`).
  - `CheckedConst::Construct` records only the constructor and the literal,
    so `Emitter::filled_defaults` can spell no compile-time application:
    a constructor with its own parameters
    (`StringSpan.__init__$ov$StringLiteral$V$value$lit`, the `sep`/`end` of
    every `print`) needs them solved from the literal's type, which the
    checker's `implicit_parameter_application` does.
  - Record the conversion's application in the checked default and have the
    fill materialize it, as an evaluated default's already is.
  - The erasure of an unused one then follows the evaluated default's rule
    (`erase_unpassed_defaults`): kept and destroyed when its destruction runs
    code.
  - Probe: `conv(1)` above prints `del 3`, then `1`, and `init 3` only while
    the program elaborates.
  - Watch elaboration time on a print-heavy fixture with `--timings`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2173 Identical default expressions in two callees are evaluated
  twice at compile time; the pin evaluates them once**

  Problem: `noisy(a: Int, n: Noisy = Noisy())` and `noisy_var(var n: Noisy =
  Noisy())` print `init` twice while the program elaborates, where the pin
  prints it once.
  - An evaluated default is the application of its callee's own lifted
    function (`$default$noisy$n`), so equal expressions in two callees are
    two applications.
  - The pin's default is the expression's own parameter expression
    (`apply @Noisy.__init__()`), uniqued by structure.
  - Record a default that is an application (`Checker::called_application`)
    as that `ParamKey` in a reshaped `CheckedConst`, keeping the lifted
    function only for an expression that must lift; carry it through
    a requirement's declaration (`TraitRequirement::defaults`), the trait
    wrapper default rewrite in the emitter, and package serialization.
  - Probe: the two callees above print `init` once.
  - Depends on R2172.
  - Model: Opus, Not Planned.

- [ ] **R522 Aliasing inside a frozen value is not preserved**

  Two pointer fields into one compile-time allocation freeze as independent copies.
  - `MemRefAttr` retains contents and offsets without allocation
    identity.
  - Preserve an allocation graph when supporting materializable shared storage;
    cyclic memory currently rejects explicitly.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R480 A `comptime if` over an element of a vector-valued binder
  takes the wrong arm**

  Problem: `a5[v: SIMD[DType.int32, 2]]() -> Int32` holding
  `comptime if v[0] > 0: return 7` then `return 9` prints `9` for
  `a5[SIMD[DType.int32, 2](1, 5)]()`, where the pin prints `7`.
  - A plain read of the element (`return v[1]`) is right.
  - `--erased` reports "the erased oracle cannot decide the comptime if
    condition", so the condition is not folded from the binder's value.
  - Found while landing R477 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R508 A body's requested `List` binding cannot be read at compile
  time**

  Problem: `comptime L = mk()` over `def mk() -> List[Int]`, then
  `print(comptime(len(L)))`, prints `3` at the pin and stops in Mojito with
  "vm backend does not support methods on None yet".
  - The binding is a request the elaborator below MIR serves, and the
    compile-time read of it is checked as an ordinary `len` of a value no
    one demanded.
  - A `comptime for` over the same binding works, since its header is the
    demand.
  - Probe: `conformance/probes/requested_list_read_at_compile_time.mojo`.
  - Found while landing R488 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2174 A constrained constant's read has its declared type, where
  the pin types it `__generator_type T where (...)`**

  Problem: a read of `comptime C: Int where (1 < 5, "small") = 1` with no
  expected type is an `Int` in Mojito, so positions that infer a type from
  the read accept it, where the pin rejects them.
  - At the pin the read is a zero-parameter generator carrying the clause.
    It converts to its result only where a position expects that exact
    type (`var x: Int = C`, `h[C]()`, `g(C)`, `C + 1`), and only under a
    proven clause.
  - Mojito proves the clauses at each read
    (`Checker::instantiate_constrained_constant`) but binds the name at its
    declared type: `GeneratorType` carries no `where` clause, and no
    zero-parameter generator converts to its result in a typed position.
  - Probe: `print(C)` prints `1`, where the pin rejects it ("'__generator_type
    Int where True' does not conform to trait 'Writable'").
  - Probe: `var x = C` then `print(x)` prints `1`; the pin rejects the
    `print` the same way.
  - Probe: `C == 1` and `comptime if C == 1:` are `True`, where the pin
    says "'__generator_type Int where True' does not implement the
    '__eq__' method".
  - Probe: `String(C)` builds `"1"`, where the pin reports "no matching
    function in initialization".
  - Probe: `var x: Int = D` over an unannotated `comptime D where (1 < 5,
    "ok") = 1` prints `1`, where the pin rejects converting
    `'__generator_type IntLiteral[1] where True'` to `Int`.
  - Found while landing R509 (2026-11-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R519 A method of an unbound pack other than `__len__` has no
  symbolic rule**

  Problem: `a.__getitem__[0]()` over `*a: *Ts` is rejected with "no symbolic
  rule for an unbound pack or reflected type: method '__getitem__' of an
  unbound pack", where the pin runs it; `a[0]` is accepted.
  - Source validation left such a body without a verdict for a
    per-instantiation check that no longer exists; the one check judges
    every body with its binders symbolic
    (`tests/checker_test.rs::a_pack_body_without_a_symbolic_rule_is_rejected`).
  - The lever is a rule for the explicit dunder spelling beside the
    subscript's (`Checker::pack_element_type`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2200 `variadic_ptrremove_map` of a list still a parameter has no
  residual node**

  `#kgen.param.expr<variadic_ptrremove_map, L>` folds only over a known
  list of `!kgen.pointer` types or the tabulation `variadic_ptr_map`
  builds (`list::pointer_remove`), and is an error over any other open list,
  where KGEN keeps the expression and folds it once the list is bound.
  - Probe: `struct Q[*Ts: AnyType]` declaring `comptime R =
    __mlir_attr[`#kgen.param.expr<variadic_ptrremove_map, `,
    rebind[_MLIR.KGENParamListType[__mlir_type.`!kgen.type`]](
    Self.Ts.values), `>: `, _MLIR.KGENParamListType[...]]` fails ("expects
    a list of `!kgen.pointer` types, found Ts"); the pin compiles it.
  - Lever: a residual node (as `ParamListSizeAttr` is for a length) that
    `replace`/the elaborator fold through
    `list_pointer_remove` once the list closes, reporting the error there
    for a bound non-pointer element.
  - Found while landing R1922 (2026-11-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R472 A plain `def`'s `comptime for` element read through a `String`
  field materializes the whole element**

  Problem: `comptime for e in [Q(1, In(2), 1.5, "x")]:` then `print(e.s)`
  in `main` builds and destroys a `Q`, printing `del In 2 / del Q 1`, where
  the pin reads the field alone.
  - The AST unroller substitutes the element's construction for `e`, and
    folds a field chain to its leaf only when the leaf's literal has the
    field's type (`comptime/rewrite.rs::materializes_at_its_type`).
  - A `String`, float, `UInt`, or tuple leaf would materialize as a literal
    of another type, so `e.s` keeps reading the whole element.
  - An `Int`, `Bool`, `DType`, vector, or struct leaf folds (`e.a`,
    `e.i.v`, `show(e.i)`).
  - Found while landing R467 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R940 An `@inline` level that is not a spelled member is rejected**

  Problem: `comptime L = InlineLevel.never` then `@inline(L)` is rejected
  as unsupported, where the pin reads the operand as any compile-time
  `InlineLevel` value and runs the program.
  - Mojito reads only `.member` and `InlineLevel.member`
    (`InlineLevel::of`), since its prelude has no `InlineLevel` struct.
  - Add upstream's prelude `InlineLevel` to the bundled std and check the
    operand as a compile-time `InlineLevel` value, folding a closed one
    to the declaration's level.
  - `@inline(1)` should then fail with the pin's "cannot implicitly
    convert 'IntLiteral[1]' value to 'InlineLevel'".
  - Found while landing R913 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R941 An `@inline` level given by a parameter is rejected**

  Problem: `@inline(Self.policy)` on a method of
  `struct S[policy: InlineLevel]` is rejected, where the pin decides the
  level per instance and runs the program.
  - The declaration's `InlineLevel` holds only a closed level; it needs a
    parameter-expression form that the package carries.
  - The elaborator then decides each instance's level, and
    `inline-parametric` treats an undecided level as `automatic`.
  - Found while landing R913 (2026-10-14).
  - Depends on R940.
  - Model: Opus, Not Planned.

- [ ] **R289 An explicit type argument before an inferred pack binds the
  pack empty**

  Problem: `has[Int](7, "x", False)` against `def has[T: AnyType, *Us:
  Writable](*extra: *Us)` fails with "'has$mono$TInt$T$pack$' expects 0
  argument(s), got 3", while the pin prints the body's result.
  - The instance key names `T` and an empty pack: the explicit argument
    fills `T`, and the pack the call's arguments imply is never solved.
  - With `T` inferred from an argument (`has(1, 7, "x")`) the call runs.
  - Found while landing R62 (2026-10-04).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R502 A parametric `comptime` alias in a function body is rejected**

  Problem: `comptime A[k: Int] = k + 1` inside a `def`, read as `A[10]`,
  fails with "a generic comptime alias must be declared at module scope",
  where the pin prints `11`.
  - The same alias at module scope runs.
  - Probe: `conformance/probes/local_generic_comptime_alias.mojo`.
  - Found while landing R310 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1478 A type comparison read as a value over a pack element at a
  `comptime for` index is not folded per iteration**

  `comptime for i in range(len(Ts)):` with `print(Ts[i] == Int)` or
  `comptime b = Ts[i] == Int` in `def h[*Ts: ...]` stops with "keeps the
  parameter constant `Int == Ts[...paramfor_next_value...($iter)]` in
  elaborated MIR", where the pin prints `True` and `False` for `h[Int,
  Bool]()`.
  - `comptime if Ts[i] == Int:` in the same loop runs: mono decides the
    condition's constraint form, but leaves the value form's `Const::Param`
    over the loop's iteration value open.
  - Probe: through a local alias, `comptime E = Ts[i]` then `print(E ==
    Int)`, fails the same way.
  - Found while landing R1380 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R402 A plain `def`'s `comptime for` over struct elements built by a
  call is rejected**

  Problem: `comptime for p in [mk(3), P(1)]:` in a non-generic `def` fails
  with "VM CTFE failed for 'mk': ... 'comptime for' over elements of type
  'P' in a generic body", where the pin prints each element.
  - The CTFE program for `mk(3)` still holds the enclosing loop, not yet
    unrolled, and its check rejects a loop variable that is no binder
    (`check_comptime_for`, `checker/comptime_validation.rs`).
  - The same loop in a generic `def` runs, on a clone.
  - Probe: `[mk(3), P(1)]` over `@fieldwise_init struct P` with
    `def mk(n: Int) -> P`.
  - Found while landing R363 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R444 A reflected field type over a closed subject in a plain `def`
  cannot be constructed**

  Problem: `comptime types = reflect[Holder].field_types()` in `main`, then
  `types[i]()` or `FT()` under `comptime if conforms_to(types[i],
  Defaultable & ...)` inside `comptime for i in
  range(reflect[Holder].field_count())`, fails with "type
  'type_sequence[Int, Float64][i]' does not conform to trait
  'Defaultable'", where the pin prints each field's default.
  - Source validation types the element of the closed list as a selection
    (`ParamListGetAttr`), and `Checker::opaque_element`
    (`checker/comptime_validation.rs`) gives the arm's proof only to a pack
    element or a reflection over a parameter.
  - Past that, the AST unroller left `types[0]()` naming a dropped
    `comptime` binding ("Undefined variable 'types'"). R319's alias shape of
    that loss now runs, so re-probe this once the proof passes.
  - The same loop in a generic `def` runs, served by its template.
  - Found while landing R364 (2026-10-07).
  - Depends on R319, which loses a local alias at a call in an unrolled
    body.
  - Model: Opus, Not Planned.

- [ ] **R380 Two local `comptime` bindings of one display are different
  values in a type**

  Problem: `comptime L = [n, n * 2]` and `comptime M = [n, n * 2]`, then
  `var a: SIMD[DType.int32, L[0]] = SIMD[DType.int32, M[0]](1)`, in `def
  f[n: Int]()` is rejected with "type mismatch for variable 'a'", where the
  pin runs it.
  - The check denotes each binding by the application of its own lifted
    function, named by the binding (`record_display_binding`,
    `checker/comptime_validation.rs`), so `L[0]` and `M[0]` are two
    expressions.
  - The pin identifies the two reads by structure. It still tells `L[0]`
    from `n`, which `assets/type_error/comptime_display_element_identity.mojo`
    pins for `L[0] * 2` against `L[1]`.
  - The lever: bind each local list display binding as its literal
    constructor's application (`Checker::display_application`), which
    identifies by structure, as `comptime_value_expression` already does
    for a tuple display.
  - Probe: `comptime vals = [n, n * 2]` and `comptime other = [n, n *
    2]`, then `var a: SIMD[DType.int32, h(vals[0])] = SIMD[DType.int32,
    h(other[0])](1)`, is rejected the same way through a lifted
    application (`$comptime$f$c0(n)[0]` against `$comptime$f$c1(n)[0]`).
  - Probe: `comptime L = [1, 2, 3]` then `f[L]()` in `main`, over `def
    f[c: Span[Int, _]]()` whose body is `comptime for i in range(len(c)):
    print(c[i])`, fails with "not a compile-time Int constant: L", where
    the pin prints `1 2 3`; `f[[1, 2, 3]]()` runs (found while landing
    R1712, 2026-10-30).
  - Probe: `comptime n = len(L)` over `comptime L = [1, 2, k]` prints `3`
    through a checker query on the binding's sequence (the `len` arm of
    `Checker::display_read`, `checker/constraints.rs`), where the pin
    applies the library `len` to the `List` value; binding the display as
    its constructor's application makes it that application (found while
    landing R1284, 2026-11-09).
  - Found while landing a display binding read in a type or a parameter
    argument (2026-10-06).
  - Depends on R1529.
  - Model: Opus, Not Planned.

- [ ] **R1970 A run-time call of a builtin over compile-time operands stays a
  call when its value is a literal**

  `print((12).__neg__())` calls the instance, where the pin's parser folds the call
  to the constant. Both print `-12`.
  - `Checker::record_folded_builtin_call` (`checker/builtin_fold.rs`) leaves out a
    value of a numeric literal type, since the emitter does not materialize a
    literal-typed parameter value recorded at a call.
  - Upstream materializes the folded literal where the call is used.
  - Done when the exception is gone and no program's output changes.
  - Found while landing R1855 (2026-11-06). The rest of the entry, a local
    `comptime` binding of such a call, runs since.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1716 A spread of a `ParameterList` value binds only a literal
  construction**

  `_ParameterListIter[*pl](0)` over `comptime pl =
  ParameterList[vs.values]()` in `def f[*vs: Int]()` fails with "cannot
  infer type parameter 'type'", where the pin runs it.
  - `Checker::parameter_list_spread` (`checker/comptime_validation.rs`)
    binds a variadic value parameter only from a spelled
    `*ParameterList[...]()` construction, not from any compile-time value
    whose type is a `ParameterList` application.
  - Upstream's spread reads the operand's type: the list is the
    application's `values` argument, wherever the value comes from.
  - Found while landing R333 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1149 A raw parameter list has no runtime form**

  Problem: `var x = vs.values` is rejected ("a raw parameter list
  ('KGENParamList[Int]') read at run time is not supported"), where the pin
  materializes the list as a value of type `KGENParamList[Int]`.
  - `ParamListType` has no layout, no VM value, and no native
    representation; the checker rejects every runtime read
    (`comptime_validation::raw_list_runtime_read`), and `ensure-no-parameters`
    rejects a value, slot, or signature that holds one.
  - Probes: a `comptime raw = vs.values` then `var x = raw`, and a runtime
    read of a `raw: _MLIR.KGENParamListType[t]` parameter.
  - Found while landing R807 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1638 A run-time call or read of a `!kgen.deferred` value is
  rejected by the checker, where the pin runs what its pipeline folds away**

  `_ = attr()` in `main`, over `def attr() -> __mlir_type.`!kgen.deferred``,
  stops with "failed to convert call result type: … only a compile-time
  position may call", where the pin prints `ran`.
  - The pin rejects `!kgen.deferred` only in LLVM lowering, on a function
    or call that survives inlining and DCE. Mojito already makes that
    rejection in `check-llvm-translation` (R1630), so the
    checker's two rules are a subset restriction on top of it.
  - Lever: delete `kgen_deferred_runtime_read`,
    `kgen_deferred_runtime_call`, and `deferred_result_bodies` (the
    checker), and make `!kgen.deferred` a
    `trivially_register_passable_leaf` (`mojito-checked/src/ast_type.rs`) so
    `mem-2-reg` promotes `_ = attr()`'s slot.
  - A 2026-10-29 prototype of that lever ran the first four probes and
    rejected the sixth as the pin does.
  - Probe: `_ = attr()` and `var a = attr()` in `main`, which print `ran`
    at the pin.
  - Probe: `_ = pick(n > 5)` over a run-time `n`, where `pick(b: Bool)`
    branches between two attributes, which prints `ran` at the pin.
  - Probe: `var a = __mlir_attr.`#pop.fmf<none>`` in `main`, which prints
    `ran` at the pin.
  - Probe: `print(take(__mlir_attr.`#pop.fmf<none>`))` over `def take(a:
    __mlir_type.`!kgen.deferred`) -> Int: return 7`, with and without
    `@no_inline`, which prints `7` at the pin. The prototype left a dead
    `const` of the attribute (and its drop) in `main`, which `canonicalize`
    does not erase and the pin's DCE does.
  - Probe: `var a = pick(n > 5)` where `pick` also prints, then
    `print(take(a))`: the pin rejects it with "failed to convert func
    signature", since the printing callee survives.
  - Probe: a local `comptime t = __mlir_attr[`#kgen.target<…>` :
    !kgen.target]` in `main`, read as `stdlib_plugin[t]()`, stops with
    "failed to legalize operation defining %r0 of type
    `__mlir_type.`!kgen.target``", where the pin prints the target's
    plugin name: the binding leaves a dead `!kgen.target` constant in
    `main`, as the deferred values above do. A module `comptime t` runs.
  - `assets/type_error/mlir_deferred_runtime_call.mojo` stays rejected, then
    by translation legality ("failed to convert call result type").
  - Update `docs/features.md`'s `__mlir_op` row, whose run-time-call and
    "run-time attribute local" clauses this entry retires.
  - Found while planning R1630 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2621 A `#interp.pointer<N>` attribute is outside the
  `__mlir_attr` subset, so upstream's `_Null` cannot be ported**

  `__mlir_attr[`#interp.pointer<0> : `, Self._mlir_type]` over a
  `!kgen.pointer<T>` type is rejected as "outside the subset", where the
  pin folds it to the pointer constant at that address.
  - Upstream's `_Null[type, address_space]` (`std/memory/pointer.mojo`)
    builds its null address this way, and `Pointer`'s `write_niche` and
    `isa_niche` (`UnsafeSingleNicheable`) view a `MaybeUninit[Self]` as a
    `_Null`. The bundled `pointer.mojo` omits all three.
  - Probe: `struct N[T: AnyType]` holding `var a: __mlir_type[`!kgen.pointer<`,
    Self.T, `>`]`, initialized by `self.a = __mlir_attr[`#interp.pointer<0>
    : `, ...]`, then `print(Int(mlir_value=__mlir_op.`pop.pointer_to_index`(
    N[Int]().a)))`, which prints `0` at the pin.
  - The view itself runs on both backends since R2607, over a `_Null`
    stand-in holding a non-zero address.
  - Found while landing R2607 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2038 Calling a function value whose variadic type pack is unbound
  stops with an internal error, where the pin rejects the call**

  `var g = f[3]` over `def f[n: Int, *Ts: AnyType](*args: *Ts) -> Int`,
  then `g(1, 2)`, stops with "MIR function 'main' variable slot 0 names
  parameter `*Ts` of `f` that no enclosing declaration binds".
  - The pin binds the unbound pack empty when it reads `f[3]` as a value,
    then rejects the call: "invalid indirect call: expected 0 elements in
    variadic pack, got 2 argument values".
  - Mojito keeps the pack open in the value's type, and MIR's checked
    handoff validation catches it.
  - Probe: the same over `llvm_intrinsic["llvm.fma", T,
    has_side_effect=False]` read as a value.
  - Probe: a pack the brackets do bind stays open in the value's type too:
    `var f = n[Int, String]` over `def n[*Ts: Writable](*args: *Ts) ->
    Int`, then `f(1, "b")`, stops with the same message, where the pin
    prints `2`.
  - Probe: `var f = n[*Ts]` in a function over `*args: *Ts`, then
    `f(*args)`, is rejected by the check ("a call spreading the unbound
    pack among its arguments"), where the pin prints `2`.
  - Probe: `comptime S = show[Int, String]`, then `S(1, String("b"))`
    (`pack_direct.mojo` in `/home/bpr/claude/probes/r3474/fx`).
  - Found while landing R1521 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1193 A member read on a struct applied to a forwarded pack names
  the struct's own pack**

  Problem: `S[*Ts].n` and `TypeList[S[*Ts]._types].length` in `def f[*Ts:
  AnyType]` stop with "parameter constant names parameter `Ts` of `S` that
  no enclosing declaration binds", where the pin prints `3`.
  - `struct_member_at`'s `bind_declared` (`checker/constraints.rs`) binds a
    forwarded pack slot (`PayloadTyArg::Ty(pack)`) as a type, never as the
    `Self.Ts` list the member reads, so the member keeps `S`'s binder.
  - `S[Int, Bool, Int].n` runs.
  - Probe: `struct S[*Ts: AnyType]` with `comptime n =
    TypeList[Self.Ts.values].length`, read as `S[*Ts].n` in `f` and called
    `f[Int, Bool, Int]()`.
  - Found while landing R1184 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1473 A member read through a construction that takes arguments is
  rejected**

  Problem: `g[S(3).n]()` over `comptime n = 7` in a `@fieldwise_init struct
  S` fails with "a compile-time construction takes no arguments", where the
  pin prints `7`.
  - `member_type_operand` reads a member through a construction on the
    type `compile_time_value_type` (`checker/type_resolution.rs`) gives it.
  - That function accepts only a construction with no arguments, since a
    type subscript needs the value itself.
  - Upstream types the construction as a call and reads the member on its
    result type, without evaluating it.
  - The lever: a member read types the construction through call inference
    in the compile-time position.
  - Probe: a struct member's body, `comptime m = S(3).n`, fails the same
    way.
  - Probe: a type member read the same way, `comptime Cur2 = U(4).plugin`
    over `comptime plugin: Hooks = DefHooks[Self(3)]` in a `@fieldwise_init
    struct U`, fails the same way, where the pin reads `Cur2.lowers` as
    `True`.
  - Found while landing R1386 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2170 A trait `comptime` default that reads `Self` is not checked
  at the trait**

  Problem: `comptime K: Int = Self.A > 0` beside `comptime A: Int` in a
  trait no struct conforms to is accepted, where the pin rejects the trait
  with "cannot implicitly convert 'Bool' value to 'Int'".
  - `check_requirement_default` (`checker/constraints.rs`) checks a
    default at the trait only when it evaluates there.
  - A default reading `Self` evaluates only at a conformer, through
    `check_struct_member`, which rejects it there.
  - Upstream types the default with `Self` as the trait's archetype, whose
    members are the requirements' declared types.
  - The lever: type the default's body over `trait_self_comptime`'s
    requirements rather than evaluating it.
  - Found while landing R1195 (2026-11-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1197 The elaborator cannot decide a pack's `all` or `any` through
  a predicate alias**

  Problem: `comptime if TypeList[Ts.values]().all[IsSmall]():` over
  `comptime IsSmall[T: AnyType] = IsTriviallyCopyable[T]` stops with
  "unsupported comptime if condition `PackPredicate { .. predicate:
  Alias("IsSmall") .. }` the instance does not decide", where the pin
  prints `1 0` for `f[Int, Bool](), f[Int, String]()`.
  - An alias's body does not reach MIR, so `native::mono` has no
    per-element proposition to evaluate.
  - A member clause `where TypeList[Self.Ts.values]().all[IsSmall]()`
    stays undecided the same way, and the checker's verdict at the call
    stands (`docs/notes/generator-contract.md`).
  - The builtin `IsTrivially*` predicates are decided.
  - Found while landing R1184 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1490 A pack named in a parameter's type through its `.values`
  is neither inferred nor substituted**

  `def show[*Us: Movable](l: TypeList[Trait=Movable, Us.values]) -> Int`
  binds `Us` only from closed bracket arguments, where the pin also infers
  it from the argument's type and substitutes an explicit spread.
  - Probe: `show(Ts)` in `def go[*Ts: Movable]` reports "expected
    TypeList[Movable, ()], found TypeList[Movable, Ts]": unifying the
    argument's raw list with `Us.values` binds nothing. The pin prints
    `2` for `go[Int, Bool]()`.
  - Probe: `show[*Ts](TypeList[Ts.values]())` there reports "expected
    TypeList[Movable, Us], found TypeList[Movable, Ts]": the spread binds
    `Us` but does not reach the `Us.values` inside the parameter's type.
    The pin prints `2`.
  - Probe: `count(p)` over `def count[*Ts: ...](p: Pair[*Ts])`, where `Pair` is a
    user struct over a pack, reports "expected Pair[()], found Pair[(Int,
    Bool)]", where the pin prints `2` (`target/probes/r3753/p/k1c.mojo`). The
    same over `Tuple[*Ts]` runs.
  - `show[Int, Bool](TypeList.of[Trait=Movable, Int, Bool]())` runs.
  - Found while landing R1169 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1174 A parameter typed by an imported package struct's
  `!kgen.type` alias is a value parameter**

  Problem: `def k[T: _MLIR.KGENTypeType]()` in a user module stops with
  "type mismatch for value parameter 'T': expected a value, found a type",
  where the pin binds `k[Int]()` and `k[_MLIR.KGENTypeType]()` and prints
  `2` for each.
  - `fold_kgen_type_parameters` (`comptime/synth.rs`) makes a
    `!kgen.type`-typed parameter a `__TypeOfAllTypes` type binder before
    any phase classifies it, but sees only the program's own structs'
    member aliases.
  - `prepare_importing` reads an installed package's module constants
    (`InstalledInterfaces::elaborated`) and no package struct's members, so
    the bundled `_MLIR`'s alias is folded only in the library's own build.
  - Probe: `conformance/probes/kgen_type_imported_member_alias.mojo`.
  - Probe: a `!kgen.string` member alias of an imported package's struct
    (`s: M.KS`), which the same fold spells as a value binder only for the
    program's own structs.
  - Found while landing R1150 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1176 An infer-only trait parameter is not inferred from the types
  it bounds**

  Problem: `g[Int, Bool, String]()` over `def g[Tr: type_of(AnyType), //,
  *Ts: Tr]() -> Int` prints `3` at the pin and stops with "cannot infer type
  parameter 'Tr' of 'g' from the arguments", as do `S[Int, Bool]` over
  `struct S[Tr: type_of(AnyType), //, *Ts: Tr]` and `f(3)` over `def f[Tr:
  type_of(AnyType), //, T: Tr](x: T)`.
  - Probe: `show(3)` over `def show[Tr: type_of(Writable)](t: Some[Tr])`
    prints `3` at the pin; the existential's argument infers `Tr` as a
    declared binder's would.
  - The pin infers `Tr` as the join of the arguments' metatypes: one
    argument gives its own struct metatype (`AnyStruct[Int]`, or
    `AnyStruct[IntLiteral[3]]` from `f(3)`), several give the traits every
    one conforms to, and none fails to infer.
  - Mojito has no trait value for a struct metatype (upstream's
    `StructMetaType` converting to `AnyTrait`, `ExprConversions.cpp`), and
    no conformance join over the known traits.
  - Probe: `comptime T = type_of(Int)` runs at the pin (`AnyStruct[Int]`).
  - Probe: a struct metatype as a bound. `def m[T: type_of(Int)]() -> Int`
    called as `m[Int]()` reports "'type_of' of a type is not supported
    yet", and `def m[other_type: type_of(W[o=_])](self)` over `struct
    W[o: Origin]`, called as `w.m[W[origin_of(x)]]()`, reports "no
    overload matches"; the pin prints `3` for each. The bundled
    `Pointer.__merge_with__` needs the second (R1962).
  - Probe: `_ = type_of(1)` runs at the pin and stops with "Undefined
    variable 'type_of'": a struct read as an expression is its
    `AnyStruct` metatype (`_ = Int`, `_ = List[Int]` run), but `type_of`
    read as a run-time expression is no type operand.
  - Probe: `count[MkList]()` over `def count[G: __generator_type[T:
    Copyable] Defaultable]()` and `comptime MkList[T: Copyable] = List[T]`
    binds at the pin, which types `MkList` read unapplied as
    `__generator_type[T: Copyable] AnyStruct[List[T]]`. Mojito types it
    with an `AnyType` result and rejects the binding. The body's
    `G[Int]()` already checks as the construction.
  - Probe: `width[MkList]()` over `def width[G: __generator_type[T:
    Copyable] Copyable & Defaultable]() -> Int` returning
    `size_of[G[Int]]()` binds at the pin, where Mojito rejects the
    `AnyType`-result generator the same way.
    Mojito says "'type_of' of a type is not supported yet"
    (`Checker::type_of_operand`, `checker/constraints.rs`).
  - Upstream's stdlib relies on it in `TypeList.of[...]` without `Trait=`
    (`std/builtin/bool.mojo`, `std/collections/optional.mojo`).
  - Probe: `TypeList.of[Bool, Int]()[1]` as a local annotation stops with
    "cannot infer type parameter 'Trait' of 'TypeList[Trait, values].of'",
    where the pin prints the value; the alias's `Trait` is this binder, and
    the pin's diagnostic for `TypeList.of[Int]().all[P]()` names the solved
    `AnyStruct[Int]`.
  - Probes: `var w: W[AnyType] = g[Int]()` over `-> W[Tr]` reports
    "cannot implicitly convert 'W[AnyStruct[Int]]' value to 'W[AnyType]'"
    at the pin, `g[Int, Bool]()` reports `W[Boolable & Comparable &
    ...]`, and `g[]()` "failed to infer parameter 'Tr'".
  - A body's use of `T: Tr` against a bound `Tr` does not imply (`need[Ts[0]]()`
    over `Tr: type_of(AnyType)`) names the trait parameter at the pin ("has
    'Copyable' type, but value has type 'Tr'") and the element in Mojito.
  - Probe: `inferred_applied[GTG, Generator]()` in
    `assets/ok/generator_type_trait_binders.mojo` solves its infer-only `T`
    from `Generator`'s result as `AnyType`, where the pin's is
    `AnyStruct[Int]`.
  - Found while landing R1167 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1695 A value binder typed by a trait parameter is not inferred,
  aliased, or read through**

  `C[default]` over `struct C[Trait: type_of(AnyType), //, D: Trait]`,
  where `default: Trait` is itself such a binder, stops with "cannot infer
  type parameter 'Trait' of 'C'", where the pin solves `Trait` as the
  binder's own trait parameter.
  - Unlike R1176, the argument is a binder whose declared type is the
    trait parameter, not a struct's metatype, so no conformance join is
    needed.
  - Probe: `comptime first[Trait: type_of(AnyType), *, default: Trait] =
    default`, then `StaticString(first[StdP, default=DefP].name)`, stops
    with "Undefined variable 'first'", where the pin prints `default`.
  - Probe: `first[DefP].HookFor[2]` over `comptime first[default: StdP] =
    default` reports "type 'DefP' has no field 'HookFor'".
  - Probe: `comptime X: StdP = first[StdP, DefP]` reports "unknown type
    'StdP'".
  - Probe: `conforms_to(X, Self.Trait)` over such a binder, which
    `TargetPluginSelector._find` reads (R1694).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1696 A `TypeList` member read in a struct member or a module
  alias fails**

  `comptime n = Self.L.length` over `comptime L = TypeList.of[Trait=AnyType,
  Self.D]()` in `struct C[D: StdP]` stops with "not an associated comptime
  expression", where the pin prints `1` for `C[DefP].n`.
  - The same reads in a local `comptime` work.
  - Probe: `Int(mlir_value=Self.L._raw_length)` over the same list.
  - Probe: `Self.L.length` over `comptime L = TypeList.of[Trait=AnyType,
    Self.D, Int]` (the application, unconstructed) reports "unsupported
    associated comptime member access".
  - Probe: a module `comptime T0 = L._get_type_at_index[__mlir_attr.`0 :
    index`]` over `comptime L = TypeList.of[Trait=AnyType, DefP]`, then
    `L.length`, reports "expected a value, found Type".
  - `TargetPluginSelector.selected` and `_find` read `Self.Plugins`'s
    `_raw_length` and `_get_type_at_index` this way (R1694).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1700 A conditional expression over types is rejected**

  `comptime pick[b: Bool]: StdP = DefP if b else DefP` stops with "expected
  a value, found Type", where the pin binds the selected type
  (`StaticString(pick[True].name)` prints `default`).
  - The checker types `a if c else b` as a value expression only, so a
    type operand in either arm is rejected.
  - `TargetPluginSelector.selected` is this shape (R1694).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1697 `#kgen.param.expr<add>` over `index` is outside the subset**

  `find[__mlir_attr[`#kgen.param.expr<add,`, idx, `, 1 : index> : index`]]()`
  stops with "the attribute … is outside the subset", where the pin
  recurses through the parameter.
  - Lever: an `mlir_bracket_attribute` arm building the existing index
    addition `ParamOp`.
  - Probe: a `find[idx: __mlir_type.index]` that returns `idx` once
    `_index_lt[1, idx]()` holds and otherwise recurses on the sum, read as
    `comptime i = find[__mlir_attr.`0 : index`]()`, which the pin prints
    as `2`.
  - `PluginSelector._find` and `TargetPluginSelector._find` recurse this
    way (R1694).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1177 A struct's trait parameter does not bound a method's type
  parameter**

  Problem: `def m[T: Self.Tr](self)` in `struct S[Tr: type_of(AnyType)]`
  runs `S[Copyable]().m[Int]()` at the pin and stops with "type 'S[Tr]' has
  no associated type 'Tr'".
  - The parser reads a `Self.X` bound as a value parameter typed by
    `Self.X`, and the checker's trait-parameter bound
    (`DeclExtra::Type`'s `trait_param`) names only a sibling of the same list.
  - The use-site check already closes such a binder at the receiver's
    struct argument (`Checker::method_decls_at_receiver`), as the
    `Some[Self.Tr]` binder needs; only the declaration is missing.
  - Found while landing R1167 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2145 A `comptime` trait constant is not a conformance-list entry**

  Problem: `struct S(MyTr)` over `comptime MyTr = Copyable & Movable` stops
  with "unknown trait 'MyTr' in a type-parameter bound", where the pin
  conforms `S` to every trait the constant binds.
  - The check stores a struct's conformance list as the names it spells
    (`StructInfo.conforms`, from `declaration.conforms` in
    `Checker::check_struct_shell`), and the conformance checks
    (`check_struct_conformances`, `copyable_witness_table`, the
    `Deinitable` test), `CheckedProgram`'s declaration metadata, and the
    package interface each read those names.
  - Upstream evaluates each list entry to its trait value, so a constant
    contributes its traits.
  - The lever: expand a trait constant (`Checker::trait_constant`) where the
    shell records the list, and read the expanded list everywhere the AST's
    list is read today, the conditional-conformance list beside it included.
  - Probe: `comptime MyTr = Copyable & Movable`, `struct S(MyTr)` with an
    `Int` field, then `print(conforms_to(S, MyTr))` prints `True` at the pin.
  - Probe: `trait Show`, `comptime S = Show & Copyable`, `struct P(S)`
    implementing `show`, then `k(P(7))` over `k[T: S]` prints `7`.
  - Probe: a trait's refinement list reads the same entries:
    `comptime AB = A & B`, `trait C(AB)`, `struct S(C)`, then
    `need_b(S(1))` over `need_b[T: B]` prints at the pin.
  - Found while landing R1171 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2558 Binding a trait-valued binder drops the closed traits composed beside it**

  `g[Writable](NC(1))` over `def g[Tr: type_of(AnyType), T: Tr &
  Copyable](t: T)` runs, though `NC` is no `Copyable`; the pin rejects it
  ("argument type 'NC' does not conform to trait 'Copyable'").
  - A binder bounded by `Tr & Copyable` keeps one bound set, Tr's declared
    traits merged with `Copyable`, beside `trait_param` naming `Tr`.
  - The dialects' replacement (`mojito-dialect/src/kgen/parameter_replacer.rs`)
    replaces that whole set with the trait `Tr` receives, so the closed member
    is lost: it cannot tell which bounds were Tr's.
  - Upstream's bound is the symbolic trait value `Tr & Copyable` itself,
    which substitution folds to `Writable & Copyable`.
  - Probe: the call above.
  - Probe: `def show[Tr: type_of(Writable)](t: Some[Tr & Copyable])`,
    called as `show[Writable](3)`, prints `3` at the pin and is "unknown
    type 'Some'": `Checker::existential_type` takes a lone trait-valued
    binder only, since an existential bounded by the composition would
    lose `Copyable` the same way.
  - Found while landing R2554 (2026-11-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1649 A partially bound alias whose open parameter's name its bound
  arguments read is rejected**

  Problem: `comptime X = W[n, _]` over `struct W[m: Int, n: Int]` and a
  module `comptime n = 3` is rejected with "the unbound parameter 'n' of
  'W' shares its name with a name its bound arguments read", where the pin
  binds `X[4]` to `W[3, 4]`.
  - `Checker::partially_bound_generator` (`checker/constraints.rs`) spells
    the partial application as a generator alias whose binders are the
    struct's open parameters, by name, so a binder would shadow the module
    name the bound argument reads.
  - Upstream binds the open slots on the type itself, never in the alias
    body's scope: a struct type with open slots that an application fills.
  - The generator clones the struct's `StructInfo::source_params` into
    its own binders, the last reader keeping that syntax field alive;
    binding the open slots from the checked `DeclaredParam`s retires it, and
    the field goes.
  - Found while landing R296 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2146 A compile-time application through a generator binder that
  yields a struct value is not materialized**

  `len(materialize[G[Int]]())` inside `def f[G: __generator_type[T:
  Copyable] List[T]]()`, called as `f[MkList]()` over `comptime MkList[T:
  Copyable] = List[T]()`, stops in elaboration with "keeps the parameter
  constant `G[Int]`", where the pin prints `0`.
  - The same application folds where a compile-time consumer reads it:
    `comptime n = len(G[Int])` runs, and so does a scalar result
    (`materialize[G[Int]]()` over a generator of `Int`).
  - A known alias's application (`materialize[MkList[Int]]()`) is lifted
    by the check to a thunk the instance calls; through a binder the check
    lifts nothing, and `Specializer`'s parameter-constant folding
    (`mono/specializer.rs`) has no constant for a struct value.
  - Upstream's elaborator runs the generator's body in the interpreter and
    materializes the struct value it yields.
  - Probe: `return g[3].x` in `def use[g: __generator_type[n: Int] S]()`,
    called as `use[make]()` over `comptime make[n: Int]: S = S(n)`, stops
    with "keeps the parameter constant `g[3].x`", where the pin prints `3`
    (found while landing R2536).
  - Found while landing R1704 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3851 A local `comptime` bound to a module constant that is a
  function cannot be called at run time**

  With `comptime h = sq` at module scope, `comptime l = h` and `l(5)` in
  `main` stop with "call.undeclared is not emitted yet", where the pin
  prints `25`.
  - Probe: the same through a specialization, `comptime g = tw[4]` at module
    scope and `comptime m = g` in `main`.
  - Probe: the same through a selection, `comptime c = h if True else g`.
  - `comptime l = sq` in `main` works, and so does a call of `h` itself.
  - Lever: `Checker::folded_function_callee` (`checker/constraints.rs`) names
    the function a call through a constant calls.
  - Found while planning R3850 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2153 A struct's `comptime` member holding a function is no value
  of its function type**

  `comptime f = four` (or `= twice[3]`) in `struct S`, then `S.f()`,
  reports "'S' value has no attribute 'f'", where the pin prints the
  result.
  - A member read is the associated-member path, which has no case for a
    `FuncSymbolAttr` member: `var x = S.f` reports "cannot copy
    non-Copyable type '_'".
  - A module or local binding of the same value works
    (`folded_function_callee`); the member path should fold to it too.
  - Probe: `(S.f)()` and `var x = S.f; x()`; the pin prints the result of
    each.
  - Found while landing R452 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3734 A `comptime` alias of a generic function with an unbound
  parameter is rejected**

  `comptime f = show` over `def show[T: Writable](x: T)`, then `f(3)`, is
  "cannot use parametric function as a runtime closure: parameter 'T' of type
  'Writable' is not bound". The pin runs it, inferring `T` at each call.
  - Probe: the alias in a function and at module scope fail the same way, and
    `f(3)` and `f("a")` print `3` and `a` at the pin.
  - The check that refuses it is right for a runtime `var f = show`, which the
    pin refuses in the same words.
  - Found while landing R610 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2154 A local binding of an overload set keeps the overload type**

  `var k: def(Int) thin -> Int = f` over two `f` overloads stops natively
  with "pliron backend: unsupported type `Overload(...)`", where the pin
  selects `f(Int)` and prints `3` for `k(3)`; the VM runs it.
  - The binding's register stays the overload set's type instead of the
    declaration the annotation selects.
  - Probe: the local `comptime k: def(Int) thin -> Int = f` fails the
    same way; the module one runs on both backends.
  - Found while landing R452 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.
- [ ] **R3744 What a generator's application yields cannot itself be called or
  applied**

  `G[0](5)` over `G: __generator_type[k: Int] def(Int) thin -> Int` is rejected
  with "'G' has type … and is not callable", where the pin applies `G`, then calls
  the function it yields.
  - The call reads the callee's own type, never the type its bracket yields.
    Types of this form are held and compared as at the pin
    (`assets/ok/generator_type_over_function.mojo`), so only the application is
    missing.
  - Probe: `G[0](5)` with `comptime Always[k: Int] = inc` bound to `G` prints `6`
    at the pin.
  - Probe: `G[3][4]` over `G: __generator_type[n: Int] __generator_type[m: Int]
    Int`, bound to `comptime Outer[n: Int] = Inner[n, _]` over `n * 10 + m`,
    prints `34` at the pin. Mojito reports "type '__generator_type[m: Int] Int'
    cannot be indexed here".
  - Probe: `M.make[3](4)` over a trait's `comptime make[k: Int]: def(Int) thin ->
    Int`, bound to `inc`, prints `5` at the pin.
  - Probe: `G[3][4]()` over `G: __generator_type[n: Int] def[m: Int]() thin ->
    Int`, bound to `comptime K[n: Int] = f` over `def f[m: Int]() -> Int`, prints
    `4` at the pin. It needs R2148 too, since `f` is a generic function.
  - Found while landing R2144 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3836 A generator that yields a function that does not raise is not
  taken where one that raises is declared**

  `take[Always]()` over `def take[G: __generator_type[k: Int] def(Int) raises
  thin -> Int]()` and `comptime Always[k: Int] = inc` is rejected with "'G' has …
  type, but value has type …", where the pin prints `took`.
  - `generator_converts` (`kgen/param/generator.rs`) compares the two functions'
    effects, where a plain function value already converts to a raising type.
  - The symbol the converted generator holds must then be typed as raising, so a
    call through it has its error slot.
  - Found while fixing the gate run of 2026-12-30.
  - Depends on R3744, which calls what such a generator yields.
  - Model: Opus, Not Planned.

- [ ] **R2148 A generic function is no compile-time value of a parametric
  function type**

  `comptime u = g` over `def g[n: Int](x: Int) -> Int` reports "unknown
  type 'g'", where the pin accepts it.
  - `function_symbol_value` (`checker/constraints.rs`) answers only a
    `FuncType`; a generic function's type falls to the alias path.
  - A plugin that sets a `PluginHooks` math hook (`unary_math_fn =
    my_exp`, typed `def[dtype: DType, width: SIMDLength, //](...)`) needs
    this, and a native layout for the hook's `OptionalReg` (R1706).
  - Probe: `comptime k: def(Int) thin -> Int = h`, over `def h[b: Int =
    3](y: Int)`, reports "not a compile-time Int constant: h" at module
    scope and "a generic comptime alias must be declared at module scope"
    inside a `def`, where the pin says "cannot implicitly convert … value
    to 'def(Int) thin -> Int' in comptime initializer". Once the generic
    function reaches `annotated_function_value`, its
    `is_unbound_parametric_function` check rejects it.
  - Found while landing R1707 (2026-11-12).
  - Depends on R1706, R2147.
  - Model: Opus, Planned.

- [ ] **R2149 A compile-time call through a callable binder is not
  applied**

  `comptime r = f(5)` inside `def run[f: def(Int) thin -> Int]()`, called
  as `run[sq]()`, stops in MIR validation with "parameter constant names
  parameter `f` of `run` that no enclosing declaration binds", where the
  pin prints `25`.
  - The lifted thunk reads the binder, which it does not bind.
  - Upstream's interpreter calls the function the instance binds.
  - Probe: `comptime k = Self.f(6)` in `struct S[f: def(Int) thin -> Int]`,
    read as `S[sq].k`, reports "not an associated comptime expression",
    where the pin prints `36`.
  - A call through a `comptime` constant is now the call of the function it
    folds to (R1707); a binder folds only per instance.
  - Found while planning R1707 (2026-11-12).
  - Depends on R2696 (callable binders become applications).
  - Model: Opus, Planned.

- [ ] **R2175 A non-struct type has no metatype**

  Problem: upstream's
  `test/mojo-integration/generator_param_applied_to_earlier_params.mojo`
  types `GT` as `__generator_type[From: type_of(AnyType), To:
  type_of(AnyType)] type_of(__generator_type[From: From] To)` and runs,
  where Mojito stops with "'type_of' of a type is not supported yet".
  - The pin types a non-struct type read as a value (a generator type) as
    `__mlir_type.`!kgen.non_struct_type``, whose own metatype is
    `__TypeOfAllTypes`; Mojito has no such type, and
    `Checker::type_of_operand` (`checker/constraints.rs`) rejects every
    type operand.
  - Probe: `comptime GTG[From: type_of(AnyType), To: type_of(AnyType)] =
    __generator_type[From: From] To` read unapplied is typed
    `__generator_type[From: AnyTrait[AnyType], To: AnyTrait[AnyType]]
    __mlir_type.`!kgen.non_struct_type`` at the pin, and `GTG[Copyable,
    AnyType]` is a `!kgen.non_struct_type` value; Mojito types both with an
    `AnyType` result (`GeneratorValue::ty`).
  - Probe: `take[GTG]()` over `GT: __generator_type[...]
    __mlir_type.`!kgen.non_struct_type`` prints at the pin; Mojito reads
    no such MLIR type (`AstType::mlir_named`).
  - Probe: the upstream test itself, whose `G: GT[F, T]` and the inference
    of `F` and `T` already run with an `AnyType` result
    (`assets/ok/generator_type_trait_binders.mojo`).
  - A struct type's metatype (`AnyStruct[S]`) is R1176's.
  - Found while landing R1487 (2026-11-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2043 An `Array` display's constant subscript in a signature is no
  application, as the bundled `Array` has no `__getitem_param__`**

  `def f(x: SIMD[DType.int8, [2, 1][0]]) -> Int: return len(x)` called
  with `SIMD[DType.int8, [2, 1][0]](1, 2)` is rejected with "not an
  associated comptime expression", where the pin prints `2`.
  - At the pin a constant subscript of an `Array` is
    `load_from_mem` of its `__getitem_param__[idx]()` application.
  - A subscript in a compile-time position is its getter's application
    (`selected_application_at`, `checker/comptime_validation.rs`), but
    the getter is declined for an `Array` receiver: spelling it
    `__getitem__` would accept a signature `[2, 1][0]` called with
    `[2, 1].__getitem__(0)`, which the pin rejects as two applications.
  - The fix: once R511 gives `Array` its `__getitem_param__` and routes a
    constant subscript there (`Checker::subscript_getter`,
    `checker/indexing.rs`), drop the guard.
  - Probe: the program above: `2` at the pin.
  - Probe: `assets/type_error/comptime_display_subscript_in_signature.mojo`
    should expect the pin's `.__getitem_param__[0]()` mismatch message.
  - Probe: a signature `[2, 1][0]` called with `[2, 1].__getitem__(0)`:
    rejected at the pin ("cannot be converted from ...[Int(0)] to
    ....__getitem_param__[Int(0)]()"); pin it as a type_error fixture.
  - Probe: `struct S[n: Int]: comptime w = [Self.n, 1][0]` with
    `print(S[2].w)`: `2` at the pin.
  - Found while landing R1990 (2026-11-08).
  - Depends on R511.
  - Model: Opus, Not Planned.

- [ ] **R388 A type over a lifted application is spelled by its function's
  name in a diagnostic**

  Problem: `var a: SIMD[DType.int32, max(n, 2)] = SIMD[DType.int32, n *
  2](1)` in `def f[n: Int]()` is rejected with "expected SIMD[DType.int32,
  $comptime$$2014(n)], found SIMD[DType.int32, 2 * n]", where the pin spells
  the expected type `SIMD[.int32, max(n, Int(2))]`.
  - Both compilers reject the program. Only the spelling differs.
  - The application names the function MIR lifts, not the expression it
    computes (`Checker::lifted_application`,
    `checker/comptime_validation.rs`).
  - A call of a plain module `def` is spelled as written (`h(n)`), since it
    is the application of that `def`.
  - Found while landing an application in a type or a parameter argument
    (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R398 A type over the application of a generic, overloaded, or
  static callee is spelled by its symbol in a diagnostic**

  Problem: `var x: SIMD[DType.int32, 4] = gen[2]()` for `def gen[n: Int]()
  -> SIMD[DType.int32, twice[n]()]` is rejected with "found
  SIMD[DType.int32, twice(2)]", where the pin spells the found type
  `SIMD[.int32, twice[Int(2)]()]`.
  - Both compilers reject the program. Only the spelling differs.
  - An overloaded callee prints its symbol: `ov$ov$Int(2)` for `ov(2)`.
  - A library application prints its overload's symbol and every
    defaulted argument: `size_of[Pair]()` in a type is
    `__module$std$sys$info$size_of$ov$$ct$type$target[Pair](…)`, where the
    pin elides the defaulted `target` and prints `size_of[Pair]()`
    (`assets/type_error/comptime_layout_constant_mismatch.mojo`).
  - A static method of a generic struct prints the instance it is called on
    as an argument: `G.w[G[2]]()` for `G[2].w()`.
  - `not (n > 9)` prints as `not 9 < n`.
  - The pin prints an `@implicit` constructor's application as its
    argument: `var x: T[W(3)] = T[W(4)]()` over `struct T[w: W]` is
    "cannot implicitly convert 'T[Int(4)]' value to 'T[Int(3)]'", where
    Mojito prints `T[W(4)]`.
  - A local `comptime L = W(n)` alias of a struct value prints as the
    application of its lifted function, `B[$comptime$f$c0(n)]`, where the
    pin prints `B[L]` and notes "'L' is aka 'W(n)'".
  - A method's application prints its receiver as a first argument:
    `var x: SIMD[DType.int8, 4] = f[2]()` over `def f[n: Int]() ->
    SIMD[DType.int8, L(n).ord()]` finds `SIMD[DType.int8, L.ord(L(2))]`,
    where the pin names `L(Int(2)).ord()` (found while landing R1643,
    2026-10-30).
  - A list display's application prints its instance and puts the literal
    initializer's own `__literal_size__` among its values: `W[[n, 3]]` is
    `W[Array[Int, 2](2, n, 3, NoneType(None))]`, where the pin prints
    `W[Array[__literal_size__=Int(2)](n, Int(3),
    __list_literal__=NoneType(None))]`
    (`assets/type_error/comptime_explicit_getitem_in_signature.mojo`;
    found while landing R1730, 2026-11-29).
  - A typed `Int` value argument prints bare: `LT[L]` over `comptime L =
    [5, 1]` and `struct LT[l: List[Int]]` is "expected List[Int], found
    Array[Int, 2]", where the pin names `Array[Int, Int(2)]` (found while
    landing R1728, 2026-11-29).
  - The application holds the MIR declaration's name and every argument in
    one list (R3801), so the printer knows
    neither the source name nor which arguments are compile-time ones, nor
    which one is a method's receiver.
  - Found while landing the callee shapes a signature applies (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R383 A vector width that mismatches a display element is reported as
  a missing constant**

  Problem: `comptime vals = [n, n * 2]` then `var a: SIMD[DType.int32,
  vals[0]] = SIMD[DType.int32, n](1)` in `def f[n: Int]()` is rejected with
  "not a compile-time Int constant: vals", where the pin reports that
  `SIMD[.int32, n]` does not convert to the annotated type.
  - Both compilers reject the program. Only the diagnostic differs.
  - Source validation reports it, on the conversion it tries after the two
    types differ.
  - The capitalized spelling `L[0]` reports "SIMD width must be a positive
    integer, got a type" instead.
  - Found while landing a display binding read in a type or a parameter
    argument (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R448 A value that solves a type parameter to `String` is rejected**

  Problem: `f["lit"]()` and `f[String("s")]()` over `def f[T:
  ImplicitlyCopyable & Writable, //, v: T]() -> T` fail with "value
  parameter 'v' typed by 'T' cannot bind a 'String' value yet", where the
  pin solves `T = String` and prints `lit` and `s`.
  - A compile-time string is a literal, typed `StringLiteral`, so a read of `v` at `T = String` would put a literal in a `String` register.
  - Mono must close the read as the literal followed by the conversion MIR
    already uses for a `[s: String]` read; the checker then accepts the
    `Str` against the `String` struct in one shared rule.
  - The rejection lives in `Checker::solve_binders_from_values`.
  - Probe: `ParameterList.of["foo", "bar"]` fails the same way, for
    `values` typed by `type`, where the pin solves `type = String` and
    prints `(foo, bar)` for its construction.
  - Found while landing R446 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R451 The elaborator classifies a value parameter whose type it cannot read as a type parameter**

  Problem: `classify_ct_param` (`comptime/params.rs`) makes `v` in `def
  pick[v: Self.T](self)` a type parameter bounded by "trait `Self.T`", and
  does the same for a value type it cannot read (`items: List[T]`), while
  the checker classifies both as value parameters.
  - Programs run today because a template-served method binds its value
    from the call's recorded arguments, not from this classification.
  - The method form needs the enclosing struct's binder identity, which
    `classify_ct_param` is not given.
  - Found while landing R446 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2076 A `where` operand that applies a function is rejected at
  its declaration, where the pin keeps the application unproven**

  `def f[*Ts: Movable]() where len(Ts) == 2` is rejected with
  "unsupported generic constraint operand" even when nothing calls it,
  where the pin accepts the declaration and rejects each call for
  "lacking evidence" of `len[TypeList[Int, Bool]](TypeList[Int, Bool]())
  == Int(2)`.
  - `Checker::constraint_operand` (`checker/constraints.rs`) drops a
    call whose `called_application` is an `Apply`, so a function's
    application never becomes an operand.
  - Upstream keeps the clause as a proposition over the application, and
    its prover does not run the function: no call can supply evidence.
  - Probe: `def g[n: Int]() where twice(n) == 4` over a module `def
    twice`, uncalled, is rejected, where the pin compiles the program;
    `g[2]()` is rejected by both, with the pin saying "lacking evidence".
  - Probe: `def f[*vs: Int]() -> Int where len(vs) > 1`, called as
    `f[4, 5]()`, is rejected by both, with the same two messages.
  - Probe: `var x: Int = C` over `comptime C: Int where (f(1) > 1,
    "big") = f(1)` stops with "unsupported generic constraint operand",
    where the pin rejects it with "cannot implicitly convert
    '__generator_type Int where (f(Int(1)) > Int(1))' value to 'Int'".
  - Found while landing R1284 (2026-11-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2044 A value parameter read only through an application in
  another parameter's type is removed, and its caller fails to elaborate**

  `def use[v: SIMD[DType.int32, 4]](var t: T[f(v)]): print("ok")`, called
  as `use[v](T[f(v)]())`, fails with "unsupported monomorphizing `use`:
  unresolved value parameter `v`", where the pin prints `ok`.
  - `remove-unused-params` (`ReducedBody::unread_parameters`,
    `transforms/unused_parameters.rs`)
    walks the body, not the runtime parameters' declared types, so it
    drops `v`, which only `t`'s type reads.
  - `Specializer::infer_call` (`native/mono/infer.rs`) then unifies `t`'s
    pattern `T[f(v)]` through `substituted_struct_arguments` with `v`
    unbound.
  - Upstream's `RemoveUnusedParams` keeps a parameter the function's type
    depends on: count a parameter a runtime parameter's declared type
    reads as read.
  - Probes: the shape above over a free `f(x: SIMD[DType.int32, 4]) ->
    Int`; the same with `T[v.reduce_add()]` over `struct T[n: Int32]`
    (R1995's headline). Each runs once the body reads `v`.
  - Found while landing R1995 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1220 A `TypeList` proposition over a pack in a signature type is
  rejected**

  Problem: `def f[*Vs: AnyType](x: B[Vs.contains[Int]()]) -> Int` over
  `struct B[b: Bool]` fails with "not a compile-time Int constant: not an
  associated comptime expression", where the pin prints the result.
  - The builder reads the proposition as a `ParamListContainsAttr` (R1901),
    but `ParameterEvaluator::rebound_param` closes only a `ParamListSizeAttr`
    against a bound pack, so the call reports "expected
    B[TypeList[Vs.values]().contains[Int]()], found B[true]".
  - `all_conforms_to[Tr]()`, `all[P]()`, and `any[P]()` are the same
    shape.
  - Probe: the same parameter on a trait requirement and its witness.
  - Found while landing R1198 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R490 A call that leaves a value pack empty is rejected**

  Problem: `total()` and `total[]()` over `def total[*values: Int]() ->
  Int` fail with "cannot infer type parameter '*values' of 'total' from the
  arguments", where the pin binds the empty list and prints `0`.
  - Probe: `none[]()` over `def none[*vals: Int]() -> Int` prints `0` at
    the pin.
  - The checker's generic call binding has no empty list for an unsupplied
    variadic value parameter.
  - A clone of such a `def` would spell its runtime reads as
    `ParameterList()`, whose infer-only `T` then has no value to solve
    from; the keyword form `ParameterList[T=Int]()` binds it.
  - Found while landing R325 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R463 A struct's tuple-typed value parameter cannot be read in its
  methods**

  Problem: in `struct T[p: Tuple[Int, Int]]`, `Self.p[1]` fails with
  "Undefined variable 'Self'", where the pin prints the element of
  `T[(1, 2)]`.
  - `var t = Self.p` then `t[1]` runs on both backends.
  - A `Tuple[Int, String]` parameter fails the same way.
  - A struct's scalar or struct-typed value parameter reads (`Self.n`,
    `Self.e.rows`).
  - Probe: `comptime n = len(Span(Self.l))` in `struct H[l: List[Int]]`
    is "not an associated comptime expression", where the pin prints `3`
    for `H[[4, 5, 6]].n`: typing the `Span` construction borrows `Self.l`
    and fails with "Undefined variable 'Self'". The same `Span(l)` over a
    `def` binder `l` applies.
  - Found while landing R455 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1715 A type pack read through a struct application or a value is
  no pack**

  `len(P[Int, Bool].Ts)` over `struct P[*Ts: Movable]` fails with "no
  overload matches" for `len`, where the pin prints `2`; `len(Self.Ts)`
  in `P`'s own method runs.
  - `Checker::type_pack_named` (`checker/comptime_validation.rs`) knows a
    type pack only as a binder in scope or as `Self.<pack>`.
  - A value parameter read the same ways is the application's argument
    (`Checker::struct_parameter_at`); a pack parameter needs the same read,
    giving the application's `TypeList`.
  - Probe: `len(r.Ts)` over `r: _RegisterPackType[SIMD[DType.int32, 4],
    SIMD[DType.int32, 4]]` fails the same way.
  - Probe: `comptime T2 = P[Int, Bool].Ts` then `len(T2)` fails with "a
    parameterized type is not a value", where the pin prints `2`.
  - Found while landing R333 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R459 A reached struct instance instantiates every constructor
  overload, called or not**

  Problem: `S[5](3)` calls only `__init__(out self, y: Int)`, yet the
  sibling `__init__(out self)`, whose `[1, 2][Self.n]` is out of range at
  `n = 5`, fails the program with "keeps the parameter constant"; the pin
  instantiates only the called overload and prints `8`.
  - `Specializer`'s struct-instance declaration (`mono/specializer.rs`)
    enqueues every `__init__` overload the instance does not disprove, beside
    the copy, move, and destroy members lowering composes by name.
  - A constructor should be instantiated only by a call that reaches it, as
    an ordinary method already is.
  - Pinned by `conformance/probes/constructor_overload_uncalled_instance.mojo`.
  - Found while landing R403 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2226 `is_struct()` of an MLIR type reached as a reflected field
  type answers `True`**

  Problem: the pin answers `reflect[T].is_struct()` with `False` when `T` is
  `comptime T = reflect[Int].field["_mlir_value"].T`, its
  `!kgen.scalar<index>`, and Mojito answers `True`.
  - `reflection_value` (`mojito_dialect::kgen::param::type_value`) answers
    `is_struct()` `True` for every type, so it cannot tell an MLIR type
    (`mojito.index`, `!kgen.simd`, `!kgen.dtype`, `!kgen.string`, …) from a
    struct.
  - The same type spelled directly answers `True` at the pin:
    `reflect[__mlir_type.index].is_struct()`, literally or bound through a
    generic `T`. Why the spelling matters (perhaps a source-spelled MLIR
    type is wrapped in a struct-like attribute) needs a probe before the
    rule is chosen.
  - Probe: `print(reflect[T].is_struct())` and `is_s[T]()` over `def
    is_s[T: AnyType]() -> Bool: return reflect[T].is_struct()`, with the
    `T` above, print `False` twice at `Mojo 1.3.0.dev2026110105`; Mojito
    prints `True` twice.
  - `conformance/probes/reflection_builtin_is_struct.mojo` records it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R513 A `comptime for` over another struct's compile-time list is
  rejected**

  Problem: `comptime for v in K.L`, where `struct K` declares `comptime L =
  [1, 2, 3]`, sums the list at the pin, while Mojito reports "Undefined
  variable 'K'".
  - It fails the same way in a plain function and in a generic struct's
    method, so it is the loop header's reading of a type's member, not a
    template gap.
  - Probe: `comptime for v in Self.L` in a method of `struct K` over its
    own `comptime L = [1, 2, 3]` reports "'Self.L' is not a type parameter
    of the enclosing struct", where the pin prints `6`. A scalar member
    reads (`assets/ok/associated_value_self_read.mojo`).
  - Probe: `conformance/probes/comptime_for_other_struct_list.mojo`.
  - Found while landing R8 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R271 A `field_types()` result in a runtime position is rejected**

  Problem: `var t = reflect[Point].field_types()` compiles at the pin, while
  Mojito reports "'reflect[Point].field_types()' is a compile-time list;
  bind it with 'comptime' and index it".
  - The check's `reflection_value_ty` (`checker/reflection.rs`) types a
    runtime query's answer as an `Int` or a `Bool` alone, and a list of
    types has no runtime value.
  - Upstream's result is a `TypeList` value, which Mojito's checker types
    only in compile-time positions.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R485 An `Int`-annotated local `comptime` accepts a `Bool` value**

  Problem: `comptime m: Int = 1 > 0` in a function prints `True`, where the
  pin rejects it with "cannot implicitly convert 'Bool' value to 'Int'".
  - The checker's `StmtKind::Comptime` arm (`checker/statements.rs`) drops
    an `Int` annotation before typing the value, so the binding keeps the
    value's own type.
  - A template body's binding over its binders checks its annotation
    (`bind_template_comptime`) and is rejected as at the pin.
  - Probe: `conformance/probes/comptime_int_annotation_bool_value.mojo`.
  - Probe: `comptime y: Int = vs` in `def go[*vs: Int]` prints `(1, 2)`
    for `go[1, 2]()`, where the pin rejects it with "cannot implicitly
    convert 'ParameterList[vs.values]' value to 'Int'". A `TypeList`
    binding's annotation is checked (`check_type_list_annotation`); a
    value pack's is not.
  - Found while landing R312 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R106 A variadic struct's pack bound is not enforced at an explicit
  application**

  Problem: `Row[Plain, Int]()` over `struct Row[*Ts: Movable & Defaultable]`
  compiles and runs though `Plain` is not `Defaultable`.
  - The pin rejects it: "'Row' parameter 'Ts' has 'Defaultable & Movable'
    type, but value has type 'AnyStruct[Plain]'".
  - A body that relies on the bound then runs a member no element supports:
    `self.storage[i] = Self.Ts[i]()` constructs a `List[Int]` element, which
    the bundled `List` does not declare `Defaultable`.
  - A plain generic struct's bound is enforced (`Box[T: Defaultable]`).
  - Found while `Tuple`'s default initializer moved into source
    (2026-09-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R107 User code may spell the compiler-private `__RuntimeTuple`**

  Problem: `var storage: __RuntimeTuple[*Self.Ts]` in a user struct, and
  `__RuntimeTuple(*args^)` in its initializer, compile and run.
  - The pin has no such name, so the acceptance is Mojito's own.
  - A construction of `__VariantStorage` is already refused outside the
    bundled library ("is compiler-private storage; use Variant from
    std.utils").
  - The lever is the same test on the declaring module, at the annotation
    and at the construction.
  - No fixture pins the acceptance.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R110 A nested `def` cannot read an enclosing function's
  `comptime` binding**

  Problem: `comptime n = 3` in `main`, read by a nested `def inner() ->
  Int: return n + 1`, is rejected ("Could not infer capture convention of
  the captured value n"), where the pin prints `4`.
  - A `comptime` float binding is rejected the same way.
  - The binding is a compile-time value, as an enclosing function's value
    parameter is, and a nested def already reads one of those without
    naming it (`assets/ok/nested_def_reads_enclosing_parameter.mojo`).
  - Probe: `conformance/probes/nested_def_reads_local_comptime.mojo`.
  - Probe: `comptime M = n + 1` in `inner`, over the enclosing body's `n`, passes
    the check and fails in the emitter ("expr.name is not emitted yet").
  - Found while a local `comptime` float was made to read as `Float64`
    (2026-09-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R898 `materialize[it]()` of a compile-time iterator that borrows
  its collection is refused**

  Problem: `comptime it = l.__iter__()` over a local `comptime l = [1, 2,
  3]`, then `for x in materialize[it]():`, fails concrete verification with
  "parameter value constant `…(store_to_mem(…), 0)` is not a closed vector,
  struct, or tuple", where the pin prints `1`, `2`, `3`.
  - The frozen iterator holds a `StoreToMemAttr`, which
    `ParamKey::is_closed_leaf`
    (`crates/mojito-dialect/src/kgen/argument.rs`) does
    not accept, and `crossing::ct_to_vm` refuses.
  - Its run-time form is a reference to fresh storage holding the
    referent: the shared materializer images one as `Target::Comptime`,
    which the VM writes into compile-time memory and Pliron into a
    private `mjcomptime_<n>` global (`comptime_image`,
    `mojito-pliron/src/kgen_to_llvm/lower_global_pop_to_llvm.rs`).
  - Found while landing R793 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R797 `comptime for … else` does not parse**

  Problem: an `else:` after a `comptime for` body is "Unexpected token
  Else", where the pin runs it once the loop ends without a `break`.
  - Upstream's `ParamForOp` has an `else` region, reached when
    `paramfor_has_next` is false.
  - Tuple targets (`comptime for a, b in …`) are R1228.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1228 A `comptime for` target does not destructure each element**

  Problem: `comptime for a, b in [(1, 2)]:` is a parse error ("a
  destructuring 'comptime for' target is not supported"), where the pin
  prints `1 2`.
  - Upstream's `parseComptimeFor` stores each element through
    `emitDestructuringPValue(nextValue, targetExpr)`
    (`ParserStmts.cpp:3020`); `StmtKind::ComptimeFor` binds one name, so
    the parser rejects any other target `parse_loop_target` reads.
  - Lever: `ComptimeFor` takes the loop target, and each unrolled step
    binds its leaves to the element's compile-time pieces.
  - Probe: `conformance/probes/comptime_for_destructuring_target.mojo`.
  - Found while landing R1138 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1846 A `SIMD[…]` type application before `SIMD`'s shell
  registers reads its brackets positionally**

  An alias or struct shell linked above `struct SIMD` (`comptime U256 =
  SIMD[DType.uint64, 4]`, a shell parameter typed `key: U256`) resolves
  `SIMD[…]` through `Checker::positional_simd_dims`
  (`checker/type_resolution.rs`), not the declared struct's parameters.
  - The pin resolves the declaration on demand, so the application binds
    `SIMD`'s declared parameters wherever it is spelled.
  - `simd_declared_application` keeps the registration test for this case
    alone, beside R1790's `_` width.
  - Lever: such an alias or shell now demands `SIMD`'s shell
    (`Demand::Shell`) before it reads `SIMD[…]`, so drop the registration
    test.
  - Found while landing R1788 (2026-11-02).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1782 A float literal narrowed past its format's range is `inf`,
  where the pin's `float_literal_convert` gives `nan`**

  Problem: `var a: Float32 = 3.5e38` prints `inf`, where the pin prints
  `nan`.
  - Probe: at the pin, `Float32(-3.5e38)` and
    `Scalar[DType.float16](70000.0)` are `nan`, while `var b: Float64 =
    -1e400` is `-inf`, `bfloat16` of `1e39` is `inf`, and `Float32` of
    `1e-50` is `0.0`. Mojito prints `inf`, `-inf`, `inf`, and `0.0` for the
    first four.
  - `return 3.5e38` from a `Scalar[dtype]` function at `float32` does the
    same.
  - Lever: the rule belongs in `CtLane::of_float_literal` (`ct.rs`), which
    MIR's `MaterializeLiteral` and the literal coercions share. Probe more
    values at the pin before stating it.
  - Found while landing R1507 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1783 A compile-time float literal cannot be `nan` or infinite**

  Problem: upstream's `FloatLiteral.nan`, `infinity`, `negative_infinity`,
  and `negative_zero` are not ported, because their attributes
  (`#pop.float_literal<nan>`, `<inf>`, `<neg_inf>`, `<neg_zero>`) have no
  `pop::literal::FloatLiteralAttr`.
  - Cause: `mojito_common::literal::FloatLiteral` is an exact rational
    with a negative-zero flag, with no special values.
  - Probe: `print(FloatLiteral.nan.is_nan(),
    FloatLiteral.infinity._is_normal())` prints `True False` at the pin.
  - The `float_literal_isa` folds (`fold::fold_literal_attribute`) answer
    `nan` as always false until then.
  - Probe: `print(1 / 0)` prints `nan` at the pin; Mojito types it by the
    unfolded `#pop<float_literal_bin<truediv 1.0, 0.0>>`, which elaboration
    rejects ("keeps symbolic type").
  - Found while landing R1507 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2063 An explicit numeric literal type argument of a function's
  type parameter binds the literal, where the pin binds its materialized
  `Int` or `Float64`**

  At the pin, `make[type_of(4)]()` and `make[IntLiteral[(4).value]]()`
  bind `T` as `Int`, as inferring `T` from a literal argument does; Mojito
  binds `T` as `IntLiteral[4]`.
  - Probe: with `def make[T: Defaultable & Movable]() -> T:
    return T()`, `print(make[type_of(4)]() + 1, make[type_of(2.5)]() + 1)`
    prints `5 3.5`, where the pin prints `1 1.0`.
  - Probe: with `def g[T: Writable](x: T): print(x)`, `g[type_of(4)](4)` fails
    on the VM ("simd.extract of a non-SIMD value"), where the pin prints
    `4`.
  - The VM failure is the elaborator's `materialize_nested_literals`
    (`mojito_dialect::instantiation`) spelling `print`'s pack element as `Int`
    while the value stays the empty literal struct.
  - Lever: materialize the literal at the checker's explicit binding of a
    function's type parameter, as inference already does, so no literal
    type reaches a function instance's solution.
  - Found while landing R1968 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R138 An applied module constant is not a struct's own type
  argument**

  Problem: `comptime M = f(7)` shapes a vector width as the application
  (`SIMD[DType.float32, M]` is `SIMD[DType.float32, f(7)]`), but a struct
  argument over it is not that type.
  - `Buf[Int, M]` is rejected ("cannot be a struct argument yet"): a struct
    instance below the waist is named by a constant argument, and a
    residual value argument names no instance.
  - `Buf[M]`, a single bracket argument, parses as a subscript, and the
    elaborator folds `M` to `8` in it, so Mojito accepts `Buf[8]` where the
    pin rejects it against `Buf[f(Int(7))]`.
  - The lever is the request path: an instance keyed by an evaluated
    application names it by the evaluation, as the pin's `(FuncOp,
    operands)` key does.
  - Found while landing the register types over parameter expressions
    (2026-10-03). The request path landed with the `comptime if` entry the
    same day (`Specializer::demand_application`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R272 A reflected field-name list is an `Array` of `String`, not
  of `StaticString`**

  `materialize[names]()` over `comptime names = reflect[T].field_names()`
  is an `Array[String, 2]` in Mojito and an `Array[StaticString, 2]` at
  the pin, so the crossing diagnostic spells `Array[String, Int(2)]` where
  the pin spells `Array[StringSpan[ImmStaticOrigin], Int(2)]`.
  - Since R1657 an element read (`names[i]`, `field_names()[i]`) is a
    `StaticString`, the `_kgen` application over the element's
    `!kgen.string`.
  - The list is typed `!kgen.param_list` of `!kgen.string` as upstream's
    `#kgen.struct_field_names` is (`type_value::reflect`), but still holds
    string literal values (`reflection_value`), where upstream's elements
    are `!kgen.string`.
  - Probe: an element read in a generic body takes the `value` field of
    a `!kgen.string`-typed node (`Checker::reflected_name_at`,
    `reflection.rs`), which the closed list's
    `StringLiteral` element answers once the elaborator binds `T`
    (`assets/ok/reflection_field_name_materialize.mojo`); upstream reads
    the element itself (found while landing R1861, 2026-11-06). The verifier of
    `StructExtractAttr` admits that read (`lit/attrs.rs`), and the admission goes
    with it.
  - The whole list's type is `reflected_names_array_ty`'s `Array[String,
    N]`, and `reject_bound_list_crossing` spells it (`reflection.rs`).
  - Probe: `var a = materialize[names]()` then
    `_unqualified_type_name[type_of(a)]()` prints `Array[String, …]`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R497 A reflected field-type list materialized whole is rejected**

  Problem: `var all = materialize[types]()` over `comptime types =
  reflect[T].field_types()` prints the field count through `len(all)` at
  the pin and is rejected in Mojito with "type-valued or symbolic comptime
  values cannot materialize at runtime".
  - The pin's `field_types()` is a zero-sized `TypeList`, so the runtime
    value carries only its length.
  - A closed subject is rejected too, so this is no template-form gap.
  - Probe: `conformance/probes/reflected_field_types_materialize.mojo`.
  - Found while landing R365 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R327 An out-of-range value-pack index fails as an unsupported
  constant**

  Problem: `values[2]` in `def third[*values: Int]()` called as
  `third[1, 2]()` stops with "keeps the parameter constant `values[2]` in
  elaborated MIR", where the pin rejects the instantiation at compile time.
  - The verdict is right; the words are internal.
  - `Specializer::param_constant` (`mono/specializer.rs`) drops the
    out-of-range error `eval_ct` reports as `Unsupported`, so the verifier
    reports the surviving constant instead of the instantiation.
  - Found while landing R318 (2026-10-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R460 An out-of-range display index over a binder fails as an
  unsupported constant**

  Problem: `comptime q = [1, 2][n]` in `def f[n: Int]()` called as `f[5]()`
  stops with "keeps the parameter constant `[1, 2][n]` in elaborated MIR",
  where the pin rejects the instantiation at compile time.
  - The verdict is right; the words are internal.
  - The same cause as R327: `Specializer::param_constant`
    (`mono/specializer.rs`) drops the out-of-range error, so the verifier
    reports the surviving constant instead of a failed instantiation.
  - Found while landing R403 (2026-10-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R345 A list computed from packs still open answers only its length
  and its elements**

  Problem: `Self.Ts.reverse().all_conforms_to[Copyable]()` in a variadic
  struct's method stops with "TypeList.all_conforms_to over the computed
  list … whose packs are still parameters".
  - `all`, `any`, and `contains` over such a list are rejected the same way.
  - Probe: `comptime if TypeList.of[T, U]().contains[T]():` in `def
    same[T: AnyType, U: AnyType]` (with `Trait=AnyType`) stops with
    "TypeList.contains over the computed list ... whose packs are still
    parameters", where the pin prints `True`: the alias over a template's
    own parameters is such a list.
  - Over a closed list (`TypeList.of[…]().reverse()`) each of them folds.
  - Upstream's `slice`, `splat`, `map`, `filter_idx`, and `reduce` have no
    spelling in Mojito at all.
  - The lever: the checker builds the query over the computed list as its
    operand of the query's class (`ParamListSatisfiesAttr`,
    `ParamListContainsAttr`), which the elaborator already decides
    (`proposition_constraint`'s `Expr` operand).
  - Depends on R1951, whose pack operand this generalizes to a computed
    list.
  - Model: Opus, Planned.

- [ ] **R348 A spread of a computed list binds only `Tuple`**

  Problem: `Holder[*Self.Ts.reverse()]()` over a user variadic struct stops
  with "call spread outside a specialized type pack", where the pin prints
  `3` for the flipped holder's length.
  - `Tuple[*Self.Ts.reverse()]` and
    `Tuple[*TypeList._concat[A.values, B.values]()]` resolve.
  - A `Variant[*Ts.reverse()]` is unspelled the same way.
  - Probe: a `Holder[*Ts: Movable]` whose method returns
    `Holder[*Self.Ts.reverse()]()`.
  - Probe: a computed list read at run time, `comptime r = Ts.reverse()`
    then `var x = r` (or `comptime c = TypeList._concat[Ts.values,
    Ts.values]()`), stops with "a computed TypeList read at run time",
    where the pin prints `3` and `6` for `len(x)` over `Int, Bool,
    String`. The read is `TypeList[Trait=Movable, <the computed list>]()`,
    which binds the computed list as `TypeList`'s `values`
    (`Checker::infer_type_list_binding_read`).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1071 Spreading a homogeneous collector into another call is
  rejected**

  Problem: `def outer(*xs: Int): return inner(*xs)` stops in the checker
  with "call spread outside a specialized type pack", where the pin passes
  the collector on and prints `3` for `outer(1, 2, 3)`.
  - `Checker::forwarded_pack_operand` (`checker/comptime_validation.rs`)
    takes a spread only of a type pack (`*args: *Ts`). A homogeneous
    collector's spread falls to `infer`'s `ExprKind::Spread` arm
    (`checker/inference.rs`), which rejects it.
  - Upstream forwards the caller's `VariadicList` whole. Since R1103 a
    type-pack spread passes the caller's pack itself, and
    `verify_pack_spread` already accepts a `VariadicList`-typed spread
    operand, so only the checker's binding is missing.
  - Probe: the program above (pin: `3`).
  - Probe: the same through a held function (`var f = total`, then
    `f(*xs)`), `spread.mojo` in `/home/bpr/claude/probes/r3474/fx`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1303 A `mut *xs` collector is a parse error**

  Problem: `def mutate(mut *xs: Int)` stops with "Expected a parameter
  name after the convention", where the pin types the collector
  `VariadicList[elt_is_mutable=True, ..., Int, False]` and `for ref x in
  xs: x += 1` mutates the caller's values (`mutate(a, b)` prints `2 3`).
  - `Parser::parse_param_list` (`crates/mojito-parser/src/parser/items.rs`)
    takes `*` after a convention only for `var`. `mut`, `read`, and `ref`
    go through `parse_convention_and_name`, which wants a name.
    `docs/grammar.md` already spells `[convention] '*' NAME`.
  - Past the parser, the call builds a `read` collector's element pointers over
    the caller's places (`element_address`, `mojito-emit/src/defaults.rs`). A
    `mut` collector needs the same pointers as mutable loans, and its
    `VariadicList` instance at `elt_is_mutable=True`.
  - Probe: the program above (pin: `2 3`).
  - Probe: a heterogeneous `mut *args: *Ts` parses the same way. Past the
    parser, `Emitter::reference_pack` (`crates/mojito-emit/src/collectors.rs`)
    already builds a mutable reference pack for a `mut` collector, which
    nothing has run.
  - Probe: `both(args[0], args[1])` over `def both[A: AnyType, B:
    AnyType](mut a: A, mut b: B)` inside `def g2[*Ts: AnyType](mut *args:
    *Ts)` is accepted at the pin, and `both(args[0], args[0])` rejected.
    `VariadicPack.__getitem_param__` already returns the element origin
    (`Self.origin._get_element[index]`, R2903).
  - Probe: `var f = bump` over a `mut *xs: Int` function, then `f(a, b)`
    (`mutable.mojo` in `/home/bpr/claude/probes/r3474/fx`). The function
    type already holds the collector's convention
    (`call_contract::variadic_convention`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R438 A `ref` binding of a pack element inside a `comptime for` fails
  elaboration**

  Problem: `comptime for i in range(Ts.length): if i == idx: ref arg =
  args[i]; arg.write_to(w)` runs at the pin, while Mojito stops with "slot
  `arg` typed over a comptime for index is used outside its loop".
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R666 The elaborator does not decide a `comptime if` comparing a
  type member read through a bound**

  `comptime if T.Get == Int:` in `def f[T: HasGet]()`, `f[S]()` over `S`'s
  `comptime Get: AnyType = Int`, passes the check but stops in the
  elaborator with "unsupported comptime if condition ... the instance does
  not decide", where the pin prints `int`.
  - `Specializer::decide_proposition` (`mono/specializer.rs`) resolves the
    leaf's applications only: the `GetWitnessAttr` read of `T.Get`
    over the bound subject is never folded to the type `S` declares for
    it before `constraint_holds` compares it.
  - Probe: a parameterized member, `T.Get[0] == Int` under `comptime
    Get[i: Int]: AnyType`, and `T.Get[Int] == Int` under `comptime Get[U:
    AnyType]: AnyType = U`, fail the same way.
  - A value-parameterized member read through a bound in a signature
    (`x: T.Buf[4]` under `comptime Buf[n: Int]: Writable`) runs (R2672).
  - Found while landing R661 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R895 A type indexed by a `comptime for` variable is spelled with
  mangled names in diagnostics**

  A diagnostic names an element type over the loop variable as
  `Ts[__module$std$builtin$$stubs$paramfor_next_value[__module$std$range$_ZeroStartingRange[DType.int]]($iter)]`,
  where the pin writes
  `Ts.values[SIMDLength(paramfor_next_value[_ZeroStartingRange](iter))]`.
  - Both spell the stub application, since the variable is an alias of
    `paramfor_next_value` over the iterator.
  - The gap is the linked module prefixes, the dtype argument, and the
    binder's `$`, all from the printer of a parameter
    (`crates/mojito-dialect/src/display.rs`).
  - Pinned by `assets/type_error/pack_element_missing_bound.mojo` and its
    row in `conformance/assets-mojo-errors.tsv`.
  - Found while landing R791 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R899 A reference to a compile-time value is not typed
  `ComptimeOrigin`**

  Problem: a run-time read of `comptime it = l.__iter__()` is rejected with
  "cannot materialize comptime value of type '_ArrayIter[…, 3 : …]' to
  runtime because it is not 'ImplicitlyCopyable'", where the pin names the
  type `_ArrayIter[Int, Int(3), ComptimeOrigin]` and says "the type contains
  an origin referring to a compile-time value".
  - Upstream types the borrow of a parameter-domain value
    `ref[ComptimeOrigin] T` (`PMBValue`/`PMRValue`,
    `lib/MojoParser/IRValues.cpp`).
  - Mojito's iterator keeps the binding's origin, and `comptime_memory`
    (`mojito-emit/src/calls.rs`) types the `StoreToMem` handle
    `StaticOriginAttr`.
  - The fix is upstream's `ComptimeOrigin`, which the checker gives a
    borrow of a compile-time value, and the pin's diagnostic for a type
    that holds one.
  - Probe: `comptime s = Span(L)` over `comptime L = [1, 2, 3]`, then a
    run-time `len(s)`, is rejected at the pin ("cannot materialize
    compile-time value of type 'Span[Int, ComptimeOrigin]' to a runtime
    value"), and `comptime n = len(s)` prints `3`. Mojito prints `3` for
    both: the run-time read is this entry's crossing.
  - A `ref` parameter's compile-time argument (`StoreToMemAttr`)
    is typed `StaticOriginAttr` too, and so is
    the origin binder it binds (`f[Span(l)]()` over a `List[Int]` binder):
    move it with `comptime_memory`.
  - A compile-time position's borrow of a compile-time binding
    (`compile_time_memory_reference`, `checker/origins/actuals.rs`) is
    `StaticOriginAttr` too, and drops the path below it. Probe:
    `need[coefficients[:]]()` over `def need[c: Span[Float64,
    ImmStaticOrigin]]()` and a local `comptime coefficients =
    List([Float64(1.0), 2.0])` runs, where the pin rejects it ("value
    has type 'Span[Float64, origin_of(ComptimeOrigin["element"])]'"). The
    variant must carry the interior path.
  - Probe: `comptime b = c[:2]` over `comptime c: List[Int] = [1, 2,
    3]`, then a run-time `print(b[1])`, prints `2` for a module `c` and
    stops in the VM with "use after Pointer deallocation" for a local one.
    Mojo 1.3.0.dev2026102605 rejects both with "use of a never-initialized
    interior reference 'ComptimeOrigin["element"]'", and `comptime n =
    len(b)` prints `2`.
  - Where the borrow is lent to a `mut` argument, `comptime_memory`
    (`mojito-emit/src/thunks.rs`) casts the static origin mutable. It is the one
    cast of an immutable place to a mutable one that no program spells. Upstream
    casts its `ComptimeOrigin` (found while landing R3824).
  - Found while landing R793 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1680 `reflect[T].name()` spells an origin-parametric type with
  Mojito's parameter list, not upstream's**

  `reflect[StaticString].name()` prints `std.string.StringSpan[False, {},
  {}]`, where the pin prints
  `std.collections.string.string_span.StringSpan[{}, {}]`: upstream's
  `StringSpan` declares `[origin: ImmOrigin]`, Mojito's a `mut` binder
  beside its origin.
  - `#kgen.get_type_name` spells every parameter of the type, the inferred
    `mut` and the defaulted `address_space` included, where
    `TypeNameSpeller` (`mojito_dialect::reflected_names`) sees only the
    arguments a `!lit.struct` carries, and Mojito's `Span` declares no
    `address_space`.
  - A variadic type pack already spells as the pin's `<unprintable>, {}`
    (`Tuple`, `Variant`).
  - Probe: `_unqualified_type_name[StaticString]()` prints
    `StringSpan[False, ImmStaticOrigin, ImmStaticOrigin]`, where the pin
    prints `StringSpan[{}, {}]` (`UnqualifiedSpeller`,
    `mojito_dialect::reflected_names`).
  - Probe: `reflect[T].name()` in `def f[T: AnyType](x: T)` over
    `f(Span(xs))` prints `std.span.Span[True, {}, SIMD[DType.int, 1], {}]`,
    where the pin prints `std.collections.span.Span[True, {}, SIMD[DType.int,
    1], {}, 0]`.
  - Probe: `reflect[T["a"]].name()` over `struct T[v: StringLiteral]` prints
    `T["a", "a"]`, where the pin prints `T[<unprintable>, {}]`: the literal is a
    struct of no field. Over `struct N[v: IntLiteral]`, `N[3]` prints
    `N[3, 3 : SIMD[DType.int, 1]]`, where the pin prints `N[<unprintable>, {}]`.
  - Probe: the same `f(xs.unsafe_ptr())` prints `Pointer[Int,
    ImmStaticOrigin]`, where the pin prints
    `std.memory.pointer.Pointer[True, {}, SIMD[DType.int, 1], {}, 0]`:
    the speller leaves a pointer to its `Display`, though its type is now
    the declared struct's application, whose `mut`, `origin`, and
    `address_space` arguments it can read.
  - Probe: `reflect[Pointer[Int, origin_of(x)]].name()` prints
    `Pointer[Int, origin@…]`, where the pin prints
    `std.memory.pointer.Pointer[True, {}, SIMD[DType.int, 1], {}, 0]`.
  - Probe: `_unqualified_type_name[type_of(buffer)]()` of `print`'s
    `_FlushingWriteBuffer` over a `RawFileDescriptor` prints
    `_FlushingWriteBuffer[RawFileDescriptor, 4096 : SIMD[DType.int, 1]]`,
    where the pin prints `_FlushingWriteBuffer[{}, {},
    std.io.file_descriptor.RawFileDescriptor, 4096 : SIMD[DType.int, 1]]`:
    the infer-only origin and writer parameters are omitted.
  - The module paths in these probes are R1679's.
  - Found while landing R1669 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2382 A reflected name drops a package's `__init__` segment**

  `reflect[P].name()` for `struct P` in `mypkg/__init__.mojo` prints
  `mypkg.P`, where the pin prints `mypkg.__init__.P`.
  - The same gap makes `type_of(ImmStaticOrigin)` print
    `std.origin.Origin[False, {}]` against the pin's
    `std.origin.__init__.Origin[False, {}]`.
  - Probe: the package above, and `comptime S = ImmStaticOrigin` with
    `print(reflect[type_of(S)].name())`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2385 A parameter read through a value fails when the callee's
  binder shares the struct parameter's name**

  `print(s.mut)` in `def k[mut: Bool, //, o: Origin[mut=mut]](s: S[o])`
  over `struct S[mut: Bool, //, o: Origin[mut=mut]]` fails with "'mut'
  is not a compile-time constant here", where the pin prints the binder.
  - The same body with the binder named `m` runs, so the read resolves
    the struct's argument by name in the wrong scope.
  - Probe: the line above, called on `S[MutUntrackedOrigin]()`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1718 A failed `where` clause's diagnostic spells the compiled
  constraint, where the pin spells the clause as written**

  `lane_kind(Int32(1))` over `where dtype.is_floating_point()` reports
  "expected 'DType.is_floating_point(dtype) == true'", where the pin's
  note says "expected 'dtype.is_floating_point()'".
  - `ConstraintFailure::reason` (`checker/generics.rs`) displays the
    `ConstraintPayload`, which keeps no source spelling: a `Bool` leaf
    shows its folded parameter expression compared with `true`.
  - Upstream's note quotes the clause's source range.
  - Probe: the "lacking evidence" reason of
    `assets/type_error/where_dtype_predicate_lacks_evidence.mojo` spells
    the same application form, where the pin's note says "needs evidence for
    'dtype.is_floating_point()'".
  - Probe: `assets/type_error/where_arithmetic_alias_violated.mojo`
    reports "expected 'n + 1 == m'", and a predicate alias's clause
    `IsNext[n, m]` reports "expected 'm == n + 1 == true'", where the pin
    prints the emitted expression "expected '((n + Int(1)) == m)'".
  - Probe: `assets/type_error/where_builtin_method_violated.mojo` reports
    "expected 'l.v < 3 == true'", the folded body of the builtin
    `l.small()`, where the pin's note says "expected 'l.small()'".
  - Found while landing R1661 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1733 A layout query under a target other than the compilation's is
  rejected, where the pin lays out under that target**

  `size_of[Int, CompilationTarget._unknown()]()` stops with "keeps the
  parameter constant `kgen.get_sizeof[Int](#kgen.target<triple = "", …>)`
  in elaborated MIR", where the pin prints `0`.
  - `layout_query_answer` (`native::mono`) answers only a `!kgen.target`
    equal to `NativeTarget::kgen_target`, and reports any other as
    unsupported.
  - Upstream's `get_sizeof` and `get_alignof` lay out under the target
    operand's own data layout and index width.
  - Probe: `align_of[Int, CompilationTarget._unknown()]()` and
    `bit_width_of[Int, CompilationTarget._unknown()]()` stop the same way.
  - Found while landing R1634 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1754 A compile-time `List + List` over two `comptime` values is
  rejected**

  `f[A + B]()` over `comptime A: List[StaticString] = ["sm_80", "sm_86"]`,
  `comptime B: List[StaticString] = ["sm_90"]`, and `def
  f[archs: List[StaticString]]()` counting its `comptime for` stops with
  "value of type 'List[StringSpan]' cannot be implicitly copied …
  (argument 1 to method '__add__')", where the pin prints `3`.
  - A `comptime C = A + B` binding fails the same way, and so does a body
    holding the sum that is never called: the checker applies run-time
    copy rules to a compile-time operand.
  - The run-time `g(L)` over `def g(var x: List[Int])` is rejected at the
    pin too ("cannot materialize comptime value"). Only the compile-time
    read is the gap.
  - Probe: `std.sys.info`'s `CompilationTarget._has_blackwell_tcgen05`
    (`_SM_100X_ARCHS + _SM_101X_ARCHS + _SM_103X_ARCHS`), then the
    `_is_sm_100x_or_newer`, `_is_sm_9x_or_newer`, and `_is_sm_8x_or_newer`
    chain and the free `_is_sm_9x_or_newer` and `_is_sm_100x_or_newer`
    over it, which the bundled module omits.
  - Found while landing R1635 (2026-10-31).
  - Depends on R1756 (the Nvidia methods it restores need it).
  - Model: Opus, Not Planned.

- [ ] **R1755 A type applied through a struct-valued parameter's static
  call keeps a symbolic type after elaboration**

  `StringLiteral[t.__triple()]()._is_identical("x86_64-unknown-linux-gnu")`
  in `def g[t: CompilationTarget]() -> Bool`, called as
  `g[CompilationTarget.current()]()`, stops with "register r0 keeps
  symbolic type `StringLiteral[$comptime$g$c0($_mlir_value_t, t)]` in
  elaborated MIR", where the pin prints `True`.
  - The lifted `$c0` thunk reads `t`'s inferred `_mlir_value`, and the
    elaborator does not resolve the application once `t` is closed.
  - `comptime s = t.__triple()` fails the same way.
    `StaticString(t.__triple())` at run time works, and
    `Self.__triple()` inside the struct works.
  - Probe: port `CompilationTarget._eq_triple_and_arch[other]`, which
    `std.sys.info` omits for this reason.
  - Found while landing R1635 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1756 The bundled library rejects a lifted `comptime if` that
  reads `Self()` in a struct with an infer-only parameter**

  Splicing upstream's Nvidia section into `std.sys.info` makes
  `comptime if not Self().is_nvidia_gpu():` in
  `CompilationTarget._is_nvidia_gpu_any` lift to a `$c0` thunk that
  "names parameter `_mlir_value` of
  `__module$std$sys$info$CompilationTarget` that no enclosing declaration
  binds", so the bundled library cannot be packaged.
  - The failure shows when the whole library is verified
    (`src/package.rs`), and then on every program, called or not.
  - The planning session saw the same struct run as a user module (`-I`);
    the first step is to find why the lifted thunk keeps the struct's
    parameter unbound only there.
  - R1973 made `Checker::binders_read` bind the struct's binders for a
    `Self` callee (`Self()`), which was the same message's cause in
    `StringLiteral.format`; re-run the probe first.
  - Probe: port `_is_nvidia_gpu_any`, the `_is_sm_8x` … `_is_sm_121x`
    methods, `_is_sm_110x_or_newer`, `_is_sm_120x_or_newer`, the free
    `_SM_*X_ARCHS` lists, and the free `_is_sm_9x`, `_is_sm_100x`,
    `_is_sm_110x`, and `_is_sm_120x_or_newer`, then
    `print(CompilationTarget.current()._is_sm_9x())` prints `False`.
  - Restores `SIMD`'s `_is_sm_9x_or_newer` guards with R1754.
  - Found while landing R1635 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1757 `__get_current_function_name()` is undefined**

  `var s = __get_current_function_name(); s += "!"; print(s)` in `main`
  stops with "Undefined variable '__get_current_function_name'", where the
  pin prints `main!`.
  - At the pin it is the enclosing function's short name: `m` for a static
    method, `g` for `g[3]`. It is usable in `comptime`.
  - Check with the pin whether its type is `StringLiteral` or `String`:
    `type_of` prints `String` for both it and a literal, so that probe
    does not settle it.
  - Probe: port `std.sys.info.current_accelerator` and its `std.sys`
    re-export. On a CPU target its `comptime assert` fails with upstream's
    "current_accelerator() requires an accelerator compilation target"
    text.
  - Found while landing R1635 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1925 A decorator before a struct's `comptime` member is a parse
  error**

  `@deprecated(use=success)` before `comptime SUCCESS = Self.success`
  stops with "a decorator in a struct body must precede a 'def' method",
  where the pin accepts it and warns at each use of the member.
  - Probe: the bundled `ErrNo` declares `SUCCESS` without upstream's
    `@deprecated(use=success)` (`stdlib/std/sys/_libc_errno.mojo`).
  - Lever: the struct-body parser takes decorators before a `comptime`
    member; the warning itself is R1164's.
  - Probe: a module-level `@deprecated("…")` or `@stable(since="1.0")`
    before `comptime` stops with "a decorator must precede a 'def' or
    'struct'", where the pin accepts it; the bundled
    `std/memory/pointer.mojo` omits both from upstream's `Pointer`
    aliases, so `OptionalPointer` does not warn.
  - Probe: the bundled uppercase aliases of the `snake_case` members
    (`Int.MAX`, `Bool.MIN`, `String.DIGITS`, `FastMathFlag.CONTRACT`,
    `Ordering.RELAXED`, `AddressSpace.GENERIC`) omit upstream's
    `@deprecated(use=…)`, and `String`'s their `@doc_hidden`, so a use
    does not warn as at the pin.
  - Probe: `String`'s representation constants (`INLINE_CAPACITY`,
    `FLAG_IS_INLINE`, `REF_COUNT_SIZE`, and the rest) are aliases of the
    private `_inline_capacity` family without the pin's `@doc_hidden
    @deprecated("… is an implementation detail and will be removed.")`.
  - Probe: the bundled `ParameterList` and `VariadicList` omit the pin's
    `@doc_hidden @deprecated(use=T) comptime type = Self.T` and `comptime
    element_type = Self.T`, the old names of their element type
    (`stdlib/std/builtin/variadics.mojo`).
  - Found while landing R1302 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2015 A local non-owned `VariadicPack` variable fails
  elaboration at its destruction**

  `var c = pack.copy()` over a read `VariadicPack` parameter fails with
  "unsupported dependent type `Ts[...paramfor_next_value...($iter)]` has
  no concrete MIR declaration fact", where the pin runs it.
  - `len(pack.copy())`, a temporary, runs; so the binding's destruction is
    the difference.
  - The pack declares `__unsafe_is_trivially_deinitable = not Self.is_owned`, and its
    `__deinit__`'s `comptime for` over `Self.Ts` sits under `comptime if
    Self.is_owned`: either the drop ignores the trivial hook here, or the
    elaborator lowers the dead arm over the symbolic pack.
  - Probe: `def total[*Ts: Writable](pack: VariadicPack[origin=_,
    element_trait=Writable, False, *Ts]) -> Int: var c = pack.copy();
    return len(c)`, called through a `*args: *Ts` forward.
  - Found while landing R1832 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3900 A nested `def` bound to a compile-time parameter makes a `comptime`
  initializer dynamic**

  Problem: `comptime a = apply[helper](7)` over a capture-free nested `def helper`
  is refused: "cannot use a dynamic value in comptime initializer". The pin runs it,
  and `comptime a = helper(7)` runs in Mojito too.
  - The check takes the name in the bracket for a run-time value. It is a constant,
    the function's symbol.
  - Probe: `s1.mojo` in `/home/bpr/claude/probes/r3896`. The pin prints `14`.
  - Probe: `s2.mojo` there, where `helper` reads the `[n: Int]` of the function around
    it. The pin prints `14`.
  - Probe: `s4.mojo` there, where `helper` is nested in a closure. The pin prints `17`.
  - Found while planning R3896 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2021 A dynamic-value rejection reads a builtin method that
  returns its receiver as a call result**

  `var b = True` then `comptime i = b.__bool__() or False` reports "cannot
  use a dynamic value in comptime initializer", where the pin reports
  "operator argument".
  - `Checker::dynamic_value_consumer` carries every method call's result
    on as one dynamic expression, which the enclosing context rejects.
  - The pin folds `Bool.__bool__` (`@always_inline("builtin")`, returning
    `self`) to its receiver, so the run-time name itself meets the `or`,
    which rejects it as an operand.
  - `x.__bool__() and True` over an `Int` `x` reports the initializer at
    both, since `Int.__bool__` computes a new value.
  - Only the diagnostic's wording differs: both reject the program.
  - Found while landing R1548 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2068 A closed scalar storage passed to a storage-typed value
  parameter is typed as its `SIMD`**

  `B[True._mlir_value]()` over `struct B[v: __mlir_type.`!kgen.scalar<bool>`]`
  fails with "type mismatch for value parameter 'v': expected
  `!kgen.scalar<bool>`, found SIMD[DType.bool, 1]", where the pin runs it.
  - Cause: the value-argument path of `Checker::resolve_param_arg`
    (`checker/type_resolution.rs`) folds a closed argument through
    `fold_ct_expr` to a constant typed as its vector (the rejection
    renders it `[True] : SIMD[DType.bool, 1]`), and `Checker::ct_value_ty`
    types a lane constant as its vector. The storage type the parameter
    expression carried (`value::typed_constant`) is lost.
  - Typing every lane constant at a storage slot as the storage is
    wrong: the pin rejects `B[SIMD[DType.bool, 1](True)]()`, which must
    stay rejected.
  - Probe: `S[Int(3)._mlir_value]()` over `S[v:
    __mlir_type.`!kgen.scalar<index>`]` fails the same way.
  - Probe: `comptime t = True._mlir_value` then `B[t]()` fails the same
    way.
  - Probe: `stored[True](Storage[True._mlir_value]())` can then join
    `assets/ok/bool_storage_parameter_fold.mojo`.
  - Found while landing R1955 (2026-11-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2069 A compile-time conditional with equal arms is not its arm**

  `Tag[b if c else b]` is not `Tag[b]`, where the pin folds the
  selection to `b`.
  - Cause: `boolean::cond` (`kgen/param/boolean.rs`) folds only a
    constant condition.
  - Lever: return the arm when both arms are the same node.
  - Probe: `def f[b: Bool, c: Bool](x: Tag[b if c else b]) -> Tag[b]:
    return x` fails with a type mismatch, where the pin runs it.
  - Found while landing R1955 (2026-11-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2099 `reflect[T].name()` over an MLIR type spells the type,
  where the pin prints `__MLIRType`**

  At the pin `reflect[T].name()` over any `__mlir_type` is
  `std.builtin._stubs.__MLIRType[<unprintable>]`. Mojito prints the
  type's own spelling.
  - Cause: `TypeNameSpeller::name` (`mojito_dialect::reflected_names`) falls
    back to the type's display for every non-struct leaf.
  - Probe: `reflect[type_of(None)].name()` prints `None` here.
  - Probe: `reflect[type_of(True.__mlir_i1__())].name()` prints
    `__mlir_type.i1` here.
  - Found while landing R2097 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2169 Inside a function, a type member read through a bare
  struct whose parameters all have defaults binds the defaults**

  At the pin `S.H` over `struct S[k: Int = 0]` with `comptime H: Hooks =
  DefHooks[Self.k]` is "cannot access comptime member 'H' with unbound
  parameter 'S.k'" at any scope. Mojito rejects it at module scope but
  accepts it inside a function, reading `S` as `S[0]`.
  - Cause: the function-scope type-member read resolves the bare base as
    a type annotation, filling defaults, instead of as its unbound
    generator (`Checker::member_base`, `Checker::unbound_generator`).
  - Probe: `def main(): comptime T = S.H; print(T.lowers)` prints `True`.
  - Probe: `def main(): print(S.H.lowers)` prints `True`.
  - Found while landing R2164 (2026-11-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2454 A compile-time `OptionalReg` over a struct payload does not
  fold**

  `comptime o2 = OptionalReg[AddressSpace](AddressSpace(9))` then
  `comptime if case .Some(v) = o2: print(v)` fails with "unsupported
  parameter expression 'load_from_mem' expects a compile-time reference,
  found AddressSpace", where the pin prints `AddressSpace(9)`.
  - The case binding reads the payload through `OptionalReg`'s storage,
    which the parameter domain holds as the struct value, not as a
    reference to it.
  - This is the path of a plugin that sets `PluginHooks.address_space_fn`,
    which `AddressSpace.__getattr_param__` reads; `CurrentPlugin` is
    always `DefaultPlugin` today (R1694), so no target takes it yet.
  - Probe: the program above.
  - Probe: `comptime o: OptionalReg[P] = P(9)` then `print(o.value())`
    over a register-passable struct `P` fails with "unsupported
    monomorphizing `OptionalReg.value`: expected `OptionalReg[T]`, found
    `P`", where the pin prints `9`: the implicit conversion is not
    applied to the folded member.
  - Found while landing R2408 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2613 A compile-time `String` freezes as its text, so its
  materialized value loses the pin's representation**

  Problem: `comptime lit = String("abc")`, `comptime g = make(3)` (`"ab"`
  plus three appends), and `comptime t = make(30)` have
  `capacity_bytes()` of `3 23 48` at the pin, and `3 5 32` on the VM and
  natively.
  - Upstream materializes a compile-time `String` as the struct its
    compile-time run built: static, inline, or an owned buffer with its
    capacity.
  - Cause: the VM's compile-time freezer (`Freezer::freeze`,
    `crates/mojito-vm/src/machine/comptime.rs`) reads any stdlib String's
    bytes back as a string literal, its text.
  - Cause: the shared materializer (`materialize.rs`, the arm of a text at a
    `String`) and Pliron's constant path (`consts.rs`) then
    build the static form over interned bytes.
  - Fix: freeze a String as its fields, an owned buffer as frozen
    compile-time memory, so both backends materialize the form it had.
  - Found while landing R2603 (2026-11-25).
  - Depends on R2864 (Pliron materializes through the shared
    materializer, so the String arm changes in one place).
  - Model: Opus, Not Planned.

- [ ] **R2962 A literal divided by an alias of a `max` call does not
  fold**

  `comptime a = max(1, 8); comptime b = 256 // a` stops elaboration with
  "in `SIMD.__floordiv__`: unsupported monomorphization cannot resolve
  parameter `value`", where the pin folds `b` to `32`.
  - `comptime a = Int(8)` folds, as do `Int(256) // a`, `a // 2`,
    `256 * a`, and `a.__rfloordiv__(256)`, so the gap is the literal
    left operand of `//` over a value `max` returned (its result type is
    `type_of(x)` over `x: SIMD[dtype, _]`).
  - Probe: `Array.__init__(fill_with=)` in
    `stdlib/std/collections/array.mojo` annotates `comptime UNROLL_BYTES:
    Int = 256` for it; the pin spells `comptime UNROLL_BYTES = 256`.
  - Found while landing R2918 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2966 A `_` hole over a binder whose type has its own infer-only
  parameter leaves that parameter undefined**

  `comptime HookFor = DefaultHooks[_]`, over `struct DefaultHooks[target:
  Target]` where `struct Target[n: Int = 1, //]`, stops the program with
  "Undefined variable '$n_target'" at `Default.HookFor[Target()]`, where
  the pin prints the member.
  - The same alias over a `Target` without parameters runs.
  - The hole's binder takes `target`'s type, whose infer-only `n` binder
    is renamed `$n_target` and never declared beside it.
  - Probe: upstream's `DefaultPlugin.HookFor = DefaultPluginHooks[_]`
    (`stdlib/std/_plugin/_trait.mojo`), over `CompilationTarget[_mlir_value:
    _TargetType = _current_target(), //]`. The bundle spells
    `HookFor[target: CompilationTarget] = DefaultPluginHooks[target]`.
  - Found while landing R2919 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3033 A local `comptime` set or dictionary binding passed as a
  parameter argument is rejected as a dynamic value**

  The pin binds `f[S]()` over `comptime S = {4, 5}` and `def f[s:
  Set[Int]]()`, and Mojito stops with "cannot use a dynamic value in a
  parameter list".
  - The binding is a compile-time value (a frozen `Set` or `Dict`),
    but the parameter-argument resolution does not read it as one.
  - A display written in the bracket (`f[{1, 2}]()`) binds, and so
    does a `comptime` `List` binding.
  - Probe: `comptime S = {4, 5}` or `comptime S: Set[Int] = {4, 5}`, then
    `f[S]()` printing `comptime n = len(s)`: the pin prints `2`.
  - Probe: `comptime D = {"a": 1, "b": 2}` passed to `def f[d:
    Dict[String, Int]]()`: the pin prints `2`.
  - Found while landing R1414 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3722 A compile-time member of a parameter pack's element cannot be read**

  `Ts[i].N` over `*Ts: HasN`, where the trait declares `comptime N: Int`, is
  refused with "type 'TypeList[HasN, Ts]' cannot be indexed here".
  - Probe: `def pick[*Ts: HasN, i: Int]() -> Int: return Ts[i].N` prints the
    element's `N` at the pin.
  - Probe: the same read bound first, `comptime r = Ts[i].N`, and one through
    an alias, `comptime T = Ts[i]` then `T.N`, are refused alike.
  - Done when the three run and print what the pin prints.
  - Found while landing R3718 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Behavioral Divergences From The Pinned Mojo *(recurring — reopens at every nightly re-pin)*

Track: `divergences`.

- When the pinned nightly moves: re-pin [`docs/mojo-nightly.md`](mojo-nightly.md),
  re-probe [`conformance/parity.tsv`](../conformance/parity.tsv), and burn
  down the divergences (`parity.tsv` notes, and the `mojito-only` /
  `mojo-only` rows of `conformance/cases.tsv`).
- Rule: Mojito matches or subsets Mojo. An extension is *kept* only when it
  tracks an announced upstream direction (today: the `enum` and `union`
  declarations of upstream's enum proposal), is listed in [`docs/non-goals.md`](non-goals.md), and is
  re-probed at every re-pin; every other Mojito-only acceptance is a
  divergence on the ledger below, waiting to be withdrawn. Both keep their
  fixtures under `assets/extensions/`.
- The `a431ffa8af` re-pin (2026-11-01, Mojo `1.3.0.dev2026110105`)
  followed the window's renames and fixes in place: `ParameterList.length`,
  `is_ascii_whitespace`, the removed `Powable`, `CeilDivableRaising`, and
  `_Expable`, integer powers that abort on a negative exponent, the
  unordered `pop.cmp ne`, negative literal patterns, and an unread `if`'s
  `elif` call. Its unimplemented changes are R1817–R1830, and its one
  upstream regression is a probe
  (`var_case_rvalue_tuple_literal_sibling.mojo`), not an entry here.

- [ ] **R3891 Two nested `def`s of one name in one block are refused**

  Mojito reports "overloaded nested def". The pin makes them one overload set,
  as it does two module `def`s, and prints `3 5`.
  - Probe:

    ```mojo
    def outer():
        def choose(y: Int) -> Int:
            return y * 3
        def choose(y: Float64) -> Int:
            return 5
        print(choose(1), choose(1.5))

    def main():
        outer()
    ```
  - The refusal is in `Checker::declare_with_mutability` (`checker/scopes.rs`).
    Each `def` has a symbol of its own by its signature since R3882.
  - Two capturing ones of a name stay refused, as at the pin.
  - Found while landing R3882 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3892 A field of the value a subscript returns is refused as an argument**

  `len(w[0].v)`, where `__getitem__` returns a value, stops with "invalid checked
  program: place.Index is not emitted yet". The pin prints the length.
  - Cause: `Checker::designates_place` (`checker/places.rs`) asks whether the
    argument itself is a value getter's subscript (`is_owned_subscript`), and not
    whether the field's object is one. So the argument is borrowed as a place,
    where a field of a call's result (`len(mk().v)`, which runs) is a temporary.
  - Probe:

    ```mojo
    struct W:
        var c: C  # a struct with a field `v: List[Int]` and a `copy`
        def __getitem__(self, i: Int) -> C:
            return self.c.copy()

    def main():
        var w = W()
        print(len(w[0].v))
    ```
  - Probe: `show(w[0].v)` over `def show(xs: List[Int])` stops the same way, with a
    `__setitem__` or without one.
  - Runs: `w[0].v.__len__()` and `print(w[0].n)`, over an `Int` field.
  - R3469 is the same subscript's field read by reference, and R3466 its field
    written.
  - Found while landing R3607 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3885 A function that ends in a loop whose `else` returns is refused**

  Mojito reports "'f' does not return a value on every path". The pin runs it
  and prints `9 2`.
  - Probe:

    ```mojo
    def f(n: Int) -> Int:
        for i in range(n):
            if i == 2:
                return i
        else:
            return 9

    def main():
        print(f(1), f(5))
    ```
  - A `while` with the same `else` is refused too. With a `break` in place of
    `return i`, the pin refuses the function as well: "return expected at end
    of function with results".
  - Cause: `definitely_returns`, which the checker asks of a function's body,
    does not count a loop without a `break` whose `else` returns.
  - Add an `assets/ok` fixture and an `assets/type_error` one for the `break`.
  - Found while landing R3869 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3888 A `comptime if case` chain and a `comptime guard` are nested
  statements**

  The parser turns each into statements inside statements, so their errors are
  found in another order than the pin's. Upstream emits one `hlcf.comptime.if`
  for each (`parseIf`, `parseGuardStmt`).
  - Cause: `comptime_if_chain` (`crates/mojito-parser/src/parser/stmts.rs`) puts
    the rest of a chain in the `case _` of a `comptime match`, so a later
    condition is checked after an earlier body. `fold_comptime_guards` makes the
    statements after a guard its then-arm, which is checked before its `else`.
  - Probe: the pin reports `missing_third` first, where Mojito reports
    `missing_body`.

    ```mojo
    def f[t: Tuple[Int, Int], n: Int]() -> Int:
        comptime if case (1, x) = t:
            return missing_body
        elif n == missing_third:
            return 3
        return 0
    ```

  - Probe: the pin reports `missing_else` first, where Mojito reports
    `missing_rest`. `comptime guard case (1, x) = t else:` does the same.

    ```mojo
    def f[n: Int]() -> Int:
        comptime guard n == 1 else:
            return missing_else
        return missing_rest
    ```

  - Fix: keep a chain as one `ComptimeIf` whose branches may be
    `Condition::Case`, and drop `ComptimeMatch::if_case`. No program that runs
    changes its output.
  - Found while landing R3880 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3889 A `match` over an open subject without a `_` case does not warn**

  The pin warns "'match' is not exhaustive; add a '_' case" at a `match` over an
  `Int`, a `String`, or any other open subject that no case closes. Mojito warns
  only where it can name the missing cases.
  - Upstream: `checkCaseExhaustivityAndUnreachability` (`ExprPatterns.cpp`),
    where the space is `OpenCtors` or `LiteralSet`. Read there which subjects
    it leaves without a warning.
  - The lever is `Checker::match_coverage`
    (`crates/mojito-checker/src/checker/coverage.rs`).
  - Probe: `match 4:` with the one case `case 4: print("dec")`, and most of the
    matches in `assets/ok/match_literal_clusters.mojo`.
  - An `if case`, a `while case`, and a `comptime if case` report no coverage.
  - Found while landing R3880 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3876 A closure may declare a variable with the name of its capture**

  The pin refuses it with "invalid redefinition of 'total'". Mojito runs it and
  prints `4 3`.
  - Probe:

    ```mojo
    def main():
        var total = 3
        def add(y: Int) {total} -> Int:
            var total = total + y
            return total
        print(add(1), total)
    ```
  - Upstream declares a capture in the closure's own scope, so the `var` is a
    second declaration there.
  - Add an `assets/type_error` fixture.
  - Found while planning R3597 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3871 An implicit conversion reads every initializer of its target, where
  Mojo reads the `@implicit` ones alone**

  An initializer whose default converts to its own struct is refused as a
  recursive reference. The pin runs it, since the conversion never reads the
  overload that declares the default.
  - Probe: `struct S` with `@implicit def __init__(out self, v: Int)` and
    `def __init__(out self, a: Int, b: S = 3)` storing `a + b.v`. The pin
    prints `3` for `S(1, S(v=2)).v`.
  - Mojito reports "attempt to resolve a recursive reference to declaration
    'S.__init__'".
  - An initializer group registers whole (`Checker::serve_method_group`), so a
    read of any of its overloads is a read of all.
  - Add an `assets/ok` fixture.
  - Found while landing R3864 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3855 A `comptime` name bound to an origin parameter's `_subtree` is typed
  by a parameter nothing declares**

  `comptime s = o._subtree` in `def f[o: Origin]()` fails the dialects' verifier:
  "`lit.var_decl`: invalid use of parameter with no declaration `mut` of
  `Origin`". The pin runs it.
  - The declared type of `s` still names `Origin`'s own `mut`, where upstream's
    names the `mut` that `o` was declared with.
  - The verifier runs in a debug build. A release build runs the program.
  - Probe: `comptime s = o._get_owned_interior["a"]` in the same function runs in
    both builds.
  - Add an `assets/ok` fixture of the two forms.
  - Found while landing R3793 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3854 A `kgen.deferred` constant holds its attribute's text, where
  upstream's holds the attribute**

  Upstream parses the attribute where it is written, so a misspelled one is
  refused there. Here whoever reads the text finds the mistake, and an attribute
  nothing reads is never checked.
  - Probe: `#pop.fmf<fast>`, which `comptime_validation::mlir_attribute` checks by
    its prefix alone.
  - Probe: `#pop.atomic_ordering<monotonic>`, which has a class already
    (`pop::atomic`), but is read back from its text (`Ordering::of`).
  - Probe: `#kgen.cmp_pred<ne>`.
  - Done when `DeferredAttr` (`kgen/param/constants.rs`) holds an attribute.
  - Found while landing R3793 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3845 A `comptime assert` does not narrow the type of what follows it**

  At the pin, `comptime assert conforms_to(T, Deinitable)` gives a value of `T`
  moved after it a destructor. Mojito refuses the program, since no type
  narrows and only the asserts ahead of a value's first store are read.
  - Probe: `var x = mk[T]()`, the assert, then `_ = x^`, in `def g[T:
    Defaultable & Movable]()`. The pin runs it. Mojito says "'x' abandoned
    without being explicitly destroyed".
  - The stand-in is `Assumptions::assume_asserted` (`lit/assumptions.rs`).
  - Done when a value's type carries what an assert proved, and that function
    is gone.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3842 A store to a field copies the bits of a place that is not copyable**

  `g.t = h.t` over a `Tok` that is only `Movable` runs, and both owners then
  destroy the one value. The pin refuses it with "value of type 'Tok' cannot be
  implicitly copied".
  - `check_set_place` (`checker/statements.rs`) and
    `check_uninit_lvalue_assignment` (`checker/operators.rs`) ask a place for its
    copy only when its type is copyable. When that guard goes, both call
    `check_consuming` alone.
  - Without the guard the library does not package: `Tuple`'s own copy stores its
    storage this way ("cannot copy non-Copyable type 'Tuple[*Ts]'").
  - Probe: `g.t = h.t` is refused, as `xs[0] = h.t` and `p[] = h.t` already are.
  - Found while landing R3591 (2026-12-30).
  - Depends on R2028 (`Tuple`'s storage).
  - Model: Opus, Not Planned.

- [ ] **R3805 A sum over signed lanes other than `Int`'s has no canonical form**

  `Box[a - b + b]` over `a, b: Int32` is not `Box[a]`, where the pin takes one for
  the other.
  - `domain::int_domain` (`crates/mojito-dialect/src/kgen/param/domain.rs`) names
    the integer domains of `Int`, `UInt`, their storages, and `index`. A
    `Polynomial` is over one of them, so an `Int32`, an `Int8`, or a vector of
    lanes is added and multiplied by `opaque`, which collects no terms.
  - Upstream's `SIMDSubAttr::get` (`POPAttrs.cpp`) writes a difference over any
    signed dtype as `lhs + rhs * -1`, whose terms `ParamOperatorAttr::get`
    collects.
  - The coefficients wrap at the dtype's width, and a vector's constant is one
    value per lane.
  - Probe: `def f[a: Int32, b: Int32](var x: Box[a - b + b]) -> Box[a]: return
    x^`.
    With `UInt` for `Int32` both reject it.
  - Found while landing R3802 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3806 A folded builtin call keeps no source form, where upstream wraps it in
  a `SugarAttr`**

  A diagnostic shows the canonical form of a type argument, where the pin shows the
  expression as written. Upstream's `#kgen.sugar` (`KGENAttrs.td`) holds both, and
  a comparison reads the canonical one.
  - Mojito keeps a spelling on a struct value alone
    (`LITStructAttr::spelling`), so an operator that folds has none. The class
    then loses that field, as upstream's `#lit.struct` has none.
  - `boolean::construction_spelling` recovers the call a lane's `!=` folded from,
    a rule that a `SugarAttr` makes unnecessary.
  - Probe: `Tag[a != b]` over `Bool`s shows `Tag[a ^ b]`.
  - Probe: `Tag[(n == m) ^ b]` shows `Tag[b ^ n == m]`, which reads as another
    expression: `display::operator_precedence` binds a `Bool`'s `^` as `not`.
  - Probe: `Tag[d.is_floating_point() ^ b]` shows
    `Tag[b ^ DType.is_floating_point(d)]`, where the pin shows it as written.
  - Probe: `~a` over `a: SIMD[DType.bool, 4]` shows `a ^ [True, True, True, True] :
    SIMD[DType.bool, 4]`, where the pin shows `not a`.
  - R1718 is the same loss in a `where` clause's diagnostic.
  - Found while landing R3803 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3807 `&`, `|`, and `^` over more than one lane have no canonical form**

  `Box[a ^ b]` over `a, b: SIMD[DType.bool, 4]` is not `Box[b ^ a]`, where the pin
  takes one for the other.
  - `operator::arithmetic` (`crates/mojito-dialect/src/kgen/param/operator.rs`)
    has a canonical form for one `Bool` lane (`boolean::xor`,
    `boolean::lattice`). Any other operand goes to `opaque`, which neither
    flattens nor orders.
  - Upstream's `simplifyAssocOp` (`KGENAttrs.cpp`) flattens, orders, and folds the
    constants of every associative operator over a vector of a known width.
  - An operator over two `SIMD` values is also a node of its own, beside the one
    over their storages, so one lane has the gap too.
  - Probe: `~~a` is `a`, and `~v.ne(w)` is `v.eq(w)`, over one lane and over four.
  - Probe: `~v.eq(w)` is `v.ne(w)`, over one lane and over four.
  - Found while landing R3803 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3809 A type's triviality is a query of Mojito's own, where upstream reads a
  witness of the trait**

  `IsTriviallyCopyable[T]` over a type parameter is `mojito.type_is_trivial`
  (`TypeIsTrivialAttr`, `crates/mojito-dialect/src/mojito/param.rs`), a class
  upstream does not have.
  - Upstream's predicate is library code: `conforms_to(T, Copyable)` and the
    trait's member `__unsafe_is_trivially_copyable` (`std/traits/copyable.mojo`),
    which the compiler answers for a struct (`ASTType.cpp`).
  - So the class goes once the predicate is a `comptime` alias over a member read,
    which R2130 asks of its declaration.
  - Found while landing R3789 (2026-12-30).
  - Depends on R3662 (the predicates take the pin's names).
  - Model: Opus, Planned.

- [ ] **R3810 A type's unqualified name is a query of Mojito's own, where upstream's
  library splits a string**

  `_unqualified_type_name[T]()` over a type parameter is
  `mojito.unqualified_type_name` (`UnqualifiedTypeNameAttr`,
  `crates/mojito-dialect/src/mojito/param.rs`), a class upstream does not have.
  - Upstream's function (`std/reflection/type_info.mojo`) reads
    `#kgen.get_type_name` and takes what follows the last `.` of each name in it.
  - Closing it means bundling that body, beside the `Reflected` struct R324 asks for.
  - Found while landing R3789 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3811 A reflection query refuses a field name or a flag that is a parameter**

  `reflect[S].field_index[name]()` over `name: StringLiteral` and
  `reflect[S].name[qualified_builtins=q]()` over `q: Bool` run at the pin. Mojito
  reports "takes one String parameter" and "over a Bool that is not a constant".
  - The attributes hold an expression for both since R3789
    (`StructFieldIndexByNameAttr`, `StructFieldTypeByNameAttr`, `GetTypeNameAttr`).
  - `ReflectionQuery` (`kgen/param/type_value.rs`) still names a field by a
    `String` and the flag by a `bool`, and the checker reads the source for each
    (`reflection_field_name`, `qualified_builtins`, `checker/reflection.rs`).
  - Probe: `def at[S: AnyType, name: StringLiteral]() -> Int: return
    reflect[S].field_index[name]()` at `P` and `"y"`.
  - Found while planning R3789 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3812 The field count of a type that is no struct is refused**

  `reflect[__mlir_type.index].field_count()` prints 1 at the pin, and Mojito
  reports "requires a struct type".
  - `reflection_value` (`crates/mojito-dialect/src/kgen/param/type_value.rs`) and
    `Checker::reflection_answer` (`checker/reflection.rs`) answer from a struct's
    fields alone.
  - Probe the pin first for `field_types()` and `field_names()` of the same type,
    and for what `assets/type_error/reflection_mlir_field_type_has_no_fields.mojo`
    pins.
  - Found while planning R3789 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3813 `!kgen.param` has forms of its own for a parameter, `Self`, and a
  member, where upstream's holds one expression**

  A type that is a parameter is `ParamTypeBody::{Binder, SelfType, Assoc}`
  (`crates/mojito-dialect/src/kgen/types.rs`), beside `Expr`, the one form
  upstream's type has.
  - `Binder` is `#kgen.param.decl.ref` with its bounds beside it, which upstream
    reads off the reference's own type, a trait.
  - `SelfType` is the reference to a trait's own parameter `_Self`.
  - `Assoc` is `#kgen.get_witness` again, so a member's type has two spellings.
  - `Assoc` names no trait, where the witness does (`GetWitnessAttr`). So with
    `comptime E` in both `A` and `C`, a `Buf[T.E]` of `T: A & C` passed to
    `f[T: A]`, which the pin rejects, is accepted. Passed to `f[T: C]`, both accept
    it.
  - Probe: a value of type `T.E` itself converts at the pin whichever trait
    declares it (`canZeroCostConvertParamTypes`).
  - Start with `Assoc`, and split the rest off if one session cannot land all three.
  - Found while planning R3789 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3814 A member two bounds declare is read through one declaration, where
  upstream merges the two**

  With `comptime E: Movable` in `A` and `comptime E: Copyable` in `C`,
  `need_c[T.E]()` runs at the pin under `T: A & C`. Mojito refuses it.
  - The pin also rejects `T: A & C` when the two declare `K` at different types
    ("invalid redefinition of 'K'"). Mojito accepts the bound and reads `T.K` at one
    of the types.
  - `Checker::lookup_trait_value_member` (`checker/traits.rs`) gives back the last
    declaration by module and name, which is the one a witness names, and reads
    its type alone.
  - The lever: `merge_associated_requirement` (`checker/traits_support.rs`), which a
    trait's own bases go through, over the bounds of a composition.
  - Found while landing R3808 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3815 A value member of an associated type is refused**

  `T.E.K` in `def f[T: B]()`, over `comptime E: A` in `B` and `comptime K: Int` in
  `A`, prints 6 at the pin. Mojito reads `T.E.K` as a type and refuses it.
  - `type_member_value` (`checker/constraints.rs`) asks for the bounds of a
    parameter by `type_binder`, where `refined_bound` already answers for an
    associated type.
  - Probe: with `E: A & C` and `K` in both traits, `Buf[T.E.K]` passes to a function
    that takes it through `C` and not to one that takes it through `A`, as a
    parameter's own member does.
  - Found while landing R3808 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3796 An unknown compile-time value carries a token, where upstream's
  `#kgen.unknown` carries none**

  `HoleAttr` (`crates/mojito-dialect/src/mojito/param.rs`, `mojito.hole`) is a
  value nothing is known of, such as an unbound width, with a number that keeps
  it equal to no other. Upstream has one `UnknownAttr` per type.
  - Name a value the check solves later by a declared parameter, as upstream's
    inference does, and any other unknown by `UnknownAttr`.
  - `order::same` must then answer that an unknown is not the same as itself
    where a caller asks whether two values agree.
  - Done when `HoleAttr` is gone.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3797 A question about the types of a pack is an attribute upstream does
  not have**

  `TypeList`'s `all`, `any`, and `contains`, and the `_get_type_index` of
  `Variant`, are the classes `ParamListSatisfiesAttr`, `ParamListContainsAttr`,
  and `ParamListIndexOfAttr` (`crates/mojito-dialect/src/mojito/param.rs`).
  Upstream's library computes each.
  - `any`, `all`, and `contains` fold a predicate over the list with
    `ParamListReduceAttr` (`stdlib/std/builtin/variadics.mojo`).
  - The index is a function run at compile time
    (`stdlib/std/utils/variant.mojo`).
  - Done when the three classes are gone.
  - Depends on R1182 (the members are declared in the bundled library).
  - Model: Opus, Not Planned.

- [ ] **R3798 The size, the count, and the index of a parameter list are `Int`,
  where upstream's are `index`**

  `ParamListSizeAttr` is typed `Int`, and `ParamListGetAttr` and
  `ParamListTabulateAttr` take an `Int`
  (`crates/mojito-dialect/src/kgen/param/attrs.rs`). Upstream types all three
  `index` (`KGENAttrs.td`), and the library converts.
  - Done when each is `index` and the bundled library's `length` converts it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3833 The name of an interior origin is a `StringLiteral`, where
  upstream's is a `!kgen.string`**

  `Origin._get_owned_interior[name]` reads its binder's own value into the origin,
  where upstream's library passes the literal's string, and an origin holds a
  known name or index apart from a parameter's.
  - Upstream: `InteriorOriginAttr`'s `userName` and `OriginElementAttr`'s index
    are typed attributes (`LITAttrs.td`).
  - Typing the name `!kgen.string` alone stops the bundled library at "Undefined
    variable 'base_origin'". Look first at the two matches over a projection's
    parts in `crates/mojito-checker/src/checker/origins/binders.rs`.
  - Done when `PayloadTag` and `PayloadIndex` (`lit/origin.rs`) are deleted and
    `InteriorOriginAttr` and `OriginElementAttr` hold `ParamKey`s.
  - Found while landing R3790 (2026-12-30).
  - Depends on R3798 (an index is an `index`).
  - Model: Opus, Not Planned.

- [ ] **R3835 A union of origins keeps members that upstream's absorbs**

  Upstream's `OriginUnionAttr::get` answers the unsafe-any origin for a union that
  holds one, drops a member that a subtree in the union covers, and types the
  union of nothing immutable. Mojito's `origin::union`
  (`crates/mojito-dialect/src/lit/origin.rs`) drops an element below another
  member alone, and types the union of nothing mutable.
  - Probe: `origin_of(x, UnsafeAnyOrigin[mut=False])` is `ImmUnsafeAnyOrigin` at
    the pin. Mojito stops at "Undefined variable 'origin_of'", since it reads no
    origin value beside a place there, so that is the first step.
  - Probe: `print(origin_of().mut)` prints `False` at the pin and is the same
    error here.
  - Probe: a pointer over `origin_of(S, origin_of(xs)._get_owned_interior["element"])`,
    with `comptime S = origin_of(xs)._subtree`, converts to one over `S` at the
    pin.
  - Pin the rule with cases of `origin::union` beside
    `crates/mojito-dialect/src/lit/origin/tests.rs`, and refuse a union it would
    not build in `OriginUnionAttr`'s verifier.
  - Found while landing R3790 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3799 A tabulated list holds its element, where upstream's holds a
  generator**

  `ParamListTabulateAttr` holds an expression that names the position by a
  `ParamIndexRefAttr`, and is itself the scope of that reference. Upstream holds
  a generator of one parameter, which it applies to each position.
  - Done when the attribute holds a generator and no reader treats a tabulation
    as a scope of its own (`transforms/verify_parameters.rs`,
    `kgen/parameter_replacer.rs`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3801 An application lists its callee's compile-time parameters among its
  operands, where upstream's callee symbol binds them**

  `f[3](7)` is an `apply` of `f` to `3` and `7`, and its callee is typed as a
  function of both. Upstream's callee is `#kgen.func.symbol<@f<3>>`, and the
  operands are the runtime arguments alone.
  - `struct_value::apply` (`crates/mojito-dialect/src/kgen/param/struct_value.rs`)
    types the callee from the operands it is given.
  - `Specializer::demand_application` (`native::mono`) splits the operands again
    by the callee's declaration.
  - Done when the symbol binds the parameters and the operands are the runtime
    arguments.
  - Depends on R3073 (a function symbol carries its type).
  - Model: Opus, Not Planned.

- [ ] **R3800 A parameter pack of `String` stays open in its instance**

  `def show[*vs: String]()` called as `show["b", "a"]()` stops with
  "`TypeList[vs.values.values]().length` stays open in the instance", and a
  `comptime for` over the pack with "is not decided by the instance". The pin
  runs both.
  - The instance is named for `ParameterList()`, so the pack's list is not bound.
  - A pack of `Int` or of `StaticString` runs.
  - Probe: the elements given as parameters of the caller fail alike.
  - Found while landing R3786 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3741 Two spellings of a function type that declares a parameter pack
  are one type, where the pin may tell them apart**

  The pin's error names the same type on both sides. Upstream spells a
  pack's hidden list parameter with a counter of the scope it is written in
  (`ASTDecl::mangleParamName`), and a function type's equality reads that
  name. Mojito's equality has no such counter, so it accepts the program.
  - Probe: `ap[body]()` over `def body[g: def[*ws: Int]() thin -> Int]() ->
    Int` and `def ap[f: def[g: def[*ws: Int]() thin -> Int]() thin ->
    Int]()` is rejected at the pin and runs in Mojito.
  - Probe: `Box[C]()` passed to `def show[n: Int](b: Box[def[*ws: Int]()
    thin -> Int])`, for a module-level `comptime C` spelled the same, is
    rejected at the pin and runs in Mojito.
  - Two spellings written in like scopes are one type on both sides.
  - Check first whether a re-pin accepts the probes. If it does, delete this
    entry.
  - Found while landing R1768 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3746 A `_` inside an argument type's generator application leaves a
  partial binding, where the pin makes it a parameter of the function**

  `def show(b: Foo[3, Rows[3, _]])` over `struct Foo[n: Int, G: __generator_type[b:
  Int] Array[Int, n]]` and `comptime Rows[a: Int, b: Int]` runs in Mojito. The pin
  rejects it: "'Foo' parameter 'G' has '__generator_type[b: Int] Array[Int,
  Int(3)]' type, but value has type 'Array[Int, Int(3)]'".
  - The pin reads `Rows[3, _]` there as the application to an unnamed parameter,
    so its type is the generator's result. In a call's bracket or a `comptime`
    initializer the same spelling is a partial binding, on both sides.
  - Probe: the same argument inside a function type, `comptime A = def[n: Int](x:
    Foo[n, Rows[n, _]]) thin -> Int`, is rejected at the pin and runs in Mojito.
  - Probe: so is one that applies a generator parameter, `x: Foo[n, G[n, _]]` over
    `G: __generator_type[a: Int, b: Int] Array[Int, a]`.
  - Found while landing R2144 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3655 `enum` and `union` are still ordinary names**

  Upstream made both declarations official on 2026-12-11 (`d96cf4d82b3`,
  `d387ee24ce1`), and the words are now keywords: `var enum = 3` is an error
  at the pin. Mojito treats them as contextual keywords.
  - A method or a backquoted name may still be spelled `enum` or `union`.
  - The pin accepts one case per line. `case red, green, blue` is an error
    there and runs in Mojito, so its fixtures under `assets/extensions/` need
    respelling.
  - The pin still accepts `__enum` and `__union` as deprecated spellings.
    Mojito need not.
  - Update `docs/grammar.md` §enum_def, `docs/features.md`, `AGENTS.md`
    invariant 1, and `docs/non-goals.md` when the extension is gone.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3656 An `enum` derives the wrong set of conformances**

  At the pin every enum is `ImplicitlyCopyable`, `Equatable`, `Hashable`, and
  `TrivialRegisterPassable` without declaring it, and never `Comparable`. In
  Mojito `C.red == C.green` needs `Equatable` spelled, and `enum
  C(Comparable)` derives `<`.
  - `Writable` is derived only where declared, on both.
  - The fixtures that list the derived traits or compare with `<` are under
    `assets/extensions/ok/enum_*.mojo`.
  - Found at the 2026-12-25 re-pin.
  - Depends on R3655.
  - Model: Opus, Not Planned.

- [ ] **R3657 Pattern matching uses three traits the pin does not have**

  Mojito's `SumType`, `EnumLike`, and `UnionLike` come from the enum proposal.
  The pin shipped one trait, `EnumLike`, in `std.builtin._enum` and outside
  the prelude, so a program written against either set is rejected by the
  other compiler.
  - The pin's members are `_get_enum_discriminant`,
    `_unsafe_get_enum_payload`, and `_enum_is_exhaustive`, with every case's
    payload listed as a `Tuple`.
  - `Optional`, `Bool`, and `FastMathFlag` conform to the pin's trait too.
  - With it, `case .some(x)` over `Optional[Tuple[]]` can bind `()`, which
    `docs/non-goals.md` records as rejected.
  - The fixtures are
    `assets/extensions/ok/{enum_like,union_like,match}_*.mojo`.
  - R1407 and R1408 port the library side of the same file.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3658 A `bool` vector takes a byte per lane in memory, where the pin
  packs bits**

  `size_of[SIMD[DType.bool, 8]]()` is 1 at the pin and 8 in Mojito. Since
  upstream `0ae552ff503` a bool vector takes one bit per lane, rounded up to a
  byte. A scalar `Bool` is still one byte.
  - This changes the native layout, so `docs/native-abi.md` states it and it
    joins R18's ABI bump if the runtime reads one.
  - `assets/ok/pointer_byte_view_kept_bytes.mojo` prints `128 112` at the pin
    where Mojito prints `13 112`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3659 `pop.cast` to `bool` truncates, where the pin compares with
  zero**

  Since upstream `551b1fd8cd0` a cast to a `bool` lane is `x != 0`, so `[0, 4,
  5, -1]` becomes `[False, True, True, True]`. Mojito keeps the low bit and
  gives `[False, False, True, True]`.
  - `SIMD.cast` then needs no `bool` special case, and upstream removed them
    (`5b1b6de5599`).
  - `assets/ok/mlir_pop_max_min_bool_casts.mojo` prints the difference.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3631 `List` has a `remove` method the pin's `List` lacks**

  Problem: `xs.remove(2)` over a `List[Int]` runs in Mojito, and the pin
  rejects it: its `List` declares no `remove`.
  - Lever: `List.remove` in `stdlib/std/collections/list.mojo`. Withdraw it
    with the fixtures and `docs/features.md` text that use it. `Set.remove`
    stays.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3521 A method named `__moveinit__` or `__copyinit__` is taken as the
  struct's move or copy initializer**

  A `Movable` struct whose `def __moveinit__(out self, deinit take: Self)`
  prints runs it at `var b = a^`. At the pin the two names are ordinary
  methods, and the body's `self.n = take.n` is rejected with "'None' has no
  attributes". The pin's spellings are `def __init__(out self, *, deinit move:
  Self)` and `def __init__(out self, *, copy: Self)`, which Mojito takes too.
  - `Checker`'s member table keys both spellings by the old names, which are
    also the symbols of the synthesized members. Reject the written name and
    keep the symbol.
  - Probe: the copy spelling is accepted by the check and then fails in the
    emitter, "call.keywords is not emitted yet".
  - Sites: snippets of `tests/vm_test.rs`, `tests/checker_test.rs`, and
    `tests/overload_rejection_test.rs` spell them. No fixture under `assets/`
    does.
  - Found while landing R3507 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3682 `i != i + 1` is proven, where the pin leaves it undecided**

  `need[i, i + 1]()` over `where i != j` runs from a generic body, where the
  pin says "lacking evidence to prove correctness".
  - Cause: `comparison` (`crates/mojito-dialect/src/kgen/param/comparison.rs`)
    decides an integer `==` whose sides differ by a constant. The pin keeps it,
    and folds only equal operands.
  - `Checker::any_proven_unequal` (`checker/origins/exclusivity.rs`) skips
    such a fold by hand, which this makes unnecessary.
  - Probe: `need[i, i]()` over `where i + 1 != j + 2`.
  - Found while landing R3646 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3492 A compile-time operation on an `IntLiteral` and a
  `FloatLiteral` folds, or fails to, unlike the pin**

  `comptime v = 2 < 3.5` and `2 == 2.0` run and print `True`, where the pin
  rejects both with "function instantiation failed". `7 // 2.5`, `7 % 2.5`,
  and `2 ** 2.5`, which the pin rejects the same way, fail with "read of
  uninitialized memory" on the VM and print `0` natively.
  - The other order has one gap: `2.5 ** 2` prints `6.25` at the pin, fails
    on the VM, and prints `0.0` natively. `//`, `%`, `<`, and `==` match.
  - Cause: `fold_infix` (`crates/mojito-dialect/src/kgen/param/scalar.rs`)
    decides which mixed operations fold. At the pin the declared operators
    do: `IntLiteral` takes a `FloatLiteral` for `+`, `-`, `*`, and `/`
    alone. An operation `fold_infix` does not fold passes the check as a
    constant nothing computes.
  - Report an operation that does not fold at the check, whatever the
    operands, so no constant reaches a body without a value.
  - Probes: `op_a` to `op_g`, `mix1`, and `fi_1` to `fi_6` in
    `/home/bpr/claude/probes/r3464/fx`.
  - Found while landing R3464 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3493 A tuple assignment does not initialize a variable declared
  without a value**

  `var y: Int`, `var z: Int`, then `z, y = 8, 9` and a read of `y` is
  rejected with "variable 'y' may be uninitialized", where the pin prints
  the values. `y = 9` alone is accepted.
  - Cause: the check drops a variable from its `uninitialized` set at a
    plain assignment only (`crates/mojito-checker/src/checker/statements.rs`),
    never at a name leaf of a destructuring assignment
    (`checker/destructure.rs`).
  - Probes: `un1` (two names), `un2` (a name beside `xs[0]`), `un3` (a
    parenthesized target), and `un4` (a `String`, and a call's tuple) in
    `/home/bpr/claude/probes/r3464/fx`.
  - Found while landing R3464 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3478 A register-passable walrus passed by address is read after
  the later operands**

  `print((n := 7), (n := 8))` prints `8 8` where the pin prints `7 8`: the
  call takes `n`'s address, where upstream passes a temporary holding the
  value the walrus yields.
  - Upstream's `BinOpNode::emitWalrus` yields a register-passable type's
    value, so nothing it yields is an lvalue. By value the emitter reads it
    where it is written (`CheckedOp::Named`'s `yields_value`).
  - Site: the checker follows a walrus to its target whatever it yields
    (`walrus_destination`, `place_path`, and `Checker::designates_place` in
    `crates/mojito-checker/src/checker/places.rs`).
  - Site: the emitter's call fill traces the loaded value back to the slot
    of `n`.
  - Tried and not enough: leaving such a walrus out of `walrus_place` and
    `designates_place`, and copying the loaded value.
  - Found while planning R3403 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3846 A walrus to a `ref` binding is refused**

  `ref r = x`, then `(r := 2)`, writes `x` at the pin, as `r = 2` does. Mojito
  reports "type mismatch for walrus assignment to 'r': expected ref[...] Int".
  - The check compares the value with the binding's reference type, where the
    assignment statement's reads through it (`checker/statements.rs`).
  - Lever: give the walrus the statement's rule for a reference binding, and
    `Emitter::write_through_binding` (`mojito-emit/src/stmts.rs`) for the store.
  - Probe: `print((r := 2) + 1)`, then `print(x)`, over `var x = 1` prints `3`
    and `2` at the pin.
  - Probe: over a `String`, `(r := String("b")) == "b"` holds, and `x` is `b`.
  - Probe: over a type that is not `Deinitable`, the pin says "value abandoned
    without being explicitly destroyed", which `check-lifetimes` will report.
  - Found while landing R3844 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3133 `conforms_to` over a raw `KGENParamList` answers `True`
  where the pin answers `False`**

  `conforms_to(_MLIR.KGENParamListType[Int], Copyable)` and the same for
  `AnyType`, `Writable`, and `TrivialRegisterPassable` print `True`. The
  pin prints `False` for each, as it does for any MLIR type
  (`__mlir_type.index`), though a `TrivialRegisterPassable` binder takes
  the list (R3025).
  - Lever: the compile-time `conforms_to` query's answer for a
    non-struct type, which for a raw list follows
    `mojito_dialect::conformance::modeled_declares`, the rule of what a bound
    accepts. Upstream's `#kgen.type_conforms_to_trait` answers `False`
    for a type that is not a struct.
  - Probe: `target/probes/R3025/conf6.mojo` (pin `False False False`,
    Mojito `True True False`).
  - Probe: `target/probes/R3025/conf5.mojo`.
  - Found while landing R3025 (2026-12-13).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3139 An MLIR literal struct answers `TrivialRegisterPassable`
  and the lifecycle traits item by item, where the pin's `!kgen.struct`
  holds each whatever its items**

  The pin passes `!kgen.struct<:param_list<type> L>` to a
  `TrivialRegisterPassable`, `RegisterPassable`, `ImplicitlyCopyable`,
  `Copyable`, or `Movable` binder for any `L`, `String` and `List[Int]`
  items or an open `AnyType` pack included. Mojito proves each only where
  every item does.
  - Cause: `kgen::types::StructType` is both the pin's `!kgen.struct` and the
    compiler-private `__RuntimeTuple` storage, whose copy Mojito derives
    from its items. `mojito_dialect::conformance::leaf_conforms` (the
    lifecycle arm) and `modeled_declares` (the register-passable arms) ask
    every item, and MIR's `copy_is_identity` has no `Tuple` case.
  - Lever: hold every lifecycle trait and `TrivialRegisterPassable`
    unconditionally, as `!pop.array` already does, once MIR copies the
    storage bitwise as `LowerLIT` copies a `!kgen.struct`.
  - Probe: `target/probes/R3135/b.mojo` (pin `trp` five times, Mojito
    `ref ref ref trp ref`).
  - Probe: `target/probes/R3135/c.mojo` (pin `True True True True True`
    twice, Mojito `False False False True True` for the `String` items).
  - Found while landing R3135 (2026-12-14).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2979 Returning `xs.__iter__()` as `T.IteratorType[o]` over
  `ref[o] xs` is rejected, where the pin accepts it**

  `def it[T: Iterable, o: Origin](ref[o] xs: T) -> T.IteratorType[o]:
  return xs.__iter__()` is rejected with "type mismatch for return:
  expected T.IteratorType[$mut_o, origin#3, origin#3], found
  T.IteratorType[$mut_o, origin_of(origin#3), origin_of(origin#3)]". The
  pin runs it over a `List[Int]`.
  - Mojito does not identify `origin_of(o)` with `o` for a `ref[o]`
    argument's own origin.
  - Found in the 2026-12-08 origins gate triage.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2974 An origin binder is solved through a `._subtree` projection**

  Mojito solves `Watch`'s `origin` binder from an argument of type
  `Pointer[Int, origin_of(a)._subtree]` passed to a `Pointer[Int,
  Self.origin._subtree]` field, where the pin leaves it unsolved and
  rejects the construction: "value passed to 'data' cannot be converted
  from 'Pointer[Int, origin_of(origin_of(a).subtree)]' to 'Pointer[Int,
  origin_of(origin_of(origin_of(origin)).subtree)]', it depends on an
  unresolved parameter 'origin_of(origin)'".
  - Probe: `assets/extensions/ok/subtree_pointer_generic_field.mojo`.
    On landing it moves to `assets/type_error` with an `agree` row.
  - The pin does not solve an origin binder through a projection or a
    conversion of it; R1916's `StringSpan[o]` probe is the same rule for
    `ImmOrigin(o)`.
  - Sites: the origin solving that matches a parameter's projected origin
    against the argument's
    (`crates/mojito-checker/src/checker/origins/solve.rs`).
  - Found while landing R2932 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2433 A value that is not implicitly trivially copyable is copied or
  moved across a non-default address space**

  Mojito accepts copying such a value out of a non-default address space,
  or copying or moving it into one, where the pin rejects both.
  - Probe: `var t = q[].copy()` over a `Pointer[Pair, ...,
    address_space=AddressSpace.shared]`, `Pair` only `Copyable`, fails at
    the pin with "non-implicitly trivially copyable value cannot be copied
    from a non-default address space". Mojito runs it.
  - Probe: `q[] = String("bye")` through a SHARED `Pointer[String]` fails
    at the pin with "value of type 'String' cannot be copied or moved into
    a non-default address space". The VM runs it and the native backend
    fails IR verification.
  - Lever: the checker's copy and assignment rules read the source or
    target place's space (`Checker::place_address_space`) and require
    `ImplicitlyCopyable` trivial copyability there.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2448 `pop.store` compares its operand with the pointer's element
  with origins erased, where the pin's verifier compares them whole**

  `same_element` (`checker/method_calls/pointer_ops.rs`) accepts an
  operand whose element differs from the pointer's only in an origin;
  `lit.ref.from_pointer`'s result check shares it, unprobed at the pin.
  - Probe: `__mlir_op.`pop.store`[…](Pointer(to=y), Pointer(to=p)._mlir_value)`
    over `var p = Pointer(to=x)` fails at the pin with "'pop.store' op
    failed to verify that pointer element type". Mojito runs it, printing
    `4 4` for `print(p[], x)` on the VM and `9 4` natively.
  - Lever: compare the operand and element types whole, as the MLIR
    verifier does, after checking that no bundled body relies on the
    erasure.
  - Found while landing R2405 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3476 `pop.load` and `pop.store` are not lowered to the ops they
  name**

  Upstream builds a `pop.load` or a `pop.store`. Mojito builds a pointer
  conversion and a `lit.ref.load` or `lit.ref.store`, and holds a store's
  operand in a slot of its own, which destroys it after the op.
  - Symptom: `_ = pop.load(p)` of a type with a destructor runs the
    destructor. At the pin the unused op is erased, and none runs.
  - Symptom: `pop.store(h.r, p)` and `pop.store(v, p)`, of a field or a
    named local without `^`, run and destroy the operand. The pin rejects
    the first ("'pop.store' op failed to verify that pointer element type")
    and crashes on the second.
  - A temporary or a `^` transfer as the stored operand behaves as at the
    pin.
  - Site: `pointer_op` (`mojito-emit/src/mlir_ops.rs`), and
    `Emitter::pointer_op` (`crates/mojito-emit/src/mlir_ops.rs`), which
    copies its shape for the emitter's oracle.
  - Lever: emit the two ops over the `!kgen.pointer`, and erase an unused
    `pop.load` before its result is destroyed, as `discard_pop_array_op`
    does for the `pop.array` ops.
  - Related: R2448 (the store's element types), R3095, and R3096.
  - Found while landing R3402 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3477 A borrowed value is copied into a `var` parameter of
  conditional type, which the pin rejects**

  Over `def keep[c: Bool](var v: Foo if c else Int)`, a call `keep[c](f)`
  under `comptime if c:` of a borrowed `f: Foo` copies `f` and runs. The pin
  says "cannot implicitly convert 'Foo' value to 'Foo'".
  - Both accept `keep[c](f.copy())`, and `keep[c](f)` when the parameter is
    `read`.
  - Lever: the checker's argument rule, where it converts a refined
    argument to the parameter's conditional type, should require an owned
    value for a `var` parameter.
  - Found while landing R3402 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2229 A compile-time evaluation inside a generic body prints
  where the pin prints nothing**

  `comptime x = f(k)` and `comptime if f(k) == 1:` in a `def g[k: Int]()`
  body print `f`'s `side` line under `mojito run`, while `mojo run` at
  the pin prints it nowhere, stdout or stderr.
  - The pin does print from a module `comptime` and from a parameter
    argument (`ctfe_module_comptime_prints`,
    `ctfe_parameter_argument_prints` match).
  - Fixtures: `assets/ok/ctfe_local_binding_reaches_print.mojo` and
    `assets/ok/ctfe_method_reaches_print.mojo`, whose header comments
    claim the pin prints; the assets sweep reports both as stdout diffs.
  - Lever: find which evaluation site the pin silences (a body's
    compile-time values are evaluated while the instance elaborates), then
    route only that site's output, then correct the two headers.
  - Ledger name: `ctfe-body-print`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2230 `reflect[T].name()` spells a struct-valued parameter as its
  construction, where the pin prints the value**

  `reflect[V[P(3, True)]].name()` prints
  `conforms_to_struct_valued_argument.V[P(3, True)]`, and the pin prints
  `conforms_to_struct_valued_argument.V[{3 : SIMD[DType.int, 1], True}]`.
  - Cause: since 51cc4fcbb an instance is keyed by the unevaluated
    application, and the `#kgen.get_type_name` printer
    (`mojito_dialect::reflected_names::reflected_type_name`) prints a closed
    application by its spelling.
  - Fixture: `assets/ok/conforms_to_struct_valued_argument.mojo`, which
    matched the pin before 51cc4fcbb and is now a stdout diff in the assets
    sweep.
  - Probe: `comptime if T == V[P(3)]` in `def f[T: AnyType]()`, called as
    `f[V[P(3)]]()`, stops with "unsupported comptime if condition … the
    instance does not decide", where the pin decides it, `False` for
    `V[P(4)]` included. `T == Atomic[Int]` stops alike, over the
    `StringSpan("")` its `scope` holds. The type comparison folds two
    constants, and a type that holds an application is none (found while
    landing R3732, 2026-12-27).
  - Probe: a vector argument is such an application. `reflect[V[SIMD[DType.bool,
    2](True, False)]].name()` prints the constructor's own arguments,
    `V[SIMD[DType.bool, 2]([True] : SIMD[DType.bool, 1], …, NoneType(None))]`,
    where the pin prints `V[[True, False] : SIMD[DType.bool, 2]]`, and
    `M[SIMD[DType.bool, 1](True)]` prints so where the pin prints `M[True]`
    (found while landing R3849, 2026-12-31).
  - Probe: `print(~m)` in `def inv[m: SIMD[DType.bool, 1]]()`, called as
    `inv[SIMD[DType.bool, 1](True)]()`, stops with "stays open in the instance",
    where the pin prints `False`. `inv[True]()` runs, its argument a constant.
  - Lever: evaluate a closed application argument before the name is
    printed or the types are compared, keeping the instance keyed by the
    application.
  - Ledger name: `reflect-name-struct-application`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2400 A `def` declaration spelling the `thin` effect is
  accepted, where the pin rejects it**

  The pin allows `thin` on a function type only ("function effect 'thin'
  must only be used on function types"), and the parser takes it after a
  declaration's parameter list too.
  - Probe: `def first(p: Int) thin -> Int: return p` checks and runs,
    printing `2` for `first(2)`, where the pin rejects the declaration.
  - Reject the effect where a `def` statement's signature is parsed, and
    keep it on `def(...)` function types (`docs/grammar.md`).
  - Found while landing R2358 (2026-11-19).
  - Ledger name: `thin-effect-on-def-declaration`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2199 An `__mlir_op` whose result type is not `RegisterPassable`
  is accepted, where the pin rejects it**

  The pin refuses an op result it cannot prove `RegisterPassable` ("cannot
  be returned directly from __mlir_op as it is not a 'RegisterPassable'
  type"), and `Checker::infer_mlir_op` (`checker/method_calls/mlir_op.rs`)
  types the result without asking.
  - Probe: `def second[*Ts: AnyType](*args: *Ts) -> Ts[1]` returning
    ``__mlir_op.`kgen.struct.extract`[index=Int(1).__mlir_index__()](
    args.get_loaded_kgen_pack())`` prints `2.5` for `second(1, 2.5)`; the
    pin rejects the extract, whose `Ts[1]` is only `AnyType`.
  - Ask the op's result type `RegisterPassable` (`register_passability`,
    `checker/traits.rs`) once per typed `__mlir_op`, and reject a
    `Possible` or `Excluded` answer with the pin's message.
  - Found while landing R1922 (2026-11-14).
  - Ledger name: `mlir-op-result-not-register-passable`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1817 With one caller, a function over `Optional[Pointer[Int, _]]`
  prints `None` for `p.value()[]`**

  A wrong-output bug: `process(Pointer(to=x))` over `def process(p:
  Optional[Pointer[Int, _]]): print(p.value()[])` prints `None`, where
  the pin prints `5`.
  - With a second call, or a `print(Bool(p))` before the read, Mojito
    prints `5`.
  - The `_` hole nested inside `Optional` is upstream's auto-parameterized
    origin, new at the `a431ffa8af` pin (the previous pin rejected it).
  - Probe: `conformance/probes/autoparam_nested_hole_single_caller.mojo`.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1916 The bundled `StringSpan` keeps a `mut` parameter where
  upstream's origin is always immutable**

  Upstream declares `struct StringSpan[origin: ImmOrigin]`, but the bundled
  one is `StringSpan[mut: Bool, //, origin: Origin[mut=mut]]`, so a view of
  a `var` carries a mutable origin.
  - The argument-exclusivity check (`record_carried_places`,
    `checker/origins/exclusivity.rs`) reads a `StringSpan`'s origin as
    read-only by name, so `print(s.strip(), s.lstrip())` is accepted, as at
    the pin; that special case goes with the port.
  - Done when the bundled declaration is upstream's and the name check is
    gone.
  - Probe: `g2("abcd")` and `g2(a)` over `def g2[m: Bool, //, o:
    Origin[mut=m]](s: StringSpan[o])` and a `String` `a` run here, where
    the pin rejects both ("it depends on an unresolved parameter
    'origin_of(o)'"): its `StringSpan[o]` spells `ImmOrigin(o)`, which no
    argument solves.
  - A bare `StringSpan` parameter declares a `mut`/origin binder pair,
    where the pin's declares one `ImmOrigin` binder.
  - Probe: `var u: StringSpan[origin_of(t)._get_owned_interior["bytes"]] = t`
    over a `var t` runs at the pin and is "type mismatch for variable 'u'"
    here, since the slot's `mut` is `True`.
  - The `rebind` in the bundled `String` initializer goes with the parameter.
  - Upstream's `StringSpan` stores one `_slice: Span[Byte, origin]` field
    and carries `@__transparent_wrapper`; the bundled one stores a pointer
    and a length, so it cannot, and `inline_cost` prices creating one
    where the pin's creation is no operation.
  - Probe: on landing, the bundled `print` takes back upstream's
    `values._write_to(buffer, sep=sep, end=end)` (`std/io/io.mojo`),
    which fails today ("no overload matches"): `sep`'s `mut` binder does
    not convert to `_write_to`'s `StringSpan[O3]`.
  - Found while repairing the 2026-11-04 overnight gate.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1915 Unpacking a non-implicitly-copyable value into a subscript
  or field target is accepted**

  Mojito accepts `outer[0], count = (fresh^, 2)` with `fresh: List[Int]`,
  where the pin rejects it as "List[Int] cannot be implicitly copied".
  - `destructure_into_place` checks the implicit copy only for a name
    target, never a subscript or field target.
  - `ownership_test`'s
    `indexed_and_variant_payload_replacement_invalidate_nested_interiors`
    relies on the acceptance and needs respelling with the fix.
  - Found while repairing the 2026-11-04 overnight gate.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1819 `with c:` copies a named context manager, where the pin
  enters and exits `c` itself**

  `with c:` over a local `c` copies it, so `__enter__(mut self)` mutates
  the copy, and a manager that is not `ImplicitlyCopyable` is rejected
  ("cannot be implicitly copied").
  - At `1.3.0.dev2026110105` a `with` over a reference to a manager no
    longer copies: an `ImplicitlyCopyable` manager prints no `copy`, and
    `c.n` reads `1` after an incrementing `__enter__`, where Mojito prints
    `copy` and `0`.
  - Lever: the HIR `with` lowering binds the manager by reference when the
    subject is a place, and materializes a temporary only for an rvalue.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1821 An integer literal to a negative literal power is a type
  error, where the pin computes a float literal**

  `print(2 ** -1)` and `(2).__pow__(-1)` fail ("invalid call to
  '__pow__': violated constraint"), where the pin prints `0.5`, and
  `(-1)**-3` is `-1.0`.
  - Upstream's `IntLiteral.__pow__` is two overloads selected by a
    `where` on the exponent's sign. The negative one returns the type of
    `1.0 / IntLiteral[base ** -exp]`, a `FloatLiteral`.
  - Port the negative overload to `stdlib/std/builtin/int_literal.mojo`
    beside the non-negative one. The pair differs only in its `where`
    clause, which R1172 owns.
  - Its signature reads `type_of(-exp)` (`IntLiteral.__neg__`, R1853) and
    divides a `FloatLiteral` by an `IntLiteral` (R1784).
  - Landing it deletes the `Pow` arm of `Checker::infer_infix`
    (`checker/operators.rs`) that reports a rejected `IntLiteral` pair's
    `__pow__` error instead of materializing it to `Int`.
  - Zero to a negative power is `nan`.
  - Found at the 2026-11-01 re-pin.
  - Depends on R1172, R1853, R1784.
  - Model: Opus, Not Planned.

- [ ] **R1830 Two initializers that differ only in their refined `out self`
  types are rejected, where the pin now selects by the result type**

  `def __init__(out self: W[2], *, two: Int)` beside `def __init__(out self:
  W[3], *, two: Int)` is rejected ("redefinition of function '__init__',
  cannot overload on return type"), where `1.3.0.dev2026110105` runs
  `W[2](two=7).v` and prints `7`.
  - `assets/type_error/refined_out_self_overload_on_result.mojo` pins the
    old rejection, and `conformance/assets-mojo-errors.tsv` carries it as
    `divergence`.
  - Probe: upstream's second `String` initializer of `StringSpan`, `(out self:
    StaticString, ref[ImmStaticOrigin] value: String)`, which cannot be added
    beside the one the bundled library has. Until then `StringSpan(S)` over a
    `comptime` `String` runs here, where the pin rejects it.
  - On the fix, move the fixture to `assets/ok` and drop its ledger row.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1797 An import alias of a library name the entry module also
  declares names the entry's own declaration**

  `from std.simd import Int8 as I8` beside the program's own `struct Int8`
  makes `I8(7)` construct the program's struct, where the pin's alias
  names the imported declaration.
  - Cause: `ModuleLoader` resolves the entry's imports to the library's
    bare linked names first, then renames every bare reference to an own
    declaration to `entry_item_name`
    (`crates/mojito-module/src/module.rs`), the import-resolved ones
    included.
  - Lever: rename the own declarations before the imports resolve, or
    resolve an import alias to a spelling the own-name rewrite skips.
  - Probe: the shape above, then `print(s.v, v)`, fails "does not conform
    to trait 'Writable'", where the pin prints `3 7`.
  - Probe: `from std.collections.list import List as L` beside an own
    `struct List`, then `L[Int]()`, fails "expects 0 type argument(s), got
    1".
  - Probe: `from std.simd import SIMD as V` beside an own `struct SIMD`,
    then `V[DType.int32, 4](7)`, fails "expects 0 type argument(s), got 2".
  - Probe: `from std.simd import Int as I` beside an own `struct Int`
    (reachable since R1792).
  - Found while planning R1792 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2739 A run-time read of a value parameter does not materialize
  it, so a non-`ImplicitlyCopyable` one crosses where the pin rejects it**

  `print(xs[0])` in `def show[xs: Array[Int, 3]]()` prints `1`, where the
  pin reports "cannot materialize comptime value of type 'Array[Int,
  Int(3)]' to runtime because it is not 'ImplicitlyCopyable'".
  - At the pin a value parameter is a compile-time value, and a run-time
    method call on it (`__getitem__`, `__len__`, `__iter__`) first
    materializes it by an implicit copy.
  - Mojito rejects that crossing only for a field read
    (`Checker::reject_field_crossing`) and a `comptime(...)` operand
    (`Checker::infer_template_comptime`); a receiver or a call argument of
    the binder itself takes the parameter's value with no check.
  - Probe: `print(len(xs))` over the same `xs` prints `3`; the pin rejects
    it alike.
  - Probe: `for x in xs: print(x)` prints `1`, `2`, `3`; the pin rejects
    it alike.
  - Probe: `var a = xs` is rejected as an implicit copy of a variable,
    where the pin names the materialization.
  - Probe: a local binding of a struct is the same crossing: `w[0]` over
    `comptime w: W = {n, n * 2}`, with `W` only `Copyable`, runs, where the
    pin rejects it.
  - The compile-time reads (`comptime n = len(xs)`, `comptime for x in
    xs`) run, as at the pin
    (`assets/ok/comptime_module_display_parameter_argument.mojo`).
  - Found while landing R1728 (2026-11-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3471 A local `comptime` initializer list is judged as a set display
  before its annotation is read**

  `comptime t: P = {C(1), C(2)}` in a body, over a struct `P` of two `C`
  fields, is rejected with "type 'C' for parameter 'T' does not conform to
  trait 'Hashable'", where the pin builds `P(C(1), C(2))` and prints `1` for
  `t.a.v`.
  - At the pin a brace list takes its annotation as its contextual type
    before its entries are typed.
  - The local binding's path (`comptime_validation.rs`, from
    `evaluated_display_binding` on) types the list with no expected type
    first, which makes it a set. Which step does so was not traced.
  - Module scope passes the annotation (`requested_binding`'s `expected`,
    `None` for `ConstantScope::Local`), so the same list runs there, as does
    a local `var`, and a local list whose entries are `Int`s.
  - Probe: `comptime t: Tuple[C, C] = {C(1), C(2)}` then `print(t[0].v)`
    prints `1` at the pin.
  - Found while landing R3438 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1749 A compile-time `Span` into compile-time memory materializes
  at run time, where the pin rejects it**

  `comptime s = c[1:]` over `comptime c = List([Float64(1.0), 2.0, 3.0])`,
  then `print(len(s))`, prints `2`, where the pin reports "use of a
  never-initialized interior reference 'ComptimeOrigin["element"]'".
  - Cause: `reject_display_crossing` (`checker/comptime_validation.rs`)
    rejects a crossing only for a collection or a non-`ImplicitlyCopyable`
    type, never for a value whose type's origin is compile-time memory
    (upstream's `ComptimeOrigin`).
  - Probe: `for x in s: print(x)` over the same `s` prints `2.0`, `3.0`,
    where the pin rejects it alike.
  - Probe: a module `comptime S = C[1:]` read as `print(len(S), S[0])`
    prints `2 2.0`, where the pin rejects it alike.
  - Probe: `comptime s = Span(c)` then `print(len(s))` prints `3`, where
    the pin reports "cannot materialize compile-time value of type
    'Span[Float64, ComptimeOrigin]' to a runtime value".
  - Passing the same value as a parameter (`g[s]()` over `def g[c:
    Span[Float64, _]]()`) and reading `c` in `g` runs at the pin, so the
    rule is the crossing's, not the type's.
  - Found while landing R1742 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1629 A `__getitem__(self, idx: Int)` accepts an `Indexer`, which
  the pin rejects**

  `s[Offset(3)]` over a user struct whose accessors take `idx: Int` prints
  the element, where the pin reports "invalid call to '__getitem__': value
  passed to 'idx' cannot be converted from 'Offset' to 'Int'".
  - Cause: `prepare_index_argument` (`checker/indexing.rs`) records an
    `__mlir_index__` normalization for any `Indexer` argument when an
    overload takes `Int` there and none takes the source type.
  - Upstream converts no subscript argument: a collection that takes a
    conformer declares it, as `List.__getitem__(ref self, idx:
    Some[Indexer])` does.
  - Fix: port those `Some[Indexer]` overloads to the bundled collections
    (`List`, `Span`, `InlineArray`, …), so
    `assets/ok/indexer_normalization.mojo` still runs, then delete the
    nominal arm of the normalization.
  - `SIMD`'s declared accessors already reject a conformer
    (`assets/type_error/simd_subscript_indexer.mojo`), since the
    normalization serves only a `StructType` receiver.
  - Found while landing R1561 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1735 A bracket argument binds across a parameter list's `/` or
  bare `*` marker, which the pin rejects**

  `f[1, 2]()` and `f[a=1, b=2]()` over `def f[a: Int, /, *, b: Int = 0]()`
  print `1 2`, where the pin reports "invalid call to 'f': unexpected
  parameter" and "unexpected keyword parameter 'a'".
  - Cause: `parse_type_params` (`parser/types.rs`) skips both markers, so
    `TypeParam` records no positional-only or keyword-only boundary.
  - `match_parameter_slots` (`mojito-ast/src/call.rs`) then binds a
    positional argument to any slot and a keyword to any name.
  - Probe: `def f[*, a: Int, /, b: Int]()` is accepted, where the pin reports
    "cannot specify '/' marker after '*' marker in parameter list".
    `Parser::parse_type_param_marker` refuses only a `//` there.
  - Fix: record the two boundaries on the parameter list, as a `def`'s
    run-time list records `keyword_only`, and have `match_parameter_slots`
    reject a positional argument past the `*` and a keyword before the `/`.
  - Probe: `v.slice[2, 1]()` over a `SIMD[DType.int32, 4]`, whose `offset`
    is keyword-only, runs here and is rejected at the pin.
  - Probe: `p.unsafe_bitcast[U=Byte]()` over a `Pointer`, whose `U` is
    positional-only, runs here; the pin reports "unexpected keyword
    parameter 'U'".
  - The `*` half is recorded already: the parser sets
    `TypeParam::keyword_only` after a bare `*` or a pack,
    `CompileTimeParam::keyword_only` enforces it for `BuiltinParam`
    lists (`Pointer`'s `address_space`), and a declared list's binder carries
    it. What remains is answering it from `DeclaredParam`'s
    `CompileTimeParam::keyword_only`, which still says `false`, plus the `/`
    boundary.
  - Found while landing R1673 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1615 A `for` over a bound declaring only `Element` iterates, where
  the pin requires `__iter__`**

  `for item in xs` over `C: Items`, a trait declaring `comptime Element` and
  no `__iter__`, runs in Mojito, where the pin rejects it: "'C' does not
  implement the '__iter__' method".
  - The checker's generic iteration accepts a bound naming an `Element`
    (`iteration_protocol`, the `ParamType` arm), not only one that is
    `Iterable`.
  - Pinned by `conformance/probes/for_over_element_only_bound.mojo`.
  - `abstract_element_copyability_derives_from_member_bounds` in
    `tests/checker_test.rs` uses the accepted form; rewrite it over an
    `Iterable` bound when this lands.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1498 A module outside the bundled library is rooted at its file
  stem, not its dotted name**

  Problem: `def f[T: Foo](var x: T): pass`, with `trait Foo` imported from
  `zpkg/aa.mojo` (`from zpkg.aa import Foo`), names `'Foo'` as the abandoned
  type, where the pin names `'AnyType'`.
  - Upstream orders a composition's traits by fully qualified symbol
    (`sortAndDeduplicateTraitSymbols`), rooted at the module's dotted name
    (`zpkg.aa`), so `zpkg` sorts after `std`.
  - `module_symbol_path` (`checker/traits.rs`) reads only a statement's
    stamped file path, which names the dotted module for a bundled module
    and the entry module (its stem) alone.
  - The lever: the linker's `rooted_module_name` knows each loaded module's
    dotted name; stamp or carry it beside the path.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1499 `@explicit_destroy` on a `trait` does not parse**

  Problem: `@explicit_destroy("baz must be closed") trait Baz: pass`
  stops with "a decorator must precede a 'def' or 'struct'", where the pin
  accepts it and names `baz must be closed` when a `T: Baz` value is
  abandoned.
  - Upstream sets the trait's `LinearTypeErrorMsg` from the decorator
    (`DeclResolution.cpp`), and rejects it on a trait conforming to
    `Deinitable`.
  - `Checker::linear_trait_message` (`checker/traits.rs`) gives every trait
    the default `unhandled explicitly destroyed type '<Trait>'`; it would
    read a message `TraitInfo` records.
  - Probe: `def f[T: Baz](var x: T): pass` with the trait above.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1128 `main()` may raise only `Error`**

  Problem: `def main() raises StopIteration:` is accepted and traps at run
  time, where the pin rejects the declaration ("'main()' can only raise
  'Error'; remove the explicit error type").
  - `assets/runtime_error/pliron_raise_iter_stop_unhandled.mojo` pins the
    native unhandled-error text through exactly this spelling; once `main`
    rejects a typed `raises`, a helper raises `StopIteration` and `main`
    lets it escape through a plain `raises`, or the fixture retires.
  - Ledger: `conformance/assets-mojo-errors.tsv` carries the fixture as
    `skip` with the pin's complaint.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1130 A t-string reads its interpolations when it is written**

  Problem: `var t = t"x={x}"` then `x = 2` then `print(t)` prints `x=1` in
  Mojito, which snapshots each interpolation at creation, where the pin
  prints `x=2`: its `TString` holds references into the origins it is
  parameterized on and formats what they hold at write time.
  - The previous pin printed `x=1` too, so this is the window's change;
    `assets/ok/tstring_lazy.mojo` is the ledger row (`one-off`), and
    `conformance/parity.tsv` `types.string-literal-families` records the
    representation difference.
  - Probe: `print(t"{S(3).v}")` over an `S` printing in its destructor
    prints `del 3` before `3`. The pin's `TString` borrows the call
    temporary, so it lives until the `print` returns (`3`, then `del 3`).
  - Lever: an origin-parameterized reference pack on the bundled `TString`
    (`TString[origins, //, *Ts]`), which the capability ledger has long
    named as the missing shape.
  - It also ends `TString.__deinit__`, which destroys the copies it holds. The
    pin's holds none.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1144 A `var` case binding that is a named subject's last use stays
  a copy**

  Problem: `match t: case var b if guard(b.v): ... case _: ...` with no
  later use of `t` prints `copy 1`, two `del 1`s, then `guard 1` in
  Mojito, where the pin moves `t` into `b` and prints one `del 1` before
  `guard 1`.
  - The subject is bound to a hidden `$match` reference to `t`, and the
    case's `var b` copies from `t` inside the `match` region's case body.
  - `check_lifetimes/copy_destroys.rs` turns a copy into a move only when
    the source's `DropVar` follows the construction directly, and no scan
    reaches past a region op other than `try`; `t` dies after the `match`.
  - Over a temporary subject and a plain `var u = t`, the last-use copy
    already moves as at the pin
    (`assets/ok/match_binding_kinds_on_temporary.mojo`,
    `assets/ok/match_guard_copy_drop.mojo`,
    `assets/ok/implicit_copy_last_use_forwards.mojo`).
  - Probe: `conformance/probes/match_temporary_subject_survives_failed_var_case.mojo`,
    whose third `match` is this shape;
    `assets/ok/match_guards_and_var_bindings.mojo` reads the subject after
    every match to stay clear of it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1239 A `ref` binding of a temporary subject's element is
  mutable**

  Problem: `match (String("a"), 1): case (ref s, _): s += "!"` prints `a!`
  in Mojito, where the pin rejects the write ("expression must be mutable
  for in-place operator destination").
  - The pin reads a tuple or sequence element through `__getitem__` on the
    rvalue subject, so its `ref` result is immutable; a root `as` binding
    and a field projection stay mutable on both.
  - R1133 already reads an enum payload of a temporary immutably
    (`MatchSubject::rvalue`, `checker/patterns.rs`); tuple and sequence
    element reads need the same rule.
  - Ledger name: `conformance/probes/match_temporary_element_mutable.mojo`.
  - Found while landing R1133 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3843 `ref a, b = e` is a parse error without parentheses**

  Mojito reports "Expected '=' after the reference name" at the comma. The pin
  declares both names, as for `ref (a, b) = e`, which runs in Mojito.
  - `parse_ref_decl` (`crates/mojito-parser/src/parser/stmts.rs`) reads one name
    after `ref`, where `var a, b = e` reads a target list.
  - Probe: `ref a, b = h.t, h.n` reads both fields where they lie.
  - Found while landing R3591 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1225 A `var` or `ref` nested under a declaring target prefix
  declares a name**

  Problem: after `var [c, var d] = values` or `var (ref a, b) = pair`,
  Mojito declares `d` and `a`, where at the pin the nested convention
  declares nothing and a later use is `use of unknown declaration 'a'`.
  - The parser distributes the outer `var` to every leaf and keeps a
    leaf's own convention (`parse_target_item` in
    `crates/mojito-parser/src/parser/patterns.rs`), so the nested leaf
    becomes an ordinary declaration.
  - Lever: reject a nested convention when the prefix already declares;
    Mojito may reject what the pin only accepts unused.
  - Probe: `var (ref a, b) = pair; print(a, b)` runs and prints `1 2`,
    since `a` exists.
  - Probe: `for var (var a, b) in pairs: print(a, b)` runs, where the pin
    warns "nested 'var' or 'ref' patterns are redundant" and rejects the
    read with "use of unknown declaration 'a'"; the loop target shares the
    parser's distribution.
  - Found while planning R1136 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3472 The owner behind a view passed to an inner call lives until the
  statement ends**

  Problem: `both(sread(Box([9]).view()), two())`, where `view` returns a
  `Span` into `self`, `sread` takes it by `read`, and `Box.__deinit__`
  prints, destroys the `Box` after `both` returns. The pin destroys it when
  `sread` returns, before `two()` runs.
  - Probe: `print(len(Box().view()))` prints the length, then `gone`; the
    pin prints `gone` first.
  - A view read as a method's receiver (`Box([9]).view().__len__()`) and a
    `Pointer` argument both match the pin.
  - Cause: a register-passable view argument is anchored in an
    `$arg_loan_r` slot (`anchor_borrowing_argument`, `mojito-emit/src/calls.rs`) whose
    `KeepAlive` waits in `pending_argument_anchors` for the end of the
    instruction (`flush_argument_anchors`, `mojito-emit/src/stmts.rs`), not the
    end of the call that reads it.
  - The emitter does the same (`Emitter::flush_anchors`), so both change
    together, and `tests/emit_test.rs` keeps them equal.
  - Found while landing R3418 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1131 A temporary handed to an owning collector runs its move
  initializer**

  Problem: `idx(M(copy=k))` with `def idx(var *xs: M)` prints `i 9 1` and
  `del 9` in Mojito, where the pin prints `i 1009 1` and `del 1009`: the
  temporary is moved into the pack through `__init__(out self, *, deinit
  move: Self)`, and Mojito hands its storage over without a call.
  - Ledger name: `assets/ok/variadic_collector_forwarded_and_borrowed.mojo`
    in `conformance/assets-mojo-output-diffs.tsv` (`one-off`). The `^`
    transfers of named locals in the same fixture agree on both.
  - Both pins behave alike, so this is an unoracled Mojito divergence.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R606 A diagnostic names an entry declaration by its linked name**

  Problem: an error about the entry's own `struct List` says
  `'__module$$$main$$$List'`, where the pin says `'List'`.
  - The entry's declaration of a name the library links bare, a builtin
    identity, or a prelude name takes the entry module's linked name
    (`module::entry_item_name`), and the checker prints a struct's linked
    name as it is.
  - Library types leak the same way (`__module$list$List`).
  - Probe: the library `ContiguousSlice` and `StridedSlice` print as
    `__module$std$builtin$builtin$slice$ContiguousSlice` in every
    diagnostic (`assets/type_error/contiguous_slice_not_equatable.mojo`,
    `conformance/fixtures/slice_kind_does_not_widen.mojo`,
    `conformance/fixtures/strided_slice_has_no_bounds.mojo`).
  - Probe: an overload failure of a library function names its linked
    symbol: `max(2, UInt8(1))` reports "invalid call to
    '__module$std$math$math$max'" (`call_inference.rs` passes the linked name to
    `TypeError::BadCall`), where the pin says "no matching function in call
    to 'max'" (`assets/type_error/max_literal_first_mismatch.mojo`).
    `exp(SIMD[DType.int32, 2](1, 2))` and `log` over an integral dtype
    say '__module$std$math$math$exp' and '…$log' the same way
    (`assets/type_error/math_exp_integral_dtype.mojo`,
    `assets/type_error/math_log_integral_dtype.mojo`).
  - Probe: a t-string interpolating a value that is not `Writable`
    (`t"{P(1)}"`) reports "invalid call to
    '__module$std$format$tstring$__make_tstring'", and one interpolating
    a non-`ImplicitlyCopyable` place reports "invalid call to
    '__module$std$string$String'", where the pin says "no matching
    function in initialization".
  - Probe: `var x: OptionalReg[Int] = "a"` reports "expected
    `__module$std$collections$optional$OptionalReg[Int]`", since R607 links
    every bundled declaration but a bare lang-item row module-qualified.
  - The lever: diagnostics spell a type through `unqualified_type_name`,
    as runtime type names already do.
  - Found while landing R605 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1019 A user `Writer` receives other `write_string` calls than on
  the pin**

  Problem: `w.write(-23)` calls a user writer's `write_string` once with
  `-23` on Mojito, but three times (`-`, an empty string, `23`) on the pin,
  and `w.write(1.5)` makes one call on Mojito and four on the pin.
  - A writer that counts or frames its calls prints different output.
  - The bundled scalar `write_to`s write whole values, where upstream's
    write sign and digit pieces separately.
  - Fix: respell the bundled `Int` and float `write_to`s after
    upstream's, then promote a probe to an `assets/ok` fixture. `Bool`'s
    is upstream's since R1611, and `w.write(True)` writes `True` once, as
    at the pin.
  - Found while planning R1003 (2026-10-15).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R902 `read` is accepted as an argument name**

  Problem: `def same(read: Int) -> Int` compiles and runs, where the pin
  rejects it: "'read' was removed; use 'imm'" and "expected argument name".
  - Mojito accepts a program the pin rejects, so this is a divergence.
  - Ledger name: `read-argument-name`
    (`conformance/fixtures/read_argument_name.mojo`).
  - The fix rejects `read` in the parser's argument-name position with the
    pin's message, and moves the case to an `assets/parse_error` fixture.
  - Found while landing R789 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R925 A recursive `@always_inline` function is accepted**

  Problem: a reached `@always_inline` function that calls itself, directly
  or through other `@always_inline` functions, compiles and runs, where the
  pin rejects it: "function has recursive call to 'always_inline'
  function", with a note at the recursing call.
  - Mojito accepts a program the pin rejects, so this is a divergence.
  - Ledger name: `recursive-always-inline`
    (`conformance/fixtures/recursive_always_inline.mojo`).
  - The pin rejects plain, `nodebug`, and `builtin` alike, and only when
    the function is reached; `inline-parametric` already finds such cycles
    and keeps their calls.
  - Fix: report the cycle as an error when an elaboration root reaches it,
    and move the case to an error fixture.
  - Found while landing R784 (2026-10-14).
  - Probe: with the pre-elaboration passes off
    (`MOJITO_PRE_ELABORATION=0`), `f(3)` for a self-recursive
    `@always_inline` `f` now prints `3`: `always-inline` walks no spliced
    body again, as upstream's `inlineNode` does not, so the self-call stays
    a call rather than overflowing the compiler's stack (R3237).
  - Probe: the `inline-parametric` case `reaches_cycle_kept` pins the kept
    call of a self-recursive `nodebug` callee, a program the pin rejects;
    it moves to an error fixture with the fix. `recursive_kept` (R3361) is
    a cycle through a plain function instead, which the pin accepts.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R860 A `TrivialRegisterPassable` struct may define a copy
  constructor or `__del__`, or hold a non-trivial field, and a
  `RegisterPassable` one a move constructor or a memory-only field**

  Mojito accepts all three, and runs the user copy constructor and
  destructor, where the pin rejects each at the declaration.
  - The pin's errors: "trivial types must not declare explicit copy
    constructors", "trivial types must not declare '__del__' methods", and
    "all members of 'TrivialRegisterPassable' struct must themselves be
    'TrivialRegisterPassable'" (the trait's docstring in
    `std/builtin/value.mojo` states the same).
  - The checker should reject them where it checks a struct's declared
    conformances.
  - Once it does, `TypeDeclInfo::copy_is_identity` can trust the
    declaration and drop its `__copyinit__`, `__del__`, and field walk.
  - Pinned by `conformance/probes/trivial_register_passable_custom_copy.mojo`,
    `trivial_register_passable_custom_del.mojo`, and
    `trivial_register_passable_non_trivial_field.mojo`.
  - Probe (from R1396): `struct B[n: Int](Copyable, TrivialRegisterPassable
    where n > 0)` is accepted, where the pin rejects it: "conditional
    conformance to 'TrivialRegisterPassable' is not supported". Its erased
    instance `B[_REMOVED_ARG]` drops the row its concrete instances keep,
    so the VM's `build_structs` boxes every instance of a template whose
    instances disagree. That rule goes with the rejection.
  - Probe (from R1524): `struct C(Copyable, RegisterPassable)` with
    `__init__(out self, *, deinit move: Self)` runs the user move
    constructor, where the pin rejects it: "'RegisterPassable' types must
    not declare explicit move constructors".
  - Probe (from R1524): `struct S(Movable, RegisterPassable){s: String}`
    runs, where the pin rejects it: "all members of 'RegisterPassable'
    struct must themselves be 'RegisterPassable'".
  - Found while landing R838 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.
- [ ] **R1453 Bundled types do not declare upstream's `RegisterPassable`
  and `TrivialRegisterPassable`**

  Problem: `conforms_to(T, TrivialRegisterPassable)` is `False` in Mojito
  and `True` at the pin for a `StringSpan` or a `range(n)` result, and
  likewise for every bundled type whose upstream declaration lists one of
  the two.
  - `TrivialRegisterPassable`: `StringSpan`, `Layout`, `ErrNo`,
    `_CTimeSpec`, `StopIteration`, and the three `range` structs.
  - `RegisterPassable`: `EmptyOptionalError`, `OwnedPointer`, `TString`,
    `Allocation`, `ThinAllocation`, and `Variant where
    Ts.all_conforms_to[RegisterPassable]()`.
  - Cause: either declaration changes how the value passes natively, so
    the native ABI rows in `docs/native-abi.md` must follow, and the
    checker does not yet enforce `TrivialRegisterPassable`'s rules at a
    declaration (R860).
  - `Span` already declares `TrivialRegisterPassable`.
  - Found while landing R578 (2026-10-26).
  - Depends on R860 and R1226.
  - Model: Opus, Not Planned.

- [ ] **R1454 Bundled types lack the members and traits upstream's other
  declared conformances need**

  Problem: a few bundled types omit a conformance upstream's library
  declares, because the bundled type lacks the member the trait requires
  or the bundle lacks the trait, so `conforms_to` answers `False` where the
  pin answers `True`.
  - `Writable` (a `write_to`): `Layout`, `Allocation`, `ThinAllocation`,
    `OwnedPointer where T: Writable`, and `StringDict where V: Writable`.
  - `IterableOwned` on `Dict`: an owning `__iter__(var self)` and its
    iterator. Upstream's clause reads `KeyElement` (R237); `K: Deinitable`
    spells it meanwhile.
  - `Defaultable` and `Hashable where T: Hashable` on `Span`: an empty
    constructor and a `__hash__`.
  - `ReversibleRange` on the three `range` structs: the bundle has no such
    trait, so `reversed(range(n))` has an overload of its own
    (`stdlib/std/builtin/reversed.mojo`).
  - Probe: `comptime if conforms_to(T, IterableOwned)` at `T =
    Dict[String, Int]` holds at the pin, not in Mojito.
  - Found while landing R578 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R525 Materialization errors omit Mojo's contextual notes**

  The crossing diagnostic has one message where Mojo distinguishes a bare read from a call argument.
  - A bare read suggests `materialize`; a call argument suggests evaluating the whole call with `comptime`.
  - `TypeError` has no diagnostic-note channel.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R442 `TString` is in scope in user code, where the pin has no such
  name**

  Problem: `TString(*args^)` in a user `def` runs in Mojito, where the pin
  rejects it with "use of unknown declaration 'TString'".
  - The bundled `TString` struct is visible as a prelude name, though the pin
    keeps its t-string type out of the user's namespace.
  - No t-string needs the name: the checker calls `__make_tstring` by
    module path, so the prelude export only serves user spellings.
  - Found while landing R316 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R164 A trait method with a trailing `where` clause is accepted, though
  the pin does not support `where` on trait methods**

  Problem: a trait method declared with a trailing `where` clause (`def
  push[H: Movable](mut self, value: H) where conforms_to(H, Copyable): ...`)
  is accepted by Mojito and rejected upstream ("'where' clauses on trait
  methods are not supported", 2026-09-26).
  - A struct's witness of such a requirement is rejected as not matching
    the signature, with or without the same clause.
  - Pinned by `conformance/probes/where_on_trait_method.mojo`.
  - The lever is the trait-method arm of `check_trait`
    (`checker/traits.rs`), which compiles the clause onto the method's last
    binder.
  - Ledger name: `where-on-trait-method`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2041 A struct method's `origin_of(self)` result is not bound to
  its receiver, so a returned view of the wrong argument converts**

  `def make(ref value: Box, ref other: Box) -> View[origin_of(value)]:
  return other.view()`, over `def view(ref self) -> View[origin_of(self)]`,
  runs here, where the pin rejects it with "cannot implicitly convert
  'View[origin_of(other)]' value to 'View[origin_of(value)]'".
  - The method call's result type keeps `SelfOriginAttr` in its tail:
    `record_call_result_origins` (`checker/origins/actuals.rs`) records no
    view-return slot for the call, so `bind_call_result_tail` leaves it.
  - The same return through a free function (`mk(other)` over `def
    mk(ref b: Box) -> View[origin_of(b)]`) is rejected as at the pin.
  - Probe: the program above, which should fail to check.
  - Found while landing R1805 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R168 `String`, `List` and four other bundled stdlib types are not
  trivially movable in Mojito, though they are upstream**

  Problem: `IsTriviallyMovable[String]`, `IsTriviallyMovable[List[Int]]`,
  and the `MaybeUninit` conformances that follow from them are `False` on
  Mojito and `True` upstream.
  - Cause: six bundled stdlib types (`String`, `List`, `Array`, `Dict`,
    `Set`, `Optional`) declare an explicit `__init__(out self, *, deinit
    move: Self)` where upstream relies on the implicit bitwise move.
  - The predicate itself agrees on hand-written structs.
  - Deleting the six move constructors is the fix.
  - It hands every heap-owning move to the compiler-generated path on both
    backends, so the plan checks that path first.
  - Ledger name: `trivially-movable-stdlib-types`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R169 A `ref` binding to a register-passable value is accepted,
  though the pin rejects it for having no memory origin**

  Problem: a `ref` binding to a register-passable value is rejected upstream
  (`value of type 'Int32' doesn't have a memory origin in 'ref' binding`)
  but accepted by Mojito.
  - It covers `ref y = f()` for an `Int`-returning `f`, `ref y = a + 1.0`,
    and a SIMD lane read `ref lane = v[i]`, which binds a materialized copy
    of the lane `SIMD.__getitem__` returns.
  - Probe: `ref r = s[0]` over a user `__getitem__` returning `Int32`, and
    `ref q = t[1]` over one returning `Int`, bind a materialized copy, where
    the pin rejects both with the same text.
  - A memory-backed temporary (`ref x = make_list()`) is accepted by both.
  - The lever is the `StmtKind::RefDecl` arm in
    `crates/mojito-checker/src/checker/statements.rs`, whose
    `materialized_reference_actual` fallback materializes any value.
  - Pinned by `conformance/probes/ref_binding_register_value.mojo`.
  - Probe: `ref z = Int()` runs in Mojito, where the pin rejects it: "value
    of type 'Int' doesn't have a memory origin in 'ref' binding". A `match`
    already applies the rule to `case ref z` over a temporary subject
    (`bind_declaration` in `checker/patterns/emission.rs`, `TypeError::NoMemoryOrigin`,
    `assets/type_error/match_ref_binding_register_temporary.mojo`); add
    the plain form beside that fixture.
  - The lever is named, but the rejection reaches wide fixture fallout, so
    it wants its own pass with the fallout enumerated first.
  - Probe: `ref a = d.n` over a `var d: D[3]` with `struct D[n: Int]`,
    and `ref r = v.dtype` and `ref q = v.length` over a `var v` of
    `SIMD[DType.int8, 4]`, run in Mojito, where the pin rejects all three
    ("value of type 'Int' doesn't have a memory origin in 'ref'
    binding", with `DType` and `SIMDLength`). The same read through a
    call result (`ref r = make().n`, `ref q = make_vector().length`)
    already rejects, in the `RefDecl` arm, as a register-passable
    `MlirOpKind::ParamMember`.
  - Probe: `ref s = Span(List[Int](1, 2, __list_literal__=None))` runs and
    prints `s.mut` as `False`, where the pin rejects it: "value of type
    'Span[…]' doesn't have a memory origin in 'ref' binding". The parameter
    read form is already rejected
    (`assets/type_error/span_ref_binding_register_passable.mojo`).
  - Probe: `ref r = x if x > 0 else xs[0]` over an `Int` `x` and a `List[Int]`
    `xs` runs, as it does with a `Tuple` element or the call of a function
    returning `ref[a] Int` for either arm, where the pin rejects each with the
    same text. Over two names or fields (`x if c else p.a`), or over a `String`,
    both accept it. `Checker::selected_reference` (`checker/places.rs`) takes an
    arm's reference whatever expression gives it.
  - Ledger name: `ref-binding-register-value`.
  - Depends on R54, which wants the same fallback to materialize a literal
    for a `ref` parameter: the two must agree on what it may materialize.
  - Model: Opus, Planned.

- [ ] **R170 Writing a `Tuple` element (`t[0] = 9`) is rejected, though the
  pin's subscript is a mutable place**

  Problem: `t[0] = 9` on a `Tuple` runs upstream and prints `9`, while
  Mojito rejects it with "invalid assignment target: Tuple elements are
  immutable". Upstream's `__getitem__[idx](ref self)` returns `ref [self]`,
  so the subscript is a mutable place.
  - The rejection is a checker rule that predates the reference-returning
    `__getitem_param__` the bundled `std/builtin/tuple.mojo` now declares.
  - So the declaration and the rule disagree about the same hook.
  - Withdrawing it also decides `std/collections/pack_tuple.mojo`, whose
    accessor returns a copied value precisely to keep the write rejected
    (`self_hosted_pack_tuple_preserves_tuple_restrictions`).
  - Pinned by `conformance/probes/tuple_element_write.mojo`.
  - The lever is one rule, but making tuple elements writable changes what
    every tuple place means to ownership analysis.
  - The plan enumerates that fallout first.
  - Ledger name: `tuple-element-write`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R171 Four corpus fixtures compute different numbers from the pin at
  arithmetic edge cases such as an over-wide shift**

  Problem: four corpus fixtures compute different numbers from the pin,
  found by the 2026-09-12 stdout sweep and listed in
  [`conformance/assets-mojo-output-diffs.tsv`](../conformance/assets-mojo-output-diffs.tsv)
  under `arithmetic`.
  - The clearest is a shift past the bit width
    (`assets/ok/pliron_straightline.mojo`: `a << 65`, where the pin prints
    7 and Mojito 51102306).
  - The SIMD shift and floor-division fixtures disagree wholesale.
  - Also here: an out-of-range float-to-int cast.
  - `round()`'s half-way case left this list on 2026-09-13, when `round`
    became ties-to-even on both backends.
  - Each case needs the pin's rule established before Mojito's is changed.
  - `docs/native-abi.md` already defines some of them deliberately (wrapping
    overflow), so the plan decides which are bugs and which are recorded
    choices.
  - Ledger name: `native-arithmetic-edge-cases`.
  - `simd_floordiv_mod.mojo` differs only at `MIN // -1`, a lane the pin's
    compile-time fold makes `0` and Mojito leaves `MIN`. At run time the
    pin prints `-128` for an `Int8` lane, as Mojito does, and crashes
    (SIGFPE) on `Int`, so the fixture's row pins LLVM's undefined case,
    not a zero-divisor rule.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R981 A callable parameter's default naming a function declared
  later is rejected**

  Problem: `def g[f: def(Int) thin -> Int = double](x: Int)` declared
  above `def double` is rejected ("'double' has type undefined and is not
  callable") at the call `g(1)`, while the pin runs it.
  - Declaring `double` first makes it work, so the default is resolved
    against the functions declared so far rather than the module's.
  - Found while landing R910 (2026-10-15).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R175 A function-local `comptime` constant must be named in a nested
  `def`'s capture list, where the pin rejects naming it there**

  Problem: a function-local `comptime` constant read from a nested `def` is
  an ordinary immutable local in Mojito, so it must be named in the capture
  list. The pin treats it as a compile-time constant and rejects naming it
  there.
  - Mojito cannot simply stop requiring the capture: the constant has real
    storage in the outer frame and the lifted function has no binding for
    it.
  - The fix makes a folded `comptime` local a constant the lifted body can
    read.
  - That is a lowering change, not a scope-rule change.
  - Ledger name: `local-comptime-capture`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R177 A struct field pointing into an owned interior of a generic
  origin parameter type-checks, though the pin calls that interior
  never-initialized**

  Problem: a struct field typed `Pointer[T,
  Self.origin._get_owned_interior["tag"]]` over a generic origin parameter
  is accepted by Mojito. The pin parses the projection but calls the
  interior reference never-initialized, so the carrier struct does not
  type-check there at all.
  - Two `assets/ownership_ok` fixtures moved for it.
  - Upstream's owned-interior origins are real; what differs is which
    structs may name one.
  - The plan probes that rule before Mojito narrows.
  - Ledger name: `interior-generation-view-consume`,
    `interior-generation-view-drop`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R178 Mojito's `for` yields the iterable's `Element` where the pin
  yields the iterator's `Iter.Element`**

  Problem: Mojito's `for` yields the *iterable*'s `Element`, so one
  associated type serves a generic signature and the loop. The pin yields
  the *iterator*'s `Iter.Element` and will not convert between the two
  without an identity clause Mojito does not implement.
  - `assets/extensions/ok/iterable_associated_element.mojo` has no `main`.
  - Its `for` over a trait bound that declares only `Element` never
    compiled upstream.
  - Upstream, even a real `Iterable` bound abandons its `AnyType` iterator
    temporary.
  - Ledger name: `iterable-element-identity`.
  - Probe: the bundled `Iterable` (`stdlib/std/iter.mojo`) declares
    `comptime Element`, which the pin's does not, so `def first[C:
    Iterable](items: C, default: C.Element) -> C.Element` is accepted
    where the pin reports "'Iterable' value has no attribute 'Element'".
    Snippets in `tests/vm_test.rs` use that signature.
  - The bundled `List.__init__` from an iterable spells upstream's `for
    var value in iterable` and `rebind_var[type_of(self).T](value^)`, but
    its loop binds the iterable's `Element`, not the iterator's.
  - Probe: the same copying body in a user initializer, `for value in
    iterable: var element = value.copy()`, runs in Mojito, where the pin
    reports "'IterableType.IteratorType[...].Element' value has no
    attribute 'copy'".
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R179 Mojito's stdlib ships algorithm modules and owning-family
  container APIs that upstream does not have**

  Problem: two stdlib surfaces upstream does not have — `std.algorithms`,
  `std.collections.string_dict`, and the owning-family container APIs
  (`deinit_with`, `clear_with`, displacement-returning `insert`).
  - Two corpus fixtures moved to `assets/extensions/` for them.
  - Whether these leave or stay is a stdlib-shape decision, not a
    respelling.
  - Ledger name: `mojito-only-stdlib-algorithms`,
    `owning-family-container-apis`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R182 A struct's parametric `comptime` member over a bare
  parametric struct is not rejected at its use**

  Problem: `comptime ViewType[m: Bool, //, o: Origin[mut=m]] = View` inside
  `struct Box`, with `def view(ref self) -> Self.ViewType[origin_of(self)]`
  returning a view over `self.items`, passes the checker; the pin rejects
  the use with "'View[_]' is not concrete, use '[]' to bind missing
  parameters".
  - The member's parameters never reach `View`, so the return type is
    the unbound `View`. Spelled `-> View[origin_of(self)]` directly, the
    same return runs at both compilers
    (`assets/ok/return_origin_widening_field_view.mojo`).
  - The member is resolved by `resolve_parameterized_member`
    (`checker/type_resolution.rs`), which should reject a body naming a
    parametric struct without its parameters, as a module-level alias's
    application already stops (on its origin parameter).
  - Probe: the `Pointer`-field `View` of the fixture above, returned through
    `comptime ViewType[m: Bool, //, o: Origin[mut=m]] = View`, fails MIR
    verification ("holds an unsolved parameter, which cannot cross into
    MIR") where it should fail the check with the pin's text.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R183 `s[0]` on a `String` yields an `Int` where the pin yields a
  character, and two other texts differ from the pin**

  Problem: `s[0]` on a `String` yields a character upstream and an `Int` in
  Mojito (`assets/ok/nominal_string_indexing.mojo`, `h` against `104`).
  - Two smaller text divergences ride along in the same manifest under
    `one-off`.
  - The raised `DictKeyError` renders differently
    (`assets/ok/self_hosted_dict.mojo`).
  - Reflection prints `<unprintable>` upstream where Mojito prints the
    element types (`assets/ok/type_names_applied_elements.mojo`).
  - The subscript's element type is a declaration change in the stdlib's
    `String`.
  - The other two are texts to match.
  - Ledger name: `string-subscript-element`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R188 `sp[byte=i]` and `s[codepoint=i]` yield a byte value and a
  `Codepoint`, where the pin yields one-byte and one-codepoint views**

  Problem: `sp[byte=i]` reads the byte value in Mojito and returns the
  one-byte view upstream. `s[codepoint=i]` is a `Codepoint` in Mojito and a
  one-codepoint `StringSpan` upstream.
  - The same shape as `string-subscript-element` (R183), on the keyword
    subscripts.
  - Declaration changes in the stdlib's `String`/`StringSpan`.
  - Ledger name: `string-span-byte-index`, `string-codepoint-index`.
  - Probe: `s[byte=Int32(1)]` and `s[codepoint=UInt8(2)]` over a `String`
    match no overload, where upstream's `byte=` and `codepoint=` overloads
    take an `[I: Indexer, //]` binder and the pin prints `b` and `c`; the
    bundled ones take `Int` only (found while landing R1564, 2026-11-07).
  - Depends on R183, the same declaration change on the positional
    subscript.
  - Model: Opus, Planned.

- [ ] **R189 `String.split` returns owned strings where the pin returns
  views, so a piece read after its source grows runs only in Mojito**

  Problem: `String.split`/`splitlines` return `List[String]` in Mojito and
  owned-interior `StringSlice` views upstream. So `var parts = s.split("
  ")`, `s += "x"`, `print(parts[0])` runs in Mojito, where the pin reports
  "use of invalidated interior reference 's["bytes"]'".
  - Pinned by `conformance/probes/split_returns_owned_strings.mojo`.
  - `StringLiteral.split` forwards to `StringSpan.split`, so it returns
    `List[String]` too, where upstream's returns `List[StaticString]`.
  - An API shape change with display and iteration fallout across every
    `split` caller.
  - Ledger name: `split-returns-owned-strings`.
  - Probe: `Path.parts()` (`stdlib/std/pathlib/path.mojo`) returns
    `String`s for it, where the pin's returns views of the path (found
    while landing R2919, 2026-12-07).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R193 Two live interior references from `ref self` accessors on one
  owner are accepted, though the pin invalidates the first**

  Problem: `print(t.value_at(0), t.value_at(1))`, two `ref self` accessors
  returning an element's interior on one `var` owner, runs in Mojito and is
  rejected upstream ("use of invalidated interior reference
  't.entries["element"]'").
  - Pinned by
    `conformance/probes/interior_reference_two_live_accessor_results.mojo`.
  - The pin takes the second call as a mutable borrow that invalidates the
    first result.
  - A `List` subscript pair (`l[0], l[1]`) passes both.
  - Mojito records no conflict between the two results.
  - The lever is where a `ref self` call's interior reference meets a later
    mutable borrow of the same owner.
  - Found while deriving element-field reference results; not root-caused.
  - Ledger name: `two-live-accessor-interior-references`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R195 A `Pointer` type argument spelling a local's uninitialized
  interior origin is accepted, though the pin rejects it as a use**

  Problem:
  `unsafe_alloc[Pointer[Int, origin_of(a)._get_owned_interior["element"]]](1)`
  over a local `Array` runs in Mojito and is rejected upstream ("use of a
  never-initialized interior reference 'a["element"]'").
  - Pinned by
    `conformance/probes/pointer_type_argument_uninitialized_interior.mojo`.
  - The pin treats the spelled interior origin as a use of the local's
    interior, which nothing has initialized.
  - Mojito resolves the spelling to a place origin and checks no
    initialization of the interior.
  - Found while baking an interior-projected `Pointer` type argument into
    its clone (2026-09-28).
  - Probe: a method bracket argument spelling the interior,
    `h.get[origin_of(items)._get_owned_interior["element"]]()` over `def
    get[o: MutOrigin](self) -> ref[o] Int`, is accepted and reads `0`;
    the pin reports the never-initialized interior at the call.
  - Probe: `return
    Pointer(to=self.x).unsafe_origin_cast[origin_of(self)._get_owned_interior["element"]]()`
    in a `ref[o] self` method runs and prints `3`; the pin rejects the
    cast ("use of a never-initialized interior reference
    'o._mlir_origin["element"]'").
  - Probe: `def first(l: List[Int]) -> Span[Int, origin_of(l)._subtree]:
    return l[0:len(l)]` runs and prints `2` for `first(l)[1]`; the pin
    rejects the return ("use of a never-initialized interior reference
    'origin_of(l).subtree'").
  - Probe: the same result spelled through `comptime Sub[origin: Origin]
    = origin._subtree` as `Span[Int, Sub[origin_of(l)]]` fails in MIR
    verification with an unsolved `mut`; the pin rejects it alike.
  - Ledger name: `pointer-type-argument-uninitialized-interior`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R273 A runtime read of a symbolic `field_names()` binding in a
  generic body that is never called is accepted**

  Problem: `print(names[i])` over `comptime names = reflect[T].field_names()`
  in a generic `def` that no call instantiates runs in Mojito, while the pin
  rejects the template ("cannot materialize comptime value of type
  'Array[StringSpan[ImmStaticOrigin], ...]'").
  - An instantiated body is rejected as the pin does: the elaborator's
    crossing pass sees the closed list per instance
    (`assets/type_error/comptime_field_names_runtime_use.mojo`).
  - Source validation types `names[i]` and `len(names)` through
    `checker/reflection.rs::infer_reflection` without knowing whether the
    position is a runtime one; a compile-time binding or `materialize`
    operand reaches the same path.
  - Pinned by `conformance/probes/reflected_names_runtime_read_uncalled.mojo`.
  - Ledger name: `reflected-names-runtime-read-uncalled`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R349 Two packs in one parameter list are accepted**

  Problem: `def joined_len[*As: Movable, *Bs: Movable](a: Tuple[*As], b:
  Tuple[*Bs])` runs in Mojito, where the pin stops with "cannot have two
  '*' markers in the same parameter list".
  - A method's own pack beside its struct's pack is legal at the pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R350 `deinit` on a parameter that is not of `Self` type is accepted**

  Problem: `def take(self, deinit other: Lin)` on a struct other than `Lin`
  is accepted in Mojito, where the pin stops with "'deinit' must only be
  applied to arguments of Self type".
  - `Tuple.concat`'s `deinit other: Tuple[*OtherTs]` is the legal shape:
    another instance of the same struct.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R356 A generic `def` returning a concatenation of its own pack with
  itself is accepted**

  Problem: `def doubled[*Ts: ImplicitlyCopyable](t: Tuple[*Ts]) ->
  Tuple[*TypeList._concat[Ts.values, Ts.values]()]: return t.concat(t)` runs
  in Mojito, where the pin stops with "cannot implicitly convert
  'Tuple[*#kgen.param_list.concat(Ts.values, Ts.values)]' value to" the same
  spelling.
  - Mojito closes both lists to one canonical concatenation, so the result
    and the annotation are one type.
  - `flip`'s `Tuple[*Ts.reverse()]` result is accepted by both.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R404 A raising call in a compile-time collection literal is
  accepted**

  Problem: `comptime for x in [twice(n), n]:` over a `def twice(n: Int)
  raises -> Int` runs in Mojito, in a generic `def` or a method, where the
  pin stops with "cannot call raising function in collection literal".
  - A runtime list literal (`var l = [twice(1), 2]` in a raising body) is
    accepted by both.
  - Found while landing R400 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R408 A `Variant[*Self.Ts]` field is accepted over a pack not
  bounded `Deinitable`**

  Problem: `struct Box[*Ts: Copyable]` holding `var v: Variant[*Self.Ts]`
  is refused by the pin at the field: "field 'v' has non-'Deinitable' type
  'Variant[*Ts.values]'". Mojito accepts the declaration, and reports `'self'`
  abandoned from the destructor it writes for the struct.
  - `Variant` is `Deinitable` only where every alternative is, and the pin
    demands that of every field at the declaration.
  - Pinned by `conformance/probes/variant_pack_field_not_deinitable.mojo`.
  - Ledger name: `variant-pack-field-not-deinitable`.
  - Found while landing R4 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R425 A malformed literal `format` template aborts at run time where
  the pin rejects it at compile time**

  Problem: `"[{:>5}]".format(3)` and `"{} {}".format(1)` fail to compile at
  the pin, while Mojito compiles them and aborts when the call runs.
  - Upstream's `StringLiteral.format` parses its template at compile time
    (`_FormatUtils.format_to_comptime[StaticString(Self())]`) and fails a
    `comptime assert` with the parse error.
  - `StringLiteral.format` is upstream's body, but the bundled
    `_FormatUtils.format_to_comptime` in `stdlib/std/string.mojo` parses
    at run time and aborts with the same message; a path the run never
    takes is accepted.
  - Ledger: `format-literal-template-runtime`
    (`conformance/fixtures/format_literal_template_runtime.mojo`).
  - Lever: port upstream's `format_to_comptime`, whose `comptime result =
    compile_entries_runtime_no_raises[*Ts](format)` and `comptime assert`
    reject a bad template while the program compiles.
  - Found while landing R421 (2026-10-06).
  - Depends on R213.
  - Model: Opus, Not Planned.

- [ ] **R514 `rebind` between distinct structs of one lowered layout is
  rejected, where the pin accepts it**

  Problem: `rebind[S](x)` with `x: U`, where `U` and `S` each hold one
  `Int` field under any names, fails the instance in Mojito ("rebind input
  type 'U' does not match result type 'S'"), while the pin runs it by
  reference and by value.
  - The pin's `kgen.rebind` compares lowered KGEN types; Mojito's
    `discharge_rebinds` (`mono/rebind.rs`) compares checked types with
    `types_agree`, which is nominal.
  - The pin still rejects a different layout (`UInt` or `Float64` against
    `Int`, `String` against `S`), as Mojito does.
  - Following the pin needs a lowered-type identity in the elaborator,
    from `mojito_dialect::layout`, which judges the value and place forms
    alike.
  - A trivially register-passable struct of one field already agrees
    with that field's type in the elaborator
    (`TypeDeclInfo::translated_type`). Since R3136 the closed
    `rebind[Float32](…)` of a `!kgen.scalar<f32>` attribute,
    `rebind[Int](i._mlir_value)`, and `rebind[Bool](b._mlir_value)` print
    `inf`, `3`, and `True` on both backends, as at the pin. Both reject
    `!kgen.scalar<f32>` into `Float64`.
  - Pinned by `conformance/probes/rebind_layout_identical_struct.mojo`.
  - Probe: `discharge_rebinds` re-types an entry register that roots a
    rebind chain, which re-types the instance's receiver, typed by its
    entry (`View.as_imm$mono` in
    `assets/ok/rebind_across_origin_arguments.mojo`), where upstream's
    argument keeps its type; judging on lowered types leaves the root
    alone.
  - Ledger name: `rebind-layout-identical-struct`.
  - Found while landing R314 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R511 A negative literal index into an `Array` traps at run time
  where the pin rejects it at compile time**

  Problem: `var a = [1, 2, 3]; print(a[-1])` fails to compile at the pin
  ("constraint failed: negative indexing is not supported"), while Mojito
  compiles it and traps with "Pointer access out of bounds".
  - Upstream dispatches a subscript whose index is a compile-time constant
    to `Array.__getitem_param__[idx]`, whose `comptime assert` rejects a
    negative or out-of-range index.
  - Mojito's bundled `Array` has no `__getitem_param__`, and the checker
    never routes a constant subscript to one.
  - Pinned by `conformance/probes/array_negative_literal_index.mojo`.
  - Probe: `comptime q = [1, 2][i]` under `comptime for i in
    range(k)` in a method instantiated at `k = 5`
    (`assets/type_error/struct_method_per_call_clone_fails.mojo`) fails
    the instance through the run-time getter's bounds abort, where the pin
    fails the `__getitem_param__` constraint "index is out of bounds".
  - Ledger name: `array-negative-literal-index`.
  - R2043 waits on this: an `Array` display's subscript in a signature
    becomes an application once the getter exists.
  - Found while landing R274 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3462 A store through a getter's reference copies the new value
  before it destroys the old one**

  `l[0] = x` over a `List` of an `ImplicitlyCopyable` struct runs the copy
  initializer and then the old element's destructor, where the pin destroys
  the old element first and copies into its storage.
  - A store to a field, a local, or a `mut` parameter already runs in the
    pin's order; only the write through a reference a getter returns
    differs: the old element dies at the write, after the value's copy.
  - Probe: `l[0] = x` with a struct that prints in its copy initializer
    and destructor: the pin prints `del` then `copy`.
  - Probe: `l[0], n = t` over `t: Tuple[Loud, Int]`, and over a field of a
    temporary (`l[0], s = make(4).i.p`).
  - Sites: `write_subscript_reference` and the destructured place leaf in
    `mojito-emit/src/stmts.rs`, and their counterparts in
    `crates/mojito-emit` (`write_through` in `stores.rs`,
    `store_into_destination` in `destructuring.rs`).
  - Found while landing R3459 (2026-12-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1432 A closure's storage copies a `{var u}` capture once where it
  is built, where the pin copies it twice**

  A `def inner() {var u}` declaration and a lambda `{var u}` passed to a
  `F: def() -> Int` binder, over an `ImplicitlyCopyable` struct, each
  print `copy 4` once where Mojito builds the storage; the pin prints it
  twice, and once for an immediately invoked lambda, as Mojito does.
  - Upstream's storage `__init__` takes a copied capture as `ImmMem` and
    copies it into its field (`liftClosure`'s initializer,
    `emitStoreToLValue`); Mojito's synthesized `__init__` takes the
    capture's value once (`closure_storage`, `mojito-emit/src/stmts.rs`).
  - Root-cause the immediately invoked lambda's single copy at the pin
    before changing the initializer's convention.
  - Probe: `conformance/probes/closure_value_copies_its_storage.mojo`
    (`copy 4` twice on the value line at the pin, once on both backends).
  - Probe: `print(once(lambda {var u} -> Int: u.n))`, then `def inner()
    {var u} -> Int: return u.n`, over `u = Tracked(4)`.
  - Found while landing R1378 (2026-10-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1772 A bare `def(...)` run-time parameter type is a concrete
  function type, where the pin's is a closure trait**

  The pin reads a run-time parameter annotated `def(...)` with no `thin`
  as a trait, as it reads one on a field or an element;
  Mojito checks it as a function type and calls through it.
  - Probe: `def run(h: def(Int32) -> None)` called `run(show)` over `def
    show(v: Int32)` prints `3` here; the pin rejects the argument ("cannot
    be converted from 'def show(v: Int32) thin -> None' to 'def(Int32) ->
    None'") and the call in the body ("value cannot be converted from type
    value '$0' to an instance of '$0'").
  - Probe: the same parameter over a binder, `def run[d: DType](h:
    def(Scalar[d]) -> None)` called `run[DType.int32](show)`, passes the
    check and fails MIR verification ("argument 0 of 'run' has type
    def(Int32) thin -> None, declared def(Scalar[d]) -> None"), as does a
    method's `h: def(Scalar[Self.dtype]) -> None` on `C[DType.int32]`.
  - Reject the annotation at the parameter, as fields and elements are
    rejected; do not close `verify_call`'s declared types under
    the call's arguments, which would make the binder shapes run.
  - Found while landing R1767 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R567 A user `std/` directory merges into the bundled `std`, where
  the pin binds `std` to its library package alone**

  `from std.mine import mine` runs in Mojito when `std/mine.mojo` sits
  beside the entry file or under a `-I` root; the pin rejects it ("unable
  to locate module 'mine'") in both cases.
  - Mojito probes every root for the whole dotted path, so a user
    `std/x.mojo` also shadows the library's `std.x`.
  - Following the pin means binding the top-level `std` once, to the
    library package, before any user root is searched for its members.
  - Reproduce with a scratch directory holding `std/mine.mojo` and the
    importing file; no probe is checked in, since a `std/` beside the
    probes would reach every other probe's imports.
  - Found while landing R565 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R741 Mojito accepts `c^ + d^` as two transfers, which the pin
  rejects**

  Problem: `var s = c^ + d^` over a struct `__add__(var self, var other:
  Self)` runs in Mojito, where the pin lexes `^ +` as XOR followed by
  unary plus and reports "'M' does not implement the '__pos__' method".
  - `(c^) + (d^)` is the spelling both accept.
  - Probe: `conformance/probes/transfer_operand_before_infix_operator.mojo`.
  - Found while landing R730 (2026-10-13).
  - Depends on R1569, which parses unary `+`.
  - Model: Opus, Not Planned.

- [ ] **R815 Mojito accepts a `Dict` entry's key as its caller's bound,
  which the pin rejects**

  Problem: in a generic `def` whose `K` is `Writable`, `print(e.key)` over
  `d.items()` prints in Mojito, where the pin reports "an element of
  'values' with type 'K' does not conform to trait 'Writable'".
  - At the pin the field reads as `DictEntry`'s own `K`, bound by its
    `KeyElement`-shaped declaration; `d.keys()` or a copy into a `var kk: K`
    is accepted by both.
  - Probe: `conformance/probes/dict_entry_key_keeps_caller_bound.mojo`.
  - Found while landing R774 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R817 The prelude exports `Set`, which the pin's does not**

  Problem: `Set[Int]()` without an import runs in Mojito, where the pin
  reports "use of unknown declaration 'Set'; did you mean to import it
  from 'std.collections'?".
  - `stdlib/std/prelude.mojo` imports `Set`; upstream's prelude does not.
  - Removing it means adding `from std.collections import Set` to every
    fixture and bundled module that spells it bare.
  - Probe: `conformance/probes/set_without_import.mojo`.
  - Probe: `conformance/probes/optional_reg_without_import.mojo`.
    `OptionalReg` is a prelude name the pin's prelude lacks too ("did you
    mean to import it from 'std.collections'?").
  - Probe: `conformance/probes/is_trivially_without_import.mojo`.
    `IsTriviallyCopyable[Int]` runs without an import, since the checker
    recognizes the `IsTrivially*` spellings (`types::trivial_predicate_name`)
    whatever is in scope; the pin asks for `from std.traits import …`.
  - Found while landing R774 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2083 The bundled `Set` is backed by a `List`, where upstream's
  wraps a `Dict[T, NoneType, S]`**

  `reflect[Set[Int]].field_names()` yields `items`, where the pin yields
  `_data`, upstream's `Dict[Self.T, NoneType, Self.S]` field.
  - The set stores its `S: HasherBuilder` beside the list but never hashes
    through it; upstream's `Set` passes it to its `Dict`.
  - Lever: `struct Set` in `stdlib/std/collections/set.mojo`, whose
    membership, `remove`, and set algebra scan `items` linearly.
  - Probe: `reflect[type_of(s^.__iter__())].name()` over a `Set[Int]`
    names `_ListIterOwned[...]`; upstream's `IteratorOwnedType` is
    `_DictKeyIterOwned[downcast[T, KeyElement & Deinitable], NoneType, S]`,
    which the bundled `Dict` does not declare.
  - Found while landing R1906 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R851 A constant out-of-range shift runs instead of failing to
  compile**

  Problem: `print(UInt8(128) >> UInt8(9))` prints `64` in Mojito, while the
  pin fails to compile with "could not simplify operator shr(128, 9)".
  - The VM masks a lane shift amount to the lane width.
  - `param_expr::fold` refuses the shift, so `sccp` leaves it to the VM.
  - Matching the pin needs a compile-time diagnostic when a shift's
    constant amount is outside the lane width.
  - Its home is the folded `pop.shr` of a library `SIMD.__rshift__`
    (R1526).
  - Found while landing R846 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1089 A `raises` destructor is accepted where the pin rejects it**

  `def __deinit__(deinit self) raises:` checks and runs in Mojito, where
  the pin reports "destructor must not declare 'raises'".
  - Probe: a struct whose `__deinit__` declares `raises`, dropped in
    `main`.
  - The checker's method rules say nothing about a destructor's effect;
    drop elaboration (`LifetimeCheck::emit_destructor_calls`) writes the
    destructor's call with no raise contract, and Pliron rejects a raising destructor at the drop.
  - Reject the declaration at the check, with the pin's message.
  - Found while landing R1043 (2026-10-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1324 A struct over a place origin converts implicitly to one over
  an unsafe any-origin**

  `var box: Borrowed[MutUnsafeAnyOrigin] = Borrowed(Pointer(to=x))`
  compiles, where the pin rejects it: "cannot implicitly convert
  'Borrowed[origin_of(x)]' value to 'Borrowed[MutUnsafeAnyOrigin]'".
  - An `Untracked` slot accepts any bound origin too
    (`origin::coerces_to`): the pin rejects `var b: S[MutUntrackedOrigin]
    = S[MutUnsafeAnyOrigin]()`, which Mojito accepts (R2209's p5).
  - The two `Borrowed` rebinding tests of `tests/drops_test.rs` rely on the
    conversion. Respelling them with an explicit `unsafe_origin_cast` needs
    the owners kept alive first.
  - Probe: `var p: Pointer[Int, ImmUnsafeAnyOrigin] = Pointer(to=x)`, and
    `l.append(Pointer(to=x))` over a `List[Pointer[Int,
    ImmUnsafeAnyOrigin]]`, run here and are rejected at the pin (found while
    landing R3486).
  - Found in the 2026-10-24 overnight-gate triage.
  - Depends on R1323, which the respelled tests need.
  - Model: Opus, Not Planned.

- [ ] **R1510 `type_of`, `origin_of`, and `conforms_to` are names, where
  upstream lexes them as keywords**

  Problem: `def type_of(x: Int) -> Int` runs in Mojito, where the pin says
  "'type_of' cannot be used as a function name in this context".
  - Upstream: `kw_type_of`, `kw_origin_of`, and `kw_conforms_to` reach
    `ExprParser::parseMagicFunction`, which builds a `MagicFunctionNode`.
  - Mojito parses each as an `ExprKind::Call` (or `Type::TypeOf`) and
    matches the name: `build_ct`'s `type_of` arm, `build_ct_rest`'s
    `conforms_to`, and the parser's `origin_of`.
  - The lever: lex the three as keywords and give the AST one magic-call
    node.
  - Probe: upstream's address builtins are keywords too
    (`test/mojo-parser/decls/keyword_fn_names.mojo` rejects
    `def __get_address_as_uninit_lvalue()`), where
    `Checker::infer_address_builtin` and `check_uninit_lvalue_assignment`
    defer to any binding of the name.
  - Found while landing R1369 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2048 A builtin body passing an argument to a `read` parameter of
  a type that is not trivially register-passable is not rejected**

  The pin's fold binds a `lit.ref.immut` to such an argument and rejects
  it, before it judges the call, whatever type the call instantiates the
  parameter at.
  - Probe: `return Int(b)` over a `b: Bool` runs, where the pin says "does
    not support MLIR operation lit.ref.immut": `Int(b)` calls
    `__init__[T: Intable](out self: Scalar[target_dtype], value: T)`.
  - Probe: `return abs(n)`, `return abs(3)`, and `g(n)` over
    `g[T: AnyType](x: T)`, `g[T: RegisterPassable](x: T)`, or
    `g[T: Copyable](x: T, y: Int)` are rejected with "only supports calls
    to other '@always_inline("builtin")' functions", where the pin says
    "does not support MLIR operation lit.ref.immut"; `g[T:
    TrivialRegisterPassable](x: T)` takes the "only supports calls"
    message at both.
  - The lever: `Checker::passes_by_reference` (`checker/builtin_fold.rs`)
    judges the collector only. Extend `declared_collector` to the
    callee's declared parameter types and conventions (`MethodSig`, the bound
    `FuncType`), rejecting a `read` one that `passes_in_register`
    refuses.
  - That rule misjudges the six `Bool(__mlir_attr[...] : i1)` bodies of
    `stdlib/std/builtin/float_literal.mojo` until R2047 lands: the call
    resolves to `Bool.__init__[T: Boolable]`.
  - Found while landing R1991 (2026-11-08).
  - Depends on R2047.
  - Model: Opus, Not Planned.

- [ ] **R2049 A builtin body's callee is judged by the name the call
  spells, not by the overload the check resolves**

  `Checker::body_operations` (`checker/builtin_fold.rs`) flags a call
  before the check only when no overload of the spelled name is builtin
  (`calls_ordinary_function`, `calls_ordinary_method`), and the
  statement and operator rules judge the body's syntax before its body
  check, where the pin's fold walks the checked ops in order.
  - Probe: `return h(n, n)`, where `h(n: Int)` is builtin and `h(n: Int,
    m: Int)` is not, runs and prints `6`, where the pin says "only
    supports calls to other '@always_inline("builtin")' functions".
  - Probe (after R2048): `var x = Int(b)` before a `while` is rejected
    with "lit.loop", where the pin rejects the earlier `lit.ref.immut`.
  - The lever: give `Checker::builtin_call_rejection` the resolved
    callee's inline level (the target `declared_collector` finds), and
    move the statement and operator rules into the same ordered walk.
  - Found while landing R1991 (2026-11-08).
  - Depends on R2695 (the callee is the resolved overload).
  - Model: Opus, Not Planned.

- [ ] **R2050 A read of a function-local `comptime` application is
  materialized, never folded, inside a builtin operator over it**

  At the pin a local `comptime b = SIMD[DType.bool, 4](True, False, True,
  False)` is an alias reference, so `-b` and `b + b` in `main` fold the
  builtin dunder over it and drop its numeric `comptime assert`. Mojito
  fails `main`'s instance: "the SIMD type must be numeric".
  - `Checker::reads_run_time_binding` (`checker/builtin_fold.rs`) counts
    a `local_comptime_application` read as a run-time one, so neither
    `record_folded_builtin_call` nor `record_folded_simd_operation`
    folds over it.
  - That clause landed in 7736437a2 to fix a corpus fixture ("A run-time
    call reading a local `comptime` application stays a call"). Find
    that fixture first; the fold must keep it passing.
  - A local `comptime c = -b` binds the `__neg__` application itself, so
    each read of `c` materializes it as a run-time call that judges the
    assertion.
  - Probe: `var x = -b` prints `[False, True, False, True]`, and `print(b
    + b)` prints `[False, False, False, False]`, over the local `b`.
  - Probe: `comptime c = -b; print(c)` and `comptime d = b + b;
    print(d)` in `main` print the same, over a module or a local `b`.
  - Found while landing R1992 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2051 A run-time builtin call whose only instance check is a
  `pop` op's operand verification is not folded**

  `print(b * b)` over a module `comptime b = SIMD[DType.bool, 4](True,
  False, True, False)` prints `[True, False, True, False]` at the pin,
  which folds the builtin `SIMD.__mul__` and never verifies its `pop.mul`.
  Mojito fails `main`'s instance: "'pop.mul' op operand #0 must be SIMD
  type whose element type is integer or float dtype".
  - `Checker::spells_asserting_builtin` folds a run-time call only when
    its callee's `ApplicableFunction::assertions` is
    `BuiltinAssertions::Dropped`, which counts `comptime assert`s, not
    the `pop` operand constraints `checker/method_calls/pop_ops.rs`
    records for the instance.
  - Probe: `print(b * b)` as above. The lane evaluator
    (`mlir::binary_lane`) already computes `*` over `bool` lanes as `and`.
  - Found while landing R1992 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2060 The bundled `std.io` lacks upstream's `_printf`**

  Upstream's `_printf[fmt](*args, file=)` formats through the C runtime's
  `KGEN_CompilerRT_fprintf` on a `fdopen`ed duplicate of the descriptor,
  and `std.io.io` bundles only `print`.
  - `external_call` has no `KGEN_CompilerRT_fprintf` row in
    `mojito_dialect::ffi::CALLEES`: the VM needs a `printf` formatter for
    the conversions upstream's callers spell (`%s`, `%llu`, `%d`), and the
    native backend declares the row as libc's `fprintf`, whose prototype
    it shares.
  - `_printf_cpu` passes `args.get_loaded_kgen_pack()` as the variadic
    tail, which the `external_call` checker must accept as a C argument
    list.
  - Spell the plugin selection as `std.math` does until `comptime if case`
    lands, and keep the `print_emit_fn` arm out with R1884.
  - Probe: `_printf["At: %s:%llu:%llu: x\n"]("f".as_c_string_span(),
    UInt64(3), UInt64(4))` prints `At: f:3:4: x` on both backends, after
    a `print` line it must not reorder.
  - Found while landing R1980 (2026-11-08).
  - Depends on R1883 (`_fdopen` and its libc callees) and R222
    (`as_c_string_span`).
  - Model: Opus, Not Planned.

- [ ] **R2061 A failed `assert` reports through `print` and
  `abort(message)`, not upstream's `_printf` and `abort()`**

  The bundled `_debug_assert_msg` prints `At: <location>: Assert Error:
  <message>` through `print` and traps through `abort(message)`, where
  upstream's calls `_printf` and the no-argument `abort() -> Never`.
  - `_debug_assert_fail_format` writes into a `String`, where upstream's
    writes into a stack `_FixedWriteBuffer` and hands over its
    `nul_terminate()`d bytes.
  - Port `_FixedWriteBuffer`, `_fixed_buffer_exceeded`, and
    `FIXED_WRITE_BUFFER_BYTES` into `std/format/_utils.mojo` verbatim, then
    make both functions upstream's (`stdlib/std/builtin/debug_assert.mojo`'s
    header note).
  - The bundled `abort()` is upstream's already, and both backends print a
    program's output ahead of its runtime error, so the `At:` line already
    reads as the pin's.
  - Probe: `assets/runtime_error/debug_assert_safe_mode_fails.mojo`, whose
    `# expect:` becomes R2059's trap text.
  - Found while landing R1598 (2026-11-06).
  - Depends on R2060 (`_printf`), R2059 (a trap the corpus can pin), and
    R222 (`CStringSpan`).
  - Model: Opus, Not Planned.

- [ ] **R2056 An operator's call site reports the expression's start,
  where the pin reports the operator token**

  The pin locates a call at its point, as upstream's AST keeps one `SMLoc`
  per node: a call's `(`, a subscript's `[`, and an operator's token. A
  Mojito span is the whole expression, so `src/locations.rs` recovers a
  call's `(` and a subscript's `[` by lexing the span and reports every
  other site at its start.
  - Probe: `print(s   + s)` with an `@always_inline` `__add__` returning
    `call_location()` reports the `s`, where the pin reports the `+`.
  - Probe: under `-D ASSERT=all`, `assert   x == 2, "m"` on line
    3 fails `At: …:3:16:`, the `==`, at the pin; the linker places the
    statement's call at its condition, so Mojito reports `3:14`.
  - Probe: a unary operator (`-x`), a comparison, an augmented assignment
    (`x += 1`), and a call through a parenthesized callee.
  - Lever: the parser records each call-like node's point beside its
    span, the lowering carries it to the call register, and the lexer scan
    in `src/locations.rs` goes away.
  - Found while landing R1979 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2014 `String.write_repr_to` writes its quoted text in one write,
  where upstream's writes each piece**

  Upstream's `StringSpan.write_repr_to` writes the opening quote, each
  codepoint or escape, and the closing quote as separate `write_string`
  calls. The bundled `String.write_repr_to` (`stdlib/std/string.mojo`)
  builds the whole text in a buffer first.
  - A writer that marks each call sees the difference.
  - Upstream also writes a non-printable ASCII byte as a `\x..` escape
    (`_write_hex`), which the bundled body does not.
  - Probe: `repr(String.printable)` ends `\t\n\r\x0b\x0c'` at the pin and
    `\t\n\r'` in Mojito, which drops the two bytes.
  - Probe: `e.write_to(w); e.write_repr_to(w)` over `Error("boom")` into a
    writer that writes `|` before each piece gives `|boom|Error|(|'boom'|)`,
    where the pin gives `|boom|Error|(|'|b|o|o|m|'|)`.
  - Found while landing R1938 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2066 A generic `T()` at a string literal type prints the
  literal's text, where the pin prints an empty string**

  `mk[StringLiteral["gen".value]]()` over `def mk[T: Defaultable &
  Writable]() -> T: return T()` prints `gen`, where the pin prints an empty
  line; a direct `StringLiteral["gen".value]()` prints `gen` on both.
  - The pin's generic body appears to lose the instance's `value` when it
    writes the default-constructed literal, which looks like a pin defect:
    re-check at each re-pin and decide whether to follow it.
  - Probe: the program above, and `byte_length()` of the result, `3` here
    and `0` at the pin.
  - Found while landing R1973 (2026-11-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2156 An overload failure reports Mojito's one line, not the
  pin's candidate diagnostics**

  A call no candidate accepts reports "invalid call to 'f': no overload
  matches the supplied arguments", where the pin says "no matching function
  in call to 'f'" (or "no matching method in call to 'm'") and notes each
  candidate's rejection, and a lone method candidate reports its argument's
  own conversion failure.
  - Cause: the `OverloadSelect::NoMatch` arms (`infer_call` in
    `checker/call_inference.rs`, `selected_method` in
    `checker/method_calls/mc_infer.rs`, and the static and type-receiver
    paths) build one `TypeError::BadCall` with a fixed reason and drop
    the per-candidate failures.
  - Lever: keep each candidate's rejection, report a lone candidate's as
    the call's error, and word the rest as the pin does.
  - Probe: `f(Int)` over `def f(x: Int)` and `def f(x: String)` reports
    "no matching function in call to 'f'" at the pin.
  - Probe: `objs[Int]` and `objs[Int](3)` over a `List` report "no
    matching method in call to '__getitem__'" at the pin;
    `assets/type_error/element_call_type_brackets_reject.mojo` expects only
    "call to '__getitem__'" until this lands.
  - Probe: `s.m(Int)` over a single `def m(self, x: Int)` reports "invalid
    call to 'm': value passed to 'x' cannot be converted from type value
    'Int' to an instance of 'Int'; did you mean to instantiate 'Int'?" at
    the pin.
  - Probe: `s.f[_, 3](1)` over a single `def f[o: ImmOrigin, n:
    Int](self, x: Int)` reports "no overload matches", where the pin
    reports "failed to infer parameter 'origin_of(_mlir_origin)'"
    (`assets/type_error/method_bracket_unbound_origin_uninferred.mojo`),
    and `g.view[origin_of(a)](Pointer(to=b))` reports it where the pin
    reports the conversion of `p`
    (`method_bracket_origin_mismatch_struct_parameter.mojo`).
  - Probe: `S().m()` over a single `def m[o: ImmOrigin](self) -> Int`
    reports "no overload matches", where the pin reports "failed to infer
    parameter 'origin_of(_mlir_origin)'"
    (`assets/type_error/method_origin_binder_uninferred.mojo`).
  - Probe: `S().f[t=MutUntrackedOrigin](q)` over a single `def f[m:
    Bool, //, o: Origin[mut=m], t: Origin[mut=m]](self, p: Pointer[Int,
    o])` with an immutable `q` reports "no overload matches", where the
    pin reports the conversion of `p` as the free call does.
  - Probe: `V[m=True](q)` over a single initializer reports "no
    constructor overload matches … expected a mutable origin"
    (`assets/type_error/construction_bracket_fixed_mutability_rejects_immutable.mojo`),
    where the pin reports "no matching function in initialization".
  - Probe: `unsafe_write(1)` through an `as_imm()` pointer reports
    "invalid call to 'unsafe_write': violated constraint", where the pin
    reports "no matching method in call to 'unsafe_write'";
    `assets/type_error/pointer_write_immutable_rejected.mojo` expects only
    "call to 'unsafe_write'" until this lands (found while landing R2467,
    2026-11-21).
  - Probe: `s.total(0, *args)` over a single `def total[*Ts:
    Intable](self, *args: *Ts)`, inside a `def fwd[*Ts: AnyType](*args:
    *Ts)`, reports "no overload matches", where the pin reports "cannot
    unpack a pack of 'AnyType' into a pack of 'Intable'"; `v.show(0,
    *args)` over a struct's `*args: *Self.Ts` reports it where the pin
    reports that the concatenated pack's element types do not match the
    specified ones (found while landing R2897, 2026-12-07).
  - The `assets/type_error` fixtures that expect "no overload matches"
    move to the pin's words with the fix.
  - Found while landing R2115 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2070 A compile-time `and` or `or` over `Bool`s commutes, where
  the pin's is a selection**

  Mojito accepts `Tag[b and c]` as `Tag[c and b]`, where the pin rejects
  it: upstream's `and`/`or` is `POC::Cond`, `c if b else b` and `b if b
  else c`, which neither commutes nor flattens.
  - Cause: `operator::infix` (`kgen/param/operator.rs`) builds `and`/`or` as
    `ParamOp::BoolAnd`/`BoolOr` (`boolean::connective`), which flatten, sort,
    and drop constants. `boolean::short_circuit` already builds the
    pin's `Cond`.
  - The connective nodes also carry Mojito's own propositions: dtype
    predicates, `conforms_to` conjunctions, `conjuncts`
    (`checker/constraints.rs`), and `Specializer::decide_comptime_value`
    read them. Those readers must take the selection, or keep a
    proposition connective apart from the value operator.
  - `ParamOp::BoolAnd` and `BoolOr` are none of `POC`'s opcodes. Once the source
    operators are selections, a proposition's connective is `and` or `or` through
    `boolean::lattice`, as upstream's `foldBoolConjunction` builds it (`proposition.rs`,
    `lit/origin.rs`, `checker/constraints.rs`). Merging them first would make
    `b & c` and `b and c` one node, which the pin rejects
    (`assets/type_error/bool_param_bitand_is_not_and.mojo`).
  - Probe: `Tag[b or c]` as `Tag[c or b]`, `(b and c) and d` as `b and (c
    and d)`, and `b and True` as `b` are accepted, where the pin rejects
    each.
  - Probe: `True and b` as `b` and `b and b` as `b` stay accepted, as at
    the pin; the second needs R2069.
  - Probe: `comptime ok = dt if mine(dt) or boom(dt) else DType.int` runs both
    functions, where the pin runs `boom` only if `mine(dt)` is false. A `boom`
    that aborts for the `dt` then fails the instance (found while landing
    R3558, 2026-12-27).
  - Found while landing R1955 (2026-11-09).
  - Done when `Tag[b and c]` is no `Tag[c and b]`, and `ParamOp` holds neither
    `BoolAnd` nor `BoolOr`.
  - Depends on R2069.
  - Model: Opus, Not Planned.

- [ ] **R2071 An `__mlir_op` application in a `comptime` initializer is a
  compile-time value, where the pin's is dynamic**

  `comptime n = __mlir_op.`index.add`(__mlir_attr.`1 : index`,
  __mlir_attr.`2 : index`)` binds `3`, where the pin rejects it: "cannot
  use a dynamic value in comptime initializer".
  - Cause: `Checker::scalar_storage_expression`
    (`checker/constraints.rs`) reads an `__mlir_op` call through
    `builtin_fold::mlir_op_operator` and `mask_op` in every compile-time
    position. The pin folds an MLIR op only inside an
    `@always_inline("builtin")` body.
  - Probe: `comptime t = Bool(mlir_value=__mlir_op.`pop.simd.and`(s,
    False._mlir_value))` over `comptime s = True._mlir_value` prints
    `False`, where the pin rejects it at the `__mlir_op`.
  - Found while landing R1955 (2026-11-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2213 An empty `*xs` call passes the `!lit.ref` of a zero-size
  array, where the pin passes a null `!lit.ref`**

  The pin's empty call of a homogeneous `*xs: T` callee builds no
  `__passed_varargs__` array: it passes `VariadicList`'s `@implicit`
  constructor a null `!lit.ref<!pop.array<0, …>>`, whose `pop.array.gep`
  addresses nothing without reading it.
  - Cause: MIR has no null-address constant, so
    `Emitter::construct_list` stores an empty
    `!pop.array<0, …>` in the slot and passes its `!lit.ref`. A null
    `!lit.ref` needs a `Const` that both the VM and Pliron lower.
  - Observable only through the span's address: an empty list's
    `xs._value.unsafe_ptr()` addresses the caller's slot, not null.
  - Evidence: `mojo build --emit llvm` of `f()` against a `@no_inline def
    f(*xs: Int)` passes `{ ptr, i64 } zeroinitializer` with no array
    alloca, where `f(a, 4)` stores a `[2 x ptr]` and passes its gep.
  - Found while landing R1314 (2026-11-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2219 A `SIMD` lane of `DType.bfloat16` is refused**

  `print(SIMD[DType.bfloat16, 2](1.5))` prints `[1.5, 1.5]` at the pin,
  while Mojito reports "unsupported SIMD lanes of DType.bfloat16"
  (`assets/type_error/simd_lane_dtype_unsupported.mojo`, a `divergence`
  row of `conformance/assets-mojo-errors.tsv`).
  - Cause: `Dtype::has_lane` (`mojito-ast`) admits no `bfloat16` lane, and
    the elaborator's per-instance guard (`laneless_simd_dtype`,
    `native/elaborate.rs`) refuses an instance holding one.
  - Follow `Float16`'s pattern: add the rounding to `Dtype::round_lane`
    and `Dtype::float_literal_lane`, Pliron's `BF16Type` arm, and an `rg`
    pass over the wildcard `Dtype::Float16` sites in the VM and the native
    lowering. `fpclass_lane` already has its row.
  - Restore `std/utils/numerics.mojo`'s `bfloat16` arms (`nan`, `inf`,
    `neg_inf`, `max_finite`, and the classifiers), which spell
    `!kgen.scalar<bf16>` attributes.
  - Then move the fixture to `assets/ok` with the pin's output.
  - The lane needs its arm in the VM's lane reader
    (`Dtype::has_lane`, `crates/mojito-vm/src/machine/lanes.rs`), or a
    load of it stays refused.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2220 A `SIMD` lane of `DType._uint1`, `_uint2`, or `_uint4` is
  refused**

  `SIMD[DType.bool, 4](fill=True).reduce_bit_count()` prints `4` at the
  pin, while Mojito reports "unsupported SIMD lanes of DType._uint4":
  `pack_bits` bitcasts a narrow `bool` vector to
  `SIMD[_uint_type_of_width[w](), 1]`.
  - Cause: `Dtype::has_lane` admits no sub-byte integer lane. A sub-byte
    lane is stored in a byte (`lane_layout`) but holds `bit_width` bits,
    which `pop.bitcast`'s `storage_bits` and the VM's lane packing must
    agree on, as LLVM's `i4` does.
  - `ct::wrap_lane` already masks the three widths, and
    `integer_dtype_bits` answers them.
  - Probe: bool width 2 fails the same way (`_uint2`).
  - The lane needs its arm in the VM's lane reader
    (`Dtype::has_lane`, `crates/mojito-vm/src/machine/lanes.rs`), or a
    load of it stays refused.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2221 A `SIMD` lane of `DType.uint128` or `DType.int128` is
  refused**

  `print(SIMD[DType.uint128, 1](7))` prints `7` at the pin, while Mojito
  reports "unsupported SIMD lanes of DType.uint128".
  - Cause: an integer lane is an `i128` (`CtLane::Int`, and
    `mojito_dialect::mlir::Lane`), which holds every `int128` but not a
    `uint128` above `i128::MAX`, and `mlir::binary_lane`'s wrapping relies on
    the lane being wider than 64 bits.
  - `Dtype::has_lane` admits neither. `lane_layout` (16/16) and
    `integer_dtype_bits` already answer them.
  - Probe: `SIMD[DType.bool, 128](fill=True).reduce_bit_count()` prints
    `128` at the pin.
  - Probe: `var x: UInt128 = 7` is refused the same way.
  - The lane needs its arm in the VM's lane reader
    (`Dtype::has_lane`, `crates/mojito-vm/src/machine/lanes.rs`), or a
    load of it stays refused.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2222 A `SIMD` lane of `DType.uint256` or `DType.int256` is
  refused**

  `print(SIMD[DType.int256, 1](7))` runs at the pin, while Mojito reports
  "unsupported SIMD lanes of DType.int256".
  - Cause: no lane representation holds 256 bits. R2221's widened integer
    lane must reach 256 bits too, on the VM, in the compile-time fold, and
    in Pliron's constants.
  - Probe: `SIMD[DType.bool, 256](fill=True).reduce_bit_count()` prints
    `256` at the pin.
  - The lane needs its arm in the VM's lane reader
    (`Dtype::has_lane`, `crates/mojito-vm/src/machine/lanes.rs`), or a
    load of it stays refused.
  - Depends on R2221.
  - Model: Opus, Planned.

- [ ] **R2223 A `SIMD` lane of a `float8` format is refused**

  A `SIMD[DType.float8_e5m2, 1]` value runs at the pin, while Mojito
  reports "unsupported SIMD lanes of DType.float8_e5m2".
  - Cause: `Dtype::has_lane` admits none of the six `float8` formats, and
    no lane rounds to one (`Dtype::round_lane`).
  - Upstream converts each through `float32` in `SIMD.cast` (R2224's
    branches), and `numerics.mojo`'s `float8_e3m4` classifiers cast up to
    `bfloat16` (R2219).
  - `float4_e2m1fn` and the two `float6` formats stay laneless: the pin's
    `_simd_dtype_checks` refuses a `SIMD` of one too, but with its own
    message, which Mojito's guard reports before.
  - Restore `std/utils/numerics.mojo`'s `float8_*` and `float4_e2m1fn`
    arms with their `!kgen.scalar<f8…>` attributes.
  - The lane needs its arm in the VM's lane reader
    (`Dtype::has_lane`, `crates/mojito-vm/src/machine/lanes.rs`), or a
    load of it stays refused.
  - Depends on R2219, R2224.
  - Model: Opus, Planned.

- [ ] **R2224 `SIMD.cast` omits upstream's float8, `float8_e8m0fnu`,
  sub-byte, and GPU `bfloat16` branches**

  The bundled `cast` (`stdlib/std/simd.mojo`) drops branches whose bodies
  call `self.cast[DType.float32]()`, so `cast` is on no cycle of `nodebug`
  calls, where upstream's is, and `inline-parametric` inlines callees the
  pin keeps (R924's reach rule).
  - At `ef5ce7a4dd`, the four float8 branches are an unflagged `pop.cast`
    (narrowing through `float32` first), and `_convert_f32_to_float8`,
    `_convert_float8_to_f16`, `_convert_float8_to_f32`, and
    `_has_native_bf16_support` are gone. Restoring the branches needs only
    `_convert_f32_to_float8_ue8m0`, `_convert_float8_ue8m0_to_f32`, and
    the `_has_native_f8_support` query, plus VM float8 lanes (R2223).
  - Expect inline-decision churn in `tests/dialect_passes` and corpus
    traces.
  - Probe: a `nodebug` `leaf[n]` holding `comptime assert k < 3` and
    `_ = UInt64(x)` over an `Int` `x`, called from `gen[n]` and `gen[5]`
    from `main`, keeps its instance on the pin (the trace carries
    `("k": 5)`), since `UInt64(x)` reaches `cast`. Mojito's error names
    `gen`.
  - Probe: a plain `@always_inline` `f[k](x)` holding `comptime assert
    k < 3`, `var s = x`, `_ = Float64(x)`, and m padding `s += x`, called
    from a plain `gen[n]` as `f[n](x)`, `main` printing `gen[5](1)`: the
    pin keeps `f` at m = 0, Mojito inlines it up to m = 23, since
    `Float64(x)` reaches `cast` through `Int.__float__` (filed from
    R3004).
  - Probe: in that harness, `var y = Int64(x)` keeps `f` at the pin at
    m = 0, and Mojito inlines it up to m = 23: `Int64(x)` reaches `cast`
    through `SIMD.__init__[other_dtype]` (filed from R2103).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2225 A `!kgen.dtype` value holds a Mojito `Dtype` rather than
  upstream's code byte**

  `comptime d = DType._from_ui8(UInt8(200)._mlir_value)` then `print(d)`
  prints `<<unknown>>` at the pin, while elaboration fails with "vm: no
  dtype has the code 200".
  - At run time the VM and Pliron pass the byte through, so the same
    call bound by `var` prints `<<unknown>>`, as at the pin.
  - Cause: `DTypeConstantAttr` holds an `ast::Dtype`, so the compile-time
    freezer (`Freezer::freeze`, `crates/mojito-vm/src/machine/comptime.rs`)
    and `fold_dtype_from_ui8` (`param_expr/fold.rs`) must decode the byte
    to a member.
  - Lever: hold the code (a newtype over `u8`), decoding to `Dtype` only
    where a lane type is formed. About 34 sites build or read the
    variant.
  - Probe: `print(d == DType.uint8)` and `print(e == d)`, for `e` the same
    call bound by `var`, print `False` and `True` at the pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2394 `reflect[MutOrigin]` is accepted**

  `print(reflect[MutOrigin].name())` prints `std.origin.Origin[True, {}]`,
  where the pin rejects it ("'AnyStruct[MutOrigin]' is not 'AnyType'"),
  since `_mlir_origin` is unbound.
  - A type annotation's unbound `_mlir_origin` slot is silently
    unbound (`UnknownAttr`); rejecting it outside a binder annotation needs
    R2816's implicit binder, or every `v: ImmOrigin` argument would be
    rejected too.
  - Probe: the line above.
  - Found while landing R2344 (2026-11-19).
  - Depends on R2816.
  - Model: Opus, Not Planned.

- [ ] **R2441 A pointer alias's `_` origin is an unsafe-any origin, where
  upstream binds the alias's origin parameter per call**

  `def same(p: MutPointer[Int, _], q: MutPointer[Int, _])` called as
  `same(p, p)` over `p = Pointer(to=x)` runs and prints `2`, where the pin
  rejects it ("aliasing values passed mutably to 'p' argument and passed
  mutably to 'q' argument").
  - Cause: `auto_parameterize` (`Declared::bind`) declares an origin binder
    for a struct or a parametric alias, but a partial alias's hole reaches
    the checker as `_`, which `bind_alias_origin_placeholders`
    (`checker/type_resolution.rs`) reads as an `AnyOriginAttr` at
    the alias parameter's mutability.
  - `InstalledInterfaces::alias_application` respells the alias's binders
    as bare `_` holes, losing each hole's declared type (`origin:
    MutOrigin`), and an alias whose body applies another alias
    (`MutOpaquePointer` → `OpaquePointer` → `Pointer`) is not followed.
  - A program's own parametric alias (`comptime MP[T: AnyType, o:
    MutOrigin] = Pointer[T, o]`) spelled `MP[Int, _]` is not parameterized
    at all.
  - Fix: carry each hole's alias parameter through `alias_application`,
    follow alias chains, and bind the hole at that parameter's spelling
    (`MutOrigin` as `Origin[mut=True]`), then retire the parameter-position
    arm of `bind_alias_origin_placeholders`.
  - `bind_alias_origin_placeholders` binds one `_` binder by two
    substitutions, a struct slot to an `UnknownAttr` and then a
    pointer's origin to unsafe-any, where upstream's one parameter has
    one binding; a hole that is a binder needs neither.
  - Probe: `same(o, o)` over `def same(p: OpaquePointer[_], q:
    MutOpaquePointer[_])` and `o = Pointer(to=x).unsafe_bitcast[NoneType]()`
    runs; the pin rejects it likewise.
  - Probe: `def g(p: MutPointer[Int, _]) -> Pointer[Int,
    ImmOrigin(p.origin)]` is rejected ("reading the origin of a pointer
    whose origin is inferred or unsafe-any", `resolve_origin_param_arg`,
    `checker/origins/binders.rs`); the pin runs it.
  - Probe: the same rejection meets an explicit `p: Pointer[Int,
    MutAnyOrigin]`, whose origin the pin reads as `MutAnyOrigin`: the
    any-origin and the alias hole share `AnyOriginAttr`, so the
    rejection goes once the holes are binders.
  - Probe: `assets/type_error/pointer_placeholder_mutable_forward.mojo`
    reports "expected Pointer[Int, MutUnsafeAnyOrigin]", where the pin names
    `MutPointer[Int, q.origin]`.
  - Probe: a module alias over a pointer with a hole, `comptime P =
    Pointer[Int, _]` or `Pointer[Int, _, address_space=_]`, spelled bare
    as `def f(p: P)`, fails with "'Pointer[Int, _]' is not concrete outside
    parameter position", where the pin binds each hole per call and
    prints the pointee: `Declared::bind` skips a partial pointer alias's
    origin.
  - Found while landing R2419 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2442 A local `Pointer[T, _]` annotation is rejected, where
  upstream takes the initializer's origin**

  `var p: Pointer[Int, _] = Pointer(to=x); p[] = 7` is rejected ("not
  concrete outside parameter position"), where the pin prints `7`.
  - Cause: `Checker::pointer_bracket_origin`
    (`checker/type_resolution.rs`) reads a `Pointer`'s `_` origin outside
    parameter position as an error, where a local annotation's hole is
    solved from its initializer, as `var s: Span[Int, _] = Span(x)` already
    is through an unbound struct slot.
  - Probe: `var p: Pointer[Int, origin=_] = Pointer(to=x)` likewise.
  - Probe: `var p: Pointer[Int, _, address_space=_] = Pointer(to=x)`
    likewise; with a bound origin the space hole already takes the
    initializer's.
  - A return annotation's `_` stays "not concrete", as at the pin
    (`assets/type_error/pointer_placeholder_return.mojo`).
  - Found while landing R2419 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2447 The bundled heap crossing is a compiler-private static
  `Pointer[T, MutUntrackedOrigin].alloc`, where upstream's `alloc` calls
  `_malloc`**

  `std/memory/alloc.mojo`'s `_RawAlloc` allocates through a static
  `alloc`/`alloc_aligned` the checker answers on `Pointer`, which the
  pin's `Pointer` does not declare, where upstream's `alloc` calls
  `_malloc` from `std.memory.memory`.
  - The lever is `_RawAlloc` and `infer_static_method`'s `alloc` arm
    (`checker/method_calls/statics.rs`), which `is_bundled_stdlib_source`
    gates; the VM and Pliron lower the primitive.
  - Declare upstream's `_malloc` (its `pop`/external crossing) and route
    `_RawAlloc` through it, then delete the static arm.
  - Related: R146 (the path gate) and R36 (`Layout` alignment).
  - Probe: `scripts/check-stdlib-names --list` shows the 9
    `Pointer.alloc`/`alloc_aligned`/`unsafe_dangling` spellings in
    `vm/builtins.rs`, `vm/dispatch.rs`, and Pliron's `lower/calls.rs`;
    landing this deletes their rows of `conformance/stdlib-names.tsv`.
  - Found while landing R2417 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2456 An instance method named through its type reports a
  missing attribute**

  `S.m[1]()` over an instance method `def m[n: Int](self) -> Int` reports
  "'S' value has no attribute 'm'", where the pin reports "invalid call to
  'm': missing required argument: 'self'".
  - The type-receiver member path only looks up static methods, so an
    instance method's name is reported missing before the call binds.
  - Probe: the program above.
  - Probe: `S.k` over an instance `__getattr_param__[name: StaticString]
    (self)` hook is spelled `S.__getattr_param__["k"]()` and reports
    "'S' value has no attribute '__getattr_param__'", where the pin
    reports the missing `self` argument.
  - Probe: `Self.__eq__(self, rhs=rhs_same)` in a method of `W` reports
    "'W' value has no attribute '__eq__'", where the pin calls the
    keyword-selected overload. The bundled `StringSpan.__eq__(self,
    rhs_same: Self)` and `__ne__` spell it `self.__eq__(rhs=rhs_same)`
    (`stdlib/std/string.mojo`); on landing, take back upstream's spelling.
  - Found while landing R2408 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2970 A view whose struct type names an interior origin but holds
  no reference is not invalidated**

  Upstream keeps every origin a value's type names, so a `V[o]` returned at
  an owner's interior is invalidated by a mutation of the owner even when
  `V` stores no pointer. Mojito gates a view result's loans on the type
  holding a reference, so such a value outlives the mutation.
  - Probe: `struct V[o: ImmOrigin]` holding only `n: Int`, returned by
    `H.view(self) -> V[origin_of(self)._get_owned_interior["x"]]`; then
    `var v = h.view(); h.bump(); print(v.get())` prints `3`, where the pin
    rejects it as a use of the invalidated interior `h["x"]`.
  - Probe: reading the origin-free field `v.n` instead runs at the pin and
    must keep running: a projection to an origin-free type is no use of the
    origin.
  - Sites: `record_view_result_borrow` (`checker/call_inference.rs`) and
    the method path in `method_calls/call_contract.rs`, which gate a view
    result on `type_carries_loans`.
  - No fixture or library type spells it.
  - Found while landing R2922 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3040 A value at a holed non-collection struct annotation does
  not solve the hole, where the pin solves it from the value's type**

  `var c: Optional[_] = Optional(1)` is rejected with "cannot infer type
  parameter 'T' of 'Optional' from the arguments". The pin binds `T` from
  the initializer's type and prints `1`.
  - A list or set display's holes are solved by its literal constructor
    call (R3037), and `var d: List[_] = c^` over a `List[Int]` runs, so
    the gap is the other struct annotations: the hole is handed to a
    constructor solve instead of taking the value's own type arguments.
  - The rejecting route was not traced; the error is one of the
    constructor-solve `CannotInferTypeParam` sites in `declarations.rs`.
  - Probe: `var c: Optional[_] = Optional(1)`, and `var c = Optional(1)`
    then `var d: Optional[_] = c`, print `1` at the pin.
  - Probe: `var a: Optional[_] = {1}` prints `1` at the pin.
  - Probe: a user `@fieldwise_init struct W[T: Copyable & Deinitable]`
    with `var c = W(1)` then `var d: W[_] = c^` prints `1` at the pin.
  - Found while planning R3037 (2026-12-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3041 A `_` nested in a type argument is accepted in an
  annotation, where the pin rejects it**

  `var x: List[List[_]] = List[List[Int]]()` prints `0` here. The pin
  rejects the annotation itself: "'List' parameter 'T' has 'AnyType'
  type, but value has type 'AnyStruct[List[_]]'".
  - A type argument must be a concrete type at the pin; only a direct
    hole in the annotated type is solved from the initializer.
  - `tests/checker_test.rs`
    `collection_display_holes_solve_through_the_literal_constructor`
    asserts that `var nested: List[List[_]] = [[1, 2]]` is rejected only
    through its construction miss; tighten it to the type-level error
    when this lands.
  - Probe: `var x: List[List[_]] = List[List[Int]]()` is rejected.
  - Found while planning R3037 (2026-12-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3318 A `comptime for` whose iterations fail two assertions reports
  the first, where the pin reports the last**

  Upstream's `processComptimeForOp` clones every iteration, then pushes
  one work item per clone, which `processImplNode` takes from the back
  (`Elaborator.cpp:1549`, `:1662`): the last iteration is elaborated
  first.
  - Both copies elaborate each clone as they make it, first to last:
    `mono`'s `unroll.rs` and the elaborator's `elaborate/unroll.rs`.
  - Probe: `target/probes/r3317/order.mojo` (pin `constraint failed:
    third iteration fails`, Mojito `first iteration fails`).
  - The fix clones every iteration before elaborating any, then
    elaborates them last to first in both copies. A nested clone mints
    its registers as its loop is elaborated, so both copies must change
    together to keep the elaborator's census equal to `mono`.
  - Found while landing R3317 (2026-12-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3709 The operands of a commutative parameter operator are ordered
  unlike the pin**

  The operands of `n + 1` or `T == U` in a type are sorted by a canonical
  order, and the pin's `ParameterAttr::compare` (`KGENAttrInterfaces.cpp`)
  sorts them otherwise. A program sees it only where a printed type or an
  emitted module shows such an operator.
  - The pin puts operators first and constants last. Mojito puts constants
    first, and `+`'s constant last by a rule of its own.
  - The pin orders the other kinds by the attribute's name. Mojito orders
    them by a fixed number (`kgen/param/order.rs`).
  - The pin orders two operators by opcode name, then the one with more
    operands first. Mojito orders them by the operator's position in
    `ParamOp`, then operand by operand.
  - The order is `mojito_dialect::kgen::param::order`, over each class's
    `ParameterAttr::rank` and `terms`.
  - The pin's diagnostics print the operands as they are written (`S[(B + A)]`,
    `S[(N + Int(1))]`, in 18 probes on 2026-12-31), so the pin shows its order only
    in an emitted module. Mojito's diagnostics print the canonical order.
  - Found while landing R3542 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3710 `n <= 5` and `n < 6` are two parameters, where the pin has
  one**

  The pin's `simplifyRelationalCompare` rewrites `<=` against a constant to
  `<`, a constant on the left to a negation, and a comparison with the
  largest value to `True`. Mojito's fold keeps each as it is written.
  - A value of `S[n < 6]` is refused for `S[n <= 5]`, as is `S[4 < n]` for
    `S[5 <= n]`, and `S[True]` for `S[n <= 9223372036854775807]`.
  - Change `comparison` in `crates/mojito-dialect/src/kgen/param/comparison.rs`.
  - An emitted module prints the rewritten comparison, so its goldens change.
  - Done when the pin and Mojito agree on the three.
  - Found while landing R3706 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3711 `a if c else a` in a type is not `a`**

  The pin's `simplifyCond` gives the arm when both arms are one parameter.
  Mojito's fold selects an arm only by a constant condition.
  - A value of `S[a]` is refused for `S[a if c else a]`.
  - Change `cond` in `crates/mojito-dialect/src/kgen/param/boolean.rs`.
  - Done when the pin and Mojito agree on it.
  - Found while landing R3706 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3712 A `get_env` in a type is the define's value before
  elaboration**

  The pin's `getParamOperator` never folds `get_env`: the parameter stays
  `(get_env "FOO")` until the elaborator reads the define. Mojito's fold reads
  it as soon as the name is constant.
  - With no `FOO` defined, a `S[Bool(m)]`, where `m` is
    `` __mlir_attr[`#kgen.param.expr<get_env, `, "FOO".value, `> : i1`] ``, is
    taken for `S[False]`. The pin refuses it. `is_defined["FOO"]()` is
    already refused by both compilers.
  - Change `get_env` in `crates/mojito-dialect/src/kgen/param/target.rs`. The
    elaborator then reads the define, as the pin's `evaluateGetEnv` does, so
    `comptime if is_defined["FOO"]()` still selects its arm.
  - Done when the pin and Mojito agree on it, and the
    `std.sys.defines` fixtures run as they do now.
  - Found while landing R3707 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3713 `A[T] == B[T]` in a type is not `False`**

  The pin's `decideParamIdentical` (`PropositionFold.cpp`) folds two
  applications of different structs to `False` while their arguments are open.
  Mojito waits for the arguments.
  - Probe: a value of `S[False]` is refused for a parameter of the type
    `S[A[T] == B[T]]`, with `A` and `B` two structs. The pin takes it.
  - Change the comparison of two types and `identical`, in `comparison.rs` and
    `proposition.rs` of `crates/mojito-dialect/src/kgen/param/`.
  - Done when the pin and Mojito agree on it.
  - Found while planning R3708 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3714 `conforms_to(T, Copyable)` in a type is not `True` for a
  `T: Copyable`**

  The pin's `TypeConformsToTraitAttr::evaluateWithContext`
  (`KGENAttrsFolders.cpp`) reads the subject's own trait as evidence. Mojito
  keeps the proposition until the elaborator answers it.
  - Probe: a value of `S[True]` is refused for a parameter of the type
    `S[conforms_to(T, Copyable)]`. The pin takes it.
  - Done when the pin and Mojito agree on it.
  - Found while planning R3708 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3715 A `ParameterList` cannot be subscripted in a type**

  The pin reads an element of a list of values in a type through
  `ParamListGetAttr::get`. Mojito refuses the subscript: "cannot be indexed
  here".
  - Probe: `S[ParameterList.Of[10, 20]()[1]]` is `S[20]` at the pin. Mojito
    spells the member `of` (R3661).
  - Probe: `S[ParameterList.Of[10, 10]()[n]]` is `S[10]` at the pin, whose
    fold gives the element when all are equal. Mojito's `ParamListGetAttr::get`
    does so for a list of types alone, so change
    both.
  - Done when the pin and Mojito agree on the two.
  - Found while planning R3708 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3723 A result type naming a parameter pack is refused once the pack's
  parameter is dropped as unused**

  Given `struct Box[T: AnyType]` and `def make[*Ts: Movable](t: Tuple[*Ts]) ->
  Box[Tuple[*Ts]]: return {}`, a call `make((1, "a"))` whose result is
  discarded stops at elaboration, where the pin runs it.
  - The message is "`kgen.call` of `make$REMOVED$ARG$mono` returns a
    `Box[Tuple[Int, String]]`, but its callee returns
    `Box[Tuple[_REMOVED_ARG]]`", so the call's result and the callee's were
    erased differently.
  - Probe: the result type `Box[Tuple[*Ts.reverse()]]` is refused alike.
  - Probe: one type in place of the pack (`def make[T: Movable](t: Box[T]) ->
    Box[Box[T]]`) runs.
  - Done when both print what the pin prints.
  - Found while landing R3718 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3724 A drop of `Tuple[Int, Int]` stays a call until the elaborator**

  Upstream's `CheckLifetimes` knows such a drop runs no code and emits none.
  Mojito's keeps a call of `Tuple.__deinit__`, whose loop over the elements the
  elaborator then expands to nothing.
  - Cause: a struct's `IsTriviallyDeinitable` row is judged with no evaluation
    context (`TypeDeclInfo::drop_runs_no_code`,
    `crates/mojito-dialect/src/lit/type_decl_info.rs`), so a `conforms_to` or
    `IsTriviallyDeinitable` in its condition stays open. Upstream folds the
    `__unsafe_is_trivially_deinitable` witness through
    `LITSymTabEvaluationContext` (`Mojo/lib/LowerLIT/CheckLifetimes.cpp`,
    `isTrivialDestructorWitness`).
  - Upstream then asks whether the `Deinitable` condition holds at the
    arguments, not whether the struct has an explicit-destroy message. The
    message answers no for a `Tagged[Int]` whose `Deinitable` is conditional.
  - Lever: give the judge the module as its context, as
    `kgen::parameter_evaluation_context` gives an evaluator. The copy in
    `crates/mojito-dialect/src/declarations.rs` changes with it.
  - Probe: `var t = (a, b)` over two `Int`s, `return t[0] + t[1]`.
    `mojito emit-mir` shows the call. The pin prints no module of this point, so
    its side is read from its source.
  - Done when `emit-mir` shows no `Tuple.__deinit__` call for the probe and
    keeps the one for a tuple holding a `String`.
  - Found while landing R3704 (2026-12-26).
  - Depends on R3547 (W6.10).
  - Model: Opus, Planned.

- [ ] **R3725 An instance's symbol is not spelled as Mojo spells it**

  Upstream names an instance by its generator and each parameter it binds, as in
  `f,T=…,n=3`, and escapes `@`, `"`, and `~`. Mojito writes `f$mono$T…$V3`: no
  parameter's name, and its own escapes.
  - Upstream: `mangleParameterValues`
    (`Mojo/lib/TransformUtils/ManglingUtils.cpp`).
  - Mojito: `mojito_symbol::type_key::{type_key, instance_name}`, the one walk
    every type handle is spelled through. An instance spelled in more
    than 96 characters is named by a digest there.
  - The names show in a native object, in its debug information, and in some
    diagnostics. No program's output depends on them.
  - Readers that take a symbol apart move with it: `split_method_symbol` and
    `removed_argument_generator` (`crates/mojito-symbol/src/symbol.rs`), and the
    `mj_` escapes of `native/mangle.rs`.
  - Done when an instance's symbol in `mojito emit-dialect` has upstream's form.
  - Found while landing R3556 (2026-12-27).
  - Depends on R3559 (W6.22).
  - Model: Opus, Planned.

- [ ] **R3731 An origin stays in a type after `lower-lit`, where Mojo erases it**

  Upstream's `LowerLIT` replaces every origin with an empty struct
  (`LowerLIT.cpp:1826`), so nothing below it sees one. Mojito's `lower-lit`
  leaves each origin in the types that name it.
  - Example: the field `_data` of the struct instance `StringSpan$mono$Vfalse`
    is a `Pointer` at the origin parameter of the template, which the instance
    does not declare. One instance serves every origin, so its op cannot name
    the argument.
  - The instance also keeps the origins of the type it was discovered from. For
    `Span[Pointer[Int, o]]` that is whichever `o` a body named first.
  - A teardown therefore reads a type's fields from its struct's declaration
    (`Specializer`'s `StructTable::declared_fields`), not from the instance.
  - The two addresses of one field that R3730 describes have the same cause.
    So do the origin differences R3094 and R3096 count.
  - Several rules erase origins to compare two types
    (`type_facts::erase_origins`, `hlcf::interfaces::alike_along_edge`). They
    go once the types hold none.
  - Find first which readers below `lower-lit` still need an origin.
  - Done when no type of a module past `lower-lit` holds one.
  - Found while landing R3727 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Planned.

### Mojito-Specific Shortcuts To Move Toward Mojo's Shape

Track: `mojo-shape`.

Parts of Mojito's stdlib lean on the Rust runtime where upstream is pure Mojo,
or take a Mojito-specific shortcut where upstream has its own shape. Each entry
below is a candidate port toward Mojo's shape, and a port is preferred over any
new bridge (2026-09-07 direction). The ports are independent of each other, and
an entry that waits on another names it. Four runtime services are
deliberately not on this list; they are in [`docs/non-goals.md`](non-goals.md).

- [ ] **R3779 A use's origins are put into a type apart from its types and
  values, where upstream binds all three in one evaluator**

  Upstream's `InferenceState` holds what a use solved for each kind of parameter.
  Mojito's `Solutions` (`checker/generics/replace.rs`) holds the types and the
  values.
  - The origins go in first, by `bind_struct_origins` (`checker/generics.rs`) and
    `replace_struct_origins` (`checker/origins/subst.rs`). They stay apart because
    `OriginBindings` also infers how mutable each origin is.
  - Lever: `DeclaredParams::bind_origins` puts an application's origins in the
    evaluator, as `struct_member_at` does. Do the same where a solve ends.
  - No program's output should change.
  - Found while landing R3583 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3878 A covered or concluding case of a `comptime match` is no tested arm of
  its `hlcf.comptime_if`**

  Upstream's `emitComptimeCases` (`ParserStmts.cpp`) gives every case with a test
  an arm. Mojito leaves some out (`CheckedMatchCase::comptime_arms`).
  - Probe: the second `case 1` of `case 1`, `case 1`, `case _` is an arm on
    `false` holding an `hlcf.unreachable` upstream, and absent here. So is a case
    after the one that always matches.
  - Probe: the last case of `case .left`, `case .right` keeps its condition
    upstream, and the `else` is an `hlcf.unreachable`. Here its condition is
    dropped (`Checker::check_comptime_cases`) and it is the `else`.
  - No program's output should change, since one arm is taken either way.
  - Found while landing R3601 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3853 A position an op holds is an `i64` attribute, where upstream's is
  an `index`**

  `index_attr` (`crates/mojito-dialect/src/pop/memory.rs`) makes Pliron's
  `IntegerAttr` at `i64`, from before Mojito had an `index` attribute. It now has
  one, `mojito.integer`.
  - Probe: the known index of a `kgen.struct_gep`, and of the `kgen.variant` ops
    (`UnsignedIndexAttr`, `KGENOps.td`).
  - Probe: the `expandPackOperandIdx` of `pop.call_llvm_intrinsic` (`IndexAttr`,
    `POPOps.td`).
  - Probe: the `count` of a `pop.stack_allocation`.
  - Only dialect text changes, so the artifact's version rises.
  - Found while landing R3848 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3857 An `Int`, `Bool`, or `SIMD` constant is lanes typed as the library's
  struct**

  Upstream's is a `#lit.struct` of the one field, around the storage's
  `#kgen.simd`. Mojito's is the `#kgen.simd` alone, typed `Int`.
  - A one-lane `bool` constant is a `Bool`, a `SIMD`, or storage by its type alone,
    which `ParamKey::as_vector` asks
    (`crates/mojito-dialect/src/kgen/param/value.rs`).
  - Every other struct constant is a `LITStructAttr` over its fields
    (`crates/mojito-dialect/src/lit/attrs.rs`), so the class is there.
  - Count the sites first: each reader of a scalar, and each retyping between a
    scalar and its storage, is one.
  - Probe: a frozen pointer is one constant typed as the library's `Pointer`, where
    upstream's is a `#lit.struct` around a constant of type `!kgen.pointer<T>`
    (`MemRefAttr`'s verifier takes either type).
  - Done when `SIMDAttr`'s verifier takes `!kgen.simd` alone and no program's output
    changes.
  - Found while landing R3794 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3858 A `Tuple` constant is its bare storage until something reads it as a
  `Tuple`**

  Upstream's is a `#lit.struct` whose field `storage` is a `#kgen.struct`. Mojito's is
  the `#kgen.struct` alone, which `aggregate::in_struct`
  (`crates/mojito-dialect/src/kgen/param/aggregate.rs`) wraps at a read of type
  `Tuple`.
  - `ParamKey::as_sequence` therefore reads both forms, and the canonical order and
    the inliner's price give both one key.
  - Two builders give the bare storage: the VM's `Freezer::structure`
    (`crates/mojito-vm/src/machine/comptime.rs`), and the specializer's collected
    arguments of an application (`crates/mojito-native/src/native/mono/specializer.rs`).
  - Done when each builder gives the struct, `as_sequence` reads no `Tuple`'s storage,
    and no program's output changes.
  - Found while landing R3794 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3859 A `String` constant is its text at the type `String`**

  Upstream's is a `#lit.struct` of the `String`'s fields. Mojito's is
  `mojito.string <"x" : String>` (`crates/mojito-dialect/src/mojito/string.rs`).
  - One of the fields is a pointer into constant memory, so its class comes first.
  - Done when `mojito.string` stands for a typed MLIR string alone and no program's
    output changes.
  - Found while landing R3794 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3860 A function's symbol is a constant when its type still names a
  parameter**

  Upstream's `FuncSymbolAttr::isConstant` (`KGENAttrs.cpp`) answers true only when the
  symbol's type names no parameter. Mojito's answers true always
  (`crates/mojito-dialect/src/kgen/param/callable.rs`).
  - With upstream's rule the bundled library no longer checks: "`$nested$…[dtype, W,
    radix, digit_chars]` is not a compile-time constant here".
  - Lever: a reader that asks `ParamKey::is_constant` of a nested function's symbol
    needs `isa::<FuncSymbolAttr>` instead. Put the rule in place and list the sites the
    library reaches first.
  - The unit tests all pass with the rule, so judge it by a program.
  - Done when `is_constant` is upstream's rule and no program's output changes.
  - Found while landing R3795 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3861 A generator is a constant**

  Upstream's `GeneratorAttr::isConstant` (`KGENAttrs.cpp`) answers false, since a
  generator has to be instantiated first. Mojito's answers true
  (`crates/mojito-dialect/src/kgen/param/callable.rs`).
  - With upstream's rule 5 of 31 programs stop at elaboration, because a
    `kgen.param_constant` of a generator "stays open". Two of them are
    `assets/ok/generator_type_valued.mojo` and
    `assets/ok/trait_parameterized_value_requirement.mojo`.
  - Probe: `native::mono::evaluator::folded` already sets a generator apart from the
    other constants, since its body reads the parameters around it.
  - Done when `is_constant` is upstream's rule and no program's output changes.
  - Found while landing R3795 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3862 A type constant leaves out the type its value has in memory**

  Upstream's `#kgen.type` holds two types: `typeValue`, the type as a value, and
  `mlirType`, the type of a value of it in memory. Mojito's `TypeParamAttr`
  (`crates/mojito-dialect/src/kgen/param/type_attrs.rs`) holds the first alone.
  - Mojito computes the second at the layout instead
    (`crates/mojito-dialect/src/layout.rs`), so no reader has it to compare.
  - Upstream leaves the second out of the text when the two are equal.
  - Done when the class holds both, and a layout question of a type constant reads the
    second.
  - Found while landing R3795 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3863 Compile-time memory is a list of typed slots, where upstream's is blobs
  of bytes**

  Upstream's `#interp.memref` holds a memory model of blobs, the index of one, and a
  byte offset (`InterpreterAttrs.td`). Mojito's `MemRefAttr`
  (`crates/mojito-dialect/src/interp.rs`) holds the typed value of each slot and an
  offset in elements.
  - Two pointers into one allocation are therefore two copies of it (R522).
  - The VM reads the slots back from bytes (`Freezer`,
    `crates/mojito-vm/src/machine/comptime.rs`), and the materializer writes them as
    bytes again (`crates/mojito-dialect/src/materialize.rs`).
  - Done when a `MemRefAttr` names a blob of a memory model, and no program's output
    changes but for R522's.
  - Found while landing R3795 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3737 A function type keeps its argument list past `lower-lit`, where
  upstream's `LowerLIT` drops it**

  Upstream rebuilds every function type from its values, conventions, and effects
  (`lowerAttributesAndTypes`, `LowerLIT.cpp:874`), so nothing below it sees an
  argument's name, passing kind, or default. Mojito drops them as the
  elaborator closes an instance's types (`InstanceTypes`,
  `mono/closing.rs`, by `type_facts::without_argument_names`).
  - Lever: rewrite each body in `lower-lit` by
    `attr_type_replacer::replace_generator`, and the declarations of the program
    and of its package alike. The elaborator's own step then goes.
  - Probe: `assets/ok/comptime_function_symbol_value.mojo` fails when only the
    bodies are rewritten: the declarations they call keep their lists, and a
    package's never pass through `lower-lit`.
  - Probe: a generic function's type (`!kgen.generator`) keeps its list in an
    instance too.
  - `type_facts::held_alike` compares two function types without their lists, and
    becomes equality of storage past `lower-lit`.
  - Found while landing R3736 (2026-12-27).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3670 The pin's pipeline has a store-forwarding `cse` and a
  `memory-copy-optimizer` that Mojito lacks**

  Upstream's new `cse` runs MLIR's CSE and also forwards a stored value to a
  later load (`dcdba808a8a`). `memory-copy-optimizer` turns a run of field
  copies into one `pop.memcpy` (`bcdd850dff1`).
  - Both run from `-O1` up, over `kgen.func` ops after elaboration
    (`Mojo/lib/Compiler/Pipeline/Pipeline.cpp`): the copy optimizer on each
    side of `automatic-inline`, and `cse` between `sroa` and `mem-2-reg`.
  - `mem-2-reg` now models a whole-allocation `pop.memcpy` (`a51bc31f2d3`),
    and `sroa` splits one that crosses an element (`fda2284dc63`) and is now
    an analysis and a transformation (`4e833f7ce05`).
  - Port the two passes with cases under `tests/dialect_passes/`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3419 A reference to a `deinit` parameter's storage is typed
  immutable, which upstream may type mutable**

  Whether this differs from upstream is unverified: a `deinit` method
  that passes its `self`, or a field of it, on to another consuming call
  makes an immutable `!lit.ref` of that storage.
  - Cause: the emitter takes every parameter but a `var` one for a read
    one, through `lends_parameter_immutably` (`mojito_dialect::call_bindings`).
  - Upstream treats a `deinit` argument as owned storage the body may
    consume. If the pin passes a mutable reference, retype both, through
    the one predicate.
  - Probe: `trait_default_wrapper_conventions`'s `S.take`, and
    `Ledger.close` in `explicit_destroy_consumed_field_droppable` and
    `template_method_explicit_destroy_call`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3422 A subscript's result is never produced in place, where the
  same accessor called as a method's is**

  Upstream's `a[i]` is the `kgen.call` that `a.__getitem__(i)` is, so a
  binding stored next is the call's result storage either way.
  - Cause: the emitter leaves an accessor's call out of the calls a slot
    takes in place (`Emitter::subscript_calls`,
    `crates/mojito-emit/src/calls.rs`), as the deleted lowering, which saw
    an `index.get` there, did.
  - Lever: drop `subscript_calls`.
  - `in_place` feeds only the inliner's cost (`OWNED_TEMPORARY_COST`), so
    measure the change against the pin first.
  - Probe: `match_sequence_fixed_length`'s `pair_sum`, whose `var.store`
    of the subscript's result has `in_place: false`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3423 A compile-time subscript index is evaluated at run time when
  its evaluation has an effect**

  `Grid(7)[n + 1]` over `__getitem_param__[i: Int]` keeps a
  `SIMD.__add__` call that no instance reads. Upstream never
  materializes the index.
  - Cause: the emitter evaluates the index, then `retire_unpassed`
    (`crates/mojito-emit/src/subscripts.rs`) removes only an effect-free
    definition.
  - Lever: never evaluate an index whose accessor takes no run-time
    index, which also removes the register gaps the removal leaves.
  - Probe: `forwarded_parameter_instances`' `subscript_expr_fwd`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3425 A reference result's read takes a shape picked by its
  producer's kind**

  Upstream emits every `ref`-convention call as one `LValue`, loaded
  where it is used. The lowering reads a direct call's reference through
  a hidden `$call_ref_r<N>` slot holding loans, and an accessor's or a
  method's through its bare handle, unless its origin borrows an argument
  or its consumer's setup reads it.
  - At a setup, a direct call's read begins at its own call's setup
    close with non-`setup` loans; an accessor's or a method's begins
    after its slot's loans, which are `setup`, with a loan of the
    accessor chain's root receiver.
  - The emitter keeps both shapes of the deleted lowering
    (`reference_operand`, `reference_result_place`, `close_setup`,
    `crates/mojito-emit`).
  - Lever: one path for every producer, picked by the use and not by
    the callee's kind.
  - Probe: `tests/emit_test.rs`'s `te` (`ref.read` of a bare handle)
    against `emits_call_reference_results`' `copy_rr` (a
    `$call_ref_r<N>` slot's read).
  - Probe: `print(two(ref_of(n, 1), noisy(2)))`, where both callees print
    their name and `ref_of` returns a reference to its argument, prints
    `ref_of` then `noisy` at the pin and the reverse in Mojito. A free
    call is itself moved to its consumer's setup, after the arguments
    written after it (`begin_awaited_setup_read` before the call in
    `direct_call`,
    `mojito-emit/src/calls.rs`). A method's and
    an accessor's call (`c.get(1)`, `c[1]`) stay where they are written.
  - Probe: `two(ref_of(n, 1), bump(n))` over a `bump(mut n: Int)`, the same
    order seen through a write.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3399 A `return` inside a `try` part traps when the function returns
  its named result by value**

  `def o(c: Bool, out x: Bool)` with `x = c` then `try: x = True; if c:
  return` and `finally: pass` prints `True` for `print(o(True))` at the
  pin. Mojito stops with "vm: control reached `hlcf.unreachable`".
  - Cause: a named result Mojito does not pass in memory is a local slot
    each exit returns. The emitter skips `try` parts, since a `finally`
    copied before the exit may still write the result, so a `return`
    inside a part returns nothing.
  - Upstream passes an `out` result in memory, so its `return` needs no
    value. A raising initializer, whose `out self` Mojito passes in
    memory, runs.
  - Site: `Emitter::exit` and `try_part` in
    `crates/mojito-emit/src/stmts.rs`.
  - Probe: the program above, and the same with `except: pass` in place
    of the `finally`.
  - Probe: a non-raising `__init__(out self, c: Bool)` of a
    `TrivialRegisterPassable` struct with `self.b = c` and the same `try`
    prints `True` for `print(R(True).b)` at the pin and traps here.
  - Found while landing R3278 (2026-12-21).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3332 The VM loads a compile-time fragment once per application,
  where upstream compiles each concrete function once**

  Upstream's `InterpreterCache` keeps one `ConcreteFunction` per concrete
  function, compiled to `FunctionIRBytecode` the first time any
  application runs it, and the interpreter calls across functions by
  symbol. Mojito loads each application's fragment as a program of its
  own (`ConcreteProgram`, `LoadedFragment`), so a function every fragment
  reaches is loaded again per fragment key.
  - Load each instance once per elaboration, cached by its symbol, with a
    fragment's calls resolving through that cache.
  - At `-O0` the interpreter's passes also run over each fragment's
    clones per fragment key (`native::elaborate::fragments`), where
    upstream runs them once per function. Caching per symbol covers both.
  - Measure with `--timings` over `assets/ok/*ctfe*` and
    `comptime_collections`: each function should load once.
  - Depends on R3331.
  - Model: Opus, Not Planned.

- [ ] **R3381 Copy elision runs after the whole destructor insertion,
  where upstream decides it at each op before that op's deaths go in**

  Upstream's `DestructorInserter::emitDestructors` calls
  `optimizeCopyDestroys` at each op, against the values that die there,
  before it emits their destructors (`CheckLifetimes.cpp:3901`). Mojito's
  `check_lifetimes/copy_destroys.rs` inserts every death first and then
  remove the ones an elision subsumes, as a peephole over the run of
  deaths after each copy.
  - Fold the dialects' copy into `destructors::splice`, where the deaths
    after an op and the loaded deaths before the next are known, so a
    copy's source death is never inserted.
  - A lend's renaming of the call-result slot's deaths, which reaches
    across the body, becomes the insertion placing the source's death
    there.
  - Since R3275 deleted MIR's copy, the insertion's output may change.
  - Probe: the 56 fixtures of `target/probes/r3274/sites-fixtures.txt`,
    which hold every elision kind, keep their output.
  - Depends on R3275.
  - Model: Opus, Not Planned.

- [ ] **R3382 Destructor calls are emitted after the whole destructor
  insertion, where upstream emits each at its death**

  Upstream's `DestructorInserter::emitDestructors` names each dying
  value's destructor, stores a value that is no reference to a
  `__dtor_tmp__` var, and emits the `__del__` call as it inserts that
  death (`CheckLifetimes.cpp:3985`, `emitDestructorCall` at `:4102`).
  Mojito's `check_lifetimes/destructor_calls.rs` inserts every death
  first, then refines pack deaths, spills memory-only registers, and names
  and lowers the calls as a post-pass after copy elision.
  - Fold `destructor_calls.rs` into `destructors::splice`, so a death is
    made as its call.
  - R3381 is its copy elision twin, and the two land together or in
    either order.
  - Since R3275 deleted MIR's copy, the insertion's output may change.
  - Probe: the `check-lifetimes` goldens and the fixtures of
    `target/probes/r3378/oracle/list.txt` keep their output.
  - Depends on R3275.
  - Model: Opus, Not Planned.

- [ ] **R3383 A register-passable value's destructor takes it by value,
  where upstream stores it to a var and passes a reference**

  Upstream's `emitDestructorCall` stores every dying value that is no
  `!lit.ref` to a fresh `__dtor_tmp__` var and calls `__del__` on a
  mutable reference to it, refusing a `__del__` whose `self` is no
  reference (`CheckLifetimes.cpp:4179`, `:4192`). Mojito's drop lowering
  (`check_lifetimes/destructor_calls.rs`) hands a register-passable slot's
  or part's value to `__deinit__` by value, a forwarding `var.use` or a
  `place.move`, and spills only a memory-only register.
  - It reaches every `__deinit__` signature of a register-passable type
    and both backends' passing of `deinit self`, so it needs a plan of its
    own before any slice.
  - Probe: the pin's `lit.call` of `__del__` on a register-passable
    struct (`mojo build --emit` on a pin probe in the pixi env).
  - Depends on R3275.
  - Model: Opus, Not Planned.

- [ ] **R3384 Copies and moves stay uses until drop elaboration's end,
  where upstream emits each as its constructor's call**

  Upstream's `IREmitter::emitCopyOfValue` emits a copy as the
  `__copyinit__` `lit.call` where it lowers the copy to `lit`
  (`IREmitter.cpp:1125`), and `CheckLifetimes`' `elideCopyInitMem`
  retargets that call to `__moveinit__` (`CheckLifetimes.cpp:4771`).
  Mojito keeps a copy or move as a `var.use`, `value.copy`, or
  `value.move` until drop elaboration's end, then names and lowers it
  (`check_lifetimes/constructor_calls.rs`).
  - Fix: lower each copy to its constructor's call where W4 lowers the
    checked program to `lit`, and make copy elision retarget the call.
  - Probe: the `check-lifetimes` goldens and the fixtures of
    `target/probes/r3378/oracle/list.txt` keep their output.
  - Depends on R3275, R3381.
  - Model: Opus, Not Planned.

- [ ] **R3395 A `finally`'s copies keep the names of the compile-time
  parameters it declares, where upstream renames each copy's but the
  first's**

  Upstream's `lowerTryFinally` renames every `ParamDeclAttr` a later copy
  of the `finally` declares, and each reference to it, `<name>f<N>`
  (`mangle`, `LowerSemanticCF.cpp:125-149`), so each copy's parameters
  stay unique in their scope.
  - Mojito's `lower-semantic-cf` (`transforms/lower_semantic_cf.rs`,
    `paste_finally`) renames a copy's values and error slots alone; a
    copied `comptime for`'s binder keeps its name, its references sitting
    in parameter expressions no pass rewrites.
  - Fix: collect the binders the `finally` declares outside a nested
    declaration scope, and rename them and their references in every copy
    but the first, as `mangle` does.
  - Probe: `conformance/probes/finally_copy_comptime_for.mojo` prints
    `k 0`, `k 1` twice and `end` as before, its two copies' binders named
    apart in the `lower-semantic-cf` output (the pin crashes on it).
  - Found while landing R3392 (2026-12-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3304 `automatic-inline` refuses an always-inline callee in the
  caller's own cycle, which upstream inlines**

  Upstream's `canInlineCallee` admits an always-inline callee (`Always`,
  `AlwaysNoDebug`, `AlwaysBuiltin`) before it looks at components, and
  requires any other callee to be `reachable` from a root.
  - The pass refuses every callee in the caller's strongly connected
    component (`CallGraph::readable` in
    `crates/mojito-dialect/src/transforms/automatic_inline.rs`).
  - A sample of 594 `assets/ok` fixtures holds 390 such calls in 195
    programs, all from `std.builtin.format.int._write_int$mono…` to the
    two `std.span._BoundsMessage.write$mono…` instances, which are
    `@always_inline("nodebug")`.
  - The fix takes upstream's order of rules in the pass's walk
    (`CallGraph`), and walks a component's always-inline
    members before the members that call them, as upstream's
    `doneInlining` waits order them.
  - `reachable` goes in beside it, its roots the functions no call names
    and the exported ones: the same sample has no function it leaves out.
  - `tests/dialect_passes/automatic-inline` gains a case of a cycle
    through an always-inline callee.
  - Code changes in about a third of programs: record `--timings` on
    `hello_world`, `dict_methods_growth`, and `string_format_declared`
    before and after.
  - At level 0, `always-inline` follows only the calls of always-inline
    callees (`CallGraph::build`),
    which gives upstream's splices whenever the pin accepts the program.
    Once the shared walk takes upstream's order, level 0 follows every
    callee too.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3307 `stack-reuse` keeps a lifetime marker that names an elided
  allocation and others, where upstream erases it whole**

  Upstream's `StackReuse` erases every user of an elided allocation, so a
  marker naming it goes whole, and `optimizeReadOnlyMemory` drops each
  marker naming a promoted allocation the same way.
  - The pass removes only that operand
    (`stack_reuse::erase_from_markers` in `crates/mojito-dialect`).
  - Reachable where `sroa` splits an allocation into parts one marker names
    and `stack-reuse` elides some of them.
  - The markers kept feed the lifetime-end check of the next `StackReuse`
    run (`mostDominatingAlloc`), so the fix may change which allocations
    elide. Census which corpus programs it changes before and after.
  - Upstream: `Transforms/StackReuse.cpp:776–786` and `:679–684`.
  - Done when the pass erases such a marker whole and a
    `tests/dialect_passes/stack-reuse` case pins it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R867 A conditional's literal arm reaches its carrier
  unmaterialized**

  `x if c else 1` stores an `IntLiteral` register into an `Int` carrier
  slot (`$scN`), where upstream converts the arm to the expression's type
  at the arm.
  - Seen in `String.__init__(capacity_bytes=)`
    (`stdlib/std/string.mojo`), `StringSpan._split_on`, and `_atof_scan`.
  - Until R865 the instance's after-the-fact retyping flipped such slots
    between `Int` and `IntLiteral` by store order; now they keep the
    generic slot type and the mismatch stays in the stored register.
  - The fix is a `MaterializeLiteral` on the literal arm in lowering; a
    structural verifier rule that a `DefVar` source matches its slot type
    then pins it.
  - Found while landing R865 (2026-10-14).
  - Depends on R2709 (which builds the wrapping node the literal arm becomes).
  - Model: Opus, Not Planned.

- [ ] **R2676 `sroa` keeps a struct with a `!lit.ref` field whole, where
  upstream's `SROA` splits it**

  A closure storage holds each by-reference capture as a `!lit.ref`
  field, and its slot and the captured place stay in memory where the pin
  promotes both.
  - MIR's `sroa` refused such a struct by its field's type. The dialects'
    `sroa`, the only copy since R3263, splits by uses and has no
    field-type test, so re-run the probe to find what keeps them now.
  - Probe (formerly R2183): `print(outer(4))` and `print(bumped(4))`, over
    `var y = x` with `@always_inline("nodebug") def get() {imm y}` and
    `var c = x` with `bump() {mut c}`, keep `y` and `c` in memory: the
    storage's `__init__` stores the `ref.make` of each into the unsplit
    field with a `place.store`. The pin promotes both, and `main` folds to
    `print(5)` and `print(10)`.
  - Splitting needs places past a split slot to read alike, here a field
    slot holding a reference the body's `ref.read` loads.
  - Depends on R2182.
  - Model: Opus, Not Planned.

- [ ] **R1308 An inlined initializer's `out self` is a slot of its own the
  caller forwards, where upstream binds the caller's destination**

  `inline-parametric` gives a constructed receiver (`Binding::Out`) a fresh
  slot and forwards it into the caller's `var.store` (`Returned::Out`),
  where upstream's inliner initializes the caller's allocation in place.
  - Two allocations where the pin has one leave `self$inline1` whole,
    as `self.show()` borrows it, beside a split `w`, where the pin's one
    allocation stays whole under that borrow.
  - Probe: `tests/dialect_passes/sroa/forwarded_from_kept_slot.mlir`, from
    `var w = W(3)` over an `@always_inline` initializer that calls
    `self.show()`, keeps `self$inline1` and splits `w`, where the pin has
    one allocation.
  - Found while landing R1267 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3020 A register-passable initializer's `out self` is caller
  storage in MIR, where upstream builds it as the value it returns**

  Lowering and `inline-parametric`'s splice give a register-passable
  initializer's result an allocation that the body stores into and the
  call's register loads (`EntryBinding::Out`), where upstream's
  initializer of such a type returns the value it builds, so the pin's
  first-run splice holds no storage for it.
  - `inline_cost` prices that storage as upstream's IR holds it, for
    nothing (`register_results`,
    `crates/mojito-dialect/src/transforms/inline_cost.rs`, R3015), which
    this entry would retire.
  - Probe: `SIMD.__init__(out self, value: FloatLiteral)` ends in `self =
    Self(mlir_value=res)`, which splices the inner construction's own
    allocation, a load of it, and a store into `self`.
  - The native face of the same convention is R2053.
  - Lever: a plan staging the value form through lowering, the splice, the
    VM, and Pliron, each slice one entry.
  - Found while landing R3015 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1335 `check-lifetimes` does not reject an owned value no path
  ends**

  The lifetime scan (`transforms/check_lifetimes/moves.rs`) rejects an owned
  value ended twice, but not one that reaches an exit unended, where
  upstream's `DestructorInserter` leaves no owned SSA value undestroyed.
  - The rule: report an owned value live at a function or region exit after
    drop elaboration.
  - Before landing it, take a census: the rule on, `run` over `assets/ok`
    and `assets/ownership_ok`. File any new shape's cause. The one of
    2026-10-24 found an owned `Error` read in a `try` handler no raise
    reaches, which has been a load of the handler's error slot since R1326.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2326 A call through a generic callable value names its callee
  by a register**

  A call through a `def[...]` binder, a generic lambda, an expression
  callee, or a generic nested `def`'s closure passes its callee as a
  register of a generic function's type (`const param(F)`, `closure.make`), where
  upstream's `kgen.call` names it as an attribute: a symbol, a
  `#kgen.param.decl.ref`, or a `#kgen.bind_params`.
  - The call already carries its instantiation
    (`Emitter::value_target`, `mojito-emit/src/callables.rs`); only
    the callee is still a run-time operand.
  - The elaborator erases the register once the call folds
    (`erase_folded_generic_callees`, `native/mono/specializer.rs`).
  - Lever: a call whose callee is a compile-time attribute (a `ParamKey`
    the elaborator closes to a symbol per instance), so no such register
    exists.
  - Size: every `CallIndirect { callee, .. }` reader in `mojito-emit`,
    `mojito-dialect`, and `mojito-native` (about 30 files). Split it by
    reader group on planning if one session cannot land it.
  - Probe: `func(a, a)` in `apply_value`
    (`assets/ok/callable_binder_parameter_inference.mojo`), `F[3]()` in
    `def ap2[F: def[n: Int]() thin -> Int, k: Int]()`, std's
    `(hook.value())(x)` in `simd._pow`, and `(lambda [N: Int](x: Int) {}
    -> Int: x + N)[5](3)` (`assets/ok/lambda_generic_comptime.mojo`) show
    no `generic_func`-typed register in `emit-mir`, output unchanged on
    both backends.
  - Probe: `pre_elaboration::lambda_generic_comptime` (`scripts/focused
    --filter lambda_generic_comptime`) fails with the pipeline off: the
    immediately invoked generic lambda's slot and registers "keep symbolic
    type `def[N: Int](Int) capturing[] -> Int`", since without mem2reg the
    callee stays a slot read the erasure does not reach.
  - Found while landing R2312 (2026-11-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3100 `CallParamArg` keeps a `value` register field that no site
  sets**

  Once a subscript's index is an attribute (R3099), no compile-time
  argument holds a run-time register, so the field and everything that
  carries it are dead weight beside upstream's attribute-only call.
  - Delete `CallParamArg::value` (`crates/mojito-dialect/src/value.rs`).
  - Delete the dialect's `PayloadParamArg::value`, `registers_held`,
    `verify_attribute_arguments`, and
    `RaiseEdgeInterface::trailing_registers`.
  - Probe: every `CallParamArg` the emitter builds has `value: None`, and
    the corpus output is unchanged.
  - Depends on R3099.
  - Model: Opus, Not Planned.

- [ ] **R2330 The verifier accepts a trait-dispatch call that binds no
  requirement**

  Upstream's symbol verifier rejects a `lit.call` to an unknown callee.
  A `kgen.call_param` naming no requirement is refused, but
  `CallUses::verify_method` (`kgen/call/verify.rs`) accepts a
  `__trait_dispatch.…` `mojito.call_method` whose requirement
  `KgenModule::call_requirement` does not find.
  - Fix: once every dispatch call binds, report one that does not.
  - A census of unbound dispatch calls leaves out a `def(...)` bound's
    `__call__`, which `verify_call_method` checks by its function type,
    and `verify_inflated` by an inflated callee's signature.
  - Found while landing R2319 (2026-11-18).
  - Depends on R3129, R3136, R1496.
  - Model: Opus, Not Planned.

- [ ] **R2333 A membership link inside a chained comparison does not
  call `__contains__`**

  Upstream spells a chain's `j in s` link as `s.__contains__(j)`, whose
  receiver is the right operand, as a lone `in` is. The emitter
  (`crates/mojito-emit/src/operators.rs`) refuses the link
  ("operator.compare_chain_contains is not emitted yet"), and
  `infer_compare_chain` checks it with no call site of its own.
  - Probe: `0 < k < j in s` over a struct with `__contains__(self, o:
    Int)`. The pin prints `False`.
  - Probe: `0 < 1 in l` over `l: InlineArray[Int, 2]`, and `0 < k in l`
    over `l = [1, 2, 3]`. The pin runs both.
  - Found while landing R2322 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2334 A chain's first middle that a link's `var` parameter takes
  fails verification**

  Upstream copies the middle into the first link's `var` parameter, since
  the second link reads it again, and moves it into the second link's
  temporary. `chain_middle` (`mojito-emit/src/operators.rs`) binds the
  middle `Owned` for both links, and the copy it lowers to reaches
  `canonicalize` as a `__copyinit__` call passing a value where `copy:
  Self` is taken by address.
  - Probe: `a < b <= c` over `__lt__(self, var o: Self)` and a read
    `__le__`, with a printing copy initializer: Mojito fails verification
    ("keyword argument 'copy' of 'S.__copyinit__' is received by address
    but passes a S value"); the pin prints `copy 2 / lt 1 2 / le 2 3 /
    True`.
  - The lone `a < b` over the same `var o` runs as at the pin.
  - Probe: `a < b^ < c` over a type that is not `Deinitable` names
    `'(expression temporary)'` abandoned, since `chain_middle` moves `b` into a
    slot of its own. The pin reads `b` where it lies and names `'b'`.
  - Found while landing R2322 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3127 The verifier holds a method's `kgen.call` to neither its
  receiver's type nor its reference result's mutability**

  Upstream verifies a `kgen.call` against its callee's whole function
  type, the receiver operand and the result included. `verify_call`
  (`crates/mojito-dialect/src/kgen/call/verify.rs`) never compares the
  receiver with the method's owner, and `verify_result` compares a
  reference result's referent alone.
  - Probe: pass an `Other` value as the receiver of a `Reg.itself` call in
    `tests/dialect_verifier/kgen/call.mlir`: it verifies.
  - Probe: retype the result of a call of `def item(ref self) ->
    ref[self.reg] Reg` on an immutable receiver from an immutable to a
    mutable reference: it verifies.
  - Found landing R3116 (2026-12-13).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2336 The verifier does not compare a spread pack against its
  collector's element type**

  Upstream's `lit.call` passes the pack it builds as one operand of the
  collector's type. `Call::verify_spread` (`kgen/call/verify.rs`) checks
  only that a spread operand is some pack kind (`VariadicPack`, `Tuple`,
  `RuntimePack`, a variadic list), and no check compares a `**` operand
  against `kw_variadic`.
  - Fix: compare the spread operand's element types against
    `declaration.variadic`, and the `**` operand against the keyword
    collector's type, at the direct, method, and indirect call sites.
  - Probe: swap the spread operand of `g(a)` over `def g(*xs: Reg)` for a
    `VariadicList[Other]` value: it verifies.
  - Found while landing R2324 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2337 A sized-integer index into a `Some[Indexer]` accessor
  passes a value where the template takes an address**

  `assets/ok/indexer_collection_subscript.mojo` fails verification:
  "argument 0 of 'List.__getitem__$ov$Some[Indexer]…' is received by
  address but passes a Int32 value", and the same for `Array` with `Int8`.
  Upstream passes a `read` of a type its template does not prove
  register-passable as a `!lit.ref` until `LowerArgConventions` reads it
  through in the instance.
  - Cause: the subscript lowers the index by value at the template
    accessor, whose `idx: Some[Indexer]` `by_address_parameter` takes by
    address.
  - Fix: address the index operand by the accessor's declared verdict, as
    `Emitter::hold_index` addresses an augmented store's.
  - Probe: `mojito check assets/ok/indexer_collection_subscript.mojo`.
  - Found while landing R2324 (2026-11-18); it fails with R2324's rule
    off too.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2046 With the library linked from source, a compile-time call
  passing a `String` to a `ref` parameter reads an unresolved value**

  `MOJITO_STD_PACKAGE=0 mojito run
  assets/ok/comptime_application_ref_parameter.mojo` fails with "unsupported
  compile-time application `bc` reads an unresolved value
  `__module$std$string$String("abc", "abc")`", where the package-linked run
  prints the pin's output.
  - The application is `bc(String("abc"))` in `H`'s `comptime m`, `bc`
    taking `ref s: String`.
  - It was hidden until R1934 (2026-11-08): the source-linked run failed
    verification of `CompilationTarget.unsupported_target_error` first.
  - Probe: the same run with the package linked, and compare.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2692 The bare lang-item rows link under their declared names, not
  their modules'**

  `List`, `Int`, `Bool`, `SIMD`, `Pointer`, `Slice`, and the other rows
  whose `linked` column is the bare name link unqualified, while upstream
  names every declaration by its module (`std.collections.list.List`).
  - They cannot qualify yet because a type's `Display` is both its identity
    text (specialization symbols, reflection) and its diagnostic
    spelling, so a qualified row prints its linked name in every message.
  - `String` qualified only by teaching each reader both spellings
    (`types::is_stdlib_string_struct`); repeating that per row is the
    shortcut, not the fix.
  - Probe: with `List`'s row qualified, `f(List[Int]())` against `x: Int`
    reports "expected Int, found `__module$std$collections$list$List[Int]`".
  - Probe: qualifying `List` needs imports in
    `stdlib/std/builtin/reversed.mojo`, `builtin/string_literal.mojo`, and
    `math/math.mojo`, which name it without one; a new import must not
    reorder `std.sys._io` after `std.io.io` (R592).
  - Probe: `mojito run stdlib/std/collections/list.mojo` (and `dict.mojo`)
    fails an origin check, though the entry's declarations are renamed to
    `__main__`.
  - Found while landing R607 (2026-11-29).
  - Depends on R606, whose diagnostic spelling through `unqualified_type_name`
    frees `Display` to stay identity text, and R592.
  - Model: Opus, Not Planned.

- [ ] **R561 A package body's types name the package check's binding
  owners**

  149 of the bundled library's 874 bodies carry 1,259 `origin_place`
  roots that are the package build's check-local binding owners, each at
  or past the body's variable count.
  - Mostly in register types and a subscript call's reference result
    type.
  - The package's bytecode carries them as bare numbers under
    `origin::encoding_packaged_owners`, the one place an `OwnerId`
    encodes.
  - Upstream's types name SSA values or origin parameters, never a
    check-local binding.
  - The lever: lowering closes a type's owner roots to the variable
    `owner_vars` maps each to, or to an unbound origin; then the permit is
    deleted.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2198 The owned collector's tuple stand-in outlives R2197**

  Once an owned collector is an owned `VariadicPack`, the code that made it
  a tuple of values is dead and should go.
  - `Replacing::type_parts`'s `VariadicPack(*Ts)` to tuple arm
    (`kgen/parameter_replacer.rs`) goes once `call_defaults::collector_type` closes the
    pack binder itself and returns `bound_variadic_pack_type`.
    the `VariadicPack` application stays, as a value pack constant's type.
  - `pack_deaths`'s `owned_pack` parameter and reverse-order branch
    (`pack_deaths.rs`) go, with `mojito_dialect::slots::owned_pack_slot` and
    its callers in `value_set.rs` and the dialects'
    `refine_packs` (`check_lifetimes/destructor_calls.rs`). The
    `RuntimePack` path stays.
  - The `check-lifetimes` golden `pack_drop_refined` spells an owned
    collector's tuple, so it is respelled or removed with that branch.
  - The calls' spread verifier (`kgen/call/verify.rs`) drops its
    `VariadicPack(_)` and `Tuple(_)` admissions.
  - The `__RuntimeTuple(*args^)` spread arm (`mojito-emit/src/calls.rs`)
    and `Checker::infer_unbound_pack_construction` go.
  - That arm is the last producer of `mojito.tuple_make`, which concrete ops no
    longer admits: with it gone, remove `mojito::slot::TupleMakeAttr`, and
    rewrite the `mojito.tuple_make` lines of the `inline-parametric` and
    `check-lifetimes` pass cases as `struct.create`.
  - Audit the remaining owned-collector cases of the `VariadicPack` application
    (checker indexing and iteration, `mojito-emit/src/exprs.rs`'s `VariadicStorage`,
    `mono/spread.rs`, `mono/infer.rs`). If `VariadicStorage` loses its last
    producer, remove it.
  - Since R2832, concrete verification refuses a call-less `index.get` and
    neither backend runs one, so a `TupleStorage` or `VariadicStorage`
    read that the emitter still emits (`index_expr`, `instruction.rs`'s
    tuple destructuring) must be gone before elaboration ends. None
    survives in smoke, focused, or an owned `var *a: *Ts` read.
  - Probe: `rg 'owned_pack_slot|infer_unbound_pack_construction'` finds
    nothing.
  - Depends on R2197.
  - Model: Opus, Not Planned.

- [ ] **R1929 A read collector cannot keep alive the owner of an element
  read through a call's reference result**

  A call's reference result binds through a hidden mutable `ref` slot
  (`$call_ref`, `Lower::reference_result_place`) or a pointer
  register, whose owner is reachable only through an origin, so a
  `VariadicPack` element read through it keeps no owner live by name,
  where upstream's pack carries the elements' origin.
  - Probe: `print("end", o.value().v, c.t.v, h.o.value().v)` destroys
    `h`, `o`, then `c` after the call, where the pin destroys `c`, `h`,
    `o` (`assets/ok/condition_truthiness_reads_in_place.mojo`).
  - Keeping the hidden slot alive past the call instead is rejected when
    a later argument reads the origin: `print("i", xs[0].v, len(xs))`
    over an owned `VariadicList` reports "access to 'xs' conflicts with
    live reference", since the slot is a mutable loan where the pin's
    pack element is an immutable reference.
  - Probe: `print(idn(wp)[].v)` over `var wp = Pointer(to=w)` and
    `idn` returning its pointer argument destroys `w` before the call,
    where the pin destroys it after
    (`assets/ok/call_result_pointer_deref_keeps_owner.mojo`). The element
    is a value read through the returned pointer, whose register carries
    the loan on `w`; the slot the pack binds the value to does not.
  - Probe: `var p = Pointer(to=x)`, `var pp = Pointer(to=p)`, `var q =
    pp[]`, `print(q[])` destroys `x` before the print on the VM, which
    prints `0`; the pin and Pliron print `4`. So does
    `(Pointer(to=left), 7).reverse()` printed without a later use of
    `left` (`7 0` on the VM, `7 4` on the pin).
  - Probe: `var p2 = pop.load(Pointer(to=py)._mlir_value)` over `var py =
    Pointer(to=y)`, then `print(p2[])`, prints `0` on the VM, where the
    pin and Pliron print `y`.
  - Probe: `print(t.p[])` over `var t = View(Pointer(to=m))`, a struct
    holding a `Pointer` field `p` and never read again, destroys `t` after
    the call, where the pin destroys it before: the element's origin is
    `m`'s, and `t` only held the pointer (found while landing R3463,
    2026-12-23).
  - Probe: a call of `show(a, b)` over `def show[*Ts: Writable](*args: *Ts)`
    binds `args.origin` to an untracked origin (`mojito import-mojo`), the one its
    collector is built over. Upstream binds it to the origin of `a` and `b`, so its
    call names what it borrows (found while landing R3817, 2026-12-30).
  - Probe: over a `Noisy` whose destructor prints, `ref v = make("t").view()`,
    `var y = make("y")`, `print(v, y.name)` destroys `t` before `y`, where the
    pin destroys `y` first. `Emitter::postlude` keeps `y` alive after the call
    and not `t`, which the element reaches through the `ref` binding
    (`Borrowed::kept`, `mojito-emit/src/collectors.rs`).
  - Probe: `both(make("a"), make("b"), make("c"))` over `def both(a: Noisy, *d:
    Noisy)` destroys `a` before `c` and `b`, where the pin destroys `c`, `b`,
    `a`: the postlude keeps the collected ones alone (found while landing R3874,
    2026-12-31).
  - Lever: give a read of a reference result an immutable reborrow, or
    record the result's owner on the element, so `reference_pack`
    can keep the owner itself alive.
  - Found while landing R1921 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2451 A method's receiver is held apart from its parameter list**

  Upstream's receiver is a method's argument 0, its convention and `ref`
  clause that argument's type, where `MethodSig` keeps it apart
  (`has_self`, `self_convention`, `self_ref`, `receiver_index`).
  - So every rule over arguments needs a receiver twin: the receiver's
    `ref` contract is solved by its own pair in
    `instantiate_method_generics` and checked by
    `Checker::check_receiver_ref`, beside the slots' loop.
  - Lever: store the argument-0 view `with_receiver_parameter` already
    builds for a method value as the signature itself, and read the
    receiver as slot 0 everywhere.
  - Found while landing R2412 (2026-11-21).
  - Probe: `mojito.fn_decl`'s `method` flag tells a receiver from a
    parameter spelled `self` (`docs/notes/hlcf-dialect.md` §Gaps).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2452 A `#lit.struct` field attribute is read only at an `index`
  or `i1` field**

  KGEN parses each field's attribute at the field's declared type, and
  Mojito has no attribute reader keyed by an expected type, so any other
  field type is rejected as outside the subset.
  - Probe: `__mlir_attr[`#lit.struct<{d = #kgen.dtype.constant<si32>}> :
    `, D]` with `struct D` declaring `var d: __mlir_type.`!kgen.dtype``.
  - Probe: the same over a `!kgen.simd` or `!kgen.string` field.
  - Lever: `lit_struct_field` (`checker/constraints.rs`) reads the value
    through `typed_mlir_attribute` at the field type's MLIR spelling, which
    needs a type to MLIR type-text inverse of `AstType::mlir_named`.
  - Found while landing R2407 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2453 A `#lit.struct` of a generic struct application is
  rejected**

  `Checker::lit_struct_attribute` builds only a non-generic struct's value,
  where the pin builds any `!lit.struct` instance.
  - Probe: `__mlir_attr[`#lit.struct<{x = 1}> : `, Box[Int]]` with
    `struct Box[T: AnyType]` declaring `var x: __mlir_type.index`.
  - Lever: a constant holds its struct's arguments, so build it with
    `LITStructAttr::constant` at the applied struct, its field types through
    `substitute_at`.
  - Found while landing R2407 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2443 `Pointer` declares no implicit mut-to-imm `__init__`**

  `std/memory/pointer.mojo` does not declare upstream's `@implicit
  __init__(other: Pointer, out self: Pointer[other.T,
  ImmOrigin(other.origin), address_space=other.address_space])`; the
  compiler's builtin mut-to-imm pointer coercion stands in for it.
  - Its signature now checks: a bare `Pointer` parameter's origin is a
    per-call binder, so `def f(other: Pointer) -> Pointer[other.T,
    ImmOrigin(other.origin), address_space=other.address_space]` prints
    `5` over `Pointer(to=x)`, as at the pin.
  - Declaring it adds an implicit conversion to every `Pointer` overload
    set beside the builtin coercion, so the builtin must retire with it.
  - Probe: `def r(p: ImmPointer[Int, _]) -> Int` called with a mutable
    `Pointer(to=x)` resolves through the declared `__init__` at the pin.
  - Found while landing R2419 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2496 `Pointer.swap_pointees` and the `unsafe_load`/`unsafe_store`
  family are not declared**

  The bundled `Pointer` omits upstream's custom-self memory members, which
  `@__allow_legacy_custom_self_type` no longer blocks.
  - `swap_pointees[U: Movable](self: MutPointer[U, _], other:
    MutPointer[U, _])`: its body needs `MaybeUninit`, `unsafe_memcpy`, and
    `IsTriviallyMovable`.
  - The seven `unsafe_load`/`unsafe_store`/`_store` overloads over
    `Pointer[Scalar[dtype], ...]` receivers, which differ by receiver type
    and index type.
  - The strided, gather, and scatter forms follow the same receivers; split
    them into their own entry if the session runs long.
  - A receiver spelled through the `MutPointer` alias gets its origin
    binder from `auto_parameterize`, as a bare `Pointer` does.
  - Probe: `p.swap_pointees(q)` over two `Pointer(to=…)` values reports "no
    method 'swap_pointees'" and runs at the pin.
  - Found while landing R2468 (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2497 The bundled `Span` lacks upstream's custom-self members**

  Upstream's `Span` declares eighteen members under
  `@__allow_legacy_custom_self_type` (`self: MutSpan[U, _]`,
  `self: Span[Scalar[dtype], _]`), of which only `unsafe_deinit_elements`
  is bundled.
  - Among the rest: `__contains__`, `copy_from`, `__eq__`/`__ne__`,
    `unsafe_swap_elements`, `swap_elements`, `reverse`, `apply`, `count`,
    `_binary_search_index`, `unsafe_deinit_elements_with`, and
    `unsafe_assume_init`.
  - `unsafe_deinit_elements_with` takes `f: Some[def(var U)]`, which the
    bundle spells with an explicit binder (R813).
  - Probe: `List.deinit_with` inlines `unsafe_deinit_elements_with`'s loop,
    and `_ListIterOwned.__deinit__` loops `unsafe_deinit_pointee` where
    upstream calls
    `Span(self._list)._unchecked_subspan(...).unsafe_deinit_elements()`,
    which also needs `Span._unchecked_subspan`
    (`stdlib/std/collections/list.mojo`).
  - Found while landing R2467 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3829 A mutable pointer converts to one over an immutable union that
  holds its origin, which the pin refuses**

  `var p: Pointer[List[Int], ImmOrigin(origin_of(x, y))] = Pointer(to=x)` runs in
  Mojito. The pin rejects it with "invalid call to '__init__': lacking evidence to
  prove correctness".
  - Upstream's `OriginType::covers` compares the origin with each member of the
    union, which the union casts to immutable, so only an immutable `x` is one.
  - `origin::provenance_coerces` compares the places below their casts, and then
    the two mutabilities.
  - `Pointer(to=x)` over an immutable `x` converts at both compilers.
  - Probe: `origin_of(x, y)` over a mutable `x` and an immutable `y` as the
    annotation is refused at the pin too.
  - Found while landing R3824 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2461 A call result's type names an origin it holds no loan on
  unless an argument lent it**

  `var v = mk[origin_of(a, b)](7)` over `def mk[o: Origin](k: Int) -> V[o]`
  destroys `a` and `b` before `v`'s last use, where the pin prints `use 7
  del 2 del 1 end`.
  - A construction already lends what its result type names
    (`Emitter::construction_loans`, `crates/mojito-emit/src/loans.rs`).
  - A call that is not a construction still falls to
    `result_argument_borrows`, which lends only what its arguments carry.
  - Upstream's lifetime checker extends every origin a live value's type
    carries, whatever produced the value.
  - Probe: the `mk` program above, with a `D` whose `__deinit__` prints.
  - Probe: `var it = Span(xs).__iter__()`, a `__next__`, `xs.append(7)`, and
    another `__next__`, which the pin refuses with "use of invalidated interior
    reference" and Mojito runs. A `for` loop's iterator is lent what its type
    names already (`Emitter::get_iter`).
  - Found while landing R2429 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2462 A `Pointer` annotation in a signature cannot name a
  parameter's place**

  `def one(ref a: Int) -> Pointer[Int, origin_of(a)]: return
  Pointer(to=a)` fails with "Undefined variable 'a'", where the pin prints
  `5` for `one(x)[]`.
  - The same result spelled `-> Span[Int, origin_of(a)]` runs: a struct
    argument falls back under `signature_origin_leniency`
    (`checker/type_resolution.rs`, `checker/generics.rs`), while
    `pointer_origin_arg` has no such path.
  - Probe: the union form `-> Pointer[Int, origin_of(a, b)]` fails the
    same way.
  - Probe: the lenient struct spelling over a parameter's field rejects a
    method's result. With `def span(self) -> Span[Int, origin_of(self.l)]`
    on `Box`, `def fwd(b: Box) -> Span[Int, origin_of(b.l)]: return
    b.span()` fails with "cannot implicitly convert" between two types
    that print alike, where the pin runs it (found landing R3429,
    2026-12-23).
  - Probe: `return w.x.strip()` from `def f(w: W) ->
    StringSpan[origin_of(w.x)._get_owned_interior["bytes"]]` fails the same
    way, and so does `self.x.rstrip()` in a method. `w.x[byte=0:2]` runs.
  - Probe: the lenient struct spelling runs to a wrong value. Over
    `struct Cursor[mut: Bool, //, o: Origin[mut=mut]]` holding a `Pointer[Int,
    Self.o]`, `def r(ref x: Int) -> Cursor[origin_of(x)]: return
    Cursor(Pointer(to=x))` prints `0` for `print(r(y).p[])` over `var y =
    6`, where the pin prints `6`. The caller's result type keeps `r`'s
    parameter place (`origin_place { root: <r's x> }`), never rebased onto
    `y`, so the caller drops `y` before the read.
  - Probe: `def f(ref a: S) -> Pointer[Int, origin_of(a.b)]`, over a field
    of the parameter, fails the same way (found while landing R3486).
  - Probe: an argument typed `mut bag: Bag[origin_of(pair.first)]` after `ref
    [o] pair: Pair` stops with "Undefined variable 'pair'", where the pin runs
    it (R3588).
  - Found while landing R2429 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3826 A function's result type leaves `origin_of(x)` of its own argument
  unbound**

  `def make(mut xs: List[Int]) -> P[origin_of(xs)]`, over a `struct P[m: Bool, //,
  o: Origin[mut=m]]`, is declared with an unbound origin in the result, where
  upstream's names the argument's implicit origin.
  - The call finds the caller's origin from the body's contract instead, so the
    program runs. `mojito import-mojo` shows `Unbound : lit.origin <Known(true)>`
    in the type of `make`.
  - Cause: `signature_origin_leniency` (`checker/type_resolution.rs`,
    `checker/generics.rs`) resolves the argument to an unbound origin.
  - Probe: the result of `assets/ok/call_result_pointer_field_read.mojo`'s
    functions holds no unbound origin.
  - Found while landing R3824 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3827 A `mut` read of a pointer to a call's reference result names the
  callee's own parameter**

  `Pointer(to=t.either(o, True)).mut`, over a method `either(ref self, imm o:
  List[Int], c: Bool) -> ref[self.x, o] List[Int]`, holds `$self_is_mut` of
  `either` in the caller, which declares no such parameter.
  - A build with debug assertions refuses the module: "invalid use of parameter
    with no declaration `$self_is_mut` of `Two.either`". A release build prints
    `False`, as the pin does.
  - The result's mutability is the `and` of the callee's own and `False`, so the
    call must bind the first before the read is recorded.
  - Found while landing R3824 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2501 Above the MIR waist a pointer's copies, loans, and origin
  binding are still the compiler's rules, not the declared `Pointer`
  struct's**

  Below the waist a pointer is the declared struct, but the checker,
  symbol, and comptime crates read it through the staging accessor
  `AstType::non_pointer_struct` (`mojito-checked`), which answers `None`
  for a decoded pointer.
  - Retire `AstType::non_pointer_struct`: every caller in `mojito-checked`,
    `mojito-checker`, and `mojito-comptime` goes back to
    `AstType::non_simd_struct`.
  - Checker guards to drop: `reconcile_origins` (`origins/solve.rs`),
    `defer_bound_mutability`, `conversion_instantiation`, and
    `direct_conversion_constructor` (`checker.rs`),
    `constructed_unification` and the copy construction
    (`declarations.rs`), the slice subscript (`indexing.rs`),
    `bind_unbound_tails` (`type_resolution.rs`), and the comptime lifting
    and `parameter_value_type` (`comptime_validation.rs`).
  - Type guards: the struct arm of `AstType::coerces`
    (`ast_type/conversions.rs`), `unqualified_type_name`
    (`reflected_names.rs`), and `domain::is_unresolved_struct`.
  - Elaborator sites that wait on the checker: `declared_operator_receiver`
    and `witness_operator_receiver` keep a pointer's `+`/comparisons as
    builtin operators, since the checker lowers pointer arithmetic over a
    normalized index; `closing`'s `pointer` runs ahead of its
    struct arm (`mono/closing.rs`), since the struct arm rebinds a
    pointer's `mut` and the pipeline-off path then fails "MakeRef
    destination recovers permission"; `unify`'s
    `pattern.is_pointer() != actual.is_pointer()` (`mono/unify.rs`); and
    `infer_call`'s pointer self-instance (`mono/infer.rs`).
  - Probe: dropping only the staging exclusion stops the bundled library
    from packaging: `coerces`'s pointer arm compares two deferred `mut`
    placeholders exactly ("cannot implicitly convert
    'Pointer[mut, T, origin_of(self)._get_owned_interior["element"], …]'").
  - Probe: past that, `Span[Byte](unsafe_ptr=data, length=n)`
    (`std/hash/_ahash.mojo`) found no overload while `origins/subst.rs`
    bound a pointer by a struct pass and pointer passes in turn; one
    substitution binds it now, so re-run the probe.
  - Probe: past that, `Span.__init__(ref [Self.origin] array: Array[…])`
    fails, since `rebase_self_place_pointer` reads the pointer's
    `origin_of(self)` argument only after the struct substitution has
    already rewritten it.
  - Decide whether pointer instance symbols change (`mojito-symbol`), and
    plan the package bump if they do.
  - Probe: `Pointer`'s own `origin: Origin[mut=mut]` declares no implicit
    `_mlir_origin` binder (R2816), since `POINTER_PARAMS` and
    `lit::application::pointer_over` fix its four slots; the pin prints
    `std.memory.pointer.Pointer[True, {}, SIMD[DType.int, 1], {}, 0]`.
  - The mut-to-imm coercion is `coerces`'s pointer arm today; the struct
    arm rejects it without the declared implicit `__init__` (R2443).
  - Depends on R2487, R2513, R2443.
  - Model: Opus, Not Planned.

- [ ] **R2502 Pointer arms beside a struct arm answer what the struct arm
  already answers**

  Once both halves read the declared `Pointer`, these arms give the
  struct rule's answer and should go.
  - `drop_runs_no_code_within` (`declarations.rs`): `Pointer` declares no
    `__del__`.
  - `carries_references` (`mojito_dialect::type_facts`): the struct arm sees the
    `Origin` argument.
  - `member_parts` (`crates/mojito-dialect/src/struct_reads.rs`).
  - `copy_is_identity`'s `|| ty.is_pointer()` (`types.rs`).
  - `modeled_trivial_register_passable` and the `Writable` row
    (`conformance.rs`).
  - The conformance bridges in `traits.rs` and `availability.rs`.
  - The pointer disjuncts in `type_resolution.rs` and the pointer
    construction arm of `call_inference.rs`, dead once the struct arm sees
    a pointer.
  - Keep the arms that are pointer semantics: address, place projection,
    FFI `CType`, provenance decode, and diagnostics.
  - Depends on R2501.
  - Model: Opus, Planned.

- [ ] **R2504 The checked callable display drops a `ref` result, so a
  `ref`-result contract spells and keys as a value-result one**

  `write_callable` (`mojito-dialect/src/display.rs`) prints the value's type and
  ignores that the result is a reference, where upstream's function type prints
  its result convention.
  - `type_key` (`mojito-symbol`) keys a callable bound through that display,
    so `def(ref a: Int) -> ref[a] Int` and `def(ref a: Int) -> Int` bounds
    key alike (`apply$ov$F$Callable$def$Int$$$$$Int…`).
  - The declaration side keeps it as `FunctionTypeExpr::ret_reference`
    beside the referent annotation.
  - Probe: two overloads of one function whose callable bounds differ
    only in a `ref` result.
  - Found while landing R2491 (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1292 The VM keeps a `lit.try`'s `else` region optional, where every
  `lit.try` has one**

  A `try` with no `else` holds upstream's stub, a lone `lit.try_yield`. The VM
  decodes the stub as no region at all (`RegionOp::Try`'s `orelse`,
  `crates/mojito-vm/src/machine/regions.rs`, from `TryOp::has_stub_else` in
  `machine/dialect.rs`), so the two cases step differently.
  - Fix: make `orelse` a block like an `if`'s, and delete the case for none.
  - Measure what the extra step costs in `benchmarks/`.
  - Found while landing R1264 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2129 A builtin type's bracket binder keys its arguments by a
  checker table, where the bundled library declares the type**

  `List`, `Set`, `Dict`, `Tuple`, `Variant`, `Pointer` and its aliases,
  and `SIMD`'s positional reader key each bracket attribute by a
  `BuiltinParam` table (`DeclaredAttributes::of_builtin`,
  `checker/type_resolution.rs`), though each has a bundled declaration.
  - Upstream binds an application of each through the declaration's own
    parameter list, as any struct's.
  - Probe: the `LIST_PARAMS`, `SET_PARAMS`, `DICT_PARAMS`, `PACK_PARAMS`,
    `POINTER_PARAMS`, `FIXED_POINTER_PARAMS`, and `SIMD_PARAMS` tables.
  - Probe: `pointer_construction_attributes` keys a `Pointer[...]
    (_mlir_value=k)` construction's bracket by `POINTER_PARAMS`.
  - Probe: `Variant`'s `isa[T]`, `unsafe_get`, `set`, `unwrap`, and
    `replace` key by `T_PARAMS`/`VARIANT_REPLACE_PARAMS`
    (`checker/inference.rs`), not the bundled methods' lists.
  - The lever: key by the linked struct's `DeclaredParam`s, keeping a table
    only for a seam program linked without the library.
  - Done when no table names a type the bundled library declares.
  - Probe: `scripts/check-stdlib-names --list
    crates/mojito-checker/src/checker/type_resolution.rs` shows the 20
    spellings the tables' callers pass; landing this lowers its row of
    `conformance/stdlib-names.tsv`.
  - Found while landing R2125 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2130 A call-shaped builtin keys its bracket arguments by a
  checker table, where upstream declares a library function or alias**

  `external_call`, `_unqualified_type_name`, the `IsTrivially*` trait
  tests, and `TypeList.contains` are typed by checker rules, which key
  their bracket attributes by a `BuiltinParam` table spelling upstream's
  list.
  - Upstream declares `external_call[callee, return_type, *types,
    num_fixed_args=]` and `_unqualified_type_name[T]` as library
    `def`s and `IsTriviallyMovable[T]` as a `comptime` alias, bound by the
    ordinary binder.
  - Probe: `infer_external_call` (`checker/ffi_calls.rs`) reads its
    bracket by position, with no declaration at all.
  - Probe: since it types each argument alone, `external_call["fcntl",
    c_int, num_fixed_args=2](fd, cmd, *args)` in `def fcntl[*Ts:
    Intable](fd: c_int, cmd: c_int, *args: *Ts)`, upstream's
    `std/sys/_libc.mojo` body, is "no symbolic rule for an unbound pack",
    so the bundled `fcntl` takes one `arg: c_int` (found while landing
    R1824, 2026-12-07).
  - Probe: `T_PARAMS` for `_unqualified_type_name`
    (`checker/call_inference.rs`), `TypeList.contains`, and the
    `IsTrivially*` tests (`checker/constraints.rs`).
  - Probe: `type_param_argument` (`checker/type_resolution.rs`) rejects a
    keyword, so `_unqualified_type_name[T=Int]()`, which the pin accepts,
    is "named arguments are not supported".
  - Probe: upstream's alias body reads
    `downcast[T, Copyable].__unsafe_is_trivially_copyable`, a requirement
    the bundled `Copyable`, `Movable`, and `Deinitable` do not declare and
    a struct holds only when it writes it, where the pin synthesizes it
    on every struct (`populateSpecialFnIsTrivial`). So `comptime if
    T.__unsafe_is_trivially_copyable:` over `T: Copyable` is "'Copyable'
    value has no attribute", and `comptime if
    String.__unsafe_is_trivially_movable:` is "'String' value has no
    attribute", where the pin takes both arms (found while landing R2910,
    2026-12-07).
  - The lever: declare each in the bundled library and bind its
    application through `resolve_use_params`, deleting its table.
  - Done when only compiler-private names (the storages) key by a
    table.
  - Found while landing R2125 (2026-11-12).
  - Depends on R2129.
  - Model: Opus, Not Planned.

- [ ] **R2131 A bracket a checker rule types keeps one parameter per
  argument, where upstream's op binds each to its callee's declaration**

  `ArenaBuilder::param_args` (`mojito-checked`) builds a call's
  `CheckedParameter`s from the binding its binder recorded, and a bracket
  no declared-parameter binder binds records none, so each of its
  arguments becomes a parameter of its own, in source order.
  - Upstream binds each through the callee's declared list, as any call.
  - Probe: `ptr.unsafe_mut_cast[True]()` and
    `p.unsafe_origin_cast[origin_of(self)]()`, typed by
    `checker/method_calls/builtin_types.rs`.
  - Probe: `Ts.all_conforms_to[Writable]()` and `Self.Ts.all[...]()`,
    TypeList vocabulary typed in `checker/constraints.rs` (R1182).
  - Probe: `r.field_ref[i](this)` (`checker/reflection.rs`),
    `materialize[names[i]]()`, and an element invocation (`Self.Ts[i]()`,
    `objs[0](3)`).
  - Probe: `TypeList[Trait=AnyType, T._union_case_types]()`
    (`std/format/__init__.mojo`), a builtin construction.
  - Not a gap: `Pointer[T, o](_mlir_value=k)` records its binding
    (`pointer_construction_attributes`, `checker/type_resolution.rs`).
  - Probe: a call in a `comptime` member's body, `_max_finite[Self.dtype]()`
    (`SIMD.MAX_FINITE`) and `_get_kgen_string[s]()` (`StringLiteral._from`).
  - Not a gap: an `__mlir_op`'s bracket is its op's named attributes, which
    upstream keys by name, not by a declared list.
  - The lever: each rule records its binding through
    `record_declared_attributes`, keyed by the bundled declaration's list.
  - Done when only an `__mlir_op` builds a parameter per argument.
  - Found while landing R2120 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R759 A `comptime` declaration op holds no compile-time parameter
  list, where upstream's parametric alias declares one**

  A module or local `comptime` alias, a struct's associated member, and a
  trait's `comptime` requirement name no parameters on their ops.
  - The check keeps them privately, in `ComptimeAlias::decls` and in each
    trait's member requirements.
  - `ConformanceFacts::parameterized_associated` covers struct members
    only.
  - The lever: record each declaration's `DeclaredParam`s at a site and have
    `CheckedStmtOp::Comptime`, `CheckedStructComptime`, and
    `CheckedTraitComptime` hold them.
  - Found while landing R630 (2026-10-13).
  - Probe: the dialect carries a struct's associated members with
    parameters of their own in `mojito.struct_decl`'s
    `parameterized_associated_types` and `parameterized_associated_values`
    (`docs/notes/hlcf-dialect.md` §Gaps), since no `lit.alias_decl` holds
    a parameter list.
  - Probe: `lit.trait_decl` holds its `lit.fn` requirements alone, where
    upstream's holds its aliases too. So `verify-parameters` checks that the
    trait a `kgen.get_witness` names is declared, and not that it declares the
    member at that type.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R760 A package unit still encodes declaration-site rows its ops
  now hold**

  A unit's `SiteFacts` shares every `FunctionParam`, `FunctionReturn`,
  `MethodParam`, `MethodReturn`, and `StructField` type row, every
  function and method compile-time parameter list, and their effects, but
  MIR now reads all of them from the declaration ops.
  - Only a nested closure's `FunctionType` row and the struct's own
    parameter list are still read from the sites.
  - The lever: stop sharing the rows the ops hold in
    `DiscoveryResult::units`, and measure the package size.
  - A default wrapper's signature is filled from the same rows in
    `CheckedProgram::new`, after the checker built it with an empty one.
    Filling it where `checker/trait_defaults.rs` records the wrapper's
    sites would let those rows go too.
  - Found while landing R630 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2674 A loop over a temporary iterable leaves its iterator's
  `origin_of(self)` unbound**

  `for k in make()` over `def make() -> List[String]`, with `keys += k`,
  stops with "call of 'StringSpan.__init__$ov$String' leaves its
  compile-time argument `mut` a placeholder (ct_deferred)", where the pin
  runs it.
  - The emitter binds the temporary into the loop's hidden source slot
    (`$iter<N>`, `Emitter::iteration_source`), but the
    checker names no owner for that slot. `rebase_self_struct_result` therefore
    finds no `reference_actual` for `__iter__`'s receiver
    (`struct_iteration_protocol`), and the iterator keeps `SelfParam`.
  - Lever, upstream's shape: the loop's hidden owned binding is
    `__iter__`'s receiver, so its origin is that binding's. Mint the
    binding's owner at the loop site, as `materialize_borrow_owner` mints
    one for a temporary method receiver, and have
    `Emitter::iteration_source` (`mojito-emit/src/iteration.rs`) use it.
  - No corpus fixture reaches it, and R2669's nested rule found none.
  - Found while landing R2655 (2026-11-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2374 The bundled `Span` declares no `write_repr_to`, so
  `repr(Span(xs))` fails where the pin prints `Span[mut=True, …]([…])`**

  Upstream's `Span.write_repr_to` (`collections/span.mojo`) writes
  `fmt.FormatStruct(writer, "Span").params(fmt.Named("mut", Self.mut),
  fmt.TypeNames[Self.T]())` and the elements; the bundled `Span` has no
  such method, and it needs `Self.mut`.
  - The lever: port it, with its `where conforms_to(Self.T, Writable)`
    clause; `std/format/_utils.mojo` already has `FormatStruct`, `Named`,
    and `TypeNames`. A missing piece (`_is_generic_as`) is filed, not
    stubbed.
  - Its `fmt.Named("mut", Self.mut)` binds a compile-time value to a
    `ref` argument (R2424).
  - Probe: `print(repr(Span(xs)))` over `xs = [1, 2]` prints the
    trait's reflective default, `Span[True, SIMD[DType.int, 1],
    _](_data=Pointer[mut=False, …](0x…), _size=Int(2))`, where the pin
    prints `Span[mut=True, SIMD[DType.int, 1]]([Int(1), Int(2)])`.
  - Found while landing R2362's readers (2026-11-19).
  - Depends on R2422, R2424, R2470 (`Self.mut` in a member).
  - Model: Opus, Not Planned.

- [ ] **R2402 An instance spelling may carry its struct's type and value
  arguments but no origin, which readers pair as an erased instance, where
  upstream's instance carries every parameter**

  `DeclaredParams::aligned` (`mojito-dialect/src/kgen/declared_params.rs`) skips
  a struct's origin binders when the arguments hold no origin
  (`skip_origin_binders`), so a spelling with no origin still reads as an
  instance whose origins are unbound.
  - `verify-parameters` refuses an instance that carries no origin
    (`misplaced_argument`, `transforms/verify_parameters.rs`), and no
    fixture's module holds one (2026-12-24).
  - The lever: show that no reader meets one before the emitter either,
    then delete the erased-spelling readers.
  - Probe: `DeclaredParams::instance`
    (`mojito-dialect/src/kgen/declared_params.rs`), which
    `StructDeclOp::associated_type` asks, returns `None` for such a spelling,
    its last erased-spelling exit.
  - Probe: `types_compatible` (`mojito-dialect/src/type_facts.rs`) compares
    struct arguments with origins set aside, so one side holding none passes.
  - Found while landing R2364 (2026-11-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R611 A package unit's facts name the package check's binding
  owners**

  A unit's binding facts carry the build's check-local `OwnerId`, where
  an upstream operand names the value its declaration defines.
  - The facts are an expression's or statement's binding, a capture's,
    and a comprehension binder's; they encode as bare numbers under
    `origin::encoding_packaged_owners`, beside R561's owners in MIR
    register types.
  - Renumbering them per unit would break their match with the origin
    roots inside the facts' types, which the package's type section
    holds once for every unit.
  - The lever: once a type's owner roots name no check-local owner
    (R561's lever, extended to the checked facts' types), encode a
    binding as its declaring occurrence and draw one fresh owner per
    declaration on decode; then the permit goes.
  - Found while landing R604's first slices (2026-10-10).
  - Depends on R561.
  - Model: Opus, Not Planned.

- [ ] **R3160 An op's location is fused from its results' spans, where
  upstream's op has one location**

  The emitter gives each op its own location and each result a span of its
  own, so the dialects fuse them into the op's location
  (`crates/mojito-dialect/src/location.rs`: `op_location`, `fused_spans`).
  MLIR reads a value's location from its defining op, or from its block
  argument.
  - So a pass that makes an op locates it and each result
    (`locate_op`, `set_result_origin`), and a reader asks for a value's
    (`value_location`).
  - Probe: `lowering_detail::{place_for_lowering, place_for_interpreter,
    Placement}` give the elaborator's ops the one location each reader
    wants, before the lowering and before the VM. Both go once each op is
    written at its own location (found landing R3510).
  - Probe: the call sites `mojito_call_site` names, and the drops of
    owned values, are placed there too.
  - Lever: read a result's span from its defining op, give entry and
    region arguments their own locations, and drop the per-result half.
    The origin variable is R3152's.
  - Found landing R3145 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3314 An instance's rebound entry argument is stored or loaded at
  its first use's location, where upstream's is at the argument's**

  `lower-arg-conventions`' callee half places the prologue it makes for a
  rebound entry argument at the location of the old argument's first user
  (`first_use_location` in
  `crates/mojito-dialect/src/transforms/lower_arg_conventions.rs`).
  - Upstream's `FuncTransform::applyOneToOneTransform` builds the
    allocation, store, or load at the argument's own location
    (`addDI(arg.getLoc())`), the parameter's declaration.
  - MIR keeps that span on the old entry register's `spans` row. The
    lowering import gives an entry block argument no location, so the
    pass cannot read it yet.
  - Fix: the import for the lowering locates each entry argument at its
    register's span, and the pass places the prologue there.
  - Probe:
    `tests/dialect_passes/lower-arg-conventions/generic_read_argument_rebound.mlir`
    places `pop.stack_allocation` and `pop.store` at the first load's
    span (938..939), not the parameter's (920..921).
  - Probe: compare the DWARF line rows of `nested_operands_type_once` and
    `math_divmod_pow_library`, which rebind many instances' arguments,
    before and after; the machine code must not change.
  - Found landing R3313 (2026-12-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3161 A terminator has no location, nor do the drops placed
  before one**

  The emitter gives a terminator no location, where every MLIR op, a
  terminator included, has one.
  - Probe: drop elaboration places a scope's or a function's final drops
    before its terminator unlocated
    (`crates/mojito-dialect/src/transforms/check_lifetimes/destructors/splice.rs`).
    A synthesized `__deinit__`'s field drops and the ops inlined from
    them are unlocated (`Box.__deinit__` in
    `assets/ok/type_param_copy_construction_addressed_source.mojo`).
  - Probe: the dialect gives every terminator an unknown location, and
    natively a `ret` or branch has none.
  - Probe: the lowering's import locates a terminator from its enclosing
    op, or from the register it returns. So its DWARF row is not
    upstream's once a splice or the nested pipeline moves it (found
    landing R3311):
    - a call's error region, which a raise spliced in place takes, ends
      at the caller's line (`template_method_raises`, and a `for` loop's
      exit through `__next__` in `pliron_iter_range`,
      `reversed_iteration`, `for_destructuring_targets`,
      `list_element_view_method_result`);
    - a function's return sits at the returned value's span before the
      nested pipeline, where upstream's sits at its `return` statement
      (`mut_parameter_transfer_refilled`'s `twice` and `recover`,
      `template_method_with_statement`'s `both`);
    - since the import sits above the first `mem-2-reg` (R3238), a return
      of a parameter or a local sits at the span of the load `mem-2-reg`
      later removes. Found with the pre-elaboration
      passes off in `unused_argument_nested_variadic_instances` (`cap2`'s
      `c`, `esc`'s `ign`, `fv`, `fw`) and `comptime_call_callee_shapes`
      (`nested`, whose store into its result slot comes out at line 0).
  - Lever: give each block's terminator a location, set by lowering from
    the HIR terminator's statement (`hir::BasicBlock::statements`), and
    locate the drops before it there.
  - Found landing R3145 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3785 A view result's origin is recorded beside its type, where
  upstream's result type names it**

  Upstream types `def f(h: H) -> P[origin_of(h)]` as returning `P[*[0,0]]`.
  Mojito leaves the slot unbound or partly bound, and keeps a
  `ViewReturnOrigin` (`checker.rs`) to fill it at each call.
  - The type leaves out an `imm` or a `mut` argument's slot, which is `Unbound`
    (`-> P[origin_of(h)]`, `-> Q[origin_of(h.b)]`), and a receiver's field,
    which is the receiver (`-> P[origin_of(self.a)]`).
  - Probe: the program below stops with "`kgen.call` of `VariadicList.__init__`
    leaves a placeholder (origin_unbound)", where the pin prints 7.
  - Lever: lower the return annotation in the scope `reference_types` builds,
    where each argument is declared at the origin its own type is over.
  - Done when `view_return`, `call_result_origins`, and
    `record_call_result_origins` are deleted, and a call substitutes its
    arguments' origins into the result type.
  - Found while planning R3766 (2026-12-29).
  - Depends on R3767, which gives the receiver an implicit origin in a body.
  - Model: Opus, Planned.

  ```mojo
  # display
  struct Q[o: ImmOrigin](Copyable):
      var v: Int

      def __init__(out self, ref[Self.o] x: Int):
          self.v = x

  struct H:
      var a: Int

      def __init__(out self, a: Int):
          self.a = a

  def nested(mut x: H) -> List[Q[origin_of(x.a)]]:
      return [Q[origin_of(x.a)](x.a)]

  def main():
      var h = H(7)
      var l = nested(h)
      print(l[0].v)
  ```

- [ ] **R3767 A bound receiver's origin is `mojito.self_origin`, not the
  method's receiver origin**

  Upstream names the receiver's origin as any argument's, an implicit origin
  or `self_is_origin`. Mojito has a class for it (`SelfOriginAttr`,
  `crates/mojito-dialect/src/mojito/origin.rs`) that no signature declares.
  - Probe: a clause's `self` in a function type (`def (ref[self.x] Int)`
    inside a method).
  - Probe: a bound receiver's pointer, and the type of a call through it.
  - Probe: `def inner(ref[self.k] a: Int)` nested in a method, called as
    `inner(self.k)`, is "operand origin 'origin_of(self.k)' doesn't match
    expected origin 'origin_of(self.k)'", where the pin runs it.
  - Lever: `Checker::clause_place` (`origins/clause.rs`) gives a function type
    inside a method the
    receiver origin at its depth, an `ImplicitOriginRefAttr` of depth 1,
    and `rebase_self_origin`'s callers substitute that one.
  - Done when `SelfOriginAttr` is deleted.
  - Found while landing R589 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3832 A local's origin is a number, where upstream names the origin
  parameter its declaration declares**

  Upstream refers to a variable's storage as to any origin parameter
  (`#kgen.param.decl.ref<"x">`). Mojito's is `LocalOriginAttr`, the owner's
  number in its function (`crates/mojito-dialect/src/mojito/origin.rs`), so two
  classes name an origin a declaration gives, and a message looks the name up by
  the number.
  - Lever: a variable declares its origin as `DeclaredParams` does a parameter's,
    and its places are over the `ParamDeclRefAttr` of that declaration.
  - Done when `LocalOriginAttr` is deleted and `verify-parameters` finds the
    declaration of each local's origin.
  - Found while landing R3790 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R788 A local compile-time binding of a non-application parameter expression still stores a slot**

  `comptime m = N + 1`, a folded `comptime n = 5`, `comptime m = f(1) + g(2)`, and an evaluated value (`comptime t = (L[0], L[1])`) each store one slot at the declaration, where Mojo's alias materializes every read.
  - The difference cannot be observed for these types (`Int`, `Bool`, trivially destroyed values), but it can for an initializer list's struct, whose slot each read copies.
  - Probe: `return w[0] + w[1]` over a local `comptime w: W = {n, n * 2}`, with `W` printing its copy initializer, prints one `copy`, where the pin prints none; with no declared copy initializer it prints three `del`s to the pin's two (`assets/ok/comptime_brace_binding_read_once.mojo` holds the part that matches).
  - Probe: `comptime r = n < 2 and conforms_to(Ts[n], Copyable)` then `return r` in `def at[*Ts: AnyType, n: Int]() -> Bool`, called as `at[Int, String, n=5]()`, prints `False` at the pin, and `True` at `n=1`. Mojito stops with "dependent type index 5 is out of range for 2 element(s)": the emitter stores the right operand as a constant of its own, so it is evaluated though the left one is false. In a type argument or a return type the same condition runs.
  - A binding of an application, or of a field chain of one, already has no slot: `Checker::local_comptime_application` makes each read a `CheckedOp::ParamConstant`, and `CheckedStmtOp::Comptime::denotes` tells MIR.
  - The fix widens that rule to every parameter expression the binding denotes, and gives `bind_evaluated` values a per-read evaluation.
  - A binding inside a lifted thunk (`EnclosingBinders::lifted`) also keeps a dead slot today; drop it in the same change.
  - Found while landing R523 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R900 `reflect[T].field_names()` is a query the compiler answers, where
  the pin's is a library function**

  Problem: a reflected list of names is a parameter list that a read at an
  `Array` turns into the array, where the pin's `field_names()` returns
  `Array[StaticString, count]`, built at compile time.
  - The elements are `String`s, so no difference can be observed.
  - Once the function is bundled, its compile-time value is a CTFE application,
    served as display constants are.
  - The fix deletes the dialect's `PayloadConstForm::NameList` gap
    and rule P4 (`mojito-dialect` `kgen::constant`), which type the list's
    `kgen.param_constant` at the `Array` and keep its meta-type, 28
    constants in 13 fixtures (found while landing R3089, 2026-12-12).
  - Probe: `len(names)` and `names.length` over a reflected list are
    answered by `Checker::eval_reflection_expr` and the `len` arm of the
    reflection typing (`checker/reflection.rs`), where the pin applies the
    library `len` to the `Array` value; with `field_names()` bundled, both
    arms go (found while landing R1284, 2026-11-09).
  - Found while landing R789 (2026-10-14).
  - Depends on R324.
  - Model: Opus, Not Planned.

- [ ] **R306 A scalar `range(...)` is typed by a checker rule where the
  pin declares infer-only overloads**

  `range(Int32(4))` is typed by `Checker::infer_scalar_range`
  (`checker/builtins.rs`) once overload selection fails, which spells the
  call as the range struct's construction, where the pin's
  `std.builtin.range` declares `def range[dtype: DType, //](end:
  Scalar[dtype]) -> _ZeroStartingRange[dtype]` and its two- and
  three-argument siblings.
  - Nothing blocks the source overloads now: `def range[dtype: DType,
    //](end: Scalar[dtype])` added to `stdlib/std/range.mojo` beside the
    `Int` one is selected for `range(Int32(3))`, `range(3)` keeps the
    `Int` overload, and its `comptime assert` fails a float lane at
    elaboration (2026-10-26).
  - The pin's float range is `_StridedRange[dtype, forward]` under
    `comptime if Self.dtype.is_floating_point()`; Mojito's is the separate
    `_FloatStridedRange`. Fold it into `_StridedRange`, and assert the
    pin's "a floating-point range requires an explicit step" text in the
    one- and two-argument overloads.
  - Then `infer_scalar_range`, its call in `Checker::infer_call`
    (`call_inference.rs`), and the `scalar_range_parts` shortcuts in
    `iteration.rs`, `indexing.rs`, and `builtins.rs` go.
  - Probe: `range(Scalar[dt](0), n)` over `n: Scalar[dt]` in `def f[dt:
    DType]` is "no overload matches the supplied arguments", where the pin
    prints `0`, `1`, and `2` for `f[DType.int32](3)`: the rule reads only
    a concrete lane, and `range(Int32(0), Int32(3))` runs.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R904 A `comptime for` over a type pack or a reflected field-type
  list fails with Mojito's own wording**

  Problem: the pin rejects both loops because a `TypeList` has no
  `__iter__`, while Mojito fails somewhere else with its own message.
  - `comptime for T in reflect[P].field_types()` gives "not a compile-time
    Int constant: 'reflect[P].field_types()' is a compile-time list"; the
    pin says "'TypeList[Int, String]' does not implement the '__iter__'
    method".
  - `comptime for T in Ts` over `*Ts: AnyType` gives "'TypeList[AnyType,
    Ts]' does not implement the '__iter__' method"; the pin says
    "'TypeList[Ts.values]' …". Only the type's display differs, which is
    R1489.
  - Add a `type_error` fixture for each once the check gives the pin's
    wording.
  - Found while landing R795 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R894 Bundled modules loaded while the prelude bootstraps do not see
  the prelude's names**

  Upstream's library modules use prelude names such as `range` without
  importing them. Mojito's prelude dependencies see only their explicit
  imports.
  - `Linker::load_module` (`crates/mojito-module/src/module.rs`) gives a
    module no implicit bindings while `prelude_bindings` is still `None`.
  - Without an import, such a module binds the checker's builtin `range`,
    which has no `__iter__`, so its `comptime for` cannot step an iterator.
  - Workaround: `builtin/tuple.mojo`, `utils/variant.mojo`, `string.mojo`,
    `format/__init__.mojo`, `format/_utils.mojo`, and `format/tstring.mojo`
    import `range` from `std.range` explicitly.
  - Probe: `builtin/builtin_slice.mojo` (`Slice.indices`) and
    `os/path/path.mojo` import `max` from `std.math`, `simd.mojo` imports
    `max` and `min` for `clamp`, and `builtin/format_int.mojo` imports
    `abs` and `max`: the checker has no builtin `len`, `range`, `abs`,
    `min`, `max`, or `input` since R2728, so an unimported one is an
    undefined name in a bootstrap module.
  - Probe: `simd.mojo` imports `Optional` and `StaticString`, and
    `builtin/format_int.mojo` and `builtin/_format_float.mojo` import
    `StaticString`, `StringSlice`, and `Span`, which upstream's read from
    the prelude: without them `std.simd`'s import of the two fails the
    package build ("not a compile-time Int constant: StaticString",
    "no overload matches" `write_string`).
  - Fix: bind the prelude's names in bootstrap modules too, then drop the
    six `range` imports, the `max` imports of `builtin_slice.mojo` and
    `path.mojo`, `simd.mojo`'s `max`/`min` import, and `format_int.mojo`'s
    `abs` and `max` imports.
  - Found while landing R791 (2026-10-14).
  - Probe: `std/atomic/atomic.mojo` imports `StaticString` from
    `std.string` and `ImmPointer` and `MutPointer` from
    `std.memory.pointer`, which upstream's reads from the prelude: the
    module is on the `std._plugin` import cycle. Drop the imports when
    this lands.
  - Probe: `std/builtin/globals.mojo` imports `ImmPointer` from
    `std.memory.pointer`, which upstream's reads from the prelude:
    `std/builtin/variadics.mojo` imports it while the prelude bootstraps,
    and without the import `ImmPointer[origin=...](...)` is no alias
    ("keyword arguments are not supported here"). Drop the import when
    this lands.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R800 A compile-time subscript of a value pack is a checker rule, not
  `ParameterList.__getitem_param__`**

  `comptime e = vs[1]`, `Box[vs[0]]`, and `materialize[vs[i]]()` are
  compiled by the checker straight to a `ParamListGetAttr` over the pack, where
  upstream reads them through `ParameterList.__getitem_param__`.
  - The checker site is the `Index` arm of `compile_dependent_ct_expr`
    (`checker/constraints.rs`), which also serves display lists and module
    display constants and must keep doing so.
  - Its value-pack arm must claim the pack ahead of the struct-value
    subscript: since R1910 a bare `vs` builds to its visible
    `ParameterList` binder, a compile-time struct value whose
    `__getitem_param__` the bundled port lacks (`comptime First[*vs: Int]
    = vs[0]`, `assets/ok/generic_alias_type_pack.mojo`).
  - Add upstream's `comptime __getitem_param__[idx: SIMDLength]:
    Self.type` to `ParameterList` in `stdlib/std/builtin/variadics.mojo`,
    the bracketed `#kgen.param_list.get` body over `idx._mlir_value` that
    `TypeList`'s already is.
  - Probe: `comptime e = vs.__getitem_param__[1]` in `def go[*vs: Int]()`
    reports "type 'ParameterList[Int, vs]' has no field
    '__getitem_param__'", where the pin prints `5`.
  - Probe: over `struct R[t: AnyType, //, values:
    _MLIR.KGENParamListType[t]]` (`_MLIR` imported from
    `std.builtin.variadics`), `comptime first: Int = Self.values[0]`
    prints `4` for `R[vs.values]` with `vs = 4, 5`, where the pin rejects
    it with "'KGENParamList[t]' is not subscriptable". The same arm must
    take a raw list only under the bundled gate (found while landing
    R1168, 2026-10-20).
  - Found while landing R494 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1489 A pack's list type displays its infer-only parameter and
  the bare pack**

  Mojito spells a pack's list type `TypeList[Movable, Ts]` and
  `ParameterList[Int, vs]`, where the pin writes `TypeList[Ts.values]`
  and `ParameterList[vs.values]`, and a closed list `TypeList[Int, Bool]`
  where Mojito writes `TypeList[AnyType, (Int, Bool)]`.
  - The pin prints a struct's infer-only parameters (`Trait`, `T`) only
    when they are not inferable from the rest, and a raw list argument as
    the pack's `.values` or its elements.
  - Probe: `comptime y: Int = Ts` and `var y: Int = Ts` in `def go[*Ts:
    Movable]` report "expected Int, found TypeList[Movable, Ts]", where
    the pin reports "cannot implicitly convert 'TypeList[Ts.values]' value
    to 'Int'".
  - Probe: `var t: Int = TypeList.of[Trait=AnyType, Int, Bool]()` reports
    "found TypeList[AnyType, (Int, Bool)]"; the pin says
    'TypeList[Int, Bool]'.
  - Probe: `var t: Int = vs` in `def go[*vs: Int]` reports "found
    ParameterList[Int, vs.values]"; the pin says
    'ParameterList[vs.values]', the infer-only `Int` elided.
  - Probe: R904's pack loop.
  - Probe: a rejected `Span(xs)` argument to `s: Span[Int, o]` spells
    'Span[false, Int]' and 'Span[mut, Int]', where the pin writes
    'Span[Int, origin_of(xs)]' and 'Span[Int, o]': the infer-only `mut`
    is printed and the origin dropped.
  - Probe: a `Tuple[*Ts]` local's type is `Tuple[*Ts.values]` at the pin
    and `Tuple[*Ts]` here, and `*args: *Ts` is `VariadicPack[False,
    *Ts.values]` there. A type pack's list binder (`Ts.values`, R1492) is
    spelled as its pack, `Ts` and `*Ts`, so the `TypeList` probe above reads
    `TypeList[Movable, Ts]` where the pin's `Ts.values` is the list
    binder's own name.
  - The dialects' printer has upstream's rule for an infer-only parameter
    (`PrinterContext::eliding_infer_only`), which only some diagnostics ask
    for (`Checker::elided_type`). A struct over a pack keeps every argument
    there, and so do the messages that print a type by its handle.
  - Found while landing R1169 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1182 `TypeList`'s list vocabulary is answered by spelling, not by
  the bundled struct's members**

  Problem: `reverse`, `slice`, `map`, `filter_idx`, `reduce`, `any`,
  `all`, `all_conforms_to`, and `contains` are compiler rules keyed on the
  name `TypeList`, where upstream declares each on the struct.
  - The checker answers them in `Checker::typelist_receiver` and
    `compile_typelist_proposition` (`checker/constraints.rs`).
  - The pre-check elaborator folds them by spelling in
    `comptime/rewrite.rs:fold_pack_typelist_use`.
  - Upstream builds each from `tabulate` or `reduce` with a generator, or
    as an alias (`reverse = TypeList.tabulate[...]`).
  - Port them to `stdlib/std/builtin/variadics.mojo` and delete the rules.
  - Found while landing R1168 (2026-10-20).
  - Depends on R1181 (`tabulate`) and R806 (an alias read through the
    struct).
  - Model: Opus, Planned.

- [ ] **R378 A function lifted for a compile-time expression evaluates
  again each local `comptime` binding it reads**

  Problem: `comptime L = [n, n * 2]` read by `comptime if L[0] == 3:` and by
  `range(len(L))` in `def f[n: Int]()` is evaluated once for each of the
  two, where the pin evaluates a `comptime` alias once per instance and
  every read names that value.
  - A thunk begins with the statement of each local `comptime` binding it
    reads that denotes no parameter expression (`mojito-emit/src/thunks.rs`):
    a display, and any value that is not arithmetic over the binders
    (`comptime b = n > 2`, `comptime t = (L[0], L[1])`).
  - `materialize[L]()`, and a value read off a display that is no `Int` or
    `Bool`, build the display again where they cross
    (`Emitter::build_display`).
  - The bindings served are pure, so the values agree with the pin's and
    only the work is repeated.
  - Bind each such binding's one application in the instance, and read an
    element of it as a parameter expression over that value.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1471 MIR builds a compile-time value's expression from its node
  beside the expression the check compiled**

  `comptime k = n * 2` in `def f[n: Int]()` is compiled by the check,
  but MIR builds the expression again from the binding's checked node,
  where upstream reads sema's one `kgen.param.constant`.
  - The check records what it compiled only for an expression that applies
    a function (`Checker::record_compiled_expression`,
    `checker/comptime_validation.rs`).
  - Arithmetic over binders, and a `comptime for` variable's read, are
    rebuilt by the emitter through the same
    `kgen::param` builder, so the two agree today.
  - A call's bracket argument builds nothing since R2327: its
    instantiated argument is the check's expression. The rebuilt sites
    left are a local `comptime` value (`comptime_binding`,
    `instruction.rs`), a pack element's index (`Ts[k]()`,
    `pack_element_construction`), and a subscript's compile-time index
    the check recorded no argument for (`record_index_parameter`,
    `facts.rs`); one it recorded is read from the accessor's solved
    argument (`index_parameter`, `mojito-emit/src/subscripts.rs`).
  - Lever: record every compiled local `comptime` value, pack index, and
    subscript index, and let `value_binder_node` read records only.
  - Probe: `comptime k = n * 2` read by `print(k)`, `Ts[k]()` in
    `assets/ok/comptime_for_element_alias_index.mojo`, and `t[i]` over a
    tuple in a `comptime for` keep their output once `value_binder_node`
    builds nothing.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R159 `Float64` and `Float32` print different text from the pin
  because Mojito formats floats in Rust rather than in Mojo**

  Problem: upstream formats `Float64` in Mojo (Dragonbox in `format_float`),
  while Mojito formats it in Rust: `mjrt_fmt_f64`, natively and in the
  VM's emulation of it (`runtime::float_display`).
  - Five corpus fixtures print different text on the two compilers because
    of it (`conformance/assets-mojo-output-diffs.tsv`, family
    `float-format`).
  - The pin writes an exponent sign: `1e+23`, where Mojito writes `1e23`.
  - The pin renders a `Float32` at its own precision: `0.1`, where Mojito
    writes `0.10000000149011612`. The sixteen-lane `float32` `reduce_mul` in
    `assets/ok/simd_reductions_float.mojo` is one such row: Mojito prints
    `68104130396160.0`, the pin `68104130000000.0`.
  - The lever: port upstream's `std/builtin/_format_float.mojo`, which is
    already Mojo, in place of the bundled module's staged `_write_float`
    leaf, and delete its `external_call` of the runtime's `mjrt_fmt_f64`
    with that callee's `mojito_dialect::ffi` row.
  - Its `float64` cache is `UInt128` tables, which need R2221's lane.
  - Probe: `Float64(-2.25).write_to(b)` into a writer that marks each
    `write_string` with `|` and wraps each `write` in `<`/`>` gives
    `|-2.25`, where the pin's Dragonbox writes
    `<|-><<|>|2><|.><<|>|2><<|>|5>`.
  - The `ef5ce7a4dd` pin rounds a `Float32` halfway case to even:
    `Float32(3.37890625)` prints `3.3789062` there and `3.37890625` in
    Mojito.
  - The `ef1d1adc4f8` pin prints a subnormal as short as it can:
    `Float32(1e-45)` is `1e-45` there and `1.401298464324817e-45` in Mojito.
  - Probe: `print(Float32.max_finite)` writes `3.4028235e+38` at the pin
    and `3.4028234663852886e38` in Mojito.
  - Depends on R65, R2221.
  - Model: Opus, Planned.

- [ ] **R2065 The elaborator keeps a `StringLiteral[v]` type under its
  template name, where any other struct application names its instance**

  `close_type` (`mono/closing.rs`) closes a literal's text but keeps
  the type `StringLiteral[text]`, so its per-text instance is never in the
  type, as `List$mono$TInt` is for a list. Upstream's type is the instance.
  - So `infer_call` (`mono/infer.rs`) asks for a string literal where it names
    a receiver's `self_instance` and in `uninstanced_owner_arguments`, and
    `Specializer::{table_owner, slot_instance_ty}` find a literal's member
    table from its bound text rather than its type.
  - Probe: without that question, every text's `__bool__`
    is one clone, `StringLiteral.__bool__$REMOVED$ARG`, so `print("b" and
    "c"); print("" or "a")` prints `c` and an empty line
    (`assets/ok/and_or_left_operand_converts.mojo`,
    `assets/ok/string_literal_generic_instances.mojo`).
  - Probe: letting the struct arm of `close_type` rename the type
    (`StringLiteral$mono$V$22boom$22`) breaks every reader that keys on the
    `StringLiteral` name (`domain::literal_slot`, the VM's
    `literal_text_argument`): `abort("boom")` reports "nominal String value
    is missing its byte buffer".
  - Lever: read a literal's text from its instance's bound `value` wherever
    `string_literal_value` matches the template name, then let the struct
    arm name the instance and delete the three arms above.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3316 `mono` declares one struct instance per name, though two
  types can share the name**

  `close_type` (`mono/closing.rs`) names a struct instance by its
  type and value arguments alone, and keeps a `Pointer` application under
  the template's name, so two types reach one name and its declaration
  holds whichever `discover_struct_types` (`mono/specializer.rs`) met
  first. Upstream declares one instance per type.
  - `Pointer`'s declaration keeps one application's element type and
    origin: `Pointer[SIMD]` in one program order, `Pointer[Box]` in
    another.
  - A struct whose arguments differ only in an origin keeps the first
    origin seen: `ThinAllocation[Span[Int, origin_of(xs)]]` is declared
    with an unbound origin or with `xs`'s place, by order.
  - Probe: W1.19's census of the elaborator over `kgen.func` meets the
    same names in another order, and 627 struct instances over the corpus
    differ from `mono`'s in a field's type this way, 521 of them
    `Pointer`'s, and none otherwise.
  - Probe: W1.21c's census counts 599 such struct instances. Accepting
    the unrolled loops met `Tuple$mono$TString$TInt$TString$TStringSpan…`
    (`assets/ok/codepoint_from_string.mojo`) and
    `Span$mono$Vfalse$TPointer$Vfalse$Int` (a fixture of
    `elaborates_the_missed_parameter_sites_like_mono`) first with another
    origin, so `tests/dialect_test.rs`'s `assert_struct_like_mono`
    compares fields with their origins erased.
  - Lever: key a declaration by the whole type it declares, as upstream
    keys an instance.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1959 A literal reaches an implicit constructor's parameter
  through a second conversion, where upstream converts once**

  `var o: Optional[Float32] = 0.5` runs, where the pin reports "cannot
  implicitly convert 'FloatLiteral[0.5]' value to 'Optional[Float32]'".
  - `Checker::implicit_conversion_constructor` (`checker.rs`) admits a
    constructor whose parameter the source `coerces` to, and `coerces`
    takes a literal into any `SIMD` lane, which upstream does through
    `SIMD`'s own `@implicit` initializer.
  - Upstream converts once: a literal reaches `Optional[T]`'s `@implicit
    __init__(T)` only as the type it materializes to (`Int`, `Float64`).
  - Lever: test the parameter against the source and its materialization
    target only, not the literal's lane coercion.
  - Probe: `var o: Optional[Float32] = 0.5 if c else None` is accepted at
    the checker, where the pin's merge reports "FloatLiteral[0.5] is not
    compatible with None".
  - Found while landing R1845 (2026-11-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2084 The bundled string iterators lack upstream's `BytesIter`
  and `GraphemeIndicesIter`**

  `bytes()` returns the private `_BytesIter` of `std/string.mojo`, and
  there is no `grapheme_indices()`, where upstream's
  `std/collections/string/iterators.mojo` declares `BytesIter[origin]` over
  a `_SpanIter[Byte, origin]` and `GraphemeIndicesIter[origin]` over a
  `GraphemeSliceIter`.
  - Probe: `var b: BytesIter[origin_of(s)] = s.bytes()` cannot import
    `BytesIter` from `std.collections.string`, and `s.grapheme_indices()`
    is not a member.
  - The bundled `_SpanIter` has no `bounds`, which `BytesIter.bounds`
    forwards to.
  - Lever: port both into `iterators.mojo` beside the other three, return
    them from `String`'s and `StringSpan`'s `bytes()` and
    `grapheme_indices()`, and re-export `BytesIter` from the package.
  - Found while landing R1866 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2035 An LLVM intrinsic over a pointer operand is rejected, where
  the pin calls it**

  A reached `llvm.memcpy`, `llvm.memmove`, or `llvm.prefetch` call fails
  its instance ("the LLVM intrinsic '…' is outside the subset"), where the
  pin copies the bytes or prefetches.
  - Cause: `LlvmIntrinsic::signature_error` (`mojito_dialect::llvm_intrinsic`)
    types only `SIMD` lanes and a `Bool`, so no operand may be an
    `Pointer` (LLVM's `ptr`).
  - The VM's `runtime::llvm_intrinsic` reads only lanes. A pointer operand
    needs a rule over the VM's typed memory, as `pop.pointer.*` has.
  - The native `Site::lower_llvm_intrinsic`
    (`mojito-pliron/src/kgen_to_llvm/lower_pop_to_llvm/simd.rs`) lowers
    only lane operands too.
  - Probe: `std.memory`'s `memcpy` at compile time calls
    `llvm.memcpy(dest, src, n.__mlir_index__())`, and `memmove` calls
    `llvm.memmove(dest, src, n, False)`, both over `Byte` pointers.
  - Probe: `std.sys.intrinsics`' `prefetch`, unported with its
    `PrefetchOptions`, calls `llvm.prefetch(addr, rw, locality, cache)`,
    three `immarg` `Int32`s after the pointer.
  - Probe: the bundled `unsafe_uninit_move_n` and `unsafe_uninit_copy_n`
    (`std/memory/memory.mojo`) move or copy a trivial element one value at
    a time, where upstream's `comptime if IsTriviallyMovable[T]` (or
    `IsTriviallyCopyable[T]`) branch calls `unsafe_memmove` or
    `unsafe_memcpy`. Port the branch with those two functions.
  - Found while landing R1521 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2037 The masked memory intrinsics are rejected, where the pin calls
  them**

  `llvm.masked.load`, `masked.store`, `masked.compressstore`,
  `masked.gather`, and `masked.scatter` fail their instance, so
  `std.sys.intrinsics`' `masked_load`, `masked_store`, `compressed_store`,
  `gather`, and `scatter` stay unported.
  - Each reads or writes lanes through pointers under a `bool` lane mask,
    with a pass-through vector for the lanes a load leaves off.
  - `gather` and `scatter` pass their base pointers as a
    `!kgen.simd<size, address>` vector of addresses
    (`SimdType`), loaded through R221's `unsafe_bitcast` of
    a `SIMD[.int, size]`.
  - Probe: upstream's `masked_load[4](ptr, mask, passthrough)` and
    `gather(base, mask, passthrough)` over a `float32` buffer.
  - Depends on R2035 (a pointer operand) and R221 (`unsafe_bitcast`, for
    `gather` and `scatter`).
  - The VM reads a `SIMD[.int, size]` as addresses lane by lane through
    `VmBackend::decode_address`, the decode `Pointer(unsafe_from_address=)`
    reads through.
  - Model: Opus, Not Planned.

- [ ] **R2036 The remaining target-independent LLVM intrinsics the pin
  calls have no lane rule**

  `llvm.exp10`, `ldexp`, `frexp`, `powi`, `scmp`, `ucmp`, the
  `*.with.overflow` family, and `readcyclecounter`/`readsteadycounter`
  fail their instance, where the pin calls them.
  - Cause: the VM computes each intrinsic itself, so each needs a lane rule
    in `mojito_dialect::llvm_intrinsic` before either backend admits it.
  - `*.with.overflow` and `frexp` give LLVM's literal struct of a lane and
    a flag or exponent, `{iN, i1}`, where `vector.deinterleave2`'s is two
    equal vectors.
  - `exp10` has no Rust `std` function, so its float lanes need the C
    library's `exp10`, as LLVM's lowering calls it.
  - The counters read the clock, so the VM computes a monotonic count.
  - Probe: `llvm_intrinsic["llvm.readcyclecounter", UInt64]()`, and the
    HIP plugin's `llvm.readsteadycounter` read.
  - Probe: `llvm_intrinsic["llvm.sadd.with.overflow",
    _RegisterPackType[Int64, Bool]](a, b)`.
  - Target- and GPU-specific intrinsics (`llvm.x86.*`, `llvm.nvvm.*`,
    `llvm.amdgcn.*`) are not this entry's: the VM has no target to read.
  - Found while landing R1521 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2040 An absent `fastmathFlags` on `pop.add`, `pop.sub`, or
  `pop.mul` writes no flags natively, where the pin's default is `contract`**

  MIR's `fastmath: None` means no flags, and Pliron's `fastmath_attr`
  (`lower/support.rs`) writes none; at the pin an absent attribute is the
  op's default property value, `contract` for these three ops.
  - Every float `+`, `-`, and `*` reaches one of them through `SIMD`'s
    operator bodies, so the change touches every native float operation.
  - `pop.fma`, `pop.cast`, and `fdiv` default to no flags at the pin, as
    Mojito already writes.
  - Lever: give `fastmath_attr` the op's default, `contract` for a float
    `binary` add, sub, or mul whose flag is absent, keeping an explicit
    `#pop.fmf<none>` flagless.
  - Risk: at `--native-opt release` on an FMA-capable CPU, LLVM fuses a
    contracted `fmul` and `fadd` into one `fma`, so a `Float64` `a * b + c`
    may print differently from the VM's unfused arithmetic, as the pin's
    own compiled code does. The heavy lane's release parity sweep finds
    such rows; they follow the pin.
  - `Float32` stays unfused until R2039, since its f64 widening puts a
    `fptrunc` between the two operations.
  - Probe: `a * b + c` over `Float32` gives `fmul contract` and
    `fadd contract` at the pin, and plain `fmul`/`fadd` (at f64) natively.
  - Probe: ``__mlir_op.`pop.sub`(a, b)`` over `Float32` gives
    `fsub contract` at the pin.
  - Found while landing R1600 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3742 Code that reads a function type matches its Rust type at each site,
  instead of asking one view for the function**

  Upstream reads a function through `FuncTypeGeneratorType`, whatever parameters
  it has. Mojito's readers match `FuncType` themselves and take a generator as
  the other case, so the type of a function with no parameters cannot move under
  a generator (R3743) without changing all of them at once.
  - Lever: one view in `mojito-dialect` that answers a function type's
    parameters and signature for both forms, and each reader moved onto it. The
    check's is `AstType::generic_func`.
  - Sites: 162 lines name `FuncType`, in 46 files (2026-12-28).
  - Done when only the view, the type's own verifier, and its printer tell the
    two forms apart.
  - Found while landing R2144 (2026-12-28).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3743 The type of a function with no parameters is a bare function type,
  where upstream's is a generator of no parameters**

  Upstream types every function by a `!kgen.generator`, one with an empty
  parameter list for `def() thin -> Int`. Mojito types that function by a bare
  `kgen.func`, and adds the empty generator only where another generator yields
  the function.
  - `kgen::param::generator::{body_of, yielded}` add and take off that empty
    generator. The pair goes away with this entry.
  - The artifact's text of every function type changes, so the format's minor
    version does too (`docs/artifact-format.md`).
  - No program's output should change.
  - Found while landing R2144 (2026-12-28).
  - Depends on R3742 (the readers ask one view).
  - Model: Opus, Planned.

- [ ] **R2052 A builtin body folds in one pass after signatures check,
  where upstream folds an inline-builtin call on demand**

  `fold_builtin_bodies` (`checker/builtin_fold.rs`) folds every
  `@always_inline("builtin")` body once, so a call checked earlier keeps
  its application. Upstream's `foldInlineBuiltinFunction` folds the
  callee's body wherever a call is built.
  - The stdlib's own signatures are checked before `SIMD`'s and `DType`'s
    bodies fold: `2 * Int(Self.length)` in `SIMD.join`'s `indices`,
    `length * 2`, `width == 8` in `dtype.mojo`, and `self == rhs`.
  - `Checker::infix_value` (`checker/constraints.rs`) covers those with
    the shared folder's node when `operator_application` reports an
    unfolded builtin dunder. Fold on demand, then delete that arm.
  - The `where`-clause replacement in `constraints.rs` also refolds "a
    builtin call the clause recorded before its callee's body folded".
    That workaround goes too.
  - Probe: a trace on the unfolded arm of `infix_value` fires for no call
    while the bundled stdlib packages, and
    `assets/ok/always_inline_builtin_arithmetic_fold.mojo` and
    `simd_operator_dunder_application.mojo` keep their output.
  - Probe: `comptime all_equal = a == SIMD[DType.int32, 4](1, 2, 3, 4)`
    in `assets/ok/simd_comparison_dunders.mojo` is bound to its lifted
    function, since `closed_module_constant` does not fold the call, while
    its initializer's typing folds it to `True`. The seal stacks the lifted
    constant over that constant, the one same-value pair R2827 left, as a
    module constant's lifted function names it at every read. Folded on
    demand, the constant is closed and denotes `True`.
  - Probe: `c - 3 and f.n` of a `comptime c = 3` in
    `assets/ok/constant_condition_kills_arm.mojo` emits `c - 3` as a call of
    `IntLiteral.__sub__`, as every operator over literals is, though its type is
    `IntLiteral[0]`, which the emitter reads for the condition
    (`constant_truth`, `mojito-emit/src/operators.rs`). Recording the folded
    literal in the operator's own check instead hands `SIMD.__le__` an
    `IntLiteral` while the stdlib packages.
  - Found while landing R1994 (2026-11-08).
  - Depends on R2695 (the callee is the resolved overload), R2747, and
    R2759 (a builtin fold's reads register at first demand, which folding
    on demand needs).
  - Model: Opus, Not Planned.

- [ ] **R1790 A `_` in a binding's annotation is not solved by its
  initializer**

  `var v: V[DType.int32, _] = V[DType.int32, 4](7)` over a user struct
  stops with "type mismatch for value parameter 'length': expected Int,
  found a non-materializable compile-time value", where the pin prints
  `7 4`.
  - `SIMD[dt, _]` is accepted only through the positional reader
    (`Checker::positional_simd_dims`'s `SimdWidth::inferred`) and `coerces`'
    `to_width.is_inferred()` arm, which `simd_declared_application` keeps
    for a bracket holding `_`.
  - Lever: resolve an annotation's `_` slot as an inference variable the
    initializer's type solves, as a parameter pattern's is.
  - Then delete `SimdWidth::inferred`, its `coerces` arm, and the
    positional reader's hole case.
  - Probe: `assets/ok/simd_inferred_width_binding.mojo` and
    `simd_inferred_width_from_argument.mojo` over `V` instead of `SIMD`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2047 An `__mlir_attr` spelled at `: i1` reads as a `Bool`, not
  an `i1`**

  Upstream types `__mlir_attr[`#pop<float_literal_cmp<eq `, a, `,`, b,
  `>> : i1`]` by its trailing `i1`; Mojito's `read_bracketed_attribute`
  (`checker/indexing.rs`) types it by the parameter value
  `bracket_operand` builds, the `Bool` comparison.
  - Probe: `take(__mlir_attr[`#pop<float_literal_cmp<eq `, a.value, `,`,
    a.value, `>> : i1`])` over `take(v: __mlir_type.i1)` and `comptime
    a = 1.5` fails ("expected __mlir_type.i1, found Bool"), where the
    pin prints `True`.
  - So `Bool(...)` over such an attribute resolves to
    `Bool.__init__[T: Boolable]`, not `__init__(value:
    __mlir_type.i1)`, in the six comparison dunders of
    `stdlib/std/builtin/float_literal.mojo`.
  - Typing the read `i1` alone fails the MIR verifier ("argument 0 of
    'Bool.__init__$ov$$$mlir$type$i1' has type Bool"): the value still
    lowers as a `Bool` register. Build it as the `i1`
    `cast_to_builtin` of the comparison (`struct_value::i1_of_bool`).
  - The parameter domain's `index.cmp` has the same gap: it folds to the
    `Bool` comparison, not an `i1`, so `scalar_storage_expression`'s
    `Bool(value=…)` arm (`checker/constraints.rs`) keeps a fallback that
    reads a `Bool` operand as itself. Probe: once `index.cmp` builds as
    `i1_of_bool` of the comparison, that fallback deletes and
    `assets/ok/simd_length_struct.mojo` still runs.
  - Found while landing R1991 (2026-11-08).
  - Depends on R1957.
  - Model: Opus, Not Planned.

- [ ] **R1619 A local `comptime` bound to an `IsTrivially*` predicate is
  rejected**

  `comptime trivially = IsTriviallyMovable[Int]` inside `main` fails with
  "a generic comptime alias must be declared at module scope", where the
  pin prints `True`.
  - The application parses as a type application, so the local statement
    takes the alias route (`check_generic_comptime_alias`), which refuses
    any alias inside a function.
  - Routed as a value instead, `IsTriviallyMovable[…]` types as a type
    (`infer`'s type-read-as-value arm), and the compile-time path reads the name
    as an unknown type. Only `compile_generic_constraint` knows the
    predicate.
  - Pinned by `conformance/probes/trivially_predicate_local_comptime.mojo`.
  - Probe: a local `comptime f = seven` naming a function, then `comptime
    t = f()`, takes the same alias route and fails the same way, where the
    pin prints `7`. So does `comptime f = inner` over a nested `def`.
  - Probe: a local `comptime S = Org` over `struct Org[mut: Bool, //]`
    takes the same route and fails the same way, where the pin accepts it.
  - Probe: a local `comptime Q = P` over `struct P[n: Int]`, then
    `print(Q[4]().n)`, takes the same route and fails the same way, where
    the pin prints `4`; the module alias runs.
  - Probe: `print(IsTriviallyCopyable[Int])` in `main`, imported from
    `std.traits`, fails "Undefined variable 'IsTriviallyCopyable'", where
    the pin prints `True`; a module alias `comptime C[U: AnyType] =
    IsTriviallyCopyable[U]` read as `print(C[Int])` runs.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1621 A capture-list closure over a pack element in a `comptime for`
  fails specialized MIR verification**

  `comptime for i in range(Ts.length): var x = args[i]; def show() {x}:
  print(x)` over `*args: *Ts` fails with "variable slot 4 retains ABI-only
  RuntimePack type outer$show$__storage$mono…", where the pin prints each
  element.
  - The failing slot is in `outer$mono$T$pack$Int$Bool`, the instance
    over the whole pack, and its type is the closure's storage struct.
  - Pinned by `cloned_comptime_bodies_keep_distinct_checked_occurrence_facts`
    in `tests/comptime_test.rs`, failing until this lands.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1407 An `enum`'s `__Enum` members are generated on each enum,
  where upstream's are `__Enum`'s trait defaults**

  `mojito_parser::enums` writes `__enum_init`, `__get_enum_storage`,
  `_get_sum_discriminant`, and a union's `_unsafe_get_union_payload` into
  every declaration, and each case constructor writes its own storage, where
  upstream's `std/builtin/_enum.mojo` declares the four (the last two as
  `_get_enum_discriminant` and `_unsafe_get_enum_payload`) as defaults of
  `trait __Enum(EnumLike)` and the case constructors call `__enum_init[id,
  Case](payload0^, ...)`.
  - Upstream's `__enum_init` is a `@staticmethod` with an `out` result over
    a `var *payload: *Ts` pack, writing each element in place through
    `consume_elements` and a capture-list closure, and two of the others
    return `ref[self]`.
  - Move the four into `_enum.mojo` as defaults, delete their generation and
    `comptime::synth::stamp_enum_storage_writes`, and have each case
    constructor call `__enum_init` as upstream's do.
  - Found while landing `enum` (2026-10-25); see `docs/notes/enums.md`.
  - Depends on R942 (static trait members), R549 (`out` results in
    defaults), R571 (`ref`-returning defaults), R1124 (a runtime
    `consume_elements` handler), and R1378 (a capture-list closure as a
    value).
  - Model: Opus, Planned.

- [ ] **R1408 `__EnumStorage` is a compiler intrinsic with a `u32` tag,
  where upstream's is a library struct with an explicit tag**

  An enum's storage is the intrinsic `VariantType` its operations select
  by case index (`__EnumStorage[...](payload, index=i)`, `storage[i]`,
  `get_discriminant()`). At the `ef5ce7a4dd` pin, a `__union`'s storage is
  `std/builtin/_enum.mojo`'s `__UnionStorage[case_types]`, a
  `!kgen.untagged_union` beside a `var tag: __EnumTag[n]`, and an
  `__enum` stores only its `__EnumTag[n]` scalar.
  - Its tag is the variant's `u32`, where upstream's
    `__enum_discriminant_dtype` (now `@always_inline("builtin")`, behind
    `comptime __EnumTag[num_cases] = Scalar[...]`) picks `u8`, `u16`, or
    `u32` by case count, so `size_of` of an enum differs from the pin's.
  - Every union case's payload is a `Tuple` at the pin (`Tuple[]`,
    `Tuple[T]`, `Tuple[A, B]`), where `mojito_parser::enums` stores a
    one-type payload bare. `Optional`'s `_union_case_types` follow
    (`Tuple[], Tuple[Self.T]`).
  - An enum's storage is `__EnumStorage[NoneType, …]`, where the pin's
    enum has no storage struct and its case types are `Tuple[]`.
  - Probe (from R2866): `pop.variant.discr_gep`'s result addresses a
    `!kgen.scalar<ui32>`, the layout's tag, where the pin's addresses the
    narrowest unsigned scalar that holds the case count
    (`pop::variant::VariantDiscrGepOp`).
  - Probe (from R3201): `get_discriminant()` lowers to MIR's
    `variant.tag`, which the dialects carry as the `mojito.variant_tag`
    gap (`docs/notes/hlcf-dialect.md` §Gaps), where the pin's reads its
    `tag` field with a `kgen.struct.gep` and a `pop.load`. Delete the gap
    with the intrinsic; `assets/ok/io_error_kind.mojo` holds 21 sites.
  - Port upstream's `__UnionStorage` and `__EnumTag`, with their conditional
    conformances and lifecycle bodies, once `__mlir_type` and `__mlir_op`
    accept `!kgen.untagged_union` and its ops (`kgen.untagged_union.init`,
    `lit.ref.union.cast`), and delete the intrinsic's checker arms.
  - Probe (from R1868): the bundled `Variant.set(init_with=)` assigns
    `Self(init_with=init_with)`, which builds a fresh storage, and
    `deinit_with` hands its handler `self._storage.unwrap[T]()`, where
    upstream's `_DefaultVariantStorage` writes in place through
    `unsafe_ptr[T]().unsafe_write(init_with=)` and destroys through
    `unsafe_ptr[T]().unsafe_deinit_pointee_with(deinit_func)`.
  - Found while landing `enum` (2026-10-25).
  - Depends on R1392 (`pop` ops in `__mlir_op`), R221
    (`Pointer.unsafe_bitcast`), and R1316 (`!kgen.pointer` values).
  - Model: Opus, Planned.

- [ ] **R3206 `Variant`'s storage is the compiler intrinsic
  `__VariantStorage`, where upstream's is the library
  `_DefaultVariantStorage`**

  The bundled `Variant` holds `__VariantStorage[*Ts]`, a `VariantType`
  register value that MIR's `variant.make`, `variant.is`, `variant.get`,
  `variant.take`, and `variant.copy` build and read. At the pin,
  `std/utils/variant.mojo`'s `_DefaultVariantStorage` is a library struct
  over a `!kgen.variant` field.
  - Upstream's storage works in memory: `get_discriminant` is a `UInt8`
    through `pop.variant.discr_gep`, and `unsafe_ptr[T]` is
    `pop.variant.bitcast`.
  - Its constructors write the payload in place (`unsafe_write`,
    `unsafe_write(copy=)`, `unsafe_write_move_from`), and `__deinit__`
    destroys it through the pointer.
  - Two-type storage of a nicheable type and an empty one is
    `_NichedOptionalStorage` at the pin, which Mojito does not port.
  - Probe: `variant.take` is the `mojito.variant_take` gap and
    `variant.copy` the `mojito.variant_copy` gap
    (`docs/notes/hlcf-dialect.md` §Gaps). Upstream's are a `pop.load`
    through `pop.variant.bitcast` and an in-place `__copyinit__`.
    `assets/ok/variant_owning_api.mojo` holds `variant.take`.
  - Probe: a `variant.make` or `variant.copy` naming its member carries it
    as the `mojito_constructor` gap, where upstream's
    `kgen.variant.create` moves by bits. 22 sites import in the 16
    fixtures holding the variant value forms, 16 of them
    `String.__moveinit__`.
  - Probe: `variant.get` traps on a wrong tag, where upstream's
    `unsafe_get` is a `debug_assert` and a `pop.variant.bitcast`. The
    dialects carry it as `kgen.variant_get`, which upstream defines as
    poison on a wrong tag.
  - The `enum` storage's own intrinsic is R1408, which ports
    `__UnionStorage`.
  - Probe: a destroy of the storage naming no destructor is destroyed by
    its parts in compiler code, `mojito_dialect::storage_parts::destruction`,
    which the elaborator writes as ops. Upstream's
    `_DefaultVariantStorage.__deinit__` makes the same tag tests in library
    code; once it is ported, that function has no `Variant` input.
  - Found landing R3202 (2026-12-16).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1409 An enum's default `Writable` text is generated per enum, where
  upstream's `_enum_reflection_write_to` writes any `EnumLike`**

  `mojito_parser::enums` generates `write_to` and `write_repr_to` for an
  `enum` declaring `Writable` without them, where upstream's `Writable`
  defaults call `_enum_reflection_write_to` for every `EnumLike` conformer,
  `Optional` included.
  - The generated bodies have upstream's shape (`Name.case(payload)`), so
    the text matches.
  - `Writable`'s defaults are now the trait's own bodies, so deleting the
    generation leaves an enum to `_enum_reflection_write_to`, which a
    hand-written `UnionLike` conformer already runs
    (`assets/extensions/ok/enum_like_callable_binder_cases.mojo`).
  - The bundled writer writes a tuple payload as one value
    (`Name.span((1, 2))`), where the generated text writes its elements
    (`Name.span(1, 2)`).
  - Found while landing `enum` (2026-10-25).
  - Depends on R1879 and R1880.
  - Model: Opus, Not Planned.

- [ ] **R2953 A `union` case pattern follows the enum proposal's rules,
  where the pin's `__union` matches its payload's elements**

  `checker/patterns.rs` (`enum_check_list` over a `union` declaration)
  lets one subpattern match a whole multi-element payload and forms a
  tuple pattern from any other count, where the pin's
  `CallNode::buildEnumCheckList` (`ExprPatterns.cpp`) matches a union
  case's subpatterns one-for-one against its `Tuple` payload's elements,
  with its own texts.
  - Probe: `.span(pair)` and `.span((a, b))` over `case span(Int, Int)`
    run in Mojito; the pin's `union` rejects both with "expected 2
    subpatterns for union case 'span', found 1".
  - Probe: a bare `.eof` gives Mojito's "union case 'eof' requires a
    payload pattern in parentheses; write '.eof()'", where the pin's is
    "pattern for union case 'eof' must have parentheses; add '()'" (with
    "add '(_, _)' to match any payload" for a payload case).
  - Probe: a keyword subpattern gives Mojito's "union case patterns do not
    support keyword arguments; match a struct payload by its fields",
    where the pin's text stops at "arguments".
  - Respell `assets/ok/union_tuple_payload_patterns.mojo` and
    the `union_case_pattern_*` error fixtures, and update
    `docs/non-goals.md` §`enum` and `union`, which lists the tuple-formed
    subpatterns as what the proposal adds.
  - Found while landing R2907 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R324 `reflect[T]` is a compiler builtin where upstream's is a
  stdlib struct over parameter attributes**

  Problem: Mojito answers `reflect[T]` queries by built-in rules in the
  checker (`checker/reflection.rs`) and the elaborator
  (`mono/symbolic.rs`), where upstream's `Reflected[T]`
  (`std/reflection/reflect.mojo`) is a stdlib struct whose methods return
  parameter attributes its elaborator folds.
  - `field_count()` is `_field_types_of[T]().length` over
    `#kgen.struct_field_types`, `is_struct()` is `#kgen.is_struct_type`, and
    `field_index[name]()` is `#kgen.struct_field_index_by_name`.
  - The shared policy is one function today (`reflection_value`,
    `mojito_dialect::kgen::param::type_value`), so the answers agree; the shape does not.
  - Closing it means a bundled `Reflected` over intrinsics that lower to the
    query classes of `kgen::param::type_attrs`, with the built-in rules deleted.
  - `std/reflection/__init__.mojo` exports the builtin from a
    docstring-only `reflect.mojo`; the rest of upstream's root
    (`Reflected`, `reflect_fn`, the locations) is not bundled.
  - `name()` and `base_name()` already answer upstream's
    `#kgen.get_type_name` and `#kgen.get_base_type_name` and construct the
    `StaticString` its methods do (`static_string_of`,
    `checker/reflection.rs`).
  - Probe: `reflect[T]`'s bracket attribute is keyed by the checker's
    `T_PARAMS` table (`reflection_subject`), not a bundled declaration.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2028 `Tuple`'s storage is a non-copyable
  `storage: __RuntimeTuple[*Self.Ts]`, where upstream's is
  `_mlir_value: !kgen.struct`, a bit-copied MLIR value**

  Upstream's trivial copy fast path is `self._mlir_value = copy._mlir_value`;
  Mojito's must call `self.storage = copy.storage.copy()`, because the
  storage at a symbolic pack is not `ImplicitlyCopyable`.
  - Probe: with `self.storage = copy.storage`, the bundled library does not
    package ("value of type 'Tuple[*Ts]' cannot be implicitly copied").
  - The field is named `storage`, so `reflect[Tuple[Int]]` names a field
    the pin calls `_mlir_value`.
  - Renaming it collides with the compiler's `ct::MLIR_VALUE_FIELD`
    special cases, and the VM spells `"storage"` for tuples
    (`vm/adapters.rs`, `vm.rs`, `crossing.rs`).
  - Upstream spells the type
    `__mlir_type[\`!kgen.struct<:\`, type_of(Self.Ts.values), Self.Ts.values, \`>\`]`.
  - Found while landing R359 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R360 `TString` owns a `Tuple` of its parts, where the pin's borrows
  a pack beside its encoded literal text**

  Problem: Mojito's `TString[*Ts: Movable & Writable]` stores every literal
  segment and every interpolation in an owned `Tuple[*Self.Ts]`, where the
  pin's `TString[origins: ImmOrigin, //, *Ts: Writable]` borrows a
  `VariadicPack` of the interpolations and keeps the literal parts
  NUL-encoded beside it (`__make_tstring`).
  - An interpolated place whose type is not `ImplicitlyCopyable` is
    formatted to a `String` when the t-string is created, where the pin
    borrows it.
  - Mojito's `__make_tstring[*Ts](var *args: *Ts)` takes the literal
    segments as interleaved `String` arguments, where the pin's takes one
    `format_string` parameter beside the interpolations.
  - The pin's shape needs an origin-carrying struct over a borrowed pack.
  - Probe: `t"{h.get()}"`, where `get` returns `ref[self.t] Tok` and `Tok`'s copy
    adds 100, prints 103 where the pin prints 3. A place (`t"{t}"`) is copied the
    same way.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R36 `Layout` carries its alignment as a runtime field**

  Problem: `Layout[Int](count=1, alignment=16)` is a runtime keyword argument
  in Mojito, where the `26cfe94f40` pin takes alignment as a keyword-only
  compile-time parameter and reports "unexpected keyword argument
  'alignment'".
  - Upstream spells it `Layout[Int32, alignment = .of_bytes[64]()](count=8)`,
    builds the value with a new `Alignment` type (`Alignment.of[T]()` for a
    natural alignment), and gives `Allocation` and `ManagedAllocation` the
    same parameter while `ThinAllocation` deliberately has none.
  - Only compile-time alignments are supported upstream, so the parameter is
    the whole surface; nothing needs a runtime alignment field.
  - `assets/ok/layout_allocation.mojo` is the fixture the pin rejects
    (`conformance/assets-mojo-rejects.tsv`, family `layout-alignment`).
  - The lever is `stdlib/std/memory/alloc.mojo` (`Layout`, `alloc`) plus
    the runtime's reservation check.
  - Probe: `size_of[List[Int]]()` prints `32`, where the pin prints `24`:
    the bundled `List` holds an `Allocation`, whose `Layout` carries the
    field.
  - Moving a field to a parameter changes every `Layout` value's type, so the
    plan must first find what depends on the field.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R86 `String` always owns a heap buffer, where upstream's has three
  representations**

  Problem: `String(literal)` allocates and copies the literal's bytes, while
  upstream points at the static bytes and copies only on the first mutation.
  - Upstream packs a static-constant, an inline (up to 23 bytes), and a
    reference-counted heap form into the same 24 bytes, flagged in
    `_capacity_or_data`; Mojito's `{data, size, cap}` has only the heap form.
  - No program output differs; allocation counts and `capacity()` do.
  - Port the static form first: every mutator, `__del__`, copy, and move
    must respect a non-owning flag, on both backends.
  - Upstream's `__deinit__` reaches `_drop_ref` → `capacity_bytes` →
    `_is_inline` → `UInt64(self._capacity_or_data)` → `SIMD.cast`, a cycle
    once R2224 restores `cast`'s float8 branches, so the pin keeps a
    `nodebug` callee that destroys a `String`, where `inline-parametric`
    inlines it (R924's reach rule). Probe: `gen[n]` calls `leaf[n](x)`,
    whose body adds the shape to `comptime assert k < 3`, `main` calls
    `gen[5]`; kept when the trace carries `("k": 5)`. The shapes are
    `_ = "abc"`, `var s = "abc"`, `print("big")`, a `String` local, and a
    `var String` parameter; `var s: StaticString = "abc"` stays inlined.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1694 `CompilationTarget.stdlib_plugin` names `DefaultPlugin`
  directly, where upstream's selects through `_first_conforming_plugin`**

  The bundled member is `DefaultPlugin.HookFor[Self()]`, where the pin's is
  `Self._first_conforming_plugin[StdPlugin,
  default=DefaultPlugin].HookFor[Self()]` over `TargetPluginSelector`.
  - The two agree on every target without an `opaque_plugin` payload,
    which is every target Mojito builds.
  - Port `TargetPluginSelector` and `PluginSelector` verbatim into
    `stdlib/std/_plugin/selector.mojo`, and `_first_conforming_plugin`,
    the verbatim member, and the `TargetPluginSelector` import into
    `stdlib/std/sys/info.mojo`. Both files' headers list them.
  - The checker reads `#kgen.get_target_plugin<target, : list-type
    default-list> : list-type` (`mlir_bracket_attribute`). The elaborator
    answers it from the target's `opaque_plugin` payload, else the default
    list, so on every `NativeTarget` it is the default list.
  - `KgenTarget` (`mojito-native-core/src/kgen_target.rs`) gains an optional
    `opaque_plugin`, a package format bump.
  - Probe: `assets/ok/std_plugin_hooks.mojo` keeps printing the pin's
    output.
  - Depends on R1695, R1696, R1700, R1697, R1701, and R223 (`downcast`).
  - Model: Opus, Planned.

- [ ] **R1698 `PluginHooks`'s static hooks `abort_fn` and
  `debug_assert_emit_fn` are undeclared**

  The bundled `stdlib/std/_plugin/_trait.mojo` omits both `@staticmethod`
  requirements, so `os.abort` cannot call `CurrentPlugin.abort_fn()` as
  upstream's `os.mojo` does.
  - Port both verbatim, with their default bodies.
  - Call `CurrentPlugin.abort_fn()` from the bundled `abort`, and read
    `_handles_debug_assert` in `_debug_assert_msg` if the bundled
    `debug_assert` has that function.
  - Probe: `trait H:` declaring `@staticmethod def abort_fn(): pass` is a
    parse error ("A method's first parameter must be 'self'").
  - Depends on R942.
  - Model: Opus, Not Planned.

- [ ] **R1702 `PluginHooks.reduce_generator_fn` is undeclared**

  The bundled `stdlib/std/_plugin/_trait.mojo` omits the hook and its type,
  `_ReduceGeneratorPluginHookFnType`, where upstream declares both.
  - Port both verbatim, with the imports only they use.
  - The type's signature needs `IndexList` (R1674) and
    `std.utils.coord.Coord` (R1703).
  - It composes `ImplicitlyCopyable & RegisterPassable & def[…](Coord) ->
    …` as a bound inside a function type's own binder list, and has an
    `IndexList[_, element_type=DType.int64]` hole there.
  - Probe: `comptime if CurrentPlugin.reduce_generator_fn:` prints the
    else arm at the pin and reports "has no field 'reduce_generator_fn'"
    in Mojito.
  - Upstream reads the hook only in MAX (`algorithm/reduction.mojo`), so
    no bundled `std` read site waits on it.
  - Depends on R1674, R1703.
  - Model: Opus, Not Planned.

- [ ] **R1481 `Equatable`'s and `Hashable`'s reflective defaults are
  synthesized per conformer, where upstream's are the traits' own bodies**

  `synthesize_equatable_eq` and `synthesize_hashable_hash`
  (`comptime/synth.rs`) give each conformer without its own `__eq__` or
  hasher-fed `__hash__` a body comparing or hashing each field, where
  upstream's `Equatable.__eq__` and `Hashable.__hash__` are default bodies
  over `reflect[Self]` (`std/builtin/comparable.mojo`,
  `std/hash/hash.mojo`).
  - `reflect[Self]` in a plain struct's method already reads the fields.
  - The bodies read each field through `r.field_ref[i](self)`, which now
    checks in a trait default, and assert its conformance with the message
    the bundled `_field_conforms_to_error` builds, as `Writable`'s do.
  - The bundled traits' requirements stay `...` until both check.
  - Done when both traits declare upstream's bodies and the two synthesis
    passes are gone.
  - Probe: an `enum E(Equatable, Copyable)` (or `Hashable`) without its own
    `__eq__` (`__hash__`) is rejected, "declares conformance to trait
    'Equatable' but is missing method '__eq__'", where the pin's defaults
    branch on `conforms_to(Self, EnumLike)` to `_enum_reflection_eq` and
    print `False True True` for `x == y, x == x, x != y`;
    `synthesize_equatable_eq` matches only a declaration without cases.
  - Probe: `trait_failure_reason` (`checker/traits.rs`) explains a
    failed `Hashable` bound by its own `"Hashable"` arm, naming the field
    the per-conformer synthesis cannot hash and a hand-written `__hash__`
    signature. It goes with the synthesis: the reason is then the
    trait's default body's own `_field_conforms_to_error` assertion.
  - Probe: `scripts/check-stdlib-names --list
    crates/mojito-comptime/src/comptime/synth.rs` shows the synthesis's 9
    trait and `Bool` spellings; landing this deletes its row of
    `conformance/stdlib-names.tsv`.
  - Found while landing R1383 (2026-10-26), refiled from R269.
  - Depends on R77 and R1210.
  - Model: Opus, Not Planned.

- [ ] **R1616 A conformer's mismatched method keeps the trait's default out**

  An `Equatable` struct declaring `__eq__(self, var other: Coin)` and
  `__ne__(self, var other: Coin)` is rejected, "method '__ne__' does not
  match the signature required by trait 'Equatable'", where the pin runs it.
  - At the pin neither method satisfies the `other: Self, /` requirement,
    so the trait's defaults fill both, and the struct's methods are
    overloads beside them.
  - `Checker::register_default_wrappers` drops a default whose resolved
    parameter types a struct method has, whatever its conventions, and the
    conformance check then finds no matching witness.
  - Mojito synthesizes `__eq__` per conformer that declares none (R1481),
    so `__eq__` needs the trait's own default body first.
  - Pinned by `conformance/probes/equatable_by_value_operand_overloads.mojo`.
  - Depends on R1481 (the reflective `__eq__` default).
  - Model: Opus, Not Planned.

- [ ] **R1883 `print(flush=True)` does not call upstream's `_flush`**

  The bundled `print` (`stdlib/std/io/io.mojo`) takes `flush` and ignores
  it, where upstream's ends with `if flush: _flush(file=file)`, which
  `fflush`es a `fdopen`ed `dup` of the descriptor.
  - Needs `std.sys._libc`'s `dup`, `fdopen`, `fflush`, and `fclose` in
    `mojito_dialect::ffi::CALLEES`, the VM's libc shim (`vm/libc.rs`), and
    `io.mojo`'s `_fdopen` context manager.
  - Output is unchanged: nothing in Mojito writes through C stdio.
  - Probe: with `flush` unread, the elaborator removes the argument, which
    exposed the unroller forgetting a removed argument's shared default
    (`mono/unroll.rs`, fixed with R1287): `print` in a `comptime for` body
    after a `print` before it.
  - Found while landing R1287 (2026-11-03).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1884 The bundled `print` omits upstream's plugin and GPU branches**

  Upstream's `print` writes through `_FixedWriteBuffer` to
  `CurrentPlugin.print_emit_fn` when a plugin supplies one, and rejects a
  GPU target, where the bundled one has only the CPU branch.
  - Needs `_FixedWriteBuffer`, `CStringSpan`, `_PrintEmitPluginHookFnType`,
    and the hook in `stdlib/std/_plugin/_trait.mojo`, whose header omits
    `print_emit_fn` on purpose.
  - Spell the selection as `std.math` does (`comptime hook = …; comptime
    if hook:`) until `comptime if case` lands.
  - Probe: upstream's `values._write_to(buffer, sep=sep, end=end)` is
    respelled as a `comptime for` over the pack, since a bare
    `StringSlice` `sep` takes a `mut` binder beside its origin, which
    `_write_to`'s `O3: ImmOrigin` does not take (R1916).
  - Found while landing R1287 (2026-11-03).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R426 The bundled `_FormatUtils` respells constructs upstream writes
  differently**

  Problem: the port of upstream's `collections/string/format.mojo` in
  `stdlib/std/string.mojo` matches the pin's behavior but not its text,
  because Mojito rejects several of upstream's spellings.
  - `_FieldVariantType = Variant[StringSlice, Int, NoneType, Bool]` is an
    `Int` kind tag plus an `Int` value, the kinds module-level `comptime`
    constants (R428, R436).
  - `ord("{")` and friends are `UInt8(123)` runtime locals (R427), and the
    `supported_conversion_flags` SIMD membership test is two comparisons
    (R135).
  - `Error("Index ", val, " not in *args")` concatenates (R429), and the
    `comptime l_err`/`r_err` texts are inlined (R435).
  - The nested `_format` closure is a method of `_FormatCurlyEntry` (R288),
    and its `ref arg = args[i]` reads `args[i]` at each use (R438).
  - `Int(field)` is `atol(String(field))` (R430), `fmt_bytes.unsafe_get(i)`
    is `fmt_bytes[i]` (R431), and `_build_slice` is a `[byte = a : b]`
    slice.
  - `x and bytes[i] == …` and `manual and automatic` (Int truthiness) are
    nested `if`s and `!= 0` tests (R97); `for i in range(n)` is a `while`
    loop (R243); a `raised_kwarg_field = String(f)` store spells
    `Optional[String](…)` (R437).
  - `_PrecompiledEntriesRuntime` holds no `format` view and no origin
    parameter: a struct field over a `def`'s auto-parameterized
    `StringSpan` origin does not bind, so `format_precompiled` takes the
    template beside the entries. The span-backed `_PrecompiledEntries`
    and `compile_entries_runtime_no_raises` are omitted, and
    `format_to_comptime` parses at run time, until R425.
  - Found while landing R421 (2026-10-06).
  - Depends on R427, R428, R429, R430, R431, R435, R436, R437, R438, R288,
    R135, R97, R243.
  - Model: Opus, Not Planned.

- [ ] **R1431 A nested `def` without a capture list stays a generator
  nested in its enclosing declaration, where the pin promotes it to a
  module-scope function**

  A capture-free nested `def` (and a thin lambda) lowers to `outer$inner`,
  a generator whose declaration names `outer` (`enclosing`) and which the
  elaborator instantiates under each instance of `outer`
  (`Specializer::instantiate_nested_bodies`), where upstream's
  `constructClosure` calls `promoteClosure(decl, paramCaptures)`: a
  module-scope function whose parameters are the enclosing binders it
  names, then its own.
  - The binder collection is the check's `closure_uses`
    (`crates/mojito-checked`), which a capturing closure's storage
    already uses; it records uses only for a closure with storage.
  - Probe: `def outer[n: Int]() -> Int:` declaring `def helper() -> Int:
    return n * 2` lowers `outer$helper` with `enclosing: outer`; the pin's
    `helper` is a top-level function parameterized on `n`.
  - Probe: `inline-parametric` keeps a `def(...)` bound's `__call__` on
    an inflated nested lambda (`fold_witness_at`), which the verifier
    binds against the callee's signature
    (`callable_contract::inflated_bound_contract`), where upstream folds the
    `#__CALL__#` witness to the promoted function's direct call: `main`
    in `generic_struct_initializer_callable_bound.mojo` keeps `__call__`
    on `$inflated$…[Cell.__init__$ov$$$lambda$821[Int]]`, and
    `Optional.__init__$ov$None` on `Tuple.__init__()`'s `init_with`
    lambda. MIR's direct call of a nested body binds its enclosing
    binders from the caller's instance, so only the elaborator folds it.
  - A closure's storage now declares every enclosing parameter in scope at a
    sibling it names (`Collector::declare`), and the elaborator binds the
    sibling's from the storage's of the same name (`Bindings::stand_for`). The
    pin's promoted function declares only the ones it reads. Promotion retires
    both, and `Census::sibling_reads`'s match by name.
  - Probe: `Box[9]().run(4)` over `struct Box[w: Int]`, whose `def run(self, n:
    Int) -> Int` declares `def inner(y: Int) -> Int: return y + Self.w` and `def
    sib(y: Int) {imm n} -> Int: return inner(y) + n`, and returns `sib(1)`, fails
    with "`kgen.param_constant` of `w`: stays open". The pin prints `14` (found
    while fixing the 2027-01-01 gate).
  - Probe: `outer[2](5)` over `def outer[k: Int](n: Int) -> Int`, whose `def
    inner(y: Int) -> Int` returns `y + k * 1000` and whose `def sib[k: Int](y: Int)
    {imm n} -> Int` returns `inner(y) + n + k * 10`, fails with "nested body reading
    unresolved parameter `k`" when it returns `sib[3](1) + sib[4](1)`, since two
    parameters share the name. The pin prints `4082`. A `def mid[k: Int]` around
    `sib` fails too (found while fixing the 2027-01-01 gate).
  - Probe: `f1.mojo` in `/home/bpr/claude/probes/r3896`. A closure passes its sibling
    `helper`, which reads `n`, as `apply[helper](z)`, and names `n` nowhere itself. It
    fails with "invalid use of parameter with no declaration `n` of `run`". The pin prints
    `11` (found while landing R3896, 2027-01-01).
  - Probe: `m1.mojo` there, the same call as a default, `def inner(z: Int, d: Int =
    apply[helper](5))`. The function the default lifts does not declare `n`. The pin
    prints `14` (found while planning R3896, 2027-01-01).
  - Both elaborators name a nested body's instance and generator by the
    same per-site code (`Specializer::name_nested_value`,
    `region_reference`, `bind_nested_bound_call`, through
    `Specializer::name_value` for the dialects). Promoting the body
    retires each of them once, for both.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1944 A closure storage's field types name the enclosing places
  their captured values carry, where upstream promotes every captured
  origin to an origin parameter of the storage**

  `Checker::closure_storage` promotes only a reference capture's own place
  (`StorageReference`), so a captured value whose type carries an origin
  (`Span[Int, origin_of(xs)]`, `Pointer[Int, origin_of(k)]`), and a
  sibling capture's referent `S_f[origin_of(k)]`, keep the enclosing
  place in the storage's field types, which its `__init__` and method are
  verified against.
  - Promote each origin a field's type carries to its own origin
    parameter, and apply it at the closure's value
    (`CheckedClosureStorage::origin_arguments`).
  - Probe: `var p = Pointer(to=k)`, `def f() {p} -> Int: return p[]`,
    `print(f())` fails MIR verification ("MakeRef destination targets
    Pointer[Int, origin@…], incompatible with place storage Int") where
    the pin prints `1`.
  - Probe: `var s = Span(xs)` over `var xs = [1, 2, 3]`, then `def f()
    {s} -> Int: return s[0]` (or `{imm s}`) and `print(f())` fails MIR
    verification ("MakeRef destination recovers permission unavailable
    through its source capability") where the pin prints `1`.
  - Found while landing R1894 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3479 A closure with a second capture, or over an enclosing
  compile-time parameter, cannot subscript a list it captures immutably**

  `def made[N: Int]()` over `var pieces: List[Int] = [1, 2]`, with `def f(x:
  Int) {pieces} -> Int: return pieces[x] + N`, fails MIR verification of
  `made$f$__storage.f` ("mutable loan recovers permission unavailable
  through its source capability"), where the pin runs it.
  - `{imm pieces}` and `pieces.__getitem__(x)` fail alike. `{mut pieces}`
    runs, and so does a body that does not name `N`, whose storage declares
    no enclosing binder.
  - A `comptime for` index named in the body fails the same way:
    `pieces[x] + j`, twice over, prints `5` at the pin.
  - A second capture is enough, with no binder in reach: `def g(i: Int)
    {xs, k} -> Int: return xs[i] + k` over a local list and a parameter,
    where the pin prints `6`. `{xs, var k}` fails too, and `{xs}` alone
    runs.
  - Probe: over `{xs, s}`, `Span(xs)[0]`, `s.as_bytes()`, and `for ref x in
    xs` fail alike, where `for x in xs` and a comprehension run.
  - So the binders' move (`own_storage_binders`) is not the only cause.
    Check first how the method's verifier looks up the mutability of an
    origin parameter among several.
  - Found while landing R3448 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3482 A captured sibling closure cannot be passed by address in
  the closure capturing it**

  `def outer(x: Int) {inner} -> Int: return apply(inner, x)`, over a
  sibling `inner` with a capture list and `apply[F: def(Int) -> Int](f: F,
  a: Int)`, fails MIR verification ("argument 0 of 'apply' is received by
  address but passes a passed$inner$__storage value"), where the pin runs
  it.
  - The storage is read by value through the reference its capture's slot
    holds. A by-address `read` parameter wants that reference, as a call of
    the sibling by name already passes it (`Flatten::capture_place`).
  - It fails for a register-passable storage (`{y}`) and a memory-only one
    (`{var s}`) alike. Passing `inner` where it is declared runs.
  - Once it lowers, check the emitter builds the same operand.
  - Found while landing R3449 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3483 A capturing closure cannot take a `ref` parameter**

  `def head(ref ys: List[Int]) {k} -> Int: return ys[0] + k` fails the
  verification of its storage's `__call__` witness ("`kgen.call` of
  `main$head$__storage.head` receives argument #0 by address, but is passed a
  List[Int] value"), where the pin prints `13` for `head(zs)` over `[9]` and
  `k = 4`.
  - The witness forwards the slot's value
    (`ClosureStorage::forwarded_argument`, `mojito_emit::closure_analysis`).
  - Upstream's `emitStorageCallWitness` declares the method's own
    parameters and passes each argument as the method takes it.
  - The witness is built by `Emitter::storage_call`
    (`crates/mojito-emit/src/storage_members.rs`).
  - Found while landing R3449 (2026-12-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1945 A nested `def` without a capture list calls a sibling
  capture-list closure, which the pin rejects**

  Problem: `def m(v: Int) -> Int: return k(v) * 2`, beside a sibling
  `def k(v: Int) {x} -> Int`, passes the check and then fails MIR
  verification ("a call of 'main$k$__storage.k' leaves out an argument";
  "closure environment ... binds neither a leading reference parameter nor
  a leading `read` one"), where the pin rejects it at `k(v)` with "Could
  not infer capture convention of the captured value k".
  - `Checker::record_permitted_call_capture` (`checker/scopes.rs`) records
    nothing when no capture policy names the sibling, and the call goes
    on, so `m`'s frame reaches `k`'s storage-bearing body through
    `closure_value`, which builds a `closure.make` over `k`'s
    captures for its method.
  - A thin sibling (`def k(v: Int) -> Int` with no captures) stays legal
    there, as at the pin, which prints `4` for it.
  - Probe: the program above, and the same `m` passed as a value
    (`var mm = m`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3898 A closure's parameter hides the enclosing one it shadows from what
  the closure nests**

  Problem: in `def run[n: Int]()`, a closure `def outer[n: Int](x: Int) {imm k}` that
  nests `def inner(z: Int) {imm k} -> Int: return z * n + k` fails with "unresolved
  value parameter `n`" in `outer`. The pin runs it.
  - A closure's uses are collected by spelling (`binder_uses`, `closure_uses.rs`), so
    `inner`'s storage declares both parameters spelled `n`. `outer`'s storage leaves the
    enclosing one out, since its own hides it. Upstream's `usesFromAbove` collects the
    parameters themselves.
  - Done when `BinderUses` holds no name.
  - Probe: `b1.mojo` in `/home/bpr/claude/probes/r3896`. The pin prints `43 2`.
  - Found while planning R3896 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3901 The verifier refuses a closure's call where its signature names a
  nested `def` over an enclosing parameter**

  Problem: `def inner(h: Holder[helper]) {imm k} -> Int`, called with a
  `Holder[helper](4)`, where the nested `helper` reads the `[n: Int]` of the function
  around it. A debug build refuses the module: the call "passes a
  `Holder[run$helper$ov$Int[n]]`, declared `Holder[run$helper$ov$Int[n]]`". A release
  build, which runs no verifier between passes, prints what the pin does.
  - The two types print alike, and a `Holder[n]` over an `[n: Int]` passes. So the
    parameter inside the function symbol is likely the one that differs, the enclosing
    function's in one and the storage's own in the other. This was not confirmed.
  - Probe: `min1.mojo` in `/home/bpr/claude/probes/r3896`. The pin prints `11`.
  - Probe: `k_result_type.mojo` there, the same type as a result.
  - Probe: `l_construct_default_generic.mojo` there, as a parameter a default fills.
  - Found while planning R3896 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3890 A closure declared after its block has ended is not checked for
  ownership**

  In `def outer(m: Int) -> Int`, a nested `def bad(s: String) -> Int: var t = s;
  take(t^); return t.byte_length()` written after `return m` compiles and runs,
  where the pin reports "use of uninitialized value 't'".
  - Upstream emits a closure as its own function where it is parsed, so
    `CheckLifetimes` reads it whether or not a path reaches its declaration.
  - Three readers stop where a block ends: the declaration pass
    (`declare/nested.rs`), the lift that names each closure (`ClosureLift`,
    `closure_uses.rs`), and the emitter, which gives such a `def` no body
    (`Construct::Def(None)`, `suites.rs`).
  - The emitter already builds the closures of an untaken `comptime if` arm by the same
    steps (`Construct::Dead`), which serve here once the other two go on.
  - Probe: the same `def` after a `raise`, and after a loop's `break`.
  - Found while landing R3881 (2027-01-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1946 The emitter still models a nested body without storage that
  captures, which no accepted program declares**

  Every capture-list `def` and capturing lambda is its storage struct, and
  a list-less `def` captures nothing, so the storage-less capture
  lowering that `@parameter` closures used is reached by no checked
  program the pin accepts (R1945 removes the one invalid program that
  still reaches it).
  - Delete the leading reference parameters a body without storage takes
    for its captures (`capture_parameters` in
    `mojito-emit/src/closure_analysis.rs`, and the capture arguments of
    `mojito-emit/src/declare/nested.rs`).
  - Delete `nested_call`'s storage-less capture arm
    (`mojito-emit/src/callables.rs`), and the captured places
    `made_closure` puts on a `closure.make`.
  - Make `mojito.closure_make`'s verifier reject captures
    (`kgen::call::verify_closure`).
  - The emitter refuses the same shape as
    `closure.captures_without_storage` (`crates/mojito-emit/src/closures.rs`)
    and builds no capture of it: delete those refusals with the rest.
  - Probe: a `closure.make` with captures after lowering any program
    (none should remain); `assets/ok/closure_storage_values.mojo`,
    `nested_def_capture_storage.mojo`, and
    `generic_nested_def_captures.mojo` still run.
  - Depends on R1945.
  - Model: Opus, Not Planned.

- [ ] **R1947 `closure.make` carries a capture list no lowering fills**

  Once R1946 lands every `closure.make` has empty captures, as upstream's
  function value of a thin body carries no environment, but each consumer
  still models one.
  - Drop `mojito.closure_make`'s captures and `ClosureCapture`
    (`crates/mojito-dialect/src/place.rs`) and the analyses that read it
    (`loans`, `moves`, `interior`, `register_ends`).
  - Drop the captured-place splice of a devirtualized call
    (`Specializer::capture_arguments`) in `native/mono`.
  - Drop the VM's closure environment (`vm/exec.rs`) and Pliron's
    environment slots (the thunk bodies in `pliron/lower/support.rs`,
    `closure_make` in
    `pliron/kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs`), keeping the
    two-word callable value's layout until a thin function value needs
    no environment word.
  - Probe: `size_of[def(Int) thin -> Int]()` prints `16`, where the pin
    prints `8`, a thin function value being one code pointer.
  - Probe: the dialect carries `closure.make` (18 in 8 fixtures, none
    capturing) as the `mojito.closure_make` gap (R3055), where upstream's
    thin function value is its function symbol, a
    `kgen.param_constant`.
  - Respell the pass cases that build a capturing `closure.make`
    (`inline-parametric/capturing_callable_binder`,
    `canonicalize/dead_reference_closure`,
    `mem-2-reg/reference_closure_slot`).
  - Then build a function value of a lifted body as a `const` of its
    symbol, as upstream's `kgen.param_constant` is, and delete
    the `mojito.closure_make` gap (19 in 8
    fixtures on 2026-12-14, none in the std package).
  - The elaborator over the dialects names a closure's callee by building
    the closure it stands for (`elaborate/function_values.rs`,
    `Instantiation::process_closure`). A function value of a symbol
    constant goes through `set_function_value` instead.
  - Depends on R1946.
  - Model: Opus, Not Planned.

- [ ] **R538 Storage paths for reference-valued elements outlive the last spelling of one**

  Problem: the checker, the ops, the VM, and the native backend keep paths for an element whose type is itself `ref[o] T`, though `List[ref[o] T]` and `Tuple[ref[o] T]` are now rejected at parse, as at the pin.
  - Sites: `infer_list_construction` and the `Tuple` arm of `infer_storage_value` in the checker, and the reference-element rules in `mojito-dialect/src/mojito/slot/verify.rs`.
  - Some of these served closure capture storage's `ref` fields until R2667. Delete only a branch whose sole trigger is a top-level reference element; the `ref`-field ones went with R2668.
  - A bare `List[ref Int]` is a parse error too since R2537, so no source
    spelling forms a reference element type.
  - Probe: the checker's element peels over an aggregate element type
    (`indexing.rs`'s element arms, `infer_reference_value`'s `Index` arm,
    `statements.rs`'s element read) fire on no corpus fixture. Once `!lit.ref`
    merges into `RefType` (R2511) they would read through a `!lit.ref` alias
    element.
  - Depends on nothing.
  - Model: Opus, Planned.

Upstream's generators keep control flow structured, as `hlcf` region ops,
until `LowerControlFlow` after elaboration, where Mojito's HIR builds a CFG.
The entries below close that gap, staged in
[`docs/structured-control-flow-plan.md`](structured-control-flow-plan.md):
the CFG lowering point moves down one consumer at a time, and the
follow-ups the landed producer stages filed come last.

- [ ] **R1262 `sccp` solves one fixpoint over a whole body, where upstream's
  `SCCP` walks its regions once, so each folds values the other keeps**

  Upstream's pass (`Mojo/lib/Transforms/SCCP.cpp`) is its own region walk,
  not MLIR's sparse solver. Mojito's pass,
  `crates/mojito-dialect/src/transforms/sccp.rs`, repeats a walk until no
  value changes.
  - **Ifs and matches.** `processControlFlowNode` sends an `hlcf.if` with
    elifs to its generic path ("fall through to the generic path until that
    is supported") and has no `hlcf.match` case. That path processes every
    region and makes each region argument and result overdefined. Mojito
    follows elif conditions and `match.next`s.
  - **Loops.** It runs a loop's body over the constants of each iteration,
    at most 5 times, or 2 in a deep nest, and takes the results only if
    every `break` was reached. So it finds the value a short counted loop
    ends with, which Mojito's meet loses.
  - **Loop bodies.** A body's values live in a copy of the state that the
    walk discards, so it rewrites nothing inside a loop. Mojito does.
  - **After an exit.** It stops at an op whose regions all leave
    (`allExitWithOutcome`). Mojito goes on to the ops behind it.
  - **A fold to a value** joins that value's element (`visitOperation`).
    Mojito makes the result overdefined.
  - **The rewrite** also replaces a region op's constant results and a
    block's constant arguments, and erases an op all of whose results it
    replaced. Mojito leaves both to `canonicalize`.
  - Port the walk to the dialects' pass.
  - Probe: `tests/dialect_passes/sccp/elif_argument_constant.mlir` and
    `match_next_argument_constant.mlir` fold where the pin keeps.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R912 A removed parameter stays in its generator's signature and its
  callers' arguments**

  Upstream's `RemoveUnusedParams` rewrites the generator to drop the
  parameter and rewrites each caller, where Mojito records
  `mojito.body`'s `removed_params` and the elaborator keys instances without
  it.
  - Every caller still binds the argument, and the instance binds a value
    its body never reads: `remove-unused-params` over `def f[n: Int](x:
    Int)` called as `f[3](1)` and `f[4](1)` records `removed_params: [f
    slot 0]` and keeps both callers' `instantiated_args`.
  - The pass (`transforms/remove_unused_params.rs` in `mojito-dialect`)
    already walks the call graph callees first; it rewrites one function
    at a time, so the rewrite of
    the declaration's `param_decls` and of every `param_arg` and
    `instantiated_args` naming it needs a whole-program step after the walk.
  - The elaborator binds a removed parameter of a compile-time application
    only when its argument resolves (`demand_application`), since a caller
    may have removed the one it would forward: a `comptime if` thunk in a
    struct method called from a sibling that reads no struct parameter
    (`assets/ok/comptime_if_method_struct_parameter_unread.mojo`). That
    tolerance goes once the generator drops the parameter.
  - The lever is now the clone `remove-unused-params` makes without the
    removed arguments (`f$REMOVED$ARG`): upstream's clone drops the unused
    parameters too, and its callers' `instantiated_args` with them.
  - With it go `mojito.body`'s `removed_params` and
    `callee_removed_params`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3780 A debug build refuses a generic struct's method whose
  `comptime for` range reads the struct**

  The method takes `self` and never reads it, so it has a clone without that
  argument, and the verifier says the clone's body reads a struct parameter
  recorded as removed.
  - A release build runs the program, as only a debug build verifies after
    each pass. Its clone keeps a struct parameter nothing reads.
  - The range is lifted as a function of the method, `$comptime$f$c0`.
    `ParameterReads::new` (`crates/mojito-dialect/src/parameter_reads.rs`)
    lists the clone's own name, `f$REMOVED$ARG`, among the names a lifted
    body may be of, so it takes `$comptime$f$c0` for another function's and
    counts the arguments the clone passes it as reads.
  - The lever is to list `removed_argument_generator(name)` there, as
    `Census::is_owned` already does for the symbol it asks about. Trying it
    made the probe below run.
  - It changes what a clone's `mojito.body` records, so compare the corpus's
    `emit-mir` before and after.
  - Probe: in `struct Pair[T: AnyType]`, a method `def show(self)` whose body
    is `comptime for i in range(reflect[Self].field_count()): print(i)`.
  - Found while landing R3778 (2026-12-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3103 The elaborator keeps reducing a call per instance though
  every direct call names its callee's clone**

  Once the package seam clones too and the operator fallback is gone, no
  direct call names a generator that removed arguments, and the per
  instance reduction serves nothing.
  - Delete `InstanceKey::reduced`, `Bindings::reduced`,
    `Specializer::reduces`, `removes_receiver`,
    `drop_removed_arguments`, `drop_removed_call_arguments`, and the
    clone mapping in `Specializer::enqueue`.
  - Delete `mojito.body`'s `callee_removed_args`, which
    `verify-parameters` reads the body by (`GeneratorVerifier::removals`).
  - Delete `mono/tests.rs`' tests of a reduced instance with the reduction.
  - Probe: `rg "dangling|callee_removed_args|reduced:"
    crates/mojito-native` finds no removal-related hit, and the R1263 run
    list (`assets/ok` fixtures in the plan's §Sites) prints as before.
  - Found while landing R1263 (2026-12-12).
  - Depends on R3101, R3102, R3105.
  - Plan: `R1263-a-call-keeps-the-operand-of-plan.md` §S3.
  - Model: Opus, Planned.

- [ ] **R3104 `inline_cost` prices a call that dropped an unused argument
  higher than the pin**

  The pin's cleanup erases what built an operand its callee removed, so a
  plain `@always_inline` body calling a `@no_inline` callee that never
  reads its argument prices less there than in `inline_cost`. Calls now
  name the clone and drop the operand before `inline-parametric`, so
  remeasure; fix any residual difference in `inline_cost`.
  - The harness: a plain `@always_inline` `f[k](x)` holding `comptime
    assert k < 3`, `var s = x`, the shape, and m padding `s += x`, called
    as `f[n](x)` from a plain `gen[n]`, a price being 31 less the largest
    m inlined.
  - `s += g()` over `g(*xs: Int) -> Int` returning 0: pin 12, Mojito 16.
    `s += g(x)`: pin 20, Mojito 24. Each more element is four at both.
  - `s += g()` over `g[*Ts: Writable](*xs: *Ts) -> Int` returning 0: pin
    2, Mojito 5. `s += g(x)`: pin 6, Mojito 11. A `g` that reads its list
    or pack prices the same at both.
  - `var y = x` then `s += h(y)` over `h(ref x: Int) -> Int` returning 0:
    pin 2, Mojito 6.
  - The Mojito prices predate R1263's clones (measured landing R880,
    2026-10-21).
  - Depends on nothing.
  - Plan: `R1263-a-call-keeps-the-operand-of-plan.md` §S4.
  - Model: Opus, Planned.

- [ ] **R1953 A call through a struct's own callable pack element is
  not resolved**

  `Self.fs[1]()` over `struct R[*fs: def() thin -> None]` reports
  "Undefined variable 'Self'", where the pin calls the bound function.
  - The call parses as an `Invoke` whose callee is the `Self.fs` member
    with `[1]` as its bracket arguments; `infer_pack_element_call`
    (`checker/comptime_validation.rs`) re-reads only a named call
    (`fs[i]()`) as the invocation of the pack's element.
  - Upstream reads the brackets on any value as its subscript, so the fix
    is the same reading for a member callee whose object is a value pack
    (`value_pack_named`), not a second rule.
  - Probe: `R[hi, bye].go()` with `Self.fs[1]()` and `print(len(Self.fs))`
    in a `@staticmethod def go()` prints `bye` and `2` at the pin.
  - Found while landing R1910 (2026-11-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1495 A refined type parameter is not a type**

  Upstream rebinds a value of type `T`, in a scope whose `where` clauses
  or `comptime if` conditions add traits, to `downcast(T, Traits)`
  (`maybeEmitRefinementRebind`, `ExprNodes.cpp`), which converts back to
  `T` at no cost (`CastRemover`, `ExprConversions.cpp`). Mojito answers
  the refinement per query (`Checker::refined_bound`) and keeps `T`.
  - The lever, checker half: a refined `ParamType` carrying its
    binder's merged bound, distinct from the binder yet coercing to it
    for free. A declref, field read, call result, or subscript of type `T`
    in a refined scope takes it, as upstream's rebinds do.
  - Member lookups then read the receiver's type, and
    `Checker::refined_bound` shrinks to building that type.
  - Risk: a type's identity, and conformance caches keyed on
    scope-dependent answers.
  - Probe: a diagnostic over a refined value. The pin's chained-comparison
    rejection under `where conforms_to(T, Comparable)` on `T: Copyable`
    spells the type 'T(Comparable & Copyable)', Mojito 'T'.
  - The refined type stays inside the check: lowering spells the binder
    until R1496.
  - Found while landing R1365 (2026-10-27).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1496 A call through a refined bound records the bound beside its
  receiver instead of in the receiver's type**

  `mojito.call_method` and `mojito.operator_call` carry `refined_bound` so
  `mojito_dialect::call_contract::CalleeSignature::resolve` finds a requirement
  only a `where` refinement or a projection's declaring trait states. Upstream
  reads it off the receiver's `downcast` type.
  - The lever: lower R1495's refined type into the ops' value and place
    types, so `CalleeSignature::resolve` reads the receiver type alone, and the
    `refined_bound` fields, `RefinedBound`, and
    `CheckedCallContract::refined_bound` go.
  - A projection receiver (`ParamType`) resolves through its declaring
    trait's bound the same way.
  - `TypeDeclInfo::copy_is_identity` then sees a refined
    `TrivialRegisterPassable` too.
  - The pack-element assumption scan in `comptime_validation.rs` folds
    into the refined type.
  - Needs a package format bump.
  - Found while landing R1365 (2026-10-27).
  - Probe: the dialect carries the bound as `refined_bound` on
    `mojito.call_method` (`docs/notes/hlcf-dialect.md` §Gaps).
  - Depends on R1495.
  - Model: Opus, Not Planned.

- [ ] **R2559 An `unsafe_mut_cast` destination and an `Origin` `mut=`
  recovery are read by their spelling, not built**

  `origins/sig.rs::cast_sig_mutability` accepts an `o.unsafe_mut_cast[d]()`
  destination in a `ref` clause only as a `Bool` literal, an identifier, or
  `Self.<field>`, where upstream builds `d` as any `Bool` parameter
  expression.
  - The same spelling read is `declarations.rs::origin_mut_argument`, which
    `origin_annotation_mutability`'s `Err` arm uses when the builder rejects
    the annotation.
  - Probe: `def h[m: Bool, //, o: Origin[mut=m]](ref[o] x: Int) ->
    ref[o.unsafe_mut_cast[not m]()] Int: return x` is "unsupported feature:
    an 'unsafe_mut_cast' in a reference origin clause whose mutability is
    neither a Bool literal nor a Bool binder in scope". Nightly
    `1.3.0.dev2026111316` (the pinned `dev2026110105` was not available to
    probe) builds it and rejects the return instead: "cannot return
    reference with incompatible origin mutability: 'm' vs '(xor m, True)'",
    which is R2387's check.
  - Found while landing R2556 (2026-11-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2951 An unpacked pack's `!lit.ref.pack` keeps its own origin in
  a concatenation**

  A call concatenating plain operands and an unpacked pack loads the
  pack's `_value` typed at the caller pack's origin, where upstream
  rebinds each segment to the callee's element origin
  (`emitRebindOpIfNeeded` in `emitUnpackedPackSegment`).
  - MIR's `Rebind` is a generator's `kgen.rebind` only, so
    `unpacked_pack_value` (`mojito-emit/src/defaults.rs`) types the load at the
    pack's own origin (`mojito_emit::collector_rules::pack_value_type`), and so
    does the emitter's `Emitter::unpacked_operand` (`calls.rs`).
  - The `lit.ref_pack_concat` verifier (`lit/pack.rs`) therefore compares its
    operands' mutability and elements but not their origins.
  - The lever: a value-level origin rebind of a `!lit.ref.pack` (upstream's
    `lit.ref.rebind` family), after which the verifier also requires every
    operand's origin to be the result's.
  - Found while landing R2897 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2967 The checker reads two of the pin's MLIR spellings in the
  bundled library only in their older form**

  The checker matches the `__mlir_attr` and `__mlir_op` shapes the library
  spells against fixed patterns, and two of the pin's no longer match.
  - Probe: `size_of` and `align_of` (`stdlib/std/sys/info.mojo`) type their
    `#kgen.param.expr<get_sizeof, …>` and `get_alignof` attributes `:
    index`, where the pin's are `: !kgen.scalar<index>`. The layout-query
    shape in `checker/constraints.rs` accepts only `index`.
  - Probe: `_RegisterPackType`'s `pop.call_llvm_intrinsic`
    (`stdlib/std/sys/intrinsics.mojo`) omits the pin's
    `expandPackOperandIdx` attribute, which the attribute match in
    `checker/method_calls/llvm_intrinsic.rs` rejects.
  - Found while landing R2919 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2971 Origin conversion is three predicates where upstream has
  one `OriginType::covers`**

  Upstream converts every origin (a struct's origin slot, a `!lit.ref`
  downcast, a reference return, a ref upcast) through one
  `OriginType::covers`; Mojito restates it three times.
  - `origin::coerces_to` (struct slots), `origin::provenance_coerces`
    (pointers and references), and the checker's `origin_is_declared`
    (returns and supplied origins) each carry their own mutability-cast
    and union policy; since R2928 they share only
    `origin::is_specialized_within`.
  - The body-side binder-to-place bridge (`clause_binders_in_body`,
    `clause_binders_at_parameters`) stands in for upstream's
    `binder.field` origins (R1213).
  - Probe: `rg -n "coerces_to\(|provenance_coerces|origin_is_declared"
    crates --type rust` lists every caller; each should ask one
    `covers`.
  - Depends on R1213.
  - Model: Opus, Not Planned.

- [ ] **R2997 A call that addresses a register-passable `read` parameter
  keeps the parameter in storage**

  Upstream holds such a parameter as one SSA value (its `ImmReg`
  argument), and a call that takes its address materializes it in a
  temporary of its own. Mojito's call takes the parameter slot's own
  address, so every later read of the parameter in the body is a load.
  - Collector elements already materialize it
    (`reads_value_parameter`, `mojito-emit/src/defaults.rs`).
  - Probe: a plain `@always_inline` `f[k](x)` holding `comptime assert
    k < 3`, `var s = x`, `s += h(x)` over a `@no_inline` `h(ref x: Int)
    -> Int` returning `x`, and m padding `s += x`: the pin inlines it up
    to m = 25, Mojito up to m = 12, each padding a load of `x` more.
  - Probe: `h[T: Copyable](x: T) -> Int`, which takes `x` by address as
    a generic `read`, spills `x` the same way.
  - Probe: an owned `var x: Int` parameter in the same harness,
    `s += h(x)` twice: the pin inlines up to m = 13, Mojito up to 11.
    A reassignment `x = s` between costs one more at both, as the pin
    gives a parameter's storage no lifetime pair of its own.
  - Lever: the by-address operand lowering in `mojito-emit/src/calls.rs`
    (`temporary_operand`, `call_operand`), which should bind a
    temporary for a register-passable `read` parameter the way the
    collector path does.
  - Found while landing R2994 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2999 An empty `VariadicList` is built over a zero-size array in
  a slot, where upstream passes a null reference**

  Upstream fills a `*xs: T` no operand reaches with a null reference to
  a zero-element array (`emitArgValues`, `UncheckedCallEmission.cpp`),
  which the list's constructor never dereferences. Mojito stores an
  empty `!pop.array` in a `__passed_varargs__` slot and passes the
  slot's reference (`Emitter::construct_list`,
  `mojito-emit/src/collectors.rs`).
  - `inline_cost` prices the slot, its store, and the array constant as
    the one null constant (`empty_reference_array`, which
    `crates/mojito-dialect/src/transforms/inline_cost.rs` reads). That
    case goes once the list is built as upstream builds it.
  - Probe: `cargo run -- emit-mir` over a call `g()` of `g(*xs: Int)`
    shows the `__passed_varargs__` slot.
  - Lever: a null `!lit.ref` constant in MIR, which the VM and the
    native backend then need to accept.
  - Found while landing R2994 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3034 `S(copy=x)` at a struct declaring no copy initializer
  lowers as a call naming the struct**

  Upstream's `S(copy=x)` calls the synthesized `__init__(out self, *,
  copy: Self)` its check selects; Mojito's check records no constructor
  for it, since the synthesized copy has no declaration to select.
  - `Checker::infer_copy_construction` (`checker/declarations.rs`) types
    the construction without a constructor symbol, so lowering emits
    `call { func: S }` over the one `copy=` operand.
  - `call_defaults.rs:is_struct_named_copy` exempts that call from
    keyword placement, and `constructor_calls.rs:copy_source`
    rewrites it to the struct's copy before the symbol uses are
    checked, which rejects any call naming a struct.
  - Lever: declare the synthesized copy initializer as the struct's
    `__init__` overload, select it in the check, and delete both
    struct-named paths.
  - Probe: `P(copy=x)` over `@fieldwise_init struct P(Copyable)` prints
    its field; the lowered body before `name_constructors` holds no call
    naming `P`.
  - Found while landing R1416 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3137 `inline_cost` prices a spliced library `rebind` unlike the
  pin's**

  Once `rebind` is the pin's two library overloads (R3136), its splice
  is priced, and the R3026 trial priced it one to three operations above
  the pin.
  - Harness: `target/probes/R3026/price.py` (`../R3018/price.py` with the
    binary from `MOJ_BIN`), keys `rbd`, `crb`, `grb`, `grbs`, `grb2`,
    `gwvn`, `gwv1`. The plan's S4 has the command.
  - Probe, pin then HEAD then the trial: `sinkf(rebind[Float64](x))` 4,
    0, 6, and a concrete `nodebug` `return rebind[Float64](a)` 4, 1, 6.
  - Probe: the same over `[dt]` 7, 4, 8, and `rebind[Scalar[dt]](a)` 6,
    2, 9.
  - Probe: `rebind[Scalar[dt]](rebind[Float64](a))` 11, 2, 14, and a
    `nodebug` `W(rebind[Float64](a)).v` 7, 4, 8.
  - Probe: `sinkf(gwv(x))` over a generic `gwv(a)` returning
    `W(rebind[Float64](a)).v` 11, 10, 14.
  - The trial's prices predate R3134, R3135, and R3136's fixes. Measure
    again first.
  - Lever: `crates/mojito-dialect/src/transforms/inline_cost.rs`
    (`inline_cost`, `binder_rebinds`, `fresh_surcharge`).
  - Found while planning R3026 (2026-12-13).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on R3136.
  - Model: Opus, Not Planned.

- [ ] **R3023 `Bool == Bool` is a primitive compare, where the pin
  splices `Bool.__eq__`**

  Mojito lowers `a == b` over two `Bool`s to one `BinOp Eq` with no
  splice. The pin's `Bool.__eq__` is `@always_inline("builtin")`, `return
  ~(self != rhs)`: two `pop.simd.xor`s and a `true`, whose splice
  `inline_cost` would price by its weights.
  - Harness: the M/H one (R3009), `target/probes/R3019/price.py`.
  - Probe, pin then Mojito: `sinkb(mkb(x) == mkb(x))` over a `@no_inline`
    `mkb` 5 and 3.
  - Lever: find where the checker or the emitter folds a `Bool`
    comparison to a primitive (`always_inline_builtin_comparison_fold` is
    the related fixture), and call the declared dunder instead.
  - Found while landing R3019 (2026-12-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3010 A `copy()` at a built-in is no call of upstream's
  `Copyable.copy`, so `inline_cost` prices it unlike the pin**

  At the pin `x.copy()` at `Int` calls the trait default `Copyable.copy`
  (`@inline(.always)`, `Self(copy=self)`, `std/traits/copyable.mojo`),
  whether `x` is an `Int` or a binder bound to `Int`. A cleaned body still
  holds nine operations for it there, by a rule not yet known.
  - Mojito's check writes a concrete `x.copy()` at a built-in as a value
    copy, which costs one.
  - A dispatched `copy()` on a type binder the splice binds to `Int`
    folds to the call of `SIMD.copy` (since R2329), which the pass does
    not splice in turn. The probes below were priced before that fold.
  - Harness: R3008's. Prices are pin then Mojito.
  - Probe: `sink(x.copy())`: 10 and 2. `sink(Int(copy=x))` costs 1 at
    both.
  - Probe: `sink(g12(x))` over `nodebug g12[T: Copyable](a: T) -> T:
    return a.copy()`: 10 and 19, as each padding `s += x` then reads `x`
    through its slot.
  - Probe: `var y = x.copy(); sink(y); sink(y)`: 12 and 3. Two
    `sink(x.copy())` keep `f` at m = 0 at the pin, and price 4 in Mojito.
  - Probe: `sinkb(Bool(x))` over `Float64`: 7 and 20 (M/H harness, R3017's;
    measured before R2329). The splice of `Bool.__init__[T: Boolable]`
    now folds `value.__bool__()` to the call of `SIMD.__bool__`, which
    the pass does not splice in turn, where the pin inlines the
    `builtin` member. Prices are not yet remeasured.
  - Probe: `sinkf(abs(x))` over `Float64`: 13 and 20 (M/H harness, before
    R2329). `abs[T: Absable]`'s `value.__abs__()` folds to `SIMD.__abs__`
    the same way.
  - Lever: lower `copy()` as the call of the trait default the check
    selects, as upstream does, then find the nine operations.
  - Found while closing R2104 (2026-12-09).
  - Depends on R1275 (`copy()` becomes upstream's `@inline(.always)`
    `Copyable.copy` default first).
  - Model: Opus, Not Planned.

- [ ] **R3821 An application of a function by its own name leaves its origins out**

  `Buf[g[o, 3]()]` over `def g[o: Origin, n: Int]() -> Int` applies `g` to `3` and
  to the `mut=` of `o`, but not to `o`, where upstream's application binds the
  whole list.
  - A function the compiler lifts from an expression is applied to its whole list,
    so `DeclaredParams::applied_view` reads two forms.
  - Probe: a nested body's reference leaves its own out too
    (`DeclaredParams::instance_params`).
  - Lever: bind the origin as `DeclaredParam::applied` spells it. The instance's
    key keeps it erased (`ErasedOrigins`).
  - Done when `applied_view` is gone, and `lifted_kept_positions` and the
    elaborator's `demand_application` read the list as declared.
  - Found while landing R3816 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3830 The checker's origin resolvers return a mutability beside the
  origin that holds it**

  A resolver answers `(ParamKey, OriginMutSlot)`, where an origin's own type
  says how mutable it is and upstream's `emitOriginExpr` answers the origin alone.
  - Sites: `rg 'ParamKey, (Option<)?OriginMutSlot' crates/mojito-checker` lists 26
    in `origins/binders.rs`, `origins/clause.rs`, `origins/construct.rs`,
    `type_resolution.rs`, `indexing.rs`, and `checker.rs`.
  - Lever: cast the origin where the pair is made (`origin::mut_cast`), and read
    `ParamKey::mutability` where the second half is used.
  - An `Option` half that is `None` is a mutability nothing has decided yet, whose
    origin is typed unsolved.
  - Done when the search finds nothing.
  - Found while landing R3825 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3834 An argument of a struct type is one of three variants, where
  upstream's is one typed attribute**

  A type argument is a `PayloadTyArg::Ty`, a value a `Val`, and an origin an
  `Origin` (`crates/mojito-dialect/src/types.rs`). An origin is a `ParamKey` as a
  value is, so the last two differ in nothing but the reader's question, and a
  type is a `ParamKey` too (`TypeParamAttr`).
  - The evaluator keeps a second map for the origins it binds
    (`ParameterEvaluator::set_origin_binding`), where upstream's binds every
    parameter in one.
  - Lever: merge `Origin` into `Val` first, with `ParamKey::is_origin` where a
    reader asks which it is, then the evaluator's maps, then `Ty`.
  - Done when a struct type holds `ParamKey`s, and the enum and
    `set_origin_binding` are deleted.
  - Found while landing R3790 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3820 A `def` type spelled without argument names does not take a
  generator over one that has them**

  `take[Always]()` in `assets/ok/generator_type_over_function.mojo`, over
  `G: __generator_type[k: Int] def(Int) thin -> Int` and `comptime Always[k: Int]
  = inc`, is refused with one spelling on both sides ("parameter 'G' has … type,
  but value has type …"), where the pin takes it.
  - R2144 added the fixture (2026-12-28). It is refused at the commit R3068
    started from too (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3170 A call keeps `refresult`, `reference_result`, and
  `recv_writes` facts its callee's signature types**

  `MethodCall`'s and `CallParam`'s `reference_result` and `recv_writes`,
  and `mojito.call_param`'s `refresult` and `recv_writes` gaps
  (`docs/notes/hlcf-dialect.md` §Gaps), restate the callee's result and
  receiver types at each call.
  - Lever: read them from the callee's result and receiver types under
    the call's binding of its implicit origins, the operands' `!lit.ref`
    origins, as upstream's call emission collects them
    (`UncheckedCallEmission.cpp:1954-2014`).
  - Probe: `MethodCall`'s and `CallParam`'s `receiver_convention`, the
    `receiver_convention` gap of `mojito.call_param` and
    `mojito.call_method`, restates the callee's or the requirement's
    receiver convention (`KgenModule::called_requirement`).
  - Depends on R3169, R3085.
  - Model: Opus, Not Planned.
- [ ] **R3174 MIR keeps an argument's convention as its source spelling,
  where upstream's function type holds the convention its signature
  resolves**

  A function type's conventions, a declaration's `param_conventions`,
  `receiver_convention`, and collector conventions, and a trait
  requirement's are `Option<ArgConvention>` spellings. Upstream's
  `!kgen.func` holds one resolved `ArgConvention` per input
  (`KGENEnums.td:191-283`).
  - Probe: an unspelled convention crosses `kgen.func` as
    `PayloadConvention::Unspelled`
    (`crates/mojito-dialect/src/kgen/func.rs`). Upstream's signature
    resolves a `read` argument to `imm` for a register-passable type whose
    destructor is trivial and to `imm_mem` otherwise (`Signatures.cpp`,
    `kConventionImm`, since `41855e6ffa5`).
  - Probe: a function type's collectors carry no convention (each is
    `PayloadConvention::Unspelled`). Upstream's collector passes its list
    `imm_mem`, `owned_in_mem` for `var`, with a `mut *args` list's element convention
    kept as `origVariadicConvention`, and a pack `pack_*`
    (`Signatures.cpp:2376-2403`).
  - Probe: a `ref` argument whose clause is statically mutable is
    upstream's `mutref`, where MIR keeps `ref`.
  - Lever: a convention type in `mojito-dialect` that is upstream's
    `ArgConvention`. The check resolves it where it builds a declaration
    and a function type, judging `RegisterPassableTrivial` as
    `TypeDeclInfo::copy_is_identity` does.
  - Lever: `kgen.func` carries it as it is, and its text spells it
    (`imm`, `imm_mem`, …).
  - Probe: `def f[T: AnyType](x: T)` applied as `f[Int]` takes its argument
    `!lit.ref<Int, *[0,0]>` (`imm_mem`), where a `def(Int)` type takes it
    `imm`. Upstream converts one to the other through a thunk
    (`generateConversionThunk`, `ExprConversions.cpp`). Mojito compares the
    value types alone (`call_contract::value_types`) and calls through the
    contract's convention.
  - Keep `by_address`'s verdicts in this slice: R3175 makes it read the
    resolved convention.
  - Depends on nothing.
  - Model: Opus, Not Planned.
- [ ] **R3175 A register-passable `read` argument with a destructor passes by
  value before elaboration, where upstream passes it `imm_mem`**

  `by_address` (`crates/mojito-dialect/src/call_bindings.rs`) passes a
  `read` argument by value for any register-passable type. Upstream
  passes it `imm_mem` unless the declared type's destructor is trivial
  (`41855e6ffa5`; `Checker::borrowed_in_register` holds the rule), and
  `LowerArgConventions` moves it to a register only after elaboration, for
  a register-passable type up to `mem-to-reg-size-limit`
  (`LowerArgConventions.cpp:72-115`, `:255-300`).
  - Probe: a `RegisterPassable` struct with a `__deinit__` passes by value
    in a template body. It has an implicit origin that no argument type
    names (`Checker::implicit_origins`), the last kind that does.
  - Probe: `read x: T` over `T: RegisterPassable` passes by value in the
    template, where nothing proves `T`'s destructor trivial, so upstream's
    is `imm_mem`.
  - Probe: a register-passable type over `MEM_TO_REG_SIZE_LIMIT` passes
    by value after elaboration, where `LowerArgConventions` keeps it in
    memory, as `owned_in_memory` already models for an owned argument.
  - Lever: `by_address` reads R3174's resolved convention.
  - Lever: after `native::mono`, a promotion beside
    `lower-arg-conventions`' caller half (`spilled_call_operands`)
    passes an `imm_mem` argument of a
    register-passable type within the limit as its value, at the callee's
    parameter and at each call.
  - Depends on R3174.
  - Model: Opus, Not Planned.
- [ ] **R3334 An owned argument passes by value before elaboration, where
  upstream's caller passes it `owned_in_mem`**

  Upstream's caller materializes every owned (`var`, `deinit`) argument in
  a temporary and passes its address. `LowerArgConventions` moves it into a
  register only after elaboration, for a register-passable type within
  `mem-to-reg-size-limit` (`owned_in_memory`'s doc).
  - The signature types a memory-only one over its implicit origin, as
    upstream's does, so only the operand is still the value.
  - Mojito's caller passes the value until `lower-arg-conventions`' caller
    half spills it (`spilled_call_operands`). So before the pass a
    caller and an instance still in its generator's form disagree.
  - The VM absorbs it by copying the value into the callee's storage
    (`VmBackend::enter`, R3333), and `inline-parametric` by
    `EntryBinding::Stored`.
  - Probe: 834 of 1084 sampled callee-half rebindings of
    `lower-arg-conventions` are `var` or `deinit` (R3333's census, every 8th
    `assets/ok` fixture with `runtime_error` and `ownership_ok`).
  - Lever: pass an owned operand as an `owned_in_mem` temporary at every
    call, MIR and dialects alike, beside `lower-arg-conventions`' caller
    half (`spilled_call_operands`).
    The caller half then loads it back for a register-passable type within
    the limit, as upstream's `applyValueTransform` does at a call.
  - Depends on R3174 (the resolved conventions).
  - Model: Opus, Planned.
- [ ] **R3176 MIR's argument list keeps whether an argument has a default
  and no collector's name, where upstream's pog holds both**

  Upstream's `#kgen.pog_metadata` holds each input's name and its default
  value as a parameter attribute (`KGENAttrs.td:3008-3040`). A function
  type keeps only a `required` flag per argument and no collector name. A
  declaration keeps each default as MIR's `CheckedConst` and no collector
  name either.
  - Probe: a function type's optional argument crosses `kgen.func` as
    `PogDefault::Declared` (`crates/mojito-dialect/src/kgen/func.rs`), the
    function that declares it, or as `Elided` when the type names none, never
    as its value.
  - Probe: a declaration's default crosses `mojito.fn_decl`'s pog as
    `PogDefault::Argument` over `ArgDefaultPayload`
    (`crates/mojito-dialect/src/kgen/pog.rs`), a Mojito half
    (`docs/notes/hlcf-dialect.md` §Gaps).
  - Probe: a collector's pog is named `""` in both the function type and
    the declaration, where upstream's carries `args` or `kwargs`.
  - Probe: a call through a function value that leaves an argument out reads
    the default from the check (`CheckedCallee::callable_defaults`, read by
    `callables.rs`), since the value's type holds only whose it is.
  - Lever: once R2173 records a default as its parameter expression, the
    declaration's and the function type's argument lists hold it, and
    `required` derives from it.
  - Lever: the declaration and the function type name each collector, as the
    check's `MethodSig::variadic_name` already does for the positional one.
  - Depends on R2173: a default is a `ParamKey` first.
  - Model: Opus, Not Planned.
- [ ] **R3177 MIR's function type keeps an environment kind and a write
  flag per capture, where upstream's keeps only `captureOrigins`**

  A function type's `PayloadEnvironment` is `Default`, `Thin`, or `Capturing`
  over captures that each carry a `CaptureAccess`. Upstream's
  `#lit.fn_origin_metadata` holds one `captureOrigins` origin set
  (`LITAttrs.td:97-140`): a `thin` function type's is empty, and a captured
  origin carries its own mutability.
  - Probe: `kgen.func` carries the kind and each capture's access as
    Mojito halves of `captureOrigins` (`PayloadEnvironment`,
    `crates/mojito-dialect/src/lit/signature.rs`).
  - Probe: an outer parameter that a generic function type names only in a
    captured origin leaves the type open to the dialects and closed to the
    check, which replaces a captured origin apart from the type
    (`checker/origins/subst.rs`). No program is known to reach it (R3726).
  - Probe: `Default`, the unqualified `def(...)`, is the pin's closure
    trait rather than a function type (R1772's parameter case), and
    upstream's parser reads a `def(...)` bound as that trait
    (`ParamInf.cpp:225-245`).
  - Lever: a `Default` contract becomes the closure-trait bound and a
    function type is `thin`, its captures one origin set whose members'
    mutability says what `CaptureAccess` says today.
  - Depends on R1772.
  - Model: Opus, Not Planned.

- [ ] **R3071 MIR's generator types are not upstream's one
  `!kgen.generator`**

  A declaration keeps fields upstream's generator type has no room for, so
  `kgen.generator` holds a Mojito `DeclExtra` per declaration
  (`crates/mojito-dialect/src/kgen/pog.rs`).
  - Probe: a binder's owner and slot, `lit`, and `mlir_origin` have no slot.
    Upstream names a declaration by its position.
  - Probe: a type binder bounded by a trait binder or a callable contract
    has input type `!lit.trait<bounds>`, where upstream's is the
    `!kgen.param<…>` or function type itself.
  - Probe: a declared function's type names its parameters by the declaration
    that owns them. A spelled `def[...]` type and a generator type name theirs by
    position, as upstream's types all do (`ParamId::signature_slot`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3072 A `where` constraint is a structured `ConstraintPayload`, not
  upstream's `#kgen.constraint`**

  Upstream's `#kgen.constraint` holds an `i1` parameter expression, a
  location, and an optional message, but Mojito keeps the proposition's
  structure, so `kgen.generator`'s body constraints hold a
  `ConstraintPayload` (`crates/mojito-dialect/src/kgen/pog.rs`).
  - Probe: only a function type's own clause carries its location, since
    its type's equality reads it. A declaration's clause has none.
  - Probe: each body constraint carries the index of its declaration
    (`BodyConstraint::decl`), where upstream's list holds the constraints
    alone.
  - Probe: `assets/ok/function_type_where_bound.mojo`
    (`dialect_census --types`).
  - Probe: a conformance's conditions are a disjunction of constraint
    lists, `mojito.conditions` on a `kgen.conformance` and
    `mojito.struct_decl`'s `declared`, where upstream's `constraint` is
    one `#kgen.constraint` and its `!lit.trait` one constraint per
    symbol.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3856 A list of types among a struct's arguments is typed by
  `kgen.type`, not by its parameter's trait**

  Upstream types each argument by the parameter it binds, so the elements of a
  `Tuple[Int, Bool]` are a `!kgen.param_list<Movable>`. Mojito types that list
  `!kgen.param_list<!kgen.type>`, and by its trait only as a function's
  argument.
  - Cause: an application is built in several places, and none converts a
    closed list to the type its struct declares. They are the checker's
    `applied`, the replacer's `struct_type`, the elaborator's `closing.rs`,
    and `variadic_list::pack_over`.
  - A struct type is compared by its arguments, so one place that converts
    splits one type into two. Tried in `pack_over` and `closing.rs` alone,
    `Pair[(Int, Bool)]` no longer matched itself (`simd_shuffle.mojo`,
    `pack_struct_pair.mojo`).
  - The elaborator retypes each closed list by `kgen.type` as it closes an
    application (`InstanceTypes::application`), so two sites that typed a list
    differently name one instance.
  - Lever: convert in the one constructor, `lit::application::application`,
    which needs the struct's declared parameters. Then `list::type_list` has
    no caller that knows a trait.
  - Retyping by `kgen.type` in that constructor breaks the check:
    `T._union_case_types` no longer converts to a `KGENParamList[AnyType]`
    (tried while fixing the 2027-01-01 gate).
  - Found while landing R3074 (2026-12-31).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3079 MIR's conditions are `Bool` values, not upstream's
  `!kgen.scalar<bool>`**

  Upstream's `hlcf.if` and `hlcf.if.elifcond.yield` take a `BoolScalar`
  operand, and `ComptimeIfOp::verify` requires `!kgen.scalar<bool>` typed
  conditions. MIR tests the `Bool` struct instead.
  - Probe: every `if` (43,040) and `if.elifcond.yield` (51) in the corpus
    tests a `Bool` register (`dialect_census --regions`).
  - Probe: every symbolic `comptime.if` value (44,977) is a `Bool`-meta
    parameter expression, as is a `comptime.assert` value.
  - The dialect's `is_condition` (`crates/mojito-dialect/src/hlcf/ops.rs`)
    accepts `Bool` and `i1` as a gap the note's §Gaps lists.
  - Lever: lower each condition to its `_mlir_value` before the op, as
    upstream's parser does, then drop the gap from `is_condition`.
  - Probe: every call's raise flag (1,108 edges) is a `Bool` register,
    which `RaiseEdgeInterface` accepts through `is_condition`
    (`dialect_census --calls`).
  - Probe: every `is_run_in_comptime_interpreter` (6,562 in 1,009
    fixtures) yields a `Bool` register, which
    `kgen.is_run_in_comptime_interpreter` accepts through `is_condition`
    where upstream yields a `BoolScalar` (`dialect_census --calls`).
  - Probe: 15,047 compares in 1,081 fixtures yield a `Bool` register,
    50 of them comparing two `Bool`s, which `pop.cmp` accepts as a gap
    where upstream compares `!kgen.scalar<bool>` lanes into one
    (`dialect_census --calls`, R3056).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3080 MIR labels every source loop, where upstream's are
  unlabeled**

  Upstream labels only the loops `inline-parametric` and the elaborator
  make (`inlined_cf_scope`, `param_for_outer`). MIR labels each source
  loop `loop<N>`, which the dialect carries as a gap label.
  - Probe: 533 loops, 561 `break`s, and 543 `continue`s carry a numbered
    label, and none selects a loop other than the nearest
    (`dialect_census --regions`).
  - Lever: `Emitter::loop_op` (`mojito-emit/src/control_flow.rs`) builds its
    op with no label, after checking that the
    handler `break` of a `for` loop's `try` still names its loop.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3081 `lit.error_return` carries no raise flag**

  Upstream's `emitRaise` builds `lit.error_return %true`, and `LowerLIT`
  makes it `hlcf.return %true`. Mojito leaves the flag implicit, so its
  `lit.error_return` takes no operand.
  - Probe: 657 `error_return`s in 210 fixtures, all in raising bodies
    (`dialect_census --regions`).
  - Lever: give the op upstream's operand, as a call's raise edge
    carries its flag result.
  - Probe: the splice (`inlining_utils::inline_region`) places a call's
    error region at each raise of the inlined body, and later lifts each
    such raise out of every nested `inlined_cf_scope`
    (`lift_scoped_raises`) when an outer splice breaks its scope with a
    flag, where upstream's
    `handleReturn` breaks a raise like any return.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3083 MIR's trait requirement keeps no raising contract and no
  default body**

  Upstream's requirement is a `lit.fn` whose signature carries `throws`
  and whose `defaultedTraitFn` marks the body a default provides. MIR's
  `TraitRequirement` holds neither, so the dialect's `lit.fn` signs every
  requirement as not raising and none as defaulted.
  - Probe: 6 raising requirements in 6 fixtures, such as
    `assets/ok/bound_operator_requirement_call.mojo` (a source scan of
    trait bodies).
  - Probe: `def get(ref self) -> ref[self] Self: ...` in a trait is signed
    as returning `Self` by value, with no `refresult`, where a declaration
    types such a result `!lit.ref` under the effect
    (`DeclarationEffect::ref_result`).
  - Probe: about 48 defaulted requirements in 23 fixtures, such as
    `assets/ok/trait_default_parameter_defaults.mojo`, whose default is a
    separate member function.
  - Lever: give `TraitRequirement` the raising contract and its default's
    member symbol, then set the `lit.fn`'s effects and `defaultedTraitFn`
    in `crates/mojito-dialect/src/lit/traits.rs`.
  - Found while landing R3078 (2026-12-11).
  - Probe: the requirement's arity rides beside its signature as the
    `mojito.trait_fn` gap (`docs/notes/hlcf-dialect.md` §Gaps), where
    upstream counts the `lit.fn`'s inputs.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3179 A function's memory-only result returns as a value, where
  upstream passes a result slot**

  Upstream passes a memory-only result, and any raising function's
  result, through a trailing `byref_result` input named `__result__` or
  by the `out` argument (`Signatures.cpp:2741-2790`). MIR's `-> String`,
  a named `out r`, and a raising `-> T` return the value, so only an
  initializer passes its result in memory (R3084): its declaration's
  `byref_result`, the trailing slot its call's `result` addresses.
  - Probe: a named `out r` of a function is a body-local slot returned
    by value, and its declaration has no argument for it.
  - Lever: set `FunctionDeclaration::byref_result` on these declarations
    as `member_functions` sets it on an initializer, and have
    `lower-memory` lower the callee's `return v` into an initialization
    of its result entry.
  - Found landing R3084 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3180 A witness or indirect call of an initializer returns its
  result as a value, and the backends invent its storage**

  R3084 passes a result slot on a direct `call` only. Every other way to
  run an initializer still binds `out self` to storage the VM or Pliron
  allocates itself, where upstream's call passes the caller's slot.
  - Probe: `call.param` of an `__init__` witness (a type parameter's
    construction, `T(...)`), with `mojito.call_param`'s `receiver` flag
    saying whether operand 0 is the receiver
    (`docs/notes/hlcf-dialect.md` §Gaps).
  - Probe: `call.indirect` of an initializer value.
  - Probe: `value.copy` and `variant.make` naming a constructor (the VM's
    `constructor_call`, `crates/mojito-vm/src/machine/load.rs`), and the
    native lowering's fresh storage for a call that passes no `result`
    slot (`entry_alloca` in
    `crates/mojito-pliron/src/kgen_to_llvm/lower_kgen_to_llvm/calls.rs`).
  - Probe: compile-time evaluation refuses an argument bound to a
    `byref_result` (`crates/mojito-vm/src/machine/comptime.rs`).
  - Lever: give `call.param` and `call.indirect` the `result` operand, and pass
    it from `lower_arg_conventions::pass_result_slot` as a direct call's.
  - Found landing R3084 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3085 A `kgen.call`'s operands are not checked against its callee's
  instantiated signature**

  Upstream's call verifier requires each operand and result to have the
  type of the callee's function type once its parameters are bound.
  `kgen.call` types its callee by the declared generator, over unbound
  binders, so the dialects' verifiers (`kgen/call/verify.rs`, and
  `hlcf.return`'s) compare by `types_compatible`, which accepts any type
  beside one that names a type parameter.
  - Probe: 69,757 `call`s in 1,860 fixtures pass operands unlike their
    callee's declared inputs, and 10,703 in 1,433 define a result unlike
    its declared result; 7,680 match (`dialect_census --calls`,
    2026-12-14).
  - Lever: type `FuncSymbolAttr` by the generator applied to the call's
    compile-time arguments, then compare operands and results by identity
    in `CallOp`'s verifier (`crates/mojito-dialect/src/kgen/call.rs`).
  - Probe: pass a `Reg` as the `other: Self` argument of the `join` call in
    `tests/dialect_verifier/kgen/call_param.mlir`: it verifies.
  - Probe: `types_compatible` ignores origins, a function type's argument
    names, and its environment, where upstream converts such a function
    value explicitly.
  - Probe: a bare `hlcf.return` is accepted where the function returns
    `!kgen.none`, whose value upstream returns.
  - Found while landing R3052 (2026-12-11).
  - Probe: `mojito.call`'s `param_args` (each compile-time argument by
    the declaration it binds) and `receiver` (the spelled receiver of a
    static call on a generic struct) are what such a typed callee holds
    (`docs/notes/hlcf-dialect.md` §Gaps).
  - Probe: a concrete `kgen.call` is typed by its callee's source
    declaration too, so `verify_symbol_uses` checks it against the callee
    `kgen.func`'s `mojito_declaration`, not its concrete signature (R3203).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3537 No verifier checks that a call raises exactly when its callee
  does**

  Upstream's `verifyCallOp` compares the count of a call's operands with its
  callee's signature, whose `__error__` input a raising callee has, so a call
  that passes an error slot to a callee that does not raise is refused. The
  dialects' verifier (`Call::verify_declared`, `kgen/call/verify.rs`) checks
  the slot's type alone, and checks the count for a function value only.
  - Probe: refuse a call whose slot and `declaration.raises` disagree and
    run the raising fixtures. The sites below are what a debug census of 224
    programs found (2026-12-24).
  - Probe: a `kgen.call_param` of `__next__`, `__iadd__`, `__mul__`,
    `__int__`, `__float__`, or `__len__` raises where its witness is signed
    as not raising (13,952 reports). R3083 records the contract.
  - Probe: a `kgen.call` of `Ones.__next__`, `Loose.__iadd__`, a lambda, or a
    closure's `__call__` keeps its flag where the callee does not raise and
    answers a bound that does (22 reports).
  - Probe: `apply` and `Box.__init__`
    (`assets/ok/callable_error_type_inference.mojo`) are called without a
    flag where `raises E` binds `E` to `Never`, and the signature still
    raises (50 reports).
  - Lever: drop the flag, its slot, and its error region where the
    elaborator resolves a witness to a callee that does not raise.
  - Found while landing R3517 (2026-12-24).
  - Depends on R3083.
  - Model: Opus, Not Planned.

- [ ] **R3528 A load, a store, a binding, and a field step compare types
  loosely, where upstream's are equal**

  The verifiers of the ops over a place (`mojito/slot/verify.rs`) compare by
  `types_compatible`, which ignores origins and accepts any type beside one
  that names a type parameter. Upstream's `lit.ref.load`, `lit.ref.store`,
  and `RefStructGEROp::verifySymbolUses` require the same type, and its
  emitter casts an origin explicitly.
  - Probe: compare by `==` instead and run the corpus. A field step differs
    from its rebound declared type in origins alone (5,454 reports over the
    fixtures, 2026-12-24).
  - Probe: a load differs from its place in 125 reports, by an origin or by
    `origin@370` beside `ImmOrigin(origin@370)`.
  - Probe: a `mojito.var_store` differs from its value or its slot in 72,
    and a `mojito.var_use` from its slot in 13, the same way.
  - Probe: a store through a reference, and a `mojito.ref_make` of a place,
    differ in 7.
  - Probe: `mojito.pointer_convert`'s two elements differ in a nested
    reference's mutability in 6,176.
  - Lever: rebind a field's type at its base's arguments when the emitter
    writes the step, and emit upstream's cast where an origin is weakened.
  - The same gap at a call is R3085's.
  - Found while landing R3523 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3529 A slot's `lit.var_decl` stands at the function's head, not at its
  statement**

  Upstream's `emitVarDecl` creates it in the region of the statement that
  declares the variable. Mojito makes each slot at its statement since R3874,
  but puts the op at the head of the body's entry block.
  - Symptom: a variable a `comptime for` body declares may have a type that
    names the loop's binder, which is not in scope at the head.
    `verify-parameters` therefore lets a slot's type name any loop binder of
    its function (`is_slot`, `transforms/verify_parameters.rs`), so a slot that
    names one wrongly is accepted.
  - Lever: emit the `lit.var_decl` where the declaration stands, then delete
    `is_slot`.
  - Sites that assume a declaration stands at the entry block's head:
    - `VarDeclOp::verify` (rule VA3, `lit/var.rs`), `slot_values`
      (`export.rs`), and `declare_slots` and `VarDeclareOp` (`mojito/slot.rs`).
    - `body_slots` (`mojito/slot/verify.rs`).
    - In `transforms/check_lifetimes`: `values.rs`, `abandoned.rs`,
      `copy_destroys.rs`, `constructor_calls.rs`, `destructor_calls.rs`,
      `destructors/splice.rs`, and `facts.rs`.
    - `place_slots` (`lower_lit_types.rs`), and the emitter's `new_slot`
      (`emitter.rs`) and `defer_after` (`calls.rs`).
  - Probe: `tests/dialect_passes/verify-parameters/loop_binder_in_loop.mojo`
    declares `var b = Box[i]()` in such a loop.
  - Found while landing R3524 (2026-12-24).
  - Depends on R3874 (W9.7a).
  - Model: Opus, Planned.

- [ ] **R3530 `verify-parameters` propagates no trivial parameter**

  Upstream runs the pass with `simplifyParameters` after each
  `InlineParametric`: `propagateTrivialParameters` (`VerifyParameters.cpp`)
  replaces each parameter bound to a constant by the constant.
  - It also drops a `kgen.rebind` whose two types became equal, and names a
    call's callee directly once its arguments are bound.
  - `transforms/verify_parameters.rs` verifies and changes nothing.
  - Measure what is left for it first: count the parameters, rebinds, and
    calls it would rewrite over the corpus.
  - Found while landing R3524 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3531 An inflated function's type names parameters it does not
  declare**

  The struct a function value inflates to (`$inflated$…`) names the
  parameters of the declaration its function is nested in, where upstream's
  declares each one it names.
  - `verify-parameters` skips these structs (`is_inflated_function_name`,
    `transforms/verify_parameters.rs`). Delete the skip.
  - Probe: with the skip gone, the standard library is refused: "its
    parameters: invalid use of parameter with no declaration `Ts` of
    `Tuple`".
  - Lever: declare each enclosing parameter the type names as its own, as
    `mojito_emit::storage_binders` does for a closure's storage.
  - Found while landing R3524 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3532 `Tuple`, `TString`, and `Variant` hold one argument per element
  of their pack, where upstream's hold the pack's one list**

  `binds_pack_elementwise` (`mojito-dialect/src/library_names.rs`) names the
  three. Any other struct with a pack holds its list as one argument, as
  upstream's `!lit.struct` does.
  - `verify-parameters` cannot count the arguments of the three
    (`misplaced_argument`, `transforms/verify_parameters.rs`), so one with an
    argument too many is accepted.
  - Lever: make `binds_pack_elementwise` answer no for one of them at a time,
    and fix each reader of its arguments. Its printed name stays
    `Variant[Int, String]`.
  - Found while landing R3524 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3533 A trait's declaration outlives `lower-lit`**

  Upstream's `LowerLIT` erases each `lit.trait_decl` once it has lowered its
  defaulted members (`lowerTraitDecl`). Mojito keeps every one through the
  elaborator.
  - Symptom: `eliminate-dead-symbols` has to keep each struct a requirement
    names, though nothing calls it (`Symbols::live`,
    `transforms/generator_liveness.rs`).
  - Readers: a witness call's requirement
    (`KgenModule::call_requirement`) and the elaborator's conformance
    lookups. Each is to find what it needs in the struct's witness table.
  - Probe: `tests/dialect_passes/eliminate-dead-symbols/trait_requirement_struct.mojo`
    keeps `Box`.
  - Found while landing R3524 (2026-12-24).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3327 A call through a compile-time function value is an
  indirect call both elaborators devirtualize, where upstream emits a
  direct call**

  Upstream emits a call whose callee is a compile-time value as that
  callee's `kgen.call` (`UncheckedCallEmission.cpp:2038`), which
  `processCallOp` concretizes (`Elaborator.cpp:913`). It emits
  `CallIndirectOp` only for a dynamic callee (`:2077`).
  - MIR spells both calls as `call.indirect` over a `const` or
    `closure.make` register. `mono`'s `rewrite_blocks` and the
    elaborator's `process_call_indirect` turn the first into a direct
    call, by `Specializer::bind_known_callee`
    (`crates/mojito-native/src/native/mono/indirect.rs`).
  - Probe: 15,231 devirtualized calls in 1,965 fixtures, 14,940 of them
    `print`'s `process_digits` through `get_digit_value` (W1.24b's
    census, `docs/pliron-backend-pivot-plan.md`).
  - Probe: `mojito emit-mir assets/ok/instance_method_value.mojo` shows
    `call.indirect` through `const` registers naming `S.get` and
    `S.take`.
  - Probe: at `-O0` a bracketed generic `lambda`'s callee is stored in a
    `pop.stack_allocation` of a `!kgen.generator` and loaded back before
    its `kgen.call_indirect`
    (`MOJITO_PRE_ELABORATION=0 cargo run -- emit-dialect
    assets/ok/lambda_generic_comptime.mojo`); upstream never spills a
    compile-time callee.
  - Lever: lower a call through a compile-time callee as `call` with the
    callee as its attribute, then delete `bind_known_callee` and
    `erase_folded_generic_callees` from both copies, and the elaborator's
    generic-allocation lookup and erasure (`callable_of`,
    `generic_allocation`, and `erase_allocation` in
    `crates/mojito-native/src/native/elaborate/indirect_calls.rs`).
  - Related: R3088 (generic binding on the call), R1947 (closure
    captures), R1431 (promoted nested functions).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3088 An indirect call binds a generic callable's parameters
  itself, where upstream binds them first**

  Upstream applies a generic callable value with `lit.bind_params` and
  calls the bound function, whose type is a generator of no parameters
  (`KGENOps.td:983`). MIR's `call.indirect` takes the generic
  value and its compile-time arguments together, so the dialect's
  `kgen.call_indirect` accepts a `!kgen.generator` callee and carries the
  binding in `mojito.call_indirect`.
  - Probe: 38 `call.indirect`s in 17 fixtures call a generic function's
    value (`dialect_census --calls`).
  - Lever: split the binding into its own instruction, then narrow
    `CallIndirectOp`'s callee to a function with no parameters of its own.
  - Found while landing R3052 (2026-12-11).
  - Probe: `mojito.call_indirect`'s `resolved`, the checker-selected
    `__call__`, rides beside the binding (`docs/notes/hlcf-dialect.md`
    §Gaps).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3720 An inlined indirect call names its callee's contract, not the
  call's**

  `mojito.call_indirect`'s `resolved` is a symbol spelled from the contract's
  types (`__trait_dispatch.__call__$ov$T$Copyable`). `inline-parametric`
  replaces the callee's type and copies the name, so the two disagree.
  Upstream's `kgen.call_indirect` holds no name.
  - Probe: the pin prints `5`. A debug build refuses it after
    `inline-parametric`: "names the target
    `__trait_dispatch.__call__$ov$T$Copyable`, but its callable contract is
    `__trait_dispatch.__call__$ov$Int`". A release build, which does not verify
    after each pass, prints `5`.

    ```mojo
    def ident(x: Int) -> Int:
        return x + 1

    @always_inline
    def app[T: Copyable](f: def(T) thin -> T, x: T) -> T:
        return f(x)

    def main():
        print(app(ident, 4))
    ```

  - Probe: `var g = ident[T]; return g(x)` in an `@always_inline` generic is
    refused alike.
  - The refusal is `verify_call_indirect`'s
    (`mojito-dialect/src/kgen/call/verify.rs`).
  - Lever: hold no name on the op where the callee's type decides it, as
    `mojito_dialect::mangling::contract_target` does.
  - Found while planning R3717 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3721 An inlined generic call substitutes its callee's parameters,
  where upstream declares them in the caller**

  Upstream's `inlineGeneratorCall` renames the callee's parameters and emits a
  `ParamDeclareOp` for each, holding the call's argument. The inlined body
  keeps naming the parameter. Mojito's `inline-parametric` replaces each
  parameter by its argument through the cloned body.
  - The code: `Mojo/lib/Transforms/InlineParametric.cpp`, and
    `transforms/instantiation.rs` here.
  - `kgen` has no `ParamDeclareOp`. Add it, with the elaborator's evaluation of
    one, before the splice emits it.
  - The passes after the splice, and its price (`inline_cost`), read a body whose
    parameters are closed. Record what each reads before changing it.
  - Found while planning R3717 (2026-12-26).
  - Depends on R3549 (W6.12).
  - Model: Opus, Planned.

- [ ] **R3140 An operator or a `def(...)` bound's call through a trait
  bound stays a MIR method form, where upstream calls the requirement's
  witness**

  Upstream emits an operator as the method call it names (`emitBinOpCall`)
  and a callable-bound value's call as its `#__CALL__#` requirement's, so
  through a bound either is a `kgen.call_param` over the requirement's
  `#kgen.get_witness`, as a method call through a bound already is
  (`call.param`). MIR keeps the operator as a `binary` naming a
  `__trait_dispatch.…` symbol, the `mojito.operator_call` gap, and the
  bound call as a `call.method` of `__trait_dispatch.__call__$ov$…`, the
  `mojito.call_method` gap.
  - Probe: `above_chain` in `assets/ok/reflected_comparisons.mojo`
    keeps `binary { op: gt, …, resolved:
    present("__trait_dispatch.__gt__$ov$Int") }` in `mojito emit-mir`.
    The corpus holds 9 such operators in 5 fixtures, and the std package
    none (`dialect_census --calls`).
  - Probe: `assets/ok/generic_struct_initializer_callable_bound.mojo`
    keeps 6 `call.method`s of `__trait_dispatch.__call__$ov$` beside 20
    `call.param`s. The corpus holds 124 in 63 fixtures, every one a
    `__call__`, and the std package's bodies 42.
  - Lever: lower a `binary` resolving to a requirement its operand's
    bound declares as the `call.param` of its witness, the reflected
    operand order kept (`transforms::method_calls::method_call_witness`).
  - Lever: give a `GetWitness` the callable bound's contract as its requirement
    (`Emitter::called_bound_requirement`), emit the bound call as
    `call.param`, and bind it in `verify_call_method` and the dialects'
    `instantiation::fold_witnesses` from that form.
  - Then delete `mojito.operator_call` and its attribute. What
    `mojito.call_method` still holds is R3155's.
  - The elaborator over the dialects binds both forms as `mono` does
    (`native/elaborate/method_calls.rs`), so the fix lands in both copies.
  - Found while landing R3087 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3090 MIR converts a literal at run time, where upstream converts
  the literal type's parameter**

  `literal.materialize` reads an `IntLiteral` or `FloatLiteral` register
  and writes its storage. Upstream's literal types carry their value as a
  parameter, and the conversion is a `kgen.param.constant` of
  `#pop.int_literal_convert` (or its float form) at the storage type, with
  no operand, so the dialect carries the op as the gap
  `mojito.literal_materialize`.
  - Probe: 182 `literal.materialize`s in 58 fixtures
    (`dialect_census --calls`, 2026-12-14).
  - Lever: lower each materialization of a literal whose value the
    literal's type parameter holds to a `const` of the converted
    parameter, and keep the register form only where no parameter holds
    it.
  - Found while landing R3053 (2026-12-11).
  - Probe: the std package's bodies hold 304 more.
  - Probe: with `MOJITO_PRE_ELABORATION=0`, the lowering through the
    dialects refuses 25 of 28 programs tried at
    `mojito.literal_materialize`, which no conversion lowers. The MIR
    lowering compiles the three of them tried (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3091 MIR moves a value into compile-time memory with an
  instruction, where upstream's `#interp.store_to_mem` is an attribute**

  `store_to_mem` takes a register and yields a reference into
  compile-time memory. Upstream's `#interp.store_to_mem<value>` is a
  typed attribute a `kgen.param.constant` carries, so the dialect carries
  the instruction as the gap `mojito.store_to_mem`.
  - Probe: 585 `store_to_mem`s in 181 fixtures (`dialect_census
    --calls`).
  - Lever: when the stored register is a `const`, fold the pair into one
    `const` of the `StoreToMemAttr` of the stored value.
  - Found while landing R3053 (2026-12-11).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3092 MIR's `kgen.source_loc` yields one tuple and carries its
  call sites, where upstream's yields three values and reads a location**

  Upstream's `kgen.source_loc` yields `line` and `col` as `index` and
  `fileName` as `!kgen.string`, and finds the call site `inlineCount`
  frames up its op's `callsite` location chain. MIR's yields one
  `Tuple[index, index, !kgen.string]` register, carries the chain as
  `location` sites (the dialect's `mojito_source_sites`), and types a
  closed inline count `Int`.
  - Probe: 5 `kgen.source_loc`s in
    `assets/ok/reflection_source_location.mojo`, 3 with an `Int`-typed
    parameter inline count (`dialect_census --calls`).
  - Lever: split the result into three registers and type the inline
    count `index`. The sites wait for MIR locations that chain call
    sites.
  - Found while landing R3053 (2026-12-11).
  - Probe: the std package's bodies hold 8 more.
  - Probe: an op's location now carries a plain splice's call-site
    chain, and a `nodebug` splice puts the op at the call, as the
    dialects' splice rewrites the sites
    (`crates/mojito-dialect/src/transforms/inlining_utils.rs`).
  - Probe: a module imported for the lowering gives each `kgen.call` its
    own site (`mojito_call_site`), which the dialects' splice gives a
    `kgen.source_loc` of the callee, where upstream reads the call op's
    location. It is a second stand-in for the chain, and goes with it.
  - Probe: run over the concrete program of
    `assets/ok/reflection_source_location.mojo` the lowering imports, the
    dialects' `automatic-inline` folds the `field.get` of three of its
    `kgen.source_loc`s into constants from the sites the op carries
    (found while landing R3310, 2026-12-17).
  - Probe: the dialects' op counts the frames inlining added in a third
    stand-in, `mojito_inlined_frames`, where upstream's inliner counts the
    op's own `inlineCount` down. MIR's form carries no count, so the import
    takes the chain's length past its first site, a lower bound a `nodebug`
    splice can hide (R3358, 2026-12-20). It goes with the chain.
  - Depends on R1074: the call-site chain is a location's.
  - Model: Opus, Not Planned.

- [ ] **R3166 A `kgen.param_assert` spliced in with its callee carries a
  mark, where upstream reads the splice off its location**

  The dialects' splice (`transforms/inlining_utils.rs`) marks each
  assertion a call graph pass splices in with the gap `mojito_spliced`,
  and the elaborator skips a marked one in a dropped tail
  (`tail_asserts`). A plain splice's op now carries a `callsite` chain,
  but a `nodebug` or `builtin` splice puts its ops at the call, so the
  location says nothing for most of them.
  - Probe: 15,427 of 15,501 corpus assertions are spliced, nearly all
    from `nodebug` `std` callees.
  - First learn how the pin tells a spliced assertion apart. Its LLVM
    output cannot show a `nodebug` frame and it has no MLIR emission
    mode, so probe the behavior the mark decides instead.
  - Found while landing R1074 (2026-12-14).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3093 MIR spells one constant in several `Const` forms, where
  upstream's constant is its attribute alone**

  A closed value can be `Const::Param` of a constant node, a closed
  variant (`Int`, `Bool`, `Str`, …), or `Const::Value`, and a function
  instance can carry a receiver. Upstream's `kgen.param.constant` has one
  attribute, so the dialect records the spelling in `mojito.const_form`.
  - Probe: 5,895 `Const::Param`s of a constant node in 1,166 fixtures,
    and 12 function instances with a receiver in 3 (`dialect_census
    --calls`).
  - Probe: a `fastmathFlags` records its `Const` form the same way, in
    `mojito_fastmath_form` (23 in the corpus, R3056).
  - A scalar constant records no form since R3848 and R3849. A literal's, a
    string's, a `DType`'s, and a function symbol's still do.
  - Probe: a literal whose form is recorded does not fold, where upstream folds
    any constant. `Constant::folded` (`kgen/constant.rs`) is the one place
    that asks (R3543).
  - Lever: normalize each constant to its value's one spelling where
    lowering builds it, then drop `mojito.const_form`.
  - Found while landing R3053 (2026-12-11).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3716 An op does not fold over a lone `index` constant, where
  upstream's does**

  `ParamKey::is_folded` (`kgen/param/value.rs`) refuses an `index`
  constant, though it takes one inside a struct or an array. Upstream's
  `fold` reads any attribute.
  - Probe: with the refusal removed, 120 of 121 sampled fixtures print the same
    `emit-dialect` module. `simd_dtype_alias.mojo` has two equal `index`
    constants made one.
  - Lever: remove the refusal, then update the goldens that change.
  - Done when `ParamKey::is_folded` has no case for `index`.
  - Found while landing R3543 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3094 A concrete body keeps an inlined callee's origin parameters
  in its slots' types**

  `main` of `benchmarks/compile/hello.mojo` allocates `%r18` as
  `!kgen.pointer<StringSpan[False, origin_param(2), origin_param(2)]>`
  and stores a `StringSpan` of the static origin into it. `main` has no
  origin parameter, and the allocation has no location, so a callee's
  binder survived into the caller.
  - Upstream's `LowerLIT` lowers both types to one `!kgen.struct`, so
    its `pop.store` and `pop.load` compare element types by identity.
    The dialect compares them as MIR's `verify::accessible_as` does
    (`crates/mojito-dialect/src/pop/memory.rs`).
  - Probe: 25,734 `pop.store`s in 2,081 fixtures and 1,150 `pop.load`s
    in 229 access an element unlike their value's Pliron type
    (`dialect_census --calls`, "alike as LowerLIT lowers them"). Every
    sampled difference is an origin argument.
  - Probe: 1 copy and 21 moves in 10 fixtures copy or move into a
    register whose type holds an origin binder the source's does not: a
    `StringSpan` of `Local(379)` into one of `Binder(5)`, and
    `VariadicPack`s of an untracked origin into ones of the callee's
    collector origin
    (`assets/ok/tstring_template_served.mojo`). Since R3115 they are
    calls of the constructor (or the value) into the same registers.
  - Lever: find the pass that types these allocations (a splice in
    `crates/mojito-dialect/src/transforms/inlining_utils.rs`, or a
    temporary it synthesizes), and
    substitute the call's origin arguments into their types.
  - Found while landing R3054 (2026-12-11).
  - Probe: in the concrete program, an `hlcf.yield` or
    `hlcf.match_complete` passes a `Pointer` whose origin is projected
    twice (`Interior<Interior<Binder(1), "bytes">, "bytes">`) where its
    region yields `Interior<Binder(2), "bytes">`: `os_path_functions.mojo`
    and `match_sequence_star_sequence_pattern.mojo` (`"element"` there).
    The double projection is absent before the elaborator. The edge
    erases origins, so no check shows it (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3095 MIR reads and converts a `Pointer` as an address, where
  upstream's `Pointer` is a struct over one `!kgen.pointer` field**

  Upstream's `Pointer` methods reach the address with
  `kgen.struct.extract` of `_mlir_value` and build a `Pointer` with
  `kgen.struct.create`. MIR's `pointer.convert` converts between a
  `Pointer` and a `!kgen.pointer` directly, and `pop.load` reads through
  a `Pointer`, so the dialect carries the conversions as
  `mojito.converted_pointer` and lets `pop.load` take a `Pointer`.
  - Probe: 21,328 `pointer.convert`s from a `Pointer` to a
    `!kgen.pointer` in 1,548 fixtures, and 20,274 back in 1,502
    (`dialect_census --calls`).
  - Probe: 155 `pop.load`s through a `Pointer` in 46 fixtures.
  - Probe: `Pointer.unsafe_bitcast`'s package body bitcasts one `Pointer`
    to another, which `pop.pointer_bitcast` accepts as a gap. No
    fixture's own body holds one.
  - Probe: 25,455 `pop.string.address`es in 2,081 fixtures yield a
    `Pointer` of `UInt8`, which `pop.string_address` accepts as a gap
    where upstream yields a `!kgen.pointer` of `si8` (R3056).
  - Lever: lower each conversion to or from a `Pointer` as R3055's
    `kgen.struct.extract` or `kgen.struct.create` of its one field, and
    load through the extracted address.
  - Found while landing R3054 (2026-12-11).
  - Depends on R3055.
  - Model: Opus, Not Planned.

- [ ] **R3096 Concrete MIR keeps `!lit.ref` registers and nominal struct
  types, where upstream's `LowerLIT` lowers them to `!kgen.pointer` and
  `!kgen.struct`**

  After `LowerLIT` a reference is the `!kgen.pointer` it holds, and a
  struct is its fields' `!kgen.struct`. MIR's lowered bodies keep both
  LIT types and compare them as `LowerLIT` would make them
  (`types::lit_lowered_type`).
  - Probe: 115,786 `pointer.convert`s from a `!kgen.pointer` to a
    `!lit.ref` in 2,083 fixtures, and 65 from a reference to a pointer of
    another element type in 28, all `mojito.converted_pointer`
    (`dialect_census --calls`).
  - Probe: 1,165 `pop.load`s in 477 fixtures and 7,143 `pop.store`s in
    1,167 access through a `!lit.ref`, which upstream's ops do not take.
  - Probe: 58,978 `kgen.struct.gep`s in 1,758 fixtures address a field
    of a nominal `!lit.struct`, whose fields upstream's verifier reads
    off the lowered `!kgen.struct`.
  - Probe: 138,540 `field.get`s in 2,082 fixtures read a nominal
    `!lit.struct`'s field by name, the `mojito.field_get` gap, where
    upstream's `kgen.struct.extract` reads the lowered `!kgen.struct` at
    the field's index (`dialect_census --calls`, R3055).
  - Probe: 225,929 `struct.create`s in 2,082 fixtures build a nominal
    `!lit.struct`, and 13,431 `struct.create`s, 11 `kgen.struct.concat`s,
    and 91 `struct.extract`s build or read a `!lit.ref_pack`, where
    upstream's struct ops take the lowered `!kgen.struct`.
  - Probe: the pin's `Atomic.store` stores a `Scalar`'s `_mlir_value`
    through a `!kgen.pointer` to the `Scalar`, which `LowerLIT` flattens
    to that storage (`assets/ok/atomic_scalar_ops.mojo`). MIR's `atomic`
    and the dialect's atomic ops admit it by the element's storage
    (`verify::atomic_holds`, `pop::memory::atomically_held`), a relation
    the lowered types make identity.
  - Probe: a control-flow edge compares its types once their origins are
    erased (`hlcf::interfaces::alike_along_edge`), as upstream compares
    its lowered types. It still tells a reference's mutability apart, and
    a `!lit.ref` from a `!kgen.pointer`, which upstream's lowered types do
    not, since MIR's edge check (`types_compatible`) does too.
  - Lever: give `lower-memory` a type-lowering step that retypes each
    reference register as its pointer and each struct as its fields'
    storage, as `LowerLIT`'s type converter does. This likely needs a
    plan before a session takes it.
  - Found while landing R3054 (2026-12-11).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3364 A reference made of a place crosses as the `mojito.ref_make`
  gap, since MIR's slots carry no origin**

  Upstream's `lit.var.decl` is typed by the variable's own origin
  (`!lit.ref<T, mut *"x`">`), and a reference to a place is that
  reference, its `lit.ref.immut`, or its `lit.ref.upcast` to a wider
  origin. MIR's slot has no origin, so the dialects type every slot
  `!lit.ref<T, untracked mut>` (`mojito::slot::slot_type`), and the
  reference `ref.make` yields carries the checker's type instead, which
  differs from it in mutability, origin, or both.
  - Probe: the pre-drop MIR of every 5th `assets/ok` fixture holds 16,172
    `ref.make`s: 13,325 make an immutable untracked reference (upstream's
    `lit.ref.immut`), 2,071 a mutable untracked one (the slot's own
    reference), and 776 one with a place, parameter, or binder origin or
    mutability (`lit.ref.upcast`, or both).
  - Lever: type each slot by its owner's origin and mutability, as
    upstream's `lit.var.decl` is, then cross `ref.make` as the place's
    reference, `lit.ref.immut`, or `lit.ref.upcast`, and delete
    `mojito.ref_make` (`crates/mojito-dialect/src/mojito/slot.rs`).
  - Found while landing R3265 (2026-12-20).
  - Depends on R3275.
  - Model: Opus, Not Planned.

- [ ] **R3097 MIR's `not` is a built-in unary over `Bool`, where upstream
  calls `Bool.__invert__`**

  Upstream's `not x` calls `Bool.__invert__`, whose body is `pop.simd.xor`
  of the value's lanes with `true`. MIR's `unary not` negates a `Bool`
  register directly, so the dialect carries it as the `mojito.not` gap.
  - Probe: 6,837 `unary not`s in 1,035 fixtures, every one over a `Bool`
    (`dialect_census --calls`).
  - Lever: lower `not` as the call of `Bool.__invert__`, or once R3079
    lowers conditions to their lanes, as `pop.simd.xor` with `true`, then
    drop `mojito.not`.
  - Found while landing R3056 (2026-12-11).
  - Depends on R3079.
  - Model: Opus, Not Planned.

- [ ] **R3368 MIR keeps a scalar's truthiness test as `scalar.cast` until
  `lower-lit`, where upstream inlines `__bool__` as it emits the call**

  Upstream's IR generation calls the operand's `@always_inline("builtin")`
  `__bool__` and inlines its body on the spot, so ownership and `LowerLIT`
  see only that body. The emitter emits `scalar.cast` to `Bool`
  (`Emitter::scalar_truth`), `lower-lit` writes the body
  (`lower_lit_ops::lower_truth_tests`, by `truth_lowering`), and the
  dialects carry it as the
  `mojito.scalar_truth` gap.
  - Probe: `assets/ok/numeric_truthiness_condition.mojo`'s `main`,
    `and_or_value_operands.mojo`'s `main`, and
    `comptime_condition_bool_conversion.mojo`'s `$comptime$floats$c0`
    (`Compiler::mir`).
  - Lever: have `Emitter::scalar_truth` emit the body `truth_lowering`
    names for the operand's type, then drop `scalar.cast`, its `lower-lit` step,
    and `mojito.scalar_truth`.
  - A literal of a symbolic value, whose `IntLiteral.__bool__` is a
    `#pop<int_literal_cmp>` expression MIR has no form for, is the one
    shape with no body. If no fixture or library body spells it, the
    checker rejects it (`docs/non-goals.md`).
  - Found while landing R3365 (2026-12-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3098 MIR's `comptime assert` message is a source string or a
  string parameter, where upstream's is a `!kgen.string`**

  Upstream's `kgen.param.assert` takes an `AttrOfType<KGEN_StringType>`
  message, a parameter message passing through `_get_kgen_string`. MIR
  keeps `Const::Str`, a `StaticString` or `String` parameter, or no
  message at all, so `kgen.param_assert` accepts these as gaps
  (`is_message`, `crates/mojito-dialect/src/kgen/comptime.rs`).
  - Probe: 15,968 messages are `Const::Str`, which the dialect types
    `!kgen.string` over a `StringLiteral` value rather than a
    `#kgen.string` (`dialect_census --calls`, R3060).
  - Probe: 23 message parameters are typed `StaticString`
    (`assets/ok/comptime_assert_static_string_message.mojo`) or `String`
    (`assets/ok/comptime_assert_judged_per_instance.mojo`).
  - Probe: 29 assertions carry no message, which
    upstream's op requires.
  - Lever: find the pin's message for a message-less `comptime assert`
    (its `--emit mlir`), then lower every message to its `!kgen.string`
    where the assertion is built, and drop the gaps from `is_message`.
  - Found while landing R3060 (2026-12-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3123 A copy, move, or death of a value whose type only an
  instance decides stays a MIR instruction, where upstream calls the
  bound's witness**

  Drop elaboration calls every member a copy, move, or death names, and
  makes one that runs no code in any instance the value (R3115). What
  stays is a `value.copy`, `value.move`, or `drop.reg` naming no member,
  of a type parameter's value (`T`, `Ts[i]`, an associated type) or of a
  type an application decides, which the elaborator names and calls per
  instance. Upstream calls `Copyable.__copyinit__`,
  `Movable.__moveinit__`, or `Deinitable.__deinit__` through the bound's
  witness (`kgen.call_param` over `#kgen.get_witness`). The dialect
  carries them as `mojito.value_copy`, `mojito.value_move`, and
  `mojito.drop_reg` (`docs/notes/hlcf-dialect.md`, §Lifecycle).
  - Probe: 278 `value.copy`s in 149 fixtures, 398 `value.move`s in 199,
    and 9 `drop.reg`s in 8, in the own bodies of `assets/ok` and
    `benchmarks/compile`, as the elaborator reads them.
  - Probe: 103 of the moves are of a type an application decides
    (`type_sequence[Bool, Int]` in
    `assets/ok/always_inline_nodebug_collectors.mojo`), and 3 of a
    conditional type (`Int if 0 < n else Float64`).
  - Probe: the std package's bodies hold 14 such copies, 85 moves, and
    18 drops.
  - Lever: emit the witness call, as R3087 does for a method call through
    a bound, and delete the three gap ops.
  - Probe: the clean cases of the three ops are under
    `tests/dialect_verifier/mojito/`; the unnamed `drop.reg` is
    `A.__init__`'s `T` in `assets/ok/mlir_pop_array_generic_element.mojo`.
    Deleting the gap ops deletes the cases.
  - Lever: `Deinitable.__deinit__`'s requirement
    (`TraitDeclaration::deinitializer`), its witness call
    (`lower_lit_ops::destroy_witness_call`), and its fold
    (`lifecycle_calls::lower_destroy`) exist since R3118, so a `drop.reg`'s
    witness reuses them.
  - Found landing R3115 (2026-12-13).
  - Depends on R3087.
  - Model: Opus, Not Planned.
- [ ] **R3124 A copy of compiler-private tuple or `Variant` storage whose
  copy runs code stays a `value.copy`, where upstream calls the storage's
  copy initializer**

  Upstream copies `Tuple`'s storage through its synthesized
  `__copyinit__` and `Variant`'s through
  `_DefaultVariantStorage.__init__(copy=)`. MIR keeps an unnamed
  `value.copy` of the storage. The elaborator expands only a `Variant`
  storage copy (`transforms::storage_parts::copy_storage`), so a tuple storage copy of
  elements whose copy runs code reaches the VM as a bit copy.
  - Probe: 24 `value.copy`s in 20 fixtures' own bodies (3 of concrete
    tuple storage, 1 of concrete `Variant` storage, 19 of symbolic tuple
    storage, 1 of symbolic `Variant` storage), and 10 in the std
    package's bodies.
  - Lever: write a tuple storage copy as the element copies, as
    `copy_storage` writes a `Variant`'s, or call the storage's
    copy initializer where the type has one.
  - Found landing R3115 (2026-12-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3142 MIR fuses a consuming load and its destroy into
  `pointer.destroy`, where upstream's discard of
  `__get_address_as_owned_value(k)` is a `lit.load.consume` whose value
  destructor insertion destroys**

  `lower-lit` no longer leaves a `pointer.destroy` in a lowered body
  (R3118), but the emitter still emits one.
  - Probe: `rg "PointerDestroyOp::new" crates` finds the three producers: the
    discard of `__get_address_as_owned_value`, an assignment through a
    handle, and a parametric slot's drop.
  - Probe: the elaborator mints an index constant before each destroy
    witness call (`lifecycle_calls::fold_destroy_witness`), which nothing
    reads (`List$mono$TInt.__deinit__`). The second lever erases it, as
    upstream's `concretizeCallee` folds the witness straight into the call.
  - Probe: the dialects' `inline-parametric` mints the same dead index
    before each closed destroy witness call of an instance, and only its
    own sweep keeps the indexes that run minted, as MIR's destroy reads
    its index until the splice's lifecycles are lowered
    (`lifecycle_calls::is_destroy_index` and
    `forward_view::Body::destroy_indexes`); the lever deletes both.
  - Lever: lower the discard as `pointer.take` into a discarded owned
    register, which drop elaboration ends with a `drop.reg`.
  - Lever: write the other producers as the destructor's call or the
    `Deinitable` witness directly, fold the witness to the member's call,
    and delete `mojito.pointer_destroy` and its reader arms.
  - Found landing R3118 (2026-12-14).
  - Depends on R3123.
  - Model: Opus, Not Planned.

- [ ] **R3324 An initializer's witness is folded before the elaborator's
  walk into a scalar's zero or a value copy, where upstream concretizes it
  into the member's call where `processCallOp` reaches it**

  The elaborator folds `T()`, `Ts[i]()`, and `T(copy=x)` by the
  specializer's rules, which number the read of an addressed `copy=`
  source past the template's registers, so the fold runs before the walk.
  - Probe: `Specializer::initializer_construction` (`mono/seam.rs`, over
    `mojito_dialect::construction::initializer_construction`) is called from
    `elaborate/initializers.rs` (`fold_initializers`,
    `fold_clone_initializers`), at template time and per clone.
  - Probe: `CallParamOp::concretizeCallee` (`KGENOps.cpp:769`) makes the
    `kgen.call` of the witness's member, a scalar's `__init__` and a
    fieldwise struct's copy initializer included, where `processCallOp`
    (`Elaborator.cpp:913`) reaches the op.
  - Lever: since R3257 deleted `mono`'s work on bodies, no oracle holds
    the elaborator to `mono`'s text. Concretize the call where the walk
    reaches it, and write scalars' zeros and fieldwise copies as their
    members' calls.
  - Found landing R3322 (2026-12-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3325 The elaborator expands a pack concatenation, an indirect
  pack load, and an LLVM intrinsic's pack operand per instance, where
  upstream expands them after elaboration**

  The dialects' `transforms::pack_spreads` rewrites `kgen.struct_concat`,
  `kgen.struct_load_indirect`, and a spread `pop.call_llvm_intrinsic` as
  each instance is built, before its rebinds.
  - Probe: `elaborate/spreads.rs`'s `Instantiation::expand_pack_spreads`
    runs from `instantiate`, by `pack_spreads::spread_expansion` and
    `pack_spreads::concat_operand_elements`.
  - Probe: upstream expands the first two in `LowerCallingConventions`
    (`LowerCallingConventions.cpp:247-272`), a post-elaboration pass
    (`Pipeline.cpp:184`), and the third in `LowerPOPToLLVM`
    (`LowerPOPToLLVM.cpp:1907`, `getCallLikeOperands` over
    `expandPackOperandIdx`).
  - Lever: since R3257 deleted `mono`'s work on bodies, no oracle holds
    the elaborator to `mono`'s text. Run the concat and load
    rewrites as a `lower-calling-conventions` pass after
    `lower-arg-conventions`, and move the operand splice into the native
    lowering.
  - Found landing R3247 (2026-12-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3144 A stack allocation made after `lower-lit` marks no
  lifetime**

  `lower-lit` brackets each value a variable's allocation holds with
  `pop.stack_alloc.lifetime.start` and `.end` (R3119), but the
  allocations other code makes after it carry no markers, or a start
  alone, where upstream's `CheckLifetimes` ends each temporary it
  declares.
  - Probe: `lifecycle_calls::spill_deinit_receiver`
    (`crates/mojito-dialect/src/transforms/lifecycle_calls.rs`), the
    elaborator's spill of a `deinit` receiver, starts a lifetime and never
    ends it.
  - Probe: the callee half of the dialects' `lower-arg-conventions`
    (`EntryRebinding::Store` in
    `crates/mojito-dialect/src/transforms/lower_arg_conventions.rs`)
    stores an entry argument whose type lowers to its pointer's element
    into an allocation with no marker.
  - Lever: end each spill after the call that consumes it, as that pass's
    caller half ends an owned operand's temporary, and start the entry
    rebind's.
  - Found landing R3119 (2026-12-14).
  - Off the dialect path: landing it closes no `mojito.*` gap
    (`docs/notes/hlcf-dialect.md` §Gaps), so a run closing gaps leaves it
    out.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3455 A value's register rides in its given name, where MLIR's
  value names are cosmetic**

  The import names each value `r<N>`, and `value_register`
  (`crates/mojito-dialect/src/export.rs`) reads the register back from that
  name for the passes, `check_lifetimes`, the elaborator, the VM's loader,
  and the export (65 callers in 31 files).
  - So an artifact is printed with its given names kept
    (`docs/artifact-format.md`), and text with them erased does not read
    back.
  - Probe: `emit-mir` of `assets/ok/hello_world.mojo` printed with
    `print::canonical_text`, then parsed and exported, refuses with "a
    value is named after its register".
  - Probe: attributes name registers by number (`PayloadErrorSlot::Some`,
    in `mojito.try_error_slots` and `mojito.body`'s `error_slot`), the
    half R3148 owns.
  - Done when an artifact prints with its given names erased and runs
    alike.
  - Depends on R3148.
  - Model: Opus, Planned.

- [ ] **R3148 A raising MIR body allocates its own error slot, where
  upstream's callee writes the caller's `byref_error` argument**

  `lower-lit` (`transforms/lower_lit_types.rs`) allocates a raising body's
  error slot, and the VM copies the error out at `error.return`
  (`crates/mojito-vm/src/vm/machine/load.rs`, `machine/mod.rs`), where
  upstream synthesizes a trailing `ByRefError` argument
  (`Signatures.cpp:2717`) that the callee writes into.
  - What it changes: an entry register for the slot, every raising
    call's operands, the VM call frame, Pliron's call lowering,
    `docs/native-abi.md`, and the dialects' splice
    (`crates/mojito-dialect/src/transforms/inlining_utils.rs`), which
    already maps the callee's slot to the caller's edge slot.
  - Probe: `recover` in `assets/ok/mut_parameter_transfer_refilled.mojo`
    names error slot %r16, which nothing defines once its allocation is
    erased, as do `expanduser`, `_split_extension`, and `Path.devnull` in
    `std`; an argument cannot dangle.
  - This needs its own plan, which splits it into sessions.
  - Found landing R3121 (2026-12-14).
  - Probe: a `try`'s handlers name their error slots by register, the
    `mojito.try_error_slots` gap on `lit.try` (791 in 325 fixtures,
    `dialect_census --regions`), where upstream's raise path names the
    handler's `__try_error__` declaration.
  - Probe: `mojito.body`'s `error_slot` is the body's own slot register,
    which this replaces with the argument.
  - Probe: the `__error__` input is typed by the error itself
    (`lit.struct<"Error">`), where upstream's is `!lit.ref<E, mut *[0,k]>`
    over an implicit origin (R3168), so a signature's count of its implicit
    origins (`FnOriginMetadata::implicit_origins`) leaves it out. A keyword
    collector and a `byref_result` have none here either.
  - Probe: a concrete `kgen.func`'s signature drops its declaration's
    `byref_error` convention, since the body keeps its own slot
    (`kgen::ops::concrete_signature`).
  - Depends on R3147: the `byref_error` input is a signature fact, held
    once.
  - Model: Opus, Not Planned.

- [ ] **R3203 A concrete body keeps its source declaration, where
  upstream's `kgen.func` keeps only its concrete signature**

  MIR's concrete declarations stay source-level: a receiver is
  `kgen.param<Self>`, a by-address argument its value type, and a
  collector `mojito.runtime_pack`. So a `kgen.func` carries the source
  signature beside its own as the `mojito_declaration` gap
  (`docs/notes/hlcf-dialect.md` §Gaps).
  - Upstream's elaborator builds the instance's `!kgen.func` from the
    generator's body view, and nothing keeps the source declaration
    (`Elaborator.cpp:1880`).
  - Lever: make the VM's call binding and `mojito-pliron`'s
    `declare_function` read a concrete body's own signature (entry types,
    conventions, effects), so concrete `declarations.functions` holds only
    debug names, and type a concrete `kgen.call` by its callee's
    `kgen.func`.
  - Probe: over 7 fixtures (418 bodies), 28 of 411 declared bodies have
    declared inputs equal to their entry types (planning R3184,
    2026-12-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3149 A generator keeps the arguments its `_REMOVED_ARG` clone
  dropped**

  `mojito.body`'s `removed_args` records on the full generator the arguments
  `remove-unused-params` dropped from its clone, where upstream's clone simply
  has fewer arguments and nothing is recorded on the original
  (`RemoveUnusedParams.cpp`, `replaceCall`).
  - Readers once R3103 and R3105 land:
    `transforms/remove_unused_params.rs` (`mojito-dialect`),
    `transforms/verify_parameters.rs`, `native/mono/infer.rs`, and
    `unroll.rs`. Each is to be shown not to need the field.
  - Lever: delete `BodyAttr::removed_args`.
  - Found landing R3121 (2026-12-14).
  - Depends on R3103, R3105.
  - Model: Opus, Not Planned.

- [ ] **R3151 A `*args` collector is compiler storage the call fills by
  position, where upstream's call builds the `VariadicPack` or
  `VariadicList` its callee takes**

  Upstream's callee takes a homogeneous `*args: T` as a `VariadicList`
  and a heterogeneous `*args: *Ts` as a `VariadicPack` of references, and
  each call builds that value. MIR types the collector's storage
  the `VariadicPack` application or `RuntimePackType`, and a call names the
  operand its collector takes whole by position (`Call::spread`), which
  the elaborator spreads into a pack per instance.
  - The dialect carries the storage types as `mojito.variadic_pack` and
    `mojito.runtime_pack`, and the position as the `spread` field of
    `mojito.call`, `mojito.call_indirect`, `mojito.call_param`, and
    `mojito.method_call` (`docs/notes/hlcf-dialect.md` §Gaps).
  - Probe: 10 `RuntimePack` types in 8 fixtures' elaborated bodies, such
    as `assets/ok/trait_requirement_variadic_collector.mojo`
    (`dialect_census --types`). No elaborated body and no std package
    register holds a `VariadicPack`.
  - Lever: build the callee's declared `VariadicList` or `VariadicPack`
    at the call, as upstream's call emission does, and pass it as one
    operand. Then delete the two types, their gap types, and
    `spread`.
  - R548 (forwarding a homogeneous collector with `*xs`) and R2336 (a
    spread pack against its collector) touch the same operand.
  - Depends on R3147: the collector's argument type is a signature fact.
  - Model: Opus, Planned.

- [ ] **R3152 A MIR location is a byte span and the variable it originates
  in, where upstream's is a file, line, and column**

  Upstream's op location is a `FileLineColLoc`, or a fused or call-site
  location over them. MIR's `SourceSpan` holds a file and byte offsets,
  and a register's span entry the variable it originates in, so every
  dialect location carries the `#mojito.span` gap beside its file, line,
  and column (`crates/mojito-dialect/src/location.rs`).
  - Probe: every location the dialect builds, one per register span and
    one per block argument, in all 2,096 counted fixtures.
  - Lever: find what reads the byte offsets and the origin variable below
    the MIR waist (a diagnostic's caret, the native debug info's variable
    names). Read each from the line and column and from the op that
    declares the variable, then build the location without
    `#mojito.span`.
  - Depends on R3145: an op's location is its own before its form
    changes.
  - Model: Opus, Not Planned.

- [ ] **R3153 MIR keeps every declaration flat beside the generators,
  where upstream nests a function in its struct and file module and
  `lower-lit` erases the struct and trait declarations**

  Upstream's `lit.file_module` nests each `lit.struct_decl`, which nests
  its member `lit.fn`s, and a nested function's `lit.fn` sits inside the
  function that declares it. `lower-lit` lowers them to generators and
  witness tables and drops the declarations. MIR keeps one flat table of
  declarations beside the generators, so the dialect carries the nesting
  in gap attributes (`docs/notes/hlcf-dialect.md` §Gaps).
  - `mojito.fn_decl`'s `enclosing` (the declaring function),
    `region_binders` (the enclosing `comptime for` indices), and
    `synthesized` (upstream's `lit.fn` `synthetic`, which `lower-lit`
    drops).
  - `mojito.struct_decl`'s `module` (the `lit.file_module` nesting),
    `members` (the member functions upstream nests), and
    `provided_defaults` (the stubs upstream declares and drops).
  - `mojito.struct_decl`'s explicit-destroy facts beyond
    `linearTypeErrorMsg` (`explicit_destructors`,
    `explicit_destroy_declared`, `explicit_destroy_fields`), which
    upstream's destructor insertion reads off the nested members.
  - The trait declarations themselves: upstream's post-`lower-lit` IR
    holds none. `immediateParents` keeps `refines` in declaration order,
    where upstream's `#kgen.trait_symbols` sorts by flattened name.
  - Probe: 17,211 declared bodies, 1,390 struct declarations in 881
    fixtures, and 174 trait declarations in 132 (`dialect_census
    --decls`), and the std package's 2,450 bodies.
  - This needs a plan: which of these facts each pass after `lower-lit`
    still reads, and at which stage MIR keeps the nesting upstream keeps.
  - Depends on R3146: a generator's signature is its declaration's before
    the declaration moves.
  - Model: Opus, Planned.

- [ ] **R3154 A `comptime for` iterates by parameter expressions over its
  binder, where upstream's `hlcf.comptime_for` names its iterator's
  generators**

  Upstream's `hlcf.comptime_for` holds `hasNext` and `getNextIter` as
  `!kgen.generator` symbols, and the body reads the loop variable through
  `paramfor_next_value` of its iterator. MIR's `comptime.for` holds
  `initial`, `has_next`, and `next_iter` as parameter expressions over the
  loop's binder, and `next_value` the loop variable's value, which the
  dialect carries as the `mojito_next_value` gap
  (`docs/notes/hlcf-dialect.md` §Region ops).
  - Probe: 1,283 `comptime.for`s in 382 fixtures (`dialect_census
    --regions`), and 125 in the std package's bodies.
  - Lever: give each loop the stub generators' symbols
    (`paramfor_has_next`, `paramfor_next_iter`), as upstream's parser
    does, and read the loop variable where the body reads it rather than
    from the op.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3155 A generic capture-list closure called with explicit
  compile-time arguments names an undeclared storage symbol, so the call
  stays `call.method`**

  `show.__call__[String]("a")` over a nested `def show[T: Writable](x: T)
  {k}` keeps a `call.method` resolved to `$closure$…$__storage.__call__`,
  where MIR declares the member as `main$show$__storage.__call__`. So no
  pass makes it the `call` of the member, and the dialect carries it as
  `mojito.call_method`. Upstream's call is a `kgen.call` of the member's
  symbol.
  - Probe: one each in `assets/ok/closure_storage_call_method.mojo` and
    `assets/ok/capturing_lambda_storage.mojo` (`(lambda [N: Int](x: Int)
    {var k} -> Int: x + N + k)[5](3)`), the corpus's only `call.method`s
    to an undeclared symbol (`dialect_census --calls`).
  - Lever: resolve the call to the storage's declared member, as a call without
    bracket arguments is, so `call_resolved_methods` (`inline_parametric.rs`)
    makes it a `call`.
  - Then nothing builds `mojito.call_method`. Delete it with
    `MethodCallAttr`.
  - Depends on R3140: the bound calls leave `mojito.call_method` first.
  - Model: Opus, Not Planned.

- [ ] **R3156 A call through an iterator bound copies a conformer's
  reference `__next__` result itself, where upstream's witness returns the
  value**

  Mojo lets `Iterator.__next__ -> Element` be implemented as `__next__ ->
  ref[o] Element` when `Element: Copyable`. MIR's method call carries a
  `ResultAdapter` that copies the concrete reference result at each
  call through the bound, which the dialect carries as the
  `result_adapter` field of `mojito.call_param` and `mojito.method_call`
  (`docs/notes/hlcf-dialect.md` §Gaps).
  - Probe: `assets/ok/copyable_iterator_reference_aggregate.mojo`.
  - `CheckedResultAdapter::CopyIteratorReference`
    (`crates/mojito-dialect/src/value.rs`) is the adapter's one kind.
  - Lever: find how the pin binds such a witness (`--emit mlir` of a
    conformer whose `__next__` returns a reference), and copy there
    rather than at each call.
  - The elaborator over the dialects mints the same postlude as `mono`
    (`transforms::method_calls::read_reference_result`), so the fix lands
    in both copies.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3211 MIR's struct field address drops its container's address
  space**

  MIR types the address `kgen.struct.gep` computes in the generic address
  space whatever its container's, where upstream's `kgen.struct.gep`
  keeps the container's, so the lowering through the dialects casts each
  such address back (`struct_gep` in
  `crates/mojito-pliron/src/kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs`).
  - Probe: `assets/ok/pointer_address_space_shared.mojo`, whose
    `!kgen.pointer<Pair, 3>` field address is a `!kgen.pointer<Int>` in
    its concrete program (`mojito emit-mir`).
  - Lever: type the field address in its container's address space where
    MIR lowers a field projection, then drop the cast.
  - Found landing R3193 (2026-12-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3157 Two origin attributes have no upstream class**

  `mojito.origin_of` (`origin_of(o)` over an origin binder, compared apart from
  `o` only in an abstract associated application) and `mojito.any_index_origin`
  (an index outside the origin's identity) are classes of Mojito's own
  (`crates/mojito-dialect/src/mojito/origin.rs`).
  - Probe: `docs/notes/hlcf-dialect.md` §Origin attributes marks both "no
    attribute".
  - Lever: find the pin's spelling of each (`--emit mlir` over a
    signature's `origin_of(x)` of a `ref[o] x` argument, and over an
    element reference at a run-time index), then carry that.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3297 `canonicalize` leaves the results of an `if` with one yielding
  arm in place, where upstream's `IfYieldSelect` replaces them**

  Where one arm of an `if` without elifs yields and the other leaves, each
  result is what the one yield hands on. Upstream replaces a result whose
  yielded value is defined outside the `if` by that value. Mojito's
  `IfYieldSelect` handles only the half where both arms yield.
  - Upstream: `IfYieldSelect` in `Mojo/lib/Transforms/Canonicalizer.cpp`,
    the branch under "If only one branch ends in a yield".
  - Fix it in `if_yield_select` in
    `crates/mojito-dialect/src/transforms/canonicalize/patterns.rs`.
  - Pin it with a case under `tests/dialect_passes/canonicalize`.
  - Found landing R3229 (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3298 `canonicalize` keeps an unread `if` whose elif condition
  computes anything, where upstream keeps it only for a memory effect**

  `HoistYieldResults` erases an `if` of bare yields that nothing reads.
  Upstream first walks the elif conditions and keeps the `if` only when one
  holds an op that is not free of memory effects. Mojito keeps it when a
  condition region holds any op at all.
  - Upstream: the end of `HoistYieldResults` in
    `Mojo/lib/HLCFDialect/HLCFOpsCanonicalizers.cpp`.
  - Fix it in `hoist_yield_results` in
    `crates/mojito-dialect/src/hlcf/canonicalizers.rs`, over
    `effects::op_effects`.
  - Found landing R3229 (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3299 `canonicalize` folds a `comptime if` on a constant further
  than upstream's `ComptimeIfOp::canonicalize` does**

  - It hoists a live arm's `return` or raise out of the op and deletes the
    rest of the block. Upstream hoists only `unreachable`, `break`, and
    `continue`, and otherwise keeps the op with its dead arm purged.
  - It still hoists the live arm once the dead arm is purged. Upstream does
    not match such an op again.
  - Probe: `tests/dialect_passes/canonicalize/comptime_if_true_return.mlir`
    and `comptime_if_purged_dead_arm.mlir` pin the two.
  - Find first what reads the hoisted form, such as a missing-return check
    or a later pass that expects the block to end there.
  - Fix it in `crates/mojito-dialect/src/hlcf/canonicalizers.rs`.
  - Found landing R3229 (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3300 `canonicalize` lacks the three comparison patterns of
  upstream's `Canonicalizer`**

  Upstream's pass adds these to the patterns the ops declare, in
  `Mojo/lib/Transforms/Canonicalizer.cpp`:
  - `IndexifyComparison` turns a `pop.cmp` over `index` storage into an
    `index.cmp`.
  - `InvertComparison` folds a comparison's negation into the opposite
    comparison.
  - `SimplifyCompareSelect` folds `(i < x ? x - i : 0) > 0` to `i < x`, the
    shape a `for` loop over a range leaves.
  - The pass over the dialects holds none of them. Start from
    which of the three shapes a concrete program still holds after the last
    `canonicalize`.
  - Found landing R3229 (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3301 `canonicalize` removes unread `try` values and elif operands,
  where no pattern of upstream's does**

  Mojito's patterns drop an unread `lit.try` result, an unread handler or
  `else` argument, and an `hlcf.if.elifcond.yield` operand nothing reads.
  The pin's output holds none of these either, but its canonicalization
  patterns for `hlcf` do not remove them and `lit.try` declares none.
  - Lever: find the pass that keeps them out at the pin. `Mem2Reg` carrying
    only a value some reader needs is the likely one. Then give Mojito's
    `mem-2-reg` that rule and delete the patterns.
  - Sites: `crates/mojito-dialect/src/lit/canonicalizers.rs` and
    `hlcf/canonicalizers.rs`.
  - Probe: `tests/dialect_passes/canonicalize/try_unused_result.mlir` and
    `elif_unused_operands.mlir`.
  - Found landing R3229 (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3302 A lane read, a lane write, and a shuffle of constant vectors are
  never folded, where upstream's ops fold them**

  `SIMDExtractElementOp::fold`, `SIMDInsertElementOp::fold`, and
  `SIMDShuffleOp::fold` (`Mojo/lib/POPDialect/POPOpsFolders.cpp`) give the
  constant, for `canonicalize` and `sccp` alike. An extract from one lane is
  that lane, and an index outside the vector folds nothing.
  - The dialects' ops (`crates/mojito-dialect/src/pop/simd.rs`) have none
    of these folds. Put each rule in `mojito_dialect::fold::rules`, which they
    ask.
  - Compare the file's other folders with the ops that implement
    `FoldInterface`, and add those a concrete program still holds over
    constants.
  - Probe: `mojito emit-mir` of `var w = SIMD[DType.int32, 4](5)` and
    `print(w[0])` keeps the `simd.extract` of a constant.
  - Found landing R3230 (2026-12-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3319 `simplifyParamForLoop` counts an iteration loop's breaks
  by their label, where both copies resolve each break to its loop**

  Upstream counts every `hlcf.break` in an iteration loop's body, at any
  depth, whose label is the loop's (`Elaborator.cpp:1182`). For the
  unlabeled iteration loop that is every unlabeled break, a nested
  loop's included.
  - `mono`'s `simplify_param_for_loop` counts the breaks
    `loop_breaks_mut` resolves to the loop, and the elaborator's counts
    those `hlcf::interfaces::parent_node` resolves to it.
  - The counts differ only when an iteration holds a loop of its own
    with an unlabeled break, such as a kept nested iteration loop. Mojito
    then splices or erases a wrapper loop upstream keeps. Nothing
    observable changes.
  - Read from upstream's source, not observed at the pin.
  - The fix counts by label in both copies.
  - Found while landing R3317 (2026-12-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3374 The check of loans reads `mojito.loans_establish` markers
  where upstream derives a reference's loans from its origin**

  Upstream holds no op for a loan: `CheckLifetimes` derives what a
  reference keeps alive from the origin its `!lit.ref` type names. MIR
  lowering emits a `loans.establish` marker per reference generation,
  which the parametric import carries as `mojito.loans_establish`
  (`crates/mojito-dialect/src/mojito/loan.rs`), and both copies of the
  loan check read it.
  - The write-through-an-immutable-reference branch of `access_conflict`
    (`mojito_dialect::loan_lattice`) is upstream's checker error `cannot write
    through an immutable reference`, where R1240 sits.
  - Drop elaboration's register-loan facts and the check of interior
    origins read the same markers.
  - The hidden `$call_ref_r<N>` slot a call's reference result is stored
    in (`mojito_dialect::slots::CALL_REF_SLOT`) exists to give its marker a
    slot to name, where upstream keeps the `!lit.ref` as an SSA value;
    it goes with the markers.
  - Upstream holds one invalidation per variable
    (`TrackedAndInteriorLiveness::invalidations`, `Invalidation { op,
    interiorID }`), derived by `InteriorOriginTracker` from the origins its
    type names. Both copies of the interior check
    (`mojito_dialect::interior_lattice`) instead hold generation sets
    keyed by `mojito.loans_establish` markers and stale them at
    `mojito.interiors_invalidate`.
  - Depends on R3373 (the end-of-value branch goes first).
  - Model: Opus, Planned.

- [ ] **R3705 `Copyable`, `Movable`, `ImplicitlyCopyable`, and `Deinitable`
  are known to the compiler, where the pin declares them in `std.traits`**

  The pin's are ordinary traits (`std/traits/copyable.mojo`, `movable.mojo`,
  `deinitable.mojo`), so a pass finds each as a `lit.trait_decl` like any
  other. The bundled library declares none of them.
  - `TraitDeclaration::lifecycle` (`mojito-dialect/src/declaration.rs`) and
    `conformance::compiler_trait_parents` stand in for the declarations.
  - `KgenModule::bound_requirement` (`kgen/module.rs`) and
    `KgenModule::call_requirement` fall back to them.
  - `conformance::struct_trait_rule` still decides who conforms.
  - Done when the library declares the four and neither function is left.
  - Found while landing R3541 (2026-12-26).
  - Depends on nothing.
  - Model: Opus, Planned.

### Grow The CPU Standard Library *(demand-first)*

Track: `stdlib`.

The standard-library surface grows on demand toward the audited head: the
tuple, slice, optional/variant, and String surfaces, and the filesystem and
I/O residues left behind the landed files, streams, paths, and tempfile stage.
`docs/features.md` records what lands. Each entry below is a conscious,
recorded limit, listed in impact order: soundness of the executable oracle
first, then everyday spellings that reject today, then parity details. A
residue found inside a task moves to the task that owns its fix.

- [ ] **R3660 `ptr[i]` and `ptr + i` still work on a `Pointer`**

  The pin removed both (`0a577525a43`, `2a45586ffd2`): "`Pointer` does not
  support indexing like `ptr[i]`". The replacement `ptr.unsafe_offset(i)[]`
  already runs in Mojito.
  - `ptr[unsafe_offset=i]` still works at the pin, deprecated.
  - Remove the two operators from the bundled `Pointer`, give the pin's texts,
    and respell the library, the benchmarks, and the fixtures.
  - The rows of `conformance/assets-mojo-rejects.tsv` and
    `conformance/assets-mojo-errors.tsv` that cite this entry leave with it.
    Eleven `conformance/cases.tsv` cases are `mojito-only` for it.
  - A fixture whose subject is the subscript itself
    (`pointer_getitem_explicit_call.mojo`) becomes a `type_error`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3661 The type generators keep their lowercase names**

  The pin spells them `TypeList.Of`, `Tabulate`, `Splat`, `Map`, `FilterIdx`,
  and `Slice`, the same on `ParameterList`, and `Reflected.Field` and
  `FieldAt`. It removed the lowercase ones (`433401460a1`, `4265ae9b681`),
  which are all Mojito has.
  - `map_to_type`, `map_to_values`, and `empty_of` changed the same way.
  - The private `TypeList._concat` and `_get_type_at_index` are gone too.
  - The ledger rows that cite this entry leave with it, and so does the
    `mojito-only` case `reflected-field-handles`.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3662 The triviality predicates are named `IsTrivially*`**

  The pin's are `is_trivially_copyable`, `is_trivially_movable`, and
  `is_trivially_deinitable` in `std.traits`, and the old names are gone.
  - The checker names them too (`types::trivial_predicate_name`), as do
    `mojito-native`'s `mono` and the diagnostics.
  - R817's probe about using them without an import then needs the new
    spelling.
  - The ledger rows and the four `mojito-only` cases for `IsTriviallyCopyable`
    leave with it.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3663 The bundled library still declares the other APIs Mojo 1.4
  removed**

  Upstream `4265ae9b681` (2026-12-22) deleted everything 1.3 had deprecated,
  and the changelog does not list it.
  - Out of the prelude: `alloc`, `OpaquePointer` and its two variants, and the
    `OptionalPointer` aliases. A program imports them from `std.memory`.
  - Gone: `StringSlice` and its aliases, `ImmutAnyOrigin`, `default_hasher`,
    `default_comp_time_hasher`, `ord`, `MOJO_VERSION`, `DEFAULT_RTLD`, and
    `DIR_SEPARATOR`.
  - Gone: every upper-case member with a `snake_case` twin, such as `Int.MAX`,
    `String.DIGITS`, `DType`'s and `AddressSpace`'s.
  - `Layout(count=)` is gone as well, which R1826 ports.
  - The bundled library itself uses several of them.
  - The ledger rows that cite this entry leave with it, and so does the
    `mojito-only` case `path-operations`.
  - Found at the 2026-12-25 re-pin.
  - Depends on R1826.
  - Model: Opus, Not Planned.

- [ ] **R3664 `Pointer` holds a `!kgen.pointer`, where the pin's holds a
  `!lit.ref`**

  Upstream's `Pointer._mlir_value` is now a reference value, and
  `_get_kgen_pointer()` converts it. The `_mlir_lit_ref` member is gone.
  - The initializers changed with it: `_mlir_value=` takes a
    `!lit.ref`, and a raw pointer goes through `kgen_pointer=`.
  - About a dozen `assets/ok` fixtures that build a `Pointer` from an MLIR
    value are ledgered here.
  - The `mojito-only` case `mlir-pop-array-gep` is one.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3665 A run-time `!kgen.string` is no longer Mojo**

  Upstream removed the run-time uses of `!kgen.string` from reflection, target
  metadata, and compile offload, and the ops `pop.string.address` and
  `pop.string.size` (`a75c8e71ad3`, `7804d17eafe`, `b11d76ccfc3`).
  - `StaticString(_get_kgen_string[...]())` has no candidate at the pin.
  - Read how the pin builds the same names now, follow it, and respell the
    ledgered fixtures.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3666 The untracked origins and `forget_deinit` lack their `unsafe`
  names**

  The pin's names are `UnsafeUntrackedOrigin`, `ImmUnsafeUntrackedOrigin`,
  `MutUnsafeUntrackedOrigin`, and `unsafe_forget_deinit` in `std.memory`. The
  old ones are deprecated. Mojito has only the old ones.
  - The pin's diagnostics print the new names.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3667 `__unsafe_assume_referent_lifetime` is not supported**

  The pin replaced `__get_address_as_uninit_lvalue` and
  `__get_address_as_owned_value` with one builtin that takes a reference and a
  mode (`975117e9d28`, `c5a5a93cd35`).
  - The modes initialize an empty slot on every exit, initialize it only on a
    normal return, or take ownership of a live value. The second lets a
    raising factory build in place.
  - `stdlib-insider-docs.md` documents it, and upstream's
    `Pointer.unsafe_write` and the `fill_with` initializers use it.
  - The fixture `assets/type_error/pointer_uninit_lvalue_read.mojo` passes the
    old builtin a pointer, which the pin now rejects with another error.
  - Found at the 2026-12-25 re-pin.
  - Depends on R3664.
  - Model: Opus, Not Planned.

- [ ] **R3668 `std.enums` is not bundled**

  The pin's new module has `enum_to_string` and `string_to_enum`.
  - Both work over any `EnumLike` enum, by the case names.
  - Found at the 2026-12-25 re-pin.
  - Depends on R3657.
  - Model: Opus, Not Planned.

- [ ] **R3669 The bundled modules are not diffed against the `ef1d1adc4f8`
  pin**

  The re-pin read the changelog and followed what the sweeps showed. The
  Review Policy of [`docs/mojo-nightly.md`](mojo-nightly.md) also reads the
  stdlib diff of every bundled module, `ef5ce7a4dd..ef1d1adc4f8`: 199 files.
  - Follow what a bundled module already declares, and file each difference
    that needs more than one change.
  - The most changed files are `pointer.mojo`, `optional.mojo` (no longer a
    `Variant`), `math.mojo`, `alloc.mojo`, `variant.mojo`, `simd.mojo`, and
    `dict.mojo`.
  - Probe: `String("abc").replace("", ".")` is `.a.b.c.` at the pin, and
    `.a.b.c` in Mojito. An empty string gives `.`, not an empty one. The case
    `string-replace-join-strip` is `output-diff` for it.
  - Probe: `String("héé").count("")` is 4, and Mojito says 6. `atof("+-1")` is
    an error, and Mojito says -1.0.
  - Probe: `TemporaryDirectory` lets an error raised in its body out, and
    Mojito's swallows it. The case `tempfile-mkdtemp` is `mojito-only` for it.
  - Probe: `CStringSpan(from_bytes...)` without a terminator raises
    `NulTerminationError`, "missing nul terminator". The case
    `c-string-span-views` is `output-diff` for it.
  - Probe: `Dict.get_or_insert` is `setdefault` again.
  - Probe: `x in xs` over a `List` of elements that are not `Copyable` prints
    `False`, and the pin refuses it: its `__contains__` iterates the list, which
    needs `Copyable`.
  - Probe: `List(length=-1, fill=0)` aborts with a message, where Mojito
    traps.
  - Probe: `Never` is a struct, and `Optional.or_else` also takes a closure.
  - Probe: the bundled `std.math` has no `sqrt`, `acos`, `gcd`, or `perm`,
    each of which the window fixed. Port the fixed bodies if they are added.
  - Found at the 2026-12-25 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2954 The `std.os`, file, and `Path` functions raise `Error`, and
  `String(from_utf8=)` raises `Error`, where the pin's raise `IOError` and
  `UTF8Error`**

  Since upstream `5d88b2747e` and `13ad34196c` (2026-11), `listdir()`,
  `remove()`/`unlink()`, `mkdir()`/`makedirs()`, `rmdir()`/`removedirs()`,
  `open()`, the `FileHandle` methods, and `Path.read_bytes`/`write_text`/
  `write_bytes`/`listdir` raise the bundled `std.io` `IOError`.
  - Each raise is `IOError.last_os_error("<syscall>")._with_subject(.path(p))`.
    `_DirHandle` drops its `isdir` pre-check, and `makedirs` and
    `_open_file` re-raise the error unwrapped.
  - `FileHandle.read()` and `Path.read_text()` still raise `Error`.
  - The descriptors raise `IOError` too: `RawFileDescriptor.read_bytes`
    and `close()`, `FileDescriptor.close()` and its `copy_borrowed=`
    initializer, and `FileHandle.close()`, each through upstream's
    `std/io/_syscall.mojo` `check`, which is not bundled.
  - Since `906a2647b8`, `String(from_utf8=)` and upstream's
    `StringSpan(from_utf8=)`, which is not bundled, raise
    `std.collections.string`'s `UTF8Error` (`valid_up_to()`).
  - It waits on R2093: natively, every caller of a library function
    raising `IOError` stops, including the `exe-differential` fixtures
    `os_dir_operations.mojo`, `path_operations.mojo`,
    `tempfile_mkdtemp.mojo`, `file_handle_roundtrip.mojo`, and
    `errno_strerror.mojo`.
  - Update `os_dir_operations.mojo`'s message tests to `kind()` tests,
    `assets/runtime_error/file_open_invalid_mode.mojo`'s `# expect:`, and
    `tests/compiler_test.rs` `template_def_slice_stringify_runs`.
  - The `conformance/cases.tsv` cases `errno-strerror` and
    `os-dir-operations` are `output-diff` for the raise texts; return them
    to `run`.
  - Probe: `try: os.remove(path) except e: if e.kind() != .not_found:
    raise e`.
  - Depends on R2093.
  - Model: Opus, Planned.

- [ ] **R2960 `std.math` lacks the pin's three-argument integral `pow`**

  The pin adds `pow(base, exp, mod)` over integral `SIMD` lanes (`where
  dtype.is_integral()`), computing `base ** exp % mod` without overflow.
  Mojito's `pow` takes two arguments.
  - Port it with its kernels `_pow_mod`, `_pow_mod_loop`,
    `_pow_mod_reciprocal`, and `_inverse_mod`, beside the bundled `pow`
    overloads in `stdlib/std/math/math.mojo`.
  - `_pow_mod_reciprocal` needs `std.utils.fast_div.FastDiv`, which is not
    bundled. Port it in the same task.
  - The rest it reads is bundled: `_int_type_of_width`,
    `_uint_type_of_width`, `DType.uint128`, `abort`, and
    `std.sys.info.is_32bit`.
  - Probe: `print(pow(Int64(3), Int64(200), Int64(1000000007)))` prints
    `136318165` at the pin. Mojito reports "no overload matches the
    supplied arguments".
  - Found while landing R2917 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1690 `StringSpan` declares no ordering comparisons**

  `StaticString("a") < StaticString("b")` fails to check with "operator
  '<' is not defined for StringSpan and StringSpan", where the pin prints
  `True`.
  - Upstream's `string_span.mojo` declares `__lt__`, `__gt__`, and
    `__le__` over a `StringSpan` and over a `String`. Mojito's `StringSpan`
    (`stdlib/std/string.mojo`) declares only `__eq__` and `__ne__`.
  - Porting those dunders from upstream's file is the fix.
  - Probe: `a < s < c` over `StaticString` ends and a `String` middle,
    which the pin prints `True` for, fails the same way.
  - Found while landing R1684 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1679 `Codepoint`, `StringSpan`, and `Span` live outside
  upstream's modules**

  `reflect[Codepoint].name()` prints `std.string.Codepoint`, where the pin
  prints `std.collections.string.codepoint.Codepoint`: a name is qualified
  by its declaring module, and Mojito bundles these in `std/string.mojo`
  and `std/span.mojo`.
  - Upstream declares `Codepoint` in
    `std/collections/string/codepoint.mojo`, `StringSpan` in
    `std/collections/string/string_span.mojo` (where Mojito already keeps
    `get_static_string`), and `Span` in `std/collections/span.mojo`.
  - Moving them updates `implicit_public_identity` (`mojito-module`) and
    every import of the old modules.
  - Probe: `reflect[StaticString].name()` prints `std.string.StringSpan[…]`
    and a `Span`'s `std.span.Span[…]` (their parameter lists are R1680's).
  - Found while landing R1669 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1605 The `Iterable` overloads of `any` and `all` are missing**

  `any(xs)` and `all(xs)` over a `List[Bool]` or a `List[String]` reach
  only the `SIMD` overload, which reports "cannot infer type parameter
  '$dtype_value'", where the pin reduces the elements' truthiness.
  - Bundle upstream's two `Iterable` overloads from
    `std/builtin/bool.mojo` beside the `SIMD` ones in
    `stdlib/std/builtin/bool.mojo`.
  - Their clause, `where conforms_to(IterableType.IteratorType[
    origin_of(iterable)].Element, Boolable & Deinitable)`, takes a
    projection subject (R792), and it reads the value parameter
    `iterable` through `origin_of`, which a `where` clause must resolve
    the way R1508's signature scope resolves an earlier argument.
  - The body's `if item:` needs that clause's fact to refine the loop
    item, whose type is the iterator's `Element` only once R178 lands.
  - Probe: `any([True, False])`, `all([True, False])`, `any(List[Int]())`,
    `all(List[Int]())`, `any(["a", "", "b"])`, and `all([1, 2, 3])`
    print `True False False True True True` at the pin.
  - Found while landing R1568 (2026-10-28).
  - Depends on R792, R178.
  - Model: Opus, Not Planned.

- [ ] **R1421 `Optional` stores its value in a heap allocation, where
  upstream's holds it inline**

  Mojito's `Optional[T]` is a `Pointer[T, MutUntrackedOrigin]` to one heap slot plus a
  size, allocated even when empty, where upstream's is a
  `Variant[_NoneType, T]` held inline.
  - Every `Optional` costs an allocation and a free, and a struct holding
    one is memory-only with a destructor.
  - Probe: each `xs[a:b]` or `s[byte=a:b]` builds a `ContiguousSlice`,
    whose two `Optional[Int]` bounds allocate twice per subscript
    (`MOJITO_RT_DBG_POINTERS` counts them natively).
  - Probe: a literal bound to a `Slice` parameter, and every `Slice(...)`
    or `slice(...)`, allocates three `Optional[Int]` cells.
  - Probe: `f(x, x)` over `f(mut a: Optional[Int], b: Optional[Int])` runs at
    the pin, whose `Optional[Int]` has a trivial destructor and so is borrowed
    in a register. Mojito's frees its slot, so the call is an aliasing error.
  - The lever: hold the payload in the bundled `Variant` storage, as
    upstream's `_type` does.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2614 `std.memory._poison` is not bundled**

  Problem: upstream's `_check_not_poison`, which `Atomic.load` calls on a
  float result, is missing, so the bundled `std/atomic/atomic.mojo` omits
  that call and its import.
  - Upstream's `std/memory/_poison.mojo` checks a value against the debug
    allocator's poison pattern under `MOJO_STDLIB_SIMD_UNINIT_CHECK`.
  - Port the module with its define, restore the call and import in
    `std/atomic/atomic.mojo`, and drop the header's omission line.
  - Probe: `from std.memory._poison import _check_not_poison` fails to
    import.
  - Found while landing R2611 (2026-11-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1121 `Tuple` elements need not be `Movable`**

  Problem: the bundled `Tuple[*Ts: Movable]` rejects a non-movable
  element, where the pin's `Tuple[*Ts: AnyType]` is `Movable` only when
  every element is (`Movable where Ts.all_conforms_to[Movable]()`), and
  likewise `Deinitable`, `Defaultable`, `RegisterPassable`, and
  `ImplicitlyCopyable`.
  - The pack storage moves elements in, so the consuming constructors and
    `reverse`/`concat` need a `Movable` gate of their own.
  - The explicit application `Tuple[*Ts](*args^)` regressed at the pin
    (probe `conformance/probes/tuple_explicit_pack_application.mojo`);
    the fixtures were respelled to `Tuple(*args^)`, and Mojito keeps
    accepting both.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Probe: `target/probes/R3134/j3.mojo`, `m2(t[i])` with `m2[S:
    Movable]` over a `Tuple[Int, Bool]` element at an open index, prints
    `m2`, where the pin rejects it: since R1200 an element is typed by its
    list, and the bundled list is `Movable`.
  - Depends on R2024.
  - Model: Opus, Not Planned.

- [ ] **R1122 `Tuple[Int, Int](init_with=mk)` rejects a generic `def`
  whose result type is not written dependently**

  `def mk[i: Int]() -> Int` passed as `init_with` is rejected ("declared
  callable contract 'def[i: Int]() thin -> Int' is incompatible"), where
  the pin prints `0 10`.
  - The `init_with` initializer itself exists, with upstream's
    `F: def[idx: Int]() -> Self.Ts[idx]` bound; the callable contract
    check does not close `Self.Ts[idx]` at each index before comparing.
  - Non-movable elements wait on R1121.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1123 `Tuple.first_of[T]()` returns the first element of type `T`**

  Problem: `t.first_of[String]() += "!"` is rejected ("no attribute
  'first_of'"), where the pin resolves the lookup at compile time and
  returns a reference, erroring when no element has that type.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1125 `Hasher` drops `__init__`**

  Problem: the bundled `Hasher` requires `__init__(out self)`, where the
  pin's trait does not: construction comes from `Defaultable`, and
  `hash()` and `DefaultHashBuilder` bound their hasher
  `Hasher & Defaultable & Deinitable`.
  - `stdlib/std/hash/hasher.mojo` states the requirement set; `finish`
    already reads `self`, as the pin's does.
  - Probe: `H()` over a bare `[H: Hasher]` binder runs
    (`compiler_test.rs`'s `template_method_struct_binder_construction_runs`),
    where the pin has no `__init__` candidate.
  - Since R2913, `hash[SumHasher]` over a `SumHasher(Hasher)` that drops
    `Defaultable` is rejected in the check, as `hash()` now states the
    pin's `Defaultable & Deinitable` bound.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1126 `Array` slices into a `Span`**

  Problem: `arr[1:3]` on an `Array[Int, 4]` is rejected, where the pin
  returns a `Span` over the selected elements whose mutability follows the
  array reference.
  - The bundled `Array` has element subscripts only; `List` already slices
    into a `Span` through `ContiguousSlice`.
  - Probe: a list display's natural type is `Array`, so a starred target
    over one (`var [y1, *mid, y2] = [7, 8]`) is rejected ("invalid call to
    '__getitem__'"), where the pin prints `7 8 0` for `print(y1, y2,
    len(mid))`. So is `var xs = [7, 8]; var s = xs[1:]`. Found while
    landing R1137.
  - Probe: the pin's `_exp_taylor` binds `comptime coefficients = [
    Scalar[dtype](1.0), …]` and passes `coefficients[:]` to
    `polynomial_evaluate`, which Mojito rejects ("failed to infer
    parameter 'mut'"). The bundled `stdlib/std/math/math.mojo` keeps the
    previous pin's `List([…])` spelling until this lands.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1127 The bundled descriptors and file handles have no niche, so
  an `Optional` over one is two words**

  Problem: `std.utils._nicheable` is not bundled, so `RawFileDescriptor`
  does not conform to `UnsafeSingleNicheable` (`-1` as its niche) and
  `FileDescriptor`, `BorrowedFileDescriptor`, `FileHandle`, and
  `NamedTemporaryFile` do not conform to `_FieldNicheable` through their
  `_kgen_niched_field_name`.
  - At the pin, `Optional[FileHandle]` is the size of a descriptor, and
    the docs steer an absent file to it.
  - Port `_nicheable.mojo`, then the conformances, `write_niche`, and
    `isa_niche` of `std/io/file_descriptor.mojo`, `file.mojo`, and
    `std/tempfile/tempfile.mojo`.
  - Probe: `size_of[Optional[RawFileDescriptor]]()` is `4` at the pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2055 `SourceLocation` is not `UnsafeSingleNicheable`, so
  `Optional[SourceLocation]` carries its own tag**

  Upstream's `SourceLocation` conforms to `UnsafeSingleNicheable` with
  `-1` in `_line` as its niche, so `Optional[SourceLocation]` is the
  struct's three words; the bundled one omits the conformance and its
  `_LineNiche`, `_LineByteOffset`, `write_niche`, and `isa_niche`
  (`stdlib/std/reflection/location.mojo`'s header note).
  - `std.utils._nicheable` is not bundled; its traits declare
    `@staticmethod` requirements.
  - `reflect[Self].field_offset[name="_line"]()` fails as "type
    'reflect[SL]' has no method 'field_offset'".
  - Port `_nicheable` and the four members verbatim once those hold.
  - Found while landing R1979 (2026-11-08).
  - Depends on R942.
  - Model: Opus, Not Planned.

- [ ] **R197 Compile-time Dict/Set key identity ignores a user struct's
  non-fieldwise `__eq__`**

  Problem: compile-time Dict/Set key identity is structural equality of
  constants, which diverges from upstream for a user-struct key with a
  non-fieldwise `__eq__`.
  - Structural equality is exact for every prelude key type.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R198 The typing probe re-checks the CTFE subprogram for every
  VM-bound expression**

  Problem: the typing probe checks the CTFE subprogram once more per
  VM-bound expression, a compile-time cost upstream does not pay.
  - No lever is named.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2091 The bundled `Iterator` lacks upstream's `nth` default**

  Problem: `iter(l).nth(3)` is rejected ("has no method 'nth'"), where the
  pin returns the fourth element (or `None` past the end).
  - Upstream declares `def nth(var self, n: Int) -> Optional[Self.Element]`
    on `Iterator`, whose body opens with `comptime assert
    conforms_to(Self.Element, Deinitable)` and discards `n` elements.
  - Its signature fails today on `Optional[Self.Element]` (R2090), and its
    assert takes a projection subject (R792).
  - Probe: `l.__iter__().nth(0).value()` over `[10, 20, 30, 40]` prints
    `10`; `nth(10)` is `None`.
  - Found while landing R669 (2026-11-10).
  - Depends on R2090, R792.
  - Model: Opus, Not Planned.

- [ ] **R1229 `enumerate` and `zip` are missing**

  Problem: `for i, x in enumerate(xs)` and `for x, y in zip(xs, ys)` stop
  with "Undefined variable 'enumerate'", where the pin's `std.iter`
  (`Mojo/stdlib/std/iter/__init__.mojo`) yields tuples a loop target
  destructures.
  - They are the commonest tuple-yielding iteration.
  - Port upstream's `_Enumerate` and `_Zip2` iterators and the free
    functions over the bundled `Iterator`/`Iterable` traits.
  - Probe: `conformance/probes/enumerate_zip_iteration.mojo`.
  - Found while planning R1138 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R810 `ParameterList.reduce`, `any`, `all`, and `contains` are not
  ported**

  Problem: the pin's `ParameterList` declares these reductions, and the
  bundled one does not.
  - Upstream's `reduce` is `#kgen.param_list.reduce`. Port it as a
    parameter-expression operator, as `#pop.variadic_to_array` is
    (`VariadicToArrayAttr`).
  - `contains` also reads `downcast`/`rebind` over `Equatable`.
  - Found while planning R493 (2026-10-13).
  - Depends on R808 (generator parameters), R800 (`__getitem_param__`),
    and R1485 (`Self._AnySatisfiesReducer[predicate, ...]`).
  - Model: Opus, Not Planned.

- [ ] **R811 `ParameterList.tabulate`, `splat`, and `_concat` are not
  ported**

  Problem: the pin's `ParameterList` builds lists with these members, and
  the bundled one has none.
  - Upstream uses `#kgen.param_list.tabulate` and `.concat`. Port them as
    variadics-private stand-ins, like R810's.
  - Found while planning R493 (2026-10-13).
  - Depends on R807 (the raw list type), R808 (generator parameters), and
    R1485 (an unbound application, `idx=_`).
  - Model: Opus, Not Planned.

- [ ] **R812 `ParameterList.map_to_type` is not ported**

  Problem: the pin's `ParameterList.map_to_type` is missing from the
  bundled struct.
  - Its body is `TypeList.tabulate[...]`, so it needs a bundled `TypeList`
    with `tabulate`.
  - Found while planning R493 (2026-10-13).
  - Depends on R811, R1181 (`TypeList.tabulate`), and R1486 (a type
    generator applied in a type position).
  - Model: Opus, Not Planned.

- [ ] **R1181 `TypeList.tabulate`, `splat`, and `_concat` are not ported**

  Problem: the bundled `TypeList` has no list builders, where the pin's
  builds lists with these members.
  - `TypeList._concat[A.values, B.values]()` is a compiler rule today
    (`Checker::typelist_receiver`, and `comptime/rewrite.rs` for a bound
    pack).
  - Upstream uses `#kgen.param_list.tabulate` and `.concat`. Port them as
    variadics-private stand-ins, as R811 does for `ParameterList`.
  - Found while landing R1168 (2026-10-20).
  - Depends on R808 (generator parameters), R1485 (`Self._MapTabulator[
    ToTrait, Mapper, idx=_]`), and R1486 (a type generator applied in a
    type position).
  - Model: Opus, Not Planned.

- [ ] **R813 `ParameterList` and the collections write their `repr` by
  hand, where upstream's build it through `FormatStruct`**

  Problem: `ParameterList.write_repr_to` writes its text by hand, where
  upstream calls `FormatStruct(...).params(TypeNames[Self.type]())
  .fields(write_fields)` with a capturing `def write_fields`.
  - `FormatStruct`'s callback `fields` overload is bundled, and
    `IOError.write_repr_to` uses it (R2914).
  - The bundled collections' `write_repr_to` bodies write by hand too.
  - `IndexList.write_repr_to` is omitted (`stdlib/std/utils/index.mojo`):
    restore it with its `import std.format._utils as fmt`.
  - Done when they and `ParameterList` use upstream's builder text.
  - Probe: `List`, `Array`, `Set`, `Dict`, and `StringDict`
    `deinit_with` and `Set`/`Dict` `clear_with` spell an explicit
    `[F: def(var Self.T)]` binder where upstream spells
    `Some[def(var Self.T)]`; respell them when it lands (found while
    landing R1433, 2026-11-03).
  - Probe: `Pointer.unsafe_deinit_pointee_with` and
    `Pointer.unsafe_write(init_with=)` (`std/memory/pointer.mojo`) spell
    `[F: def(var Self.T)]` and `[F: def() -> Self.T]` binders where
    upstream spells `Some[def(var Self.T)]` and `Some[def() -> Self.T]`
    (found while landing R2467, 2026-11-21).
  - Found while landing R493 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R207 A user variadic struct application as a pack element keeps the
  fixed-arity diagnostic**

  Problem: `Tuple[TypeNames[Int]]` rejects with the fixed-arity diagnostic.
  - Its erased shell has no sound nominal form.
  - The public `Tuple` is the one compiler-known template whose `*Ts`
    absorbs every argument.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R208 A public Tuple as an explicit type argument does not conform
  to `Deinitable`**

  Problem: `make[T: Defaultable & Deinitable]()` over `Tuple[Int, Bool]`
  reports the bound failure.
  - The inferred shape runs.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R343 `Tuple.reverse` and `Tuple.concat` move each element by a
  transfer out of the private storage where upstream moves it through a
  pointer**

  Problem: both are declared in `std/builtin/tuple.mojo` with upstream's
  signatures, but their bodies write
  `Pointer(to=result[i]).unsafe_write(Pointer(to=self[k]).unsafe_take_pointee())`,
  where upstream
  writes `Pointer(to=result[i]).unsafe_write_move_from(rebind[Pointer[
  type_of(result[i]), origin_of(self)]](Pointer(to=self[k])))`.
  - `concat` retypes the destination place instead of the source pointer:
    `rebind[Self.Ts[i]](result[i])`.
  - `concat` reads its length as `Self.Ts.length` where upstream calls
    `Self.__len__()`.
  - The loop headers read `Self.Ts.length` and `OtherTs.length` where
    upstream reads `type_of(result).__len__()` and
    `type_of(other).__len__()`.
  - Pinned by `assets/ok/tuple_reverse_concat.mojo`.
  - `Pointer.unsafe_write_move_from` exists, and the storage is trivially
    destructible, so the respelling waits only on the dependencies below.
  - Depends on R1509
    (a `type_of(...)` receiver), R495 (its symbolic spelling), R340 (`Self.__len__()` in a header), and
    R344.
  - Model: Opus, Planned.

- [ ] **R210 A lambda parameter annotated `String` reports an unknown
  type**

  Problem: `lambda (s: String): print(s)` reports `unknown type 'String'`,
  while a nested `def` with the same parameter runs.
  - Likely cause: the lambda's hidden `def` misses the prelude qualification
    the other annotations get.
  - Probe: an imported name fails the same way. `lambda () -> Atomic[Int]:
    Atomic[Int](1)` passed as `unsafe_write(init_with=...)` after `from
    std.atomic import Atomic` reports "unknown type 'Atomic'", where the pin
    prints the count. `String._alloc` writes `Atomic[Int](1)` directly
    instead of upstream's `init_with=` lambda; restore it when this lands.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R214 An annotated `Optional[T]` local initialized from a bare
  struct construction fails MIR verification**

  Problem: `var o: Optional[P] = P(4)` fails MIR verification with an
  untyped register for the constructor call.
  - Workaround: spell the wrapper (`Optional[P](P(4))`, `Optional(P(4))`).
  - A literal payload (`var n: Optional[Int] = 6`) converts.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R218 `@fieldwise_init` beside a hand-written `__init__` is
  rejected**

  Problem: a struct carrying both `@fieldwise_init` and a hand-written
  `__init__` rejects.
  - Workaround: spell every constructor by hand.
  - Cause: the check resolves a fieldwise construction on its own path,
    the fieldwise tail of `Checker::infer_construction`, not by overload
    resolution over the struct's `__init__` set, where upstream declares
    the synthesized `__init__` at declaration resolution as one overload
    beside the written ones (`findFieldwiseInit` tests the conflict).
  - The synthesized `S.__init__`
    (`ProgramDeclarations::synthesizes_fieldwise_constructor`) is the overload
    to add; its symbol must then be overload-qualified.
  - Landing it also deletes the checker's last field-list binding:
    `fieldwise_arguments`, `mojito_ast::call::match_fieldwise_slots`,
    `fieldwise_initializer_sig`, and `StructInfo::fieldwise_init`, which a
    package's checker residue still carries (MIR already binds the
    construction's keywords through the `S.__init__` declaration).
  - Probe: the bundled `_VariadicListIter` writes its constructor out
    where upstream's declares `@fieldwise_init` beside one.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R219 A bound-generic def whose template body calls itself with a
  concrete argument reports its own specialization undefined**

  Problem: `makedirs(head, exist_ok=...)` inside `makedirs[PathLike]` mints
  its own specialization while checking and reports it undefined.
  - Workaround: recurse through a non-generic helper.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2202 `pop.string.address` gives a `Byte` pointer, where the pin's
  gives a `!kgen.pointer<scalar<si8>>`**

  The checker types `pop.string.address` as `static_string_address_ty()`,
  where upstream's op gives an `si8` address that `StringLiteral.ptr`
  bitcasts to `Byte`.
  - Retype it to `PointerType` of `Int8`, and the parameter opcode
    `string_address` with it, which is typed as the library's `Pointer` struct.
  - Respell `StringLiteral.ptr` and `StaticString(_kgen)` as upstream's
    `Pointer[_, ImmStaticOrigin](_mlir_value=…).unsafe_bitcast[Byte]()`
    (the notes in `stdlib/std/builtin/string_literal.mojo` and
    `stdlib/std/string.mojo`).
  - Drop `is_bundled_kgen_string_source`'s address gate.
  - Probe (from R2991): an undecorated `g(x) -> SourceLocation` holding
    `var s = 1`, n `s += x`, `sink(s)`, and `return call_location()`,
    printed from `main`. The pin inlines it up to n = 37; Mojito, whose
    `StaticString(_kgen)` lacks the bitcast, prices it n + 8 against the
    bound 47 and inlines it at n = 38 too.
  - Spelling the bitcast is not enough there: `block_cost`
    (`inline_parametric/splice.rs`) prices every `PointerBitcast` free,
    where the pin's count holds `pop.pointer.bitcast` as one operation.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R223 `std.builtin.rebind.downcast` is missing, so `Dict`/`Set`
  views are guarded by `Copyable` instead**

  Problem: with no `downcast`, `Dict`/`Set` guard `keys`, `values`, `items`,
  and `__iter__` with `where conforms_to(K, Copyable)` instead of laundering
  the parameter.
  - `Dict.keys` needs copyable values as well as keys, since the key view
    wraps the entry view.
  - The bundled `ParameterList.__iter__` omits upstream's
    `rebind[_MLIR.KGENParamListType[downcast[Self.type, Copyable]]]`
    laundering of `Self.values` and is gated `where conforms_to(Self.type,
    Copyable)`.
  - `List.__iter__(ref self)` carries `where conforms_to(Self.T,
    Copyable)`, where the pin's asserts the bound with `comptime assert`
    and `downcast`, so `List.__hash__` cannot use the pin's `for element
    in self` body and indexes through `unsafe_get` instead.
  - Probe: a `comptime for` over a display of non-`Copyable` elements
    (`assets/type_error/comptime_for_display_not_copyable.mojo`, merged
    from R903) is rejected as "'_ArrayIterOwned[P, 2]' ... does not conform to
    trait 'Copyable'", where the pin reports "Array iteration requires the
    element to be `Copyable`".
  - Its cause: `Array.__iter__(ref self)` is gated `where
    conforms_to(Self.T, Copyable)`, so the display selects `__iter__(var
    self)`. The pin's asserts the bound with `comptime assert`, and its
    `IteratorType` is `_ArrayIter[downcast[Self.T, Copyable], ...]`;
    without the downcast, the `comptime for` bound rejects `_ArrayIter[P,
    2]` as not an `Iterator`.
  - Probe: the bundled `List`, `Set`, `Array`, `Optional`, `StringDict`,
    and `Dict` declare `Iterable where conforms_to(T, Copyable)` (`Dict`
    over `K` and `V`), where upstream's declare it unconditionally, so
    `conforms_to(List[P], Iterable)` over a non-`Copyable` `P` is `True` at
    the pin and `False` here.
  - Probe: the bundled `_ListIter`, `_ArrayIter`, `_SpanIter`,
    `_DictKeyIter`, `_DictValueIter`, `_DictEntryIter`, and `_OptionalIter`
    declare `Iterator where conforms_to(T, Copyable)`, where upstream's
    take a `Copyable` element and are unconditionally `ImplicitlyCopyable`,
    `Iterable`, and `Iterator`.
  - Probe: `List(d.keys())` over a `Dict[String, Int]` matches no
    `List` constructor ("'_DictKeyIter[...]' ... does not conform to
    trait 'Iterable'"), where the pin copies the keys.
  - An unconditional `Iterable` also needs R178: the bundled `Iterable`
    requires `comptime Element: Copyable & Movable`.
  - Probe: `downcast[Self.Plugins._get_type_at_index[idx], Self.Trait]`,
    the `#kgen.downcast<: type_of(T) +T> : _Trait` attribute, is "outside
    the subset", which `TargetPluginSelector.selected` reads (R1694).
  - Depends on R178.
  - Model: Opus, Planned.

- [ ] **R224 Nested struct names print unqualified where upstream keeps the
  module path**

  Problem: `_unqualified_type_name` spells nested structs unqualified where
  upstream keeps a non-prelude struct's module path
  (`Optional[std.collections.dict.Dict[...]]`, `List[up.Flag[True]]`).
  - `List`, `Optional`, `String`, and `SIMD` stay bare.
  - Probe: `repr(Set[Int]())` prints
    `Hasher=DefaultHashBuilder[AHasher[...]]`, where the pin prints
    `Hasher=DefaultHashBuilder[std.hash._ahash.AHasher[...]]`, and a
    nested `Set` names `std.hash.hasher.DefaultHashBuilder`.
  - Probe: the `conformance/cases.tsv` case `set-repr-keyed-hasher` is
    `output-diff` for it; it becomes a `run` row when this lands.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R225 Grapheme segmentation covers only a UAX #29 essentials
  subset**

  Problem: segmentation is the documented UAX #29 essentials subset, with
  hand-maintained Control/Extend/SpacingMark ranges and no
  Extended_Pictographic or Prepend data.
  - Reverse iteration re-scans forward from the nearest CR/LF/Control
    boundary.
  - Porting upstream's `_grapheme_break` module gives the bundled
    `GraphemeSliceIter` upstream's `_state` and `_state_primed` fields,
    which it lacks since it segments through `StringSpan`'s
    `_next_grapheme_end` (found while landing R1866, 2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R226 Public `stat` / `lstat` / `stat_result` are not ported**

  Problem: the filesystem stage left public `stat`, `lstat`, and
  `stat_result` unported.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R227 `realpath` is not ported**

  Problem: the filesystem stage left `realpath` unported.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R228 `symlink` / `link` / `chdir` are not ported**

  Problem: the filesystem stage left `symlink`, `link`, and `chdir`
  unported.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R229 `isatty` is not ported**

  Problem: the I/O stage left `isatty` (`RawFileDescriptor.isatty` / `fchdir`)
  unported.
  - A small port: the `isatty` and `fchdir` rows of
    `mojito_dialect::ffi::CALLEES`, their VM emulation, and the methods.
  - `BorrowedFileDescriptor.isatty` forwards to the raw one.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R230 A nullable pointer result is a raw address, where upstream's
  is an `Optional[Pointer[T, origin]]`**

  The bundled `getenv` and `Path` helpers test a null result as
  `Int(ptr) == 0`, where upstream returns an `Optional` of the pointer.
  - Upstream deprecated the `OptionalPointer` aliases at
    `1.3.0.dev2026110105`, so port the `Optional[Pointer[...]]` spelling,
    not the alias.
  - `stdlib/std/os/env.mojo` and `stdlib/std/pathlib/path.mojo` name the
    sites.
  - Probe: `_DirHandle` (`stdlib/std/os/os.mojo`) tests `opendir`'s and
    `readdir`'s results as `Int(p) == 0`, where upstream's `__guard case
    .Some(handle)` and `while case .Some(ep)` read an
    `Optional[Pointer[...]]` return of `external_call`, which the checker
    rejects ("expected a Pointer"). Upstream's `Optional[Pointer]` is one
    word through `Pointer`'s niche (`UnsafeSingleNicheable`, R2621).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R231 `ErrNo`'s named constants are missing**

  Problem: `ErrNo` has none of upstream's named constants (`ErrNo.ENOENT`).
  - A small port.
  - Depends on R217, which folds the struct-level `comptime NAME = Self(n)`
    shape the constants use.
  - Model: Opus, Not Planned.

- [ ] **R232 `~user` path expansion is not supported**

  Problem: `~user` expansion (`getpwnam`) is not ported.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R233 The VM has no per-process environment overlay**

  Problem: the VM lacks a per-process environment overlay, while native
  `setenv` writes the real environment.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R234 `NamedTemporaryFile` is not ported**

  Problem: the tempfile stage left `NamedTemporaryFile` unported.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R235 `FileHandle.read` cannot read into a typed span**

  Problem: `FileHandle.read` into a typed `Span[Scalar[dtype], origin]` is
  not ported.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R236 `Path.stat` / `lstat` / `_dir_of_current_file` are not
  ported**

  Problem: the paths stage left `Path.stat`, `Path.lstat`, and
  `_dir_of_current_file` unported.
  - A small port.
  - Depends on R226, which ports the `stat` / `lstat` / `stat_result` they
    wrap.
  - Model: Opus, Not Planned.

- [ ] **R237 `KeyElement` is missing**

  Problem: upstream's `KeyElement` is not ported.
  - A small port: upstream's `std.collections.dict` declares `comptime
    KeyElement = Movable & Hashable & Equatable`, which `String`,
    `StringSpan`, `Path`, and `DType` list as a conformance and `Dict` and
    `Set` take as a bound; the bundle spells the composition out and omits
    it from the lists.
  - Probe: the bundled `struct DType` omits `KeyElement` from its
    conformance list (`stdlib/std/builtin/dtype.mojo`), which "unknown trait
    'KeyElement' in a type-parameter bound" rejects; restore it there.
  - Probe: `from std.collections.dict import KeyElement`, then `def
    f[K: KeyElement](k: K)` over `f("a")`, runs at the pin.
  - Depends on R2145.
  - Model: Opus, Not Planned.

- [ ] **R238 `_get_random_name` reads `/dev/urandom` instead of using
  `std.random`**

  Problem: `_get_random_name` reads `/dev/urandom` today, where upstream
  builds it over `std.random`.
  - A small port.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R239 There is no generic `__exit__[E]`**

  Problem: the context-manager surface lacks upstream's generic
  `__exit__[E]`.
  - A small port. `Checker::exit_error` (`checker/with_stmt.rs`) refuses an
    error type that names a parameter or has an argument, since the desugar
    declares the error's storage by the name of its struct.
  - Upstream infers a parameter's type from the errors the body raises
    (`parseSingleWithStmt`, `NameLookupArgWildcardType`).
  - Probe: `def __exit__[E: AnyType](self, err: E) -> Bool` beside a plain
    `__exit__`, over a body that raises a `Boom`: the pin calls it.
  - Probe: `def __exit__(self, err: Int) -> Bool` over `raise 3`: the pin
    calls it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R243 `range` is invisible in `std.string`**

  Problem: code in `std.string` cannot see `range`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R244 A module loaded while the prelude bootstraps must import
  `String` explicitly, and the graph slows Hello World**

  Problem: a module loaded while the prelude bootstraps (`std.io` and the
  whole `std.os` graph now) must import `String` explicitly.
  - That graph costs Hello World about a second of debug compile time
    (`docs/performance.md`).
  - No lever is named.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R144 Time, random, and testing slices**

  Goal: deterministic testable cores, with host-dependent behavior behind
  runtime services.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R427 `ord` is undefined**

  Problem: `ord("{")` returns `123` at the pin, while Mojito reports
  "Undefined variable 'ord'".
  - Upstream's `ord` lives in `builtin/string_literal.mojo` beside `chr`.
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R428 `NoneType` is not a type name**

  Problem: `Variant[StringSlice, Int, NoneType, Bool]` builds at the pin,
  while Mojito reports "Undefined variable 'NoneType'".
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R431 `Span` has no `unsafe_get`**

  Problem: `bytes.unsafe_get(i)` over a `Span[UInt8]` reads the element at
  the pin, while Mojito reports "type 'Span[UInt8]' has no method
  'unsafe_get'".
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R699 A `Dict` destroys its entries in insertion order, where the
  pin's table destroys them in slot order**

  Problem: `{mk(5): mk(6), mk(8): mk(9)}` ends with `del 25 del 26 del 28
  del 29` in Mojito and `del 28 del 29 del 25 del 26` at the pin.
  - Mojito's bundled `Dict` keeps its entries in one `List`
    (`stdlib/std/collections/dict.mojo`), so teardown follows insertion.
  - Upstream's table destroys entries in slot order.
  - `Int` keys happened to match insertion order in every probe.
  - Found while landing R694 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1417 An empty `List` starts at capacity 4, where the pin's starts
  at 0**

  The bundled `List()` allocates four slots and doubles, where upstream's
  starts with dangling storage and grows to `capacity * 2 | (capacity ==
  0)`: 1, 2, 4, and so on.
  - An element type printing its move initializer shows it: three appends
    print each element's `move` once in Mojito, where the pin also prints
    `move 1` at the second append and `move 1`, `move 2` at the third.
  - `capacity()` differs too.
  - Lever: `__init__(out self)` and `grow` in
    `stdlib/std/collections/list.mojo`.
  - Found while planning R136 (2026-10-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1455 The bundle has no `std.python`, so `String` is not
  `ConvertibleFromPython`**

  Problem: upstream's `String` declares `ConvertibleFromPython`, a
  `std.python` trait, which the bundled `String` cannot name.
  - The trait converts from a `PythonObject`, and Mojito has no Python
    interop.
  - For the same reason the bundled `StringLiteral` omits upstream's
    `ConvertibleToPython` conformance, `ConversionToPythonErrorType`, and
    `to_python_object` (found while landing R1655).
  - If Python interop is out of scope, this moves to `docs/non-goals.md`.
  - Found while landing R578 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1663 `SIMD.write_padded` is missing**

  `SIMD[DType.int32, 4](1, -22, 333, 4).write_padded(t, 4)` stops with
  "type 'SIMD[DType.int32, 4]' has no method 'write_padded'", where the pin
  writes `[   1, -22, 333,   4]`.
  - Upstream's body reads `_calc_initial_buffer_size` from
    `collections/string/string.mojo`, over a compile-time `Array[Int, 32]`
    table and `is_32bit`, and calls `abs` over a `Scalar[dtype]`.
  - Port the helpers into `stdlib/std/string.mojo`, then the member into
    `stdlib/std/simd.mojo` beside `write_to`.
  - Depends on R1458, R1661, and R1717.
  - Model: Opus, Not Planned.

- [ ] **R1775 `std.utils.lock` is not bundled**

  `from std.utils import BlockingSpinLock` fails, where upstream's
  `std/utils/lock.mojo` declares `BlockingScopedLock`, `BlockingSpinLock`,
  and `SpinWaiter`, and `std/utils/__init__.mojo` re-exports them.
  - Port the file into `stdlib/std/utils/lock.mojo` in upstream's order and
    restore the re-export the bundled `std/utils/__init__.mojo` omits.
  - Probe its atomics and `sleep` reads first: header-list what is not
    bundled with the entries that own each.
  - Found while landing R1674 (2026-10-31).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1703 `std.utils.coord.Coord` is not bundled**

  `from std.utils.coord import Coord` fails, where upstream's
  `std/utils/coord.mojo` declares it.
  - Port the struct and what `_ReduceGeneratorPluginHookFnType` (R1702)
    reaches of it.
  - Header-list the rest of the 1977-line file with the entries that own
    each part.
  - Depends on R1674.
  - Model: Opus, Planned.

- [ ] **R1758 `std.sys.info.platform_map` is not ported**

  `comptime EDEADLK = platform_map["EDEADLK", linux=35, macos=11]()`
  fails, where the pin's value is `35` on Linux.
  - Its string-literal `operation` argument binds an `Optional[String]`
    parameter, which needs R1864.
  - Probe `platform_type_map` (`downcast`, a type-level conditional,
    `_UnsupportedTarget`) in the same session, and split it off if it
    needs more.
  - Depends on R50, R1651, and R1864.
  - Model: Opus, Not Planned.

- [ ] **R1759 `std.sys.info`'s `Endian`, `is_little_endian`, and
  `is_big_endian` are not ported**

  `from std.sys.info import Endian` fails, where the pin prints `True` for
  `Endian.native() == .little`.
  - Upstream's `Endian` declares the pin's `EnumLike` over `TypeList.splat`.
    The bundled `EnumLike` has no case types, so the port needs no `splat`.
  - `KgenTarget::field` (`crates/mojito-native-core/src/kgen_target.rs`) does
    not answer `target_get_field`'s `endianness` field. Add it, read from the
    data layout's leading `e`/`E`, together with `reads_field`.
  - Restore the `std.sys` re-exports of all three.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2968 `CompilationTarget.is_gpu` and `is_accelerator` read the
  target triple, where the pin's match the plugin's `device_kind`**

  Upstream's plugin hooks declare `device_kind`, a `TargetDeviceKind`
  union with `cpu()`, `gpu()`, and `other(StaticString, Bool)` cases, and
  `CompilationTarget.device_kind()`, `is_gpu`, and `is_accelerator` match
  on it. The bundle has none of these.
  - Port `TargetDeviceKind` and the required hook into
    `stdlib/std/_plugin/_trait.mojo`, `DefaultPluginHooks.device_kind`,
    and the `comptime match` bodies in `stdlib/std/sys/info.mojo`.
  - `device_kind_label` waits on R1756's lifted `comptime if`.
  - Found while landing R2919 (2026-12-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1760 `std.math` has no `exp2` or `log2`**

  `from std.math import exp2, log2` fails, where upstream's `math.mojo`
  declares both.
  - `exp`'s `is_gpu()` arm returns `exp2(x * log2e)`, and `log`'s
    `is_nvidia_gpu()` arm calls `log2`. With the target predicates ported,
    those arms are omitted only for the missing functions.
  - Port both verbatim, then restore the two arms. A CPU target takes
    neither, so `assets/ok/math_exp.mojo` and `assets/ok/math_log.mojo`
    keep their output.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1825 `OwnedPointer` has no in-place `init_with` initializer or
  `deinit_with`**

  At `1.3.0.dev2026110105` `OwnedPointer(init_with=)` constructs its value
  in place, so the element need not be `Movable`, and `deinit_with()`
  destroys one whose element is not `Deinitable`.
  - The initializers that copy a value into the allocation are deprecated
    upstream.
  - Port both from the pinned `std/memory/owned_pointer.mojo`.
  - Probe: the bundled `other=` initializer copies through
    `Self(copy_value=other[])`, where the pin's body is `self = {init_with
    = lambda () -> Self.T: other[].copy()}`; respell it once `init_with=`
    lands.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1826 `Layout` names its element count `count`, where the pin's is
  `length` and `Layout` is `Sized`**

  `Layout[T](count=n)` and `layout.count()` are deprecated at
  `1.3.0.dev2026110105`. Upstream constructs one with `Layout[T](length=n)`
  and reads it back with `len(layout)`, and `ManagedAllocation` is `Sized`
  too.
  - Port the pinned `std/memory/alloc.mojo` surface: the `length=`
    initializer, `__len__`, and the `Sized` conformances. The `ef1d1adc4f8`
    pin removed `count=` and `count()`.
  - `assets-mojo-rejects.tsv` rows cite this entry, and the case
    `current-pointer-allocation` is `mojito-only` until it lands.
  - Respell the corpus's `count=` uses.
  - Probe: `String._alloc` and `_drop_ref` (`stdlib/std/string.mojo`)
    spell `count=` where upstream's spell `length=` and
    `_unsafe_unchecked_length=`.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1828 The plugin hooks name their math ops by string, where upstream's
  are `__enum` cases**

  `CurrentPlugin.unary_math_fn["sqrt", dtype, width]` and
  `binary_math_fn["pow", ...]` take a `StringLiteral` op, where
  `1.3.0.dev2026110105` declares `__enum _UnaryMathOp` and `__enum
  _BinaryMathOp` in `std.math` and spells the call `unary_math_fn[.sqrt,
  ...]`.
  - Port both enums and the hook signatures in `stdlib/std/_plugin/` and
    `stdlib/std/math/math.mojo`, and respell every call site.
  - `assets/ok/std_plugin_hooks.mojo` and
    `assets/ok/dtype_value_member_argument.mojo` are `ledgered` in
    `conformance/assets-mojo-rejects.tsv` until this lands.
  - Probe: at `ef5ce7a4dd`, `_UnaryMathOp` gains `case round`, and
    `SIMD.__round__()` is `@inline(.nodebug)` and first tries `comptime if
    case .some(f) = CurrentPlugin.unary_math_fn[.round, Self.dtype,
    Self.length]` outside the comptime interpreter. The bundled
    `__round__` keeps its `@always_inline("builtin")` `pop.round` body.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2011 The bundled `Error` omits upstream's `StackTrace` and its
  `_stack_trace` field**

  Upstream's `Error` holds `_stack_trace: Optional[StackTrace]` and
  answers `get_stack_trace()`. Mojito's holds only its `_error` message.
  - `StackTrace.collect_if_enabled` calls the compiler runtime's
    `KGEN_CompilerRT_GetStackTrace`, which `mojito-runtime` does not
    export, and holds an `ArcPointer[OwnedPointer[UInt8]]`.
  - The field changes the native `MjError` layout the runtime ABI fixes
    to one `MjString` (`docs/native-abi.md`, `rt_abi.rs`).
  - The `depth` keyword of `Error.__init__(String)` is kept and ignored.
  - Probe: `reflect[Error].field_count()` is `1`, where the pin's is `2`.
  - Probe: `e.get_stack_trace()` is "has no method", where the pin answers
    `None` with tracing off.
  - Probe: in R2996's harness (a plain `@always_inline` `f[k](x)` holding
    `comptime assert k < 3`, `var s = x`, the shape, and m `s += x`,
    called from `gen[n]`), `var e = Error()` then `raise e^` in an `if`
    keeps `f` at the pin even at m = 0, and Mojito prices it 17: the
    field's `Optional[StackTrace]` is the likely difference.
  - Found while landing R1938 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2612 `String(*args)` writes into an unsized `String`, where the
  pin reserves the written length first**

  Problem: `String(1234567890, 1234567890, 1234567890)` has capacity 48
  here and 32 at the pin.
  - Upstream's `String.__init__[*Ts: Writable]` sums
    `_TotalWritableBytes` over the arguments and builds
    `String(capacity_bytes=total)` before writing, so a result over
    `INLINE_CAPACITY` gets one buffer of its own length.
  - The bundled body (`stdlib/std/string.mojo`) writes into `String()`
    piece by piece, so the inline String spills at 24 bytes and doubles to
    48.
  - The fix ports `_TotalWritableBytes` (a `Writer` that only counts) and
    the pre-sized constructor body.
  - A result that fits inline already agrees: `String(12, "ab")` has
    capacity 23 on both.
  - Found while landing R2603 (2026-11-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Packaging, Artifacts, And Developer Tooling

Track: `tooling`.

- [ ] **R3490 A `cargo` command beside a smoke or focused run fails its
  native fixtures**

  Problem: `scripts/smoke` and `scripts/focused` run `target/debug/mojito`,
  built with `backend-pliron`. A plain `cargo build` or `cargo run` in the
  same tree replaces it, and each native fixture still to run fails with
  "this mojito build lacks the `backend-pliron` feature".
  - The loop then takes the failures for the last task's, and spends a repair
    session on them.
  - Cause: both scripts run the shared path, `BIN` in `scripts/tierlib.py`.
  - Lever: after the build, copy the binary to a path of the script's own
    (`target/smoke/`) and run that. Take the copy only once its build is known
    to be the one with the feature, and check that the copy still finds the
    bundled library and the runtime archive.
  - Seen after R3440 (2026-12-23): another session's `cargo run` swapped the
    binary 100 s into the run, and 33 fixtures failed. A run with nothing
    beside it passed on the same commit.
  - Done when a smoke run passes with a plain `cargo build` started during it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R530 `benchmarks/compile/tuple.mojo` is not valid Mojo**

  Problem: the pin rejects the benchmark (`p[0]` against `__getitem__[i: Int](self)`, and a non-`Deinitable` field), and Mojito now rejects it too.
  - `compiler_test::discovery_scan_matches_the_checked_arena` dropped it from its list.
  - Rewrite it in the pin's spelling (`__getitem_param__`, a `Deinitable` bound) and restore it.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R145 The corpus sweeps no longer run in the overnight gate**

  Problem: the two generated pliron manifests and their coverage ratchets
  now only move when someone runs `scripts/check-pliron-heavy` by hand, so a
  regression in them can sit unnoticed for days.
  - They moved out of the gate on 2026-09-12, after the OOM killer took the
    parity harness: the sweeps in `tests/heavy/` peak at several gigabytes
    each and nextest ran them beside each other.
  - `support::compile_jobs` now sizes each sweep's fan-out against
    `MemAvailable` rather than the core count, so one sweep alone is safe.
  - What is missing is scheduling, not safety: a way to run the heavy lane
    unattended when the machine is otherwise idle, and to surface its result
    where the morning triage already looks.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R146 Naming the bundled stdlib with `-I` breaks every program**

  Problem: `mojito run -I stdlib FILE` fails with `'Pointer[T,
  MutUntrackedOrigin]' value has no attribute 'alloc'` even for a program that only prints, and
  so do the legacy flat facades (`from list import List`) that `-I stdlib`
  exists to serve.
  - `stdlib/std/memory/alloc.mojo` keeps the one sanctioned
    `Pointer[T, MutUntrackedOrigin].alloc` crossing (R2447), allowed only when
    `is_bundled_stdlib_source` in
    `crates/mojito-checker/src/checker/overload_support.rs` says the file is
    bundled.
  - That check, and its sibling `is_bundled_collection_source`, compare the
    source path for byte equality with `bundled_root()`, which is the
    un-normalized `CARGO_MANIFEST_DIR/../..`.
  - A relative `-I stdlib` or a canonical absolute path loads the same file
    under another spelling, so the exemption is lost. Only the literal
    `crates/mojito-module/../../stdlib` spelling runs.
  - The fix is to canonicalize both sides once (or key on module identity
    rather than path). The same comparison gates `--stdlib PATH`, so check a
    copied root with it.
  - The default run with no `-I` is unaffected, which is why
    `tests/flat_stdlib_test.rs` passes.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R147 Compile-time performance**

  Problem: Hello World is 1.5 s release / 7.9 s debug on the reference
  machine (`docs/performance.md`), and the first checker pass over the
  prelude is now most of it.
  - `explicit_destroy` re-derives deinitability per struct per pass.
  - Only then cache the elaborated/checked stdlib across processes.
  - R149 is a named cost under the same goal.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R151 Feature and target options**

  Goal: checked CLI/build configuration recorded in artifacts and
  diagnostics.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R152 Compiled package artifacts**

  Goal: a versioned `.mojoc` representation (modules stay non-first-class).
  - Per-directory resolution order: source package, `.mojoc`, source module,
    legacy `.mojopkg`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R153 Debugging metadata and inspection**

  Goal: stack/source diagnostics, MIR inspection, and debugger-oriented
  value rendering.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R154 Testing tools**

  Goal: Mojito-native assertions, expected-error tests, and
  differential-harness integration.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R3075 Building the std package peaks at 275 MB**

  A cold `MOJITO_CACHE_DIR` makes any command build the package first, so a first
  `check` of `benchmarks/compile/empty.mojo` peaks at 275 MB and takes 4.9 s,
  against 54 MB and 0.02 s warm (release, 2026-12-30). It was 363 MB and 8.4 s
  while the check ran in rounds (R3590).
  - Probe: the check works on its own clone of the linked statements
    (`expanded = stmts.to_vec()`, `crates/mojito-checker/src/checker.rs`)
    while `build` keeps `linked` (`src/package.rs`).
  - Probe: after lowering, `build` holds the checked tree, a clone of
    every function (`program`), and a second lowering of the whole library
    (`packaged_units`).
  - Upstream's eb7bbd966 frees each statement's expression tree once it is
    emitted, which shrank `std`'s parser memory from 19.5 to 13.9 MiB.
  - Name what holds the peak first (a heap profiler, or RSS logged at each
    `timing` span). Then free each structure once the build has used it.
  - Done when the cold-cache peak is measurably lower, with the
    before and after recorded here or in `docs/usage.md`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3076 A compile keeps the checked tree alive while the program
  runs**

  `CompiledProgram` holds the checked program beside its module
  (`src/compiler.rs`), and `run_program` runs the VM with it alive
  (`src/main.rs`). It holds no MIR since R3508.
  - After lowering, only declaration facts are read from the checked
    program: warnings, overloads, constants, and conformances
    (`src/package.rs`). Its body tables (`CheckedTables`) are not.
  - Probe: `stdlib_heavy.mojo` peaks at 181 MB warm, but its own program is
    9 functions, so the elaborator's output sets that peak, not the
    tree. The saving grows with the program's own size. Measure it on
    the largest `assets/ok` fixture before and after.
  - Lever: split `CheckedProgram` into declaration facts that stay and body
    tables that drop after lowering, and give each stage its input by value
    once nothing else asks for it. The CLI's `emit-mir` and inspect paths
    must ask for their view before it is dropped.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R157 Distribution reproducibility gate** *(last)*

  Goal: the release check rebuilds, tests, documents, and reproduces
  conformance from the crates.io archive alone.
  - It stays last whatever else moves.
  - Depends on every other entry in this track.
  - Model: Opus, Planned.

- [ ] **R439 The VM runs `format` about fifteen times slower than the Rust
  formatter it replaced**

  Problem: 10,000 `"{} and {}".format(i, "x")` calls take 35.6 s in a
  release build, against 2.3 s before `format` became the bundled Mojo
  port.
  - Each call parses the template in interpreted Mojo; an
    `Optional[Int]` round trip alone costs about 0.13 ms in the VM.
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Code Organization Follow-Ups *(behavior-preserving)*

Track: `code-org`.

The module splits (`docs/symbol-map.md`) removed every file over 3,000
lines. The rest needs semantic extraction, not line moves.

- [ ] **R158 Shrink the 2 kloc band** *(standing)*

  Split these further only along a cohesive seam, while touching them:
  - `checker/traits.rs` (2,629), `mojito-emit/src/stmts.rs` (2,595),
    `checker/inference.rs` (2,520), `checker/statements.rs` (2,471),
    `ast.rs` (2,464), `checker/type_resolution.rs`
    (2,395), `checker.rs` (2,232), `vm/machine/load.rs` (2,146),
    `checker/declarations.rs` (2,118).
  - Depends on nothing. Split one of these only while touching it for
    another task.

- [ ] **R692 An interior invalidation's `include_base_generation` has no
  producer**

  Problem: no checked fact sets `InteriorInvalidation::include_base_generation`
  since R685 stopped a `Dict` lookup from replacing its `value` generation,
  yet the flag still rides through `mojito-checked`,
  `mojito.interiors_invalidate`, the text format, and the interior analysis.
  - Delete the flag end to end, with the package format bump that removing a
    required field needs.
  - Found while landing R685 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R3822 A display bound to a struct's `Span` parameter does not solve the
  origin in the parameter's type**

  `Win[[4, 5]].size()` over `struct Win[c: Span[Int, _]]` stops with "failed to
  infer parameter 'mut' of parent struct 'Win'". The pin runs it.
  - A function's parameter solves it (`size[[1, 2, 3]]()` in
    `assets/ok/span_parameter_from_list_display.mojo`).
  - Probe: `Win[c=[1, 2, 3]]()` with the origin declared
    (`[mut: Bool, //, o: Origin[mut=mut], c: Span[Int, o]]`), and a method of it
    whose default reads `len(Self.c)`.
  - Lever: a function's bracket solves the origins of a converted argument, and the
    two sites that report the parent struct's do not
    (`checker/origins/construct.rs`, `checker/method_calls/statics.rs`).
  - Found while landing R3816 (2026-12-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

## Task Lifecycle Policy

`roadmap.md` is the only task list: no parallel todo file, no retained
completed tasks.

- Unfinished work is an unchecked, outcome-oriented task in **Ordered
  Work**; design detail lives in plans or `docs/notes/`.
- A task we decide not to do is not left unchecked here. Move it to
  `docs/non-goals.md` with the reason and the condition that would reopen
  it.
- A task is complete only when implementation, focused positive and negative
  coverage, documentation, and `scripts/check` agree. In the same change,
  delete it here (no other entry moves or changes) and record the outcome in `docs/features.md`,
  `CHANGELOG.md`, and (for design invariants) `docs/architecture.md`.
- Rewrite partially completed tasks so only the remaining outcome is stated;
  prefer one checkbox per independently demonstrable outcome.

## Entry Style

Every entry is written for a human reader who has not seen the code.

- One problem per checkbox. Its first sentence states the issue to fix. An
  item we are not going to fix does not belong here at all — it belongs in
  [`docs/non-goals.md`](non-goals.md).
- One session's work per checkbox. An entry is a task `scripts/claude_loop.py`
  hands to one session, and the session's only way to finish it is to delete
  it. Work that needs several sessions is several checkboxes, chained by
  their Depends bullets. Never file an entry that is "not one session's
  work". A session that cannot finish its entry deletes it and files what
  remains the same way, rather than rewriting it as one larger "what
  remains" entry.
- Details follow as short bullet points: the symptom, the workaround, the
  cause or the lever, and the file or test that pins it.
- No run-on sentences and no semicolon chains. If a thought needs a
  semicolon, it is two bullets.
- Code spellings appear only where the reader must go look
  (a file, a test, a diagnostic text, an example line).
- A residue list from a finished task becomes one checkbox per cause, not
  one paragraph and not one checkbox per site: the shapes and sites a cause
  reaches are that checkbox's probe bullets.
- A failure the task's own change causes is fixed in that task, never filed.
- Exception: every change that needs an `MJRT_ABI_VERSION` bump shares
  one checkbox, so the native runtime ABI is bumped once for all of them.
- Every entry is `- [ ] **R<n> Title**`, with `R<n>` reserved by
  `scripts/roadmap.py new-id`. Never renumber an entry, never reuse an ID,
  and never cite an entry by its position.
- Put an entry in the track that owns its fix, at the position its impact
  earns. Dependencies do not constrain position: the work order puts a
  prerequisite first wherever it sits.
- An entry that cannot land until something outside Mojito happens, such
  as a Pliron release, carries one **Waits on** bullet naming that event,
  immediately before its Depends bullet. `scripts/roadmap.py` keeps it,
  and every entry that depends on it, out of the work order, so
  `scripts/claude_loop.py` never hands it to a session;
  `scripts/roadmap.py waiting` lists them. Delete the bullet when the
  event happens. Never use it for Mojito work: that is a Depends bullet.
- Every checkbox carries exactly one **Depends on** bullet, immediately
  before its **Model:** bullet: the IDs it needs, each with a short reason
  if one helps, or `Depends on nothing.` Name an ID in that bullet only as a
  dependency. A track's last entry may say `Depends on every other entry in
  this track.`
- Landing an entry deletes it and edits nothing else in this file: a
  Depends bullet that names a landed ID stays as it is.
- Run `scripts/roadmap.py lint` after editing this file. It checks IDs,
  tracks, the Depends and Model bullets, and dependency cycles.
- Every checkbox carries a **Model:** bullet — a complexity estimate, never a
  sort key — whose value is exactly `Opus, Planned` or `Opus, Not Planned`,
  and nothing else. Planned means the entry needs a plan before code: work
  that changes a contract, spans phases, or has no named lever. Not Planned
  means it is taken as-is: work whose site and rule are both known. Any
  rationale goes in its own bullet before the Model bullet.

## Working Rule

1. Start with a self-hosted library or small user-facing acceptance case.
2. Record the current failure with a focused test.
3. Implement the smallest compiler change that makes the program honest.
4. Add positive and negative coverage at the owning compiler phase.
5. Run `scripts/check` before marking the task complete.
