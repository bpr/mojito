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

Next free ID: **R2767**.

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

- [ ] **R2666 With the pre-elaboration pipeline off, an instance body's
  implicit `mut=` binder of an unbound-origin parameter is unresolved**

  The elaborator stops with "unsupported monomorphization cannot resolve
  parameter `$mut_coefficients`" in `_horner_evaluate` when
  `MOJITO_PRE_ELABORATION=0`, where the pipeline-on run and the pin print
  the fixture's output.
  - The binder is the implicit `mut=` R2376 declares for a parameter over
    `Span[T, _]` or a bare `StringSpan`. Something in the instance body,
    likely a lifted `comptime` evaluation whose applied binders leave out
    origin and `mut=` binders (`binders_in_scope`), reads it unbound.
  - Probe: `assets/ok/simd_pow_dunders.mojo` (`_horner_evaluate`'s
    `len(coefficients)` application, "VM CTFE failed for `len$ov$T$Sized`:
    frozen pointer", since R2640 reads `$mut_coefficients` in its type);
    `assets/ok/comptime_pow_applies_dunder.mojo` runs since R2640.
  - Probe: `assets/ok/string_span_literal.mojo` (`StringSpan.__ne__`'s
    `$mut_rhs`).
  - Present at R2376's landing commit (028c53067), before R2639.
  - A user `comptime` expression reading an origin's `mut=` binder fails
    the same way at check time, and stays rejected (`docs/non-goals.md`,
    "Rare origin-binder shapes stay rejected"). Fix the library's implicit
    binders, not that shape.
  - Found while landing R2639 (2026-11-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2671 A subscript's analysis-layer readers re-derive the
  accessor's value arguments from its operand registers**

  `MirSubscriptCall::instantiated_args` records the arguments the check
  solved for a subscript's accessor (B1d of
  `docs/call-application-plan.md`), and the elaborator binds from it
  alone (R2628). `inline_parametric`'s `subscript_parameter_arguments`
  and `call_defaults.rs`'s three `bindings_of` subscript sites still bind
  the accessor's value binders from `param_arg_regs`, passing
  `bindings_of` no application. Upstream's rewritten call carries the
  application alone.
  - Read the record at each site and delete the register-derived binding;
    `remove-unused-params` already drops a removed binder's entry from
    the record.
  - Probe: `assets/ok/tuple_one_element.mojo` (`Tuple.__getitem_param__`),
    `dunder_setitem.mojo`, and `parametric_setitem_store.mojo` with
    `MOJITO_PRE_ELABORATION=1` and `=0`, whose output must not change.
  - Found while landing R2628 (2026-11-27).
  - Depends on nothing.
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
  - A pin probe must compile a fresh copy of the source: `mojo` caches
    compilations.
  - Found while landing R2160.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2756 A direct call and a construction record no call contract,
  so a compile-time one is bound again against the syntax-built table**

  The call check records a `CheckedCallContract` for a method call, a
  subscript, and (in a compile-time position) a static call through a
  type. A call of a module `def` and a struct construction record only an
  `overload_target`, so `selection_at` (`checker/comptime_validation.rs`)
  binds their arguments again through `applied_arguments`. Upstream's
  `CallEmitter` binds every call once and `emitCallInParamContext` wraps
  that bound call in `#pop.apply`.
  - Record the contract where the call stands in a compile-time position,
    as `record_static_call_contract`
    (`checker/method_calls/call_contract.rs`) does, so MIR, which reads
    `SelectedCall` before a direct call's other facts (`callable_target`
    in `mojito-mir/src/mir.rs`), sees none on a run-time call.
  - Sites: `infer_callable_ty` and `infer_generic_call` (a plain and a
    generic `def`), the overload probe in `infer_call`, a call through a
    function-valued module constant (`folded_function_callee`), the pack-
    element and type-parameter constructions, and the initializer
    selection that records a construction's `overload_target`
    (`checker/declarations.rs`).
  - `contract_selection` rejects a constructing target. A construction's
    contract must give it the instance and the `Self` slot that
    `table_selection` passes to `applied_arguments`.
  - Probe: while the library packages (a fresh `MOJITO_CACHE_DIR`), a
    trace on `table_selection` fires at 513 distinct sites. 329 are
    constructions (216 `SIMD`, 31 `DType`, 15 `IntLiteral`, 13
    `SIMDLength`, 10 `Scalar`), the rest module `def` calls
    (`_get_kgen_string`, `bit_width_of`, `is_defined`,
    `_integral_type_of`).
  - Probe: a direct call or a construction in a parameter position
    (`h[mk[inc](4).v]`, `W(5)`, `Self(x)`), including a construction the
    check spelled in its place (`StaticTuple` in `std/simd.mojo`).
  - Probe: `assets/ok/comptime_*` keep their output on both backends.
  - Probe: `DefaultPlugin`'s `comptime name =
    _get_kgen_string["default"]()` (`std/_plugin`) converts `"default"`
    through `implicit_parameter_application`, which reads
    `StringSpan.__init__`'s table entry before the aliases-phase classify
    has classified it, so a demanded `Types(DefaultPlugin)` fails "a
    parameter argument converted by `StringSpan.__init__$ov$StringLiteral…`
    is not supported yet". The conversion applies the initializer its
    check resolved through the registered signature instead.
  - A direct call typed inside a builtin fold must not record body facts
    at the fold-body span (`record_folded_builtin_call`), which the body
    check later reads as a folded constant.
  - Plan: `docs/comptime-evaluator-plan.md` §D4.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2757 A compile-time operator picks its dunder itself instead of
  applying the one its check bound**

  `infix_value` and `inverted_value` (`checker/constraints.rs`) spell
  `a op b` as a fresh `a.__op__(b)` call (`dunder_call`) and try the
  forward dunder before the reflected one. Upstream's parser spells the
  operator as the call its check resolved, so the bound call is applied.
  - The spelled call takes a fresh syntax id, so it never reads the
    contract the operator's check recorded at its own occurrence.
  - Keeping the occurrence's id is not enough. In `"`" + name` over
    `name: StaticString`, the check bound the reflected
    `StringSpan.__radd__`, while the forward `StringLiteral.__add__` is
    tried first. That call then fails "binds 3 of its 2 parameters".
  - The candidate order must follow the check's selection: forward or
    reflected, by the contract's target.
  - Probe: `target/probes/R2740/strlit.mojo`, and the library's `"`" +
    name` in `std/math.mojo`, `std/sys/defines.mojo`, and
    `std/memory/address_space.mojo`.
  - Probe: `Bool` and `SIMD` operators over parameter operands in the
    library (`~self & rhs` in `std/builtin/bool.mojo`, `width == 1` in
    `std/builtin/dtype.mojo`), which reach `table_selection` with no
    contract.
  - Plan: `docs/comptime-evaluator-plan.md` §D4.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2758 Struct shells and the shells-phase alias rounds are typed
  before any struct member registers, so a demand they record is never
  served**

  Upstream's `Signatures.cpp` emits a declaration's signature when a use
  first needs it. Since R2746, module constants, aliases, and traits are
  items `Checker::with_demands` (`checker/demand.rs`) retries from the
  traits phase on, and each module constant's fold is one before the
  shells. A struct shell, its parameter defaults, the alias rounds beside
  the shells, and the first pass over trait constants still run once,
  before any struct member may be demanded.
  - Serving a demand there is unsound until a member read records one
    in those phases (R2759): an early signature reading
    `Self._mlir_type` or a `comptime` member registers silently degraded.
  - Add `Demand::Shell`, recorded by `structs`' pending own keys
    (`declared_structs` not yet in `predeclared_structs`). Give
    `check_struct_shell`'s self-check and the shell parks a
    non-recording `registered`.
  - Wire `check_struct_shell` (the shells loop, `retry_deferred_shells`,
    and the types loop's deferred shells), `complete_shell_defaults` (one
    shell at a time, undoing a completed default), the shells loop's alias
    registration, `retry_waiting_aliases`, and the first pass of
    `bind_module_trait_constants`.
  - Then delete `settle_deferred_shells`, `retry_waiting_aliases`, and
    `alias_dependency_order` if their loops do no work.
  - Known breakages to fix first: running `ImmStaticOrigin`'s
    registration twice in the shells phase gives `StringSpan[mut]` for
    `StringSpan[false]` in `GraphemeSliceIter.__init__`. Serving
    `SIMD.__init__` there registers a signature whose MIR calls
    `SIMDLength.__init__$ov$Int` with a compile-time application.
    Reproduce with `target/probes/R2746/prototype.patch` and
    `PROBE_OLDALIAS`.
  - Probe: the shells-phase spans `default_hasher`, `stdin`/`stdout`/
    `stderr`, `MOJO_VERSION`, `ImmStaticOrigin`, `ASSERT_MODE`, and
    `DEFAULT_CAP`, which fail to type in the alias rounds.
  - Probe: `CompilationTarget`'s default `_current_target()`
    (`std/sys/info.mojo`) and `_constrain_fp_type[dtype]()`
    (`std/utils/numerics.mojo`), which complete in
    `complete_shell_defaults` with the table's selection.
  - Probe: `settle_constructing_aliases` (`checker/statements.rs`) still
    settles `CurrentPlugin` (`std/_plugin/_impl.mojo`) in the signatures
    phase. Its value evaluates `Pending` in the aliases phase, so it parks
    as `AliasRegistration::AwaitsSignatures`. The loop leaves
    `ImmStaticOrigin`, `DEFAULT_CAP`, `_DEFAULT_COMPARISON_ORDERING`,
    `ASSERT_MODE`, `tau`, `stdin`/`stdout`/`stderr`, and `MOJO_VERSION`
    as values. Delete the loop and `AwaitsSignatures` once none waits.
  - Probe: a demanded `Trait(UnionLike)` fails "unknown type
    `TypeList`" in the traits phase, because `TypeList`'s shell is
    deferred, and `Optional` and `OptionalReg` wait on it (R2748 plan's
    measurement).
  - Measure with the R2746 plan's trace (`target/probes/R2746/trace.patch`,
    `fails.py`). Stop when no shells-phase span fails to type.
  - Plan: `R2746-module-constants-aliases-shells-traits-and-plan.md`,
    the shells entry.
  - Depends on R2747 and R2759 (a shell's reads are demands only once a
    struct's members are demandable from the shells phase on).
  - Model: Opus, Not Planned.

- [ ] **R2759 The builtin-folds phase serves no demand, so its items
  read the table where upstream folds a builtin at its call**

  A struct's `comptime` members and fields are a demand
  (`Demand::Types`, `checker/struct_types.rs`) from the traits phase on,
  and the aliases-, types-, and signatures-phase runs of
  `classify_applicable_signatures` and `compile_application_constraints`
  serve what they read. The builtin-folds phase runs its items
  (`classify_applicable_signatures`, `fold_builtin_bodies`,
  `reclassify_signatures_over_folded_builtins`,
  `compile_application_constraints`) with no driver. Upstream's
  `foldInlineBuiltinFunction` folds a builtin when a call of it is built.
  - Serving there is unsound in two ways, both reproduced by passing the
    driver (`target/probes/R2747/session.patch`).
  - An alias the pre-fold classify serves keeps the application of a
    builtin not yet folded: `comptime U8x16 = SIMD[.uint8, 16]` keeps
    `SIMDLength(16)`, and the library fails to package ("expected
    `SIMD[DType.uint8, SIMDLength(16, 16)]`").
  - `SIMD.__init__`'s group served inside the fold registers before
    `SIMD`'s members can be demanded, gains an applicable `from_int`
    slot, and `assets/ok/always_inline_builtin_runtime_fold.mojo` and
    `comptime_simd_initializer_applications.mojo` fail ("keeps the
    parameter constant `from_int`").
  - Add `Demand::Fold(symbol)`, recorded by `folded_builtin_call`
    (`checker/comptime_validation.rs`) for a builtin of this module whose
    body is still pending, and served by folding that body.
  - Then call `DemandDriver::open_struct_types` at the end of the shells
    phase, pass the driver to the four items, and delete
    `register_builtin_result_members` and `resolved_builtin_struct_fields`
    (`checker/builtin_fold.rs`).
  - Typing a fold-body call at run time writes the span's
    `folded_builtin_calls` entry, which the body check later reads: keep
    such typing in a compile-time position.
  - Probe: the folds' method groups of `SIMD`, `SIMDLength`, `Bool`,
    `IntLiteral`, `FloatLiteral`, `DType`, `Origin`, and `StringLiteral`,
    the `def`s `_uint_type_of_width`, `bit_width_of`, and
    `_integral_type_of`, and the field reads `SIMD._mlir_value`,
    `AddressSpace._value`, and `Ordering._value`.
  - Probe: the ranked selections `SIMDLength(1)` in a `comptime assert`,
    `SIMD.__bool__`'s `Self(0)`, and `SIMD.__init__`'s `comptime res`
    (`std/simd.mojo`), and `SIMD.to_bits`' default.
  - Probe: the library's package matches the one built before the change
    (`target/probes/R2747/c_base.strings`), apart from newly folded
    entries each explained, and the two fixtures above and
    `always_inline_builtin_arithmetic_fold.mojo` keep their output.
  - Probe: the pre-fold classify reads a slot typed by a struct member
    before it registers. Since `Optional`'s raw-`None` initializer takes
    upstream's `NoneType._mlir_type`, the applicable entry
    `CompilationTarget.unsupported_target_error@applicable0` records no
    `Optional.__init__$ov$None` conversion for its `operation` and `note`
    defaults (the function's own defaults still do). No program observes
    it yet. The package should list those two references again.
  - Plan: `R2747-builtin-bodies-fold-and-applicable-signatures-plan.md`,
    the folds entry.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2761 A demanded module `comptime` whose value is no type waits
  for the functions phase instead of settling as a value**

  A parameter-free module `comptime` whose value is a struct construction,
  a display, or a lifted call stays pending until
  `settle_pending_declarations` in the functions phase. Each read of it
  before then records an `Alias` demand, which `serve_alias`
  (`checker/statements.rs`) gives up as "awaits types". Upstream's
  emission types the declaration once, and whether it is a type or a
  value is a property of that typing.
  - Cause: `register_module_alias_when_declared`'s
    `unregistered_structs` ranges over `declared_structs`, which attaches
    the package's set (`interface.rs`), so in any module importing the
    library it is always true.
  - Make it range over this module's own structs, and have `serve_alias`
    settle the name when the registration decides the value is no type.
  - An `AwaitsTypes` or `AwaitsSignatures` result caused by a struct
    shell, member, or initializer not yet registered becomes a demand for
    that declaration, never a park.
  - Probe: the R2748 measurement (`target/probes/R2748/measure3.patch`,
    `sweep.sh`) shows no `aliaserr … awaits-types` for
    `comptime_frozen_struct` (`G`), `comptime_local_display_applications`,
    `comptime_module_constant_parameter_values`,
    `comptime_module_sized_scalar_constant`, `comptime_slice_application`,
    `generic_ctfe_associated_value`, `comptime_struct_string_field`,
    `ctfe_module_constant_requests`,
    `ctfe_module_display_constant_requests`, `generic_ctfe_value_param`,
    `mlir_pop_array_ops` (`FIVES`), `simd_comparison_dunders`,
    `simd_prefix_operator_runtime_fold`, and
    `comptime_applied_constant_in_signature` (`assets/ok`).
  - Probe: `type_error/comptime_layout_constant_mismatch`,
    `comptime_struct_missing_field`, and `ctfe_constant_cycle` keep their
    verdicts.
  - Plan: `R2748-a-demanded-registration-that-fails-is-plan.md`, slice B.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2762 A generic module `comptime` read before it registers is no
  demand, so the reader degrades silently**

  In `assets/ok/where_applied_field_type_clause.mojo`, `g`'s `where
  IsN[n]` reads the generic `comptime IsN` before it registers. The
  clause fails "unsupported generic where proposition" in the pre-shells
  span and the traits phase, and the registration is given up softly.
  Upstream emits the generic declaration at its first use.
  - Cause: `DemandDriver::new` (`checker/demand.rs`) and
    `mark_aliases_pending` (`checker/statements.rs`) keep only
    `comptime`s with no `type_params`.
  - Include the generic ones, and have `serve_alias` register them as
    `register_module_alias_when_declared` already does.
  - Probe: the R2748 measurement shows no `fnerr g` for the fixture, which
    keeps its output.
  - Plan: `R2748-a-demanded-registration-that-fails-is-plan.md`, slice C.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2763 A demanded struct's types wait for the traits it conforms to**

  `serve_struct_types` (`checker/statements.rs`) gives a struct's types up
  while any trait the struct conforms to is still registering
  (`conforms_to_pending`). In the traits phase that trait is often the
  item whose registration demanded the struct: `Writable` reads `Int`,
  `Int` reads `DType.int`, and `DType` conforms to `Writable`. Upstream
  emits a member the struct declares without its conformances. Only a
  default the struct takes from a trait needs that trait.
  - With R2760's per-member demands, a declared member registers without
    the struct's conformances, and only a member inherited as a trait
    default records `Demand::Trait`.
  - Delete the `conforms_to_pending` give-up.
  - Probe: the R2748 measurement shows no `typesearly` for `DType`,
    `SIMD`, `DefaultPlugin`, `Optional`, `OptionalReg`, or
    `assets/ok/generator_value_unapplied.mojo`'s `A` (waiting for
    `HasGet`).
  - Probe: the cascades `Types(CompilationTarget)` ("`DefaultPlugin` has
    no `HookFor`") and `Function(bit_width_of)` ("`CompilationTarget[…]`
    has no `current`") go with it.
  - Plan: `R2748-a-demanded-registration-that-fails-is-plan.md`, slice F.
  - Depends on R2759 and R2760.
  - Model: Opus, Planned.

- [ ] **R2765 The module-constant folds before the shells serve no shell
  or struct-type demand**

  `fold_module_constants` runs under `with_demands` in the pre-shells span
  (`declarations.tuple_prepass`, `checker/statements.rs`), before any
  struct shell registers. A demand it records for an alias over a struct
  (`Int`, `Scalar`, `StaticString`) or for a `def` whose signature names
  one fails "awaits signatures" or "unknown type" and is given up.
  Upstream emits the struct's declaration at that first use.
  - Cause: shell demands (R2758) record from `declared_structs`, which
    `check_module` fills after the fold, and struct types open only at
    the end of the shells phase (R2759).
  - Fill `declared_structs` and mark the shells pending before the
    pre-shells span, and open struct types there, so the folds demand
    shells and members.
  - Probe: the R2748 measurement shows no pre-shells give-up for the
    library's `Int`, `Int8`–`Int64`, `UInt`, `UInt8`–`UInt64`, `Float32`,
    `Float64`, `Scalar`, `StaticString`, `_DEFAULT_ARITHMETIC_ORDERING`,
    and `get_defined_string`.
  - Probe: nor for `assets/ok/ctfe_display_binding_element_load.mojo`
    (`mk`, `mkc`), `ctfe_projection_of_temporary_in_body`,
    `ctfe_reference_result_load`, and `mlir_pop_array_ops` (`filled`).
  - Probe: `assets/type_error/comptime_module_struct_constant_crossing.mojo`
    keeps the pin's verdict, not "unknown type 'Q'".
  - Plan: `R2748-a-demanded-registration-that-fails-is-plan.md`, slice E.
  - Depends on R2758 and R2759.
  - Model: Opus, Planned.

- [ ] **R2764 A demanded registration that fails is forgotten, and
  `selection_at` still ranks tied candidates itself**

  Every `serve_*` in `Checker::with_demands` (`checker/demand.rs`) treats
  a failed registration as soft: `DemandDriver::give_up` undoes it, it
  waits for its own phase, and the demanding item keeps the table's
  result. `table_selection` (`checker/comptime_validation.rs`) still
  ranks tied candidates with `overload_support::overload_rank` when the
  call check types no call. At the pin, a demanded emission's error is
  the error, and overload resolution is the call check's.
  - First re-apply the measurement (`target/probes/R2748/measure3.patch`,
    rebased by hand), package the library with a fresh
    `MOJITO_CACHE_DIR`, and run `sweep.sh` over the corpus. Proceed only
    if no `giveup`, `ranked`, or `tablefail … true` line remains outside
    the bodies phase (R2757's operator sites there do not count).
  - Delete `unservable`, `hard`, `replace_hard`, `harden`, `soften`,
    `is_hard`, `give_up`, `next_phase`, and `skips`, so a served
    registration's error is the error.
  - Delete `MethodTable::unregister`, `StructInfo::types_snapshot`, and
    `restore_types`, which only the undo paths call.
  - In `table_selection`, keep no candidate when several fit and the
    call check bound none, so `run_time_call_rejection` reports the
    check's error. `overload_rank` stays for call inference.
  - Probe: the 47 programs in `target/probes/R2748/base_out/`
    (`target/probes/plans/D/*.mojo`, the R2696 probes, and the fixtures
    the plan names) keep their output, and `src/fmf2.mojo` prints `1 2`.
  - Probe: the library's package strings match the pre-change package's.
  - Plan: `R2748-a-demanded-registration-that-fails-is-plan.md`, slice
    S-final, and `docs/comptime-evaluator-plan.md` §D4.
  - Depends on R2756, R2758, R2759, R2760, R2761, R2762, R2763, and
    R2765.
  - Model: Opus, Planned.

- [ ] **R2742 Builtin bodies fold over syntax-classified slots**

  `fold_builtin_bodies` (`checker/builtin_fold.rs`) binds a builtin's body
  over `ApplicableFunction::argument_slots`, which the syntax table
  classifies. Upstream's `foldInlineBuiltinFunction` folds over the
  resolved callee's own signature.
  - The fold's binders come from the registered signature: `MethodSig`'s
    `declared`, `params`, and `variadic` for a method, the `def`'s
    `generic_parameters` and `Ty::Func` for a module `def`.
  - The callee's own signature must be demanded inside the fold's
    `with_demands` loop: the folds run before any method signature
    registers, and a signature reading a builtin waits for its fold
    (`reclassify_signatures_over_folded_builtins`).
  - Sites: `builtin_fold.rs`'s 6 `argument_slots` reads,
    `folded_builtin_body`, `bind_struct_slots`, `folded_construction`,
    `applicable_signature_rejection`, and `mark_asserting_builtins`.
  - Probe: a method call in a builtin body the fold binds
    (`self.eq(rhs)` and `self.gt(rhs).__bool__()` in `std/simd.mojo`,
    `self.__int__()` in `std/builtin/bool.mojo`) reaches
    `table_selection` with no contract while the library packages.
  - Probe: the library packages, and
    `assets/ok/always_inline_builtin_arithmetic_fold.mojo` and
    `simd_operator_dunder_application.mojo` keep their output.
  - Blocked at `23b108b4d`: demanding the callee's own method group in
    the fold (`target/probes/R2742/fold-demand-prototype.patch`) packages
    the library, but `always_inline_builtin_runtime_fold.mojo` and
    `comptime_simd_initializer_applications.mojo` then keep the parameter
    constant `from_int`. That is R2759's early `SIMD.__init__` serve,
    which its `Demand::Fold` fixes.
  - Plan: `docs/comptime-evaluator-plan.md` §D4.
  - Depends on R2747 and R2759 (builtin bodies fold with the signatures
    they read registered on demand).
  - Model: Opus, Not Planned.

- [ ] **R2743 The checker keeps a second, syntax-built signature reader for
  compile-time calls**

  `applicable_declarations` and `ApplicableShape::applicable`
  (`checker/comptime_validation.rs`) build `ApplicableFunction` slots from
  AST parameters, beside the registered signature, with their own
  classification (`classify_applicable_signatures`,
  `reclassify_signatures_over_folded_builtins`) and a `where`-clause
  emission from a rebuilt scope (`compile_application_constraints`,
  `in_signature_clause_scope`). Once R2740–R2742 land, no call reads it.
  - Delete `ApplicableShape`, `SlotType`, `declares_slot_type`,
    `names_result_type`, `ApplicableParameter`, `ApplicableCollector`,
    `AppliedSignature`, `classify_entry`, `classified_symbol`,
    `applied_signature`, `applied_arguments`, and `grouped_arguments`.
  - Delete `classify_applicable_signatures` (and its calls in
    `checker/statements.rs`, `settle_constructing_aliases`, and
    `settle_struct_type_dependents`),
    `reclassify_signatures_over_folded_builtins`,
    `compile_application_constraints`, `in_signature_clause_scope`, and
    the `emitted_*_constraints` / `publish_*_constraints` pairs: a
    registered signature compiles its clauses once, at its emission.
  - `list_nested_application`'s entries become the nested `def`'s
    registered signature (`declare_nested_signature`), and
    `list_default_wrapper`'s record changes type only.
  - Delete `Checker::staged_simd_construction` and
    `literal_initializer_body` (`checker/constraints.rs`): a vector-alias
    construction (`U256(0)`, `Int32(n)`, `V(5, 6)`) is then the contract's
    application of the resolved `SIMD` initializer.
  - Rejections narrow to the pin's: raising, async, a dynamic argument,
    and an origin that cannot be materialized. Anything else the
    elaborator cannot run is rejected explicitly and listed in
    `docs/non-goals.md` with a spelling that runs.
  - Probe: `target/probes/plans/D/*.mojo`, the R2696 probes
    (`target/probes/R2696/`: `sig`, `slotfn`, `typearg`, `twofn`, `dflt`,
    `intres`, `method`, `closed4`, `closed8`, `closed9`, and `r396_*`),
    `assets/ok/comptime_method_call_contract.mojo`, and the vector-alias
    constructions above keep their output, and the library packages.
  - Closes R2075.
  - Plan: `docs/comptime-evaluator-plan.md` §D4.
  - Depends on R2742, R2756 and R2757 (every call carries a contract once
    the table goes), and R2764 (no selection ranks its candidates).
  - Model: Opus, Not Planned.

- [ ] **R2749 The package serializes the whole compile-time call table**

  The package stores every `ApplicableFunction` entry
  (`Table::ApplicableFunctions`, `mojito-checked/src/package.rs`), because
  a dependent module's compile-time call still binds an imported callee
  against its syntax-built slots (`implicit_parameter_application`,
  `table_selection`). Upstream's package keeps a builtin's folded body and
  nothing of a second signature reader.
  - The table shrinks to a per-symbol record of the folded body, its
    assertions, and its inline level, keyed by overload identity.
  - `Table::ApplicableFunctions` becomes that record's table,
    `checker/interface.rs`'s 8 uses move to it, and `PACKAGE_FORMAT` is
    bumped.
  - Probe: the library packages, and
    `assets/ok/always_inline_builtin_arithmetic_fold.mojo` and
    `simd_operator_dunder_application.mojo` keep their output.
  - Plan: `docs/comptime-evaluator-plan.md` §D4.
  - Depends on R2743 (no call reads an imported entry's slots once the
    syntax-built reader is deleted).
  - Model: Opus, Not Planned.

- [ ] **R2751 The checker's declarations, validation, reflection, and
  associated members hold a residual as `CtValue::Expr`**

  The rest of the checker builds and reads `TyArg::Val` by its payload,
  and stores a residual as `CtValue::Expr` in its own maps.
  - Sites: `declarations.rs` 42, `comptime_validation.rs` 35,
    `checker.rs` 16, `reflection.rs` 12, `origins/construct.rs` 10,
    `origins/subst.rs` 7, `traits.rs` 6, and 15 more in 12 files
    (`rg -c 'TyArg::Val\(|CtValue::Expr|into_value\(\)|into_held_value'`).
  - `StructInfo::associated` (`checker.rs`) holds a `ParamExpr`, as
    upstream's associated member is an attribute.
  - The solution maps in `declarations.rs`, `traits.rs`, `checker.rs`,
    and `comptime_validation.rs`, `record_param_value`, and the
    `CtValue`-returning helpers that hand a residual out
    (`reflection.rs`, `declarations.rs`) take or return a `ParamExpr`.
  - The transitional `TyArg::Val(…)` wraps around a possibly residual
    value: the `place_origins_with` closures (`origins/construct.rs`),
    `push_param`'s `push_type_pack` call (`declarations.rs`), and
    `reflected_names_array_ty` (`reflection.rs`).
  - `TyArg::ct_value` and `TyArg::held`, the bridge between a value
    argument and a `CtValue` helper, are deleted with their callers'
    helpers moved to the argument:
    - `ct_value`: `declarations.rs`'s `value_environment` and the other
      environment maps (`default_argument`, `omitted_callable_value`),
      which hold a `TyArg` as the solved maps already do, its
      `ct_value_ty` read of a solution, and a value pack's argument
      list; `call_inference.rs`'s `existing_def_clone` (the mangling
      key's values); and `type_resolution.rs`'s `StructBracket`
      mutabilities;
    - `held`: `origin_mutability_slot`, `own_mutability_values`,
      `deferred_mutability_value`, and `self_param_ct_value`, which
      return a `TyArg`.
  - Constraints' associated-member stores (`constraints.rs`, the five
    `into_held_value`/`into_value` calls building `StructInfo::associated`)
    go with `StructInfo::associated`.
  - Stop when `rg 'CtValue::Expr|into_value\(\)|into_held_value|TyArg::held|\.ct_value\(\)'
    crates/mojito-checker/src` is empty, except `tyarg_is_symbolic`'s
    element match (R2755's).
  - Probe: the common probes, `comptime_parameter_sibling_mut_binder.mojo`,
    and two `reflect[` fixtures print as before.
  - Plan: `docs/comptime-evaluator-plan.md` §D7, step C.
  - Depends on R2750 (this touches the call sites of its maps).
  - Model: Opus, Planned.

- [ ] **R2752 MIR matches a type's value argument by its `CtValue`**

  MIR lowering, the verifier, and the text reader build and read
  `TyArg::Val` by its payload (95 `TyArg::Val`, 35 `CtValue::Expr`).
  - Sites: `mir.rs`, `verify/{types, calls, intrinsics, scope, concrete,
    subscripts}.rs`, `call_defaults.rs`, `facts.rs`, `nested.rs`,
    `copy_calls.rs`, `struct_reads.rs`, `variadics.rs`, `param_uses.rs`,
    `ir.rs`, `text/parse/packs.rs`, and `text/parse/tests.rs`.
  - `verify.rs`'s `values: HashMap<String, CtValue>` holds a
    `ParamExpr`.
  - The `ConstraintOperand::Value(CtValue::Expr)` arms in `mir.rs` are
    deleted, and the text reader builds `ConstraintOperand::Expr` for a
    `ct_expr` operand.
  - `write.rs`'s `ct_expr` arm and `parse/types.rs`'s reader are the
    payload's owners and stay for R2755.
  - Probe: the common probes print as before, and the MIR text of
    `assets/ok/application_value_pack.mojo` is unchanged.
  - Plan: `docs/comptime-evaluator-plan.md` §D7, step D.
  - Depends on R2750 (the operand rule).
  - Model: Opus, Planned.

- [ ] **R2753 Mono, symbol keys, checked metadata, and analysis hold a
  residual as `CtValue::Expr`**

  The elaborator and the crates around it build and read `TyArg::Val` by
  its payload, and keep residuals in `CtValue` maps.
  - Sites: `native/mono/{substitute, availability, unify, symbolic,
    specializer, infer, catalog, instances}.rs` and `mono/tests.rs` (57
    `TyArg::Val`, 22 `CtValue::Expr`); `mojito-symbol/src/symbol.rs`
    (10, 6); `mojito-checked` `declaration.rs` and `closure_uses.rs`
    (14, 4); `mojito-analysis` `inline_parametric.rs` and
    `unused_params.rs` (13, 3); `mojito-vm` `dispatch.rs`; and
    `mojito-pliron` `lower/externs.rs`.
  - `mono.rs`'s `values: HashMap<ParamRef, CtValue>`, `symbolic.rs`'s
    result, and `substitute.rs`'s `closed_argument` hold a `ParamExpr`.
  - `InstanceArg::Value` (`symbol.rs`) holds a `ParamExpr`, and
    `value_argument_raw` keeps every key spelling.
  - The `ConstraintOperand::Value(CtValue::Expr)` arms in
    `availability.rs` and `specializer.rs` are deleted.
  - `AddressSpaceSlot::{of_value, value, into_value}`
    (`mojito-types/src/types.rs`) are deleted once `substitute.rs` reads
    `of_argument`.
  - Probe: the common probes print as before on both backends, and the
    function names of `comptime_application_argument.mojo` and
    `application_type_pack.mojo` are unchanged.
  - Plan: `docs/comptime-evaluator-plan.md` §D7, step E.
  - Depends on R2752.
  - Model: Opus, Planned.

- [ ] **R2754 An open type list has two spellings in a type's value
  argument**

  `TyArg::type_list` builds a tuple of types, where the checker and
  analysis build the same list as `ParamContext::type_list`'s
  tabulation, so one open list is two different arguments.
  - `TyArg::type_list` builds the tabulation, and a closed list still
    folds to the constant tuple.
  - `TyArg`'s `Display` and `value_argument_raw` spell a type-list
    residual by its elements, so keys and diagnostics do not change.
  - Each `TyRewrite::expr` implementation (18) substitutes the types a
    `Select` embeds and refolds, as `rewrite_ty` did for the tuple's.
    `map_tyargs` maps a residual list's types.
  - Bump the MIR text `VERSION_MINOR`: an open list is written
    `ct_expr(param_list.tabulate…)`.
  - Probe: the common probes, the four `comptime_if_overload_pack_*.mojo`
    fixtures, and `callable_pack_cases.mojo` print as before on both
    backends, and R2753's key check is unchanged.
  - Plan: `docs/comptime-evaluator-plan.md` §D7, step F.
  - Depends on R2751 and R2753 (no site reads an open list except
    through the API).
  - Model: Opus, Planned.

- [ ] **R2755 A type's value argument is a `CtValue`, so a symbolic one is
  a parameter expression wrapped as a value**

  `TyArg::Val(CtValue)` holds a symbolic argument as
  `CtValue::Expr(ParamExpr)`, where upstream's type parameter is one
  `TypedAttr`, closed or not.
  - `TyArg::Val` holds a `ParamExpr`, and `CtValue::Expr`,
    `ParamExpr::into_value`, and `into_held_value` are deleted.
  - Only the payload's owners change, as `impl TyArg`'s doc lists them:
    `TyArg`'s API, equality, hash, and display; the `TyArg` arms of
    `rewrite_ty`, `rewrite_value`, `erase_value_origins`, and
    `ty_arg_symbolic_in`; `ParamContext::constant`; the MIR text
    `value_arg` writer and reader; and the VM's `vm.rs` and
    `crossing.rs` arms.
  - A placeholder (`Deferred`, `RemovedArg`) is a constant node built by
    a new `ParamContext::placeholder`. A function symbol over a binder is
    held the same way until R2152 gives it a node.
  - The `Expr` arms of `MetaTy::of_value`, `ct_value_symbolic_in`,
    `value_decorated`, and the `CtValue` display go.
  - Bump `PACKAGE_FORMAT`: the encoding of a value argument changes.
  - The tests that name the payload move to the API: `mojito-types`'
    own (`types.rs` tests, `param_expr/tests.rs`), 34 `TyArg::Val` and 7
    `CtValue::Expr` in `tests/`, and `native-core`'s layout test.
  - File a `divergences` entry: a closed argument keeps no attribute
    type.
  - Probe: the common probes print as before on both backends, and the
    MIR text of two of them is unchanged.
  - Plan: `docs/comptime-evaluator-plan.md` §D7, step G.
  - Depends on R2754.
  - Model: Opus, Planned.

- [ ] **R2766 The checker's solved value maps hold a value argument where
  upstream's unifier binds a parameter expression**

  `solve_value_args` and the maps built beside it hold a `TyArg`, because
  a placeholder solution (`Deferred`, `RemovedArg`) has no `ParamExpr`
  form until R2755 gives it one; upstream binds each parameter to one
  typed attribute.
  - `solve_value_args`' and `solve_applied_args`' maps,
    `AssocBindings::values`, `DependentValues::named`, and the
    `declarations.rs` solution maps hold a `ParamExpr`.
  - `ParamBindings::from_named_arguments` folds back into
    `from_named_values`, and `TyArg::binding` into the payload read.
  - Probe: §D7's common probes print as before.
  - Plan: `docs/comptime-evaluator-plan.md` §D7, step B.
  - Depends on R2755 (a placeholder is then a parameter expression).
  - Model: Opus, Not Planned.

- [ ] **R2724 Concrete MIR has no list of the ops a backend must implement**

  Concrete verification rejects ten parametric ops and admits the other
  77 of `MirInstr`'s 87 by default, so neither backend knows which ops
  are its contract. Each op's effects are three private predicates that
  disagree (R2072).
  - The lever: `mir/core.rs`, one row per op concrete MIR may hold:
    mnemonic, upstream op, effects (`pure`, `reads`, `writes`,
    `may_trap`, `calls`), operand typing. A pending list holds each
    non-core op still produced, naming the entry that removes it.
  - `verify/concrete.rs` rejects any op that is neither core nor pending.
  - Sites: `cse::free_of_effects` (`analysis/cse.rs:105`),
    `hoist_trivial_invariants::may_trap` (`:297`), and
    `copy_calls::writes_nothing` (`mir/copy_calls.rs:347`) read the
    table; `struct.create` becomes pure there.
  - Add a "Core MIR" section to `docs/architecture.md` pointing at
    `docs/core-mir-plan.md` (G1).
  - Done when the R2072 probes merge and hoist the construction, and
    `scripts/smoke --suites` passes.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2725 `pop.offset` lowers to `binary add`, so `binary` means
  pointer arithmetic as well as a lane op**

  `lower_expr/mlir_op.rs:147` emits `binary add` over a pointer and an
  `index` (5,430 times in a 161-fixture sample), and the VM's
  `apply_binop` and `apply_infix` also keep pointer subtraction and
  equality, membership, string `+`, and mixed numeric promotion.
  - The lever: `Pop { op: PopOp::Offset }`, beside `PointerToIndex`;
    the core typing of `binary` and `unary` is lanes of one scalar or
    SIMD storage type, or `Bool`.
  - Sites: `mlir_op.rs` (1); `vm/values.rs::apply_binop` (4 pointer
    arms); `vm/runtime.rs::apply_infix` (membership, string, and
    promotion paths, 11 references); Pliron `lower/binops.rs` (the
    pointer arm at `:53`).
  - Remove `binary` over a pointer from R2724's pending list.
  - Done when concrete verification finds no `binary` over a pointer in
    `scripts/smoke --suites`, and the pointer fixtures run on both
    backends.
  - Depends on R2724, whose pending list this edits.
  - Model: Opus, Not Planned.

- [ ] **R2726 `external_call` is a `call` to a name no function has**

  The FFI call reaches both backends as `call @external_call` (1,951 in
  483 fixtures), which the VM and Pliron each recognize by name. Upstream's
  is the op `pop.external_call`.
  - The lever: `MirInstr::ExternalCall { dest, symbol, args }`, emitted
    where `checker/ffi_calls.rs` types an `external_call[...]`.
  - Sites: `checker/ffi_calls.rs` (15) for what it records;
    `vm/dispatch.rs` (4) and `vm/libc.rs` (10), keyed by the op's symbol;
    Pliron `lower/externs.rs` (13) and `lower/instr.rs` (2);
    `BUILTIN_CALLEES` loses the row.
  - Bump the MIR text schema.
  - Depends on R2724, whose core table gains the op.
  - Model: Opus, Not Planned.

- [ ] **R2727 `Pointer.alloc`, `alloc_aligned`, `unsafe_dangling`, `free`,
  and `unsafe_free` are checker rules both backends implement by name**

  Upstream declares them as library bodies over `external_call`; Mojito
  answers them in the checker (`POINTER_RULE_MEMBERS`) and each backend
  implements the call (3,786, 655, and 7,525 uses in 483 fixtures).
  - The lever: declare the members verbatim over `external_call` to the
    runtime's `mjrt_alloc` and `mjrt_free` (`native-core/src/rt_abi.rs`
    `:139`, `:151`); symbols and signatures stay, so no ABI bump.
  - Withdraws `free` (absorbs R2444) and declares `unsafe_free` with
    upstream's signature (absorbs R2495).
  - Sites: `checker/method_calls/builtin_types.rs` (`POINTER_RULE_MEMBERS`
    and the `free`/`unsafe_free` arm, 3), `statics.rs` (7),
    `inference.rs` (1); `vm/builtins.rs` (5 rows), `vm/dispatch.rs` (3),
    `vm/invoke.rs` (2 arms); Pliron `lower/calls.rs` (3),
    `lower/builtins.rs` (`free` arm), `lower/vars.rs` (1).
  - The VM implements `mjrt_alloc` and `mjrt_free` in its external table
    over the arena.
  - Respell the eight fixtures' `.free()` as `.unsafe_free()` (R2444's
    list).
  - Depends on R2726, the op the bodies call.
  - Model: Opus, Not Planned.

- [ ] **R2728 A `call` may name a builtin no program function declares**

  `_mojito_abort` (1,511 in 483 fixtures), `_mojito_float_text` (95 in
  76), and the checker's `len`, `abs`, `min`, `max`, `input`, and `range`
  callees reach the backends as calls of names that only
  `BUILTIN_CALLEES` and Pliron's `lower_call` know.
  - The lever: `abort(message)` (`stdlib/std/os/os.mojo:88`) calls
    `external_call["mjrt_abort"]` (`rt_abi.rs:261`); `_format_float`
    (`builtin/_format_float.mojo:28`) calls the runtime formatter through
    `external_call`; the checker resolves the numeric and IO callees to
    the library functions their lang-item rows name, and rejects them
    with no library linked.
  - Sites: `checker/call_inference.rs:199–226` (9),
    `checker/builtins.rs` (10); `vm/dispatch.rs` (10 arms),
    `vm/builtins.rs` (`BUILTIN_CALLEES`, deleted); Pliron
    `lower/calls.rs::lower_call` (9), `lower/builtins.rs`,
    `lower/methods.rs` (1), `capability.rs` (1); the elaborator's `abs`
    and `input` tests (`mono/specializer.rs:3285`, `:5032`).
  - Concrete verification then rejects a `call` whose callee is no
    program function.
  - Depends on R2726, the op the bodies call, and R2727, which empties
    the rest of `BUILTIN_CALLEES`.
  - Model: Opus, Not Planned.

- [ ] **R2729 A method call may reach a backend with no resolved method**

  `__len__` on a specialized pack's storage, the rounding dunders on a
  scalar, and a pointer's `copy` and `__int__` arrive as `call.method`
  with `resolved: None`, which `INTRINSIC_METHODS` and each backend answer
  by name.
  - The lever: the elaborator resolves each. A pack's `__len__` is its
    constant count, the rounding dunders call `SIMD`'s declared members,
    and `copy` and `__int__` call `Pointer`'s.
  - Sites: `vm/invoke.rs` (5), `vm/frames.rs` (1), `vm/exec.rs` (1),
    `vm/builtins.rs` (`INTRINSIC_METHODS`, deleted); Pliron
    `lower/methods.rs` (2), `lower/builtins.rs` (1).
  - Concrete verification rejects an unresolved `call.method`.
  - Depends on R2727, which removes `free` and `unsafe_free` from the
    list first.
  - Model: Opus, Not Planned.

- [ ] **R2730 Concrete MIR keeps method calls, which upstream does not
  have**

  Upstream's method call is a `kgen.call` of the method with the receiver
  as operand 0. Both backends keep a method-call path of their own (31,371
  in 483 fixtures): the VM boxes and binds the receiver and applies result
  adapters, and Pliron re-derives the receiver convention.
  - The lever: once the elaborator names the instance, it emits a `call`.
    A by-address receiver stays the `ref.make` it is, and a
    `result_adapter` becomes an explicit `value.copy`.
  - Sites: `mono/specializer.rs` (8), `substitute.rs`, and `spread.rs`;
    `vm/invoke.rs::method_call` (`:148`), `vm/exec.rs::receiver_operand`
    (`:119`), `vm.rs::runtime_method_name` (`:1643`), `vm/adapters.rs`;
    Pliron `lower/methods.rs` (306 lines), `lib.rs:990`, `support.rs`
    (3); the post-elaboration passes `automatic_inline`, `sroa`,
    `mem2reg`, and `dead_arguments`, which see the new calls.
  - Before elaboration `call.method` stays.
  - Needs a plan pass: how the post-elaboration passes and the
    `measure` ratchet take the new calls.
  - Depends on R2729, so that every method call has a callee to name.
  - Model: Opus, Planned.

- [ ] **R2731 A subscript and a tuple literal reach the backends as ops of
  their own**

  `index.get` (4,669 in 483 fixtures), `index.multi`, and
  `index.multi_set` are `__getitem__` and `__setitem__` calls or reads of
  compiler-private storage. `tuple.make` (515 in 114) builds what
  `struct.create` builds.
  - The lever, in concrete MIR:
    - a recorded subscript call becomes that `call`;
    - a `TupleStorage` read (1,260 of a 161-fixture sample's, all of a
      `!lit.ref.pack`) becomes `struct.extract` at a constant index;
    - a `VariadicStorage` read calls `VariadicList.__getitem__`;
    - `tuple.make` becomes `struct.create`.
  - Sites: `mono/specializer.rs` (3 each), `spread.rs` (2 `Index`, 5
    `MakeTuple`); `vm/exec.rs` (4 arms); Pliron `lower/subscripts.rs`,
    `instr.rs` (3), `support.rs` (5), `lib.rs` (2).
  - The four ops leave the core.
  - Depends on R2730, since a subscript call becomes the `call` that
    slice gives method calls.
  - Model: Opus, Not Planned.

- [ ] **R2732 A `for` over a `VariadicList` iterates compiler-private
  storage with three ops of its own**

  The checker's `builtin` iteration protocol (`checker/iteration.rs:369`,
  six producers) lowers to `iter.init`, `iter.has_next`, and `iter.next`
  (566 each in 454 fixtures), where upstream calls the library's
  `__iter__` and `__next__`.
  - The lever: `VariadicList` and `ParameterList` iterate through their
    declared `__iter__` (`builtin/variadics.mojo:587`, `:350`). A `*xs`
    typed as the compiler's `VariadicPack` iterates as its
    `VariadicList`. The abstract `List`/`Set`/`Dict`/range seams reject
    without the linked library.
  - Owned iteration then copies, as the pin's does (absorbs R32).
  - Deletes `MirInstr::GetIter`, `HasNext`, and `Next`.
  - Sites: `checker/iteration.rs` (6); `mir/lower_stmt.rs:519`,
    `lower_expr/ctrl.rs`; `verify/iteration.rs`, `regs.rs`, `instr.rs`;
    analysis `scan.rs`, `moves.rs`, `register_loans.rs`, `interior.rs`,
    `inline_parametric.rs` (2); `vm/exec.rs` (3 arms) and
    `variadic_list_span`; Pliron `lower/iter.rs` (404 lines),
    `instr.rs`, `support.rs`.
  - Bump the MIR text schema.
  - Depends on R2724.
  - Model: Opus, Not Planned.

- [ ] **R2733 `pointer.take` and `pointer.destroy` are ops of their own
  below drop elaboration**

  Upstream's `take_pointee` and `destroy_pointee` bodies are a
  `lit.load.consume`, which `LowerLIT` makes a load, plus a destructor
  call. Mojito keeps both ops to the backends (470 in 187 and 2,100 in 457
  fixtures).
  - The lever: `lower-lit` rewrites `pointer.take` as a `pointer.convert`
    to an untracked `!lit.ref` and a `ref.read`. It rewrites
    `pointer.destroy` as that plus the `call` of its named destructor, or
    as nothing when it names none.
  - Ownership and drop elaboration still read the ops before
    `lower-lit`.
  - Sites: `analysis/lower_lit.rs`; `vm/exec.rs` (2 arms); Pliron
    `instr.rs`, `support.rs`, `lib.rs`; `mono/symbolic.rs` (2),
    `specializer.rs` (1).
  - The `uninit.*` ops are R2622's.
  - Depends on R2724.
  - Model: Opus, Not Planned.

- [ ] **R2734 `scalar.cast` casts a lane, tests for zero, or reads a
  pointer's address, by its operand's type**

  The op (4,189 in 471 fixtures) stands where upstream inlines
  `SIMD.__init__` (`pop.cast`), `Bool.__init__` (`pop.cmp`), or reads
  `pop.pointer_to_index`.
  - The lever: `lower-lit` rewrites it by operand type into `simd.cast`,
    `binary ne` against zero, or `Pop { PointerToIndex }`. A literal
    operand stays `literal.materialize`.
  - Sites: `analysis/lower_lit.rs`; `vm/exec.rs` (10), `runtime.rs` (2);
    Pliron `lower/variants.rs` (6), `instr.rs`, `support.rs`; the folders
    in `canonicalize.rs` (3), `hoist_trivial_invariants.rs` (3), `cse.rs`,
    and `sccp.rs`.
  - `scalar.cast` leaves the core. MIR lowering
    (`lower_expr/ctrl.rs:79`, `expr_call.rs:154`) still emits it.
  - Depends on R2724.
  - Model: Opus, Not Planned.

- [ ] **R2735 `variant.take`, `variant.replace`, and `variant.set` each
  carry a second meaning in a field**

  `checked` makes a take or replace trap on a tag mismatch or not, and
  `variant.set` destroys the old payload by tag through its `destructors`
  list as well as writing.
  - The lever: `lower-lit` rewrites a checked take or replace as a
    `variant.is` test, an abort arm, and the unchecked op, as upstream's
    `take` asserts before `unsafe_take`. It rewrites `variant.set` as a
    tag switch over named destructor calls (upstream's `Variant.__del__`),
    then the write.
  - Both fields go.
  - Sites: `vm/exec.rs` (3), Pliron `lower/variants.rs` and `instr.rs`
    (3), `support.rs`; `mono/specializer.rs` (2); analysis `moves.rs` (4),
    `loans.rs`, `scan.rs`, `interior.rs`.
  - Bump the MIR text schema.
  - Depends on R2724.
  - Model: Opus, Not Planned.

- [ ] **R2736 A drop or copy with no named member runs code chosen by its
  operand's type in each backend**

  Every concrete drop is unnamed, so Pliron's `emit_drop` and the VM walk
  the type. In a 161-fixture sample, 5 `drop.var`s of a `Variant` storage
  run code, and all 9,516 `drop.reg`s drop a `!kgen.string`, which
  `drop_runs_no_code` does not call trivial. No rule bounds a by-type
  copy (40,368 `var.use copy` in 483 fixtures).
  - The lever: after elaboration, `lower_drops` (`mir/drop_calls.rs:36`)
    expands an unnamed drop that runs code into per-element named drops
    (R2735's tag switch for a `Variant`), then erases every drop that
    runs none. `drop.*` leaves the core.
  - The core typing of a constructor-less copy requires
    `MirDeclarations::copy_is_identity`. A failing copy is fixed in this
    slice.
  - Sites: `mir/drop_calls.rs`, `mir.rs::drop_runs_no_code` (`:799`);
    Pliron `lower/drops.rs` (389 lines) and `release.rs` (445); the VM's
    drop by type.
  - Depends on R2735, whose tag switch a `Variant` drop uses.
  - Model: Opus, Not Planned.

- [ ] **R2737 A pure op's value is computed by the folder and again by the
  VM**

  `MirInstr::folded_constant` (`mir/ir.rs:3368`, over
  `param_expr::fold::fold_infix`) and the VM's `apply_infix`,
  `numeric_op`, and `simd_binop` each compute `binary`, `unary`, and the
  `simd.*` ops. Upstream's folder is its interpreter's semantics.
  - The lever: one evaluator per op in `mojito-types::mlir`, beside the
    `pop_*_lane` functions, which the folder and the VM both call. The
    core table names it.
  - A unit test runs every pure core op's evaluator against the VM arm on
    a lane grid.
  - Sites: `mir/ir.rs` (`folded_constant`, `fold_binary`), `fold.rs`;
    `vm/runtime.rs` (`apply_infix`, `numeric_op`, `simd_binop`),
    `vm/values.rs`.
  - `fold_infix` keeps only what parameter expressions need.
  - Depends on R2725, which leaves `binary` one meaning to share.
  - Model: Opus, Not Planned.

- [ ] **R2738 The core list still has a pending list beside it**

  Once every slice has landed, the pending list in `mir/core.rs` is empty,
  but concrete verification and both backends still carry the arms it
  allowed.
  - The lever: delete the pending list. Concrete verification admits the
    core table's ops alone, and each backend's dispatch keeps one arm for
    the non-core ops, which reports a verifier bypass.
  - `docs/architecture.md`'s "Core MIR" section lists the core ops and
    what F builds on (`docs/core-mir-plan.md`, "What G leaves in place
    for F").
  - Depends on R2725, R2726, R2727, R2728, R2729, R2730, R2731, R2732,
    R2733, R2734, R2735, R2736, and R2737, the slices that empty the list,
    and R2622, which removes the `uninit.*` ops.
  - Model: Opus, Not Planned.

- [ ] **R2075 A callable's `where` clauses are emitted eagerly from a
  rebuilt scope, not on first demand**

  `compile_application_constraints` (`comptime_validation.rs`) emits every
  listed callable's clauses before any use asks for them, in a scope
  rebuilt from its classified entry (`in_signature_clause_scope`), where
  upstream's `Signatures.cpp` emits one signature when a use first needs
  it. The registered signature reads that emission, so each set compiles
  once, but the emission is not the registered signature's own.
  - The rebuilt scope fails for about ten library callables: the `ref
    self` iterator methods (`List.__iter__`, `List.__reversed__`,
    `Dict.keys`/`values`/`items`/`__iter__`, `Set`/`Array`/`StringDict`
    `.__iter__`) and `IntLiteral.__pow__`, whose `IntLiteral[_]` parameter
    is auto-parameterized. Their clauses wait for the registered signature
    (`publish_def_constraints` / `publish_method_constraints` fill the
    empty slot), so an application before then finds none.
  - The parameter list is classified twice too:
    `classify_applicable_signatures` beside `classify_params` in
    `def_signature` / `method_signature_owned_by`.
  - Probe: the two classifications own one declaration's binders under
    two owners, the entry's `symbol::applicable_owner` (`f@applicable1`)
    and the check's (`f`, or `symbol::declaration_owner`'s `f@decl1` for
    an overload); after the entry's classification is deleted, one owner
    remains.
  - The obstacle: the demand chain is `&self` (`applied_type` →
    `applied_call` / `violated_application_constraint` →
    `selected_application_at`), and emitting a signature pushes onto the
    `&mut self` scope stacks (`push_param_scope`, `in_owner_scope`,
    `in_signature_scope`).
  - The lever: make the registered signature's emitter reachable from type
    resolution, then delete `in_signature_clause_scope`, both
    `compile_application_constraints` calls, and the entry's separate
    classification. R2052 needs the same on-demand resolver.
  - Method signatures already register in demand order, but by restarting
    the dependent signature (`register_method_signature`,
    `checker/traits.rs`: a `MethodTable` miss records a demand, the
    attempt is forgotten and retyped) rather than by suspending it, for the
    same `&self` obstacle; the same emitter would let the lookup register
    the demanded signature in place.
  - Probe: `assets/ok/where_applied_field_type_clause.mojo` and its
    `type_error` twin keep their output.
  - Probe: a trace where `publish_constraints` fills an empty slot fires
    for no callable while the bundled library packages.
  - Found while landing R1948 (2026-11-09).
  - Depends on R2743 (the syntax-built reader's deletion, which closes
    this entry).
  - Model: Fable, Not Planned.

- [ ] **R2074 `stack-reuse` counts a `ref.make` of a slot as an escape**

  Upstream's `StackReuse` follows a stack allocation's views
  (`kgen.struct.gep`, `pop.array_gep`, `pop.offset`, `pop.pointer.bitcast`)
  and counts a load or store through one as the allocation's own, but
  Mojito's `stack-reuse` treats any `ref.make` of a slot as an escape.
  - A `ref.make` whose register only `ref.read` and `ref.write` take is
    such a view; `mem-2-reg` already reads it so (`slot_use`'s
    `Mention::Address`).
  - The rewrite must clone the `ref.make` onto the reused slot at each
    redirected read, as upstream's `processRegion` clones the GEP chain.
  - Probe: an inlined `ref self` accessor reading a field of a
    memory-only local copied from another keeps both slots in concrete
    MIR.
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
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2072 `cse`'s effect-free rule leaves out `struct.create`**

  Upstream's `kgen.struct.create` is pure, so MLIR's `CSEPass` merges two
  identical constructions and `HoistTrivialInvariants` moves an invariant
  one out of a loop, but `cse::free_of_effects` does not list
  `MirInstr::MakeStruct`, so neither pass touches one.
  - Probe: `while i < n: t += use_q(Q(n, 3))`, with `Q` a
    `TrivialRegisterPassable` struct of two `Int`s and `use_q`
    `@no_inline`: the `struct.create`s of `n`'s `Int` and of `Q(n, 3)`
    stay in the loop body of the concrete `scale` instance, after
    `hoist-trivial-invariants` moved `n`'s storage read out.
  - Probe: `use_q(Q(n, 3)) + use_q(Q(n, 3))` in one block builds `Q`
    twice after `cse`.
  - The lever: list `MakeStruct` of a register-passable trivial result in
    `free_of_effects`, then check that both backends read a merged or
    hoisted construction as a value no reader writes.
  - Depends on R2724 (Redesign G's slice, which closes this entry).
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
  - `if x.gt(0): sink(x)`: pin 19, Mojito 14. Mojito converts the mask
    with a `ScalarCast`. The pin splices the `nodebug`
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
    (`BorrowReadArgument`, and the conventions `bind_call_operands` binds
    a call's operands by).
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

- [ ] **R1069 Natively, a place's type carries an origin that varies from
  run to run**

  Problem: compiling `assets/ok/pointer_tuple_field_write.mojo` twice gives
  a `Pointer` field place in `main` the origin `Self.o1` on one run and the
  local's place origin on the next, so the lowering sees two types for one
  place.
  - `lower_make_ref` now compares a borrowed pointer's type modulo origin,
    so the emitted IR no longer differs, but any other type equality over
    a place's type is exposed.
  - The nondeterminism is likely a hash-ordered lookup in `place_address`'s
    type resolution.
  - Done when the `.ll` of that fixture is byte-identical across runs with
    the comparison made exact.
  - The fixture's instantiation counts vary too (498 or 504 concrete
    instructions on one binary), so `scripts/instantiation-report
    --check` can fail on it with no change (2026-11-01).
  - Found while landing R986 (2026-10-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1074 Natively, an inlined small `@always_inline` callee's code
  is located at the call, not at its own lines under an `inlinedAt` scope**

  `inline-parametric` gives every register a plain `@always_inline` callee
  brings the call's location, as it gives a `nodebug` callee's, where the
  pin keeps the callee's own locations under an `inlinedAt` scope naming
  the call.
  - A location has no scope chain: `SourceSpan` is one file and span, and
    the pliron debug attach degrades a function whose call locations lie
    in another file, which an inlined library callee's would.
  - Give a MIR location an optional inlined-at location, emit it as a
    `DILocation` with `inlinedAt` over the callee's subprogram, and keep
    the call-count correlation counting the caller's own calls.
  - Probe: `automatic-inline` locates every plain `def` it inlines after
    elaboration at the call too, as `add` called from `main` in
    `tests/mir_passes/automatic-inline/small_recursive_and_no_inline.mir`,
    where upstream's `AutomaticInline` keeps the callee's locations.
  - `kgen.source_loc` already keeps such a chain, on the instruction
    (`MirInstr::SourceLoc`'s `location`); a register's inlined-at
    location would subsume it.
  - Done when `clamp` in `assets/ok/always_inline_small_calls.mojo` steps
    at its own lines natively and the heavy lane's debug premise holds.
  - Found while landing R923 (2026-10-16).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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

  `lower_narrow_float_binop` (`lower/binops.rs`) widens a scalar `Float32`
  or `Float16` `+`, `-`, `*`, or `/` to f64, operates, and truncates, while
  the pin writes one `fadd float`; a `pop` op's fast-math flags land on the
  f64 instruction.
  - The result is the same: f64 holds more than twice either lane's
    precision plus two bits, so a basic operation rounded twice equals one
    rounded once. This is shape, not semantics.
  - `simd_float_binop_vectors` (`lower/simd.rs`) already computes `Float32`
    vectors at the lane width; `Float16` vectors widen too
    (`lower_simd_binop`, `pop_float_value`).
  - Probe: `pop.add` with `#pop.fmf<nnan>` over two `Float32` lowers to
    `fpext`, `fadd nnan double`, `fptrunc`, where the pin writes
    `fadd nnan float`.
  - Probe: `Float16(1.5) + Float16(2.0)` lowers through `double`, where the
    pin writes `fadd half`.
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

- [ ] **R936 A program cannot declare a native root with `@export`**

  Upstream's `@export` marks a function as a root of its
  `EliminateDeadSymbols`, but Mojito rejects the decorator.
  - A native entry compiled by name (the scalar sweep's `compute`) stays
    live only because its caller passes `Compiler::with_exports`.
  - Confirm at the pin which `@export` spellings it accepts, then accept
    those, record the flag on the function's declaration, and root the
    pass at it as well as at the compilation's exports.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2053 An initializer's `out self` over a held scalar passes as a
  pointer to caller storage natively, where the pin returns the value**

  The pin's unoptimized LLVM defines a held struct's copy constructor as
  `i64 @"C::__init__(copy:C)"(i64)`: it takes the source by value and
  returns the result. Pliron's `FnSignature::out_receiver` instead passes
  the caller's result storage as a pointer parameter and reads it back.
  - The output is right; only the generated-code calling convention
    differs from Mojo's.
  - Every scalar `out self` takes this path: a one-lane `SIMD`'s
    `__init__` and a held struct's `__init__`, `__copyinit__`, and
    `__moveinit__` (`declare_function` in `lower/module_env.rs`).
  - Lever: declare a scalar-held initializer to return its scalar, with
    `out self` as a local slot, and have `lower_call`'s `out self` path
    (`lower/calls.rs`), `emit_constructor_call` (`lower/pointers.rs`),
    and function values of an initializer (`lower/support.rs`) take the
    returned value, then update `docs/native-abi.md` §Calling convention.
  - Probe: `mojito compile --backend pliron --emit ll` over
    `assets/ok/register_passable_one_field_lifecycle.mojo` defines
    `C.__copyinit__` as `void (ptr, i64)`, where the pin's is
    `i64 (i64)`.
  - Found while landing R1984 (2026-11-08).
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
  - Native `input()` never raises `EOF`. `mjrt_read_line` writes an empty
    `MjString` both for an empty line and at end of input, so the lowering
    cannot tell them apart. The checker and the VM already raise `EOF`, as
    upstream does.
  - The fix is a `mjrt_read_line` result that reports end of input, and a
    raising `lower_input_builtin` that turns it into `Error("EOF")`.
    `assets/ok/pliron_input_echo.mojo` catches the error, so its text is the
    same on both backends in the meantime.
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
  - Model: Fable, Planned.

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

- [ ] **R1647 Natively, a frozen pointer is a fresh heap allocation at
  every read**

  A `StaticString` parameter read in a loop allocates its bytes once per
  iteration natively and never frees them, where the pin addresses one
  constant global.
  - Pliron's `store_parameter_value` (`mojito-pliron/src/lower/consts.rs`)
    materializes every frozen `CtValue::Pointer` with `emit_alloc`
    (`mjrt_alloc`) and writes its slots, at every materialization.
  - The pin holds a static-origin view's memory as a `const_global`
    (`#interp.memory_handle<…, const_global>` in its diagnostics), with a
    trailing NUL byte that Mojito's frozen bytes lack.
  - Lever: emit an immutable frozen allocation as one private constant
    global per distinct allocation, and address it.
  - Probe: `for _ in range(3): total += s.byte_length()` in `def f[s:
    StaticString]() -> Int`, whose `--emit ll` calls `mjrt_alloc` inside
    the loop body, with no free.
  - Found while landing R1641 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Catch Up To Current Mojo: Ownership, Origins, And Destruction

Track: `ownership`.

Every catch-up track closes a gap between Mojito and the pinned Mojo. Within the track, an entry Mojito runs to a wrong result, or accepts where the pin rejects, comes first; then one it rejects where the pin runs it; then a verdict that is right with the wrong words.

- [ ] **R2094 A loan named only inside a type argument does not follow a
  move or copy of its holder**

  `var m = map[inc](l)` then `for e in m^:` (or `m.copy()`, or a `for`
  over `map[inc](l)` itself), with no later use of `l`, frees `l` before
  the loop reads it: the VM stops with "invalid reference projection
  Field("data") on <moved>", natively "use after Pointer deallocation",
  where the pin keeps `l` alive and prints `2 3 4`.
  - `m`'s type is `_MapIterator[Int, _ArrayIter[Int, origin_of(l)],
    inc]`: the loan on `l` is spelled by an origin nested in a type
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
  - Probe: `for e in map[inc](l): print(e)` with no later use of `l`.
  - Probe: `var m = map[inc](l); var c = m.copy(); print(next(c))`.
  - Probe: `for e in map[S.inc](l)` over a `@staticmethod`, the same way.
  - Found while landing R1411 (2026-11-10).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2675 A store through a subscript records no interior
  invalidation of the element it replaces**

  `values[1] = 9` over a `var values: List[Int]`, inside or outside a
  `for value in values` loop, emits no `InvalidateInteriors` at all, so
  a reference into the replaced element's own interior is never retired.
  - `tests/mir_test.rs`'s
    `borrowed_list_iteration_lowers_a_reference_bind_and_interior_loan`
    fails at its `InvalidateInteriors` assertion (`base.root == values`,
    path `[AnyIndex]`) over
    `conformance/fixtures/borrowed_iteration_mutation.mojo`; its loan
    assertions pass.
  - The checker records an interior invalidation for an assignment to a
    reference binding (`statements.rs`, the identifier-target arm) and
    for a `mut` argument (`origins/solve.rs`), but the subscript target's
    write through `__getitem__`'s reference records none, so MIR's
    `emit_interior_invalidations` has nothing to emit.
  - Probe: `cargo run -- emit-mir` on the fixture above lists no
    `invalidate_interiors`.
  - Found while landing R2655 (2026-11-27); it fails at `d354997d2` too.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1682 A local read through an untracked pointer after its last use
  reads `None` on the VM**

  `var k = Pointer(to=x)._get_kgen_pointer()` then
  `print(Pointer[_, ImmUntrackedOrigin](_mlir_value=k)[])`, with no later
  use of `x`, prints `None` on the VM, where the pin and `--backend pliron`
  print `5`.
  - An untracked pointer and a `!kgen.pointer` lend nothing, so `x`'s
    `drop.var` lands before the read, and the VM's `drop.var` clears the
    frame slot the pointer's handle designates.
  - The pin destroys a trivial `Int` at its last use too, but its storage
    stays in the frame, as it does natively.
  - Probe: `Pointer(to=x).unsafe_origin_cast[MutUntrackedOrigin]()` then
    `print(p[])` prints `None` the same way.
  - Probe: the element pointer `pop.array.gep` takes into a struct
    field's array, read through `Pointer[_, ImmUntrackedOrigin](
    _mlir_value=…)[]` with no later use of the struct, stops with "use of
    a value after it was moved", the struct slot's tombstone.
  - Found while landing R1316 (2026-10-30).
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
  - HIR lowers the discard as a `Bind` into a fresh `$discard_s` slot
    (`mojito-hir/src/hir.rs`), so a place's value is copied, or moved at its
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
    `delete_dead_copies` (`analysis/copy_elision.rs`) deletes only a copy
    whose one use is the `drop.reg` right after it.
  - The fix is that rule's slot form: a `var.store` of a moved value whose
    slot's next use is its drop becomes the source's own drop.
  - Found while triaging R473 (2026-10-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R731 A transferred call temporary skips the move initializer the
  pin runs**

  Problem: `var a = mk()^`, over an `M` whose move initializer adds 1000,
  prints `a 5`, where the pin prints `a 1005`.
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

- [ ] **R1048 Returning a named `out` result runs its move initializer,
  which the pin does not**

  Problem: `def mk2(out c: C): c = C(7)` prints `move` at `var b = mk2()`,
  where the pin prints nothing.
  - `materialize_named_result_return` (`mir/nested.rs`) returns the slot
    with `var.use move`; upstream initializes the caller's storage in
    place, so it should be a `forward`.
  - Check `inline-parametric`'s `Returned::Out` result move the same way.
  - `return c^` from a local moves once at both.
  - Found while landing R1017 (2026-10-16).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R739 A Tuple display over a dying copy runs one move initializer
  where the pin runs two**

  Problem: `(M(copy=b), 3)` at `b`'s last use prints `t 1002`, where the
  pin prints `t 2002`.
  - `(b^, 3)` matches the pin at `t 1002`.
  - Tuple's initializer stores its pack whole without element move
    initializers (R2197), and a display element is not a forwarded
    argument.
  - Found while landing R730 (2026-10-13).
  - Depends on R2197.
  - Model: Opus, Not Planned.

- [ ] **R732 A `@fieldwise_init` construction stores its `var` arguments
  without the fields' move initializers**

  Problem: `P(M(3), M(4))` over `@fieldwise_init struct P` with two `M`
  fields leaves them `3` and `4`, where the pin runs `M`'s move
  initializer into each and leaves `1003` and `1004`.
  - Found while landing R723 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R828 A `for` loop's iterator outlives its last `__next__` on a
  `return` path**

  Problem: `for x in Tracked(1): try: if x == 2: return x finally: ...`
  prints `returning 2`, `iter dropped at 3`, where the pin destroys the
  iterator first.
  - HIR lists the loop's binding, iterator, and owned source on the return
    (`Cfg::ret`), and MIR keeps them alive to it with `lifetime.keep_alive`
    (`lower_stmt.rs`).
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
  - Model: Fable, Planned.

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

- [ ] **R715 A transferred temporary at a read parameter is never
  destroyed**

  Problem: `f(S(20)^)` over `def f(s: S)` prints `f 20` and no `del`,
  where the pin prints `f 20, del 20`.
  - A `^` argument is never a temporary its call reads
    (`Node::binds_temporary`, as the checker's `read_temporary_arguments`),
    so its owned operand is taken out of its call-result slot rather than
    read (`Flatten::operand_c`).
  - Found while landing R713 (2026-10-13).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R689 A direct call's keyword arguments are set up in source order,
  not parameter order**

  Problem: `own2f(y=d2, x=d3)` over `def own2f(var x: D, var y: D)`, with a
  printing copy initializer, prints `copy 3` then `copy 2` at the pin and
  `copy 2` then `copy 3` in Mojito.
  - A method call orders its setup reads by its `CheckedCallContract`
    (`close_call_setup`); a direct call carries no contract, so its reads
    keep source order.
  - The Mojo-shaped fix records the `mojito_ast::call` binding's slot order
    on the checked direct call, as a checked fact rather than a MIR
    re-binding.
  - A direct call's `SemanticAdjustment::CallConventions` already lists
    its arguments in slot order (`argument_conventions`,
    `checker/places.rs`), the record `close_call_setup` could order by.
  - A full contract on a direct call, a construction, and a read builtin
    would also retire `CallConventions`, which stands in for its
    `arguments` today (`Node::argument_binding`).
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
    (`Lower::materialize_reference_result_place`, `mir/calls.rs`): the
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
    `crates/mojito-mir/src/mir/calls.rs`): the VM resolves a view's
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
    way, at `validate_origin_expr` and the body's origin resolution, with
    `Checker::register_passability`.
  - Probe: a call bracket's origin argument over a read `x: Int`
    (`is_mut[o=origin_of(x)]`, `f[ImmOrigin(origin_of(x)), 3]`) checks and
    runs, where the pin rejects it with the same message
    (`Checker::explicit_origin_argument`).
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

  Problem: `var t = Tuple(StringSpan(s), 1)` then `var r = t.reverse()` and
  `print(r[0], r[1])` stops in the VM with "use after Pointer deallocation",
  where the pin prints `1 hello`.
  - The result carries no loan on `s`, so `s` is destroyed at its own last
    use, before the result is read.
  - The transforms write their named result through pointers, which records
    no origin for the caller to keep.
  - Before the transforms were declared in Mojo the same program was
    rejected with a type mismatch on the result.
  - Reading `t[0]` without a transform prints.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R1295 A partly built `self` dies as one value, where upstream
  tracks each of its fields**

  Problem: a raising initializer that sets a field on only some paths, or
  sets one field before an `if` that sets the next, destroys its partly
  built `self` at other points than the pin, or leaks a field.
  - Drop elaboration ends an initializer's receiver as one variable
    (`drops.rs`), so it dies after its last field store, and
    `refine_receiver_drops` destroys what it holds there.
  - Upstream's `DestructorInsertion` gives each field of `self` its own
    liveness bit beside the full-object bit, so a field no `return` reads
    dies at its own store (`CheckLifetimes.cpp`, where
    `selfPartiallyInitializedAttrName` marks a raise from a partly built
    `self`).
  - A field set on some paths only is maybe initialized where the receiver
    dies, and `refine_receiver_drops` leaves it alone.
  - Native drops carry no run-time flag (R1312), so the receiver's fields
    must die as statically as upstream's per-field bits decide them.
  - Probe: `if c: self.a = Tracer("a")`, then `self.b = Tracer("b")`,
    `print("stored")`, `raise`. The pin prints `del a`, `del b`, `stored`
    for `c = True`, and Mojito leaks `a`.
  - Probe: `self.b = Tracer("b")`, `print("b stored")`, then
    `if c: self.a = Tracer("a")`, `print("a stored")`, then `raise`. The
    pin prints `del b` before `b stored` and `del a` before `a stored`;
    Mojito prints both after `b stored`, `a` first.
  - Probe: `self.item = Inner(40)`, `print("first")`, `self.item =
    Inner(41)` in an initializer. The pin prints `del 40` before `first`,
    the first store dead on arrival; Mojito prints it at the second store.
    The drop walk's bits (`DropValues`) leave the receiver out, so
    `elaborate_store_drops` still destroys it at the store.
  - Found while landing R956 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1296 Parameters dying beside locals drop after them, where the pin
  drops them first**

  Problem: `def g(var p: T, var q: T)` with locals `l1` and `l2`, all last
  read by one `print`, prints `del l2`, `del l1`, `del q`, `del p`, and the
  pin prints `del q`, `del p`, `del l2`, `del l1`.
  - The same order shows at a raising arm's entry and at an early
    `return`.
  - `order_deaths` in `drops.rs` sorts a death point's variables by
    descending `VarId`, which puts the parameters last.
  - An initializer's `out self` already drops first, as the pin does.
  - Read upstream's order in `DestructorInsertion` (`CheckLifetimes.cpp`)
    before changing the sort.
  - Found while landing R956 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2058 A value not read on a path ending in a never-returning call
  dies at its last use, where the pin keeps it alive to the call**

  Problem: with `var m = Loud(7)` last read before `if n > 0:
  print(l.n); abort("x")`, the path that skips the `if` prints `del 7`
  at `m`'s last use, and the pin prints it at the `else` entry, after
  `del 0`.
  - The pin's trap uses every value initialized where it stands, so the
    join before the `if` keeps them all live.
  - Drop elaboration (`drops.rs`) has backward liveness only: an arm ending
    in a `Never` call (`ends_in_never_call`) keeps live what it reads, but
    it cannot name the values initialized there, so the rest die early.
  - The lever is the forward initialization state at the call, marked
    live at that terminator instead of the sentinel alone.
  - Probe: the program above, run as `g(0)`, natively and on the pin.
  - Found while landing R50 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1497 An associated projection's abandonment is not asked of its
  bound**

  Problem: `_ = s.get()` in `def g[T: Source](mut s: T)`, where `Source`
  declares `comptime Element: Movable` and `def get(mut self) ->
  Self.Element`, runs in Mojito, where the pin rejects it:
  "'(expression temporary)' abandoned without being explicitly destroyed:
  unhandled explicitly destroyed type 'AnyType'".
  - `Checker::destruction_verdict` (`checker/traits.rs`) answers a type
    parameter and an opaque element, not a `TyKind::Assoc` rooted at one,
    which upstream's `getDestructorForType` refines and judges as an
    archetype.
  - Asking it today breaks the bundled `paramfor_*` stubs
    (`std/builtin/_stubs.mojo`), whose `var elem = result.__next__()` is
    `Deinitable` at the pin only through `where
    conforms_to(IteratorType.Element, Movable & Deinitable)`, which needs R792.
  - It also breaks generic borrowed loops while the bundled `Iterable`
    declares an `Element` upstream does not.
  - The lever: an `Assoc` arm in `destruction_verdict` whose root base is an
    own parameter (`is_own_parameter`), judged by `archetype_verdict`.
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
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R32 Owned iteration of a variadic pack moves elements the pin copies**

  Problem: `for var value in values^` over `var *values: Self.T` moves each
  element out, so Mojito runs it for a `String` element; the pin iterates
  the pack by copy and rejects it ("value of type 'T' cannot be implicitly
  copied").
  - Over an implicitly copyable element (`var *values: Int`) both run.
  - The bundled `List`, `Set`, and `Array` literal initializers use this
    spelling; upstream's consume the pack with `consume_elements`.
  - The builtin owned protocol it keeps runs over the bundled
    `VariadicList`, narrowing its span past each element it moves out:
    `checker/iteration.rs::iteration_protocol`, the VM's
    `variadic_list_span`, and Pliron's `advance_variadic_list`; upstream's
    `consume_elements(deinit self, elt_handler)` is not declared yet.
  - Probe: the owned loop normalizes the list in place (`iter.init` with no
    `prepare`), its slot the backend's cursor, where every nominal
    `__iter__` makes an iterator slot of its own type.
  - Pinned by `conformance/probes/variadic_pack_owned_iteration.mojo`.
  - Since R1306 the in-place slot's drop is the library
    `VariadicList.__deinit__` call on the narrowed list.
  - Probe: a list display moves each element twice, out of the pack and
    into the list, where upstream's `consume_elements` moves it once:
    `var a = [mk(1), mk(2)]; print(a[0].n)` over an `M` whose move
    initializer adds 1000 prints `1001` at the pin, `2001` in Mojito.
  - Depends on R2732 (Redesign G's slice, which closes this entry).
  - Model: Opus, Not Planned.

- [ ] **R1613 A list display of elements that are not `Deinitable` fails to
  elaborate**

  `var conns: List[Conn] = [Conn(1), Conn(2)]` over an `@explicit_destroy`
  `Conn` fails with "function instantiation of `VariadicList.__deinit__`
  failed", where the pin runs it.
  - The bundled `List` and `Array` literal initializers move the elements
    out with `for var value in values^` (R32). The narrowed list is then
    destroyed by `VariadicList.__deinit__`, whose `comptime assert
    conforms_to(Self.element_type, Deinitable)` fails.
  - Upstream's initializers hand the list to `values^.consume_elements(
    init_elt)`, a capture-list closure writing each element in place, so the
    destructor is never instantiated.
  - Port `VariadicList.consume_elements` and `_annihilate`, then both
    initializers. An `F: def(idx: Int, var elt: T)` binder stands in for
    upstream's `Some[def(...)]` until R813.
  - Since dcbecf4e every list display calls the literal initializer, so
    this used to work through the compiler-built display.
  - Pinned by `conformance/probes/list_display_linear_elements.mojo`.
  - Depends on R1614 (the closure must package with the library).
  - Model: Opus, Not Planned.

- [ ] **R740 A list display runs the move initializer three times per
  element**

  Problem: `[a^]`, over an `M` whose move initializer adds 1000, prints
  `l 3001`, where the pin prints `l 1001`.
  - `[M(copy=a)]` at `a`'s last use prints `l 3001`, where the pin prints
    `l 2001`.
  - The bundled `List` literal initializer moves each element out of its
    `var *values` pack (R32), where upstream consumes the pack with
    `consume_elements`.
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
  - Model: Fable, Not Planned.

- [ ] **R1240 A getter on a field of a read-only `match` anchor conflicts
  with the anchor**

  Problem: `match w: case W(l=[a, b])` and `case W(o=.Some(x))` over a
  place `w` fail with "access to 'w.l' conflicts with live reference
  '$match<id>'", where the pin runs both.
  - No case binds by `ref` or `as`, so the anchor `ref $match<id> = w` is
    made immutable after its check (`make_reference_immutable`,
    `checker/patterns.rs`); the `ref self` `List.__getitem__` on
    `$match<id>.l` then counts as a write through it, since
    `loan_accesses`' `access_for_convention` (`analysis/loans.rs`) treats
    every `ref` receiver as a write, and `check_loans_at` rejects a write
    through an immutable reference.
  - The anchor's loan itself excludes nothing since R1082, so this
    through-reference rule is the whole rejection.
  - With a `ref` binding in any case the anchor stays mutable and the same
    reads run, and a getter on the anchor itself (`$match<id>[0]`) runs.
  - Probe: `conformance/probes/match_field_getter_read_anchor.mojo`.
  - Found while landing R1133 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R49 A generic method moving its `var` parameter into a sibling call's
  `mut` local argument is rejected**

  Problem: `self.fill(extra, value^)` in a method of `Bag[T]`, where `fill`
  appends `value` into its `mut target: List[Self.T]`, reports "use of
  uninitialized value 'value'", where the pin runs it and prints `1`.
  - The non-generic struct, and a module-level generic `def` called from
    `main`, both run.
  - The template's replay of `fill`'s summary roots the loan at `value`'s own
    place (`replay_transfer_effects`, the registration in
    `declarations.rs`), and the erased body's check then reads the moved
    binding through that loan.
  - Pinned by
    `conformance/probes/generic_method_transfer_into_mut_local.mojo`.
  - The same report comes from `self.items.append(value^)` inside
    `try`/`finally`, and so under any `with` statement, from the template's
    own check even when the method is never called; without the `try` it
    runs. Pinned by `conformance/probes/generic_method_transfer_in_try.mojo`.
  - Divergence R167 (`moved-parameter-into-local-collection`) is the same
    stand-in place and closes with it.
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

- [ ] **R406 A subscript of a call result handed to `print` stops at run
  time**

  Problem: `print(mk()[0])` over `def mk() -> Tuple[Int, Int]` (or `->
  List[Int]`) prints `1` at the pin and stops in Mojito with "reference
  binding to a non-place expression".
  - `var x = mk()[0]` and `print(mk()[0] + 1)` run, so only a subscript
    result forwarded by reference to `print` reaches the failure.
  - A tuple display subscripted as a temporary (`(1, 2)[0]`) runs: the
    display's `ConstructCollection` carries its materialized owner.
  - Found while landing R367 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R87 A loan carried only by a container's element type does not keep
  its source alive**

  Problem: `var s = l[0].copy()` over `l: List[Span[Int, origin_of(xs)]]`,
  then `print(s[1])` after the last direct use of `xs`, stops with "use after
  Pointer deallocation" on the VM.
  - `s`'s own type names `origin_of(xs)`, but nothing extends `xs` past its
    last direct use for it.
  - The same happens when such elements are moved between two lists whose
    element origin is a union (`origin_of(xs, ys)`), and when a
    `Dict[Int, Span[…]]` is read through `items()`.
  - Probe: `var l2 = l.copy()` over `l: List[Span[D, origin_of(xs)]]`,
    with `D` printing in its destructor, then `l2[0][0].a`, stops the VM
    with "use after Pointer deallocation". The pin and `--backend pliron`
    print the element.
  - A later direct use of `xs` hides it, which is how
    `assets/ok/bundled_instance_loan_carrying_argument.mojo` stays clear of it.
  - An untracked pointer's element type carries it the same way: a user
    `mk[Span[Int, origin_of(xs)]](1)` returning `Pointer[T,
    MutUntrackedOrigin]` reads freed memory after `xs`'s last use.
  - Both the erased body and the derived clones behave the same, so the
    lever is the caller-side loan a type-carried origin installs, not the
    callee.
  - Probe: `ref u = l[0]; print(len(u))` over `l: List[Span[Int,
    origin_of(xs)]]`, with `xs` unused after the append, stops the VM with
    "use after Pointer deallocation" (also over an `ImmOrigin(...)` span).
  - Not yet checked against the pin, which is expected to print `2`.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R89 A subscript of an element read through a `Span` of `Span`s fails
  on the VM**

  Problem: `var v = Span(l)` over `l: List[Span[Int, origin_of(xs)]]`, then
  `print(v[1][2])`, stops with "invalid reference projection Field("_data")
  on None".
  - Binding the element first (`var second = v[1]`, then `second[2]`) runs.
  - The same failure shows through a method returning such a view
    (`Bag.view()` in
    `assets/ok/template_view_over_loan_carrying_argument.mojo`, which binds
    the element first).
  - Not yet checked against the pin, which is expected to print `3`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R93 A loan-carrying element read out of a list does not keep its
  loans**

  Problem: `var x = spans[0]` or `var x = spans.pop()` over `spans:
  List[Span[Int, origin_of(local)]]`, then `local.append(1)` and `x[0]`,
  checks, and the VM stops with "use after Pointer deallocation".
  - The ownership check should reject the mutation of `local` while `x`
    lives, as it does for a view that borrows `local` directly.
  - The element's type names `local`'s origin, but the read records no loan
    for it: a result's loans come from a view-result adjustment, and an
    element is not a view of its container.
  - Before `List.pop` stopped lending its receiver (2026-09-27), the `pop`
    form was accepted and happened to print the stale element.
  - Not yet checked against the pin, which is expected to compile both.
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

- [ ] **R101 An initializer call is not judged by argument aliasing**

  Problem: `Tuple(Span(xs), Span(xs))` over a `var xs` runs and prints
  `3`; the pin rejects it with "aliasing values passed mutably to 'args'
  argument and passed mutably to 'args' argument in 'Tuple[...]'
  initializer call".
  - Neither the place rule (`check_call_aliasing`) nor the carried-origin
    rule (`check_argument_origin_exclusivity`) runs on a constructor call;
    both run on free calls, methods, and static methods.
  - A tuple literal is judged as its initializer's call already
    (`check_tuple_literal_exclusivity`).
  - `conformance/probes/initializer_arguments_share_mutable_origin.mojo`
    pins it.
  - Found while judging variadic elements in argument exclusivity
    (2026-09-29).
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
  - `Ty`'s display drops a struct's origin arguments, so every mismatch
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

- [ ] **R118 An element of a temporary container cannot be passed to a read
  parameter**

  Problem: `g(make()[0])` over `def make() -> List[Dup]` is rejected with
  "value of type 'Dup' cannot be implicitly copied", where the pin lends the
  element and destroys the temporary after the call.
  - The element of a named container is lent (`g(xs[0])`).
  - The checker treats the reference result of a temporary receiver as an
    ordinary value read.
  - Workaround: bind the container to a local first.
  - Probe: `conformance/probes/temporary_element_read_argument.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R122 A pointer handed to a struct's constructor does not keep its
  pointee alive**

  Problem: `var c = Cell[Pointer[List[Int], ImmOrigin(origin_of(xs))]](p)`
  followed by `print(c.item[][1])` prints 2 at the pin and stops in Mojito
  with "use after Pointer deallocation".
  - The cell takes no loan on `xs`, so `xs` is destroyed after the pointer's
    own last use.
  - A copy read back out (`var q = c.get()`) loses it the same way.
  - A method that stores the pointer after construction does keep it
    (`assets/ok/template_served_loan_carrying_instance.mojo`). A constructor
    body records no transfer, and the caller's aggregate path does not see a
    copied pointer.
  - Probe: `conformance/probes/pointer_copied_into_struct_keeps_loan.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2332 A read receiver aliasing a `mut` argument of the same call
  is accepted**

  Upstream's argument exclusivity judges the receiver with the
  arguments, so a place passed immutably as `self` and mutably as an
  argument is rejected. Mojito's `check_call_aliasing`
  (`checker/places.rs`) judges a method call's arguments, and an
  operator's operands, without its receiver.
  - Probe: `c.m(c)` over `def m(self, mut o: Self)`: Mojito runs it; the
    pin rejects it ("aliasing values passed immutably to 'self' argument
    and passed mutably to 'o' argument in 'm' call").
  - Probe: `c < c` over `__lt__(self, mut o: Self)`: accepted likewise;
    the pin rejects it in the same words, naming `'__lt__'`.
  - Probe: the chain `a < b <= c < c` over the same `__lt__` and a read
    `__le__`: Mojito runs it; the pin rejects the last link.
  - Found while landing R2322 (2026-11-18).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R125 `len` of a list reached through a pointer field does not run**

  Problem: `print(len(c.item[]))` with `c.item` a
  `Pointer[List[Int], ImmOrigin(origin_of(xs))]` prints 3 at the pin and
  stops in Mojito with "vm backend does not support methods on ref yet".
  - The field read yields a reference handle the builtin does not read
    through.
  - Probe: `conformance/probes/len_of_dereferenced_pointer_field.mojo`.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R126 A clone over an origin binder loses the loan of a copy it
  stores**

  Problem: `s.put(p, 3)` with `def put[U](mut self, value: Self.T, tag: U)`
  storing `value.copy()` prints `3 1 8` at the pin and stops in Mojito with
  "checked nominal subscript receiver is None".
  - A method with a parameter of its own runs as a per-call clone, spelled
    over a clone origin binder where the instance's argument carries a loan.
  - The clone's stored type is closed, so its body publishes no carried
    source, and the copy names no argument expression. The receiver takes no
    loan on `xs`, which is destroyed after its last naming.
  - A generic `def` that keeps its clone at a loan-carrying argument loses
    the loan the same way.
  - A body its template serves keeps it
    (`assets/ok/template_served_def_loan_carrying_argument.mojo`).
  - Probe: `conformance/probes/per_call_clone_copied_loan.mojo`.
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
    (`mojito-checked/src/declaration.rs`) counts the closure storage's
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

- [ ] **R351 A named `out` result of a type parameter is reported abandoned**

  Problem: `def make[T: Defaultable & Movable](out result: T): result =
  T()` stops with "'result' abandoned without being explicitly destroyed",
  where the pin prints the default value.
  - The result is returned, so it owes no destruction in the callee.
  - A named result of a concrete type runs, on a function and on a method.
  - Depends on nothing.
  - Model: Opus, Not Planned.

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

- [ ] **R2399 A nested `def`'s origin binder declares a slot its
  signature does not name, so its bracket origin never binds**

  A nested function's `ParamDecl::Origin` carries its source index, while
  its signature names the binder past the enclosing scope's binders, so
  `Checker::bind_bracket_origins` finds no `Origin::Param` to substitute.
  - Probe: `def inner[o: MutOrigin](p: Pointer[Int, o]) -> Int` nested in
    `outer2(x: Int)` and called as `inner[origin_of(y)](Pointer(to=y))`
    over a local `y` is rejected ("expected Pointer[Int, origin#1], found
    Pointer[Int, origin@…]"), where the pin runs it.
  - Probe: a nested function value `var f = inner[o=ImmOrigin(origin_of(y))]`
    over `def inner[mut: Bool, //, o: Origin[mut=mut]](p: Pointer[Int, o])`
    is rejected at its call the same way, where the pin prints `708` for
    `outer[3](4)` returning `f(Pointer(to=y)) * 100 + g(Pointer(to=y))`.
  - The lever: number a nested declaration's origin binders as its
    signature does when they are classified
    (`Checker::classify_param_list_after`), so each list names one slot.
  - Found while landing R2358 (2026-11-19).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2435 A pointer's origin cast to a `Bool` parameter's mutability
  keeps the cast's own binder**

  `p.unsafe_mut_cast[m]()` inside `def show[m: Bool](p: Pointer[Int,
  ...])`, called as `show[True](p)`, prints `5 False` for `q[], q.mut`,
  where the pin prints `5 True`.
  - A pointer origin's `Mutability` (`mojito-types/origin.rs`) names a
    closed flag or an origin binder only, so binding `_OriginCastType`'s
    `target_origin: Origin[mut=target_mut]` to `o.unsafe_mut_cast[m]()`
    has no mutability to give it: `resolve_parameterized_member`
    (`checker/type_resolution.rs`) keeps the binder's own, and the
    instance reads it as immutable.
  - Lever: a value-binder case of `Mutability`, substituted with the
    binder's value as `Mutability::Param` is with an origin's.
  - Probe: the shape above.
  - Probe: `q[] = 3` through `var q = p.unsafe_mut_cast[m]()` inside
    `def k[m: Bool, o: MutOrigin](p: Pointer[Int, o])` runs, where the pin
    rejects it ("expression must be mutable in assignment").
  - Sites: a call's `Pointer[mut=m, T, o.unsafe_mut_cast[m]()]` result
    stays nominal while `m` is the callee's own binder, and settles to
    `o`'s mutability once `m` is still symbolic after the call binds it
    (`Checker::settle_symbolic_cast_pointer`, `checker/generics.rs`; and
    `types::settle_symbolic_cast_pointers` for an inlined body's
    registers, `analysis/inline_parametric.rs`); the lever replaces both.
  - Found while landing R2427 (2026-11-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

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
  - Found while landing R743 (2026-10-23).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1300 A method's origin parameter bound by `ref[o] self` is not
  the receiver's origin inside the body**

  Problem: `def it[o: ImmOrigin](ref[o] self) -> It[o]: return It[o](0,
  self)`, where `It.__init__` takes `ref[Self.o] src`, is rejected ("expected
  a reference whose origin is the supplied 'o' argument, found a
  reference of origin Place(...)"), where the pin prints `0`.
  - The checker gives `self` its place's origin, not the bound parameter.
  - Probe: the bundled `VariadicList.__iter__` takes `ref self` and passes
    `origin_of(self)`, where upstream's is `__iter__[self_origin:
    ImmOrigin](ref[self_origin] self)`.
  - Probe: `def p[origin: Origin, //](ref[origin] self) -> Pointer[Int,
    origin]: return Pointer(to=self.x)` is rejected ("expected
    Pointer[Int, origin#0], found Pointer[Int, ImmOrigin(...)]"), and so
    is a `ref self` method returning `self.ptr()` at `origin_of(self)`.
    The bundled `OwnedPointer.ptr` and `unsafe_ptr` therefore take `ref
    self` with their own bodies, where upstream's take `ref[origin] self`
    and `unsafe_ptr` forwards to `ptr()`.
  - Probe: the same for a non-receiver parameter: `def get[o:
    MutOrigin](ref[o] x: Int) -> Pointer[Int, o]: return Pointer(to=x)`
    is "expected Pointer[Int, origin#0], found Pointer[Int, origin@N]",
    and so is the `-> Pointer[Int, ImmOrigin(o)]` result. The pin runs
    both.
  - Probe: a bare `ref x: Int` parameter's `var p: Pointer[Int,
    origin_of(x)] = Pointer(to=x)` is "type mismatch for variable 'p'"
    naming two origins that print alike, where the pin returns `p[]`:
    `Pointer(to=)` over a `ref` binding takes the subtree of its origin
    (`checker/operators.rs`), which `origin_of(x)` does not admit.
  - Probe: `Pointer(to=x).unsafe_origin_cast[MutUntrackedOrigin]()
    .unsafe_origin_cast[origin_of(x)]()` returned at `Pointer[Int, o]`
    from `def view2[o: MutOrigin](ref[o] x: Int)` is "expected
    Pointer[Int, origin#0], found Pointer[Int, origin@N]": `origin_of(x)`
    of a `ref[o] x` is not `o`.
  - A `ref[o]` result over a receiver-bound `o` (`def first[o:
    Origin](ref[o] self) -> ref[o] Self: return self`) borrows the
    receiver since R2412; the probes above remain.
  - Probe: the bundled `List`, `Array`, and `Optional` `__iter__(ref self)`
    and `List.__reversed__` build their iterator's source as
    `Pointer(to=self).unsafe_origin_cast[origin_of(self)]()`, as `Dict` and
    `Set` do. A bare `Pointer(to=self)`, upstream's spelling, types the
    iterator `mut=False` on a `var` receiver, and
    `assets/ok/iterator_bounds.mojo` then fails MIR verification. Drop the
    casts once this lands.
  - Once it lands, the bundled `OwnedPointer.ptr`/`unsafe_ptr` (`ref[origin]
    self`), `OwnedPointer.__getitem__` (`ref[AddressSpace.GENERIC] self`),
    and upstream's `Array.unsafe_ptr` (`ref[origin, address_space] self`)
    can spell upstream's receiver clauses.
  - Probe: `def r(self) -> Pointer[UInt8, origin_of(self)]: return
    Pointer(to=self).unsafe_bitcast[UInt8]()` is rejected ("expected
    Pointer[UInt8, origin_of(self)], found Pointer[UInt8,
    ImmOrigin(...)]"), under `ref`, `mut`, and read `self` alike, where the
    pin runs all three. The bundled `String.unsafe_ptr` therefore reaches
    its inline bytes through a `MutUntrackedOrigin` cast; once this lands
    it can spell upstream's `Pointer(to=self).unsafe_bitcast[Byte]().as_imm()`.
  - Probe: `var p: Pointer[List[Int], o2] = Pointer(to=xs)` in `def
    show_ref[m2: Bool, //, o2: Origin[mut=m2]](ref[o2] xs: List[Int])` is
    "type mismatch for variable 'p': expected Pointer[List[Int], origin#1],
    found Pointer[m2, List[Int], AddressSpace(SIMDLength(0))]". The found
    type's display is malformed too: it spells the `mut` argument and no
    origin.
  - Probe: `P(Pointer(to=xs), 1)` in that `show_ref`, over `@fieldwise_init
    struct P[m: Bool, //, o: Origin[mut=m]]` holding `var src:
    Pointer[List[Int], Self.o]`, fails the same way ("type mismatch for
    field 1 of 'P'"), where the pin prints the element.
  - Probe: `BoxIter(Pointer(to=source), 0)` after `ref source = self` in
    `def __iter__[m: Bool, //, o: Origin[mut=m]](ref[o] self) ->
    BoxIter[origin_of(self)]`, over `struct BoxIter[o: Origin[mut=False]]`,
    is "type mismatch for field 1 of 'BoxIter'", where the pin iterates.
  - R2516 makes every bare `ref` parameter a `ref[o]` one. A prototype then
    failed six `assets/ok` fixtures here, among them
    `pointer_field_fieldwise_init_binder`, `pointer_field_view_returned`,
    and `template_method_for_loop`.
  - Found while landing R743 (2026-10-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2650 A `ref[o] self` receiver read through a `comptime` alias
  fails its own origin check**

  `parsed.value()` after `comptime parsed = O(n)`, over `def value[m: Bool,
  //, o: Origin[mut=m]](ref[o] self) -> Int`, is rejected ("value passed to
  'self' cannot be converted from 'O' to ref 'O'", noting "operand origin
  'origin_of(parsed)' doesn't match expected origin 'origin_of(parsed)'"),
  where the pin runs it.
  - The same call on a bare `def bare(ref self)` runs.
  - Each read of the alias materializes a fresh owner. The call's solve
    binds `o` to one temporary's place, and `Checker::check_receiver_ref`
    (`checker/origins/solve.rs`) compares it with another's.
  - Lever: the receiver check reads the receiver operand the solve bound,
    and `receiver_reference_actual` does not materialize the alias again.
  - Probe: `def f[n: Int]() -> Int: comptime parsed = O(n); return
    parsed.value() + parsed.bare()` over `@fieldwise_init struct O(
    ImplicitlyCopyable)` with `var v: Int` and the two methods above,
    printing `f[3]()`. The pin prints `6`.
  - R2516 makes every bare `ref self` this receiver: the library then
    stops packaging at `std/sys/defines.mojo`'s `parsed.value()` over
    `Optional.value(ref self)`.
  - Found while planning R2516 (2026-11-26).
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

- [ ] **R750 A discard of a field transfer `_ = w.m^` is rejected**

  Problem: `var w = W(M(1), M(2)); _ = w.m^` over a destructor-less
  `@fieldwise_init struct W(Movable)` reports "field 'w.m' destroyed out of
  the middle of a value", where the pin runs it.
  - The pin destroys the field in place, then the rest of `w`:
    `del 1001`, `del 1002`.
  - The pin rejects `var t = w.m^` with the same message, so only the
    discard is accepted.
  - MIR `transfer` lowers a field transfer to `MovePlace` before it reads
    the discard's forwarding fact.
  - Found while landing R748 (2026-10-13).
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
  - Cause: MIR's `$mat_r` slot (`materialize_borrow_slot`) loans what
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

- [ ] **R1213 A method's pointer result over a field of `self` is rejected
  at every call**

  Problem: `def ptr(ref self) -> Pointer[Int, origin_of(self.x)]` then
  `var p = s.ptr()` fails with "Undefined variable 'self'", where the pin
  prints `p[]`.
  - `-> Pointer[Int, origin_of(self)]` runs.
  - Cause: a receiver pointer origin (`Origin::SelfParam`, projected by
    `Origin::Projected`) carries interior tags but no field path, so the signature widens `origin_of(self.x)` to the whole
    receiver (`explicit_origin_argument`, `origins/binders.rs`), and the
    pointer return coercion does not take the body's `Pointer(to=self.x)`
    as lying within it: the probe now fails with "type mismatch for
    return: expected Pointer[Int, origin_of(self)], found Pointer[Int,
    ImmOrigin(origin@…)]".
  - Found while landing R679 (2026-10-20).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1214 Assigning to a method's reference result over heap storage
  loses the write**

  Problem: `s.get() = 7` over `def get(mut self) -> ref[self] Int`, whose
  body returns `p[0]` from `var p =
  self.data.unsafe_origin_cast[origin_of(self)]()` (a heap pointer field),
  leaves the heap cell at `42`, where the pin prints `7`.
  - `ref r = s.get()` then `r = 7` writes through, as does `at(p) = 7` over
    a free function returning `q[0]` from a local copy of a heap pointer.
  - The same loss happens under `-> ref[MutUntrackedOrigin] Int` with `var
    p = self.data`.
  - Likely cause: the returned handle points into the callee's local
    pointer slot;
    `canonical_reference_parts`
    (`crates/mojito-vm/src/backend/vm/references.rs`) stops at a pointer
    value rather than re-rooting at its pointee, and the
    call-as-assignment-target path writes through it after the frame is
    gone.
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
  - Found in the 2026-10-24 overnight-gate triage.
  - Depends on nothing.
  - Model: Fable, Planned.

- [ ] **R2140 An augmented assignment through a struct's `Pointer` field
  fails at run time on the VM**

  `h.p[] += 1`, where `h` is a `struct H[o: MutOrigin]` holding `var p:
  Pointer[Int, Self.o]`, checks but stops on the VM with "Type error:
  cannot index ref", where the pin prints `2`.
  - `h.p[] = 5` and `h.p[] = h.p[] + 1` run, and so does `q[] += 1` over
    `var q = h.p`.
  - The binder spelled `Origin[mut=True]` fails the same way.
  - The diagnostic comes from the VM's place projection
    (`vm/places.rs`, `Proj::Index`), so MIR lowers the in-place update as an
    index projection of the field's dereference.
  - Probe: `self.p[] += 1` in a read-`self` method `bump` of that struct,
    called on a local `H(Pointer(to=x))`, stops with "cannot index
    Pointer"; the native backend prints `2`, as the pin does.
  - Found while planning R2113 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2390 A refined initializer's own origin binders are never
  solved when its struct also has argument binders**

  `solve_refined_construction` (`checker/declarations.rs`) solves an
  initializer's own type and value binders against the arguments, but not
  its own origin binders, so a refinement naming one (`-> P[v.o, v.n +
  1]`, `_mlir_origin=v._mlir_origin`) leaves that slot unbound; the pin's
  result is the declared result with every own binder solved.
  - `bind_refined_origins` (`checker/origins/construct.rs`) substitutes
    the own binders a `StructApplication::own` carries; the empty-view
    branch fills it from `MethodInstantiation`, the generic loop passes
    none.
  - Probe: `struct P[o: ImmOrigin, n: Int]` with `def __init__(v: P) ->
    P[v.o, v.n + 1]`, constructed as `P(P[ImmStaticOrigin, 2]())`, is
    "explicit callable origin specialization: expected origin_of(place)
    or a builtin Origin value, found a runtime value".
  - Probe: `struct P[mut: Bool, _mlir_origin: _lit_origin_type_of_mut[mut],
    //, n: Int]` with `def __init__(v: P) -> P[mut=False,
    _mlir_origin=v._mlir_origin, n=v.n + 1]`, constructed from `P[mut=True,
    _mlir_origin=MutUntrackedOrigin._mlir_origin, n=2]()`, fails MIR
    verification ("required compile-time value parameter 'n' is missing").
  - Probe: the same with `mut=v.mut` in the result prints nothing and fails
    with "'mut' is not a compile-time constant here" on `print(d.mut)`.
  - Found while landing R2388 (2026-11-19).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    _lit_origin_type_of_mut[False]](x: Int)` is "type mismatch for
    Pointer origin … found a runtime value"; the pin runs it.
  - Found while landing R2386 (2026-11-19).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2387 A returned reference's mutability is not checked against
  the `ref` result's**

  `def h[o: ImmOrigin](ref[o] x: Int) -> ref[o.unsafe_mut_cast[True]()]
  Int: return x` is accepted, where the pin rejects it: "cannot return
  reference with incompatible origin mutability: 'False' vs 'True'".
  - The same holds without a cast: `def k(x: Int) -> ref[MutAnyOrigin]
    Int: return x` checks, and its call then fails in the VM ("stale
    reference to frame").
  - The return check compares the returned place against the declared
    origin, never the declared mutability (`RefSig::mutability`).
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
  - Model: Fable, Not Planned.

- [ ] **R2498 `Origin._get_owned_interior` is a checker spelling, not
  upstream's declared comptime member, so its tag must be a literal**

  Upstream declares `comptime _get_owned_interior[name: StringLiteral] =
  Origin[_mlir_origin=#lit.interior.origin<…, name.value>]()` on
  `Origin`, where the checker recognizes only the spelling
  `base._get_owned_interior["tag"]` (`interior_origin_syntax`,
  `checker/origins/sig.rs`).
  - `OriginSeg::Interior` (`mojito-types/origin.rs`) holds a closed
    `String`, so a tag naming a
    `StringLiteral` parameter has no form to substitute at the call.
  - Probe: `def g[name: StringLiteral, o: Origin](p: Pointer[Int, _]) ->
    ref[o._get_owned_interior[name]] Int` is "Undefined variable 'o'";
    the pin checks the signature.
  - Probe: `comptime r = o._get_owned_interior["a"]` in `def f[o:
    Origin]()` is "type 'Origin[_]' has no field '_get_owned_interior'";
    the pin accepts it.
  - Probe: declare upstream's `Pointer._get_ref_with_unsafe_interior_origin[
    name, base_origin]` verbatim in `std/memory/pointer.mojo`. Then
    `ref r = p._get_ref_with_unsafe_interior_origin["element",
    origin_of(l)]()` over `p = l.unsafe_ptr()` prints `1`, and after `r =
    10` and `r += 5`, `l[0]` and `r` print `15 15`, as at the pin. An
    `l.append(2)` before a read of `r` rejects as "use of invalidated
    interior reference".
  - `_subtree` is the same kind of spelling, a declared member upstream.
  - Its first session plans it and files the slices.
  - Found while landing R2478 (2026-11-22).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2499 A pointer over a place below a `ref` parameter of inferred
  mutability is rejected**

  `var q: Optional[Pointer[Int, origin_of(x.a)]] = None` in `def g(ref x:
  S)` is "the origin origin_of(#323.a) as a pointer's origin", where the
  pin accepts it.
  - The place's mutability is the `ref` parameter's binder, and
    `Origin::canonical_pointer_parts` (`mojito-types/origin.rs`) holds no
    place under a symbolic `mut`, so a pointer has no form for it.
  - `origin_of(x)` itself resolves to the binder and is accepted.
  - Probe: the line above, and the same over
    `origin_of(x)._get_owned_interior["e"]` in `def f(ref x: Int)`.
  - Probe: declare upstream's second
    `Pointer._get_ref_with_unsafe_interior_origin[name](self, ref base:
    Some[AnyType])` overload verbatim. Then
    `q.unsafe_ptr()._get_ref_with_unsafe_interior_origin["element"](l)`
    over two distinct lists, with `s += 5` through the result, prints `12
    12` for `q[0]` and the result, as at the pin.
  - Found while landing R2478 (2026-11-22).
  - Depends on R2498 (the second probe's tag).
  - Model: Opus, Not Planned.

- [ ] **R2384 A named origin whose `mut` is symbolic is rejected**

  `S[UntrackedOrigin[mut=m]]()` inside `def f[m: Bool]()` is rejected ("a
  raw origin attribute whose mutability is symbolic"), where the pin
  accepts it.
  - `Origin::Untracked` and `Origin::UnsafeAny` (`mojito-types/origin.rs`)
    hold a closed `bool`, so the attribute `Checker::named_origin_value`
    reads cannot keep a binder's mutability.
  - The bundled `Pointer.as_unsafe_any_origin` needs it
    (`UnsafeAnyOrigin[mut=Self.mut]`).
  - Probe: declare `as_unsafe_any_origin` in `std/memory/pointer.mojo`;
    `print(Pointer(to=x).as_unsafe_any_origin()[])` then prints `5`, as
    at the pin.
  - Lever: the mutability becomes a `LitOriginMut`-like slot, substituted
    as `Origin::Param` is.
  - Probe: the line above.
  - Depends on R2422, R2420 (the declared member resolves).
  - Model: Fable, Not Planned.

- [ ] **R2383 An `OriginSet` binder supplied explicitly is rejected with
  the wrong words**

  `f[origin_of(x)]()` over `def f[os: OriginSet]()` is rejected as
  "semantic parameter 'os' is inferred and cannot be supplied
  explicitly".
  - The pin says "'f' parameter 'os' has 'OriginSet' type, but value has
    type 'MutOrigin'", noting "'OriginSet' is aka 'LITOriginSet'".
  - The verdict is right. Only the diagnostic differs.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2391 A raw origin is no compile-time value**

  `comptime r = Self.o._mlir_origin` over `struct S[o: ImmOrigin]` is
  rejected ("a raw origin of type 'LITImmOrigin' as a compile-time value
  (R2391)"), where the pin accepts it.
  - `CtValue` has no form that holds an origin, so `X._mlir_origin` reads
    only inside an origin slot, and a raw binder (`ParamDecl::Origin`'s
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
  - Model: Fable, Not Planned.

- [ ] **R2392 `origin_of(x)` is not an expression of type `Origin`**

  `comptime O = origin_of(x); print(O.mut)` in a function is rejected
  ("Undefined variable 'origin_of'"), where the pin prints `True`.
  - `origin_of` resolves only inside origin slots, `ref[...]` clauses,
    and pointers.
  - Lever: type `origin_of(place)` as `Origin[mut=<the place's
    mutability>, _mlir_origin=<the place's origin>]`; it lowers to
    `struct.create` like any `Origin` value.
  - Probe: the line above in `main` over `var x = 1`.
  - Found while landing R2344 (2026-11-19).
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
  - Model: Fable, Not Planned.

- [ ] **R2624 A `Bool` field assigned through a heap pointer's
  dereference traps on the VM**

  Problem: `p[].f = False`, for `p` a `Pointer` to a heap struct with a
  `Bool` field `f`, fails on the VM with "field access on non-struct
  Pointer", where the pin and native code store the field.
  - Cause: drop elaboration puts a `drop.place` of the field before the
    `place.store`, which an `Int8` field does not get.
  - Cause: the VM's `DropPlace` (`crates/mojito-vm/src/backend/vm/exec.rs`)
    navigates the `ref` binding's slot as a struct, but the slot holds the
    heap pointer the binding forwards.
  - Probe: `arr[].f = False; print(arr[].f)` over `arr = unsafe_alloc[F](1)`
    with `struct F { var n: Int8; var f: Bool }` prints `False` at the pin
    and natively.
  - Probe: `arr[1].f = True` and `var e = arr.unsafe_offset(1); e[].f =
    False` fail the same way.
  - Found while landing R2608 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Catch Up To Current Mojo: Calls, Overloads, Conversions, And Traits

Track: `calls`.

Within the track, an entry Mojito runs to a wrong result, or accepts where the pin rejects, comes first; then one it rejects where the pin runs it; then a verdict that is right with the wrong words.

- [ ] **R2457 A homogeneous variadic of `Pointer` values reads the wrong
  pointee in the VM**

  `ps[0][]` in `def k(*ps: Pointer[Int, MutAnyOrigin]) -> Int`, called as
  `k(Pointer(to=x))` over `var x = 42`, prints `0` on the VM, where the
  pin and the native backend print `42`.
  - Every origin spelling does it (`_`, a bound `[o: ImmOrigin]`, an
    `address_space=` keyword or hole), and so does `for p in ps`.
  - A variadic of `Int` reads right, and a program that ran another
    pointer read first can print `42` by accident, so the read looks
    dangling rather than miscomputed.
  - Suspect: the concrete MIR types the collector's `Span._data` as a
    pointer to a pointer to a `Pointer[Int, …]`, one level more than
    `Span[Pointer[Int, …]]` declares, so the VM's element load reads
    through the wrong level.
  - Probe: the shape above, and `def k2(*ps: Pointer[Int, MutAnyOrigin])`
    returning `p[]` from `for p in ps`.
  - Found while landing R2410 (2026-11-21).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2518 Overload resolution ranks a `ref` candidate as concrete
  as a by-value one**

  `g(y)` over `def g(ref x: Int)` beside `def g[T: AnyType](x: T)` calls
  the `ref` overload, where the pin calls the generic one.
  - The pin counts a `ref` parameter's implicit binders (R2516) in the
    candidate's parametric rank, so `k[T](x: T)` also beats `k[o:
    Origin](ref[o] x: Int)`. Mojito's free-call rank counts only the
    argument view (`call_inference.rs`) and its method rank only declared
    origin binders (`method_calls/selection.rs`).
  - A place receiver still picks `m(ref self)` over `m(var self)`, and a
    temporary the `var self` one, as the pin does: the rank must keep
    that order once the implicit binders count.
  - Probe: `f(s.v)` over `def f(ref x: Int)` beside `def f(x: Int)` is
    rejected ("'f' is already declared in this scope"), where the pin
    accepts the pair and calls the read one.
  - Found while landing R2471 (2026-11-22).
  - Depends on R2516.
  - Model: Opus, Planned.

- [ ] **R2378 A thin function value bound to a callable parameter is not
  callable in the VM**

  `fs[0]()` over `def run_all[*fs: def() thin -> None, n: Int]()`, called
  as `run_all[hi, bye, n=3]()`, fails at run time with "'hi' is not
  callable" (`RuntimeError::NotCallable`), where the pin prints `hi`.
  - Every probe calls a function symbol through a callable parameter or
    pack element, so the concrete MIR hands the VM a symbol it does not
    resolve to a function.
  - Probe: `assets/ok/value_pack_callable_before_parameter.mojo`.
  - Probe: `assets/ok/callable_pack_cases.mojo` ("'a' is not callable").
  - Probe: `assets/ok/template_method_callable_parameter.mojo`
    ("'show_int' is not callable").
  - Found while landing R2370 (2026-11-19); all three already fail at
    `3a322a838`.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    and `match_enum_cases_optional.mojo` (now under `assets/extensions/ok`)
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
  - Upstream's `IntLiteral.__pow__` is such a pair (R1821).
  - Probe: one struct conforming to `trait G` with `__getitem__[a:
    AddressSpace](ref[_, a] self, i: Int) -> Int` and `trait H` with
    `__getitem__[m: Bool, //, o: Origin[mut=m]](ref[o] self, i: Int) ->
    Bool`, declaring both, and `x[5]` through each bound. It fails the
    checked program, since both are `S.__getitem__$ov$Int` ("parameter
    constant names parameter `m` ... that no enclosing declaration
    binds"). The pin prints `6`, then `True` and `False`.
  - Found while planning R1166 (2026-10-20).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1625 A written-back subscript is loaded once where an augmented
  store loads it twice**

  Problem: an augmented store whose place is rooted in a value
  `__getitem__` with a `__setitem__` calls the getter once, before its
  right-hand side, where the pin calls it after the right-hand side, once
  for the load and again for the store.
  - Cause: MIR flattens a place once per statement, so the write-back
    temporary `materialize_write_back_place` (`mir/write_back.rs`) makes
    serves both the read and the write.
  - Upstream's `SubscriptDLValue` reloads its base at every access: the
    load of the augmented place and its store each call the getter.
  - Lever: split the write-back into its once-evaluated operands and a
    getter call the augmented paths (the projected-place arm of
    `lower_stmt`'s `AugAssign`, `lower_augmented_index`,
    `lower_augmented_in_place`) emit once for the load and once for the
    store.
  - Probe: `s[idx(0)].x += rhs(4)`, `s` with a printing value getter and
    setter, prints `idx`, `rhs`, `get 0`, `get 0`, `set 0` at the pin,
    while Mojito prints `idx`, `get 0`, `rhs`, `set 0`.
  - Probe: `o[0][0] += 3`, both levels a value getter and a setter, prints
    `get`, `get`, `inner set`, `set` at the pin, while Mojito prints one
    `get`.
  - Found while landing R1503 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1626 A store through a projected place evaluates its right-hand
  side before the place's operands**

  Problem: `ps[idx(0)].x = rhs(5)` over a `List[P]` prints `rhs` before
  `idx`, while the pin evaluates the target's operands first and prints
  `idx`, `rhs`.
  - Cause: `lower_set_place` (`mir/lower_stmt.rs`) lowers the value
    (`lower_assignment_value`) before it flattens the place, while a
    nominal subscript store (`lower_subscript_setter`) already evaluates
    its receiver and indices first.
  - Upstream's `emitAssign` forms the target's lvalue before it emits the
    right-hand side, then stores.
  - Probe: the same store through a value getter with a setter,
    `s[idx(0)].x = rhs(5)`, prints `rhs`, `idx`, `get 0`, `set 0` where the
    pin prints `idx`, `rhs`, `get 0`, `set 0`.
  - Found while landing R1503 (2026-10-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1627 A sliced value-getter subscript is not written back as a
  mutable place**

  Problem: a subscript with a slice argument, over a value `__getitem__`
  and a `__setitem__`, used as a mutable place is rejected ("a sliced value
  '__getitem__' result used as a mutable place is written back through
  '__setitem__'"), where the pin loads it, modifies it, and stores it back.
  - Cause: the checker's `record_subscript_write_back`
    (`checker/indexing.rs`) and `materialize_write_back_place`
    (`mir/write_back.rs`) take index arguments only; a slice literal is
    rebuilt per accessor, as the augmented store's `slice_set_argument`
    does.
  - Probe: `s[0:2].bump()` with `__getitem__(self, sl: Slice) -> W` and
    `__setitem__(mut self, sl: Slice, value: W)`.
  - Probe: `bump(s[1:])`, a `mut` argument over the same accessors.
  - Probe: `g[0, 1:].x = 5` over a two-argument getter and setter.
  - Found while landing R1503 (2026-10-29).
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
  - Found while landing R1848 (2026-11-06).
  - A `Pointer` holds a union origin (R2429), but the bundled
    `Pointer.__merge_with__` still cannot be declared: its result
    `origin_of(Self.origin, other_type.origin)` is `origin_of` over origin
    values (R1299), and its `other_type: type_of(Pointer[Self.T,
    origin=_, …])` bound is a struct metatype (R1176).
  - Depends on R2429, R1299, R1176.
  - Model: Fable, Not Planned.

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
    map[f]([1, 2])`); the ranking where both apply is what remains.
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
    place move, and MIR `transfer` (`mir/lower_expr/expr.rs`) still copies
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
  - Model: Fable, Not Planned.

- [ ] **R1231 A lambda called in an augmented assignment's value is a
  compiler invariant violation**

  Problem: `total += (lambda -> Int: 1)()` stops with "compiler invariant
  violated: lambda reached inference before scoped checking", where the
  pin prints `1`.
  - The same lambda in a plain assignment (`total = total + (lambda ...)()`)
    runs, so the augmented assignment's check infers its value before the
    statement-root registration that checks a lambda's hidden `def`
    (`Checker::check_lambda`) has run over it.
  - Probe: `conformance/probes/augmented_lambda_value.mojo`.
  - Found while planning R1138 (2026-10-20).
  - Depends on nothing.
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
  - Mojito has no pass that reports dead structured regions; only the
    checker's coverage warnings reach `CheckedProgram::warnings`.
  - Probe: `case _ | True:` then `case False:` over a `Bool` warns at the
    `True` alternative; the `else` of `if case (x, y) = (1, 2)` warns after
    the irrefutable condition; `if True: ... else: ...` warns at the
    condition.
  - Probe: `case 1`, then `case 1 if c`, and a repeated tuple case of an
    11-`Bool` product, warn at the second case's residual in its cluster's
    arm.
  - Probe: `conformance/probes/match_cluster_unspelled_members.mojo` warns
    at its third case's body, the second residual of a group whose first
    always matches.
  - The same missing pass leaves a dead region live for the move scan:
    `lowerLITLoop` follows a loop whose body never breaks with
    `hlcf.unreachable`, and `while True` never breaks once its condition's
    else arm is marked dead, so the loop's exit is unreachable.
  - Probe: `conformance/probes/loop_never_breaks_mut_parameter.mojo`, a
    `mut` parameter moved before `while True: pass`, is rejected as
    uninitialized at return, where the pin prints `x` (found while landing
    R875, 2026-10-21).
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
  - The lever is `compile_pattern`'s `Equal` arm (`checker/patterns.rs`),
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
  - The cause is the compile-time mode of `compile_sequence_pattern`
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
    `mir/lower_stmt.rs`) in every alternative, since a static alias names
    one place.
  - `docs/features.md`'s `match` row names this entry.
  - Found while landing R1140 (2026-10-20).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    that witness (`MirDeclarations::default_initializer`).
  - Found at the 2026-10-17 re-pin (Mojo 1.2.0.dev2026101705).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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

- [ ] **R1084 A call of a function value rebound to another function
  rejects, where the pin binds the first function's defaults**

  `var g = first; g = second; print(g())` over `first(r: Owner =
  Owner(String("first")))` and `second(r: Owner = Owner(String("second")))`
  prints `second first` on the pin: the variable's function literal type
  carries the defaults of the function it was declared from. Mojito's
  `FuncTy` carries only `required`, so `mir::fill_omitted_arguments` fills
  such a call only when every definition of the variable holds the same
  function (`mir::callable_targets`), and otherwise the VM and Pliron
  reject the omitted `Evaluate` slot at the call.
  - A literal default of such a value is still bound by the callee, so
    `second`'s own literal default is taken where the pin takes `first`'s.
  - The lever: a function literal type that keeps its declaration's
    default attributes, which the check records on the variable's type and
    the fill reads instead of tracing the register.
  - Found while landing R1077 (2026-10-16).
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
    keeps an archetype operand as its `ParamKind::Trivial` atom; only a
    struct operand folds through the Bool.
  - The lever: `trivial_lifecycle` answers a
    `mojito_types::conformance::Conformance`, a field over an archetype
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

- [ ] **R1494 A conformance boundary's premise is a second assumption
  channel**

  A conditional conformance's `where` premise reaches its conformance check
  as an explicit `assumption: Option<&GenericConstraint>` argument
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
  - Model: Fable, Not Planned.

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
    first: `std._plugin._trait` reads `Ordering.SEQUENTIAL` while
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
    `Ordering.SEQUENTIAL` in their place, since the first is a module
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
  - Probe: a trait requiring `@staticmethod def __getattr_param__[name:
    StaticString]() -> Int`, read as `T.ab` over `T: HasStatic`, runs
    through the hook at the pin.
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
  - Layout alignment is not a declaration fact `mojito-native-core`'s
    layout reads, nor one the VM's size queries see.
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
    `...` body inside its enclosing function (`mir::lower_stmt`).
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
    (`mir::lower_fieldwise_constructor`): mark it implicit, and let the
    implicit-conversion lookup find it as it finds a written `@implicit`
    constructor.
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
    need to compare it with the implementing method's.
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
  - Model: Fable, Planned.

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
  - Depends on R37, where the `undecided` rule is modelled: this one reuses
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

- [ ] **R2515 An implicit conversion binds a `ref` initializer
  parameter from the source's type, never its place**

  `take(a)` over `def take(w: W)` and `@implicit def __init__[m: Bool, //,
  o: Origin[mut=m]](out self, ref[o] x: Int)` fails elaboration ("in
  `W.__init__`: unsupported monomorphization cannot resolve parameter
  `m`"), where the pin prints `True` on a `var a` and `False` from a
  read-only caller. `take(W(a))` spelled out runs.
  - `Checker::implicit_conversion_target` selects the initializer from
    the source type alone (`conversion_constructor_parameter`,
    `checker/declarations.rs`), so no place binds the parameter's origin
    or its `mut=` binder.
  - Upstream's conversion is an ordinary initializer call on the source
    expression.
  - Probe: the same through an annotated binding, `var w: W = a`.
  - Found while landing R2471 (2026-11-22).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2660 A `@fieldwise_init` construction does not convert its
  arguments to its fields' view types as an initializer call does**

  `F(bs)` over `@fieldwise_init struct F[m: Bool, //, o: Origin[mut=m]]`
  with one field `s: Span[Byte, Self.o]` and a `var bs: List[Byte]` is
  rejected ("value of type 'List[UInt8]' cannot be implicitly copied …
  (field 1 of 'F')"), where the pin prints `True` for `F(bs)` reading
  `Self.m`. `F(Span(bs))` runs.
  - Upstream synthesizes `__init__(out self, var s: Span[Byte, Self.o])`
    and calls it like any initializer: the argument converts to the
    parameter type, and its conversion's result type solves `o` and `m`.
  - The fieldwise arm of `Checker::infer_construction_ranked`
    (`checker/declarations.rs`) types the source with
    `infer_storage_value` and checks the source itself for consumption
    (`check_consuming`), not the conversion's temporary.
  - `bind_fieldwise_origins` (`checker/origins/construct.rs`) reads the
    source type, so no view conversion binds the struct's origin binder
    there. A declared initializer solves it through
    `view_conversion_actual` (`checker/call_inference.rs`).
  - Probe: `len(G(bs).s)` over `@fieldwise_init struct G[o: ImmOrigin]`
    with the same field fails ("no overload matches" for `len`), where
    the pin prints `3`.
  - Found while landing R2656 (2026-11-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2651 A `ref[o]` parameter whose type names no origin binder
  leaves that binder's `mut=` uninferred in the library's own check**

  Declaring `List.__init__[iterable_is_mut: Bool, iterable_is_origin:
  Origin[mut=iterable_is_mut], //, IterableType: Iterable](ref[
  iterable_is_origin] iterable: IterableType, out self)` in
  `stdlib/std/collections/list.mojo` stops the library from packaging:
  "invalid call to 'List.__init__': failed to infer parameter
  'iterable_is_mut'". The pin declares exactly this pair for its bare `ref
  iterable`.
  - The failing call is `_exp_taylor`'s `comptime coefficients =
    List([Scalar[dtype](1.0), …])` (`std/math/math.mojo`), in about forty
    instances.
  - At `reject_uninferred_origins`'s caller (`call_inference.rs`) the
    parameter's pattern is `IterableType`, which names no origin binder,
    and the call has no place, so `bind_callee_origins` never runs. The
    `named` search reads parameter types only, never the parameter's `ref`
    clause.
  - Unisolated: user copies of the call pass with the declared `List`,
    over runtime places and literals, as `comptime ws = List([6, 7])`,
    generic over `dtype`, and as a verbatim copy of `_exp_taylor`. Only
    the library's own check of `math.mojo` fails.
  - Lever: find what differs in the library's check (its in-package
    resolution of `List`, or its generic-body check), then have
    `resolve_call_params` bind a `ref[o]` parameter's binders from its
    clause as well as from its type.
  - Probe: `assets/ok/list_from_iterable.mojo` makes the call at run time.
    With the library's failure bypassed, a prototype failed it in
    elaboration ("monomorphization cannot resolve parameter
    `$iterable_is_mut`").
  - R2516 declares this pair for every bare `ref`, so the edit is its
    library's state.
  - Found while planning R2516 (2026-11-26).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    `callable_contract_target`.
  - Then `infer_call_method` drops its `callable_bound: None` restriction,
    so the checker spells `f(x)` as `f.__call__(x)`, as upstream's
    `CallNode` does, and MIR lowering's `bound_call_from_indirect`
    (`mir/bound_calls.rs`) goes.
  - That moves `infer_call`'s call-through residue and effect recording
    (`record_call_through`, `apply_call_through_effects`,
    `record_call_environment_effects`) onto the method path; the
    `assets/type_error` capture fixtures pin it.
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
  - This also blocks reaching MIR lowering's field-invocation route of a
    bound call (`emit_indirect_invocation`) from source.
  - Probe: the shape above.
  - Probe: `var f = twice; Holder(f)` must then be rejected, as the pin
    does ("no matching function in initialization"), which the generic
    construction's `callable_bound_argument` should already do.
  - Found while landing R1933 (2026-11-07).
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

- [ ] **R56 A method called on a borrowed comprehension binder loses its
  receiver**

  Problem: `[item.get() for item in ps]` over a `List[P]` local passes the
  checker and then stops with "call passed 0 args to 1-parameter function
  'P.get'", where the pin prints the results.
  - The same call in a runtime `for` over the list runs.
  - `w.byte_length()` over a `List[String]` local runs, and over a
    `List[String]` parameter fails the same way.
  - The binder is a reference into the list, so the lever is how lowering
    passes a comprehension binder's handle as a method receiver.
  - Pinned by `conformance/probes/comprehension_binder_method_call.mojo`.
  - Depends on nothing.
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
  - The `Func` arm of `coerces` (`mojito-types/src/types.rs`) demands
    `conventions == to_conventions`.
  - Lowering must then pass the caller's owned argument to a `read`
    callee and destroy it after the call, on the VM's `CallIndirect` and
    in Pliron's `invoke` thunk.
  - Probe: `var b: def(var Int) thin -> G = G.__init__` over
    `@fieldwise_init struct G(Copyable): var x: Int` fails the same way,
    and `def(var x: Int) thin -> F[3] = F[3].__init__` over a parametric
    `@fieldwise_init struct F[n: Int]` does too, where the pin runs both
    (found while landing R1794, 2026-11-08).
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
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2141 A static of a parametric struct has no symbol in a
  compile-time callable slot**

  `run[P[4].st]()`, over `struct P[n: Int]` with a static `st` reading
  `Self.n`, stops elaboration with "value parameter `f` is not
  compile-time constant", where the pin prints `5`. Upstream's symbol
  reference names the struct's specialization and the static's together.
  - `Checker::static_value_symbol` (`checker/declarations.rs`) answers
    `None` for a parametric owner, so the slot falls back to
    `CtValue::Deferred` and the elaborator has nothing to bind.
  - `ct::FuncSymbolRef` has no receiver: it needs one, as
    `Const::FunctionInstance` holds (`static_value_receiver`), mapped
    through `Const::of_parameter_value`, the specialization encoding's
    `C` code, the MIR text records, and `substitute_func_ref`.
  - Probe: the program above, with `def run[f: def() thin -> Int]() ->
    Int: return f()`; the pin prints `5`.
  - Probe: the same static as a callable default (`f: def() thin -> Int
    = P[4].st`) and as a struct's callable argument (`S[P[4].st]`).
  - Probe: a generic static at a `def[...] thin` value binder,
    `apply_value[Ops[5].mul](a)` over `struct Ops[k: Int]` with a static
    `mul[w: SIMDLength]`, fails with "untyped variable slot ('Ops')" where
    the pin prints `[6, 9, 14, 21]`; the non-parametric `Plain.sub`
    already runs (`assets/ok/generic_function_value_binder.mojo`).
  - Found while landing R2110 (2026-11-12).
  - Depends on R2755 (a symbolic symbol becomes a parameter-expression
    argument).
  - Model: Fable, Not Planned.

- [ ] **R2142 A callable default cannot apply an earlier generic callable
  parameter**

  `def run[f: def[n: Int]() thin -> Int, g: def() thin -> Int = f[9]]()`
  is rejected with "'f' has type undefined and is not callable", where the
  pin prints `18` for `run[twice]()`.
  - `CallableDefault` (`mojito-types/src/types.rs`) holds a function's
    symbol, an earlier parameter, or a conditional of those. It has no
    form for an application of an earlier binder.
  - `compile_callable_default` (`checker/declarations.rs`) reads `f[9]`
    as a function's specialization, and `callable_value_symbol` answers
    `None` for a binder.
  - Lever: the default holds the `#kgen.bind_params` `ParamExpr` the
    check already builds for `f[9]` in a body, and the elaborator's
    `apply_defaults` (`native/mono/unify.rs`) folds it per instance.
  - Probe: the program above over `def twice[n: Int]() -> Int: return n
    * 2`.
  - Found while landing R2111 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2143 A struct's generic callable parameter applied in its methods
  is not constant at elaboration**

  `var g = Self.f[3]` in a static method of `struct S[f: def[n: Int]()
  thin -> Int]` stops elaboration with "unsupported monomorphizing
  receiver for `S.get`: solution for `f` is not constant", where the pin
  prints `6` for `S[twice].get()`.
  - The check binds the bracket as a `#kgen.bind_params` over the
    struct's binder, as `f[4]` over a function's binder.
  - The static's instance does not carry the struct instance's callable
    binding, so the elaborator cannot fold the application.
  - Probe: the program above over `def twice[n: Int]() -> Int: return n
    * 2`.
  - Found while landing R2111 (2026-11-12).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2155 A nested `def` reading a capture-free sibling `def` as a
  value takes it for a captured local**

  Problem: inside `outer`, `def sib(y: Int) -> Int: var g = inner; return
  g(y)` beside a capture-free sibling `def inner(y: Int) -> Int` is
  rejected with "Could not infer capture convention of the captured value
  inner", where the pin prints `9` for `outer(2)` over `return y + 7`.
  - The identifier-read capture check in `checker/scopes.rs` takes every
    enclosing binding a nested body reads as a captured value needing a
    convention; only a call by name is exempt
    (`Checker::record_permitted_call_capture`).
  - Upstream's reference to a capture-free nested function is a symbol
    reference, which captures nothing.
  - Probe: the same `sib` reading a generic sibling's bracket (`var g =
    inner[7]` over `def inner[m: Int](y: Int) -> Int`) fails the same
    way, where the pin prints `9`; the call `inner[7](y)` already runs.
  - Found while landing R71 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2086 A struct's callable default naming a function fails at the
  struct's declaration**

  `struct S[f: def() thin -> Int = seven]` stops with "'seven' has type
  undefined and is not callable", where the pin keys `S()` as `S[seven]`.
  - Cause: `check_struct_shell` (`checker/traits.rs`) classifies a
    struct's parameters before function signatures are in scope, and
    `deferred_defaults` defers a call or an alias default but not a
    callable default naming a function, so `compile_callable_default`
    finds no function.
  - A `def`'s callable default naming the same function runs.
  - Probe: `take(S(1))` over `def take(s: S[seven, seven])` and
    `struct S[f: def() thin -> Int = seven, g: def() thin -> Int = f]`;
    the pin prints `1`. Once the default resolves,
    `omitted_callable_value` (`checker/declarations.rs`) already keys it
    by the symbol.
  - Probe: `S[4].go()` over `struct S[k: Int, f: def() thin -> Int =
    twice[k]]` returning `Self.f()` fails the same way; once it resolves,
    `omitted_callable_value` records `twice[4]`, as for a `def`.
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
    `callable_contract_target`).
  - Probe: `def f[a: Int](x: Int)` beside `def f[T: AnyType](x: Int)` fails
    MIR verification ("value parameter 'a' has no runtime register"), where
    the pin prints `4 101` for `f[3](1), f[String](1)`. The key spells the
    explicit compile-time parameter names only for an overload with no
    run-time parameter (`SignatureKey::with_parameter_names`, R1550), and
    never their kinds.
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
    `GLOBAL` pointer, is not checked against `AddressSpace.GENERIC`.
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
  '__init__'" when `Make` requires `def __init__(out self, v: Int)`, while
  the pin accepts the conformance.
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
    the `Display` of the folded `GenericConstraint` (`ConformsPack` here),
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
    (address_space == AddressSpace.GENERIC) and conforms_to(T, Movable)"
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

- [ ] **R570 A conformer method that does not satisfy a trait default
  still suppresses it**

  Problem: `trait T` defaulting `def f(self) -> Int` and `struct S(T)`
  spelling `def f(self) -> String` is accepted at the pin, which keeps the
  default's wrapper beside `S.f` and rejects only a call of either as
  ambiguous, while Mojito reports "struct 'S' method 'f' does not match
  the signature required by trait 'T'".
  - Mojito suppresses a default by its resolved parameter shape
    (`Checker::register_default_wrappers`, `same_resolved_shape`),
    upstream by satisfaction (`filterOverloadSetForValueType`).
  - Probe, the other direction: `StringSpan.__ne__(self, rhs: StringSpan)`
    takes any origin, so it satisfies `Equatable`'s `__ne__(self, other:
    Self, /)`, yet its shape differs, so `StringSpan` keeps the default's
    wrapper beside it (`a != b` gives the same answer either way).
  - Keeping both needs two methods of one parameter shape on one struct,
    whose symbols collide: `SignatureKey` carries no result type, and the
    `OverloadSets` prescan keys a name by arity.
  - Rationale: `docs/notes/trait-default-suppression.md`.
  - Found while landing R568 (2026-10-10).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    MIR's error region runs (`Flatten::convert_raised`); the loop's
    `Flatten::call_iter` and `call_raising_next` (`mir/lower_stmt.rs`) take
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
  - Found while landing R2408 (2026-11-21).
  - Depends on R2454.
  - Model: Opus, Not Planned.

### Catch Up To Current Mojo: Compile-Time Parameters, Packs, And Reflection

Track: `comptime`.

Within the track, an entry Mojito runs to a wrong result, or accepts where the pin rejects, comes first; then one it rejects where the pin runs it; then a verdict that is right with the wrong words.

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

- [ ] **R2760 A struct's `comptime` members register together, so a
  member chain across two structs is a recursive reference**

  Over `struct A` with `comptime x = B.y + 1` and `comptime w = 5`, and
  `struct B` with `comptime y = A.w * 2`, `print(A.x)` is "attempt to
  resolve a recursive reference to declaration 'A'", where the pin prints
  `11`.
  - Upstream emits a `comptime` member alone when a use first needs it,
    so `A.w` emits while `A.x` is under way.
  - `Demand::Types` (`checker/demand.rs`) registers a struct's members
    and fields together, through `check_struct_types`
    (`checker/traits.rs`), whose `check_struct_associated` resolves every
    member in one pass under the header's `where` clauses.
  - Split the registration: a header step compiling the conditions and
    clauses, then one demand per member, and the fields with the struct.
  - The fields are their own demand too (`Demand::Fields`), recorded by
    `fieldwise_initializer_sig` (`checker/type_receivers.rs`) and any read
    of the field list while it is pending. Today `check_struct_types`
    installs the fields after every member, so a member constructing
    `Self(n)` through the fieldwise initializer sees zero parameters.
    Delete `resolve_struct_member_types`' comment that members never read
    fields.
  - Probe: `FastMathFlag`'s nine `Self(n)` members (`std/simd.mojo`) and
    `Ordering`'s seven (`comptime SEQUENTIAL = Self(6)`) are rejected by
    the call check ("expects 0 argument(s), got 1"), and only the table
    builds them. A demanded `Types(Ordering)` fails "not a compile-time
    Int constant", and so do `_DEFAULT_ARITHMETIC_ORDERING` and
    `_DEFAULT_MEMORY_ORDERING`.
  - Probe: `target/probes/R2748/src/fmf2.mojo` prints `1 2` with no table
    fallback.
  - Probe: `assets/type_error/comptime_member_recursive_reference.mojo`
    keeps its verdict, naming `A.x` as the pin does.
  - Depends on R2759 (members demandable from the shells phase on).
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

- [ ] **R2007 A struct's `comptime` member that constructs the struct
  through an initializer typed by a struct alias does not evaluate**

  `comptime int64 = DT(mlir_value=…)` over `def __init__(out self, *,
  mlir_value: Self._mlir_type)` fails "not a compile-time Int constant:
  not an associated comptime expression", where the pin builds the member.
  - Since R2741, the member's call check registers the initializer on
    demand and types the construction. But a construction records no call
    contract (R2756), so `selection_at` still binds it against the
    syntax-built table.
  - Cause: that table's entry is classified by
    `classify_applicable_signatures` (`comptime_validation.rs`) before the
    struct's own `comptime` members register, so `Self._mlir_type` does
    not resolve and `applied_arguments` finds no signature.
  - The same initializer with its parameter spelled `!kgen.dtype`
    directly (a scalar slot), or typed `index`, evaluates.
  - Probe: `target/probes/R2741/r2007.mojo`, upstream's `struct DType`
    cut down to a user `struct DT`, fails so at its member `comptime
    bool`.
  - Probe: the bundled `struct DType`'s keyword `__init__` spells
    `!kgen.dtype` where upstream writes `Self._mlir_type`
    (`stdlib/std/builtin/dtype.mojo`'s header); restore upstream's
    spelling once this lands.
  - Depends on R2756 (the construction applies its call contract, not the
    table's entry).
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

- [ ] **R2042 A `case` pattern's value builds a checked node of its own
  beside the one inside the case's planned test**

  The checked arena builds a node for each expression a `case` pattern
  embeds (`CheckedPattern`), and again for the clone of that expression
  the pattern compiler put in the case's planned test (`subject ==
  value`) or `comptime match` condition, so one source occurrence builds
  two nodes.
  - Upstream's pattern is lowered into its tests: the value is one
    operand of one comparison, never a node of its own.
  - Lever: let the checked pattern name the test's operand, or carry no
    expression nodes at all, and move the readers of
    `CheckedPattern::expressions` (HIR, the comptime rewrite) to the
    commands.
  - Probe: `checked_boundary_keys_template_source_provenance_by_occurrence`
    in `tests/checker_test.rs` with `MOJITO_STD_PACKAGE=0` and the
    whole-program check (`checked.expressions()` instead of
    `own_expressions`) reports 99 duplicates, every one a pattern value:
    `case "bool":` and `case .bool:` in `DType`, `comptime match width:
    case 8:`, and `comptime match dtype: case .float16:` in
    `utils/numerics.mojo`, `math/math.mojo`, and `simd.mojo`.
  - Restore that test's whole-program check with the fix.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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

  `g[mk[dbl](4)]()` and `g[ap(dbl, 4)]()`, over a nested `def dbl` in
  `main`, `def mk[f: def(Int) thin -> Int](x: Int) -> W`, and `def ap(f:
  def(Int) thin -> Int, x: Int) -> Int`, fail where the pin prints `8` for
  both. The same calls over a module `def` run.
  - The binder form applies `mk` to the check-time symbol
    (`mojito_symbol::symbol::nested_check_name`), which
    `collect_closure_uses` renames to the lifted function only in a
    body's MIR, not inside a type argument's parameter expression. The
    elaborator then stops with "vm backend does not support the built-in
    or callee '$nested$…'".
  - The run-time form compiles the argument `dbl` as a local binding
    (`applied_arguments`' `compiled`), not as its symbol
    (`Checker::nested_callable_symbol`), and fails "cannot use a dynamic
    value in type parameter".
  - Upstream's nested function is a symbol attribute in the parameter
    domain, as a module function is.
  - Probe: `target/probes/R2696/nestedbinder.mojo` and `nested.mojo`.
  - Found while landing R2696 (2026-11-29).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2171 A compile-time call of a nested `def` the check cannot
  name ahead of `collect_closure_uses` still applies a lifted thunk**

  The check lists a captureless nested `def` for compile-time application
  under the symbol it spells itself (`Checker::list_nested_application`),
  which it can only do where that symbol is decidable while the body is
  checked; elsewhere `first[mk()]()` denotes `$comptime$f$c<k>`, where the
  pin applies the nested function's generator.
  - Cause: `collect_closure_uses` names a repeated spelling by its ordinal
    among the scope's *live* declarations (`nested_lifted_declaration_name`
    over `live_statements`), and a capture-list body's children under its
    storage method (`closure_method_name`); the check sees neither.
  - Lever: have the check record the nested symbol it applies per
    declaration, and let `collect_closure_uses` take that name (or reject a
    mismatch), so the two cannot drift.
  - Probe: `def dup()` declared in both arms of an `if`, each called in a
    `comptime` initializer, emits `$comptime$generic$c1`/`c2` applications.
  - Probe: a `def` nested in a capture-list `def` (`def outerc() {x}:`) or
    in a lambda applies a lifted thunk.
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
    `ParamContext::constant` refuses a tuple holding the `SIMDLength(4)`
    applications. The `Int` form and the forwarded `[*mask]` apply.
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
    so `mir::fill_omitted_arguments` can spell no compile-time application:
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
    as that `ParamExpr` in a reshaped `CheckedConst`, keeping the lifted
    function only for an expression that must lift; carry it through
    a requirement's declaration (`TraitRequirement::defaults`), the trait
    wrapper default rewrite in `mir.rs`, and package serialization.
  - Probe: the two callees above print `init` once.
  - Depends on R2172.
  - Model: Opus, Not Planned.

- [ ] **R522 Aliasing inside a frozen value is not preserved**

  Two pointer fields into one compile-time allocation freeze as independent copies.
  - `CtValue::Pointer` retains contents and offsets without allocation identity.
  - Preserve an allocation graph when supporting materializable shared storage;
    cyclic memory currently rejects explicitly.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    declared type: `GeneratorTy` carries no `where` clause, and no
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
  builds (`ParamContext::list_pointer_remove`, `param_expr.rs`), and is an
  error over any other open list, where KGEN keeps the expression and
  folds it once the list is bound.
  - Probe: `struct Q[*Ts: AnyType]` declaring `comptime R =
    __mlir_attr[`#kgen.param.expr<variadic_ptrremove_map, `,
    rebind[_MLIR.KGENParamListType[__mlir_type.`!kgen.type`]](
    Self.Ts.values), `>: `, _MLIR.KGENParamListType[...]]` fails ("expects
    a list of `!kgen.pointer` types, found Ts"); the pin compiles it.
  - Lever: a residual application node (as `LIST_LENGTH_FUNCTION` is for a
    length) that `replace`/the elaborator fold through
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
    parameter-expression form that MIR text and the package carry.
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
    (`ParamKind::Select`), and `Checker::opaque_element`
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

- [ ] **R1970 A local `comptime` value of a literal-typed call is lifted at
  `Int`, while its function returns the literal unconverted**

  `comptime y = (2).__add__(3); print(y)` fails "invalid checked program:
  MIR function '$comptime$main$c0' block 0: return of IntLiteral[5] from a
  function returning Int", where the pin prints `5`.
  - A literal dunder's application has no folded value (its body returns
    `{}` at an attribute-typed result), so the check lifts it
    (`Checker::lifted_application`, `checker/comptime_validation.rs`).
  - MIR's `request_applications` (`mir.rs`) declares the thunk at the
    application's type, a materialized `Int`, but lowers the call's
    `IntLiteral[5]` result as the return value with no conversion.
  - Upstream keeps the binding at the literal's own type and
    materializes it where it is used.
  - Probe: `comptime y = (2).__pow__(3); print(y)` fails the same way,
    where the pin prints `8`.
  - Probe: `comptime y = IntLiteral[(5).value](); print(y)` fails
    elaboration ("keeps the parameter constant `$comptime$main$c0()`"),
    where the pin prints `5`.
  - Probe: `comptime a = (7.5).__mod__(2.0); print(a)` fails the same
    way at `Float64` ("return of FloatLiteral[1.5]"), where the pin prints
    `1.5`; so do `(7.5).__ceildiv__(2.0)`, `(7).__ceildiv__(2)`,
    `(7.5).__neg__()`, and the reflected `(2.5).__radd__(1.0)`.
  - Found while landing R1855 (2026-11-06).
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
  - `TyKind::ParamList` has no layout, no VM value, and no native
    representation; the checker rejects every runtime read
    (`comptime_validation::raw_list_runtime_read`), and elaborated MIR
    rejects a register, slot, or signature that holds one
    (`verify/concrete.rs`).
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
    rejection in `verify::llvm_translation_findings` (R1630), so the
    checker's two rules are a subset restriction on top of it.
  - Lever: delete `kgen_deferred_runtime_read`,
    `kgen_deferred_runtime_call`, and `deferred_result_bodies` (the
    checker), and make `!kgen.deferred` a
    `trivially_register_passable_leaf` (`mojito-types/src/types.rs`) so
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
  - Model: Fable, Planned.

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
  - Found while landing R1521 (2026-11-08).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1193 A member read on a struct applied to a forwarded pack names
  the struct's own pack**

  Problem: `S[*Ts].n` and `TypeList[S[*Ts]._types].length` in `def f[*Ts:
  AnyType]` stop with "parameter constant names parameter `Ts` of `S` that
  no enclosing declaration binds", where the pin prints `3`.
  - `struct_member_at`'s `bind_declared` (`checker/constraints.rs`) binds a
    forwarded pack slot (`TyArg::Ty(pack)`) as a type, never as the
    `Self.Ts` list the member reads, so the member keeps `S`'s binder.
  - `S[Int, Bool, Int].n` runs.
  - Probe: `struct S[*Ts: AnyType]` with `comptime n =
    TypeList[Self.Ts.values].length`, read as `S[*Ts].n` in `f` and called
    `f[Int, Bool, Int]()`.
  - Found while landing R1184 (2026-10-20).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
    `check_struct_associated`, which rejects it there.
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

- [ ] **R1200 A raw-list value parameter does not bind as a `TypeList`'s
  `values`**

  Problem: `def h[raw: _MLIR.KGENParamListType[AnyType]]() -> Int: return
  TypeList[Trait=AnyType, raw].length`, called as `h[Ts.values]()`, fails
  with "a parameterized type is not a value", where the pin prints `2`.
  - Probe: a signature over the binder, `ref x: TypeList[Trait=AnyType,
    raw].__getitem_param__[id]`, fails with "expected KGENParamList[AnyType],
    found a non-materializable compile-time value", where the pin compiles
    it.
  - R1184 found that `MetaTy::value` erases a raw list's trait element,
    which is the likely cause: the binder's list and the `values` slot's
    `KGENParamList[Trait]` do not meet.
  - Probe: a struct member's list of types over its own parameter,
    `comptime _cases = TypeList.of[Trait=Copyable, Int, Self.T].values`,
    fails conformance to `comptime _cases:
    _MLIR.KGENParamListType[Copyable]` ("does not match the requirement"),
    where the pin prints `2` for `TypeList[O[Int]._cases].length`. Its
    meta-type is `MetaTy::type_list()`, which keeps no trait, so
    `Checker::open_type_list_satisfies` (`checker/traits.rs`) accepts only
    an element every type conforms to (`AnyType`).
  - Found while landing R1185 (2026-10-20).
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
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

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
    (`ParamDecl::Type::trait_param`) names only a sibling of the same list.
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
  - `rewrite_trait_param` (`mojito-types/src/types.rs`) replaces that whole
    set with the trait `Tr` receives, so the closed member is lost: it
    cannot tell which bounds were Tr's.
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
    its own binders, one of the two readers keeping that syntax field
    alive (R2396 holds the other); binding the open slots from the
    checked `ParamDecl`s retires it here.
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
  - Model: Fable, Planned.

- [ ] **R2152 A function symbol over a binder is no parameter expression**

  `comptime h = twice[m]` inside `def k[m: Int]()`, then `h()`, reports
  "'twice[m]' is not a compile-time constant here", where the pin prints
  `6` for `k[3]()`.
  - `ParamContext::constant` (`mojito-types/src/param_expr.rs`) rejects a
    `CtValue::FuncSymbol` whose arguments are still symbolic, and no
    `ParamKind` spells `#kgen.func.symbol<@twice<m>>` over a binder.
  - `Checker::function_specialization_symbol` forms the reference; the
    elaborator already names a dependent `FuncSymbolRef`'s instance
    (`substitute_func_ref`).
  - Probe: `var h = twice[m]` then `h()` runs; only the `comptime`
    binding fails.
  - Found while landing R452 (2026-11-12).
  - Depends on R2755 (a symbolic symbol becomes a parameter-expression
    argument).
  - Model: Fable, Not Planned.

- [ ] **R2153 A struct's `comptime` member holding a function is no value
  of its function type**

  `comptime f = four` (or `= twice[3]`) in `struct S`, then `S.f()`,
  reports "'S' value has no attribute 'f'", where the pin prints the
  result.
  - A member read is the associated-member path, which has no case for a
    `CtValue::FuncSymbol` member: `var x = S.f` reports "cannot copy
    non-Copyable type '_'".
  - A module or local binding of the same value works
    (`folded_function_callee`); the member path should fold to it too.
  - Probe: `(S.f)()` and `var x = S.f; x()`; the pin prints the result of
    each.
  - Found while landing R452 (2026-11-12).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2644 A `comptime` alias of a static method's specialization
  cannot be called**

  `comptime g = S.twice[5]` over `@staticmethod def twice[n: Int](x: Int)
  -> Int`, then `g(2)`, fails with "vm backend does not support the
  built-in or callee 'g' yet", where the pin prints `10`.
  - Cause: the alias folds to no function symbol `folded_function_callee`
    reads, so the call reaches MIR as a call of the alias's own name.
  - Lever: fold a static method's specialization to its symbol
    (`S.twice[5]`), as a module function's bracket folds.
  - Probe: the shape above.
  - Probe: `comptime g = S.get[_, 5]` over `@staticmethod def get[o:
    ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int`, then
    `g(Pointer(to=y))` with `y = 2`, fails the same way; the pin prints
    `7`.
  - Related: R2153 (a struct's `comptime` member holding a function).
  - Found while landing R2636 (2026-11-26).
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
- [ ] **R2148 A generic function is no compile-time value of a parametric
  function type**

  `comptime u = g` over `def g[n: Int](x: Int) -> Int` reports "unknown
  type 'g'", where the pin accepts it.
  - `function_symbol_value` (`checker/constraints.rs`) answers only a
    `TyKind::Func`; a `GenericFunc` falls to the alias path.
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
  - Model: Fable, Planned.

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
  - Model: Fable, Planned.

- [ ] **R2175 A non-struct type has no metatype**

  Problem: upstream's
  `test/mojo-integration/generator_param_applied_to_earlier_params.mojo`
  types `GT` as `__generator_type[From: type_of(AnyType), To:
  type_of(AnyType)] type_of(__generator_type[From: From] To)` and runs,
  where Mojito stops with "'type_of' of a type is not supported yet".
  - The pin types a non-struct type read as a value (a generator type) as
    `__mlir_type.`!kgen.non_struct_type``, whose own metatype is
    `__TypeOfAllTypes`; Mojito has no such `TyKind`, and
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
    no such MLIR type (`mlir_type_named`).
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
  - Model: Fable, Not Planned.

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
    one list (`ParamKind::Apply`, `param_expr.rs`), so the printer knows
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
  - A compile-time string is a `CtValue::Str`, typed `StringLiteral`, so a
    read of `v` at `T = String` would put a literal in a `String` register.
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
  - `remove-unused-params` (`unread_parameters_of`, `mir/param_uses.rs`)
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
  - The builder reads the proposition as a `ParamKind::PackQuery` (R1901),
    but `ParamContext::replace_at` closes only `PackQuery::Length` against
    a bound pack, so the call reports "expected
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
    `ParameterList()`, whose infer-only `type` then has no value to solve
    from; the keyword form `ParameterList[type=Int]()` binds it.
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
  - `ReflectQuery::answer` (`param_expr.rs`) answers `is_struct()` `True`
    for every type passed with no field table, so it cannot tell an MLIR
    type (`TyKind::Index`, `KgenSimd`, `KgenDtype`, `KgenString`, …) from
    a struct.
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
  - A subscript of `__UninitStorage` is already refused outside the bundled
    library ("is compiler-private storage; use MaybeUninit from
    std.memory").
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
  - The frozen iterator holds a `CtValue::StoreToMem`, which
    `CtValue::is_closed_leaf` (`crates/mojito-types/src/ct.rs`) does not
    accept, and `crossing::ct_to_vm` refuses.
  - Its run-time form is a reference to fresh storage holding the
    referent: the VM's `thaw` already builds one, and Pliron's
    `store_parameter_value` (`lower/consts.rs`) has no arm for it.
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
  - Model: Fable, Not Planned.

- [ ] **R1956 A `SIMDLength` binder read as `Int(n)` in a result type is
  never bound by the elaborator**

  `def g[n: SIMDLength]() -> Tag[Int(n)]` called as `g[2]()` fails
  elaboration ("unsupported monomorphizing `g` return: unresolved value
  parameter `n`"), where the pin runs it.
  - The binder read as `Int(n)` in an argument type alone runs
    (`g[2](Tag[2]())` over `x: Tag[Int(n)]`), as does an `Int` binder in
    a result (`-> Tag[n + 1]`).
  - With both (`def g[n: SIMDLength](x: Tag[Int(n)]) -> Tag[Int(n)]`),
    `g[2](Tag[2]())` fails as "unsupported monomorphizing `g`: unresolved
    value parameter `n`", and so does `g[m](…)` over `comptime m =
    SIMDLength(2)`.
  - The image is `types::simd_length_image`, `Int(mlir_value=)` of the
    binder's `_mlir_value`, so the result's substitution misses the
    explicit binding: find where mono closes a signature's result type.
  - Probes: the three shapes above, with `Tag[n: Int]` a field-less
    struct.
  - Found while landing R1835 (2026-11-06), whose plan recorded the
    argument-and-result shape failing before it.
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Lever: let such an alias or shell wait for `SIMD`'s shell
    (`shell_awaits_declarations` and the shell-loop alias retry in
    `check_program`), then drop the registration test.
  - Found while landing R1788 (2026-11-02).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  `CtValue::PopFloatLiteral`.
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

- [ ] **R1963 A value parameter typed `IntLiteral[_]` stays its binder
  after monomorphization**

  `def g[x: IntLiteral[_]](): print(x)` with `g[3]()` fails elaboration
  with "keeps the parameter constant `x`", where the pin prints `3`.
  - The instance `g$mono$V3$V3` binds both `x` and its hidden
    `$value_x`, yet a run-time read of `x` (a `const` of the parameter)
    is not substituted, while `[x: Int]` is.
  - Look at `native::mono`'s substitution of a `Const::Param` whose
    binder's type is a literal over another binder of the same signature.
  - Probe: `def g[x: IntLiteral[_]](): comptime y = x * 2 + 1;
    print(type_of(y)(), y)` with `g[3]()` prints `7 7` at the pin; today
    `type_of(y)()` alone prints `7`, and reading `y` fails the same way.
  - Found while landing R1849 (2026-11-06).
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
    (`mono/equiv.rs`) spelling `print`'s pack element as `Int` while the
    value stays the empty literal struct.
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
  - Model: Fable, Not Planned.

- [ ] **R272 A reflected field-name list is an `Array` of `String`, not
  of `StaticString`**

  `materialize[names]()` over `comptime names = reflect[T].field_names()`
  is an `Array[String, 2]` in Mojito and an `Array[StaticString, 2]` at
  the pin, so the crossing diagnostic spells `Array[String, Int(2)]` where
  the pin spells `Array[StringSpan[ImmStaticOrigin], Int(2)]`.
  - Since R1657 an element read (`names[i]`, `field_names()[i]`) is a
    `StaticString`, the `_kgen` application over the element's
    `!kgen.string`.
  - The list is typed `ParamList(value(!kgen.string))` as upstream's
    `#kgen.struct_field_names` is (`ReflectQuery::meta`), but still holds
    `CtValue::Str` literal values (`ReflectQuery::answer`), where
    upstream's elements are `!kgen.string`.
  - Probe: an element read in a generic body takes the `value` field of
    a `!kgen.string`-typed node (`ParamContext::field` in the
    `FieldNames` index arm of `reflection.rs`), which the closed list's
    `StringLiteral` element answers once the elaborator binds `T`
    (`assets/ok/reflection_field_name_materialize.mojo`); upstream reads
    the element itself (found while landing R1861, 2026-11-06).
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

- [ ] **R499 An invalid SIMD width computed per instance is reported as
  unverifiable MIR**

  Problem: `comptime w = twice(i + 1)` then `SIMD[DType.int32, w](1)` in a
  served `comptime for` stops with "specialized MIR that does not verify:
  ... SIMD width 6 is not a positive power of two" when a copy computes 6.
  - The pin reports "SIMD vector length must be a power of two between 1
    and 2^15" at the use.
  - The same width also read under a `comptime if` over `comptime b =
    flag(i)` reports "keeps symbolic type `SIMD[DType.int32, twice(i + 1)]`
    in elaborated MIR" instead.
  - A clone used to report "SIMD width must be a positive power of two, got
    6".
  - Both compilers reject the program; only the words differ.
  - Found while landing R253 (2026-10-08).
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
    `ParamKind::PackQuery` operand, which the elaborator already decides
    (`proposition_constraint`'s `Expr` operand).
  - Depends on R1951, whose pack operand this generalizes to a computed
    list.
  - Model: Fable, Planned.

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

- [ ] **R415 A static call spreading a variadic struct's collector in its
  own method is rejected**

  Problem: inside `struct V[*Ts: Writable]`, a method that forwards its
  `*b: *Self.Ts` collector to a static method (`Self.count(*b)`,
  `V[*Self.Ts].count(*b)`) fails with "no symbolic rule for an unbound
  pack", where the pin runs it.
  - The instance-method form (`self.each(*b)`) runs.
  - A bare `Self.` static on a parametric struct infers the struct's
    parameters from the arguments (`infer_struct_static_method`) instead of
    binding the enclosing `Self`, and a forwarded pack infers nothing.
  - Found while landing R256 (2026-10-06).
  - Depends on nothing.
  - Model: Opus, Not Planned.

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
  - Past the parser, the call builds a `read` collector's element pointers
    over the caller's places (`borrowed_element`,
    `mir/call_defaults.rs`). A `mut` collector needs the same pointers as
    mutable loans, and its `VariadicList` instance at `elt_is_mutable=True`.
  - Probe: the program above (pin: `2 3`).
  - Probe: a heterogeneous `mut *args: *Ts` parses the same way. Past the
    parser, `build_variadic_pack` (`mir/variadics.rs`) already builds a
    mutable reference pack for a `mut` collector, which nothing has run.
  - `Checker::bound_origin_mutability` answers the pack origin
    (`OriginParamId::pack_binder`) `Immutable`, a `read` collector's
    `elt_is_mutable`; a `mut` collector's must answer `Mutable`.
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
    leaf's applications only: the `ParamKind::TypeMember` read of `T.Get`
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
    binder's `$`, all from the `Display` of `ParamExpr`
    (`crates/mojito-types/src/param_expr.rs`).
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
  - Mojito's iterator keeps the binding's origin, and `bind_comptime_memory`
    (`crates/mojito-mir/src/mir/calls.rs`) types the `StoreToMem` handle
    `Origin::Static`.
  - The fix is an `Origin::Comptime { mutable }` variant the checker gives a
    borrow of a compile-time value, and the pin's diagnostic for a type
    that holds one.
  - Probe: `comptime s = Span(L)` over `comptime L = [1, 2, 3]`, then a
    run-time `len(s)`, is rejected at the pin ("cannot materialize
    compile-time value of type 'Span[Int, ComptimeOrigin]' to a runtime
    value"), and `comptime n = len(s)` prints `3`. Mojito prints `3` for
    both: the run-time read is this entry's crossing.
  - A `ref` parameter's compile-time argument (`ParamOp::StoreToMem`,
    `ParamContext::store_to_mem`) is typed `Origin::Static` too, and so is
    the origin binder it binds (`f[Span(l)]()` over a `List[Int]` binder):
    move it with `bind_comptime_memory`.
  - Probe: `comptime b = c[:2]` over `comptime c: List[Int] = [1, 2,
    3]`, then a run-time `print(b[1])`, prints `2` for a module `c` and
    stops in the VM with "use after Pointer deallocation" for a local one.
    Mojo 1.3.0.dev2026102605 rejects both with "use of a never-initialized
    interior reference 'ComptimeOrigin["element"]'", and `comptime n =
    len(b)` prints `2`.
  - Found while landing R793 (2026-10-14).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R1680 `reflect[T].name()` spells an origin-parametric type with
  Mojito's parameter list, not upstream's**

  `reflect[StaticString].name()` prints `std.string.StringSpan[{}]`, where
  the pin prints `std.collections.string.string_span.StringSpan[{}, {}]`.
  - `#kgen.get_type_name` spells every parameter of the type, the inferred
    `mut` and the defaulted `address_space` included, where
    `TypeNameSpeller` (`mojito-symbol`) sees only the arguments a
    `TyKind::Struct` carries, and Mojito's `Span` declares no
    `address_space`.
  - The pin's second `{}` beside an origin is the binder's implicit
    `_mlir_origin` binder (R2371). A variadic type pack already spells as
    the pin's `<unprintable>, {}` (`Tuple`, `Variant`).
  - Probe: `_unqualified_type_name[StaticString]()` prints
    `StringSpan[ImmStaticOrigin]`, where the pin prints `StringSpan[{}, {}]`
    (`unqualified_instance_name`, `mojito-symbol`).
  - Probe: `reflect[T].name()` in `def f[T: AnyType](x: T)` over
    `f(Span(xs))` prints `std.span.Span[SIMD[DType.int, 1], {}]`, where the
    pin prints `std.collections.span.Span[True, {}, SIMD[DType.int, 1], {},
    0]`.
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
  - Probe: `reflect[A[origin_of(x)]].name()` for `struct A[mut: Bool, //,
    o: Origin[mut=mut]]` prints `A[True, {}]`, where the pin prints
    `A[True, {}, {}]`: the origin's implicit `_mlir_origin` binder again.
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
  "expected 'not [0] : SIMD[DType.uint8, 1] == dtype._as_ui8() & [64] :
  SIMD[DType.uint8, 1] == true'", where the pin's note says "expected
  'dtype.is_floating_point()'".
  - `ConstraintFailure::reason` (`checker/generics.rs`) displays the
    `GenericConstraint`, which keeps no source spelling: a `Bool` leaf
    shows its folded parameter expression compared with `true`.
  - Upstream's note quotes the clause's source range.
  - Probe: the "lacking evidence" reason of
    `assets/type_error/where_dtype_predicate_lacks_evidence.mojo` spells
    the same folded form, where the pin's note says "needs evidence for
    'dtype.is_floating_point()'".
  - Probe: `assets/type_error/where_arithmetic_alias_violated.mojo`
    reports "expected 'n + 1 == m'", and a predicate alias's clause
    `IsNext[n, m]` reports "expected 'm == n + 1 == true'", where the pin
    prints the emitted expression "expected '((n + Int(1)) == m)'".
  - Found while landing R1661 (2026-10-30).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1732 A layout query over a generic struct instance the program
  never constructs has no layout**

  `size_of[List[Int]]()` stops with "keeps the parameter constant
  `kgen.get_sizeof[List[Int]](…)` in elaborated MIR", where the pin prints
  `24`.
  - The elaborator's layout oracle (`layout_query_answer`,
    `native::mono`) lays out non-generic structs from
    `StructCatalog::fill_layout` and generic instances only once the
    elaboration has discovered them, so an instance the query alone names
    has no fields.
  - Upstream's `get_sizeof` lays out the instance's fields from the
    struct's declaration at its arguments.
  - The failure is swallowed into the verifier's message, since
    `Specializer::param_constant` keeps a parameter constant whose
    evaluation fails `Unsupported`.
  - Probe: `size_of[G[Int]]()` in `def sz[G: __generator_type[T:
    AnyType] AnyType]()`, called as `sz[Pair]()` over `comptime Pair[T:
    AnyType] = Tuple[Int, Int]`, stops the same way, where the pin prints
    `16`. Over a non-generic struct body it prints its size.
  - Probe: `size_of[MaybeUninit[Int]]()` and `align_of[MaybeUninit[Int]]()`
    stop the same way, where the pin prints `8` and `8`: the bundled
    `MaybeUninit` is generic, though its layout is now `T`'s.
  - Found while landing R1634 (2026-10-30).
  - Depends on nothing.
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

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
  - Model: Fable, Not Planned.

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

  `@deprecated(use=Ts)` before `comptime element_types = Self.Ts` stops
  with "a decorator in a struct body must precede a 'def' method", where
  the pin accepts it and warns at each use of the member.
  - Probe: the bundled `VariadicPack` declares `element_types` without
    upstream's `@deprecated(use=Ts)`.
  - Lever: the struct-body parser takes decorators before a `comptime`
    member; the warning itself is R1164's.
  - Probe: a module-level `@deprecated("…")` or `@stable(since="1.0")`
    before `comptime` stops with "a decorator must precede a 'def' or
    'struct'", where the pin accepts it; the bundled
    `std/memory/pointer.mojo` omits both from upstream's `Pointer`
    aliases, so `OptionalPointer` does not warn.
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
  - The pack declares `__del__is_trivial = not Self.is_owned`, and its
    `__deinit__`'s `comptime for` over `Self.Ts` sits under `comptime if
    Self.is_owned`: either the drop ignores the trivial hook here, or the
    elaborator lowers the dead arm over the symbolic pack.
  - Probe: `def total[*Ts: Writable](pack: VariadicPack[origin=_,
    element_trait=Writable, False, *Ts]) -> Int: var c = pack.copy();
    return len(c)`, called through a `*args: *Ts` forward.
  - Found while landing R1832 (2026-11-07).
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
    types a `CtValue::Simd` as its vector. The storage type the parameter
    expression carried (`ParamContext::typed_constant`) is lost.
  - Typing every `CtValue::Simd` at a storage slot as the storage is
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
  - Cause: `ParamContext::build_cond` (`param_expr.rs`) folds only a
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
  - Cause: `TypeNameSpeller::name` (`mojito-symbol/src/symbol.rs`) falls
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
  plus three appends), and `comptime t = make(30)` have capacities `3 23
  48` at the pin, `23 23 32` on the VM, and `3 5 32` natively.
  - Upstream materializes a compile-time `String` as the struct its
    compile-time run built: static, inline, or an owned buffer with its
    capacity.
  - The VM's `freeze_value` (`crates/mojito-vm/src/backend/vm.rs`) freezes
    any nominal String as `CtValue::Str` through `nominal_string_text`.
  - The VM then rebuilds it by length (`materialize_string_struct`), and
    the native constant path (`consts.rs`, the `CtValue::Str` at a String
    struct arm) builds the static form over interned bytes.
  - The fix freezes a String as its fields, an owned buffer as frozen
    pointer memory, so both backends materialize the form it had.
  - Found while landing R2603 (2026-11-25).
  - Depends on nothing.
  - Model: Fable, Not Planned.

- [ ] **R2665 A compile-time argument demanded directly and through a
  forwarding parameter keys two instances under one symbol**

  `print(last[Span(xs)](1.0), forwarded[Span(xs)](1.0))` over `def
  last[c: Span[Float64, _]](x: Float64)` and a `forwarded[c: Span[Float64,
  _]]` calling `last[c](x)`, with `comptime xs: List[Float64]`, stops at
  elaboration ("concrete instance symbol `last$mono$…` collides with an
  existing declaration"), where the pin prints `4.0 4.0`.
  - `Specializer::enqueue` (`native/mono/specializer.rs`) names both
    demands of `last` by one instance symbol, but their keys differ, so the
    second is neither the first instance nor a fresh one.
  - Either call alone runs, and so do the two over different lists
    (`assets/ok/compile_time_parameter_origin_binders.mojo`).
  - Lever: key the instance by the argument's value as its symbol spells
    it, so the forwarded value and the direct one are one instance.
  - Found while landing R2376 (2026-11-27).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Behavioral Divergences From The Pinned Mojo *(recurring — reopens at every nightly re-pin)*

Track: `divergences`.

- When the pinned nightly moves: re-pin [`docs/mojo-nightly.md`](mojo-nightly.md),
  re-probe [`conformance/parity.tsv`](../conformance/parity.tsv), and burn
  down the divergences (`parity.tsv` notes, and the `mojito-only` /
  `mojo-only` rows of `conformance/cases.tsv`).
- Rule: Mojito matches or subsets Mojo. An extension is *kept* only when it
  tracks an announced upstream direction (today: direct `ref` struct
  fields), is listed in [`docs/non-goals.md`](non-goals.md), and is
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

- [ ] **R2243 The `e6e596ce2c` re-pin (Mojo `1.3.0.dev2026111316`) is not
  audited**

  The differential environment moved to the new nightly on 2026-11-15
  without the window's review.
  - Window: upstream `a431ffa8af…e6e596ce2c`, recorded under **Pinned
    Build** in [`docs/mojo-nightly.md`](mojo-nightly.md).
  - Follow the **Review Policy** there: read the changelog and the stdlib
    diff of every bundled module, then update `conformance/parity.tsv`.
  - Run differential conformance, the three `scripts/sweep-assets-mojo`
    sweeps, and every probe against
    `~/src/mojo/envs/mojo-2026111316/pixi.toml`.
  - Regenerate the native CPU table (`scripts/gen-x86-cpu-table`).
  - Rewrite **Current Audit** for the new window and file its changes as
    entries here.
  - Depends on nothing.
  - Model: Opus, Not Planned.

Behavioral divergences from the pinned Mojo, to burn to zero. Every new
divergence lands here with a probe or a `cases.tsv` `mojito-only` /
`output-diff` row, and leaves when its probe promotes to an `assets/ok`
fixture. Each entry's `Ledger name` is the slug `conformance/cases.tsv` uses
for it, and an entry that waits on another names it. Five divergences are
retained on purpose and re-probed rather than fixed; they are listed in
[`docs/non-goals.md`](non-goals.md).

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

- [ ] **R2212 A pointer to one checked value cannot step off its
  value, where the pin computes the address**

  The checker and the VM both treat a pointer whose origin is one known
  place as a handle to one value (`Origin::single_place`), where
  upstream's `Pointer` is one `!kgen.pointer` address whatever its origin.
  - A non-zero `p[i]` runs the declared offset getter, whose
    `self.unsafe_offset(i)[]` traps in the VM below
    (`assets/runtime_error/pointer_to_place_offset_traps.mojo`, whose
    ledger row and `docs/non-goals.md` entry change with it).
  - That fixture has no `conformance/pliron-parity.tsv` row, so
    `scripts/check-parity-manifest` fails on it; natively it prints an
    address where the VM traps, so its row lands with this fix.
  - The VM traps on a non-zero offset of a place pointer outside an
    indexed projection (`offset_place_projection`,
    `mojito-vm/src/backend/vm/references.rs`), since a place handle has no
    element offset.
  - Probe: `var p = Pointer(to=x)` then `var q = p.unsafe_offset(1); print(
    q.unsafe_offset(-1)[], p < q, q - p)` traps on the VM ("a place pointer
    designates a single value"), where the pin and `--backend pliron`
    print `4 True 1`.
  - Probe: `print(Int(p.unsafe_offset(1)) - Int(p))` traps likewise, where
    the pin prints `8`.
  - The address members and comparisons themselves run the declared
    bodies, and no checker rule rejects them any more.
  - The trap fixture has no `conformance/pliron-parity.tsv` row, so
    `scripts/check-parity-manifest` fails, and the heavy sweep would panic
    on it: `TrapCategory::from_vm_message` maps no "designates a single
    value" message and `UNDEFINED_RUNS` (`tests/heavy/main.rs`) omits it.
  - Found while planning R1681 (2026-11-14).
  - Ledger name: `pointer-origin-bearing-arithmetic`.
  - Depends on R2473 (the subscript rule), R2437 (a place pointer's VM
    address).
  - Model: Fable, Not Planned.

- [ ] **R2437 A place pointer's VM address keys each projected place to
  its own allocation, where upstream's adds the projection's byte offset**

  `Int(Pointer(to=s.b)) - Int(Pointer(to=s.a))` over `struct S` with
  fields `a: Int8, b: Int` prints `8` at the pin and natively, and
  `-4294967296` on the VM.
  - Cause: `VmBackend::place_address` takes a synthetic allocation per
    frame, slot, and projection up to a trailing element index, so two
    fields of one place, or a field and its whole place, never share a
    base, where upstream's `pop.pointer_to_index` of a field place is its
    root's address plus the field's layout offset.
  - Fix: key the synthetic allocation on the frame and slot alone and
    add the byte offset the projection walks through
    `mojito-native-core`'s layout (struct field offsets, tuple element
    offsets, an array index times its element stride, a variant's payload
    offset) from the slot's type.
  - Probe: the struct fields above, and `Int(Pointer(to=s.a)) -
    Int(Pointer(to=s))`, which prints `0` at the pin and `-1` on the VM.
  - Probe: `Int(Pointer(to=t[1])) - Int(Pointer(to=t[0]))` over `var t =
    (Int(1), Int8(2), Int(3))` prints `8` at the pin and `1` on the VM,
    since the trailing tuple index scales by its own element's size.
  - Probe: `Int(Pointer(to=h[].b)) - Int(h)` over `h = unsafe_alloc[Pair](2)`
    prints `8` at the pin and `4611685958297845760` on the VM: a field
    place reached through a heap pointer root takes its own synthetic id
    too, so its address names no byte of the heap element.
  - Found while landing R2403 (2026-11-20).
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
    `TypeParam::keyword_only` after a bare `*` or a pack, and
    `CompileTimeParam::keyword_only` enforces it for `BuiltinParam`
    lists (`Pointer`'s `address_space`). What remains is carrying it onto
    `ParamDecl` for declared lists, plus the `/` boundary.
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
    `Pointer[Byte, origin_of(self)]`: a pointer whose origin is one place
    is a single-value handle to the checker and the VM (R2212's rule), so
    `p[1]` over `origin_of(s)` is rejected.
  - Probe: `var s = String("hello"); var bytes = s.as_bytes(); f(bytes.
    unsafe_ptr(), 5)`, with `f` reading the pointer, traps with "use after
    Pointer deallocation", where the pin reads `h`. The bundled
    `_debug_assert_fail_format` passes the `String`'s own pointer instead
    (`stdlib/std/builtin/debug_assert.mojo`'s header note).
  - Found while landing R190 (2026-10-19).
  - Depends on R177, R2212.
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

- [ ] **R2647 A call never binds or checks an `OriginSet` binder**

  `f(1)` over `def f[o: OriginSet](x: Int)` prints `1`, where the pin
  reports "invalid call to 'f': failed to infer parameter 'o'".
  - Cause: Mojito models an `OriginSet` binder as a semantic parameter
    only a capturing callable's environment fills, so
    `declared_origin_binders` (`origins/construct.rs`) leaves it out of
    the call's solve and `uninferred_origin_parameter` never reports it.
  - Lever: bind it from the argument whose callable type names it, and
    report it under its own name when none does, as the pin does.
  - Probe: the call above.
  - R2383 (an explicitly supplied one is rejected in the wrong words)
    shares the cause.
  - Found while landing R2439 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2643 A keyword-only function alias leaves an origin binder
  unbound and is accepted**

  `comptime plus_six = first[n=6]` over `def first[o: ImmOrigin, n:
  Int](p: Pointer[Int, o])` checks, and `plus_six(Pointer(to=y))` prints
  `8`, where the pin rejects the alias: "failed to infer parameter 'o',
  specify the parameter or use '_' or '...' to unbind the parameter
  explicitly".
  - Cause: a function value's bracket binding (`bind_generic_callable_value`,
    `checker/generics.rs`) leaves every origin slot the bracket does not
    bind open, where the pin leaves one open only for an explicit `_` or
    `...`.
  - Lever: reject a function value's unspelled origin slot in the pin's
    words.
  - Probe: the shape above.
  - Found while landing R2636 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R1215 A receiver's symbolic origin converts to a `MutOrigin`
  binder**

  Problem: `self.data.unsafe_origin_cast[origin_of(self)]()` under `ref
  self`, over a `Pointer[Int, MutUntrackedOrigin]` field, is accepted,
  where the pin rejects it: "value passed to 'target_origin' cannot be
  converted from 'Origin[mut=self_is_mut]' to 'MutOrigin'".
  - The cast is the declared body now (R2206), whose `target_origin:
    Origin[mut=Self.mut]` reads `True` here; `convert_bracket_origin`
    (`checker/generics.rs`) rejects only a statically immutable argument at
    a `mut=True` binder, never a symbolic one (`self_is_mut`, the `ref self`
    reference binder `OriginParamId::reference_binder(0)`).
  - Adding that rejection breaks the bundled library's own casts of
    `origin_of(self)` from an untracked mutable pointer, which upstream
    spells `ref[origin] self` plus `unsafe_mut_cast[origin.mut]()` first:
    `collections/{list,array,optional,set,dict,string_dict}.mojo`,
    `string.mojo` (`unsafe_ptr`, the `StringSpan`/`CStringSlice`
    initializers), `memory/{alloc,owned_pointer}.mojo`, and `span.mojo`.
  - The same body under `mut self` is accepted by both.
  - Once R2516 declares `ref self`'s implicit binders, `self_is_mut` is
    a declared `Bool` binder, so the rejection can read it as upstream's
    message does.
  - Found while landing R679 (2026-10-20).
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
  - Probe: `print(b * b)` as above. The lane fold (`bool_lane_binop`)
    already computes `*` over `bool` lanes as `and`.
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
  - The lane needs its arm in the VM's byte-view codec
    (`encode_bytes`/`decode_bytes`, `crates/mojito-vm/src/backend/vm/views.rs`),
    or a byte view of it stays refused.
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
  - The lane needs its arm in the VM's byte-view codec
    (`encode_bytes`/`decode_bytes`, `crates/mojito-vm/src/backend/vm/views.rs`),
    or a byte view of it stays refused.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2221 A `SIMD` lane of `DType.uint128` or `DType.int128` is
  refused**

  `print(SIMD[DType.uint128, 1](7))` prints `7` at the pin, while Mojito
  reports "unsupported SIMD lanes of DType.uint128".
  - Cause: an integer lane is an `i128` (`CtLane::Int`, the VM's
    `SimdLanes::Int`), which holds every `int128` but not a `uint128` above
    `i128::MAX`, and `int_lane_binop`'s wrapping relies on the lane being
    wider than 64 bits.
  - `Dtype::has_lane` admits neither. `lane_layout` (16/16) and
    `integer_dtype_bits` already answer them.
  - Probe: `SIMD[DType.bool, 128](fill=True).reduce_bit_count()` prints
    `128` at the pin.
  - Probe: `var x: UInt128 = 7` is refused the same way.
  - The lane needs its arm in the VM's byte-view codec
    (`encode_bytes`/`decode_bytes`, `crates/mojito-vm/src/backend/vm/views.rs`),
    or a byte view of it stays refused.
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
  - The lane needs its arm in the VM's byte-view codec
    (`encode_bytes`/`decode_bytes`, `crates/mojito-vm/src/backend/vm/views.rs`),
    or a byte view of it stays refused.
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
  - The lane needs its arm in the VM's byte-view codec
    (`encode_bytes`/`decode_bytes`, `crates/mojito-vm/src/backend/vm/views.rs`),
    or a byte view of it stays refused.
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

  `DType._from_ui8(UInt8(200)._mlir_value)` round-trips to `200` and prints
  `<<unknown>>` at the pin, while the VM fails with "DType code 200 is not
  supported yet". Pliron already passes the byte through.
  - Cause: `CtValue::Dtype` and the VM's `Value::Dtype` hold an
    `ast::Dtype`, so `fold_dtype_from_ui8` (`param_expr/fold.rs`) must
    decode the byte to a member.
  - Lever: hold the code (a newtype over `u8`), decoding to `Dtype` only
    where a lane type is formed. About 30 sites build or read the two
    variants.
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2394 `reflect[MutOrigin]` is accepted**

  `print(reflect[MutOrigin].name())` prints `std.origin.Origin[True, {}]`,
  where the pin rejects it ("'AnyStruct[MutOrigin]' is not 'AnyType'"),
  since `_mlir_origin` is unbound.
  - A type annotation's unbound `_mlir_origin` slot is silently
    `Origin::Unbound`; rejecting it outside a binder annotation needs
    R2371's implicit binder, or every `v: ImmOrigin` argument would be
    rejected too.
  - Probe: the line above.
  - Found while landing R2344 (2026-11-19).
  - Depends on R2371.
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

- [ ] **R2444 `Pointer.free()` resolves, where the pin's `Pointer` has only
  `unsafe_free`**

  `p.free()` over a heap pointer runs, where the pin reports
  "'Pointer[Int, MutUntrackedOrigin]' value has no attribute 'free'".
  - The checker answers both names (`POINTER_RULE_MEMBERS` and the
    `"free" | "unsafe_free"` arm of `infer_pointer_method`,
    `method_calls/builtin_types.rs`), as "the deprecated `free()` bridge".
  - Withdraw it sites-first: respell every `.free()` as `.unsafe_free()`,
    then delete the name from the rule.
  - Sites (`rg -c '\.free\(\)'`): eight `assets/ok` fixtures
    (`unsafe_pointer`, `copyinit_moveinit`, `loop_binding_consuming_copy`,
    `pointer_empty_deref`, `pointer_origin_cast_upgrade_reads`,
    `span_pointer_construction`, `unspelled_loan_carrying_type_argument`,
    `untracked_pointer_ref_params`), two `runtime_error`, two
    `type_error`, two conformance fixtures, two benchmarks, and
    `checker_test.rs`, `evaluator_test.rs`, `mir_test.rs`, `vm_test.rs`.
  - Probe: the pin rejects `assets/ok/unsafe_pointer.mojo`,
    `copyinit_moveinit.mojo`, `loop_binding_consuming_copy.mojo`, and
    `conformance/fixtures/projected_pointer_subscript.mojo` for this name
    alone; respelled, it accepts them.
  - Found while landing R2416 (2026-11-20).
  - Depends on R2727 (Redesign G's slice, which closes this entry).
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

- [ ] **R2560 A bracket origin of symbolic mutability converts to a binder
  of another symbolic mutability**

  `Pointer(to=x).unsafe_origin_cast[o.unsafe_mut_cast[not m]()]()` inside
  `def k[m: Bool, //, o: Origin[mut=m]](ref[o] x: Int)` checks and runs,
  where nightly `1.3.0.dev2026111316` rejects it: "value passed to
  'target_origin' cannot be converted from 'Origin[mut=(xor m, True)]' to
  'Origin[mut=m]'".
  - `generics.rs::convert_bracket_origin` compares a binder's symbolic
    `mut=` against the argument's mutability only when the argument's is a
    known `Mutable`/`Immutable`, so two symbolic mutabilities never
    mismatch.
  - Probe: the call above, printing `p[]` from `k(a)` over `var a = 1`;
    Mojito prints `1`. The pinned `dev2026110105` was not available to
    probe.
  - Found while landing R2556 (2026-11-23).
  - Depends on nothing.
  - Model: Opus, Not Planned.

### Mojito-Specific Shortcuts To Move Toward Mojo's Shape

Track: `mojo-shape`.

Parts of Mojito's stdlib lean on the Rust runtime where upstream is pure Mojo,
or take a Mojito-specific shortcut where upstream has its own shape. Each entry
below is a candidate port toward Mojo's shape, and a port is preferred over any
new bridge (2026-09-07 direction). The ports are independent of each other, and
an entry that waits on another names it. Four runtime services are
deliberately not on this list; they are in [`docs/non-goals.md`](non-goals.md).

- [ ] **R2709 An operand's simple conversions are adjustments, not nodes**

  A literal's materialization, a scalar cast, a `rebind`, a truthiness
  test's `__bool__`, an index's `__mlir_index__`, and a function's inflation
  to a `def(...)` bound are `SemanticAdjustment`s on the operand's node.
  Upstream's emitter emits each as an op on the operand's value.
  - The lever: the wrapping mechanism of `docs/implicit-operations-plan.md`
    (C2a). The check records an `ImplicitOp` on the operand's emitted node.
    The seal allocates a wrapper node per op and maps the parent's operand
    to it.
  - Deletes `MaterializeLiteral`, `ScalarCast`, `ConvertedArgument`,
    `Rebind`, `Truthiness`, `IndexNormalization`, and `InflateFunction`.
  - Sites:
    - `mir/lower_expr/entry.rs` (`expr`, `rebind_value`,
      `expr_with_adjustments`);
    - `mir/lower_expr/ctrl.rs`'s condition lowering;
    - `mir/facts.rs` accessors (`rebind_target`, `is_truthiness_test`,
      `truthiness_call`, `index_normalization`, `literal_materialization`);
    - `node_adjustments` (`mojito-checked/src/checked.rs`);
    - the checker's 26 `truthiness_condition` and 3 `rebind_assertion`
      writes.
  - Done when the seven variants are gone, and `emit-mir` of
    `indexer_normalization.mojo`, `collection_truthiness.mojo`,
    `and_or_left_operand_converts.mojo`, and a sample of the `rebind[`
    fixtures is unchanged.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2710 An `@implicit` conversion is ten records on its operand, not
  one op**

  An `@implicit` constructor conversion spreads over `ImplicitConversion`
  and nine companion adjustments at one span. `Flatten::expr_with_adjustments`
  (`mir/lower_expr/entry.rs:190`) reassembles them, where upstream's
  `emitImplicitConversionToType` emits the constructor's call.
  - The lever: one `ImplicitConstruct` wrapper op whose fields are the
    constructor's `SymbolRef`, the result type, the struct arguments, what
    it raises, the source-literal parameter, the materialization, how it
    takes its source, and whether its result is indirect (plan C2b).
  - Deletes `ImplicitConversion`, `ConversionResultType`,
    `ConversionRaises`, `ConversionInstantiatedArguments`,
    `ConversionSourceLiteral`, `ConversionMaterializesSource`,
    `ConversionIndirectResult`, `ConversionReadsSource`, and
    `BorrowConversionSource`, and the `NodeFacts` fields that feed them.
  - `RaiseConversion` stays for R2718.
  - Sites:
    - `entry.rs` lines 222–476 (`apply_conversion`,
      `borrowed_conversion_source`, `conversion_source_loans`);
    - `facts.rs` (`implicit_conversion`, `conversion_source_literal`,
      `conversion_materialization`, `conversion_reads_source`, the
      `aggregate_borrows` arm);
    - the checker's 14 `implicit_conversion` writes (`checker.rs`,
      `method_calls/selection.rs`, `origins/actuals.rs`, `operators.rs`,
      `indexing.rs`).
  - Done when the nine variants are gone, and `emit-mir` of a sample of
    the 68 `@implicit` fixtures and the `StringSlice` view-conversion
    fixtures is unchanged.
  - Depends on R2709, which builds the wrapping mechanism.
  - Model: Opus, Not Planned.

- [ ] **R2711 A materialized temporary is an owner field on eight
  adjustments, not a node**

  A temporary held in a hidden slot so a borrow has a place is recorded
  as `MaterializeBorrowSource`, or as a `materialized` field on seven
  other variants. Upstream holds the temporary in a slot for as long as
  its borrower lives.
  - The lever: a `MaterializeTemporary { owner, mutable }` wrapper node
    (plan C2c).
  - Deletes `MaterializeBorrowSource`, and the `materialized` field of
    `MaterializeLiteral`'s op, `BorrowRefArguments`, `BorrowViewResult`,
    `ConstructCollection`, `ConstructArrayLiteral`, `ParamValue`,
    `CallableCaptureAccesses`, and `PointerToPlace`.
  - Deletes `materialized_borrow_owner` and
    `materialized_borrow_mutability`.
  - Sites:
    - their 19 MIR call sites (`calls.rs` 8, `lower_stmt.rs`, `entry.rs`,
      `facts.rs`, `call_results.rs`, `mir.rs`);
    - `Flatten::materialize_borrow_slot`;
    - the 21 `materialized:` sites in `checked.rs` and the 9 in
      `checked/rewrite_types.rs`;
    - the checker's 5 `MaterializeBorrowSource` builders.
  - Done when no adjustment carries an owner, and `emit-mir` of the
    `assign_*_view_temporary_*` fixtures is unchanged.
  - Depends on R2709, which builds the wrapping mechanism.
  - Model: Opus, Not Planned.

- [ ] **R2712 Copies, borrows, and transfers are adjustments, not ops**

  A place copied into an owning context, a borrowed reference, a
  compile-time load, a copied consuming receiver, a `^` transfer's
  verdict, and a `__del__`'s destroyed receiver are adjustments.
  Upstream's emitter emits them as ops (`emitCopyOfValue`, `emitBValue`,
  `emitTransfer`).
  - The lever: `Copy`, `Borrow { mutable }`, and `LoadNoCopy` wrapper
    nodes. The `TransferVerdict` becomes a field of `CheckedOp::Transfer`
    (plan C2d).
  - Deletes `BorrowShared`, `BorrowMutable`, `CopyPlaceValue`,
    `CompileTimeLoad`, `ImplicitlyCopyConsumingReceiver`, `Transfer`, and
    `ExplicitDestroy`.
  - Sites:
    - `entry.rs`'s borrow arm and `loads_compile_time_result`;
    - `facts.rs` (`borrow_mutability`, `transfer_verdict`,
      `destroyed_receiver`, `implicitly_copies_consuming_receiver`);
    - `calls.rs` (10);
    - the checker's `reference_value_use` (11), `copy_place_value_use`
      (8), and `compile_time_load` writes.
  - Done when the seven variants are gone, and `emit-mir` of
    `chained_comparison_operand_copy.mojo`,
    `augmented_store_copies_nothing.mojo`, and the transfer fixtures is
    unchanged.
  - Depends on R2709, which builds the wrapping mechanism.
  - Model: Opus, Not Planned.

- [ ] **R2713 How an argument or a result passes is six flags, not the
  op's form**

  Whether a read argument passes by value or by address, a `mut` argument
  keeps its place, a `deinit` receiver is consumed by address, and a
  result returns through a slot are the flags `RetainCallPlace`,
  `BorrowReadArgument`, `RegisterPassableRead`, `RegisterPassableConsume`,
  `RegisterPassableResult`, and `IndirectResult`. Upstream decides each
  one by the value category it emits, and by a `ByRefResult` argument.
  - The lever (plan C2e):
    - an argument becomes R2712's `Borrow` node with a by-value or
      by-address field;
    - a consumed receiver becomes a `Consume { by_address }` wrapper;
    - the result-producing ops gain a `result: Direct | Slot` field.
  - Deletes the six variants.
  - Sites:
    - `facts.rs` (`register_passable_read` with 10 call sites,
      `register_passable_consume`, `register_passable_result`,
      `indirect_result` with 10, `unconverted_indirect_result`,
      `lends_to_view`, `binds_temporary`);
    - `call_results.rs`;
    - the `indirect_result` op filter in `node_adjustments`;
    - the checker's `borrowed_read_call_place` (11) and `call_place_use`
      writes.
  - Done when the six variants are gone, and `emit-mir` of the
    memory-only `read`/`mut` argument fixtures and the raising-call
    fixtures is unchanged.
  - Depends on R2712, whose `Borrow` node the arguments become.
  - Model: Opus, Not Planned.

- [ ] **R2714 A reference result read as a value is an adjustment, not a
  read op**

  A call returning a reference that is read through is marked
  `ReferenceResult`, and MIR's 26 `reference_result` call sites decide
  where to emit the `ReadRef`. Upstream emits the read explicitly on the
  reference.
  - The lever: a `ReadReference` wrapper over the call node, and a
    `FieldRef(step)` op for `reflect[T].field_ref[i](s)` (plan C2f).
  - Deletes `ReferenceResult` and `ReflectedField`.
  - Sites:
    - `reference_result`'s call sites (`calls.rs`, `mir.rs`, `facts.rs`,
      `lower_expr/{calls,entry,expr_access,expr_call}.rs`,
      `lower_stmt.rs`);
    - `entry.rs`'s `reference_result_value`;
    - `reflected_field`;
    - the checker's 16 `ReferenceResult` builders.
  - Done when both variants are gone, and `emit-mir` of the `ref`-returning
    accessor fixtures and a sample of the `reflect[` fixtures is unchanged.
  - Depends on R2709, which builds the wrapping mechanism.
  - Model: Opus, Not Planned.

- [ ] **R2715 Pointer and uninitialized-storage operations are
  adjustments on rewritten method calls**

  The checker rewrites `__get_address_as_owned_value(p)` into a spelled
  `unsafe_take_pointee` method call carrying `PointerStorageTake`
  (`checker/operators.rs:1279`), and records the other pointee and
  storage operations the same way. Upstream's parser emits the address
  builtins as builtin nodes, and the storage marks are `__mlir_op` ops.
  - The lever: an `Address(AddressOp, operands)` op that replaces the
    syntax op, through R2717's mechanism (plan C2g).
  - Deletes `PointerToPlace`, `LitRefPlace`, `PointerStorageTake`,
    `PointerStorageDestroy`, `UninitStorageMake`, `UninitStorageWrite`,
    `UninitStorageTake`, `UninitStorageDestroy`, `PointerWrite`,
    `MarkInitialized`, and `MarkDestroyed`.
  - Sites:
    - `checker/operators.rs` (7), `method_calls/mlir_op.rs` (4), and
      `method_calls/builtin_types.rs` (3);
    - `mir/lower_expr/expr_method.rs` (7) and `expr_call.rs`;
    - `hir.rs:2137`;
    - `facts.rs` (`litref_place_operand`, the
      `aggregate_borrows_unmaterialized` arm).
  - Done when the eleven variants are gone, and `emit-mir` of
    `variant_payload_moved_in.mojo` and the `MaybeUninit`/`UnsafePointer`
    fixtures is unchanged.
  - Depends on R2717, which builds the replacing mechanism, and R2711,
    which removes `PointerToPlace`'s owner.
  - Model: Opus, Not Planned.

- [ ] **R2716 Variant operations are adjustments on method calls**

  `Variant`'s tag read, `isa`, projection, set, take, replace, and
  construction are method calls carrying one of eight `Variant*`
  adjustments. Upstream's are `pop.variant.*` ops.
  - The lever: a `Variant(VariantOp, operands)` op with its alternatives
    and index, replacing the call op through R2717's mechanism (plan C2h).
  - Not here: moving `Variant` out of `TyKind` into the library, which is
    planned with Redesign G.
  - Deletes `ConstructVariant`, `ConstructVariantInitWith`, `VariantTag`,
    `VariantIs`, `VariantProject`, `VariantSet`, `VariantTake`, and
    `VariantReplace`.
  - Sites:
    - `checker/inference.rs` (12);
    - `mir/lower_expr/expr_call.rs` (16);
    - `lower_stmt.rs`'s `variant_projection_index` (6);
    - `hir.rs:642`.
  - Done when the eight variants are gone, and `emit-mir` of the 14
    `Variant[` fixtures is unchanged.
  - Depends on R2717, which builds the replacing mechanism.
  - Model: Opus, Not Planned.

- [ ] **R2717 A builtin MLIR op is an adjustment on the call that spells
  it**

  `__mlir_op.X(…)`, `llvm_intrinsic`, and the `kgen`/`pop` builtins check
  as calls carrying one of 16 adjustments (`MlirOp`, `PopArrayGet`, …),
  where upstream emits the op itself.
  - The lever: the replacing mechanism of the plan (C2i). The check
    records `NodeFacts::operation`, the op it decided the occurrence is,
    and the seal installs it as the node's op with the syntax op's
    operands, as it already does for spelled constructions.
  - Adds `Mlir(MlirOpKind, operands)`.
  - Deletes `MlirOp`, `MlirPointerOp`, `MlirAtomicOp`, `LlvmIntrinsic`,
    `KgenStructExtract`, `KgenStructLoadIndirect`, `KgenSourceLoc`,
    `PopSimdShuffle`, `SimdShuffle`, `PopArrayRepeat`, `PopArrayGet`,
    `PopArrayReplace`, `PopArrayGep`, `DtypeConstant`, `SimdLength`, and
    `ParamListAddress`.
  - Sites:
    - `checker/method_calls/{mlir_op,pop_ops,pop_array_ops,llvm_intrinsic,pointer_ops,atomic_ops}.rs`
      (25);
    - `mir/lower_expr/mlir_op.rs` (16);
    - `expr_call.rs` (3);
    - `facts.rs` (`is_dtype_constant`, `simd_length`);
    - `checker/indexing.rs`.
  - Done when the sixteen variants are gone, and `emit-mir` of a sample
    of the 41 `__mlir_op` fixtures and the SIMD shuffle fixtures is
    unchanged.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2718 A call's selected callee and application are adjustments
  beside its op**

  A call's resolved callable, selected contract, instantiated arguments,
  method parameter declarations, callable contract, conventions, capture
  accesses, and error conversion are eight adjustments beside the
  `Call`/`MethodCall`/`Invoke` op. Upstream's `kgen.call @callee<…>`
  carries them as the op's own attributes.
  - The lever: a `callee: CheckedCallee` field on the three call ops,
    which the seal sets from the call's facts (plan C2j).
  - Deletes `ResolveCallable`, `SelectedCall`, `InstantiatedArguments`,
    `ParameterizedMethodCall`, `InstantiatedCallableContract`,
    `CallConventions`, `CallableCaptureAccesses`, and `RaiseConversion`.
  - Sites:
    - `facts.rs` accessors and their call sites: `instantiated_args` (15),
      `call_capture_accesses` (12), `receiver_convention` and
      `argument_binding` (11), `raise_conversion` (13),
      `resolved_callable`, `instantiated_callable_contract`, and
      `call_contract`;
    - `node_adjustments`;
    - `checked/encoding.rs`.
  - The checker's `overload_target`, `selected_call`,
    `generic_instantiation`, and `method_instantiation` writes stay
    facts. Only the seal changes.
  - Done when the eight variants are gone, and `emit-mir` of the
    call-application fixtures (`docs/call-application-plan.md`) and the
    raising-call fixtures is unchanged.
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2719 A call's loans are adjustments, not part of its callee
  record**

  The arguments a view construction borrows, a view result's interior
  tags, an interior reference, and the interiors a call invalidates are
  `BorrowRefArguments`, `BorrowViewResult`, `InteriorReference`, and
  `InvalidateInteriors`.
  - The lever: fields of R2718's `CheckedCallee` (plan C2k).
  - Deletes the four variants.
  - Sites:
    - `facts.rs` (`call_anchors_arguments` with 11 call sites,
      `borrows_view_result`, `reference_places`, `interior_references`,
      `interior_invalidations`, `aggregate_borrows_unmaterialized`,
      `construction_origin_loans`);
    - the checker's `interior_reference` (6) and `interior_invalidations`
      (10) writes, and its 7 `BorrowViewResult` builders.
  - Done when the four variants are gone, and `emit-mir` of
    `assign_interior_view_to_other_local.mojo` and the interior
    invalidation fixtures is unchanged.
  - Depends on R2718, whose record the loans join, and R2711, which
    removes their owner fields.
  - Model: Opus, Not Planned.

- [ ] **R2720 A rewritten operator or receiver call is an adjustment on
  the syntax op**

  `T.method(x, …)`, a reflected operator (`1 + m`), a chained comparison,
  a call through a callable field, and a call on a subscripted element
  keep their syntax op, and carry the rewrite the check chose as an
  adjustment.
  - The lever: the rewritten op replaces the syntax op through R2717's
    mechanism (plan C2l):
    - a `MethodCall` on the first argument;
    - the swapped dunder call;
    - a `Compare` chain;
    - an indirect call over the field or element read.
  - Deletes `ReceiverFromFirstArgument`, `ReflectedOperator`,
    `CompareLinks`, `FieldInvocation`, and `ElementInvocation`.
  - Sites:
    - `facts.rs` (`compare_links`, `element_invocation`);
    - `mir/lower_expr/ctrl.rs`, `expr_call.rs`, and `expr_method.rs`;
    - `checker/method_calls/{type_receivers,statics}.rs`.
  - Done when the five variants are gone, and `emit-mir` of
    `bound_operator_requirement_call.mojo`,
    `chained_comparison_operand_copy.mojo`, and the stored-closure field
    fixtures is unchanged.
  - Depends on R2717, which builds the replacing mechanism, and R2718,
    whose callee record the rewritten calls carry.
  - Model: Opus, Not Planned.

- [ ] **R2721 Augmented stores, tuple unpacking, and `for` protocols are
  adjustments on their statements**

  `x[i] += v`, `counter += 2`, `a, b = t`, and a `for` loop carry their
  getter and setter pair, `__iadd__` call, per-element accessors, or
  iteration protocol as `AugmentedSubscript`, `SubscriptWriteBack`,
  `AugmentedInPlace`, `TupleUnpack`, and `Iterate`.
  - The lever: each becomes the statement or expression op's own fields
    (plan C2m).
  - Deletes the five variants.
  - Sites:
    - `lower_stmt.rs` (`augmented_subscript`, `augmented_in_place_contract`,
      `tuple_unpack_plan`);
    - `subscript_write_back` (`calls.rs`, `write_back.rs`);
    - `hir.rs:1855`;
    - `checker/statements.rs`.
  - Done when the five variants are gone, and `emit-mir` of a sample of
    the `] +=` fixtures, `tuple_unpack_call.mojo`, and
    `unpack_assign_call_over_viewed_local.mojo` is unchanged.
  - Depends on R2718, whose callee record the call pairs carry.
  - Model: Opus, Not Planned.

- [ ] **R2722 A display or type construction is an adjustment naming
  the construction**

  A collection or array display, a spelled construction, and a
  type-parameter, pack-element, or reflected-type construction carry one
  of six adjustments that point lowering at the construction. Upstream
  emits a display as its constructor's call.
  - The lever: the construction's call op replaces the sugar's op. The
    seal already substitutes spelled constructions (`emitted.rs`,
    `substituted`) (plan C2n).
  - Deletes `SpelledConstruction`, `ConstructCollection`,
    `ConstructArrayLiteral`, `ConstructTypeParam`, `ConstructPackElement`,
    and `ConstructType`.
  - Sites:
    - `checker/inference.rs` (5), `emit.rs` (3), `call_inference.rs`,
      `initializer_list.rs`, and `builtins.rs`;
    - `emitted/seal.rs`;
    - `mir/lower_expr/expr_call.rs` (5), `ctrl.rs` (3), and
      `expr_method.rs`.
  - Done when the six variants are gone, and `emit-mir` of the list,
    dict, and set display fixtures and the `field_types()` construction
    fixtures is unchanged.
  - Depends on R2717, which builds the replacing mechanism, and R2711,
    which removes the displays' owner fields.
  - Model: Opus, Not Planned.

- [ ] **R2723 Compile-time tests and constants are adjustments, and
  `SemanticAdjustment` still exists**

  A parameter constant, a compile-time `if` or assertion's value, a
  `comptime for` range, a lifted display or application, and an instance
  assertion are the last seven adjustments. Upstream's are
  `hlcf.comptime.if`, `kgen.param.assert`, and parameter-constant ops.
  - The lever (plan C2o):
    - a `ParamConstant` op;
    - compile-time value fields on `IfExpr` and the `if`/`for`/`assert`
      statement ops;
    - a `ParamAssert` op.
  - Deletes `ParamValue`, `ComptimeConditional`, `ComptimeCondition`,
    `ComptimeIteration`, `ComptimeDisplay`, `ComptimeApplication`, and
    `InstanceAssertion`.
  - Then deletes `SemanticAdjustment`, `CheckedExpr::adjustments` and its
    encoding attribute, `NodeFacts::adjustment`, and `node_adjustments`.
  - Sites:
    - `checker/comptime_validation.rs` (10);
    - `mir.rs` (7);
    - `checked/closure_uses.rs` (5);
    - `checked.rs` (17);
    - the checker's 20 `ParamValue` builders.
  - Planned because Redesign D decides whether the lifted applications
    stay as lifted functions.
  - Depends on R2709, R2710, R2711, R2712, R2713, R2714, R2715, R2716,
    R2717, R2718, R2719, R2720, R2721, and R2722, which delete every
    other variant. Also on R1422, which deletes `SliceDescriptors`.
  - Model: Opus, Planned.

- [ ] **R2396 Pre-check auto-parameterization reads an origin binder by
  its `Origin` spelling, so the parser keeps its `Origin[mut=…]` special
  case**

  `auto_parameterize` runs on AST before the check and recognizes an origin
  binder by `TypeParam::is_erased_origin_param` (`bounds == ["Origin"]`),
  where upstream's `addImplicitTypeParams` runs on the resolved type.
  - It skips a bare `Origin` binder and passes `_` for a struct's
    `Origin`-spelled slot only where a partial alias leaves it a hole
    (R2441), while an alias-typed one (`[o: O]` over
    `comptime O = Origin`) gains upstream's implicit `mut` and
    `_mlir_origin` binders, so the two spellings differ before the check.
  - Once it goes, the parser drops its `Origin[mut=…]` special case
    (`parser/types.rs`) and `TypeParam::origin_mutability`, taking
    `TypeParam::{is_erased_origin_param, is_origin_mutability_binder}`
    with it, and `TypeParam::annotation` collapses to `value_type`.
  - The field's structural walkers go with it: `module.rs`'s
    `rewrite_type_param`, `ast.rs`, `visit.rs` (two), `comptime/rewrite.rs`,
    and `checker/constraints.rs`.
  - `InstalledInterfaces::struct_parameters` hands a package struct's
    `StructInfo::source_params` to `auto_parameterize` for the same reason;
    once this and R1649 land, nothing reads that field, and it goes.
  - Because a bare `o: Origin` binder declares no `mut` binder, a body
    cannot read its mutability: `Pointer(to=x).mut` in `def b[o:
    Origin](ref[o] x: Int)`, called on a `var` and from a read-only
    caller, prints `False` twice, where the pin prints `True False`.
  - Probe: `var g = b` for that `b` is accepted, where the pin rejects it
    as a parametric function naming its binder `mut`.
  - Probe: `return o.mut` in `def by[o: Origin](ref[o] x: S) -> Bool`,
    and in a method `peek[o: Origin](ref[o] self) -> Bool`, stops at
    elaboration ("keeps the parameter constant `_`"), where the pin prints
    `True` for a place and `False` for a temporary. The read names the
    binder's `_` placeholder `mut`, which no call binds.
  - With every origin binder declaring its `mut`, a pointer's `mut`
    argument is that binder's read. The reserved `$origin_mut` reference
    (`Mutability::mut_argument`, `origin.rs`) and
    `OriginBindings::undecided_mut_binders` (`checker/origins/subst.rs`),
    which leaves a pointer's origin binder unbound when nothing decides
    its `mut`, then go.
  - Depends on R2371, R2376, R570.
  - Model: Fable, Not Planned.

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
    Pliron's `Field` arm already prefers (`lower/places.rs`).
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
  pointer slot now reads as the pointer in the VM and the verifier
  (`Value::PlacePointer`, `make_ref_target`), but places past a split
  pointer slot still misbehave.
  - Probe: `assets/ok/condition_truthiness_reads_in_place.mojo` fails "vm:
    cannot project Field("v") through a heap pointer": the `MakeRef` heap
    path (`vm/exec.rs`) admits only `Deref`/`Index` steps past a
    `Value::Pointer` root.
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
    `Flatten::address_subscript_argument` addresses a slice literal.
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

- [ ] **R1422 A slice literal is not an expression node**

  Mojito's parser spreads a slice literal over `ExprKind::Slice`,
  `SubscriptArg::Slice`, and `SubscriptArg::KeywordSlice`, where upstream's
  `SliceLiteralNode` is one expression, an operand of its subscript, that
  becomes `T(lower, upper, stride, __slice_literal__=None)` once its
  parameter type is known (`SliceLiteralNode::emitIR`).
  - So the checker stands a literal in with a checker-only `ExprKind::None`
    argument keyed by a derived syntax id, and keeps its operands in a side
    table (`Checker::slice_literals`, `synthetic_slice_descriptor`).
  - MIR rebuilds the constructor call from the recorded
    `CheckedSliceLiteral` (`slice_literal_argument`), where upstream's call
    is an ordinary checked node.
  - The lever: one `ExprKind::SliceLiteral { lower, upper, step }` operand,
    checked against its expected type as an initializer, so the subscript
    forms keep plain `Index` and keyword arguments.
  - The side table's names (`SliceDescriptors`, `subscript_descriptor`,
    `synthetic_slice_descriptor`) still say "descriptor", from before
    `Slice` was a library struct; they go with it.
  - `CheckedSliceLiteral::indirect_result` goes with it too: the literal's
    node then records its own `IndirectResult`.
  - Probe: the rebuilt constructor's `Optional` operands carry no
    checked node, so `xs[::2]` keeps each `Optional.__init__` result in a
    register a `drop.reg` destroys, where upstream reads it in a
    `__call_result_tmp__` (`assets/ok/slice.mojo`,
    `list_strided_slice_normalizes.mojo`).
  - Depends on R1514, which makes every bracket an index of expressions.
  - Model: Fable, Not Planned.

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

- [ ] **R2077 The VM and Pliron keep a compiler `len` callee beside the
  library `len`**

  The VM dispatch and Pliron's `lower_len_builtin` still answer a bare
  `len` callee over strings, tuple storage, `SIMD`, and CTFE's
  compile-time lists, where upstream has only the library overloads.
  - Every compile-time pack `len` is now the library application (R1284),
    so the callee's remaining producers are the checker's `infer_len` for
    a program linked without the prelude (`checker/builtins.rs`) and
    CTFE's `Value::ComptimeList` operand (`vm/dispatch.rs`).
  - Pliron's `__len__` of a `Tuple`/`RuntimePack` register
    (`lower/methods.rs`) reuses the same builtin lowering.
  - Done when `len` leaves `BUILTIN_CALLEES` (`mojito-vm/src/builtins.rs`)
    and both lowerings are deleted.
  - Probe: `rg '"len"' crates/mojito-vm crates/mojito-pliron` lists the
    arms to delete.
  - Found while landing R1284 (2026-11-09).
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

- [ ] **R2197 An owned heterogeneous collector is the tuple of its
  elements' values, where upstream's is an owned `VariadicPack` of their
  references**

  `var *args: *Ts` binds `TyKind::VariadicPack(*Ts)` in its body, which
  `native::mono::substitute_ty` rewrites to the `Tuple` of the bound
  elements, and the call builds a `tuple.make` of the moved values, where
  the pin types it `VariadicPack[..., is_owned=True, *Ts]` over slots the
  call moves each argument into.
  - Lever: `variadic_collector_type`'s owned arms return
    `bound_variadic_pack_type(.., true)` and `variadic_pack_type(.., true)`.
    `build_collector`'s owned branch (`call_defaults.rs`) builds through
    `build_variadic_pack` with every element a `ListElement::Value` slot
    it marks destroyed, as an owned `VariadicList` does.
  - `Tuple.__init__(var *args)` must take upstream's body in the same
    change, since `__RuntimeTuple(*args^)` no longer packages: mark
    `self.storage` initialized, `def init_elt[idx: Int](var elt:
    Self.Ts[idx]) {mut self}` writing `Pointer(to=self[idx])
    .unsafe_write(elt^)`, then `args^.consume_elements(init_elt)`.
  - A forwarded owned pack whose callee's element trait differs
    (`Tuple(*args^)` from `*Ts: Movable & Deinitable` into `*Ts:
    Movable`) fails verification after inlining ("binding of
    VariadicPack[Movable & Deinitable, ...] to a slot of type
    VariadicPack[Movable, ...]"). Convert it at the call: in
    `build_collector`'s spread case, bind the moved pack to a slot, load its
    `_value`, mark the slot destroyed, and `struct.create` the callee's
    type. The moved register is untyped there; take its type from the
    `var.use`'s slot.
  - With that conversion, the 60 fixtures that build or forward an owned
    pack or construct a `Tuple` kept their output on the VM. The
    upstream-shaped `Tuple.__init__`'s `Pointer(to=self[idx])` writes
    store each element, pointers included, on both backends.
  - `VariadicPack.__deinit__` then destroys the elements last to first.
  - Probe: `owned_pack_destroyed_in_reverse.mojo`,
    `pack_constructor_spread_served.mojo`, `pack_struct_getitem.mojo`,
    `tuple_one_element.mojo`, and `tuple_move_runs_element_moves.mojo`
    keep their output on both backends.
  - Probe: `var t = (M(20), 3)` and `Tuple(k^, 3)` print one `move` per
    element, as the pin does.
  - Probe: `get_loaded_kgen_pack()` on an owned pack (`def f[*Ts:
    Movable](var *args: *Ts)`) runs, as the pin's does: it is the owned
    `VariadicPack`'s declared member, which the tuple stand-in lacks.
  - Probe: once a pack's drop runs `__deinit__`, an empty pack must still
    inline it: `scaled[2]()` over `def scaled[n: Int, *Us: Writable &
    Movable](var *extra: *Us)` and `take()` print as the pin.
  - Side probe: the pin destroys the pack in `take(n^)` over `def
    take[*Ts: Writable & Movable](var *a: *Ts): print("in take", a[0])`
    before the print (`del 10`, `in take M10`); Mojito prints the
    reverse.
  - Probe: `def held[*Ts: Writable & Movable](var *args: *Ts): ref r =
    args[0]; print("before"); print(r)` over two moved `Noisy` prints
    `before`, `Noisy(1)`, `del 2`, `del 1` here; the pin ends `args` at
    the subscript and prints `del 2`, `del 1`, `before`, `Noisy(1)`. The
    owned arms must pass `OriginParamId::pack_binder()` to the pack type,
    so `r` names the pack origin rather than `args`.
  - Absorbs R2025, the `Tuple.__init__` body, which cannot land apart
    from the flip.
  - Split from R1927 (2026-11-14), which landed the closure witness's
    owned-argument forwarding and the instance symbol's erasure of
    origins inside a value argument.
  - Depends on R2196.
  - Model: Fable, Not Planned.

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
  - Audit the remaining owned-collector cases of `TyKind::VariadicPack`
    (checker indexing and iteration, `mir/facts.rs`'s `VariadicStorage`,
    `mono/spread.rs`, `mono/infer.rs`). If `VariadicStorage` loses its last
    producer, remove it and bump the MIR text version.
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

- [ ] **R2495 `Pointer.unsafe_free` is a checker rule, where upstream
  declares a custom-self method**

  Upstream declares `unsafe_free(self: MutPointer[Self.T, ...])` under
  `@__allow_legacy_custom_self_type`, calling `_free(self)`; the checker's
  `"free" | "unsafe_free"` arm of `infer_pointer_method` answers it instead.
  - The rule rejects an origin-bearing pointer ("does not own an
    allocation"), where the pin accepts any mutable pointer.
  - Declare it verbatim, drop it from `POINTER_RULE_MEMBERS`, and delete
    the arm once R2444 has withdrawn `free`.
  - Probe: `var x = 1; Pointer(to=x).unsafe_free()` is rejected by the
    rule and compiles at the pin.
  - Found while landing R2468 (2026-11-22).
  - Depends on R2444 and R2727 (Redesign G's slice, which closes this
    entry).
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
  `self: Span[Scalar[dtype], _]`), none of them bundled.
  - Among them: `__contains__`, `copy_from`, `__eq__`/`__ne__`,
    `unsafe_swap_elements`, `swap_elements`, `reverse`, `apply`, `count`,
    `_binary_search_index`, `unsafe_deinit_elements`,
    `unsafe_deinit_elements_with`, and `unsafe_assume_init`.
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

- [ ] **R2371 A binder typed by an `Origin` with an unbound `_mlir_origin`
  declares no implicit `_mlir_origin` binder**

  `reflect[type_of(S[origin_of(x)]())].name()` over `struct S[o:
  ImmOrigin]` prints `S[{}]`, where the pin prints `S[{}, {}]`: upstream
  auto-parameterizes the binder's infer-only `_mlir_origin` into an
  implicit binder ahead of `o`.
  - With a bare `o: Origin`, both `mut` and `_mlir_origin` are
    auto-parameterized, so the pin prints `S[True, {}, {}]`.
  - `ParamDecl::place_origins_with` and the pre-check `auto_parameterize`
    (R2396) are where the implicit binder enters.
  - Landing it unblocks R2396, which retires the pre-check origin
    spelling.
  - Probe: `U[origin_of(x), Int]` over `struct U[o: ImmOrigin, T:
    AnyType]` prints `U[{}, SIMD[DType.int, 1]]`; the pin prints `U[{},
    {}, SIMD[DType.int, 1]]`.
  - It is R1680's second `{}` beside an origin.
  - Probe: `def f[m: Bool, o: Origin[mut=m]]` (`m` not infer-only) is
    accepted, where the pin rejects it ("inferred parameter of type
    'LITOrigin[m]' cannot depend on non-inferred parameter 'm'"): the
    implicit `_mlir_origin` binder is upstream's reason.
  - Probe: `def __init__(v: P[_]) -> P[mut=False, _mlir_origin=
    v._mlir_origin, n=v.n + 1]` over `struct P[mut: Bool, _mlir_origin:
    _lit_origin_type_of_mut[mut], //, n: Int]`: `P[_]` declares no own
    `_mlir_origin` binder, so the result's origin is unbound and
    `print(d.mut)` is "'mut' is not a compile-time constant here".
  - Found while planning R2369 (2026-11-19).
  - Depends on R2370.
  - Model: Fable, Not Planned.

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
  - Do the same here: substitute `$origin_mut` values from the bound
    origin's `static_mutability` (a symbolic cast's `m`) in the same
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
  - Probe: `EXTERNAL_CALL_PARAMS` (`checker/ffi_calls.rs`).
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

- [ ] **R2652 The MIR types a declared `ref[o]` handle over the synthetic
  reference binder, not `o`'s `mut=` binder**

  The checked types of a `ref[o]` parameter or receiver read `o`'s own
  `mut=` binder, but the MIR lends the handle register
  `Mutability::Param(OriginParamId::reference_binder(slot))`. The inliner
  binds the two from different facts.
  - Probe: `Pointer(to=self.get()).unsafe_origin_cast[origin_of(self)]()[]`
    returned at `ref[self] Int` from `def whole[m: Bool, //, o:
    Origin[mut=m]](ref[o] self)`, over `def get(ref self) -> ref[self.x]
    Int`, then `r = 9` through `ref r = w.whole()`. It fails verification
    after `inline-parametric`: "MIR function 'W.whole': MakeRef destination
    recovers permission unavailable through its source capability". The
    pin prints `9`, and so does Mojito with `MOJITO_PRE_ELABORATION=0` or a
    bare `ref self` on `whole`.
  - In that MIR, `whole`'s receiver register is `mutability_param(65536)`,
    and the reference `get` returns from it is `mutability_param(1)`.
  - `ParameterKinds::of` (`mir/call_addresses.rs`) and `lower_fn`'s
    `inferred` vector (`mir.rs`) mark every `ArgConvention::Ref` parameter
    inferred, a declared `ref[o]` included.
  - Sites: `inferred_reference_parameters` and `reference_binders`
    (`mir.rs`, `mir/nested.rs`), `place_handle_ty` (`mir/calls.rs`),
    `ParameterKinds::inferred` and `place_mutability`
    (`mir/call_addresses.rs`), and `argument_mutabilities`
    (`analysis/inline_parametric.rs`).
  - Lever: a declared clause's handle lends `Param` of its origin's
    `mut=` binder, read from the checked declaration. Only a bare `ref`
    keeps the synthetic id, until R2516 removes it.
  - R2516 makes every bare `ref` a declared one. A prototype of it failed
    `pointer_to_reference_call` and `pack_element_rebind` here.
  - Test: `tests/compiler_test.rs`'s `returned("T.at")` assertions pin
    `reference_binder(0)`. So does
    `tests/mir_passes/automatic-inline/ref_result_pointer_binder_inlined`,
    which spells `mutability_param(65537)`.
  - Found while planning R2516 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2516 A bare `ref` parameter declares no implicit `x_is_mut` and
  origin binders**

  Upstream's `ref x: T`, `ref[_] x: T`, and `ref self` declare an
  infer-only `x_is_mut` and an origin over it, which the clause names.
  Mojito instead gives the handle `Mutability::Param` over a synthetic id
  (`OriginParamId::reference_binder`), which no declared list holds, so
  no body reads it and no instance binds it.
  - Probe: `Pointer(to=self).mut` in a `ref self` method and
    `Pointer(to=x).mut` in `def r(ref x: Int)`, called on a `var` and
    from a read-only caller, print `False` four times, where the pin
    prints `True True False False`.
  - Probe: the same over `def a(ref[_] x: Int)`, whose handle is even
    `Immutable` today, since `clause_origins` counts `_` as an origin.
  - Probe: `Cursor(Pointer(to=self.x))` in a `ref self` method, and
    `Cursor(Pointer(to=x))` in `def r(ref x: Int)`, over `struct
    Cursor[mut: Bool, //, o: Origin[mut=mut]]`, record `ct_bool(false)`
    in the call's `mut` slot. Printing `Self.mut` gives `False` four
    times, where the pin prints `True True False False`.
  - Probe: `var f = r` for that `r` (and for `a`) is accepted, where the
    pin rejects it with "parameter 'x_is_mut' … is not bound".
  - Lever: `auto_parameterize` (`mojito-comptime`) appends the pair
    (`$x_is_mut: Bool`, `$x_is_origin: Origin[mut=$x_is_mut]`, both
    infer-only) after the declaration's own infer-only binders, per
    argument in argument order beside its `Pointer[_, _]` binders, as
    upstream's `addImplicitTypeParams` does. The clause names the origin,
    replacing a `_` and keeping an address-space operand.
  - The binders display as the pin names them (`x_is_mut`,
    `self_is_mut`), and the hard-coded `self_is_mut` rejection in
    `method_calls/type_receivers.rs` goes.
  - Leave the pair out of the overload rank (`method_calls/selection.rs`
    and the free-call `overload_rank` callers). Counted, it made
    `xs.__iter__()` on a place prefer `__iter__(var self)`, which stops
    the library packaging. R2518 gives the pair its pin rank.
  - `register_reference_binder`'s inferred half and
    `reference_parameter_mutabilities` then go, and so do
    `OriginParamId::reference_binder` and its MIR readers, which R2652
    leaves serving bare `ref` alone.
  - The hand-written MIR cases under `tests/mir_passes` and
    `tests/snapshots` are inputs the desugaring never reaches, so they do
    not change.
  - A function type's `def(ref x: T)` is out of scope: it keeps
    `SigOrigin::Infer` and `SigMutability::Infer`.
  - Plan: `R2516-a-bare-ref-parameter-declares-no-plan.md` (repo root,
    untracked), with a prototype's site list.
  - The prototype sent every bare `ref` down the declared `ref[o]` path,
    whose open bugs then stopped the library packaging (R2650, R2651) and
    failed 50 of a 387-fixture `assets/ok` sample (R2517, R1300, R2652).
    R2515 is the same path through an implicit conversion.
  - Probe: a view a `ref self` method constructs (`List.__iter__`'s
    `_ListIter`, `Array.__iter__`'s `_ArrayIter`, `Dict.items`'s
    `_DictEntryIter`, `String.as_bytes`'s `Span`,
    `StaticTuple._unsafe_ref`'s `Pointer`, `String.__getitem__`'s and
    `String.__iter__`'s `StringSpan`, and the `View`, `Pane`, `Cursor`,
    `Counted`, `Offset`, and `EntryIter` constructors of `assets/ok`)
    records `$origin_mut` of `OriginParamId::reference_binder(0)` in its
    `mut=` slot (`emit-mir`: `ct_deferred(binder { owner: "$origin_mut",
    slot: 65536 })`), an id no declared list holds, so the elaborator
    binds nothing for it and the instance erases the slot
    (`unify::owner_argument`). A body such a method inlines into carries
    the slot in its register types too: `$comptime$main$c2` of
    `assets/ok/comptime_struct_value_field_arguments.mojo` types its
    `_DictEntryIter.__iter__` receiver over it where the body's result
    spells `false`. Declaring `self_is_mut` closes both from the caller's
    instance, as `inline_parametric`'s `argument_mutabilities` binds it
    at a caller today (found while landing R2628, 2026-11-27).
  - Found while landing R2375 (2026-11-21).
  - Depends on R2650, R2651, R2517, R1300, R2652, R2515.
  - Model: Fable, Planned.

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

- [ ] **R2654 `Mutability::RECEIVER` stands for the receiver's mutability
  as `OriginParamId(0)`, the id a struct's first origin binder also takes**

  A pointer over `origin_of(self)` whose `mut` no producer filled reads
  `Param(OriginParamId(0))`, which a struct declaring an origin binder at
  index 0 reads as its own binder's `mut`.
  - The readers: `bound_origin_mutability` (`generics.rs`),
    `pointer_origin_arg` (`type_resolution.rs`, two arms),
    `inferred_mut_argument` (`origins/subst.rs`), and
    `settle_symbolic_cast_pointers` and `canonical_pointer_application`
    (`mojito-types/src/types.rs`).
  - Lever: the checker readers read `argument_mutability("self")`
    (`scopes.rs`), the receiver's convention in a signature and its
    owner's in a body, as R2517 made `decided_origin_mutability` read it.
    The two `mojito-types` canonicalizations then drop the fallback,
    since every producer fills the pointer's `mut`, and the constant
    goes.
  - `inferred_mut_argument` still collapses a place's `Param` mutability
    to `Immutable` when the origin names no binder and the mutability is
    no bare `ref` argument's (a declared `ref[o]` argument's place).
    Check it against the same rule.
  - Found while landing R2517 (2026-11-27).
  - Depends on nothing.
  - Model: Opus, Planned.

- [ ] **R2659 A spelled origin argument counts as supplied to a
  construction whatever it resolved to**

  `S[other.T, other.origin]()` checks while `other.origin` is still `_`,
  because `constructed_type`'s `origin_bound`
  (`checker/origins/construct.rs`) counts any spelled origin argument as
  supplied. Upstream fails to infer the parent struct's parameter.
  - Lever: reject a spelled origin that resolved to `Origin::Unbound`,
    with the existing "failed to infer parameter … of parent struct"
    error.
  - The rule holds across every construction: find its sites with
    `scripts/smoke --suites` after the edit, and fix or file them as one
    list.
  - Probe: `assets/ok/struct_parameter_reads_through_value.mojo`'s
    `freeze` construction should then record binder reads, not `_`.
  - Found while planning R2376 (2026-11-27).
  - Depends on R2376 (until it lands, `other.origin` is `_` for every
    bare struct-typed parameter).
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
  - A binding of an application, or of a field chain of one, already has no slot: `Checker::local_comptime_application` makes each read a `ParamValue`, and `CheckedStmtOp::Comptime::denotes` tells MIR.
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
    `os/path/path.mojo` call `max` without an import, so they reach the
    checker's builtin `min`/`max` rule (`Checker::infer_min_max`), the VM's
    `builtin_min_max`, and Pliron's `lower_min_max_builtin`, where every
    other module calls `std.math`'s library overloads. `simd.mojo` imports
    `max` and `min` from `std.math` for `clamp`, and
    `builtin/format_int.mojo` imports `abs` and `max`.
  - Probe: `simd.mojo` imports `Optional` and `StaticString`, and
    `builtin/format_int.mojo` and `builtin/_format_float.mojo` import
    `StaticString`, `StringSlice`, and `Span`, which upstream's read from
    the prelude: without them `std.simd`'s import of the two fails the
    package build ("not a compile-time Int constant: StaticString",
    "no overload matches" `write_string`).
  - Fix: bind the prelude's names in bootstrap modules too, then drop the
    six `range` imports, `simd.mojo`'s `max`/`min` import, and
    `format_int.mojo`'s `abs` and `max` imports, and delete the `min`/`max` and `abs`
    rules (`Checker::infer_min_max`, `infer_abs`), their
    `call_inference.rs` arms, the VM's `"min"`/`"max"`/`"abs"`
    `BUILTIN_CALLEES` entries and arms, and Pliron's
    `lower_min_max_builtin` and `lower_abs_builtin` with their `calls.rs`
    arms. `abs`'s elaborator rewrite (`mono/specializer.rs`) goes with it.
  - Found while landing R791 (2026-10-14).
  - `from std.math import max` in `builtin/builtin_slice.mojo` and
    `os/path/path.mojo` packages, so `std.math` links ahead of them.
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
  while Mojito formats it in Rust: the float arm of the VM's `Display for
  Value` and the native `mjrt_fmt_f64`.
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
    leaf, and delete the `_mojito_float_text` builtin with its checker,
    VM, and Pliron arms.
  - Its `float64` cache is `UInt128` tables, which need R2221's lane.
  - Probe: `Float64(-2.25).write_to(b)` into a writer that marks each
    `write_string` with `|` and wraps each `write` in `<`/`>` gives
    `|-2.25`, where the pin's Dragonbox writes
    `<|-><<|>|2><|.><<|>|2><<|>|5>`.
  - Depends on R65, R2221.
  - Model: Opus, Planned.

- [ ] **R2008 No builtin body of the bundled `struct DType` folds in the
  checker**

  Every `@always_inline("builtin")` body of `stdlib/std/builtin/dtype.mojo`
  stays unfolded in `fold_builtin_bodies` (`checker/builtin_fold.rs`), so a
  compile-time `DType` predicate leans on the hand-written
  `ParamContext::dtype_predicate` where upstream's
  `foldInlineBuiltinFunction` folds the declared body.
  - The unfolded bodies: `__init__`, `_from_ui8`, `_as_ui8`, `__eq__`,
    `__ne__`, both `_match` overloads, every `is_*`, and
    `_is_non_index_integral`.
  - Cause: `declared_fields` reads `var _mlir_value: Self._mlir_type`
    before the struct's own `comptime _mlir_type` registers, so
    `bind_struct_slots` and `constructed_fields` return `None` for every
    member. Register the parameterless type-valued `comptime` members a
    struct's field types read before bodies fold, as
    `register_builtin_result_members` does for `Self.X` results.
  - Check whether that registration also closes R2007 (the same
    `Self._mlir_type` read, at the initializer's parameter). If it does,
    restore upstream's spelling of the keyword `__init__` and delete R2007.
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
    contract's arguments by spelling (`value_argument_environment`, then
    `ParamBindings::from_named_values`), not by slot.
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
  instance per `n`, and so does `subscript_div_fwd[n]` over
  `Grid(5)[10 // n]`.
  - Since R1551 `n + 1` is `SIMD.__add__`'s inlined body, a region whose
    result is the argument, and since R1566 `10 // n` is
    `SIMD.__floordiv__`'s, with its asserts. The forward analysis
    (`mir::param_uses`) traces neither into the removed binder.
  - Upstream folds the `@always_inline("builtin")` dunder into the
    parameter expression `n + 1`, which forwards as any other, and never
    emits a parameter argument's operation, so `10 // n` at `n == 0` fails
    nothing.
  - `forwarded_parameters_leave_the_instance_key` in
    `tests/compiler_test.rs` expects two instances of each until this
    lands.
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
  - Port upstream's struct, with its conditional conformances and lifecycle
    bodies, once `__mlir_type` and `__mlir_op` accept the variant type and
    ops, and delete the intrinsic's checker arms.
  - Probe (from R1868): the bundled `Variant.set(init_with=)` stores the
    factory's result through `self._storage.set[T](init_with())` and
    `deinit_with` hands its handler `self._storage.unsafe_unwrap[T]()`,
    where upstream's `_DefaultVariantStorage` writes in place through
    `unsafe_ptr[T]().unsafe_write(init_with=)` and destroys through
    `unsafe_ptr[T]().unsafe_deinit_pointee_with(deinit_func)`.
  - Probe (from R754): a projection of the intrinsic storage by type
    (`self._storage[T]`, the `VariantProject` adjustment) keeps `T` as the
    `CheckedOp::Index` index node, where the bundled `Variant`'s
    `v[T]` now carries it as its accessor's attribute, as a call to the
    library struct's `__getitem_param__[T]` would.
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

- [ ] **R2622 `MaybeUninit`'s storage is the compiler-private
  `__UninitStorage[T]`, where upstream's is `_array: !pop.array<1, T>`
  reached through `unsafe_ptr()`**

  Upstream's `MaybeUninit` marks `self` initialized over an
  `!pop.array<1, T>` field and runs every method through `unsafe_ptr()`,
  `Pointer(to=self._array)` bitcast to `Pointer[T]`. The bundled one calls
  checker-builtin `__UninitStorage` methods instead.
  - The layout already matches: `__UninitStorage[T]` lays out as `T`
    (R2607).
  - Probe: a user struct spelling upstream's body (`comptime _mlir_type =
    __mlir_type[`!pop.array<1, `, Self.T, `>`]`, `__copy_ctor_is_trivial =
    IsTriviallyCopyable[Self.T]`) under `ImplicitlyCopyable where
    (IsTriviallyCopyable[T] and IsTriviallyMovable[T])` fails "field
    '_array' has type '!pop.array<1, T>', which is not ImplicitlyCopyable"
    (`struct_implicitly_copyable_conformance_ok`, `checker/traits.rs`).
  - A `!pop.array` element must be any `T`, a `String` or a type with a
    `__deinit__` included. Mojito admits only trivially register-passable
    elements today (R1676).
  - The VM must view `Pointer[!pop.array<1, T>]` as `Pointer[T]` without
    a byte round trip, so a payload with no byte form still works.
  - The three `assets/runtime_error/maybe_uninit_*_uninitialized.mojo`
    traps must keep their VM categories or change with their ledger rows.
  - Port `zeroed()` and `unsafe_ptr()` with it.
  - Found while landing R2607 (2026-11-26).
  - Depends on R1676.
  - Model: Opus, Not Planned.

- [ ] **R2623 The compiler keeps `__UninitStorage` machinery that only
  the bundled `MaybeUninit` reaches**

  Once `MaybeUninit` spells upstream's body, `__UninitStorage` and its
  machinery have no use left, and upstream has none of it.
  - That machinery is `Value::UninitStorage`, the `UninitStorage`,
    `UninitStorageTake`, and `UninitStorageDestroy` MIR operations,
    `Proj::UninitPayload`, the `SemanticAdjustment::UninitStorage*`
    records, and their checker, analysis, VM, and Pliron sites.
  - Delete them, and the `__UninitStorage` cases of the bundled-source
    predicates (`checker/overload_support.rs`).
  - Found while landing R2607 (2026-11-26).
  - Depends on R2622.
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
  - The lever is `stdlib/std/memory/alloc.mojo` (`Layout`, `alloc`,
    `_RawAlloc`) plus the VM's reservation check.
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

- [ ] **R1676 The `pop.array` ops reject a register-passable element whose
  copy or destruction runs code, where the pin copies its bits and never
  destroys an array's elements**

  `pop.array.repeat` of a `RegisterPassable` struct with a `copy=`
  initializer and a `__del__` is "outside the subset", where the pin runs it.
  - The pin's ops copy an element's bits, running no copy initializer, and
    a `!pop.array` never destroys its elements.
  - Probe: `repeat` of `R(7)` into `!pop.array<2, R>`, then `get` at index 1
    and `print(b.x)`. The pin prints `del 7` (the operand temporary), `7`,
    and `del 7` (the result).
  - Mojito admits only trivially register-passable elements
    (`pop_array_element`, `checker/method_calls/pop_array_ops.rs`).
    `mir::drop_runs_no_code_within` derives an array's drop from its
    element, so admitting one would destroy the elements.
  - Lever: a `!pop.array` drop that runs no code whatever its element, and
    ops that bit-copy on both backends. `StaticTuple`'s
    `_StaticTupleTraits` admits such elements.
  - Probe: over an element binder bounded `RegisterPassable`
    (`struct A[T: ImplicitlyCopyable & Deinitable & RegisterPassable, n:
    Int]` repeating `fill`), `A[R, 2](R(3))` fails the elaborator's
    per-instance rule (`Specializer::verify_array_elements`), where the pin
    runs it.
  - Depends on nothing.
  - Model: Opus, Not Planned.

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
    instructions as parametric (`backend/vm/exec.rs`).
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
  - Respell the pass cases that build a capturing `closure.make`
    (`inline-parametric/capturing_callable_binder`,
    `canonicalize/dead_reference_closure`,
    `mem-2-reg/reference_closure_slot`).
  - Depends on R1946.
  - Model: Opus, Not Planned.

- [ ] **R2677 `MirInstr::StoreRef` outlives its last producer**

  Since R2668 no lowering emits `place.store_ref`, and upstream has no such op: its `lit.ref.store` of a reference into a `!lit.ref` field is a plain `place.store`.
  - Delete the variant (`crates/mojito-mir/src/mir/ir.rs`) and every arm: `verify.rs`, `verify/{instr,places,regs}.rs`, `visit.rs`, `param_uses.rs`, `text.rs`, `text/write.rs`, `text/parse/instrs.rs`, the analysis `interior.rs`, `moves.rs`, `loans.rs`, and `scan.rs`, the VM's `exec.rs`, and Pliron's `lower/{instr,support}.rs` and `capability.rs`.
  - Drop its rows from `conformance/pliron-capability.tsv`, `docs/vm-instruction-set.md`, `docs/mir-text-format.md`, and `docs/notes/pliron-stage4.md`.
  - Check first that every older artifact spelling `place.store_ref` declares a `ref` field, which the 1.241 reader rejects; if one does not, bump the schema and reject the op at load.
  - Tests: `tests/verify_test.rs`'s `verifier_checks_store_ref_source_type_and_permission`, the `parse/tests.rs` sample instruction, and `tests/mir_test.rs`'s `StoreRef` assertion.
  - Depends on R2668.
  - Model: Opus, Planned.

- [ ] **R538 Storage paths for reference-valued elements outlive the last spelling of one**

  Problem: the checker, MIR, VM, and native backend keep paths for an element whose type is itself `ref[o] T`, though `List[ref[o] T]` and `Tuple[ref[o] T]` are now rejected at parse, as at the pin.
  - Sites: `infer_list_construction` and the `Tuple` arm of `infer_storage_value` in the checker, the element-slot comments in `crates/mojito-mir/src/mir/lower_stmt.rs` and `mir/verify/instr.rs`, `MirInstr`'s element-handle note in `mir.rs`, and `lower_make_ref` in `crates/mojito-pliron/src/lower/ctors.rs`.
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

- [ ] **R583 The VM resolves a callee by name at run time, scanning every
  concrete function**

  Problem: `Prog::{runtime_method_name, index_of}`
  (`mojito-vm/src/backend/vm.rs`) walk the whole concrete program for each
  dispatch they resolve, while upstream resolves every call at compile
  time and the VM runs concrete MIR the elaborator already resolved.
  - `index_of` scans `mir.functions` for the exact name on every call.
  - The lever is to have the elaborator record each concrete call's
    target, so the VM resolves no name; failing that, an index by name.
  - `method_call` resolves a method by the receiver's runtime struct
    name, so it reboxes a struct the VM holds as its one field from the
    receiver's static type (`MethodInvocation::receiver_ty`), as it
    reboxes a builtin method's operands. The bridge goes when the call
    names its target.
  - Found while landing R580 (2026-10-10), which moved the elaborator's
    resolution onto by-name lookups.
  - Depends on nothing.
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

- [ ] **R211 A list display passed to an explicitly applied constructor
  takes no context from the parameter type**

  Problem: at runtime `Dict[String, Int](["a"], [1], None)` takes no context
  from the parameterized `List[Self.K]` parameter, materializes the displays
  as `Array`, and matches no overload.
  - Workaround: spell the lists (`List[String]("a",
    __list_literal__=None)`), as a compile-time value's materialization
    does.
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

- [ ] **R2619 The VM's byte views have no arm for a `Tuple`, so a pointer
  view of one is refused**

  Problem: a typed read or write through a `Pointer.unsafe_bitcast` of a
  tuple's address fails on the VM with "a byte view of `Tuple[Int, Int]`,
  which the VM holds no bytes of", where the pin and native code read the
  tuple's bytes.
  - Cause: `VmBackend::aggregate` (`crates/mojito-vm/src/backend/vm/views.rs`)
    lays out a struct and a `!pop.array`, but no `TyKind::Tuple`, which the
    VM holds as a `Value::Tuple` of its elements, so neither the byte
    codec (`encode_bytes`/`decode_bytes`) nor `leaves` can split it.
  - Probe: `var t = (1, 2)`, then `print(Pointer(to=t).unsafe_bitcast[Int]()[] == 1)`,
    prints `True` at the pin and natively, and the VM refuses it.
  - Lever: an `Aggregate` arm for a tuple, its element offsets from
    `LayoutCx::struct_layout` over the element types, and an
    `Index` projection per element in `leaves`.
  - Found while landing R2606 (2026-11-26).
  - Depends on nothing.
  - Model: Opus, Not Planned.

- [ ] **R2620 On the VM a pointer dereferenced straight through a
  temporary pointer view reads `0`**

  Problem: `view[][]`, a pointer read through a `Pointer[Pointer[T, o]]`
  view of an `Int` slot and dereferenced in the same expression, reads `0`
  on the VM, where the pin and native code read the pointee.
  - Probe: `var x = 7; var q = Pointer(to=x); var slot = Int(q)`, then
    `print(Pointer(to=slot).unsafe_bitcast[Pointer[Int, origin_of(x)]]()[][])`,
    prints `7` at the pin and natively, and `0` on the VM. Reading the
    pointer into a local first (`var back = …[]`, then `back[]`) prints
    `7`, and so does the same chain when the function also names such a
    view in a local.
  - Probe: `Pointer(to=p).unsafe_bitcast[Int]()[] = Int(Pointer(to=y))`,
    over `var p = Pointer(to=x)` and `var y = 9`, then `print(p[])`, prints
    `9` at the pin and natively, and `0` on the VM. With the address taken
    from a local `var qy = Pointer(to=y)` it prints `9`.
  - Cause: not yet isolated. Both shapes decode an integer address into
    a pointer (`VmBackend::address_value`,
    `crates/mojito-vm/src/backend/vm/views.rs`) for a pointer that lives
    only as a temporary of the statement; trace which frame and slot the
    decoded `Value::PlacePointer` names against the pointer it encodes.
  - Add the chained read to `pointer_in_int_slot` in
    `assets/ok/pointer_unsafe_bitcast_layout.mojo` once fixed.
  - Found while landing R2606 (2026-11-26).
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
    from R903) is rejected as "'_ArrayOwnedIter[P]' ... does not conform to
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

- [ ] **R241 A temporary view used as a method argument or
  augmented-assignment operand fails in the VM**

  Problem: `s.take(String("x").as_bytes())` is a VM "reference receiver must
  be a place" rejection.
  - As an augmented-assignment operand (`p /= StringSpan(s)`) it is a VM
    use-after-free.
  - Depends on nothing.
  - Model: Fable, Planned.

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
    (2,395), `runtime.rs` (2,235), `checker.rs` (2,232),
    `checker/declarations.rs` (2,118),
    `mir/text/write.rs` (2,116), `backend/vm/exec.rs` (2,085).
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
