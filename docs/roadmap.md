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

Next free ID: **R2889**.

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

- [ ] **R2876 The elaborator spells a homogeneous collector's
  `VariadicList` operand by its template name**

  A spread call's collector operand keeps the template's struct name,
  `VariadicList[true, …, String, true]`, while the instance's parameter is
  spelled by the instance's name, `VariadicList$mono$Vtrue$TString$Vtrue`.
  Upstream has one type for both.
  - The lowered splice (`analysis/inline_parametric/lowered.rs`) keeps
    such a call, since storing the operand into the parameter's storage
    fails `pop.store` verification (`verify::accessible_as`).
  - Probe: `assets/ok/bracket_function_application.mojo`'s
    `Writable.write_to$mono$TPoint$TString` keeps its call of
    `Array$mono$TString$V1.__init__…__list_literal__`, whose operand
    `%r215` is spelled `VariadicList`.
  - Admitting such a call in `entry_bindings` fails verification in
    eight `assets/ok` fixtures: this one, `print_library_keywords`,
    `repr_library_function`, `string_format_declared`,
    `where_refined_bound_members`, `writable_extra_write_to_overload`,
    `writable_string_writer_type`, and `writable_trait_library`.
  - Fix: respell the collector's type to its instance in the elaborator
    (`crates/mojito-native/src/native/mono/spread.rs`), as it respells
    every other struct type.
  - Found while landing R2871 (2026-12-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2878 `canonicalize` re-walks a whole lowered body every round**

  Since R2871, `assets/extensions/ok/union_many_cases.mojo` compiles in
  78 s in release, against 69 s for the slot-form pipeline. The added
  time is in the concrete pipeline's `automatic-inline`.
  - Post-elaboration takes 13.8 s against 4 s. Most of it is the nested
    `canonicalize` the inliner runs after each splice, in `hlcf` and
    `forward_copies`.
  - Each `hlcf_patterns` round, and each `canonicalize` round around it,
    recounts every register's reads and definitions over the whole body
    and allocates per-register tables. A lowered body has more registers
    and instructions than its slot form, and the 256-case dispatch takes
    many rounds.
  - Post-elaboration grows 14× from a copy of the fixture cut to 64
    cases to the full 256, against 6× before.
  - Fix: follow upstream's greedy pattern driver, which keeps a worklist
    of changed ops and their users rather than rescanning the function.
  - Found while landing R2871 (2026-12-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2883 `lower-memory` cannot address a field of a struct applied to a
  symbolic type pack**

  `MirDeclarations::field_types` answers no struct whose pack argument is
  still a spread (`Tuple[*Ts]`), since its field count waits on the pack,
  so a generic body reaching such a field keeps its slots.
  - Upstream's `Tuple` holds one field, the `!kgen.pack` of its element
    types, so `LowerLIT` addresses it with one `kgen.struct.gep` before
    elaboration and an element at a parameter index after it.
  - Probe: `assets/ok/pack_struct_pair.mojo`'s `Pair.__init__` and
    `Pair.__copyinit__` ("place.load of a field of `Tuple[*Ts]`, which
    declares none", the reason `lower_parametric_functions_memory`
    refuses the body for).
  - Probe: the same body's inlined `Tuple.__copyinit__` storage
    (`Tuple.__copyinit__$$lambda$…$__storage[*Ts]`) and
    `VariadicPack[…, *Ts]`, in `assets/ok/pack_struct_inferred_args.mojo`.
  - Probe: `assets/ok/forwarded_callable_binder_argument.mojo`'s `V.red`,
    a struct applied to the residual `SIMDLength(n // 2)`.
  - About 130 refusals in a third of the corpus (2026-12-06).
  - Found while landing R2880 (2026-12-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2884 `lower-memory` cannot address a pack element whose index is a
  parameter it reads as a register**

  A heterogeneous pack's element (`tuple[0]` on `Tuple[Int, Bool]`) is a
  `Proj::Index` of a register, which `lower-memory` addresses only when
  the register is a constant it reads, so a body whose index register is
  defined otherwise keeps its slots.
  - Upstream's `lit.ref.pack.get` takes the index as a parameter
    attribute, which elaboration closes, never a run-time value.
  - Probe: `assets/ok/explicit_transfer_convention.mojo`'s `main`
    ("ref.make of a heterogeneous pack's element by a run-time index").
  - Probe: `assets/ok/pack_struct_pair.mojo`'s `main`.
  - Probe: `assets/ok/generic_struct_tuple_field.mojo`'s `Keeper.__init__`,
    `assets/ok/pack_drop_names_element_destructors.mojo`'s
    `Holder.__init__`, and `assets/ok/pack_struct_inferred_args.mojo`'s
    `wrap`.
  - 36 refusals in a third of the corpus (2026-12-06).
  - Fix: spell such an element as an index attribute, as R2880 spelled a
    `field_ref` at a parameter index (`FieldIndex`), and lower it to a GEP
    at that index.
  - Found while landing R2880 (2026-12-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2885 `lower-memory` runs after the pre-elaboration pipeline, at
  both seams**

  The pipeline still runs on slot-form bodies, where upstream runs it after
  `LowerLIT`, so the last step of M8 of
  [`docs/memory-lowering-plan.md`](memory-lowering-plan.md) is open.
  - Fix: run `analysis::lower_program_memory` before
    `pre_elaborate_program` in `Compiler::elaborated_mir`.
  - In the same change, lower each package body in
    `analysis::finish_package_drops`, after `lower_lit`, with a one-body
    form of `mir::lower_parametric_functions_memory`.
  - The two land together. The lowered splice binds only lowered callees
    and the slot-form splice only slot-form ones, so either change alone
    leaves program calls into `std` unspliced.
  - Probe: the program move alone changes 52 fixtures' run output
    (2026-12-06). About 50 `assets/type_error` fixtures report a
    constraint in the `std` callee left uninlined, not in `main`
    (`simd_bool_mask_mod.mojo` names `SIMD.__mod__`).
  - Probe: with the move alone, `assets/ok/llvm_intrinsic_shuffles.mojo`
    fails the pin's immarg rule, since `slice` keeps its call of the `std`
    `Int64.__init__`.
  - Probe: with the move alone, `assets/ok/pointer_mlir_values.mojo`'s
    `read` keeps its call of `Pointer.__init__`.
  - Probe: the package-seam lowering alone fails 581 fixtures
    (2026-12-06), mostly by R2886 and R2887. The rest are program bodies
    that no longer splice a `std` callee.
  - Probe: a lowered caller splices a generic callee whose instance reads
    a compile-time parameter the caller's `remove-unused-params` removed.
    `std`'s `bit_width_of[dtype]` removes its `$_mlir_value_target`, which
    the instance of `bit_width_of[type]` it calls reads ("removes
    parameter slot 2 of `bit_width_of@decl1`, which it reads", under the
    debug build's per-pass verifier). A caller of both forms leaves such a
    callee to the slot form today.
  - Probe: `assets/ok/reflection_source_location.mojo` fails at HEAD
    ("deinit receiver destroys … of memory-only type T") and passes with
    the program move.
  - Depends on R2886, R2887, and R2888.
  - Model: Opus, Not Planned.

- [ ] **R2886 A lowered `Tuple.__getitem_param__` instance keeps a pointer
  to a runtime pack**

  With package bodies lowered at the seam, each instance of
  `Tuple.__getitem_param__` (`self.storage[index]`) holds a
  `!kgen.pointer<$pack[…]>` register, which the verifier rejects as
  ABI-only.
  - Upstream's `Tuple` holds one `!kgen.pack` field, whose element at a
    parameter index the elaborator addresses once the index closes.
  - Probe: lowering package bodies in `finish_package_drops` fails 324
    fixtures this way (2026-12-06), among them
    `assets/ok/bracket_capitalized_module_constant.mojo` ("register r4
    retains ABI-only RuntimePack type `!kgen.pointer<$pack[Int, Int]>`").
  - Probe: dozens more fail as compile-time applications over such an
    instance (`Tuple.__init__`, `$comptime$M$module`).
  - Related: R2883 and R2884 are the program seam's refusals of the same
    pack storage.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2887 A lowered package body's storage destroy names no
  destructor**

  With package bodies lowered at the seam, a drop the lowering makes a
  storage destroy keeps no destructor name, and the verifier rejects it
  ("storage destroy of `String` names no __deinit__, not its __deinit__
  `__module$std$string$String.__deinit__`").
  - The program seam's bodies name theirs: their pipeline names
    destructors and constructors again after each splice.
  - Probe: 84 fixtures fail this way for `__deinit__`, 28 for a move's
    `__moveinit__`, and 2 for a copy's `__copyinit__` (2026-12-06).
  - Probe: `assets/extensions/ok/container_owning_family_apis.mojo`
    (`StringDict.__setitem__`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2888 The lowered inline splice takes only a direct call**

  `inline-parametric`'s lowered form splices a `call` alone. A resolved
  `call.method`, a checked subscript's accessor, a subscript store's
  setter, and a call through a closure the caller makes stay calls in a
  lowered caller, where the slot form splices each.
  - Upstream's resolved method call is a direct call of the method, which
    `inlineGeneratorCall` splices as any other.
  - Probe: with `lower-memory` before the pipeline,
    `assets/type_error/simd_bool_mask_mod.mojo`'s `main` keeps
    `call.method SIMD.__mod__` for `m % m`.
  - Probe: `tests/mir_passes/inline-parametric/generic_method.mir` and
    `generic_struct_method.mir`, lowered with `opt --pass lower-lit --pass
    lower-memory`, keep their `call.method`.
  - Fix: bind a resolved `call.method`'s receiver as a `call`'s operand 0,
    as `inline_parametric.rs`'s `inlinable` does, and the accessor and
    setter calls likewise.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2874 M9: `lower-lit` keeps slots, where upstream's `LowerLIT`
  lowers memory**

  M9 of [`docs/memory-lowering-plan.md`](memory-lowering-plan.md).
  - `lower-memory` becomes part of `lower-lit` at both seams, which R2885
    already lowers.
  - Delete the slot forms of `sroa`, `mem-2-reg`, `stack-reuse`, and the
    inliner's binding.
  - The `tests/mir_passes` harness runs `lower-lit` on a slot-form case,
    and expectations are re-blessed and reviewed.
  - Probe: the elaborator's spills, captures, and lifecycle calls
    (`specializer.rs`), its collector reads (`spread.rs`), and
    `substitute.rs` still write slot forms into an instance of a lowered
    body, which `mir::lower_residual_memory` lowers at the instance's
    end. Each writes lowered ops once no body reaches it in slot form.
  - Update `docs/architecture.md` and `docs/symbol-map.md`.
  - Depends on R2873, R2879, R2880, R2881, R2882, R2883, R2884, R2885.
  - Model: Opus, Not Planned.
- [ ] **R2167 With the pre-elaboration pipeline off, an intrinsic's
  immediate operand reaches Pliron as a load of a slot**

  With `MOJITO_PRE_ELABORATION=0`,
  `assets/ok/simd_slice_insert_split_interleave.mojo` runs on the VM but
  fails LLVM verification natively ("immarg operand has non-immediate
  parameter"), where a fresh `mojo run -O0` at the pin runs it.
  - Every subvector intrinsic in the fixture fails the same way: nine
    `llvm.vector.extract` / `llvm.vector.insert` calls, each taking its
    index as `load i64, ptr …`. The index is `Int64(offset)`, passed
    through `llvm_intrinsic[…](self, value, Int64(offset))`
    (`stdlib/std/simd.mojo`).
  - The pin's evidence: a fresh `mojo build -O0 --emit llvm` of the fixture
    stores all three `llvm_intrinsic` arguments into slots
    (`store i64 2, ptr %178`), but its intrinsic call takes the values
    themselves (`… <2 x i32> %261, i64 2)`). So the pin binds an inlined
    callee's register-passable arguments as values, and at `-O0` the slots
    are only debug shadows. Mojito reads the argument back out of its slot.
  - Lever: find where Mojito's pipeline-off build routes the operand
    through memory, either `always-inline`'s splice of `llvm_intrinsic` or
    its operand pack. Bind the operand as its value there, as the pin does.
  - Ruled out on 2026-11-26: appending the pin's guaranteed `SROA`,
    `Mem2Reg`, and `Canonicalizer` after `always-inline` in
    `MANDATORY_PIPELINE` leaves the load. So does running the pin's
    every-level pre-elaboration passes (`EliminateDeadSymbols`,
    `InlineParametric`) over the program, though the bundled package is
    precompiled without them. The pin's levels are recorded in
    `docs/pre-elaboration-optimization-plan.md` §What Mojo does.
  - Also seen: `Mem2Reg` directly after `lower-arg-conventions`, as the
    pin runs it at every level, makes concrete MIR fail to verify: a
    value of `Span$mono$Vfalse$TPointer$UInt8` is bound to a slot of
    `Span$mono$Vfalse$TPointer$Vfalse$UInt8` in `len` and
    `Array.__init__`, for `UInt8`, `Int32`, `Float32`, and `Int`. Re-probed
    on 2026-11-27 with R2628 landed: the elaborator unifies nothing now,
    and the two spellings remain, so unification was not their cause.
    They differ in the nested `Pointer` argument's `mut` slot, closed
    `false` in the slot's type and erased in the value's instance symbol,
    for a pointer whose `ImmStaticOrigin` decides it; which spelling
    erases a slot an origin decides is the question to answer first. Do
    not add that pass here.
  - Probe: the fixture above with `MOJITO_PRE_ELABORATION=0` and
    `--backend pliron`, or `mojito compile --backend pliron --emit ll`,
    whose verifier error lists each failing call.
  - Probe: `assets/ok/simd_abi_crossings.mojo`,
    `simd_bitwise_reductions.mojo`, and `simd_dynamic_shuffle.mojo` fail
    the same way, as does `simd_pow_dunders.mojo` (`llvm.is.fpclass`),
    and so does `print(Float64(2) ** Float64(0.5))`.
  - A pin probe must compile a fresh copy of the source: `mojo` caches
    compilations.
  - Found while landing R2160.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2073 `stack-reuse` has no `optimizeReadOnlyMemory`**

  Upstream's `StackReuse` ends by promoting a non-escaping stack
  allocation stored once from a `pop.array` parameter constant of scalar
  elements, at least `kgen-stack-reuse-promote-to-global-threshold` bytes,
  to a `pop.global_constant`, but MIR has no global constant a slot's
  readers could load from.
  - The gap is the representation: `MirInstr::ParamListAddress` is the
    only program-wide constant array, and only a parameter list's.
  - Probe: a function storing a large compile-time `InlineArray` of
    `Int` into a local and only reading it keeps the slot and its store
    in concrete MIR.
  - The M4 port of `StackReuse` (`analysis/stack_reuse/lowered.rs`) left
    it out for this gap; the peephole belongs at the end of that form.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1429 An erased (`_REMOVED_ARG`) instance spells a capturing
  callable type argument without its environment, so `automatic-inline`
  splices a slot type its caller's disagrees with**

  A display of a capturing lambda, `[lambda {var c^} -> Int: c.bump()]`,
  stops at the post-elaboration verifier: the caller declares its slot
  `Array[def() capturing[] -> Int, 1]`, and the inlined `Array`
  constructor, an instance with its size argument removed, types it
  `Array[def() -> Int, _REMOVED_ARG]`.
  - Both print the pin's output with `AUTOMATIC_INLINE` removed from
    `post_elaboration.rs`, on both backends; bisected to `dce3b374`
    (R1271).
  - Lever: keep the callable type argument's `capturing` environment in
    the erased instance's types (`mono/substitute.rs`), so the splice
    types the slot as its caller does.
  - Probe: `assets/ok/function_value_array_display.mojo`,
    `function_value_array_element_binding.mojo`, and
    `shadowed_local_callable_call.mojo` stop at the same verifier, an erased
    `Array[def(Int) -> Int, _REMOVED_ARG]` slot declared `Array[def(Int)
    thin -> Int, 2]`, the `thin` marker lost as the environment is
    (failing at 6831b3df and before R662).
  - Probe: `assets/extensions/ok/template_served_iterable_def.mojo` stops
    there too, a `_DictKeyIter` slot typed with `_REMOVED_ARG` arguments
    its caller declares concretely.
  - Found while landing R1427 (2026-10-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1343 `Conforms` and `ConformsPack` are one proposition upstream**

  Upstream's `#kgen.type_conforms_to_trait` takes a type or a type list,
  and `TypeConformsToTraitAttr::get` splits a list into an `and` of single
  tests, folds an empty one to `True`, and unwraps a one-element one;
  Mojito keeps two `GenericConstraint` variants.
  - The split survives because a `ConstraintOperand::Param` does not say
    whether its binder is a pack, so the reader cannot tell
    `conforms_to(T, X)` from `conforms_to(Ts.values, X)`.
  - Lever: one `Conforms` whose operand carries that kind, normalized as
    upstream's `get` normalizes it, with MIR text reading
    `conforms_pack` as the merged form.
  - Probe: `tests/mir_passes/inline-parametric/conforms_pack_concrete.mir`
    holds a `conforms_pack` over a bound list, which upstream would hold
    as an `and` of two single tests.
  - Found while landing R1096 (2026-10-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1468 `MirDeclarations::copy_is_identity` does not hold of a thin
  function value**

  A `def(...) thin` value is a bare code pointer, trivially
  register-passable as upstream's thin function value is, but
  `MirDeclarations::copy_is_identity` (`mojito-mir/src/mir.rs`) answers
  false for every `TyKind::Func`.
  - `canonicalize`'s `forward_copies` therefore keeps a `value.copy` of
    one, and `mem-2-reg` admits a thin function's slot by a test of its
    own (`thin` in `Facts::candidate`, `analysis/mem2reg.rs`).
  - Lever: answer true for a `TyKind::Func` whose environment is
    `CallableEnvironment::Thin`, then drop `mem-2-reg`'s own test; check
    that the `TrivialRegisterPassable` conformance answer beside it and
    Pliron's `copy_is_identity` users (`lower/support.rs`,
    `lower/instr.rs`) still hold for the two-word function value.
  - Probe: `def apply(f: def(Int) thin -> Int, x: Int) -> Int: return
    f(x)` called with a nested `def` keeps a `value.copy` of the
    parameter's `place.load` feeding the `call.indirect` in `emit-mir`'s
    `apply`.
  - Found while landing R1344 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1469 The inliner binds no function value passed to a run-time
  `def(...)` parameter**

  A `nodebug` callee taking a run-time `def(...)` parameter is never
  inlined at a call passing it a function or a closure, where upstream's
  inliner substitutes the value for the parameter.
  - `MirDeclarations::drop_runs_no_code` (`mojito-mir/src/mir.rs`) answers
    false for every `TyKind::Func`, so `Inliner::bindings`
    (`analysis/inline_parametric.rs`) finds no `read` binding for a
    function constant or a closure of reference captures, though neither
    destroys anything.
  - A closure argument's `capture_accesses` are refused too: only a
    compile-time callable binder's closure is one `instantiated_callee`
    accepts (`accessed_through`).
  - So `canonicalize` never sees the call through the parameter, and its
    fold of a call through a closure of reference captures is reached
    only by a compile-time callable binder.
  - Probe: `run_thin(double, 2)` over `@always_inline("nodebug") def
    run_thin(f: def(Int) thin -> Int, x: Int) -> Int` keeps its call in
    concrete MIR, even with `f` unused.
  - Probe: `apply(double, 5)` over `@always_inline def apply[F: def(Int)
    -> Int](f: F, x: Int) -> Int: return f(x)` keeps its call (`mojito opt
    --pass inline-parametric` over pipeline-off `emit-mir`); once inlined,
    the bound's `__call__` requirement call on `double`'s inflated type
    folds to `double`'s direct call (`direct_from_inflated_bound_call`). `apply(Counter(10), 5)` keeps
    its call too, `Inliner::inlined_blocks` declining it, where
    `witness_of` would fold the call to `Counter.__call__`.
  - Probe: `run_it(get, 1)` over `@always_inline("nodebug") def
    run_it[F: def(Int) -> Int](f: F, x: Int) -> Int: return f(x)` and a
    capture-list `def get(y: Int) {k} -> Int` keeps its call; once
    inlined, `canonicalize` folds the call through the closure to
    `get`'s method call on its storage
    (`tests/mir_passes/canonicalize/indirect_closure_storage.mir`).
  - That case's input no longer loads ("closure environment … binds
    neither a leading reference parameter nor a leading `read` one");
    rebuild it and re-bless its `.expected`, which predates R1837's
    storage `literal.materialize` and `struct.create` pair.
  - Found while landing R1345 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2057 `automatic-inline` prices `String(call_location())` far
  above the pin's bound, so it keeps a call the pin inlines**

  An undecorated `def notinl() -> String: return
  String(call_location())` called from `main` reports its own body's
  `call_location()` here, where the pin's `AutomaticInline` inlines it
  and reports the call in `main`.
  - `inline_cost` prices `notinl` at 104 against
    `AUTOMATIC_INLINE_SIZE_BOUND` 47, the pin's under its threshold of 50.
  - Of that, the spliced `call_location` costs 32 (a `kgen.source_loc`,
    three conversions, and `SourceLocation.__init__`), and the bundled
    `String.__init__(*args: Writable, sep, end)` 45.
  - A body returning `call_location().line()` costs below the bound and
    inlines, as at the pin.
  - The same gap prices `inline-parametric`'s cleaned bodies above the
    pin's: an `@always_inline` body of 31 `s += x` statements costs 96
    here once cleaned, each `SIMD` dunder splice leaving its field reads
    and `struct.create`, where the pin inlines it and keeps one of 32.
  - Probe: an `@always_inline` `f(x)` holding `var r = R(x)` and `try: s
    += r.nxt()`, `except: pass`, over an `@always_inline("nodebug")`
    `nxt(self) raises StopIteration` returning `W[1](self.end).get()`,
    costs 25 here after cleanup and 10 at the pin.
  - Second-run probe: a plain `@always_inline` `leaf` holding n
    `sink(W(x + i))`, `W(x)` being `var s = 0; s += x + 1; return s`,
    called from a plain `gen`. The pin inlines it up to n = 6 and keeps it
    from n = 7. Mojito keeps it from n = 4, pricing it 50 at n = 4 and 86
    at n = 7 against the bound 32.
  - There a cleaned `W` costs 10 here (`d2s(x) = e1(x) + e1(x + 1)` 13),
    and its splice adds about 7 to `leaf`. The flips imply about one
    operation beyond the call at the pin. Probably `0 + y` and the
    `struct.create`/extract pairs around `Int` arithmetic stay unfolded
    here (compare R2079).
  - The same series with `nodebug` `other(x)` holding `sink(d2s(x))`
    flips at the pin between 2 and 4 calls.
  - Lever: calibrate both against the pin's operation counts after its
    canonicalizer, as `INLINE_SIZE_BOUND` was.
  - Found while landing R1979 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2078 `canonicalize` lacks the pin's `IfToSelect`, whose match is
  unknown**

  The generator `Canonicalizer` registers `IfToSelect` beside
  `EmptyIfToSelect` and `IfYieldSelect`, which landed, and the pin's
  stripped binary shows only its name.
  - Shape: arms of speculatable ops (`a + 1` and `b * 2`) end in a
    `select` at the pin.
  - `hoist-trivial-invariants` explains that shape after elaboration, so a
    difference could show only before it, in `inline-parametric`'s costs.
  - Lever: a pin probe whose pre-elaboration size is observable, such as
    an `@always_inline` callee at the inline bound with speculatable arms,
    or a disassembly of the pattern's `matchAndRewrite`.
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2079 `canonicalize`'s `foldTrivialStructCopy` needs each extract
  read once**

  `StructFolds::trivial_copy` (`analysis/canonicalize.rs`) folds a
  `struct.create` of a value's extracted fields to that value only when
  each extract is read once, so two re-creations of one extract both stay,
  where upstream's SSA fold replaces each.
  - Probe: `use_same(c, a)` calling the `@always_inline`
    `pick(c, a, b) = a if c else b` as `pick(c, a, a)`
    (`assets/ok/if_to_select.mojo`) keeps `select` over two
    `struct.create`s of `a`'s storage until the pipeline's last `cse`
    merges them, so `c` is never removed before elaboration, where the pin
    defines `use_same` with `c` as `_REMOVED_ARG`.
  - Lever: drop the read-once rule for a register-passable trivial
    container (`MirDeclarations::copy_is_identity`), whose copies are one
    SSA value upstream.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2103 `inline_cost` prices a fresh splice of `==`, a direct
  `__bool__()`, or a mask condition unlike the pin**

  Before cleanup, the pin prices these `Bool`-producing comparisons
  differently from `CostWalk` (`inline_parametric.rs`), so the first
  `inline-parametric` run can disagree on refusing a plain callee holding
  one. Comparisons through `__gt__` and `__lt__` (`if x > 0`) already agree.
  - Prices below are for `H` in R2108's harness: ten `sink(H(x + i))` in
    `leaf`. The pin's price is 32 minus the fewest `sink(x)` statements
    that, added to `H`, make `leaf` KEPT.
  - `if x == 0: return x`, then `return x`: pin 17, Mojito 23. `__eq__`
    reads `self.eq(rhs)._mlir_value` through a temporary slot here (a
    store, a field load, and a drop). The pin extracts from the value.
  - `if x.__bool__(): return x`: pin 8, Mojito 13. `if
    x.gt(0).__bool__(): return x`: pin 18, Mojito 22. A builtin called
    directly costs less at the pin than the same body reached through
    `__gt__`, by a rule not yet known.
  - `if x.gt(0): sink(x)`: pin 19, Mojito 14 when Mojito tested the mask
    with one `scalar.cast`. Since R2734, `lower-lit` writes that test as
    `__bool__`'s body (a `field.get`, a `const`, a `binary ne`, and a
    `struct.create`), so remeasure. The pin splices the `nodebug`
    `Bool.__init__(Scalar[bool])` and its `__bool__`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2104 `parametric_rebinds` misses part of the pin's cost of
  splicing a callee generic over a type**

  The pin's first `InlineParametric` holds more operations for a
  non-builtin callee generic over a type parameter than for its concrete
  twin. `parametric_rebinds` (`inline_parametric.rs`) counts one per
  binder the signature names, one for a parametric result, and two per
  parametric `mut` parameter. That matches `g6[dt](a: Scalar[dt]) ->
  Scalar[dt]: return a`, its two-binder and two-argument variants,
  `put5[dt](mut a, b): a = b`, `bump5[dt](mut a, b): a = a + b`, and
  SIMD's in-place dunders. Prices below are as R2103 measures them.
  - `g5[dt](a: Scalar[dt]) -> Scalar[dt]: return a * a`, as `H`'s
    result: pin 11, Mojito 10.
  - `g11[dt](a: Scalar[dt]): pass`, called after `sink(x * x)`: pin 10,
    Mojito 9.
  - `g12[T: Copyable](a: T) -> T: return a.copy()` at `Int`: the pin
    refuses `H` (32 or more), Mojito prices it 13.
  - Two `nop(s)` over `nodebug nop(mut a: Int): pass`: pin 1, Mojito 0.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2105 A spliced closed `comptime assert` costs one in
  `inline_cost` and nothing at the pin**

  `comptime assert True, "x"` in a `nodebug` callee costs nothing in the
  pin's first-run price of a body it is spliced into. `CostWalk` prices
  every spliced `ComptimeAssert` at one, and MIR no longer tells a closed
  source assertion from one a substitution closed.
  - Probe: `bump3(mut a: Int, b: Int)` holding that assert and `a = a +
    b`, spliced into `H` as `var s = x; bump3(s, x); return s`: pin 17,
    Mojito 18. Without the assert both price it 17.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2436 `inline-parametric` splicing an `@inline(.always)`
  initializer applied to an explicit `AnyOrigin` gives a `ref.make` a
  `Pointer` register**

  `Named[Int, ImmutAnyOrigin]("k", x)` over a local `x` fails MIR
  verification with "MakeRef destination has non-reference-capability type
  Pointer[Int, ImmUnsafeAnyOrigin]", where the pin prints `k=5` for
  `print(n)`.
  - The same struct without `@inline(.always)` on its `__init__` runs, and
    so does `Named[Int, origin_of(x)]`, so the gap is in how the splice
    substitutes an any-origin argument into the callee's `ref[Self.o]`
    registers.
  - Probe: a local copy of the bundled `Named` (`std/format/_utils.mojo`)
    with `@inline(.always)` on `__init__` fails the same way.
  - Found while landing R2424 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2106 `inline-parametric`'s first run keeps a call to a `nodebug`
  callee that applies an in-place operator to its `mut` parameter**

  `bump2(mut a: Int, b: Int): a += b`, marked `nodebug`, stays a call in
  the first-run body of a plain `@always_inline` `H` that calls it. The pin
  splices it there, and prices `H` one above `s += x`'s 22. Called from
  `main`, Mojito inlines it too.
  - Probe: `H` is `var s = x; bump2(s, x); return s`. The pin prices it
    23, Mojito 4, with no splice.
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
  - Lever: `Admission::admits` or `Callees::body`
    (`inline_parametric.rs`, `pre_elaboration.rs`), given a record of what
    the callee's own run refused beside `FreshSplices`. At the package
    seam a body is finished through both runs before any caller reads it,
    so its first-run state is gone.
  - Pin it with an `assets/type_error` fixture through R2108's trace.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Lever: `Callees::body`'s `Cycles::Reached` arm (`pre_elaboration.rs`).
    It needs a caller-side reach set over every row, which
    `bottom_up_order` lacks (its `reaching` holds followed rows only), and
    a count of the sites spliced since the last `mem-2-reg` in
    `FreshSplices`.
  - Fixture: an `assets/type_error` twin of
    `always_inline_nodebug_reaches_cycle_kept.mojo` with `sink(W(x + i))`
    ×2 +4, beside its INLINED counterpart at +3.
  - Depends on R2107 (which sites the second run splices) and R2057
    (second-run prices of cleaned bodies).
  - Model: Fable, Not Planned.

- [ ] **R1414 A display's elements are not bound as its literal
  constructor's arguments**

  Upstream checks `[a, b]` as the call `C(a, b, __list_literal__=None)`
  through ordinary overload resolution (`emitConstructorCall`), so each
  element binds the collector's convention like any call argument.
  - Mojito calls the literal constructor the check selected
    (`record_display_construction`), but checks each element by hand as
    consumed (`check_consuming`, "collection display element").
  - MIR's `display_elements` (`mir/calls.rs`) lowers each element as a
    plain value, without the facts a call argument carries
    (the `ImplicitOp::Read` that passes a read argument in place, and
    the conventions `bind_call_operands` binds a call's operands by).
  - So only an owning collector (`var *values`) works. A read collector
    (`*ts`) leaks each element temporary and copies each place element.
  - Lever: bind the elements through the call-argument recording
    (`record_call_places` over the literal constructor's slots and
    conventions), and lower them through `lower_call_arguments`.
  - Probe: give std `Set` upstream's
    `__init__(out self, *ts: Self.T, __set_literal__: NoneType = None)`
    and `var s: Set[Token] = {Token(5), Token(6)}` destroys `Token` twice
    where the pin destroys it four times.
  - Probe: with that constructor, `{x, y}` over locals of a type that is
    not `ImplicitlyCopyable` is rejected as an implicit copy where the pin
    borrows them.
  - Found while landing R1338 (2026-10-25).
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R1415 A keyword `@fieldwise_init` construction binds by the
  struct's field list, not by its synthesized `__init__`'s parameters**

  Since R1278 the construction names the synthesized `S.__init__`, whose
  declaration carries its parameter names, where upstream binds keywords
  against the selected `__init__`'s signature like any call's.
  - MIR's `fieldwise_keywords_positional` (`mir/calls.rs`) reorders the
    keywords by `OverloadLookup::fieldwise_parameters`, which reads
    `StructDeclaration::fieldwise_init`.
  - `declared_overloads` (`mojito-checked/src/declaration.rs`) reads it
    too, for a package's interface validation.
  - Lever: bind the keywords through the callee declaration, then delete
    `fieldwise_init` from `StructDeclaration` and `MirStructDeclaration`,
    `fieldwise_parameters`, and its `OverloadLookup`/`PackageOverloads`
    method (a MIR text bump: `text/write.rs`, `text/parse/decls.rs`).
  - Verify first whether the elaborator binds a direct `S.__init__`
    call's keywords by name with no fold.
  - Probe: `P(y=3, x=4)` over `@fieldwise_init struct P` with `x` and `y`.
  - Found while landing R1338 (2026-10-25).
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R1416 Hand-written MIR still constructs by struct name, resolved
  by arity**

  A `call` naming a struct is rejected by the elaborator, but two passes
  still resolve one "for hand-written MIR", and no verifier rule rejects
  it.
  - `Specializer::constructed_default_target` (`native/mono/specializer.rs`)
    and `inline_parametric`'s `DefaultValue::of`
    (`analysis/inline_parametric.rs`) resolve a bare struct target to
    `"{S}.__init__"` by arity.
  - Pass cases still spell `call { func: Pt }` and the like: `sroa/nested`,
    `sroa/whole_read`, `sroa/parameter_binding_kept`,
    `inline-parametric/default_constructed`, and
    `inline-parametric/owner_origin_argument` under `tests/mir_passes/`.
  - Lever: name the `S.__init__` declarations in those cases, delete both
    fallbacks, and add a `mir::verify` rule (`verify/calls.rs`,
    `verify_call_instruction`) rejecting a call that names a declared
    struct, which replaces the elaborator's rejection.
  - Found while landing R1338 (2026-10-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1939 Concrete `eliminate-dead-symbols` keeps every method of a
  live struct, where upstream removes any symbol nothing references**

  `eliminate_dead_concrete_symbols` (`analysis/dead_symbols.rs`) makes a
  live struct's non-constructor methods live from its type alone, so an
  inlined method nothing calls stays in concrete MIR.
  - Upstream's `EliminateDeadSymbols` after elaboration keeps only what a
    live symbol names; every concrete call already names its callee.
  - Lever: in `Resolution::Concrete`, reach a method only through a use
    or the member table's entries the backends run with no call naming
    them, and check which backend lookup still needs the rest.
  - Probe: `outer(4)` over `var y = x` and
    `def get() {imm y} -> Int: return y + 1` inlines `get()` into
    concrete `main`, yet `outer$get$__storage.get` stays in the concrete
    program with no reference; `def bump() {mut c}` keeps
    `counter$bump$__storage.bump` the same way.
  - Found while closing R1349 (2026-11-05).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1275 A struct's synthesized `copy` is not `@inline(.always)`, so
  `inline-parametric` keeps the call before elaboration**

  `synthesize_copyable_copy` (`mojito-comptime/src/comptime/synth.rs`)
  gives the `copy` it adds to every `Copyable` struct no decorator, so its
  inline level is `automatic`, where upstream's `Copyable.copy` default
  (`std/traits/copyable.mojo`) is `@inline(.always)`.
  - `inline-parametric` inlines only an `always`, `nodebug`, or `builtin`
    callee before elaboration (`is_inlined_before_elaboration`), so a
    `.copy()` of a generic struct stays a call whose receiver type reads
    the generator's parameters.
  - Lever: give the synthesized method upstream's `@inline(.always)`
    decorator, then measure `benchmarks/instantiation.tsv`.
  - Probe: `assets/ok/generic_struct_slot_instances.mojo` with `Outer`'s
    constructor taking `arr: Arr[Self.n]` and storing `arr.copy()` keeps
    three `outer_nested` instances, where the pin (`@no_inline` on
    `outer_nested`, `mojo build --emit llvm`) defines one `_REMOVED_ARG`
    instance.
  - Found while landing R1266 (2026-10-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1351 `lower-arg-conventions` stores an owned argument of any size,
  where upstream leaves one over `mem-to-reg-size-limit` in memory**

  Upstream's `lowerPointerType` (`LowerArgConventions.cpp`) lowers an
  `owned_in_mem` argument to a register only when the target's store size
  of its type is at most `maxInlineSize` (256 bytes); a larger one stays
  behind its address, so `SROA` and `Mem2Reg` never see a temporary for it.
  - `store_arguments` (`analysis/mem2reg.rs`) has no size test, so a large
    register-passable owned argument is stored into a local, split by
    `sroa`, and promoted.
  - Lever: give `lower_arg_conventions` the target's store size (the
    layout `crates/mojito-native-core` owns) and skip an owned parameter
    over 256 bytes; `imm-arguments` keeps none, since upstream's parser
    passes every register-passable `read` argument as `imm`.
  - Probe: `@no_inline def f(var b: Big) -> Int: return b.n + 1`, over a
    `TrivialRegisterPassable` `Big` of a `SIMD[DType.float64, 64]` and an
    `Int` (520 bytes), reads `b.n` as a `field.get` of `b`'s whole value
    in concrete `f`, where the pin keeps `b` behind its pointer argument
    and loads the field through it.
  - Found while landing R1268 (2026-10-24).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Measure Instantiation And Test The Passes That Shrink It

Track: `measure`.

How much generic instantiation multiplies a program, and proof that a pass
which shrinks it changes no program's behavior. The passes it serves are in
the `pmir` track, staged in
[`docs/pre-elaboration-optimization-plan.md`](pre-elaboration-optimization-plan.md).

- [ ] **R2877 Concrete instructions grew by 359918 instructions (+4.76%) in R2871**

  Running the post-elaboration pipeline on lowered MIR counts each slot
  op as the stack allocations, GEPs, loads, and stores that replace it.
  - Concrete instructions went from 7554951 to 7914869 over the 2002
    fixtures both binaries elaborate. Concrete functions fell from 91240
    to 88274, since the lowered splice inlines more.
  - 1068 fixtures grew and 929 shrank. Largest per-fixture growth:
    `assets/ok/path_operations.mojo` +10811,
    `assets/ok/tempfile_mkdtemp.mojo` +9627,
    `assets/ok/file_handle_roundtrip.mojo` +7732,
    `assets/ok/with_multiple.mojo` +6787,
    `assets/ok/with_statement.mojo` +6592,
    `assets/ok/file_descriptor_stdout_order.mojo` +6461,
    `benchmarks/compile/trait_defaults.mojo` +6148,
    `assets/ok/simd_reductions_float.mojo` +6126,
    `assets/ok/simd_pow_dunders.mojo` +5818, and
    `assets/ok/simd_reductions_int.mojo` +5726.
  - Measured with `scripts/instantiation-report --bin` on release
    binaries built from da783de01 and from R2871's tree. The committed
    `benchmarks/instantiation.tsv` predates both, so it was not refreshed.
  - Lever: compare a top fixture's concrete MIR before and after, find
    the loads and stores `mem-2-reg` and `sroa` leave, and teach the pass
    to fold them, with a case under `tests/mir_passes/`.
  - Found while landing R2871 (2026-12-05).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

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
    and teach the pass to fold it, with a case under `tests/mir_passes/`.
    Keep the lowering, which follows upstream.
  - The growth is accepted in `benchmarks/instantiation.tsv`, so the
    ratchet measures from the larger total. Refresh it again when a fix
    shrinks the total.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Lever: find the per-instruction scan in `analysis::drops` that walks
    the whole block, and make it incremental.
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

### Native Backend

Track: `native`.

The ABI-bump collector is last whatever else moves, because it batches every
change that needs a new `MJRT_ABI_VERSION`.

- [ ] **R2325 The native backend's contextual-rejection test has no
  construct left that the backend rejects**

  `pliron_backend_test::unsupported_constructs_produce_contextual_diagnostics`
  fails with "the backend must reject this fixture": its one case,
  `var d = q - 1` over a `Pointer`, now compiles natively and runs (`1`).
  - The pointer `-` no longer reaches the raw `BinOp` rejection
    ("operator `Sub` on Pointer operands", `lower/arith.rs`,
    `lower/binops.rs`), so the test pins nothing.
  - Fix: replace the case with a construct the backend still rejects
    contextually, or delete the test and the dead rejections if none is
    left.
  - Probe: `scripts/smoke --suites` reports the failure on master before
    R2321 landed.
  - Found while landing R2321 (2026-11-17).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2434 A reference MIR forms over a place drops the place's address
  space**

  `ref.make` over a place reached through a pointer in
  `AddressSpace.SHARED` types its register as a generic `ref`, where
  upstream's `!lit.ref` carries the place's space.
  - Probe: `sp(q[])`, with `q` a SHARED `Pointer[Int]` and
    `def sp[a: AddressSpace](ref[_, a] x: Int)`, gives `%r8: ref {referent:
    Int, ...}` with no `address_space` in `emit-mir`. The checker deduces
    `a = SHARED` from the same place.
  - Native lowering builds that register's value as `ptr addrspace(3)`, so
    Pliron reads a lowered value's space rather than the register type
    (`emit.rs::require_generic_at_boundary`).
  - Cause: `mir_place_handle_ty` (`mojito-mir/src/mir.rs`) and the other
    MIR builders of a `RefTy` (`nested.rs`, `drop_calls.rs`,
    `lower_stmt.rs`, `calls.rs`) hardcode `AddressSpaceSlot::GENERIC`.
  - Lever: give a handle the space of the last pointer or reference its
    place goes through, as `Checker::place_address_space` does for the
    checker.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2432 A `ref` parameter or `ref` result in a non-generic address
  space has no MIR space, so Pliron rejects it at the call boundary**

  Natively, a `ref`/`mut` argument, a `ref` result, an indirect-call `ref`
  contract, or an `external_call` pointer in `AddressSpace.SHARED` fails
  with "... whose native ABI records no address space (R2432)". The pin
  passes and returns `ptr addrspace(3)` there.
  - Probe: `@no_inline def get(self) -> ref[Self.o, Self.a] Int` over a
    SHARED `Pointer` field, then `print(w.get())`, prints `3` at the pin
    and on the VM.
  - Probe: `@no_inline def sp[a: AddressSpace](ref[_, a] x: Int)` called as
    `sp(q[])` over a SHARED pointer prints `6` at the pin.
  - Probe: `@no_inline def bump[a: AddressSpace](mut x: Int)` called as
    `bump[AddressSpace.SHARED](q[])` prints `4` at the pin. How the pin
    lowers that `mut` argument is not yet probed with `--emit llvm`.
  - Pinned by `pliron_backend_test::unsupported_constructs_produce_contextual_diagnostics`.
  - Cause: `MirFunction::ref_params` is `Vec<bool>` and
    `returns_reference` is `bool`, as are `FunctionDeclaration`'s two fields.
    Only a function type's `RefSig` carries a space.
  - Lever: carry each `ref` parameter's and the result's
    `AddressSpaceSlot` from the checker into `FunctionDeclaration` and
    `MirFunction`, with a MIR text schema bump and mono substitution.
    `module_env.rs::declare_function`, the call operands, closure thunks,
    and the `calls.rs` contract ABI then read it.
  - Depends on R2434 (a caller's register must carry the space it passes).
  - Model: Fable, Planned.

- [ ] **R2054 A `for ref` target assigned in its body has no slot type,
  so Pliron rejects the loop**

  `for ref x in l: x = x + 10` over a `List[Int]` stops natively with
  "unsupported untyped variable `x`", where the VM prints `11`.
  - The loop's alias slot `x` has no `var_tys` entry in concrete MIR, and
    `var_lower_ty` (`crates/mojito-pliron/src/lower/emit.rs`) needs one
    for the `ref.make` the assignment writes through.
  - A read-only `for ref` body runs natively; only the write needs the
    slot typed.
  - Probe: the same loop over a `List[Inner]` with `x = Inner(x.v + 10)`
    destroys each replaced element on the VM (R1216) and fails natively
    the same way.
  - Found while landing R1216 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2093 Natively, a caught typed error with fields stops the
  backend**

  Problem: `def m() raises V: raise V(3)` caught by `try: m() except e:
  print(e.code)` stops natively with "unsupported a caught error of type
  `V` with fields", where the VM and the pin print `3`.
  - `store_raised`'s caller in `crates/mojito-pliron/src/lower/errors.rs`
    stores only an `Error` or a zero-sized error into a `try`'s error slot;
    any other layout is refused.
  - A typed error converted to `Error` on the way out (R1152) runs
    natively; only a handler binding the typed value needs its layout.
  - Probe: the same over `struct V(Movable)` with one `Int` field and an
    `@implicit` constructor from another typed error `W`, raised through
    `def m() raises V: k()` for `def k() raises W`.
  - Probe: a `for` loop whose iterator's `__next__` raises
    `struct Boom(Copyable, Writable)` with one `Int` field at exhaustion,
    which the loop catches and ends on (R2689), stops natively the same
    way, where the VM and the pin end the loop.
  - Found while landing R1152 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2080 Concrete MIR reads a register in a region its definition
  does not dominate, which only Pliron's verifier catches**

  `assets/ok/pliron_float_pow.mojo` stops natively with "Use of v… not
  dominated by definition", where the VM prints `1026.0000000000005` and
  the parity manifest says `exe-differential`.
  - The use is an `llvm.select` in the inlined `compute` body whose false
    operand is an `llvm.maxnum.f64` defined in a sibling block.
  - It fails at HEAD `5ede61ab8`, before R1256, so it likely came with
    R1255's `pop.select` patterns or `select`'s folds.
  - `mir::verify` does not check that a definition dominates its reads,
    so the VM runs the program and only the native verifier objects.
  - Lever: a dominance check in `mir::verify` names the pass that first
    breaks it.
  - Found while landing R1256 (2026-11-09).
  - Depends on nothing.
  - Model: Opus, Not Planned.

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
  - `docs/native-abi.md` gives `TyKind::GenericFunc` no representation, so
    `Variant[NoneType, G]` has no layout.
  - Upstream lays out a `!kgen.generator` value. A layout for one here is
    the lever.
  - A `comptime if` over such a value folds on the VM's compile-time
    evaluation and already runs natively (`assets/ok/std_plugin_hooks.mojo`).
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R1477 Natively, a generic vector-plus-literal fails verification
  once two dtypes instantiate it**

  `def h[dt: DType](x: Int) -> SIMD[dt, 1]: return SIMD[dt, 1](x) + 1`,
  called as `h[DType.float32](3)` and `h[DType.int64](3)`, stops with
  "IR verification failed: Op has different operand types", where the VM
  and the pin print `4.0` and `4`.
  - Each instance alone runs, and `SIMD[dt, 1](x) + SIMD[dt, 1](1)` runs
    at both dtypes, so the instances appear to share the lowered type of
    the literal operand.
  - Probe: the float instance beside the stdlib's own integer one, `var y
    = h[DType.float32](3)` then `print(String("x"))`, stops with
    "Forwarded operand at 0 is of type builtin.fp32, but should've been
    builtin.integer i64".
  - Found while landing R1380 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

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
  - The fix runs a DCE that skips an already-erased argument, as pliron's
    does for an erased op, until a pliron release dedups its queue; draft
    the upstream report as a local file.
  - Found while landing R927 (2026-10-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2433 A value that is not implicitly trivially copyable is copied or
  moved across a non-default address space**

  Mojito accepts copying such a value out of a non-default address space,
  or copying or moving it into one, where the pin rejects both.
  - Probe: `var t = q[].copy()` over a `Pointer[Pair, ...,
    address_space=AddressSpace.SHARED]`, `Pair` only `Copyable`, fails at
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
  - Model: Fable, Not Planned.

- [ ] **R2230 `reflect[T].name()` spells a struct-valued parameter as its
  construction, where the pin prints the value**

  `reflect[V[P(3, True)]].name()` prints
  `conforms_to_struct_valued_argument.V[P(3, True)]`, and the pin prints
  `conforms_to_struct_valued_argument.V[{3 : SIMD[DType.int, 1], True}]`.
  - Cause: since 51cc4fcbb an instance is keyed by the unevaluated
    application, and the `#kgen.get_type_name` printer
    (`mojito_symbol::symbol::reflected_type_name`) prints a closed
    application by its spelling.
  - Fixture: `assets/ok/conforms_to_struct_valued_argument.mojo`, which
    matched the pin before 51cc4fcbb and is now a stdout diff in the assets
    sweep.
  - Lever: evaluate a closed application argument before the name is
    printed, keeping the instance keyed by the application.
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

- [ ] **R1820 An error-taking `__exit__` cannot consume its manager**

  `def __exit__(var self, error: Error) -> Bool` on a `with Ctx():` is
  rejected ("cannot copy non-Copyable type 'Ctx' (consuming receiver of
  method '__exit__')"), where the pin runs it, as it runs `deinit self`.
  - The non-error `__exit__` already takes `var self` and `deinit self`.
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

- [ ] **R1822 A `match` cluster keys an unspelled `Equal` member under the
  empty spelling, where the pin no longer does**

  Since `1.3.0.dev2026110105` the pin treats an `== expr` or an implicitly
  concatenated string pattern differently from the previous pin, which
  Mojito still follows (R1140).
  - `match String("cd")` over `case "zz"`, `case "a" "b"`, `case "c" "d"`
    prints nothing in Mojito, where the pin prints `cd`.
  - `match S(2)` over `case 1`, `case == expected(2)` tests `1` first at
    the pin, where Mojito sorts the empty spelling first and calls
    `expected(2)` first.
  - Find the new keying in upstream's `findClusterSize` / `emitCaseCluster`
    at the pinned worktree, follow it, and update
    `docs/notes/pattern-matching-evidence.md`.
  - Probe: `conformance/probes/match_cluster_unspelled_members.mojo`.
    `assets/ok/match_literal_clusters.mojo` is ledgered in
    `conformance/assets-mojo-output-diffs.tsv` until this lands.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R1830 Two initializers that differ only in their refined `out self`
  types are rejected, where the pin now selects by the result type**

  `def __init__(out self: W[2], *, two: Int)` beside `def __init__(out self:
  W[3], *, two: Int)` is rejected ("redefinition of function '__init__',
  cannot overload on return type"), where `1.3.0.dev2026110105` runs
  `W[2](two=7).v` and prints `7`.
  - `assets/type_error/refined_out_self_overload_on_result.mojo` pins the
    old rejection, and `conformance/assets-mojo-errors.tsv` carries it as
    `divergence`.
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
  - The compile-time reads (`comptime n = len(xs)`, `comptime for x in
    xs`) run, as at the pin
    (`assets/ok/comptime_module_display_parameter_argument.mojo`).
  - Found while landing R1728 (2026-11-29).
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
    normalization serves only a `TyKind::Struct` receiver.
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
  - Fix: record the two boundaries on the parameter list, as a `def`'s
    run-time list records `keyword_only`, and have `match_parameter_slots`
    reject a positional argument past the `*` and a keyword before the `/`.
  - Probe: `v.slice[2, 1]()` over a `SIMD[DType.int32, 4]`, whose `offset`
    is keyword-only, runs here and is rejected at the pin.
  - The `*` half is recorded already: the parser sets
    `TypeParam::keyword_only` after a bare `*` or a pack,
    `CompileTimeParam::keyword_only` enforces it for `BuiltinParam`
    lists (`Pointer`'s `address_space`), and a declared list's
    `ParamDecl` carries it (`ParamDecl::is_keyword_only`). What remains
    is answering it from `ParamDecl`'s `CompileTimeParam::keyword_only`,
    which still says `false`, plus the `/` boundary.
  - Found while landing R1673 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1615 A `for` over a bound declaring only `Element` iterates, where
  the pin requires `__iter__`**

  `for item in xs` over `C: Items`, a trait declaring `comptime Element` and
  no `__iter__`, runs in Mojito, where the pin rejects it: "'C' does not
  implement the '__iter__' method".
  - The checker's generic iteration accepts a bound naming an `Element`
    (`iteration_protocol`, the `TyKind::Param` arm), not only one that is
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

- [ ] **R1439 A `try` whose first raise is a `String` catches an
  `Error`**

  `try: raise s` for a `String` `s`, then `except e: var t: String = e`, is
  rejected ("expected String, found Error"), where the pin prints `dyn`:
  upstream types a `try`'s error as its first raise's type, as
  `parseRaiseStmt` resolves `__try_error__`, but Mojito's checker types
  the `except` binding as `Error`.
  - MIR lowering already types the slot from the first raise
    (`Flatten::raise_exit`), so the checker and the slot disagree.
  - Both backends stage a store into a `try`'s slot by converting a string
    to an `Error` whatever the slot's type (`VmBackend::stage_error`,
    Pliron's `FnLowering::stage_error`), where `raise_exit` converts only
    into an `Error`-typed slot.
  - Probe: in a raising function, `try: raise s`, `except e: print(e);
    raise e` stops at elaboration ("unsupported monomorphizing
    `String.__moveinit__`: expected `String`, found `Error`"), where the
    pin prints `dyn` twice.
  - Probe: the same with a bare `except: print("caught"); raise
    Error("again")` fails in the VM ("field access on non-struct Error"),
    where the pin prints `caught` and `again`.
  - Found while landing R1437 (2026-10-26).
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
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1144 A `var` case binding that is a named subject's last use stays
  a copy**

  Problem: `match t: case var b if guard(b.v): ... case _: ...` with no
  later use of `t` prints `copy 1`, two `del 1`s, then `guard 1` in
  Mojito, where the pin moves `t` into `b` and prints one `del 1` before
  `guard 1`.
  - The subject is bound to a hidden `$match` reference to `t`, and the
    case's `var b` copies from `t` inside the `match` region's case body.
  - `analysis/copy_elision.rs` turns a copy into a move only when the
    source's `DropVar` follows the construction directly, and no scan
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
  - Model: Fable, Not Planned.

- [ ] **R744 A conditional expression copies a place arm that is not
  `ImplicitlyCopyable`**

  Problem: `take(f if c else M(13))`, with `M` only `Copyable`, compiles
  and copies `f` silently, where the pin very likely rejects the arm with
  "value of type 'M' cannot be implicitly copied".
  - Mojito rejects the same implicit copy at a binding (`var h = f`) and at
    a list-subscript arm.
  - The checker types each arm with plain `infer` and marks a place arm
    `copy_place_value_use` without asking for `ImplicitlyCopyable`.
  - Fix: run each arm through `Checker::check_consuming_as` in the
    `ExprKind::IfExpr` arm, after a pin probe confirms the rejection, and
    add an `assets/type_error` fixture with its
    `conformance/assets-mojo-errors.tsv` row.
  - Unverified on the pin: the pin env was missing when R735 landed.
  - Found while landing R735 (2026-10-13).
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
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R888 A conditional expression over two places copies the chosen
  place where upstream yields a reference to it**

  `show(a if c else b)`, with `a` and `b` named `ImplicitlyCopyable`
  values and `show` taking a `read` argument, prints only `show 1` on the
  pin, and Mojito prints `copy 1`, `show 1`, `del 1`.
  - Upstream's `mergeCValuesAcrossIfLikeOp` (`IREmitter.cpp`, around line
    1565) yields a common reference from `handleTwoMValues` when both arms
    are lvalues that dominate the `if`, so nothing is copied.
  - `var r = a if c else b` copies once on both, so only a borrowing
    consumer differs.
  - Lever: the checker's `ExprKind::IfExpr` arm stops marking place arms
    `copy_place_value_use` when both arms are places, and
    `Flatten::ternary` yields `MakeRef` handles from its `If`.
  - Found while landing R871 (2026-10-14), probe on the pin
    `mojo-2026092105`.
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
  - Once it does, `MirDeclarations::copy_is_identity` can trust the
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
  - Model: Fable, Not Planned.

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

- [ ] **R165 A free function returning an owned interior of its argument
  escapes the call-result aliasing rule, so `w = keep(view_x(w))` runs**

  Problem: a free function whose return declares an owned interior of an
  argument is not judged by the call-result aliasing rule
  (`checker/origins/result_alias.rs`). So `w = keep(view_x(w))` runs in
  Mojito and is rejected upstream.
  - `view_x(v: W) ->
    StringSpan[origin_of(v.x)._get_owned_interior["bytes"]]` carries its
    argument's origins unprojected.
  - Cause: only methods record `view_result_interiors`.
  - A free call needs the same side table keyed by the projected parameter.
  - Free-function signatures keep no source return type the call site can
    read, so the plan picks where the parameter projection is recorded.
  - Ledger name: `result-alias-rule-coverage`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2041 A struct method's `origin_of(self)` result is not bound to
  its receiver, so a returned view of the wrong argument converts**

  `def make(ref value: Box, ref other: Box) -> View[origin_of(value)]:
  return other.view()`, over `def view(ref self) -> View[origin_of(self)]`,
  runs here, where the pin rejects it with "cannot implicitly convert
  'View[origin_of(other)]' value to 'View[origin_of(value)]'".
  - The method call's result type keeps `Origin::SelfParam` in its tail:
    `record_call_result_origins` (`checker/origins/actuals.rs`) records no
    view-return slot for the call, so `bind_call_result_tail` leaves it.
  - The same return through a free function (`mk(other)` over `def
    mk(ref b: Box) -> View[origin_of(b)]`) is rejected as at the pin.
  - Probe: the program above, which should fail to check.
  - Found while landing R1805 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1153 An owned-interior origin converts to its base origin**

  Problem: a value over `origin_of(xs)._get_owned_interior["element"]`
  converts silently to the same type over `origin_of(xs)`, where the pin
  rejects the conversion ("cannot implicitly convert 'Span[Int,
  origin_of(xs["element"])]' value to 'Span[Int, origin_of(xs)]'").
  - Probe: `conformance/probes/list_slice_returned_as_whole_origin.mojo`,
    a `List` slice returned as `Span[Int, origin_of(xs)]`.
  - Probe: `conformance/probes/string_view_returned_as_whole_origin.mojo`,
    `s.rstrip()` returned as `StringSlice[origin_of(s)]`.
  - Not root-caused: `Origin::coerces_to` itself keeps the interior path
    (`mojito-types/src/origin.rs`), so the acceptance lies elsewhere.
  - Found while landing R190 (2026-10-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R167 Moving a `var` parameter into a local collection in a generic
  method is rejected as a use of an uninitialized value**

  Problem: in a generic struct's method, `result.append(value^)` into a
  local `List[Self.T]`, with `value` a `var` parameter of type `Self.T`,
  then `return result^`, runs upstream. Mojito rejects it with "use of
  uninitialized value 'value'".
  - Pinned by `conformance/probes/moved_parameter_into_local_list.mojo`.
  - A parameter whose type may carry loans stands for the caller's loans by
    its own place (`declarations.rs`, the parameter's aggregate origins).
  - So `append`'s transfer effect installs a loan on `value` in `result`,
    and the erased generic body reads `value` after it moved.
  - A field of `self` as the destination installs nothing in the frame
    (`install_call_transfers`).
  - A concrete element type carries no loans.
  - So only the erased body with a local destination rejects.
  - The lever is what a moved source's stand-in place means once the source
    is gone: its loans outlive the move, the place does not.
  - Ledger name: `moved-parameter-into-local-collection`.
  - Depends on R49, the same stand-in place through a sibling call's `mut`
    argument.
  - Model: Opus, Planned.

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
    (`bind_subject` in `checker/patterns.rs`, `TypeError::NoMemoryOrigin`,
    `assets/type_error/match_ref_binding_register_temporary.mojo`); add
    the plain form beside that fixture.
  - The lever is named, but the rejection reaches wide fixture fallout, so
    it wants its own pass with the fallout enumerated first.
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

- [ ] **R174 A reference into what a `Pointer` field borrows cannot name the
  element sub-origin the pin requires**

  Problem: a method returning a reference into what a `Pointer[T, Self.o]`
  field borrows names the region with the struct's own origin parameter in
  Mojito. The pin distinguishes the element sub-origin
  (`origin_of(o["element"])`) and wants `ref[origin_of(self.src[][i])]`,
  which Mojito's escape check rejects.
  - Cause: no `Origin` variant carries a projected `SelfParam`.
  - Two `assets/origin_ok` fixtures moved for it.
  - Five `Pointer` iteration twins
    (`assets/extensions/ok/pointer_field_reference_yielding_iteration*`,
    `pointer_field_comprehension_borrowed_named_source`,
    `pointer_field_parametric_mut_iterator_read`) joined their `ref`-field
    originals.
  - The fix adds a projected receiver origin to
    `mojito_types::origin::Origin`, which MIR text, verification, and
    substitution all read.
  - Ledger name: `pointee-element-reference-return`.
  - Probe: `def bump(*xs: String): for ref x in xs: x += "!"` is
    accepted, where the pin rejects it ("expression must be mutable").
    `_VariadicListIter.__next__`'s `ref[self.src[][0]]` resolves to a
    mutable place under `mut self` (`[Field("src"), AnyIndex, AnyIndex]`)
    rather than through `src`'s immutable `list_origin`.
  - Probe: `cargo run -- run
    assets/extensions/ok/pointer_field_reference_yielding_iteration_named_source.mojo`
    stops with "cannot return reference with incompatible origin: the
    returned place lies within the declared origin but is not that
    origin" (`NumbersIter.__next__`'s `ref[Self.o]` returning
    `self.src[][r]`), so `tests/mir_test.rs`'s
    `reference_iteration_binding_reestablishes_the_source_loans` fails
    to compile it (2026-11-27, at `d354997d2` too).
  - Depends on nothing.
  - Model: Opus, Planned.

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

- [ ] **R1155 `Span`'s data pointer and `List.unsafe_ptr` name the owned
  interior, where upstream's name the list**

  Problem: a `Pointer` that `List.unsafe_ptr()` returns names
  `origin_of(xs)._get_owned_interior["element"]`, so it does not keep
  `xs` alive, where the pin's `Pointer[T, origin_of(xs)]` does.
  - `Span(list)` itself now runs beside a structural mutation, as at the
    pin, since its loan names the list and excludes nothing
    (`assets/ok/span_of_list_survives_clear.mojo`).
  - Mojito's `Span._data` is `Pointer[T, origin._get_owned_interior[
    "element"]]` and `List.unsafe_ptr()` returns the interior pointer;
    upstream's `_data` is `Pointer[T, origin]`, `unsafe_ptr()` returns
    `Pointer[T, origin]`, and a separate `_unsafe_interior_ptr()` serves
    `List.__getitem__(ContiguousSlice)`.
  - Upstream's `Span(list)` rebinds the list's pointer to
    `origin_of(list)` (a TODO there), so the view does not borrow the
    elements' generation.
  - A slice span `Span[T, interior(o)]` therefore carries a doubly
    interior data pointer inside Mojito; no probe observes it.
  - Probe: a `Pointer` over an owned interior does not keep its owner
    alive, though a `Span` or `ref` over one does. `var p =
    xs.unsafe_ptr(); print(p[0].id)` over a `List` of a printing
    destructor destroys `xs` before the read, where the pin reads first.
    `OwnedPointer.unsafe_ptr` returning upstream's `Pointer[T, origin]`
    keeps its owner alive, so returning `origin_of(self)` is the fix.
  - The bundled `String.unsafe_ptr()` and `unsafe_ptr_mut()` return the
    `_get_owned_interior["bytes"]` pointer too, where upstream's return
    `Pointer[Byte, origin_of(self)]`.
  - Probe: `var s = String("hello"); var bytes = s.as_bytes(); f(bytes.
    unsafe_ptr(), 5)`, with `f` reading the pointer, traps with "use after
    Pointer deallocation", where the pin reads `h`. The bundled
    `_debug_assert_fail_format` passes the `String`'s own pointer instead
    (`stdlib/std/builtin/debug_assert.mojo`'s header note).
  - Found while landing R190 (2026-10-19).
  - Depends on R177.
  - Model: Fable, Not Planned.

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
    Snippets in `tests/vm_test.rs` and `tests/mir_test.rs` use that
    signature.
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

- [ ] **R180 A conditional partial move joined with a whole move is
  accepted, though one path leaves a hole the pin rejects**

  Problem: a conditional partial move on one branch joined with a whole move
  on the other is accepted. The first path reaches the exit with a hole the
  pin rejects (`field 'p.a' destroyed out of the middle of a value`).
  - Cause: the three-point move lattice joins `a: MaybeMoved` under an
    intact base with a wholly moved base into a state it cannot tell from
    intact-or-wholly-moved.
  - Pinned by `conformance/probes/partial_move_join_imprecision.mojo`.
  - The lever is a fourth lattice point, or a per-node "may hold a hole"
    flag that survives joins.
  - The plan picks one.
  - Ledger name: `partial-move-join-imprecision`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R182 A struct's parametric `comptime` member over a bare
  parametric struct is accepted, and a return typed through it escapes the
  returned-origin check**

  Problem: `comptime ViewType[m: Bool, //, o: Origin[mut=m]] = View` inside
  `struct Box`, with `def view(ref self) -> Self.ViewType[origin_of(self)]`
  returning a view over `self.items`, runs in Mojito; the pin rejects the
  use with "'View[_]' is not concrete, use '[]' to bind missing
  parameters".
  - The member's parameters never reach `View`, so the return type is
    the unbound `View` and the returned `View[origin_of(self.items)]`
    passes. Spelled `-> View[origin_of(self)]` directly, or through `=
    View[o]`, the same return is rejected as at the pin, for a
    `Pointer`-field `View`
    (`assets/type_error/return_origin_widening_field_view.mojo`).
  - The member is resolved by `resolve_parameterized_member`
    (`checker/type_resolution.rs`), which should reject a body naming a
    parametric struct without its parameters, as a module-level alias's
    application already stops (on its origin parameter).
  - Probe: the `Pointer`-field `View` of the fixture above, returned through
    `comptime ViewType[m: Bool, //, o: Origin[mut=m]] = View`, prints `7`.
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
  - Model: Fable, Planned.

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
  - Model: Fable, Planned.

- [ ] **R189 `String.split` returns owned strings where the pin returns
  views, so assigning over the split source runs only in Mojito**

  Problem: `String.split`/`splitlines` return `List[String]` in Mojito and
  owned-interior `StringSlice` views upstream. So `var parts = s.split("
  ")` then `s = String(parts[0])` runs in Mojito and hits upstream's
  call-result aliasing rejection.
  - Pinned by `conformance/probes/split_returns_owned_strings.mojo`.
  - `StringLiteral.split` forwards to `StringSpan.split`, so it returns
    `List[String]` too, where upstream's returns `List[StaticString]`.
  - An API shape change with display and iteration fallout across every
    `split` caller.
  - Ledger name: `split-returns-owned-strings`.
  - Depends on nothing.
  - Model: Fable, Planned.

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
  compiles and runs in Mojito, where the pin rejects the field: "field 'v'
  has non-'Deinitable' type 'Variant[*Ts.values]'".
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
  - Model: Fable, Not Planned.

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
    from `native-core`'s layouts, which judges the value and place forms
    alike.
  - Probe: `rebind[Float32](__mlir_attr.`#kgen.simd<"inf"> :
    !kgen.scalar<f32>`)` prints `inf` at the pin, a scalar's storage and
    its `SIMD` lowering alike. Mojito rejects the closed rebind in the
    checker first (`Checker::rebound_ty`, `checker/rebind.rs`: "the input
    type does not match the result type"). The pin rejects
    `!kgen.scalar<f32>` into `Float64` ("rebind input type
    '!kgen.scalar<f32>' does not match result type '!kgen.scalar<f64>'").
  - A trivially register-passable struct of one field already agrees
    with that field's type: the checker (`rebind_translated_ty`) and the
    elaborator (`MirDeclarations::translated_type`) compare so, which
    `rebind[NoneType](None)` in `llvm_intrinsic` needs.
  - Probe: `rebind[Bool](b._mlir_value)` prints `True` at the pin, and
    the elaborator rejects it here ("rebind input type
    '!kgen.scalar<bool>' does not match result type 'Bool'"):
    `MirDeclarations::translated_type` does not unwrap `Bool`.
  - Probe: `rebind[Int](i._mlir_value)` prints `3` at the pin, and the
    checker rejects it here: `rebind_translated_ty` skips `SIMD`.
  - Pinned by `conformance/probes/rebind_layout_identical_struct.mojo`.
  - Ledger name: `rebind-layout-identical-struct`.
  - Found while landing R314 (2026-10-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R515 Assigning through a whole `rebind` destroys the old value at
  the operand's type, where the pin destroys it at the target's**

  Problem: `rebind[S](x) = S(9)` with `x: T`, `T: Copyable`, is rejected
  in Mojito ("'x' abandoned without being explicitly destroyed"), while the
  pin prints `9`.
  - The pin assigns through the reference its `ref` overload returns,
    typed `S`, so the old value is destroyed as an `S`.
  - Mojito's `erase_rebinds` rewrites the statement into the plain
    assignment `x = S(9)`, whose destruction is judged at `T`, which is not
    `Deinitable`.
  - Following the pin means lowering the statement as a store through the
    rebound place (its `Proj::Rebind` step) rather than rewriting it.
  - Pinned by `conformance/probes/rebind_assignment_without_deinitable_bound.mojo`.
  - Ledger name: `rebind-assignment-without-deinitable-bound`.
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

- [ ] **R1432 A closure's storage copies a `{var u}` capture once where it
  is built, where the pin copies it twice**

  A `def inner() {var u}` declaration and a lambda `{var u}` passed to a
  `F: def() -> Int` binder, over an `ImplicitlyCopyable` struct, each
  print `copy 4` once where Mojito builds the storage; the pin prints it
  twice, and once for an immediately invoked lambda, as Mojito does.
  - Upstream's storage `__init__` takes a copied capture as `ImmMem` and
    copies it into its field (`liftClosure`'s initializer,
    `emitStoreToLValue`); Mojito's synthesized `__init__` takes the
    capture's value once (`build_closure_storage`, `mir/lower_stmt.rs`).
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
    rejected; do not close `verify_direct_call`'s declared types under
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
  wraps a `Dict[T, NoneType, H]`**

  `reflect[Set[Int]].field_names()` yields `items`, where the pin yields
  `_data`, upstream's `Dict[Self.T, NoneType, Self.H]` field.
  - Lever: `struct Set` in `stdlib/std/collections/set.mojo`, whose
    membership, `remove`, and set algebra scan `items` linearly.
  - Probe: `reflect[type_of(s^.__iter__())].name()` over a `Set[Int]`
    names `_ListIterOwned[...]`; upstream's `IteratorOwnedType` is
    `_DictKeyIterOwned[downcast[T, KeyElement & Deinitable], NoneType, H]`,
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
    `mir::lower_drops` writes the destructor's call with no raise
    contract, and Pliron rejects a raising destructor at the drop.
  - Reject the declaration at the check, with the pin's message.
  - Found while landing R1043 (2026-10-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2438 A `ref[o]` argument is not checked against a mutability
  binder the bracket already bound**

  `f[t=MutUntrackedOrigin](v)` over `def f[m: Bool, //, o:
  Origin[mut=m], t: Origin[mut=m]](ref[o] v: Int)` with an `imm v: Int`
  runs, where the pin rejects it: "mutable reference argument 'v'cannot
  bind to temporary value".
  - The bracket binds `m = True` before the arguments, so `ref[o]` is a
    mutable reference there.
  - `solve_call_origins_with_bool_bindings` (`origins/solve.rs`) still
    reads the contract's `SigMutability::BoolParam(m)` as open and takes
    the argument's mutability.
  - Lever: close each `RefSig` whose `BoolParam` the bracket fixed before
    the solve, as `bracket_mutable_binders` (`origins/construct.rs`) does
    for by-value parameters.
  - Probe: the call above inside `def g(imm v: Int)`.
  - Found while landing R2428 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1324 A struct over a place origin converts implicitly to one over
  an unsafe any-origin**

  `var box: Borrowed[MutUnsafeAnyOrigin] = Borrowed(Pointer(to=x))`
  compiles, where the pin rejects it: "cannot implicitly convert
  'Borrowed[origin_of(x)]' value to 'Borrowed[MutUnsafeAnyOrigin]'".
  - An `Untracked` slot accepts any bound origin too
    (`Origin::coerces_to`): the pin rejects `var b: S[MutUntrackedOrigin]
    = S[MutUnsafeAnyOrigin]()`, which Mojito accepts (R2209's p5).
  - The two `Borrowed` rebinding tests of `tests/drops_test.rs` rely on the
    conversion. Respelling them with an explicit `unsafe_origin_cast` needs
    the owners kept alive first.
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
    callee's declared parameter types and conventions (`MethodSig`, the
    bound `FuncTy`), rejecting a `read` one that `passes_in_register`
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
    `mojito_types::ffi::CALLEES`: the VM needs a `printf` formatter for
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
  - Probe: `e.write_to(w); e.write_repr_to(w)` over `Error("boom")` into a
    writer that writes `|` before each piece gives `|boom|Error|(|'boom'|)`,
    where the pin gives `|boom|Error|(|'|b|o|o|m|'|)`.
  - Found while landing R1938 (2026-11-07).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2034 A non-power-of-two `SIMD` vector the pin's code generation
  rejects runs**

  The pin admits `SIMD[DType.int32, 3]` as a type and folds a construction
  of one, but its LLVM lowering rejects every `!kgen.simd` value of a
  non-power-of-two length that survives its optimizer: "SIMD vector length
  must be a power of two between 1 and 2^15".
  - Mojito's stand-in is the MIR verifier's width rule
    (`verify_simd_instruction`, `mir/verify/instr.rs`), which checks only
    `simd.make`, `simd.cast`, and `simd.bitcast`, so a vector built by the
    element list initializer or carried through arithmetic, a call, a
    field, or a `List` runs on both backends.
  - The rule must not reach a value the pin folds or deletes first:
    `takes_three(SIMD[DType.float32, 3](1.0))` over an unused parameter,
    and `SIMD[DType.int32, 3](7)[2]`, print at the pin
    (`assets/ok/simd_non_power_of_two_width.mojo`).
  - Probe: `conformance/probes/simd_non_power_of_two_vector_survives.mojo`
    (`print(w + w)` over a three-lane `w`) prints `[2, 4, 6]`.
  - Probe: `print(w)`, `w.reduce_add()`, `w[1] = 9`, a function returning
    `SIMD[DType.int32, 3]`, a struct field of that type, and
    `List[SIMD[DType.int32, 3]]` all run, where the pin rejects each.
  - Found while landing R1734 (2026-11-08).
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
  - Cause: `ParamContext::infix` (`param_expr.rs`) builds `and`/`or` as
    `ParamOp::BoolAnd`/`BoolOr` (`build_connective`), which flatten, sort,
    and drop constants. `ParamContext::short_circuit` already builds the
    pin's `Cond`.
  - The connective nodes also carry Mojito's own propositions: dtype
    predicates, `conforms_to` conjunctions, `conjuncts`
    (`checker/constraints.rs`), and `Specializer::decide_comptime_value`
    read them. Those readers must take the selection, or keep a
    proposition connective apart from the value operator.
  - Probe: `Tag[b or c]` as `Tag[c or b]`, `(b and c) and d` as `b and (c
    and d)`, and `b and True` as `b` are accepted, where the pin rejects
    each.
  - Probe: `True and b` as `b` and `b and b` as `b` stay accepted, as at
    the pin; the second needs R2069.
  - Found while landing R1955 (2026-11-09).
  - Depends on R2069.
  - Model: Fable, Not Planned.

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
    `mir::variadics::build_variadic_list` stores an empty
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
    the elaborator's per-instance guard (`laneless_simd_lane`,
    `mir/verify/concrete.rs`) refuses an instance holding one.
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
    `mojito_types::mlir::Lane`), which holds every `int128` but not a `uint128` above
    `i128::MAX`, and `mlir::binary_lane`'s wrapping relies on the lane being
    wider than 64 bits.
  - `Dtype::has_lane` admits neither. `lane_layout` (16/16) and
    `integer_dtype_bits` already answer them.
  - Probe: `SIMD[DType.bool, 128](fill=True).reduce_bit_count()` prints
    `128` at the pin.
  - Probe: `var x: UInt128 = 7` is refused the same way.
  - The lane needs its arm in the VM's lane reader
    (`Dtype::has_lane`, `crates/mojito-vm/src/machine/lanes.rs`), or a
    load of it stays refused.
  - Depends on nothing.
  - Model: Fable, Planned.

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
  - Model: Fable, Planned.

- [ ] **R2224 `SIMD.cast` omits upstream's float8, `float8_e8m0fnu`,
  sub-byte, and GPU `bfloat16` branches**

  The bundled `cast` (`stdlib/std/simd.mojo`) drops branches whose bodies
  call `self.cast[DType.float32]()`, so `cast` is on no cycle of `nodebug`
  calls, where upstream's is, and `inline-parametric` inlines callees the
  pin keeps (R924's reach rule).
  - Restoring them needs upstream's helpers `_convert_f32_to_float8`,
    `_convert_f32_to_float8_ue8m0`, `_convert_float8_to_f16`,
    `_convert_float8_to_f32`, and `_convert_float8_ue8m0_to_f32`, and the
    `_has_native_bf16_support`/`_has_native_f8_support` queries.
  - Expect inline-decision churn in `tests/mir_passes` and corpus traces.
  - Probe: a `nodebug` `leaf[n]` holding `comptime assert k < 3` and
    `_ = UInt64(x)` over an `Int` `x`, called from `gen[n]` and `gen[5]`
    from `main`, keeps its instance on the pin (the trace carries
    `("k": 5)`), since `UInt64(x)` reaches `cast`. Mojito's error names
    `gen`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2225 A `!kgen.dtype` value holds a Mojito `Dtype` rather than
  upstream's code byte**

  `comptime d = DType._from_ui8(UInt8(200)._mlir_value)` then `print(d)`
  prints `<<unknown>>` at the pin, while elaboration fails with "vm: no
  dtype has the code 200".
  - At run time the VM and Pliron pass the byte through, so the same
    call bound by `var` prints `<<unknown>>`, as at the pin.
  - Cause: `CtValue::Dtype` holds an `ast::Dtype`, so the compile-time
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
    `Origin::Unbound`; rejecting it outside a binder annotation needs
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
    (`checker/type_resolution.rs`) reads as `Origin::UnsafeAny` at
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
    substitutions, a struct slot to `Origin::Unbound` and then a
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
    any-origin and the alias hole share `Origin::UnsafeAny`, so the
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
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

### Mojito-Specific Shortcuts To Move Toward Mojo's Shape

Track: `mojo-shape`.

Parts of Mojito's stdlib lean on the Rust runtime where upstream is pure Mojo,
or take a Mojito-specific shortcut where upstream has its own shape. Each entry
below is a candidate port toward Mojo's shape, and a port is preferred over any
new bridge (2026-09-07 direction). The ports are independent of each other, and
an entry that waits on another names it. Four runtime services are
deliberately not on this list; they are in [`docs/non-goals.md`](non-goals.md).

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

- [ ] **R2181 `sroa` types a split pointer field's slot from the erased
  declaration, not the place**

  A split field's slot takes the type `MirDeclarations::field_types`
  reports, and an erased instance declares a pointer field's pointee as
  `None`, so the slot is `Pointer[None, …]` where its stores bind the
  instance's pointer.
  - Upstream's `SROA` gives each element allocation the struct's element
    type at the instance.
  - The place's recorded `projection_tys` carry the right type, which
    `lower-memory`'s field GEP already prefers
    (`crates/mojito-mir/src/mir/lower_memory.rs`).
  - Probe: dropping the `Pointer` test in `splittable_type`
    (`crates/mojito-analysis/src/analysis/sroa.rs`) makes
    `assets/ok/path_operations.mojo` fail post-elaboration verification in
    `VariadicList.__iter__$mono` ("binding of Pointer[VariadicList$mono…]
    to a slot of type Pointer[None, …]"), as about 49 corpus fixtures do.
  - Keep the `Pointer` test in this entry: R2182 drops it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2182 `sroa` keeps a struct with a pointer field whole, where
  upstream's `SROA` splits it**

  `splittable_type` refuses any struct with a `Pointer` field. A whole
  pointer slot reads as the pointer in the VM and the verifier
  (`make_ref_target`), but places past a split pointer slot misbehaved on
  the retired `Value` VM.
  - Probe: `assets/ok/condition_truthiness_reads_in_place.mojo` failed "vm:
    cannot project Field("v") through a heap pointer" on that VM.
  - Probe: `assets/ok/pointer_field_deref_index.mojo` fails "MakeRef
    destination recovers permission unavailable through its source
    capability": the split root is an immutable-origin `Pointer`, so the
    verifier now judges a `ref.make` the struct root never exposed.
  - Probe: `assets/ok/array_fixed_size_core.mojo` prints `True` where it
    prints `False` today, and
    `assets/ok/destructure_subscript_targets.mojo` fails "use after
    Pointer deallocation".
  - Fix: drop the `Pointer` test, then make the VM's projections through a
    split pointer slot and the verifier's permission over it agree with
    the field place they replace.
  - The VM probes wait on R2181 to be re-run on the byte engine: with the
    test dropped (2026-12-05), every fixture that builds a `String` fails
    post-elaboration verification first, on `Pointer[None, …]` slots.
  - Depends on R2181.
  - Model: Fable, Not Planned.

- [ ] **R2676 `sroa` keeps a struct with a `!lit.ref` field whole, where
  upstream's `SROA` splits it**

  `splittable_type` (`crates/mojito-analysis/src/analysis/sroa.rs`)
  refuses a struct with any `TyKind::Ref` field by its type, as it
  refuses a pointer field. A closure storage holds each by-reference
  capture as such a field, so its slot and the captured place stay in
  memory where the pin promotes both.
  - Probe (formerly R2183): `print(outer(4))` and `print(bumped(4))`, over
    `var y = x` with `@always_inline("nodebug") def get() {imm y}` and
    `var c = x` with `bump() {mut c}`, keep `y` and `c` in memory: the
    storage's `__init__` stores the `ref.make` of each into the unsplit
    field with a `place.store`. The pin promotes both, and `main` folds to
    `print(5)` and `print(10)`.
  - Splitting needs R2182's places past a split slot, here a field slot
    holding a reference the body's `ref.read` loads.
  - Depends on R2182.
  - Model: Fable, Not Planned.

- [ ] **R1308 An inlined initializer's `out self` is a slot of its own the
  caller forwards, where upstream binds the caller's destination**

  `inline-parametric` gives a constructed receiver (`Binding::Out`) a fresh
  slot and forwards it into the caller's `var.store` (`Returned::Out`),
  where upstream's inliner initializes the caller's allocation in place.
  - Two allocations where the pin has one leave `self$inline1` whole,
    as `self.show()` borrows it, beside a split `w`, where the pin's one
    allocation stays whole under that borrow.
  - Probe: `tests/mir_passes/sroa/forwarded_from_kept_slot.mir`, from
    `var w = W(3)` over an `@always_inline` initializer that calls
    `self.show()`, keeps `self$inline1` and splits `w`, where the pin has
    one allocation.
  - Found while landing R1267 (2026-10-23).
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R2192 An inlined body keeps a slot for each callee slot the splice
  binds to a caller's, where upstream's inliner maps the callee's value
  to the caller's**

  `inline-parametric`'s splice appends every callee slot to the caller
  (`n_vars += callee.n_vars`), though `Inliner::inlined_blocks` renumbers
  a `Binding::Slot` parameter, and the callee's error slot, to a caller
  slot, so the appended slot is never named.
  - Probe: `emit-mir` of `assets/ok/os_path_functions.mojo` lists
    `$error$inline3` in `os.path.exists`'s `var_names` (and `isdir`'s,
    `isfile`'s, `islink`'s, `lexists`'s siblings), though no instruction
    names it.
  - Fix: retire the bound slots after the splice (`mir::retire_slots`),
    keeping the `CleanSplice` var ranges consistent.
  - Found while landing R1438 (2026-11-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1335 The MIR verifier does not reject an owned register no path
  ends**

  `verify/drops.rs` rejects an owned register ended twice, but not one
  that reaches an exit unended, where upstream's `DestructorInserter`
  leaves no owned SSA value undestroyed.
  - The 2026-10-24 census found one shape: an owned `Error` read in a
    `try` handler no raise reaches. Since R1326 that read is a
    `place.load` of the handler's error slot, which `drop.var` ends, so
    the handlers of `pliron_reference_write_back`,
    `read_temporary_conditional_argument_drop`,
    `try_finally_raise_skips_own_handler`, and
    `try_region_shadowed_binding` hold no owned register (2026-10-26), and
    no handler erasure is needed.
  - The rule: report an owned register live at a function or region exit.
  - Before landing it, re-run the census: the rule on, `run` over
    `assets/ok` and `assets/ownership_ok`, with `MOJITO_PRE_ELABORATION=0`
    too, since the rule runs after every pass in a debug build. File any
    new shape's cause.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2326 A call through a generic callable value names its callee
  by a register**

  A call through a `def[...]` binder, a generic lambda, an expression
  callee, or a generic nested `def`'s closure passes its callee as a
  `GenericFunc`-typed register (`const param(F)`, `closure.make`), where
  upstream's `kgen.call` names it as an attribute: a symbol, a
  `#kgen.param.decl.ref`, or a `#kgen.bind_params`.
  - The call already carries its instantiation
    (`Flatten::indirect_instantiation`, `mir/lower_expr/calls.rs`); only
    the callee is still a run-time operand.
  - The elaborator erases the register once the call folds
    (`erase_folded_generic_callees`, `native/mono/specializer.rs`).
  - Lever: a call whose callee is a compile-time attribute (a `ParamExpr`
    the elaborator closes to a symbol per instance), so no `GenericFunc`
    register exists.
  - Size: every `CallIndirect { callee, .. }` reader in `mojito-mir`,
    `mojito-analysis`, and `mojito-native` (about 30 files). Split it by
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
  - Model: Fable, Not Planned.

- [ ] **R2327 A bracket argument over the caller's binders, or converted
  by `@implicit`, keeps a run-time register beside its instantiated
  argument**

  `twice[k]()` in `def d[k: Int]()` passes `value: present(%r)` with its
  `expr` beside `instantiated_args: [k]`, where the pin carries the
  `#kgen.param.decl.ref`, or the converted value, as an attribute with no
  operand.
  - Where: `Flatten::param_arg_has_no_runtime_form` (`mir.rs`) folds only
    `CtValue::is_parameter_attribute` values; `MirParamArg::expr` and
    `Flatten::forwarded_value` keep the register for the VM, which now runs
    only elaborated MIR.
  - Direct calls and calls through a generic callable share it.
  - Related to R1471 (where the register's value comes from), distinct
    from it (whether the register exists).
  - Probe: `twice[k]()`, `twice[k + 1]()`, `dbl[4](x)` over `w:
    SIMDLength`, and `F[k]()` through `F: def[n: Int]() thin -> Int` show
    `value: absent` in `emit-mir`, output unchanged on both backends.
  - Probe: the converted arguments in
    `assets/ok/callable_binder_parameter_conversion.mojo` (`apply`,
    `apply_n`, `apply_kw`, `combine`, `apply_count`) carry no register.
  - Found while landing R2312 (2026-11-17).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2328 A call through a trait bound over a pack element binds no
  requirement**

  Upstream's `lit.call` names `@Trait::method`, so a requirement call on
  a pack element `Ts[i]` is verified against the pack's element trait.
  Mojito's `__trait_dispatch.…` call records no bound for such a
  receiver, and `MirDeclarations::call_requirement` finds bounds only on
  a `TyKind::Param` receiver or a recorded `refined_bound`, so neither
  lowering nor `verify_requirement_call` checks its operands.
  - Fix: record the pack's declared element bound on the call, as
    `refined_bound` records a downcast receiver (or read it off the
    element type once R1496 lands).
  - Probe: the `write_to` calls on `ref Ts[paramfor_next_value…]` in
    `print`, `Writer.write`, and `VariadicPack._write_to`.
  - Probe: `__eq__`/`__ne__`/`__lt__` on the same receiver in
    `Tuple.__eq__`…`__ge__` and `Variant.__eq__`.
  - Probe: `copy` on `ref Ts[index]` in `PackTuple.__getitem__`, and on
    `ref Ts[i]` in `Tuple.__copyinit__`'s storage lambda.
  - To list them: log each dispatch `call.method` that `call_requirement`
    leaves unbound in `verify_call_instruction`, and run any program that
    prints.
  - Found while landing R2319 (2026-11-18).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2329 A call through a trait bound on a concrete receiver binds no
  requirement**

  A builtin body or a substitution leaves a `__trait_dispatch.…` call
  whose receiver is a concrete type, which names no bound, so
  `MirDeclarations::call_requirement` binds nothing and the verifier
  cannot check its operands. Upstream's call keeps naming
  `@Trait::method` until the witness resolves it.
  - Fix: record the selecting trait on the call, or resolve the witness
    where the receiver becomes concrete, as `inline-parametric` resolves
    `Bag.__iter__`, so no dispatch call outlives its bound.
  - Probe: `SIMD.__mod__`'s `__trunc__` on `ref SIMD[dtype, length]`.
  - Probe: `_write_int`'s `__abs__`/`__trunc__` on `ref Scalar[dtype]`.
  - Probe: `$comptime$…` `__eq__` on `Int`, `$inflated$…` receivers, and
    `copy` on `Int` in `tests/mir_passes/sroa/generic_instance.mir`.
  - Found while landing R2319 (2026-11-18).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2330 The verifier accepts a trait-dispatch call that binds no
  requirement**

  Upstream's symbol verifier rejects a `lit.call` to an unknown callee.
  `verify_requirement_call` checks only a `__trait_dispatch.…`
  `call.method` or subscript whose requirement
  `MirDeclarations::call_requirement` finds, and accepts one it cannot.
  - Fix: once every dispatch call binds, report one that does not.
  - Found while landing R2319 (2026-11-18).
  - Depends on R2328, R2329, R1496.
  - Model: Fable, Not Planned.

- [ ] **R2333 A membership link inside a chained comparison does not
  call `__contains__`**

  Upstream spells a chain's `j in s` link as `s.__contains__(j)`, whose
  receiver is the right operand, as a lone `in` is. `chain_link`
  (`lower_expr/ctrl.rs`) emits the link as a `binary In` instead, and
  `infer_compare_chain` checks it with no call site of its own.
  - Probe: `0 < k < j in s` over a struct with `__contains__(self, o:
    Int)`: the VM fails with "struct 'S' has no method '__contains__'";
    the pin prints `False`.
  - Probe: `0 < 1 in l` over `l: InlineArray[Int, 2]` fails MIR
    verification ("operator In takes a numeric literal beside Array[Int,
    2]"); the pin runs it.
  - Since R2725, concrete verification refuses the `binary In` before
    the VM sees it: `0 < k < j in s` and `0 < k in l` over `l = [1, 2,
    3]` fail with "keeps a `binary` over an operand of type …, which is
    no lane type".
  - Found while landing R2322 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2334 A chain's first middle that a link's `var` parameter takes
  fails verification**

  Upstream copies the middle into the first link's `var` parameter, since
  the second link reads it again, and moves it into the second link's
  temporary. `bind_chain_operands` (`lower_expr/ctrl.rs`) binds the
  middle `Owned` for both links, and the copy it lowers to reaches
  `canonicalize` as a `__copyinit__` call passing a value where `copy:
  Self` is taken by address.
  - Probe: `a < b <= c` over `__lt__(self, var o: Self)` and a read
    `__le__`, with a printing copy initializer: Mojito fails verification
    ("keyword argument 'copy' of 'S.__copyinit__' is received by address
    but passes a S value"); the pin prints `copy 2 / lt 1 2 / le 2 3 /
    True`.
  - The lone `a < b` over the same `var o` runs as at the pin.
  - Found while landing R2322 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2335 The verifier compares no operand type of a call through a
  trait bound**

  Upstream verifies a `lit.call` of `@Trait::method` against the
  requirement's signature, operand types included. `verify_requirement_call`
  (`mir/verify/calls.rs`) checks only the by-address half, since a
  requirement's parameter types are spelled over `Self` and need the
  receiver's substitution before they compare.
  - Fix: substitute the receiver for `Self` in the requirement's
    `param_types` and run `verify_operand_types` over the operands
    `requirement_operand_parameters` binds, as `verify_direct_call` does.
  - Probe: swap a keyword operand of a `__trait_dispatch.…` call for a
    register of another type in a lowered generic call: the verifier
    accepts it.
  - Found while landing R2324 (2026-11-18).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2336 The verifier does not compare a spread pack against its
  collector's element type**

  Upstream's `lit.call` passes the pack it builds as one operand of the
  collector's type. `verify_pack_spread` (`mir/verify/calls.rs`) checks
  only that a spread operand is some pack kind (`VariadicPack`, `Tuple`,
  `RuntimePack`, a variadic list), and no check compares a `**` operand
  against `kw_variadic`.
  - Fix: compare the spread operand's element types against
    `declaration.variadic`, and the `**` operand against the keyword
    collector's type, at the direct, method, and indirect call sites.
  - Probe: swap the spread operand of `g(1, 2)` over `def g(*xs: Int)`
    for a `VariadicList[String]` register: the verifier accepts it.
  - Found while landing R2324 (2026-11-18).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    `Flatten::address_index_operand` addresses an augmented store's.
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
    text (specialization symbols, reflection, MIR text) and its diagnostic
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

- [ ] **R1423 MIR wraps each subscript argument in a one-variant
  `MirSubscriptArg`**

  `MirSubscriptArg` is only `Index(Reg)` now that a slice literal is a
  constructor call, where upstream's subscript is a call whose operands are
  plain values.
  - Collapse it to `Reg` in `MultiIndex`/`MultiSet` `args` and `kwargs`
    and in the text format's `index(...)` argument (a MIR text bump), about
    100 matches.
  - Pliron's `SubscriptActual` has one variant too, and
    `unused_params::Operand` keeps an `Option<Reg>` that no operand leaves
    empty; both collapse with it.
  - Found while landing R1158 (2026-10-25).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R561 A package body's types name the package check's binding
  owners**

  149 of the bundled library's 874 bodies carry 1,259 `origin_place`
  roots that are the package build's check-local binding owners, each at
  or past the body's variable count.
  - Mostly in register types and a subscript call's reference result
    type.
  - The MIR text spells them `$v<n>` as though they were variables, and
    the package's bytecode carries them as bare numbers under
    `origin::encoding_packaged_owners`, the one place an `OwnerId`
    encodes.
  - Upstream's types name SSA values or origin parameters, never a
    check-local binding.
  - The lever: lowering closes a type's owner roots to the variable
    `owner_vars` maps each to, or to an unbound origin; then the permit is
    deleted.
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R626 A method overload's losing candidates leave their argument
  facts in the checker's stores**

  Selecting among a method's overloads scores every candidate by inferring
  its arguments into the shared fact stores, with no probe around it.
  - `score_method_call` (`method_calls/selection.rs`) is called per
    candidate from `method_calls/resolution.rs` (two loops),
    `method_calls/statics.rs`, `method_calls/type_receivers.rs`,
    `indexing.rs`, and `declarations.rs`.
  - A loser's facts at an argument stay unless the winner writes the same
    span: the last candidate scored, not the selected one, may own them.
  - Upstream's checked IR holds the chosen call's ops alone.
  - The lever: score each candidate inside `Checker::probe`, as the
    free-call overload loop does, and re-run the selected one so its facts
    alone are kept.
  - First check which of the winner's argument facts are written today only
    by its scoring, since those must come from the re-run.
  - Found while landing R612 (2026-10-11).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R627 An overload probe leaves the lifting memo and effect
  observations a losing candidate wrote**

  `Checker::probe` undoes every fact store, but a losing candidate's writes
  to the checker's other state survive it.
  - `lifted_applications`/`lifted_counts`/`lifted_displays`
    (`comptime_validation.rs`): a compile-time expression only a loser
    lifted still becomes a `$comptime$$N` function.
  - `effect_observations` and `call_through_observations`: a loser's reads
    only make a body re-infer instead of copying its facts.
  - The owner-identity cursors advance: a loser's identities go unused,
    which is harmless.
  - The lever: give each a probe mark (truncate, or journal the map), and
    open it in `ProbeMarks` beside the fact stores.
  - Found while landing R612 (2026-10-11).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2198 The owned collector's tuple stand-in outlives R2197**

  Once an owned collector is an owned `VariadicPack`, the code that made it
  a tuple of values is dead and should go.
  - `native::mono::substitute_ty`'s `VariadicPack(*Ts)` to `Tuple` arm
    (`substitute.rs`) goes once `call_defaults::collector_type` closes the
    pack binder itself and returns `bound_variadic_pack_type`.
    `TyKind::VariadicPack` stays, as a value pack constant's type.
  - `refine_pack_drops`'s `owned_pack` parameter and reverse-order branch
    (`pack_drops.rs`) go, with `mir::owned_pack_slot` and its callers in
    `analysis.rs` and `specializer.rs`. The `RuntimePack` path stays.
  - `verify_pack_spread` (`verify/calls.rs`) drops its `VariadicPack(_)`
    and `Tuple(_)` admissions.
  - The `__RuntimeTuple(*args^)` spread arm (`lower_expr/expr_call.rs`)
    and `Checker::infer_unbound_pack_construction` go.
  - That arm is the last producer of `tuple.make`, which concrete MIR no
    longer admits: with it gone, remove `MirInstr::MakeTuple`, its name in
    each backend's verifier-bypass arm, and its text form (bump the MIR text version), and
    rewrite the `tuple.make` lines of the `inline-parametric` and
    `elaborate-drops` pass cases as `struct.create`.
  - Audit the remaining owned-collector cases of `TyKind::VariadicPack`
    (checker indexing and iteration, `mir/facts.rs`'s `VariadicStorage`,
    `mono/spread.rs`, `mono/infer.rs`). If `VariadicStorage` loses its last
    producer, remove it and bump the MIR text version.
  - Since R2832, concrete verification refuses a call-less `index.get` and
    neither backend runs one, so a `TupleStorage` or `VariadicStorage`
    read that MIR lowering still emits (`index_expr`, `lower_stmt.rs`'s
    tuple destructuring) must be gone before elaboration ends. None
    survives in smoke, focused, or an owned `var *a: *Ts` read.
  - Probe: `rg 'owned_pack_slot|infer_unbound_pack_construction'` finds
    nothing.
  - Depends on R2197.
  - Model: Fable, Not Planned.

- [ ] **R1929 A read collector cannot keep alive the owner of an element
  read through a call's reference result**

  A call's reference result binds through a hidden mutable `ref` slot
  (`$call_ref`, `Lower::materialize_reference_result_place`) or a pointer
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
  - Lever: give a read of a reference result an immutable reborrow, or
    record the result's owner on the element, so `build_variadic_pack`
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
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    needs a `Ty` to MLIR type-text inverse of `mlir_type_named`.
  - Found while landing R2407 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2453 A `#lit.struct` of a generic struct application is
  rejected**

  A frozen `CtValue::Struct` carries no struct arguments, so
  `Checker::lit_struct_attribute` builds only a non-generic struct's value,
  where the pin builds any `!lit.struct` instance.
  - Probe: `__mlir_attr[`#lit.struct<{x = 1}> : `, Box[Int]]` with
    `struct Box[T: AnyType]` declaring `var x: __mlir_type.index`.
  - Lever: type the constant with `ParamContext::constant_typed` at the
    applied struct, its field types through `substitute_at`.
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

- [ ] **R2460 A `Pointer`'s union origin cannot name an origin binder or
  the receiver**

  `Pointer[Int, origin_of(self, y)](to=y)` in a method body fails with "the
  origin … | origin_of(self), which names an origin binder or the receiver,
  as a pointer's union origin", where the pin prints `5`.
  - `Origin::canonical_pointer_parts` (`crates/mojito-types/src/origin.rs`)
    holds a union only over concrete members (places, and static,
    untracked, and unsafe-any origins).
  - A binder or receiver member needs call-site substitution and rebasing
    of each union member: `rebase_self_place_pointer`,
    `substitute_struct_origins` (`checker/origins/subst.rs`), whose
    pointer decode guard keeps an undecodable union, and the pointer arm
    of `inline_parametric.rs`.
  - Probe: `struct S` with `def m(self, x: Int) -> Int: var y = x; var p =
    Pointer[Int, origin_of(self, y)](to=y); return p[]`, then
    `S(1).m(5)`.
  - Probe: `def g[o1: Origin, o2: Origin](p: Pointer[Int, origin_of(o1,
    o2)]) -> Int`, once R1299 lets `origin_of` read origin values.
  - Probe: `-> Pointer[Int, origin_of(o1, o2)]` returning `{_mlir_value =
    p._mlir_value}`, once R1299 lands.
  - Found while landing R2429 (2026-11-21).
  - Depends on R1299.
  - Model: Fable, Not Planned.

- [ ] **R2461 A call result's type names an origin it holds no loan on
  unless an argument lent it**

  `var v = mk[origin_of(a, b)](7)` over `def mk[o: Origin](k: Int) -> V[o]`
  destroys `a` and `b` before `v`'s last use, where the pin prints `use 7
  del 2 del 1 end`.
  - A construction already lends what its result type names
    (`Flatten::construction_origin_loans`, `crates/mojito-mir/src/mir/facts.rs`).
  - A call that is not a construction still falls to
    `result_argument_borrows`, which lends only what its arguments carry.
  - Upstream's lifetime checker extends every origin a live value's type
    carries, whatever produced the value.
  - Probe: the `mk` program above, with a `D` whose `__deinit__` prints.
  - Found while landing R2429 (2026-11-21).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Probe: the lenient struct spelling runs to a wrong value. Over
    `struct Cursor[mut: Bool, //, o: Origin[mut=mut]]` holding a `Pointer[Int,
    Self.o]`, `def r(ref x: Int) -> Cursor[origin_of(x)]: return
    Cursor(Pointer(to=x))` prints `0` for `print(r(y).p[])` over `var y =
    6`, where the pin prints `6`. The caller's result type keeps `r`'s
    parameter place (`origin_place { root: <r's x> }`), never rebased onto
    `y`, so the caller drops `y` before the read.
  - Found while landing R2429 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2501 Above the MIR waist a pointer's copies, loans, and origin
  binding are still the compiler's rules, not the declared `Pointer`
  struct's**

  Below the waist a pointer is the declared struct, but the checker,
  symbol, and comptime crates read it through the staging accessor
  `TyKind::as_non_pointer_struct` (`mojito-types`), which answers `None`
  for a decoded pointer.
  - Retire `as_non_pointer_struct`: every caller in `mojito-checker`,
    `mojito-types`, `mojito-symbol`, and `mojito-comptime` goes back to
    `as_non_simd_struct`.
  - Checker guards to drop: `reconcile_origins` (`origins/solve.rs`),
    `defer_bound_mutability`, `conversion_instantiation`, and
    `direct_conversion_constructor` (`checker.rs`),
    `constructed_unification` and the copy construction
    (`declarations.rs`), the slice subscript (`indexing.rs`),
    `bind_unbound_tails` (`type_resolution.rs`), and the comptime lifting
    and `parameter_value_type` (`comptime_validation.rs`).
  - Types guards: `coerces`'s struct arm, `builtin_copy_is_value_read`,
    `closed_kind`, and `unqualified_type_name` (`types.rs`),
    `MetaTy::is_unresolved_struct` (`param_expr.rs`), and `source_type`
    (`ct.rs`).
  - Elaborator sites that wait on the checker: `declared_operator_receiver`
    and `witness_operator_receiver` keep a pointer's `+`/comparisons as
    builtin operators, since the checker lowers pointer arithmetic over a
    normalized index; `substitute_ty`'s pointer-provenance arm runs ahead
    of its struct arm (`mono/substitute.rs`), since the struct arm rebinds a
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
    `Ty::pointer_from_lit_ref` fix its four slots; the pin prints
    `std.memory.pointer.Pointer[True, {}, SIMD[DType.int, 1], {}, 0]`.
  - The mut-to-imm coercion is `coerces`'s pointer arm today; the struct
    arm rejects it without the declared implicit `__init__` (R2443).
  - Depends on R2487, R2513, R2443.
  - Model: Fable, Not Planned.

- [ ] **R2502 Pointer arms beside a struct arm answer what the struct arm
  already answers**

  Once both halves read the declared `Pointer`, these arms give the
  struct rule's answer and should go.
  - `drop_runs_no_code_within` (`mir.rs`): `Pointer` declares no `__del__`.
  - `carries_references` (`mir/facts.rs`): the struct arm sees the
    `Origin` argument.
  - `member_parts` (`mir/struct_reads.rs`).
  - `copy_is_identity`'s `|| ty.is_pointer()` (`types.rs`).
  - `modelled_trivial_register_passable` and the `Writable` row
    (`conformance.rs`).
  - The conformance bridges in `traits.rs` and `availability.rs`.
  - The pointer disjuncts in `type_resolution.rs` and the pointer
    construction arm of `call_inference.rs`, dead once the struct arm sees
    a pointer.
  - Keep the arms that are pointer semantics: address, place projection,
    FFI `CType`, provenance decode, and diagnostics.
  - Depends on R2501.
  - Model: Opus, Planned.

- [ ] **R2503 `types::bind_origin_params` binds a pointer's origin by an
  arm of its own, not as the struct's origin and `mut` arguments**

  `bind_origin_params` (`mojito-types/src/types.rs`) substitutes origin
  binders into struct origin arguments, then rebinds each pointer's
  provenance through a separate pointer arm that builds
  `symbolic_cast_pointer` itself.
  - The checker binds a pointer as any struct application:
    `substitute_struct_origins` substitutes each origin argument and each
    `mut` argument reading a bound binder's `mut` at once, and
    `Ty::new` refolds the pointer.
  - Do the same here: substitute a pointer's `mut` binder read from the
    bound origin's `static_mutability` (a symbolic cast's `m`) in the same
    `map_origins` walk, then delete the pointer arm and
    `symbolic_cast_pointer`.
  - Callers: `generics.rs::substitute_assoc`,
    `mojito-types/src/param_expr.rs`, and
    `mojito-analysis/src/analysis/inline_parametric.rs`.
  - The end state moves the checker's `OriginBindings` and its one pass
    down to `mojito-types`, which both then call.
  - Found while landing R2487 (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2504 The checked callable display drops a `ref` result, so a
  `ref`-result contract spells and keys as a value-result one**

  `write_callable` (`mojito-types/types.rs`) prints `-> {ret}` and ignores
  `FuncTy::ref_return`, where upstream's function type carries its result
  convention.
  - `ty_raw_in` (`symbol.rs`) keys a callable bound through that display,
    so `def(ref a: Int) -> ref[a] Int` and `def(ref a: Int) -> Int` bounds
    key alike (`apply$ov$F$Callable$def$Int$$$$$Int…`).
  - The declaration side keeps it as `FunctionTypeExpr::ret_reference`
    beside the referent annotation.
  - Probe: two overloads of one function whose callable bounds differ
    only in a `ref` result.
  - Found while landing R2491 (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1292 A MIR `try` may lack its `except` or `else` region, where
  upstream's `lit.try` always holds both**

  `MirInstr::Try` keeps `handler` and `orelse` optional, where
  `parseTryStmt` creates both regions for every `try`.
  - Upstream stubs an `except` holding `hlcf.unreachable` outside a
    raising context, and an `else` holding a lone `lit.try.yield`.
  - So the body's `try.yield` enters the `else` there, and only the
    `else`'s and handler's define the results.
  - Mojito's absent `else` makes the body's `try.yield` define the results
    instead, a special case in the VM cursor, Pliron's `lower_try`,
    `simplify-cf`'s `remove_trivial_try`, the verifier's `TryBody`, and
    `mem-2-reg`.
  - Fix: MIR lowering emits both stubs, `handler` and `orelse` stop being
    `Option`, and those special cases go.
  - Found while landing R1264 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R753 MIR still declares some bindings' slots itself**

  HIR's `Cfg::bindings` lacks a nested `def`'s closure slot and a local
  `comptime` binding's slot, which MIR declares through
  `Flatten::declare_binding_var`.
  - A parameter's binding is attached lazily too, by `binding_var`'s
    spelling fallback.
  - The lever: HIR declares every binding's slot into `Cfg::bindings`,
    and `binding_var` becomes a lookup.
  - Done when `declare_binding_var` is gone and the corpus MIR is
    unchanged.
  - Found while landing R636 (2026-10-13).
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
  - The lever: key by the linked struct's `ParamDecl`s, keeping a table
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
    num_fixed_args=]` and `_unqualified_type_name[type]` as library
    `def`s and `IsTriviallyMovable[T]` as a `comptime` alias, bound by the
    ordinary binder.
  - Probe: `infer_external_call` (`checker/ffi_calls.rs`) reads its
    bracket by position, with no declaration at all.
  - Probe: `TYPE_PARAMS` for `_unqualified_type_name`
    (`checker/call_inference.rs`) and `TypeList.contains`
    (`checker/constraints.rs`).
  - Probe: `T_PARAMS` for the `IsTrivially*` tests
    (`checker/constraints.rs`).
  - The lever: declare each in the bundled library and bind its
    application through `resolve_use_params`, deleting its table.
  - Done when only compiler-private names (`__param_list_address`, the
    storages) key by a table.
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

- [ ] **R2132 A parameter subscript's key rides its `Index` instruction
  as a run-time operand**

  `b[j]` on a `__getitem_param__[i: Int](self)` accessor lowers to
  `MirInstr::Index` with the key's register as its `index`, and the
  elaborator binds that register as one positional run-time argument
  (`SubscriptOperands { positional: 1 }`, `mono/specializer.rs`), though
  the accessor declares none.
  - Upstream's `b.__getitem_param__[j]()` has no run-time operand: the
    key is the op's parameter attribute alone.
  - Probe: over `struct Box[*Ts: AnyType]` whose `__getitem_param__[i:
    Int](self) -> Int` returns `i * 10`, reading no `self`, `comptime for
    j in range(3): print(b[j])` fails "binding subscript call to
    `Box.__getitem_param__` during argument removal: TooManyPositional {
    expected: 0, got: 1 }" (`mono/infer.rs`); an accessor that reads a
    field runs.
  - The lever: lower a parameter subscript's key into `param_arg_regs`
    alone, with no run-time `index` operand.
  - Found while landing R2121 (2026-11-12).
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
  - The lever: record each declaration's `ParamDecl`s at a site and have
    `CheckedStmtOp::Comptime`, `CheckedStructComptime`, and
    `CheckedTraitComptime` hold them.
  - Found while landing R630 (2026-10-13).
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
  - HIR binds the temporary into the loop's hidden source slot
    (`$iter<N>`, `for_loop` in `mojito-hir/src/hir.rs`), but the checker
    names no owner for that slot. `rebase_self_struct_result` therefore
    finds no `reference_actual` for `__iter__`'s receiver
    (`struct_iteration_protocol`), and the iterator keeps `SelfParam`.
  - Lever, upstream's shape: the loop's hidden owned binding is
    `__iter__`'s receiver, so its origin is that binding's. Mint the
    binding's owner at the loop site, as `materialize_borrow_owner` mints
    one for a temporary method receiver, and have HIR's `Bind` of the
    source use it.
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

  `ParamDecl::aligned_pairs` (`mojito-types/src/types.rs`) skips a
  struct's origin binders when the arguments hold no origin
  (`skip_origin_binders`), so a spelling with no origin still reads as an
  instance whose origins are unbound.
  - The lever: make the MIR verifier reject an instance of an
    origin-declaring struct that carries no origin
    (`misplaced_instance_argument`, `verify/scope.rs`), find its
    producers sites-first, then delete the erased-spelling readers.
  - Probe: `StructDeclaration::associated_type`
    (`mojito-checked/src/declaration.rs`) returns `None` for such a
    spelling, its last erased-spelling exit.
  - Probe: `ParamDecl::instance_argument_view` filters origins out for
    it.
  - Probe: `types_compatible` (`mir/verify/types.rs`) compares struct
    arguments with origins set aside, so one side holding none passes.
  - Found while landing R2364 (2026-11-19).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

- [ ] **R609 A type's identity below the check is its structure, not its
  storage**

  Mono, HIR, MIR lowering, and the MIR text reader build types without the
  compilation's context, so two equal types there may be distinct nodes and
  equality keeps a structural fallback where MLIR compares pointers.
  - Only the checker's recorded types are uniqued
    (`ParamContext::intern_ty`, at `body_carry`'s handoff); a type built
    later is a fresh node.
  - `ParamExpr`'s detached contexts (`ParamContext::detached()`, about 70
    sites below the check) have the same gap.
  - The lever: one compilation context reaches every phase that builds a
    type, carried by `CheckedProgram` across the waist, and `Ty::new`
    takes it.
  - Found while landing R585 (2026-10-10).
  - Depends on R610.
  - Model: Fable, Not Planned.

- [ ] **R610 A type carries decorations its identity leaves out**

  A callable type's transfer effects and a dictionary or set value
  argument's display spelling ride inside a `Ty` but take no part in its
  equality or hash, so a uniquing table must refuse such a type.
  - `Ty::carries_decorations` reports them, and `ParamContext::intern_ty`
    and `ParamContext::intern` decline to share such a node.
  - Upstream's uniqued types carry no payload their identity ignores.
  - The lever: transfer effects move to the callable value's checked facts,
    and the display spelling to the display's own record.
  - Found while landing R585 (2026-10-10).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R586 A register's type is a hash-map entry, not a register-indexed slot**

  `MirFunction::reg_types` and `var_tys` (`crates/mojito-mir/src/mir/ir.rs`)
  are hash maps keyed by register and variable number, while MLIR attaches
  a value's type to the value itself.
  - Decoding the bundled bodies' `reg_types` maps is 21% of the hot body
    decode (1.6 of 7.7 ms, measured outside the repository by decoding
    each field separately).
  - A `Vec<Option<Ty>>` sized by `n_regs` is the value-attached shape.
  - Every MIR consumer reads the maps, so the change is its own task.
  - Found while landing R584 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R589 A method's reference contracts are held as checker `RefSig`s
  beside MIR's coarser masks**

  A method's signature keeps each `ref` parameter's origin contract and
  mutability as a `RefSig` (`MethodSig::ref_params`, `ref_return`), while
  its MIR declaration holds `ref_params` and `param_writes` bool masks.
  - `ref_params` restates `param_conventions`.
  - `param_writes` derives from the conventions plus the mutability a
    `RefSig` decides.
  - The package keeps both: the residue's `RefSig`s and the declaration's
    masks.
  - Upstream's parameter type holds the reference contract, and nothing
    restates it.
  - The lever: the declaration holds each contract with its parameter, and
    the masks and the residue's `ref_params`/`ref_return` derive from it.
  - Related: R581 drops the mask the directory row restates.
  - Found while landing R574 (2026-10-10).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R788 A local compile-time binding of a non-application parameter expression still stores a slot**

  `comptime m = N + 1`, a folded `comptime n = 5`, `comptime m = f(1) + g(2)`, and an evaluated value (`comptime t = (L[0], L[1])`) each store one slot at the declaration, where Mojo's alias materializes every read.
  - The difference cannot be observed for these types (`Int`, `Bool`, trivially destroyed values), so this is structure only.
  - A binding of an application, or of a field chain of one, already has no slot: `Checker::local_comptime_application` makes each read a `CheckedOp::ParamConstant`, and `CheckedStmtOp::Comptime::denotes` tells MIR.
  - The fix widens that rule to every parameter expression the binding denotes, and gives `bind_evaluated` values a per-read evaluation.
  - A binding inside a lifted thunk (`EnclosingBinders::lifted`) also keeps a dead slot today; drop it in the same change.
  - Found while landing R523 (2026-10-13).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R900 A reflected field-name list read at an `Array` is built by
  the elaborator's list-literal construction**

  Problem: `materialize[names]()` over `comptime names =
  reflect[T].field_names()` runs `Array`'s list-literal initializer at each
  read, where the pin reads the `Array` its `field_names()` built at compile
  time.
  - The elements are `String`s, so no difference can be observed.
  - Upstream's `field_names()` is a stdlib function returning
    `Array[StaticString, count]`; once it is bundled, its compile-time value
    is a CTFE application, served as display constants are.
  - The fix deletes `array_display_construction`, `ConstructionDecls`, and
    `constructed_parameter_constant` (`mono/substitute.rs`).
  - Probe: `len(names)` and `names.length` over a reflected list are
    answered by `Checker::eval_reflection_expr` and the `len` arm of the
    reflection typing (`checker/reflection.rs`), where the pin applies the
    library `len` to the `Array` value; with `field_names()` bundled, both
    arms go (found while landing R1284, 2026-11-09).
  - Found while landing R789 (2026-10-14).
  - Depends on R324.
  - Model: Fable, Not Planned.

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
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R492 `ParameterList.get_span` addresses its elements through a
  compiler-private stand-in**

  Problem: the bundled `ParameterList` takes its elements' static address
  from `__param_list_address[*Self.values]()` (`MirInstr::ParamListAddress`),
  where upstream's body is `global_constant` over the list's
  `#pop.variadic_to_array` and an `unsafe_bitcast` of the array's address.
  - Porting upstream's body needs `std.builtin.globals` and an inline,
    trivially copyable `Array`; the bundled `Array` keeps its elements
    behind a `Pointer`.
  - The stand-in is admitted only in `std/builtin/variadics.mojo`.
  - Found while landing R325 (2026-10-08).
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R800 A compile-time subscript of a value pack is a checker rule, not
  `ParameterList.__getitem_param__`**

  `comptime e = vs[1]`, `Box[vs[0]]`, and `materialize[vs[i]]()` are
  compiled by the checker straight to a `ListGet` over the pack, where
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
  - Model: Fable, Planned.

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
    spelled as its pack, `Ts` and `*Ts` (`ParamDecl::binder`,
    `ParamDecl::list_reference`), so the `TypeList` probe above reads
    `TypeList[Movable, Ts]` where the pin's `Ts.values` is the list
    binder's own name.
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
  - Model: Fable, Planned.

- [ ] **R378 A function lifted for a compile-time expression evaluates
  again each local `comptime` binding it reads**

  Problem: `comptime L = [n, n * 2]` read by `comptime if L[0] == 3:` and by
  `range(len(L))` in `def f[n: Int]()` is evaluated once for each of the
  two, where the pin evaluates a `comptime` alias once per instance and
  every read names that value.
  - A thunk begins with the statement of each local `comptime` binding it
    reads that denotes no parameter expression (`thunk_prologue`, `mir.rs`):
    a display, and any value that is not arithmetic over the binders
    (`comptime b = n > 2`, `comptime t = (L[0], L[1])`).
  - `materialize[L]()`, and a value read off a display that is no `Int` or
    `Bool`, build the display again where they cross
    (`Flatten::build_display`).
  - The bindings served are pure, so the values agree with the pin's and
    only the work is repeated.
  - Bind each such binding's one application in the instance, and read an
    element of it as a parameter expression over that value.
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1471 MIR builds a bracket argument's register from its node
  beside the expression the check compiled**

  `flag[n + 1]()` in `def f[n: Int]()` carries the check's parameter
  expression as its instantiated argument, but MIR builds the argument's
  register again from the argument's checked node, where upstream reads
  sema's one `kgen.param.constant`.
  - The check records what it compiled only for an expression that applies
    a function (`Checker::record_compiled_expression`,
    `checker/comptime_validation.rs`).
  - Arithmetic over binders, and a `comptime for` variable's read, are
    rebuilt by `Flatten::value_binder_node` (`mir.rs`) through the same
    `ParamContext` builder, so the two agree today.
  - Lever: record every compiled bracket argument, local `comptime` value,
    and crossing operand, and let `value_binder_node` read records only.
  - Probe: `flag[n + 1]()` and `comptime k = n * 2` read by `print(k)` keep
    their output once `value_binder_node` builds nothing.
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
    with that callee's `mojito_types::ffi` row.
  - Its `float64` cache is `UInt128` tables, which need R2221's lane.
  - Probe: `Float64(-2.25).write_to(b)` into a writer that marks each
    `write_string` with `|` and wraps each `write` in `<`/`>` gives
    `|-2.25`, where the pin's Dragonbox writes
    `<|-><<|>|2><|.><<|>|2><<|>|5>`.
  - Depends on R65, R2221.
  - Model: Opus, Planned.

- [ ] **R2008 No builtin body of the bundled `struct DType` but its
  keyword `__init__` folds in the checker**

  Every other `@always_inline("builtin")` body of `stdlib/std/builtin/dtype.mojo`
  stays unfolded in `fold_builtin_bodies` (`checker/builtin_fold.rs`), so a
  compile-time `DType` predicate leans on the hand-written
  `ParamContext::dtype_predicate` where upstream's
  `foldInlineBuiltinFunction` folds the declared body.
  - The unfolded bodies: `_from_ui8`, `_as_ui8`, `__eq__`,
    `__ne__`, both `_match` overloads, every `is_*`, and
    `_is_non_index_integral`.
  - `__init__` folds: its signature's read of `Self._mlir_type` registers
    that member on demand before its body folds (R2007).
  - Cause: `ApplicableShape::applicable` (`comptime_validation.rs`) admits
    no `` __mlir_type.`!kgen.scalar<dt>` `` slot or result, so `_as_ui8`
    and `_match(self, mask: !kgen.scalar<ui8>)` are not applicable.
  - Cause: the fold reads none of the ops those bodies spell. `build_ct`
    has no `pop.dtype.to_ui8` or `pop.dtype.from_ui8` arm.
    `ParamOp::DtypeToUi8` is typed `SIMD[uint8, 1]` where upstream's op
    yields the builtin `ui8`. `mlir_op_operator` refuses the `ui8` ↔
    `!kgen.scalar<ui8>` builtin casts. `pop.simd.and` over
    `!kgen.scalar` storage is untested.
  - Check that `self == DType.uint` (in `is_integral`, `is_unsigned`)
    folds through the folded `__eq__` while bodies fold.
  - Probe: every `DType` builtin has a `folded_body`, and
    `is_floating_point` over a binder builds to the `_match` mask
    expression.
  - Probe: `_simd_dtype_checks` (`std/simd.mojo`), whose
    `dtype != DType.float4_e2m1fn` applies the unfolded `DType.__ne__`,
    folds (filed from R2749, whose package keeps no record of it).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2009 A `where` clause over a struct's builtin predicate is
  "unsupported generic where proposition"**

  A user struct over `!kgen.dtype` whose `@always_inline("builtin")` `is_fp`
  gates `def f[d: DT where d.is_fp()]()` is rejected, where the pin folds
  the call. Only the bundled `DType`'s predicates pass, through the
  hand-written `ParamContext::dtype_predicate`.
  - Cause: `build_ct` never folds a builtin method call. Only
    `constraint_operand` and `struct_operator_value` reach
    `called_application`, so `compile_generic_constraint`'s catch-all
    sees no expression for the call.
  - Lever: `build_ct` folds a call of a builtin with a folded body through
    `called_application`, as upstream's parser folds an inline-builtin call
    where it builds it.
  - Then delete `dtype_predicate_value` (`constraints.rs`),
    `ParamContext::dtype_predicate`, `DTYPE_PREDICATES`, and
    `dtype_predicate_folds_on_replacement`, and fix `ParamOp::DtypeToUi8`'s
    doc.
  - The folded display of a failed clause may change: re-check
    `assets/type_error/where_dtype_predicate_lacks_evidence.mojo`.
  - Probe: `rg "dtype_predicate|DTYPE_PREDICATES"` is empty, the std
    package builds, `assets/ok/where_dtype_predicate.mojo` runs, and
    `comptime if DType.float32.is_floating_point()` still folds.
  - Probe: `Tag[Bool(mlir_value=b.__mlir_bool__())]()` over `b: Bool`
    passed to `use[b](x: Tag[b])` fails ("expected Tag[b], found
    Tag[$comptime$k$c0(b)]"), where the pin runs it: `Bool.__mlir_bool__`'s
    builtin body is never folded.
  - Probe: a plain `Bool` method call as the proposition, `def a(self) ->
    Int where Self.k.near(K(0), 2)` over `struct T[k: K]`, is rejected the
    same way, spelled on `K` or inherited from a trait default, where the
    pin checks it: like `struct_comparison`'s, it is a kept application
    the elaborator runs.
  - Probe: the same call omitting a defaulted parameter of an inherited
    trait default (`Self.k.near(K(0))`) selects nothing:
    `Checker::list_default_wrapper` lists the wrapper's parameters without
    the trait member's defaults, which no `SignatureParam` carries.
  - Depends on R2008.
  - Model: Opus, Not Planned.

- [ ] **R2065 The elaborator keeps a `StringLiteral[v]` type under its
  template name, where any other struct application names its instance**

  `substitute_ty` (`mono/substitute.rs`) closes a literal's text but keeps
  the type `StringLiteral[text]`, so its per-text instance is never in the
  type, as `List$mono$TInt` is for a list. Upstream's type is the instance.
  - So `infer_call` (`mono/infer.rs`) needs `carries_instance_in_slots` at
    its two `self_instance` arms and in `uninstanced_owner_arguments`, and
    `Specializer::{table_owner, slot_instance_ty}` find a literal's member
    table from its bound text rather than its type.
  - Probe: without `carries_instance_in_slots`, every text's `__bool__`
    is one clone, `StringLiteral.__bool__$REMOVED$ARG`, so `print("b" and
    "c"); print("" or "a")` prints `c` and an empty line
    (`assets/ok/and_or_left_operand_converts.mojo`,
    `assets/ok/string_literal_generic_instances.mojo`).
  - Probe: letting the struct arm of `substitute_ty` rename the type
    (`StringLiteral$mono$V$22boom$22`) breaks every reader that keys on the
    `StringLiteral` name (`TyKind::string_literal_value`, the VM's
    `literal_text_argument`): `abort("boom")` reports "nominal String value
    is missing its byte buffer".
  - Lever: read a literal's text from its instance's bound `value` wherever
    `string_literal_value` matches the template name, then let the struct
    arm name the instance and delete the three arms above.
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
  - Cause: `LlvmIntrinsic::signature_error` (`mojito_types::llvm_intrinsic`)
    types only `SIMD` lanes and a `Bool`, so no operand may be an
    `Pointer` (LLVM's `ptr`).
  - The VM's `runtime::llvm_intrinsic` reads only lanes. A pointer operand
    needs a rule over the VM's typed memory, as `pop.pointer.*` has.
  - `FnLowering::lower_llvm_intrinsic` (`mojito-pliron`, `lower/simd.rs`)
    lowers only lane operands too.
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
    (`TyKind::KgenAddressSimd`), loaded through R221's `unsafe_bitcast` of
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
    in `mojito_types::llvm_intrinsic` before either backend admits it.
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

- [ ] **R1768 An anonymous callable contract's own binders are named
  references, where upstream's are signature slots**

  `GenericFuncTy.decls` holds a contract's binders as `DeclRef`s under a
  per-contract `$callable:…` owner; upstream stores a function type's
  parameters as signature index refs and renames them into a declaration's
  named refs where one is opened (`replaceIndexRefsWithNamedRefs`).
  - `canonical_generic_signature` (`checker/traits_support.rs`) rebuilds the
    slot form for every comparison instead of reading it.
  - `instantiate_generic_callable_value` (`checker/generics.rs`) binds a
    contract's arguments by spelling, not by slot.
  - The consumers that move with the representation: that function, call
    inference over `GenericFunc` (`call_inference.rs`), MIR lowering of
    callable-binder calls, and `native::mono` substitution; split the entry
    on planning if they outgrow one session.
  - Probe: two aliases with identical bodies, `comptime _B = def[d: DType,
    w: SIMDLength, //](SIMD[d, w]) thin -> SIMD[d, w]` and `_C` spelled
    the same, are different types: assigning an `OptionalReg[_B]` to an
    `OptionalReg[_C]` reports "type mismatch", where the pin prints
    `False`. Each contract's binders are owned by its alias (an inline
    spelling's by its nesting level), so identity follows the owner, not
    the spelling. A renamed binder (`e, v`) stays a different type, as at
    the pin.
  - Found while landing R1763 (2026-10-31).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2144 A generic function's type is apart from the generator type,
  where upstream has one**

  Upstream types a generic function as a `!kgen.generator` over its own
  parameters. Mojito keeps `TyKind::GenericFunc` beside
  `TyKind::Generator`, so each consumer reads both.
  - `Ty::generator_params` and `ParamContext::bind_params`'s
    `generator_shape` (`mojito-types/src/param_expr.rs`) view a
    `GenericFunc` as a generator for `#kgen.bind_params`.
  - Conversions (`generator_converts`), the MIR text, and the native
    layout (R1706) each have their own `GenericFunc` arm.
  - Folding the two is a contract change across types, checker, and MIR
    text. Split it on planning if it outgrows one session.
  - Found while landing R2111 (2026-11-12).
  - Depends on R1768 (the contract's binders move to slot form first).
  - Model: Fable, Planned.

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
  - Model: Fable, Not Planned.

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
    `cast_to_builtin` of the comparison (`ParamContext::i1_of_bool`).
  - The parameter domain's `index.cmp` has the same gap: it folds to the
    `Bool` comparison, not an `i1`, so `scalar_storage_expression`'s
    `Bool(value=…)` arm (`checker/constraints.rs`) keeps a fallback that
    reads a `Bool` operand as itself. Probe: once `index.cmp` builds as
    `i1_of_bool` of the comparison, that fallback deletes and
    `assets/ok/simd_length_struct.mojo` still runs.
  - Found while landing R1991 (2026-11-08).
  - Depends on R1957.
  - Model: Opus, Not Planned.

- [ ] **R1958 The MIR verifier does not type `literal.materialize`'s
  result at its target, where upstream's converted attribute is the
  value's type**

  `verify_value_instruction`'s `MaterializeLiteral` arm judges the target
  and the source but never the `dest` register's type, so a storage
  conversion into an `Int`-typed register verifies.
  - Lowering and the reader's pre-1.170 upgrade both type the result at
    the `!kgen.simd` target, so the rule should reject no emitted MIR.
  - Probe: a hand-written `literal.materialize { dest: %r1, value: %r0,
    target: kgen_simd { dtype: int, width: 1 } }` with `%r1` typed `Int`
    passes `mojito opt`.
  - Found while landing R1837 (2026-11-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1618 A compile-time argument computed by an inlined dunder keeps
  its function's parameter**

  `subscript_expr_fwd[n]`, returning `Grid(7)[n + 1]` over a
  `__getitem_param__[i]` that never reads `i`, keeps `n` and makes one
  instance per `n`.
  - Since R1551 `n + 1` is `SIMD.__add__`'s inlined body, a region whose
    result is the argument. The forward analysis (`mir::param_uses`) does
    not trace it into the removed binder.
  - Upstream folds the `@always_inline("builtin")` dunder into the
    parameter expression `n + 1`, which forwards as any other.
  - `Grid(5)[10 // n]` (`subscript_div_fwd`) forwards since R2826: the
    check lifts `10 // n`, and MIR reads its parameter constant.
  - `forwarded_parameters_leave_the_instance_key` in
    `tests/compiler_test.rs` expects two instances of
    `subscript_expr_fwd` until this lands.
  - Depends on nothing.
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

- [ ] **R1620 A moved-in pack capture forwarded whole fails MIR verification
  instead of the ownership check**

  `def relay() {args^} -> Int: return score(40, *args^)` inside a pack
  generic is rejected by the MIR verifier after `canonicalize` ("drop.var
  of slot $v1 ('args') that some path reaching it does not hold"), where
  the ownership check should report "'args' is uninitialized at return",
  as the pin rejects it.
  - The program is rejected either way: the diagnostic and the phase are
    wrong.
  - Pinned by `captured_outer_pack_forwarding_must_refill_the_captured_pack`
    in `tests/comptime_test.rs`, failing until this lands.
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
  - Model: Fable, Planned.

- [ ] **R1408 `__EnumStorage` is a compiler intrinsic with a `u32` tag,
  where upstream's is a library struct over `!kgen.variant`**

  An enum's storage is the intrinsic `TyKind::Variant` its operations select
  by case index (`__EnumStorage[...](payload, index=i)`, `storage[i]`,
  `get_discriminant()`), where upstream's `__EnumStorage[case_types]` is a
  struct in `std/builtin/_enum.mojo` over `!kgen.variant`, read through
  `pop.variant.discr_gep` and `pop.variant.bitcast`.
  - Its tag is the variant's `u32`, where upstream's
    `__enum_discriminant_dtype` picks `u8`, `u16`, or `u32` by case count,
    so `size_of` of an enum differs from the pin's.
  - Probe (from R2866): `pop.variant.discr_gep`'s result addresses a
    `!kgen.scalar<ui32>`, the layout's tag, where the pin's addresses the
    narrowest unsigned scalar that holds the case count
    (`verify/instr.rs` `variant_discriminant_ty`).
  - Port upstream's struct, with its conditional conformances and lifecycle
    bodies, once `__mlir_type` and `__mlir_op` accept the variant type and
    ops, and delete the intrinsic's checker arms.
  - Probe (from R1868): the bundled `Variant.set(init_with=)` assigns
    `Self(init_with=init_with)`, which builds a fresh storage, and
    `deinit_with` hands its handler `self._storage.unwrap[T]()`, where
    upstream's `_DefaultVariantStorage` writes in place through
    `unsafe_ptr[T]().unsafe_write(init_with=)` and destroys through
    `unsafe_ptr[T]().unsafe_deinit_pointee_with(deinit_func)`.
  - Found while landing `enum` (2026-10-25).
  - Depends on R1392 (`pop` ops in `__mlir_op`), R221
    (`Pointer.unsafe_bitcast`), and R1316 (`!kgen.pointer` values).
  - Model: Fable, Planned.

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
  - The shared policy is one function today (`ReflectQuery::answer`,
    `param_expr.rs`), so the answers agree; the shape does not.
  - Closing it means a bundled `Reflected` over intrinsics that lower to
    `ParamKind::Reflect`, with the built-in rules deleted.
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
  - Model: Fable, Not Planned.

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
    `__mlir_type[\`!kgen.struct<:\`, type_of(Self.Ts.values), Self.Ts.values, \` isParamPack>\`]`.
  - Found while landing R359 (2026-11-08).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Depends on nothing.
  - Model: Fable, Planned.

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
  - `KgenTarget` (`mojito-types/src/ct.rs`) gains an optional
    `opaque_plugin`, a MIR text and package format bump.
  - Probe: `assets/ok/std_plugin_hooks.mojo` keeps printing the pin's
    output.
  - Depends on R1695, R1696, R1700, R1697, R1701, and R223 (`downcast`).
  - Model: Fable, Planned.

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
  - Model: Fable, Not Planned.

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
    `mojito_types::ffi::CALLEES`, the VM's libc shim (`vm/libc.rs`), and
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
  `stdlib/std/string.mojo` matches the pin's behaviour but not its text,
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

- [ ] **R445 `ConstructTypeParam` is a special case of `ConstructType`**

  `T()` and `Ts[i]()` are carried by `MirInstr::ConstructTypeParam` (a
  binder, plus a pack index), while `types[i]()` is carried by
  `MirInstr::ConstructType` over the type expression, where the pin has
  one operation: the `Defaultable` initializer of a type-valued parameter
  expression.
  - Folding the nullary forms gives `T()` the operand `Ty::Param` and
    `Ts[i]()` the dependent selection, closed by the elaborator's one
    `ConstructType` arm (`mono::substitute::default_construct_parameters`).
  - Nothing waits on the VM: it runs concrete MIR only, and rejects both
    instructions as parametric when it loads a function
    (`machine/load.rs`).
  - Lowering sites: `expr_call.rs`, `expr_method.rs`, and
    `type_construction.rs` in `mojito-mir`; `inline_parametric`'s
    `constructs_binder` veto goes with the form.
  - `T(copy=x)` keeps its own form, or becomes a selected `Copyable`
    initializer call.
  - Probe: `inline-parametric` keeps the `each[Int, Bool]()` call over
    `comptime for i in range(len(Ts)): print(Ts[i]())`, and `one[String]()`
    over `print(T())` (bounds `Defaultable & Writable & Deinitable`), since
    the inlined construction would name the callee's binder, which the
    caller does not declare, though substitution already closes its type.
  - Found while landing R364 (2026-10-07).
  - Depends on nothing.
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
  - Model: Fable, Not Planned.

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
    `load_nested_closure`, which builds a `closure.make` over `k`'s
    captures for its method.
  - A thin sibling (`def k(v: Int) -> Int` with no captures) stays legal
    there, as at the pin, which prints `4` for it.
  - Probe: the program above, and the same `m` passed as a value
    (`var mm = m`).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1946 MIR still lowers a nested body without storage that
  captures, which no accepted program declares**

  Every capture-list `def` and capturing lambda is its storage struct, and
  a list-less `def` captures nothing, so the storage-less capture
  lowering that `@parameter` closures used is reached by no checked
  program the pin accepts (R1945 removes the one invalid program that
  still reaches it).
  - Delete the leading reference parameters a body without storage takes
    for its captures (`mir/nested.rs`: `capture_parameters`,
    `capture_slots`' parameter branch, the `storage.is_none()` arms of the
    lifted declaration's ownership and reference flags).
  - Delete `calls_nested_directly`'s storage-less capture arm and
    `lower_direct_nested_call`'s loaded-capture arguments
    (`mir/lower_expr/calls.rs`), and the captured places
    `emit_nested_closure` puts on a `closure.make`.
  - Make `mir::verify` reject a `closure.make` with captures, replacing
    `capture_binds` (`mir/verify/instr.rs`).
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
  - Drop `MirInstr::MakeClosure::captures` and `MirClosureCapture`
    (`mir/ir.rs`), its MIR text field, and the passes and analyses that
    read it (`inline_parametric`, `canonicalize`, `mem2reg`, `loans`,
    `moves`, `interior`, `scan`, `register_ends`, `verify/places.rs`).
  - Drop the captured-place splice of a devirtualized call
    (`Specializer::capture_arguments`, the `captures_are_empty` flag of
    `mir::callable_targets`) in `native/mono`.
  - Drop the VM's closure environment (`vm/exec.rs`) and Pliron's
    environment slots (`pliron/lower/support.rs`,
    `pliron/lower/closures.rs`), keeping the two-word callable value's
    layout until a thin function value needs no environment word.
  - Probe: `size_of[def(Int) thin -> Int]()` prints `16`, where the pin
    prints `8`, a thin function value being one code pointer.
  - Respell the pass cases that build a capturing `closure.make`
    (`inline-parametric/capturing_callable_binder`,
    `canonicalize/dead_reference_closure`,
    `mem-2-reg/reference_closure_slot`).
  - Depends on R1946.
  - Model: Opus, Not Planned.

- [ ] **R2677 `MirInstr::StoreRef` outlives its last producer**

  Since R2668 no lowering emits `place.store_ref`, and upstream has no such op: its `lit.ref.store` of a reference into a `!lit.ref` field is a plain `place.store`.
  - Delete the variant (`crates/mojito-mir/src/mir/ir.rs`) and every arm: `verify.rs`, `verify/{instr,places,regs}.rs`, `visit.rs`, `param_uses.rs`, `text.rs`, `text/write.rs`, `text/parse/instrs.rs`, the analysis `interior.rs`, `moves.rs`, `loans.rs`, and `scan.rs`, `lower-memory`, the VM's `exec.rs`, and Pliron's `lower/instr.rs` arm and `capability.rs`.
  - Drop its rows from `conformance/pliron-capability.tsv`, `docs/vm-instruction-set.md`, `docs/mir-text-format.md`, and `docs/notes/pliron-stage4.md`.
  - Check first that every older artifact spelling `place.store_ref` declares a `ref` field, which the 1.241 reader rejects; if one does not, bump the schema and reject the op at load.
  - Tests: `tests/verify_test.rs`'s `verifier_checks_store_ref_source_type_and_permission`, the `parse/tests.rs` sample instruction, and `tests/mir_test.rs`'s `StoreRef` assertion.
  - Depends on R2668.
  - Model: Opus, Planned.

- [ ] **R538 Storage paths for reference-valued elements outlive the last spelling of one**

  Problem: the checker, MIR, VM, and native backend keep paths for an element whose type is itself `ref[o] T`, though `List[ref[o] T]` and `Tuple[ref[o] T]` are now rejected at parse, as at the pin.
  - Sites: `infer_list_construction` and the `Tuple` arm of `infer_storage_value` in the checker, the element-slot comments in `crates/mojito-mir/src/mir/lower_stmt.rs` and `mir/verify/instr.rs`, and `MirInstr`'s element-handle note in `mir.rs`.
  - Some of these served closure capture storage's `ref` fields until R2667. Delete only a branch whose sole trigger is a top-level reference element; the `ref`-field ones went with R2668.
  - A bare `List[ref Int]` is a parse error too since R2537, so no source spelling forms a `Ty::Ref` element type.
  - Probe: the checker's element peels over an aggregate element type (`indexing.rs`'s element arms, `infer_reference_value`'s `Index` arm, `statements.rs`'s element read) fire on no corpus fixture. Once `!lit.ref` merges into `TyKind::Ref` (R2511) they would read through a `!lit.ref` alias element.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R695 `Set`'s literal constructor moves its elements in, where
  upstream's borrows them and copies each**

  Upstream's `Set.__init__(out self, *ts: Self.T, __set_literal__:
  NoneType = None) where Copyable and Deinitable` adds `t.copy()` per
  element, where std's takes `var *values` and requires only `Deinitable`.
  - A set display calls this constructor since R1338, so its shape is the
    display's.
  - Probe: `var s: Set[M] = {M(1), M(2)}` over a `Movable`-only `M` runs
    here and is rejected at the pin (no viable `Set.__init__`).
  - Probe: `{x, y}` over locals that are not `ImplicitlyCopyable` is
    rejected here and borrowed at the pin.
  - Probe: `{Token(3), Token(3)}` destroys `3` twice here and four times
    on the pin
    (`tests/vm_test.rs::discarded_set_elements_and_replaced_dictionary_values_are_destroyed`).
  - Lever: give `stdlib/std/collections/set.mojo` upstream's constructor,
    update that test's count, and add the `Movable`-only display as a
    `type_error` fixture.
  - Depends on R1414 (the display must bind its elements to a read
    collector).
  - Model: Opus, Not Planned.

- [ ] **R751 Explicit-destruction obligations are checked by an AST walk
  where upstream checks them in its CFG lifetime pass**

  Problem: `explicit_destroy.rs` walks the checked AST and models raise
  edges, operand consumption, and `try` joins by hand, where upstream
  reports abandonment from its lifetime pass over the lowered CFG.
  - Every edge the CFG has must be re-modelled in the walk: R749 added raise
    points, in-flight operands, and handler joins this way.
  - MIR already carries those edges, but moving the check below the
    `CheckedProgram` handoff is a waist decision (AGENTS invariant 5).
  - Its plan must split the move into one-session slices, each filed as
    its own entry before any lands.
  - Probe: `run_explicit_destroy` (`checker.rs`) walks the spliced
    syntax `splice_desugars` returns, with span-keyed facts; it is the
    one reader keeping that syntax half alive, which can go with it.
  - Found while landing R749 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

Upstream's generators keep control flow structured, as `hlcf` region ops,
until `LowerControlFlow` after elaboration, where Mojito's HIR builds a CFG.
The entries below close that gap, staged in
[`docs/structured-control-flow-plan.md`](structured-control-flow-plan.md):
the CFG lowering point moves down one consumer at a time, and the
follow-ups the landed producer stages filed come last.

- [ ] **R1261 The MIR verifier never checks that a register's definition
  dominates its reads, where MLIR's verifier rejects an operand that does
  not dominate its use**

  A structured body can read a register defined in a region it is not
  inside, and the verifier accepts it.
  - Upstream's region ops are SSA: a value defined in a region, a region
    argument included, is visible only in that region and those nested
    in it, and `mlir::verify` reports "operand does not dominate this use".
  - Mojito's `mir::verify` checks types and region terminators, but no
    definition-before-use rule, so the error surfaces at run time.
  - Probe: a `match.next` carrying a register defined in an earlier `if`'s
    elif condition region verifies; when the condition region does not
    run, the VM reads `None` ("operator Add is not defined for None and
    Int"), found while landing R1259 (2026-10-21).
  - Probe: a read of an `if`'s, `loop`'s, or `match`'s region argument
    after the op verifies.
  - Probe: a `comptime.for` whose operand is defined after the op
    verifies, and the VM reads `None` for it (found while landing R1260).
  - The fix is a scoped walk over each structured body, each region
    seeing the registers defined before it in the regions enclosing it
    plus its own arguments.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1262 `sccp` follows elif conditions and `match.next`s to the
  regions they enter, where upstream's `SCCP` gives an `if` with elifs and
  a `match` its generic treatment**

  Mojito's `sccp` enters only the arm a constant elif condition takes, and
  a `match` case only from an executable `match.next`, meeting each region
  argument with the values carried in.
  - `SCCP.cpp`'s `processControlFlowNode` sends a multi-arm `hlcf.if` to
    the generic path ("fall through to the generic path until that is
    supported") and has no `hlcf.match` case.
  - The generic path processes every region and puts each region argument
    and result at its entry state.
  - Mojito's form is sound but folds what the pin does not.
  - R1260 already leaves `match` results overdefined, as upstream does.
  - Probe: `tests/mir_passes/sccp/elif_argument_constant.mir` and
    `match_next_argument_constant.mir` fold where the pin keeps.
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1227 A comprehension lowers in MIR as an expression, so its
  clause cannot run a sequence or place target**

  Problem: `[f for [f, *_] in rows]` and `[q[0] for q[0] in xs]` are
  rejected ("a sequence or place target in a comprehension clause"),
  where the pin prints `2 1 4` and `2 7 8 8`.
  - Upstream's `emitComprehensionsAnd` (`ParserStmts.cpp:5466`) emits
    each clause as `emitForStmt`, the rest of the clauses as its body, so
    a clause target is a `for` target.
  - Mojito lowers the comprehension whole in MIR
    (`comprehension_clauses` in `lower_expr/ctrl.rs`), so a clause runs
    only a tuple target's extraction plan (`CheckedComprehensionUnpack`),
    never the statements R1136/R1137's sequence desugar and a place store
    are.
  - Lever: lower a comprehension as a nest of `for` statements through
    HIR, so a clause target is the `for` statement's desugar.
  - Probe: `conformance/probes/comprehension_sequence_target.mojo`.
  - Probe: `[k + 1 for k in d.keys()]` over a `var d: Dict[Int, Int]`
    with no later use of `d` stops with "invalid reference projection
    Field("_len") on <moved>", where the same `for` statement runs: the
    comprehension's temporary view does not keep `d` alive.
  - Found while landing R1138 (2026-10-20).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R892 HIR's block arena is a `petgraph` `StableGraph` that holds no
  edge**

  Since R873 no HIR terminator jumps between blocks, so `Cfg::g` is only a
  block store, and `Cfg::node_count`/`edge_count` describe a graph nothing
  builds.
  - Lever: a `Vec<BasicBlock>` in `Lower` and `Cfg`, with `BlockId` an
    index, and `mojito-hir`'s `petgraph` dependency dropped.
  - Callers: `mir::reassigned_names` walks `cfg.g.node_indices()`;
    `tests/hir_test.rs` and `tests/mir_test.rs` use the counts.
  - Upstream has no HIR, so this only removes a shape upstream lacks.
  - Found while landing R873 (2026-10-14).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R912 A removed parameter stays in its generator's signature and its
  callers' arguments**

  Upstream's `RemoveUnusedParams` rewrites the generator to drop the
  parameter and rewrites each caller, where Mojito records
  `MirFunction::removed_params` and the elaborator keys instances without
  it.
  - Every caller still binds the argument, and the instance binds a value
    its body never reads: `remove-unused-params` over `def f[n: Int](x:
    Int)` called as `f[3](1)` and `f[4](1)` records `removed_params: [f
    slot 0]` and keeps both callers' `instantiated_args`.
  - The pass (`analysis/unused_params.rs`) already walks the call graph
    callees first; it rewrites one function at a time, so the rewrite of
    the declaration's `param_decls` and of every `param_arg` and
    `instantiated_args` naming it needs a whole-program step after the walk.
  - The elaborator binds a removed parameter of a compile-time application
    only when its argument resolves (`demand_application`), since a caller
    may have removed the one it would forward: a `comptime if` thunk in a
    struct method called from a sibling that reads no struct parameter
    (`assets/ok/comptime_if_method_struct_parameter_unread.mojo`). That
    tolerance goes once the generator drops the parameter.
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1263 A call keeps the operand of an argument its callee removed,
  which no instruction defines, where `RemoveUnusedParams` rewrites the
  call**

  The pre-elaboration view (`mir::with_removed_argument_forwards_erased`)
  erases what computed such an operand but keeps its register in the call,
  so the elaborator binds the call against the callee's full declaration
  before `drop_removed_arguments` drops it per instance.
  - A body's walk that maps registers must count such a register as the
    body's own: the unroller renumbers it per clone
    (`FrameTables::dangling`, `mono/unroll.rs`), and `materialize_body`
    sheds its type (`shed_dropped_operand_types`). Upstream's `IRMapping`
    clone needs no such case.
  - Probes: `assets/ok/comptime_for_nested_unused_argument_instances.mojo`
    and `value_parameter_inferred_from_argument_type.mojo` run only with
    the unroller's `dangling` set.
  - The fix rewrites each direct call of a reduced generator to name it
    and pass no operand for the removed argument, as upstream's pass
    rewrites the caller.
  - Found while landing R880 (2026-10-21).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

- [ ] **R1495 A refined type parameter is not a type**

  Upstream rebinds a value of type `T`, in a scope whose `where` clauses
  or `comptime if` conditions add traits, to `downcast(T, Traits)`
  (`maybeEmitRefinementRebind`, `ExprNodes.cpp`), which converts back to
  `T` at no cost (`CastRemover`, `ExprConversions.cpp`). Mojito answers
  the refinement per query (`Checker::refined_bound`) and keeps `T`.
  - The lever, checker half: a refined `TyKind::Param` carrying its
    binder's merged bound, distinct from the binder yet coercing to it
    for free. A declref, field read, call result, or subscript of type `T`
    in a refined scope takes it, as upstream's rebinds do.
  - Member lookups then read the receiver's type, and
    `Checker::refined_bound` shrinks to building that type.
  - Risk: `Ty` identity and digest, and conformance caches keyed on
    scope-dependent answers.
  - Probe: a diagnostic over a refined value. The pin's chained-comparison
    rejection under `where conforms_to(T, Comparable)` on `T: Copyable`
    spells the type 'T(Comparable & Copyable)', Mojito 'T'.
  - The refined type stays inside the check: lowering spells the binder
    until R1496.
  - Found while landing R1365 (2026-10-27).
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R1496 A call through a refined bound records the bound beside its
  receiver instead of in the receiver's type**

  `call.method`, `binary`, and `subscript_call` carry `refined_bound` (MIR
  schema 1.114) so `mir::Callee::resolve` finds a requirement only a
  `where` refinement or a projection's declaring trait states. Upstream
  reads it off the receiver's `downcast` type.
  - The lever: lower R1495's refined type into MIR register and place
    types, so `Callee::resolve` reads the receiver type alone, and the
    `refined_bound` fields, `MirRefinedBound`, and
    `CheckedCallContract::refined_bound` go.
  - A projection receiver (`TyKind::Assoc`) resolves through its declaring
    trait's bound the same way.
  - `MirDeclarations::copy_is_identity` then sees a refined
    `TrivialRegisterPassable` too.
  - The pack-element assumption scan in `comptime_validation.rs` folds
    into the refined type.
  - Needs a MIR text and package format bump.
  - Found while landing R1365 (2026-10-27).
  - Depends on R1495.
  - Model: Fable, Not Planned.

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

- [ ] **R2338 `dead-argument-elimination` keeps a method's dead receiver**

  The pin's `DeadArgumentElimination` drops a concrete method's receiver
  once its inlined body stops reading it, as any other argument; Mojito's
  pass keeps it.
  - A method call, a resolved operator, and a subscript read or store pass
    the receiver as their own operand, not an argument, so dropping it
    means rewriting each such call of the method to a plain `call`, as the
    elaborator's `reduce_method_call` and `receiverless_subscript_call` do
    for a `_REMOVED_ARG` generator.
  - Probe: `struct W[T: G & Movable & Deinitable]` holding `var t: Self.T`
    with `@no_inline def get(self) -> Int: return self.t.tag()`, at a
    field-less memory-only `E` whose `tag` returns 7: the pin defines
    `W::get` at `E` with no parameter under `--emit llvm`, Mojito with its
    `ptr`.
  - Found while landing R2306 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Grow The CPU Standard Library *(demand-first)*

Track: `stdlib`.

The standard-library surface grows on demand toward the audited head: the
tuple, slice, optional/variant, and String surfaces, and the filesystem and
I/O residues left behind the landed files, streams, paths, and tempfile stage.
`docs/features.md` records what lands. Each entry below is a conscious,
recorded limit, listed in impact order: soundness of the executable oracle
first, then everyday spellings that reject today, then parity details. A
residue found inside a task moves to the task that owns its fix.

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
  - Depends on R2024.
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

- [ ] **R1123 `Tuple.first_of[T]()` returns the first element of type `T`**

  Problem: `t.first_of[String]() += "!"` is rejected ("no attribute
  'first_of'"), where the pin resolves the lookup at compile time and
  returns a reference, erroring when no element has that type.
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1125 `Hasher` drops `__init__` and `finish` reads `self`**

  Problem: the bundled `Hasher` requires `__init__(out self)` and
  `finish(var self) -> UInt64`, where the pin's trait requires neither:
  `finish(self)` borrows, construction comes from `Defaultable`, and
  `Dict`, `Set`, and `StringDict` bound their hasher
  `H: Hasher & Defaultable & Deinitable`.
  - `stdlib/std/hash/hasher.mojo` states the requirement set;
    `_ahash.mojo`, `_fnv1a.mojo`, and the user hashers in
    `assets/ok/hashable_hasher_protocol.mojo`,
    `hasher_upstream_spellings.mojo`, and `hasher_user_conformer.mojo`
    spell `finish(var self)`.
  - Probe: `hasher_user_conformer.mojo` with `Defaultable` dropped from
    `SumHasher(Defaultable, Hasher)` passes the check, which lets `Hasher`
    stand for `Defaultable` (`Checker::bound_default_constructs`, through
    its `__init__` requirement) under the bundled
    `hash[HasherType: Hasher]`, where the pin rejects it. Since R1283
    names the `Defaultable` witness at `HasherType()`, it fails at
    elaboration ("constructs the type `SumHasher` … after
    monomorphization") rather than in the check.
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
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1127 `RawFileDescriptor` holds a `c_int` with `-1` as its niche**

  Problem: the bundled `RawFileDescriptor` keeps `_value: Int`, an
  `__init__(value: Int = 1)` that accepts any integer, and no
  `unsafe_unchecked_value=` constructor, where the pin's takes `c_int`,
  aborts on a negative value, exposes `-1` through
  `UnsafeSingleNicheable` so `Optional[RawFileDescriptor]` is one word,
  and spells `stdout = RawFileDescriptor(unsafe_unchecked_value=1)`.
  - The 2026-10-17 re-pin renamed the struct from `FileDescriptor` and the
    field from `value`; the type and the niche are this entry.
  - The VM's `descriptor_value` and the Pliron `print` lowering read
    `_value` as an `Int`; a `c_int` reaches them as a `SIMD` scalar.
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

  Problem: compile-time Dict/Set key identity is structural `CtValue`
  equality, which diverges from upstream for a user-struct key with a
  non-fieldwise `__eq__`.
  - Structural equality is exact for every prelude key type.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R198 The typing probe re-checks the CTFE subprogram for every
  VM-bound expression**

  Problem: the typing probe checks the CTFE subprogram once more per
  VM-bound expression, a compile-time cost upstream does not pay.
  - No lever is named.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Upstream's `reduce` is `#kgen.param_list.reduce`. Port it through a
    compiler-private stand-in admitted only in `variadics.mojo`, as
    `__param_list_address` is, and record the stand-in in the module
    header.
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

- [ ] **R813 `FormatStruct` lacks upstream's callback `fields` overload**

  Problem: `ParameterList.write_repr_to` writes its text by hand, where
  upstream calls `FormatStruct(...).params(TypeNames[Self.type]())
  .fields(write_fields)` with a capturing `def write_fields`.
  - The bundled `FormatStruct` (`std/format/_utils.mojo`) has no
    `fields(fields_fn: Some[def[T: Writer](mut T)])` overload, though the
    checker accepts its parameter type.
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
  - Model: Fable, Planned.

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
  - Model: Fable, Planned.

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
    (`CheckedProgram::synthesizes_fieldwise_constructor`) is the overload
    to add; its symbol must then be overload-qualified.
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
  - Retype it to `TyKind::KgenPointer` of `Int8`.
  - Respell `StringLiteral.ptr` and `StaticString(_kgen)` as upstream's
    `Pointer[_, ImmStaticOrigin](_mlir_value=…).unsafe_bitcast[Byte]()`
    (the notes in `stdlib/std/builtin/string_literal.mojo` and
    `stdlib/std/string.mojo`).
  - Drop `is_bundled_kgen_string_source`'s address gate.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R222 `CStringSlice` views `Byte` elements instead of `c_char`**

  Problem: upstream's `CStringSlice` views `c_char` elements, Mojito's views
  `Byte`.
  - Upstream's type is now `CStringSpan`, built `CStringSpan(unsafe_from_ptr=
    ptr.unsafe_bitcast[c_char]())`; the bundled `CStringSlice` has only the
    `String` initializer.
  - Probe: `"ab".as_c_string_span()` and its deprecated
    `as_c_string_slice()` are unported for that reason, where the pin's
    `len(…)` prints `2` (found while landing R1655).
  - Probe: `var s = String("hello"); var c = s.as_c_string_span()` prints
    `5 True 5` at the pin for `len(c)`, whether `s.unsafe_ptr()` is
    unchanged, and `s.capacity_bytes()`: the literal's
    `FLAG_HAS_NUL_TERMINATOR` keeps the String static. The bundled
    `as_c_string_slice()` does the same; add the probe as an `assets/ok`
    fixture when the name lands (found while landing R2604).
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
  - A small port.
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
  - A small port.
  - Since `1.3.0.dev2026110105` the error-taking form also takes `var
    self` and `deinit self` (R1820).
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
  - Model: Fable, Planned.

- [ ] **R144 Time, random, and testing slices**

  Goal: deterministic testable cores, with host-dependent behavior behind
  runtime services.
  - Depends on nothing.
  - Model: Fable, Planned.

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
  - `KgenTarget::field` (`crates/mojito-types/src/ct.rs`) does not answer
    `target_get_field`'s `endianness` field. Add it, read from the data
    layout's leading `e`/`E`, together with `reads_field`.
  - Restore the `std.sys` re-exports of all three.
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

- [ ] **R1824 `std.io` has no owning `FileDescriptor`, and `FileHandle` is
  `Defaultable` with a non-consuming `close`**

  At `1.3.0.dev2026110105` upstream's descriptor surface is three types,
  where the bundled `std.io` has only `RawFileDescriptor`.
  - `FileDescriptor` owns a descriptor and is linear: `fd^.close()`
    raises if the close fails, and `FileDescriptor(copy_borrowed=)`
    duplicates one with close-on-exec.
  - `BorrowedFileDescriptor` is a copyable view carrying its owner's
    origin.
  - `RawFileDescriptor` gains a raising `close()`, and the descriptor
    reads, `fchdir`, and closes raise `IOError`.
  - `FileHandle` owns a `FileDescriptor`, is no longer `Defaultable`, and
    its `close()` consumes it. `NamedTemporaryFile` follows.
  - Port `stdlib/std/io/file_descriptor.mojo`, `file.mojo`, and
    `stdlib/std/tempfile/` from the pinned worktree, then the fixtures that
    call `close()` on a `mut` handle.
  - `assets/ok/file_handle_roundtrip.mojo` and
    `assets/ok/file_descriptor_stdout_order.mojo` are `ledgered` in
    `conformance/assets-mojo-rejects.tsv`, and
    `assets/runtime_error/file_read_closed_handle.mojo` in
    `conformance/assets-mojo-errors.tsv`, until this lands.
  - Ledger name: `file-handle-roundtrip`, `file-descriptor-stdout-order`.
  - Found at the 2026-11-01 re-pin.
  - Depends on nothing.
  - Model: Opus, Not Planned.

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
    initializer, `__len__`, and the `Sized` conformances, keeping `count=`
    as upstream's deprecated spelling.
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

- [ ] **R1954 An older artifact's parameterized associated type keeps
  its one-binder pack arguments**

  The reader regroups an older artifact's arguments around a pack's two
  binders only where the application names its target (R1911), and an
  `assoc` record names no owner whose binders its arguments align with.
  - Probe: a 1.158 artifact holding `assoc { base, member, arguments }`
    for a parameterized associated type declared `[*vs: Int]` reads its
    arguments one short of the declared binders.
  - Also: the visible `TypeList` of an older type pack takes the trait
    set of its bounds without the checker's implication pruning
    (`canonical_trait_set`), which the reader cannot consult.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1297 The MIR text reader hangs on an unbalanced type**

  `mojito opt` on an artifact whose register type reads
  `variadic_pack(struct_type { name: Token) }` (a `)` where the record's
  `}` belongs) never returns, where it should report the malformed type.
  - Reproduce by truncating a `reg_type` in any
    `tests/mir_passes/*/*.mir` case that way and running `mojito opt` on it.
  - Where it loops is not yet located.
  - The type grammar is read in
    `crates/mojito-mir/src/mir/text/parse/types.rs`.
  - Done when that input fails with a located diagnostic, pinned as an
    error case in `tests/mir_passes/`.
  - Found while landing R1102 (2026-10-23).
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
  - A body whose inputs are unchanged since the previous checker pass takes
    that pass's facts (`checker/body_carry.rs`), so the later passes of a
    compilation are cheap. The first pass still infers every prelude body.
  - `explicit_destroy` re-derives deinitability per struct per pass.
  - Only then cache the elaborated/checked stdlib across processes.
  - R148, R149, and R150 are named costs under the same goal and land in
    any order.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R148 A carried checker pass still copies every fact it keeps**

  Problem: a pass that carries nearly every body still costs about a third
  of an inferring pass (`check_program.bodies` under `--timings`).
  - The carry clones each logged entry into the fresh checker's stores and
    hashes every site's syntax, once per pass (`body_carry.rs:carry_body`,
    `def_syntax_hash`).
  - Moving the previous pass's stores into the fresh checker and removing
    the entries of the bodies it infers would replace the copies.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R150 Request identity names binding identities through origins**

  Problem: a tuple, t-string, struct-instance, or method request whose type
  carries an origin rooted at a binding compares by that binding's numeric
  identity, so two rounds that number a body differently see two requests.
  - Carry-over keeps a re-inferred body inside the identity range it had
    (`scopes.rs:reserve_owners`), which is what keeps the request set stable
    today.
  - The elaborator erases origins when it names the clone
    (`mono.rs`), so the requests could be compared with origins erased.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R151 Feature and target options**

  Goal: checked CLI/build configuration recorded in artifacts and
  diagnostics.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R152 Compiled package artifacts**

  Goal: a versioned `.mojoc` representation (modules stay non-first-class).
  - Per-directory resolution order: source package, `.mojoc`, source module,
    legacy `.mojopkg`.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R153 Debugging metadata and inspection**

  Goal: stack/source diagnostics, MIR inspection, and debugger-oriented
  value rendering.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R154 Testing tools**

  Goal: Mojito-native assertions, expected-error tests, and
  differential-harness integration.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R156 Three `comptime_test` callable-argument tests stop in
  elaboration**

  Problem: `specialization_retains_defaulted_thin_callable_arguments`,
  `nested_specialization_retains_capturing_callable_arguments`, and
  `callable_contract_binder_shadows_the_enclosing_binder` fail with an
  elaboration error since the VM runs concrete MIR.
  - The errors: "monomorphization cannot resolve parameter `callback`",
    "binding call to `main$add` during monomorphization: Missing(\"value\")",
    and a parameter type that "keeps symbolic type `def[T: Copyable &
    Deinitable](T) thin -> T`".
  - Each program ran on the erased VM. Whether the elaborator or the test's
    expectation is wrong is not yet known.
  - Found on `da941aee` while `comptime_test` was run for the struct-method
    templates (2026-10-01).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R587 `--timings` drops every span the elaborator thread records**

  `mojito --timings run` reports no `package.body.*` span, and no other
  span recorded while elaborating, because the elaborator runs on its own
  thread and timing events are per-thread.
  - Timing events are `thread_local!` (`crates/mojito-common/src/timing.rs`).
  - `native::mono` elaborates on a scoped thread named `elaborator`
    (`crates/mojito-native/src/native/mono.rs`).
  - Only counts recorded afterwards on the main thread survive, such as
    `package_bodies_decoded`.
  - `emit-mir` shows the spans because it decodes on the main thread.
  - Found while landing R584 (2026-10-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R157 Distribution reproducibility gate** *(last)*

  Goal: the release check rebuilds, tests, documents, and reproduces
  conformance from the crates.io archive alone.
  - It stays last whatever else moves.
  - Depends on every other entry in this track.
  - Model: Fable, Planned.

- [ ] **R439 The VM runs `format` about fifteen times slower than the Rust
  formatter it replaced**

  Problem: 10,000 `"{} and {}".format(i, "x")` calls take 35.6 s in a
  release build, against 2.3 s before `format` became the bundled Mojo
  port.
  - Each call parses the template in interpreted Mojo; an
    `Optional[Int]` round trip alone costs about 0.13 ms in the VM.
  - Found while landing R421 (2026-10-06).
  - Depends on nothing.
  - Model: Fable, Not Planned.

### Code Organization Follow-Ups *(behavior-preserving)*

Track: `code-org`.

The module splits (`docs/symbol-map.md`) removed every file over 3,000
lines. The rest needs semantic extraction, not line moves.

- [ ] **R158 Shrink the 2 kloc band** *(standing)*

  Split these further only along a cohesive seam, while touching them:
  - `checker/traits.rs` (2,629), `mir/lower_stmt.rs` (2,595),
    `checker/inference.rs` (2,520), `checker/statements.rs` (2,471),
    `ast.rs` (2,464), `mir.rs` (2,426), `checker/type_resolution.rs`
    (2,395), `checker.rs` (2,232), `vm/machine/load.rs` (2,146),
    `checker/declarations.rs` (2,118), `mir/text/write.rs` (2,116).
  - Depends on nothing. Split one of these only while touching it for
    another task.

- [ ] **R692 An interior invalidation's `include_base_generation` has no
  producer**

  Problem: no checked fact sets `InteriorInvalidation::include_base_generation`
  since R685 stopped a `Dict` lookup from replacing its `value` generation,
  yet the flag still rides through `mojito-checked`, MIR's
  `InvalidateInteriors`, the text format, and the interior analysis.
  - Delete the flag end to end, with the MIR text minor and package format
    bumps that removing a required field needs.
  - Found while landing R685 (2026-10-13).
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
  sort key — whose value is exactly one of `Opus, Planned`, `Opus, Not
  Planned`, `Fable, Planned`, or `Fable, Not Planned`, and nothing else. Fable
  is for work that changes a contract, spans phases, or has no named lever;
  Opus is for work whose site and rule are both known. Planned means the entry
  needs a plan before code; Not Planned means it is taken as-is. Any rationale
  goes in its own bullet before the Model bullet.

## Working Rule

1. Start with a self-hosted library or small user-facing acceptance case.
2. Record the current failure with a focused test.
3. Implement the smallest compiler change that makes the program honest.
4. Add positive and negative coverage at the owning compiler phase.
5. Run `scripts/check` before marking the task complete.
