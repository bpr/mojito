# Lowering the dialects to LLVM through Pliron conversions (step 3)

Step 3 of [`docs/pliron-future.md`](../pliron-future.md) is declarative
legality, `unrealized_conversion_cast`, and the decision on a definition
generator. Neither legality nor the cast has anything to act on until
something converts one dialect into another, so this step is built around
a first real conversion: upstream's `LowerToLLVMPipeline`, run as Pliron
dialect conversions from the concrete program, as `kgen.func` ops, to
Pliron's `llvm` dialect. This note holds the decisions, the exit criteria,
and the slices. The roadmap's `lowering` track schedules the slices.

## Why this conversion first

- **It is upstream's.** After `ElaborateGenerators` every body is a
  concrete `kgen.func` holding `kgen`, `pop`, and `hlcf` ops.
  `Mojo/lib/Compiler/ObjectCompiler/KGENToLLVMPipeline.cpp` then runs, in
  order:
  1. `lower-kgen-to-llvm`: `kgen.func` to `llvm.func`, `kgen` types to
     LLVM types, exported functions to external linkage with C wrappers;
  2. `legalize-pop-operations`: `pop` ops LLVM cannot run on their type
     are rewritten through a type it can;
  3. `lower-global-pop-to-llvm`;
  4. `lower-pop-to-llvm`;
  5. `lower-control-flow`: structured `hlcf` ops to LLVM CFGs, after
     `kgen.func` is an `llvm.func`;
  6. `reconcile-unrealized-casts`.

  Its legality is explicit: a `kgen.func` or `pop` op left behind is
  "failed to legalize operation ... that was explicitly marked illegal"
  (`Mojo/proposals/fixing-simple-literals.md`).
- **It has an oracle.** `crates/mojito-pliron/src/lower` already lowers
  concrete MIR to Pliron's `llvm` dialect, and the parity manifest
  (`conformance/pliron-parity.tsv`) pins each fixture's native run against
  the VM. A program lowered through the dialects must run the same.
- **It is where the cast is real.** Between `lower-kgen-to-llvm` and
  `lower-pop-to-llvm` a body's block arguments are LLVM types while its
  `pop` ops still take `!pop.scalar` operands. Upstream bridges them with
  `unrealized_conversion_cast` and removes the casts in step 6.
- **`LowerLIT` comes later.** It is upstream's first conversion, but the
  dialects begin after Mojito's `lower-lit` (step 2's shadow point is
  `elaborated_mir`). Converting `lit` needs a shadow of the drop-elaborated
  program, whose places, slots, and ownership markers no op holds yet. It
  is stage W3 of step 5 (R3264 to R3269, then R3371, which moves the
  import behind drop elaboration,
  [`docs/pliron-backend-pivot-plan.md`](../pliron-backend-pivot-plan.md)).

## Where this stands against the architecture

The lowering through the dialects is the only native lowering: the default
of `compile` and `run --backend pliron` since R3255 (W1.31), and alone
since R3257 (W1.33) deleted the MIR-to-LLVM lowering, keeping in
`crates/mojito-pliron/src/lower` only the pieces this lowering shares. The
VM runs the same finished `kgen.func` ops (R3256, W1.32) and stays the
oracle; MIR stays the pre-elaboration handoff.

## Decisions

1. **`mojito-pliron` depends on `mojito-dialect`.**
   - The conversions produce `pliron-llvm` ops, which only `mojito-pliron`
     may build, and they read the dialects' ops, so the edge runs from the
     backend to the dialect crate. `mojito-dialect` sits above
     `mojito-pliron` in the crate order, so the edge keeps the DAG.
   - The owner approved the edge on 2026-12-16, as `AGENTS.md` requires
     of a new one.
   - It was optional, behind a `mojito-pliron` feature the root's
     `pliron-dialect` and `backend-pliron` features enabled together, until
     R3256 (2026-12-19) made every edge to the dialects required.
   - `mojito-dialect` stays LLVM-free: the cast and its reconciliation live
     there, every conversion to `llvm` lives in `mojito-pliron`.
2. **The concrete program crosses as `kgen.func` ops.**
   - The input is the elaborator's module over the dialects
     (`Compiler::elaborate_generators`, `native::elaborate`): the
     generators are imported once per template, and each instance is a
     `kgen.func` built from its generator, already lowered, so no concrete
     body is imported. The concrete pipeline's final passes run over the
     `kgen.func` ops (§Passes before the lowering).
   - A concrete body is upstream's `kgen.func` op, not a `kgen.generator`
     with no parameters, so "no generators after elaboration" is a legality
     rule like upstream's.
   - The concrete import is checked by round trip, as step 2's is.
   - A `kgen.func`'s signature is built as upstream's elaborator builds an
     instance's (`Elaborator.cpp:1880`): a `!kgen.generator` of no input
     parameters over `FuncType::get(values, conventions, effects)`, its
     values the entry block's form, not the declaration's (a receiver is
     `kgen.param<Self>` declared and a `!kgen.pointer` at the entry), and
     its argument list and origin metadata empty.
   - The declared inputs are the entry registers plus `__error__`, which
     a raising body allocates itself (R3148's gap), so the concrete
     signature drops the `byref_error` convention. The source declaration
     rides beside it as the `mojito_declaration` gap (R3203).
   - `lower_memory` trims each body's register count
     (`mir::trim_registers`), which the importer requires and which the
     elaborator's output did not keep.
   - Landed 2026-12-16 (R3184): `dialect_census --concrete` round-trips
     2,052 of the 2,098 inputs. The rest are 4 programs that do not
     elaborate and the causes R3200, R3201, R3202, R2895, and R3094 own.
   - R3200 (landed 2026-12-16) registers `pop.global_constant`, and its
     22 fixtures now round-trip: 2,074 of the 2,098 inputs.
   - R3201 (landed 2026-12-16) registers `pop.variant.bitcast`,
     `pop.variant.discr_gep`, and the `mojito.variant_tag` gap. Each of
     its fixtures also holds R3202's `kgen` variant forms, so the count
     stays at 2,074 and R3202 owns all 16.
   - R3202 (landed 2026-12-16) registers `kgen.variant.create`,
     `kgen.variant.is`, `kgen.variant.get`, and the
     `mojito.variant_take`, `mojito.variant_copy`, and
     `mojito_constructor` gaps (R3206). The 16 fixtures round-trip, so the
     heavy sweep's `CONCRETE_ROUND_TRIPS` is 2,080 of the 2,089 `assets/ok`
     fixtures.
3. **Passes and pass names follow upstream's pipeline**, one Pliron
   `DialectConversion` per upstream pass, in upstream's order. A pass
   Mojito does not need yet (`legalize-pop-operations`, say) is left out
   until a fixture needs it, and the note says so.
   - After R3187 the pipeline runs `lower-kgen-to-llvm` and
     `reconcile-unrealized-casts`, and after R3190 `lower-control-flow`
     between them, nested on each `llvm.func` as upstream nests it, and
     after R3191 `lower-pop-to-llvm` before `lower-control-flow`, and
     after R3192 `lower-global-pop-to-llvm` before `lower-pop-to-llvm`.
     After R3193 `guard-pointer-offsets`, a Mojito pass upstream has no
     counterpart for, runs first (decision 4). After R3196
     `convert-debuginfo-to-llvm` runs last, as upstream's does. Since
     R3214 the import gives each op the one location an MLIR op has, which
     a Mojito pass, `locate-ops`, did first from R3196 on, and since R3216
     it holds that location once in the context, as MLIR does
     (`#mojito.uniqued_loc`, R3223).
     `legalize-pop-operations` is left out: after R3194 no fixture needs
     a `pop` op rewritten through another type, as the lane lowering
     computes a `Float16` lane at `f64` itself, and the module doc of
     `kgen_to_llvm.rs` says so.
   - Since R3221 (2026-12-17) `lower-pop-to-llvm`, `lower-control-flow`,
     and `reconcile-unrealized-casts` are one group nested on each
     `llvm.func` (`kgen_to_llvm::on_each_function`), as upstream's
     `buildLowerToLLVMPipeline` nests them. A nested pass may not change the
     module around its function, so `lower-global-pop-to-llvm`, which runs
     on the module, declares what the group calls, where upstream's does:
     it converts `pop.external_call`, as `ConvertPOPExternalCall` there
     does, and declares `mjrt_trap` when an op the next pass lowers gets a
     check, found by a walk before the conversion, as upstream inserts the
     functions its `pop.cast` lowering calls.
4. **Types lower by the native ABI.** `lower-kgen-to-llvm` reuses the
   layout `crates/mojito-pliron/src/lower/types.rs` and `abi.rs` compute
   from `mojito_dialect::layout`, so both paths give every function the same
   signature and every value the same layout (`docs/native-abi.md`).
   - Landed 2026-12-16 (R3187): both paths call one
     `lower::native_signature`. The MIR path feeds it a body's
     declaration and slot types. The dialect path feeds it the declaration
     the `kgen.func`'s `mojito_declaration` rebuilds (R3203's gap) and the
     receiver's and collectors' types from its entry block's arguments
     (`Signature::param_ty_with`, `parameter_bindings_of`).
   - The type converter (`kgen_to_llvm/type_converter.rs`, upstream's
     `POPToLLVMTypeConverter`) lowers a type's handle by `lower_ty`, and
     reads a struct's fields from the module's `lit.struct_decl` as it needs
     them. Until R3563 it converted each type to the check's `Ty` first,
     over a table of the declarations. A zero-sized type converts to the
     empty struct, which the signature drops, as upstream's
     `dropEmptyStructArguments` does.
   - At the function boundary the pass casts as MLIR's materializations
     do, where a side has yet to convert (R3215): each physical argument
     to its entry argument's `kgen` type (a zero-sized one from an
     `llvm.undef` empty struct), and each returned value to the result's
     LLVM type.
   - Landed 2026-12-16 (R3210): each entry argument is bound by its
     parameter binding (`mir::parameter_bindings`), as the MIR
     lowering's `bind_entry_registers` binds it: an address-bound
     parameter no argument carries (a zero-sized one) gets one-byte entry
     storage, an address-bound scalar passed by value is spilled to an
     alloca of its own, and a value-bound scalar passed by reference is
     loaded.
   - Linkage follows upstream's `getLinkageKind`: internal unless the
     compile exports the function. The MIR path still gives every
     function external linkage.
   - Landed 2026-12-16 (R3188): a call passes each argument at its
     parameter's physical type and returns through the out-pointer its
     callee's signature prepends, as the MIR lowering's `lower_call`
     does, and a call through a callable value takes its contract's ABI
     from one `lower::contract_abi`, which the MIR lowering's
     `lower_call_indirect` shares. A raising call's flag is its outcome's
     tag compared with the error tag, and an `hlcf.if` on it, inserted
     before the call's own error region, copies the outcome's error into
     the call's error slot, as the MIR lowering lands it on the raise
     path; `lower-control-flow` lowers that `if` with the rest.
   - Landed 2026-12-16 (R3190): the passes share one type converter over
     the module's declarations. Since R3563 a pass of its own,
     `erase-type-symbols`, erases those once the last pass that converts a
     type has run, where `lower-kgen-to-llvm` erased them. Upstream builds
     one per pass from the target alone, because its lowered struct types
     are structural; Mojito's nominal `!lit.struct` needs the declarations
     (the gap R3095 and R3096 own), and once that closes each pass can
     build its own again.
   - Landed 2026-12-16 (R3190): an aggregate is its storage's pointer, so
     `lower-control-flow` never passes that pointer along a region edge.
     Each edge copies the value into the entered argument's staging
     storage, and the entered block copies it into fresh storage of its
     own, as the MIR lowering's region carriers (`lower/regions.rs`,
     `carry` and `bind_carried`) do. A `continue` that permutes its loop's
     arguments stays a parallel copy, and a value never aliases storage a
     later iteration rewrites. Both paths run the program the same way;
     the copy is the representation's, not a semantic divergence. The
     copy is one `llvm.memcpy` of the layout's size; the MIR path's typed
     vector copy of a multi-lane SIMD value keeps its slot promotable, an
     optimization the dialect path leaves out, as it holds a vector in
     byte storage of the value's layout.
   - Landed 2026-12-16 (R3195): a value loaded from or stored to an
     address moves as the MIR lowering's `copy_value` moves it
     (`llvm_lowering_utils::copy_value`): a multi-lane SIMD value as one
     vector load and store at its lane's alignment, so a store of a `bool`
     vector writes its packed `<N x i1>` bytes alone and keeps the bytes
     past them, as at the pin (`assets/ok/pointer_byte_view_kept_bytes.mojo`);
     any other value's bytes. A copy between two of the path's own
     storages, along an edge, stays the byte copy above, as only the
     packed bytes are ever read back.
   - Landed 2026-12-16 (R3193): the memory, address, and `pop.array` ops
     lower in `lower-pop-to-llvm` (`lower_pop_to_llvm/memory.rs`) and the
     `kgen.struct` ops with the `mojito.field_get` and
     `mojito.closure_make` gaps in `lower-kgen-to-llvm`
     (`lower_kgen_to_llvm/aggregates.rs`), each as the MIR lowering lowers
     its MIR form: a stack allocation is entry-block storage of its
     element's layout, an aggregate load or store copies its bytes, and a
     struct is storage holding each field at its native offset. Lifetime
     markers lower to nothing, as on the MIR path (R3143). A field
     address MIR types in the generic space is cast there from its
     container's (R3211).
   - Landed 2026-12-16 (R3193): a function value, a closure's or a
     `#kgen.func.symbol` constant's, calls its target through an `invoke`
     thunk that `lower::thunk_function` builds from the target's native
     signature, as `ModuleShared::ensure_thunk` does.
     `lower-kgen-to-llvm` records every function's signature in the
     lowering's shared `kgen_to_llvm::thunks::Thunks`, so
     `lower-global-pop-to-llvm` interns a constant's thunk too.
   - Landed 2026-12-16 (R3193): the MIR lowering checks each address a
     pointer offset derives, by `mjrt_pointer_status`, before its first
     access, and keeps that fact along region edges (`EdgeFacts`).
     `guard-pointer-offsets` (`kgen_to_llvm/guard_pointer_offsets.rs`)
     inserts the same check before `lower-kgen-to-llvm`, while the body is
     still structured. A check covers the accesses after it in its block
     until a region op or a call, and each block starts with nothing
     checked, so no fact crosses a block argument `lower-control-flow`
     adds later; where the MIR lowering carries a fact along an edge, the
     dialect path checks again.
   - Landed 2026-12-17 (R3219): a check that traps is a `mojito.trap_if`,
     a Mojito gap as upstream checks none of these, which
     `lower-control-flow` branches from to one trap block per category in
     each function. The branch has the check's location and the shared
     block none, as on the MIR path.
5. **The cast is a `mojito` gap until Pliron has one.**
   - `mojito.unrealized_conversion_cast` and a `reconcile-unrealized-casts`
     pass, shaped like MLIR's. Pliron's driver converts definitions before
     uses and records each value's type history (`OperandsInfo`). That is
     enough inside one conversion, but not across upstream's separate
     passes.
   - This is the real lowering the held proposal in `docs/pliron-future.md`
     item 3 waited for.
   - Landed 2026-12-16 (R3186). The pass reconciles as MLIR's
     `reconcileUnrealizedCasts` does: bottom to top, a dead cast is erased
     and a live one replaced by the inputs of the nearest cast up its chain
     whose input types are its output types. Where MLIR leaves a survivor
     for LLVM translation to reject, the pass refuses it by name.
   - Since R3220 (2026-12-17) a pass writes fewer casts than MLIR's driver
     would: a later pass's op reads the converted value itself when its
     lowering reads only the operand's LLVM type or scalar. Between passes
     such an op, a `pop.load` of an LLVM pointer, say, is not one its
     dialect's verifier would take. The module verifies only at the end.
6. **Legality is checked after the pipeline.**
   - Only `llvm` and `builtin` ops, types, and attributes may remain.
     `mojito_dialect::dialect_legality`, a port of pliron#337 with its
     names and messages, checks it until a Pliron release carries
     `check_dialect_legality` (R3199).
   - Each pass's illegal ops are named, so a refusal says which op no pass
     converted, as upstream's does.
   - A program holding an op no pass converts is refused naming that op,
     never the cast at the function's entry its operand still passes
     through. Since R3222 (2026-12-17) the op is looked for only once
     `reconcile-unrealized-casts` or the check refuses, with the cast legal
     as MLIR's builtin cast is to a partial conversion
     (`legality::LeftoverOpFirst`); until then each function's ops were
     walked before its reconciliation.
   - The one walk of the whole module, types and attributes included, runs
     after the reconciliation and before `convert-debuginfo-to-llvm`, which
     changes locations alone and leaves no span to place a refusal at.
   - Landed 2026-12-16 (R3187): `benchmarks/compile/empty.mojo` lowers to
     two `llvm.func`s and passes; `assets/ok/hello_world.mojo` is refused
     naming `kgen.param_constant` (`tests/dialect_lowering_test.rs`).
7. **MIR's own shapes cross as `mojito` gaps.** Where concrete MIR
   differs from upstream, the import carries the difference as a `mojito`
   op, type, or attribute listed in `hlcf-dialect.md` §Gaps, as step 2
   does. A MIR change that would close a gap is filed on the `mojo-shape`
   track and is never a prerequisite of a `lowering` entry, unless the
   round trip or the lowering cannot pass without it.
8. **A program takes the dialect path whole or not at all.** A program
   with an op no conversion handles yet is refused by name, and the
   differential sweep lists it under the entry that owns that op. No
   function mixes the two lowerings.
   - Since R3257 (2026-12-19) the dialect path is the only native
     lowering, so no program can mix the two.
   - Landed 2026-12-16 (R3189): `CompileOptions::lowering`
     (`NativeLowering::Dialects`, the CLI's `--native-lowering dialects`
     on `compile` and `run --backend pliron`) has
     `mojito_pliron::compile_staged` import the whole concrete program,
     run the pipeline, and take the module through the cleanup stage and
     target attributes `lower/`'s module takes
     (`kgen_to_llvm::lower_native`). A refusal fails the compile naming
     the op; nothing falls back to `lower/`. Every entry is exported but
     the `main` and `__toplevel__` the executable wrapper calls in the
     same module, so a JIT entry keeps external linkage.
   - The heavy sweep (`tests/heavy/dialect_path.rs`) runs each fixture
     with an `exe-differential` or `error-differential` parity row
     through the path. On landing, 1 of the 2,178 runs as its row pins
     (`assets/ok/origin_delegated_call_with_arguments.mojo`, `DIALECT_RUNS`).
     The rest are refused naming `kgen.param_constant` (2,155, R3192),
     `mojito.field_get`, `kgen.struct_gep`, or `mojito.pointer_convert`
     (18, R3193), or do not elaborate on either path (4: R3180, R3204,
     R3205). `REFUSALS` names each cause with its owner; a cause no
     fixture is refused for fails the sweep until its row goes. After
     R3192 no fixture is refused for a constant, and the rows name the
     memory ops and function values (R3193), the vector ops (R3194), and
     the foreign calls (R3195) its refusals hid; one still runs. After
     R3193 none is refused for a memory or aggregate op or a function
     value: 1,950 are refused for an atomic or foreign call (R3195), 204
     for a vector op (R3194), and 15 for a `Variant` op (R3208); four do
     not elaborate, and three run. After R3194 none is refused for a
     vector op: the 204 it held are refused for an atomic or foreign call
     (R3195). After R3195 none is refused for one: 2,146 run as their
     rows pin, 27 are refused for a `Variant` op (R3208), and four do not
     elaborate. After R3208 2,173 run, and only the four that do not
     elaborate are refused. One, `assets/runtime_error/allocation_use_after_dealloc.mojo`,
     lowers but runs as the MIR path runs it rather than as its row pins,
     neither native path checking a dereference no `pop.offset` computes
     (R2896); the sweep's `DIVERGENCES` names it with its owner, and a
     listed fixture that runs as its row pins fails the sweep until its
     row goes. Since R3250 the lowering reads the elaborator's module, and
     it refused one more, `template_method_callable_parameter` (found by
     R3251's corpus lane), until R3330 ported `lower-arg-conventions`'
     loads at a `kgen.call_indirect`, so 2,173 run. Since 2026-12-25 all
     2,207 rows run: the pin leaves that fixture's run undefined, so its
     row is `undefined` (`docs/non-goals.md`), and both lists are empty.

## Exit criteria

Step 3 is done when 1, 2, 4, and 5 hold. Criterion 3 is a measurement, not a
gate (the owner's decision, 2026-12-18): its limits were chosen, not derived,
and a structure that follows upstream lands whatever it costs in time. A
cost is filed as an optimization entry, never as a Depends of a structural
slice. Only a slowdown of several times is a problem to stop for. R3251
(W1.27) recorded it once the elaborator handed the lowering its module
(§What R3251 measured). Step 5 comes next, not step 4, and needs none of
these to start. The criteria:

1. every `assets/ok` fixture with a parity row lowers through the dialect
   pipeline with no named refusal and passes the legality check;
2. each one's native run through the dialect path matches its parity row;
3. the time and peak memory of lowering through the dialects, against the
   MIR-to-LLVM lowering, are recorded on the focused lane and on the corpus
   aggregate, beside the whole paths (recorded 2026-12-18 without the
   import: §What R3251 measured). The 1.20 and 1.30 it was first judged at
   are targets for the optimization entries, not a gate;
4. the default build is unchanged;
5. the definition-generator decision is recorded below (recorded
   2026-12-17: not yet, §Definition generator).

## Slices

Each slice is one roadmap entry in the `lowering` track, chained by
Depends.

| Slice | Entry | Content |
|---|---|---|
| Concrete shadow | R3184 (landed 2026-12-16) | The `kgen.func` op; `concrete_mir` crosses and round-trips; a census of the concrete forms import refuses, filed one entry per cause (R3200, R3201, R3202, and probes on R2895 and R3094). |
| Concrete corpus sweep | R3185 (landed 2026-12-16) | `tests/heavy/round_trip.rs` round-trips each `assets/ok` fixture's lowered concrete program beside its `elaborated_mir`, under its own ratchet `CONCRETE_ROUND_TRIPS` (2,041 of 2,087) and `NOT_CONCRETE_ROUND_TRIPPED` list naming each failure's owner (R3200, R3201, R3202, R2895, R3094, and R3180, R3204, and R3205 for the four that do not elaborate); `scripts/check-parity-manifest` checks each list and its ratchet sum to the folder. |
| Cast | R3186 (landed 2026-12-16) | `mojito.unrealized_conversion_cast` (`mojito/cast.rs`) and `reconcile-unrealized-casts` (`reconcile_unrealized_casts.rs`), MLIR's algorithm, refusing a surviving cast by name. |
| Scaffold | R3187 (landed 2026-12-16) | The crate edge and feature (`mojito-pliron`'s `dialect`); the pass pipeline (`kgen_to_llvm.rs`); `lower-kgen-to-llvm` for functions, signatures, and returns, refusing a return through an out-pointer (R3207); the legality check, a port of pliron#337 (`mojito_dialect::dialect_legality`). |
| Out-pointer returns | R3207 (landed 2026-12-16) | An aggregate result copied into the sret pointer, a raising function's ok payload and ok tag written into its outcome, and `lit.error_return` copying the error slot `mojito.body` names into the outcome under the error tag; an error return from a typed error's slot refused naming R3209, until it landed. Run alone over 2,083 of the 2,085 `assets/ok` fixtures that elaborate (two nesting stress fixtures, too slow in a debug build, left out), the pass converted all but 11 fixtures' typed-error returns and raise edges (R3209) and one zero-sized parameter bound at an address (R3210). |
| Typed error slots | R3209 (landed 2026-12-16) | A raise edge into a fieldless typed error's slot (`StopIteration`) releases the outcome's `MjError` on the raise path by type-directed drop glue (`lower_kgen_to_llvm/drops.rs`), and a `lit.error_return` from one writes the `MjError` of its static message `Name()` over a `mjstr_<n>` global, as the MIR lowering's `land_edge_error` and `store_raised` do; a typed error with fields stays refused, naming R2093. Run alone over the 11 fixtures R3207's sweep refused for them, the pass converted every one. |
| Calls | R3188 (landed 2026-12-16) | `kgen.call` and `kgen.call_indirect` in `lower-kgen-to-llvm` (`lower_kgen_to_llvm/calls.rs`), by the callee's native signature or the value's contract (`lower::contract_abi`), with the raise edge; a `kgen.call_param` or `mojito.call_method` left in a concrete body refused as an elaboration bug, and a raise edge into a typed error's slot naming R3209, until it landed. Run alone over 396 fixtures (the focused list and every eighth `assets/ok` one, out-pointer returns stubbed), it converted every call but the three fixtures' raise edges into a `StopIteration` slot. |
| Differential path | R3189 (landed 2026-12-16) | `CompileOptions::lowering` and `--native-lowering dialects`, which compile through the dialects whole or refuse by name; the heavy sweep `tests/heavy/dialect_path.rs` against the parity manifest, under `DIALECT_RUNS` (1 of 2,178) and `REFUSALS` (R3192, R3193, and the three entries whose fixtures do not elaborate). |
| Control flow | R3190 (landed 2026-12-16) | `lower-control-flow`: the `hlcf` region ops and `lit.try` to LLVM CFGs, by upstream's `ControlFlowTree` (`hlcf::control_flow_tree`), aggregates copied along each edge. |
| Scalars | R3191 (landed 2026-12-16) | `lower-pop-to-llvm` (`kgen_to_llvm/lower_pop_to_llvm.rs`): the `pop` lane, compare, select, cast, string, and `dtype` ops over width-one lanes, the `index` ops, and `mojito.not`, by the lanes' `ScalarTy` as the MIR lowering computes each MIR form (`lower_pop_to_llvm/arith.rs`); an integer zero divisor traps through `mjrt_trap` in an `hlcf.if`, which `lower-control-flow` lowers. A census of every `assets/ok` and `assets/runtime_error` concrete program found the scalar ops in 2,116 of them, a lane op over multi-lane lanes in 55 (left for the legality check, R3194), and `mojito.operator_call` in none (refused as an elaboration bug). |
| Constants | R3192 (landed 2026-12-16) | Each constant materializes at its type by `mojito_dialect::materialize`, as `lower/consts.rs` lowers its MIR constant (`kgen_to_llvm/constants.rs`): `lower-global-pop-to-llvm` (`kgen_to_llvm/lower_global_pop_to_llvm.rs`) lowers `pop.global_constant` and each pointer or aggregate `kgen.param_constant` from interned `mjstr_<n>`, `mjconst_<n>`, and `mjcomptime_<n>` globals named past the module's symbols, a frozen pointer's memory an `mjrt_alloc`; `lower-pop-to-llvm` lowers each scalar or zero-sized one, and `kgen.is_run_in_comptime_interpreter`, to an `llvm.constant` of its image's bytes. Over the 2,178 parity fixtures, no fixture is refused for a constant op but ten function values, whose `invoke` thunk is R3193's; with those, the refusals the constants hid name R3193 (2,165, `pop.stack_allocation` first in 1,817), R3194 (3), and R3195 (5), four fixtures do not elaborate, and one runs. `kgen.source_loc`, `mojito.store_to_mem`, and `mojito.literal_materialize`, in no concrete program, are left for the legality check. |
| Memory and aggregates | R3193 (landed 2026-12-16) | The memory, address, and `pop.array` ops in `lower-pop-to-llvm` (`lower_pop_to_llvm/memory.rs`); the `kgen.struct` ops, `mojito.field_get`, and `mojito.closure_make` in `lower-kgen-to-llvm` (`lower_kgen_to_llvm/aggregates.rs`); function values' `invoke` thunks shared across passes (`kgen_to_llvm/thunks.rs`); and `guard-pointer-offsets` (`kgen_to_llvm/guard_pointer_offsets.rs`). Over the 2,178 parity fixtures no refusal names one; the refusals they hid name R3195 (1,950: `pop.external_call` first in 1,082, `pop.atomic_rmw` in 851, among them `assets/ok/hello_world.mojo`), R3194 (204), and R3208 (15), four fixtures do not elaborate, and three run. |
| SIMD | R3194 (landed 2026-12-16) | The `pop.simd` ops, `pop.bitcast`, and the lane ops over multi-lane lanes in `lower-pop-to-llvm` (`lower_pop_to_llvm/simd.rs`), each as `lower/simd.rs` lowers its MIR form: a multi-lane operand loads as one LLVM vector at its lane's alignment, the op computes once by the lane lowering of `arith.rs` at the vector's width (constants splat, intrinsics named for the vector, a trap's condition any lane's, a vector's `Int` lanes 64-bit sized ones), and the result stores into fresh storage; a vector float-to-integer cast takes the guarded `fptosi` fast path in an `hlcf.if`, and a lane read or write traps past its lanes. Over the 2,178 parity fixtures no refusal names a vector op; the refusals they hid name R3195, and three fixtures still run. |
| Foreign | R3195 (landed 2026-12-16) | In `lower-pop-to-llvm`, as upstream's POP lowering converts them: the atomic ops (`lower_pop_to_llvm/atomics.rs`), an atomic `pop.load` or `pop.store`, `pop.atomic_rmw`, `pop.atomic_cmpxchg`, and `pop.fence`, to LLVM's atomics at the orderings, scopes, kinds, and alignments `lower/atomics.rs` gives them (one set of helpers, `lower::{closed_ordering, sync_scope, llvm_ordering, rmw_kind, scalar_bytes}`), a `not_atomic` access the plain one; `pop.external_call` (`externs.rs`, in `lower-global-pop-to-llvm` since R3221) to an `llvm.call` of its libc callee, declared once in the module by its C prototype or runtime row, each integer resized to its C kind as `lower/externs.rs` resizes it; and `pop.call_llvm_intrinsic` (`lower_pop_to_llvm/simd.rs`) to an `llvm.call_intrinsic` mangled by its overloaded vectors or lanes, as `lower_llvm_intrinsic` calls it. A value loaded or stored through an address moves as `copy_value` moves it, a `bool` vector's packed bytes alone. Over the 2,178 parity fixtures 2,146 run as their rows pin, 27 are refused for a `Variant` op (R3208), four do not elaborate, and one diverges as the MIR path does (R2896). |
| Variants | R3208 (landed 2026-12-17) | Each as `lower/variants.rs` lowers its MIR form: `kgen.variant_create`, `kgen.variant_is`, `kgen.variant_get`, and the `mojito.variant_tag`, `mojito.variant_take`, and `mojito.variant_copy` gaps in `lower-kgen-to-llvm` (`lower_kgen_to_llvm/variants.rs`), over storage holding the `i32` tag and the payload at the native ABI's offset, a payload constructed in place by the `__moveinit__` or `__copyinit__` the op names and a `kgen.variant_get` of another tag trapping through `mjrt_trap`; `pop.variant_bitcast` in `lower-pop-to-llvm`, the payload's address. `pop.variant_discr_gep`, in no concrete program, is left for the legality check. Over the 2,178 parity fixtures 2,173 run as their rows pin, four do not elaborate (R3180, R3204, R3205), and one diverges as the MIR path does (R2896). |
| Debug info | R3196 (landed 2026-12-17) | `locate-ops` (`kgen_to_llvm/locate_ops.rs`), first, gives each op the one location an MLIR op has: its own, its nearest located region op's, or that of the register it defines or returns. Every conversion gives it to the ops it writes, entry storage excepted, and `convert-debuginfo-to-llvm` (`kgen_to_llvm/debug_info_to_llvm.rs`), upstream's last pass, makes it the location pliron-llvm builds subprograms, line tables, and inlined frames from (R3214 moved `locate-ops` into the import): an unplaced span is none, and an absolute path is its file name. Over 334 fixtures compiled on both paths at `O0`, every function both define has the same subprogram, and each source line and inlined frame the MIR path emits is in the dialect path's; the dialect path adds the line of a constant the MIR path builds where it is read. The heavy debug-information sweep (`tests/heavy/main.rs`) converts the corpus on both paths. |
| Measurement | R3197 (landed 2026-12-17) | `scripts/bench-pliron-dialect run --comparison lowering` times `lower/` and the dialect path from one lowered concrete program to a verified module, with each one's heap. Criterion 3 is not met: 4.37 time and 2.88 heap on the focused lane (§Measurement). The type converter's cache, an operand's converted value found before it is cast, and indexed source lines landed with it; R3214, R3215, and R3216 (all landed) took the causes it found. |
| Import for the lowering | R3214 (landed 2026-12-17) | `import::import_concrete_for_lowering` builds the module the pipeline reads: each op at the one location `locate-ops` gave it, no block located, and no value named but the function's error slot, which `lit.error_return` finds by the name `mojito.body` holds. `locate-ops` is gone, and the round trip's import is unchanged. Over 41 programs at `O0` the LLVM IR is the same but for its arena-numbered labels, and the machine code and DWARF are identical (§Measurement, "What R3214 saved"). |
| Casts for the readers left | R3215 (landed 2026-12-17) | `llvm_lowering_utils::replace_converted` gives an op's converted value to its readers: a cast to that value's type, which a reader that converted first left, folds away, and one cast back to the old type serves the readers yet to convert. `erase_converted` erases each cast with its last reader. `reconcile-unrealized-casts` now finds no cast on `trait_defaults` ×16. Over 414 programs at `O0` the object files are byte-identical (§Measurement, "What R3215 saved"). |
| Measurement rerun | R3216 (landed 2026-12-17) | Both lanes again, at 1.67 time and 1.73 heap on the focused one, so criterion 3 is still not met. Each op of the lowering's import holds its location by a key into the context (`#mojito.uniqued_loc`), as MLIR's ops hold a uniqued one; `TypeConverter` caches a MIR type's lowering and a struct's field layouts, and the import a register's type; and `lower-pop-to-llvm` finds an op's form by its type. Over 435 programs at `O0` the object files are byte-identical. §Measurement names each cause left with its share and its entry (R3218 to R3223). |
| Trap blocks | R3219 (landed 2026-12-17) | A check the passes write, of a pointer, a zero divisor, a lane index, or a variant's tag, is one `mojito.trap_if` naming its trap category (`llvm_lowering_utils::trap_if`), in place of an `hlcf.if` whose region calls `mjrt_trap`. `lower-control-flow` lowers each, once the regions are blocks, to an `llvm.cond_br` at the check's location, into the function's one block for that category, as the MIR lowering's `trap_block` shares it. The focused lane now measures 1.58 time and 1.67 heap (§Measurement, "What R3219 saved"). |
| Casts between passes | R3220 (landed 2026-12-17) | A value has one cast to each type its readers need, written where the value is defined, as MLIR's driver materializes one, and no cast is of another cast (`llvm_lowering_utils::{cast, replace_uses}`). A reader whose lowering asks no more of an operand than its LLVM type, or its scalar, reads the value itself (`kgen_to_llvm/operand_reads.rs`), where MLIR writes the cast. ×16 peaks at 247,648 ops, 18,117 of them casts, and the focused lane measures 1.53 time and 1.13 heap, so the heap half of criterion 3 is met there. Over 539 programs at `O0` the object files are byte-identical (§Measurement, "What R3220 saved"). |
| Nested passes | R3221 (landed 2026-12-17) | `lower-pop-to-llvm`, `lower-control-flow`, the op legality check, and `reconcile-unrealized-casts` run as one group on each `llvm.func` (`kgen_to_llvm::on_each_function`), so none changes the module. `pop.external_call` converts in `lower-global-pop-to-llvm` (`lower_global_pop_to_llvm/externs.rs`), as upstream's does, and that pass declares `mjrt_trap` for the checks `lower-pop-to-llvm` will write (`lower_pop_to_llvm::traps`). ×16 lowers in 680 ms rather than 731. The group does not gather a function's ops (§Measurement, "What R3221 saved"). Over 272 programs at `O0` the object files are byte-identical. |
| One legality walk | R3222 (landed 2026-12-17) | `llvm-legality-ops` is gone: `legality::LeftoverOpFirst` looks for a leftover op only once `reconcile-unrealized-casts` or `llvm-legality` refuses, so a refusal keeps its words. `llvm-legality` runs before `convert-debuginfo-to-llvm`, so it also keeps its source location. ×16 lowers in 657 ms rather than 682 (§Measurement, "What R3222 saved"). |
| Step 5's stages | R3218 (landed 2026-12-17) | The stages that end the import from MIR, W1 to W5 of `docs/pliron-backend-pivot-plan.md`, filed on the roadmap's `waist` track. The concrete import ends at R3250 (W1.26). |
| Small programs | R3225 (landed 2026-12-17) | One `types::ExportContext` holds each type and expression the lowering exports, so each exports once. The type converter reads the part of a struct declaration a value needs (`lit::structs::export_struct_type`), and `lower-kgen-to-llvm` a function's at its op (`export::export_function_declaration`). `guard-pointer-offsets` reads an op's effects only where a root or a check is in play. Less the import, the sampled fixtures sum to 1.13 times the MIR lowering's time rather than 1.26 (§Measurement, "What R3225 saved"). Over 328 programs at `O0` the object files are byte-identical. |
| The seam | R3226 (landed 2026-12-17) | The program is imported before its final passes, which run over the `kgen.func` ops: `resolve-source-locations`, `eliminate-dead-symbols`, and the translation check (§Passes before the lowering). Over the 2,124 `assets/ok` and `assets/runtime_error` programs at `O0` the object files are byte-identical and each refusal reads the same, as over 304 of them with the pre-elaboration passes off (§Measurement, "What R3226 moved"). |
| Dead arguments | R3292 (landed 2026-12-17) | `dead-argument-elimination` runs over `kgen.func`, so the import sits above every final pass of the concrete pipeline. Both copies make upstream's one survey of the call graph. Over 53 programs at `O0` the object files are byte-identical (§Measurement, "What R3292 moved"). |
| Common subexpressions | R3227 (landed 2026-12-17) | `cse` runs over `kgen.func`, so the import sits above the last body pass of the optimizing pipeline. It runs over `kgen.generator` too, whose cases it passes, and nothing calls it there until W2. The move alone leaves the object files of 522 programs byte-identical at `O0`. The effects it made the ops declare also drop pointer checks in 6 of them that the MIR lowering never made (§Measurement, "What R3227 moved"). |
| Folds of single ops | R3228 (landed 2026-12-17) | `canonicalize` runs over `kgen.generator` and `kgen.func` without its folds of region ops, which R3229 ported. Each op holds its fold, as upstream's `hasFolder` ops do, `kgen.source_loc` included, and `lower-kgen-to-llvm` converts a location no fold resolved, which ends `resolve-source-locations` (§Canonicalization). |
| Folds of regions | R3229 (landed 2026-12-17) | `canonicalize` holds the patterns of `hlcf.if`, `hlcf.loop`, the compile-time `if`, and `lit.try`, so the import sits above the last `canonicalize` of both concrete pipelines. Over 28 programs at `O0` the object files are byte-identical but for the two that read a source location, which now folds before `cse` (§Measurement, "What R3229 moved"). |
| Sparse constants | R3230 (landed 2026-12-17) | `sccp` runs over `kgen.generator` and `kgen.func`, so the import sits above it on the optimizing pipeline. Over 288 programs at `O0` the machine code is byte-identical (§Measurement, "What R3230 moved"). |
| Promotion | R3231 (landed 2026-12-17) | `mem-2-reg` runs over `kgen.generator` and `kgen.func`, by upstream's `CFGAnalysis` and the interfaces' `insertVariants` and `insertArgumentToRegion`, so the import sits above the last `mem-2-reg` of both concrete pipelines. The import for the lowering names each `lit.try` handler's error slot as it names the function's. Over 312 programs at `O0` the object files are byte-identical (§Measurement, "What R3231 moved"). |
| Aggregates | R3232 (landed 2026-12-17) | `sroa` runs over `kgen.generator` and `kgen.func`, sharing with MIR's copy which parts a type splits into (`mir::aggregate_parts`), so the import sits directly behind the inliner of both concrete pipelines. Over 298 programs at `O0` the machine code is unchanged, and the object files byte-identical but for one line of `debug_assert_default_mode`'s line table (§Measurement, "What R3232 moved"). |
| The inliner's control flow | R3233 (landed 2026-12-17) | `simplify-cf` and `hoist-trivial-invariants` run over `kgen.func` (`transforms::{simplify_cf, hoist_trivial_invariants}`) and leave each of their 13 and 4 goldens as MIR's copies do. Both run only in `automatic-inline`'s nested pipeline, which still runs over MIR, so the import does not move; W1.13 runs them. Their goldens now compute on `!kgen.simd` lanes, and no value leaves a `try` region but by its yield, so the dialects can import them. |
| Reused allocations | R3234 (landed 2026-12-17) | `stack-reuse` runs over `kgen.func` (`transforms::stack_reuse`) and leaves each of its 12 goldens as MIR's copy does, sharing with it which array constants become globals (`mir::read_only_memory`). It runs only in `automatic-inline`'s nested pipeline, so the import does not move; W1.13 runs it. Four of its goldens now keep `!kgen.simd` lanes in their allocations rather than `Int`, so the dialects can import their additions. |
| The inliner | R3237 (landed 2026-12-17) | `automatic-inline` runs over `kgen.func`, and `always-inline` is the same pass at upstream's `-O0` (threshold 0, no nested pipeline), so the import sits above the inliner of both concrete pipelines. MIR's splice after elaboration now adds nothing upstream's `inlineRegion` does not on the mandatory pipeline too, and a `kgen.call` imported for the lowering keeps the site its splice gives a `kgen.source_loc`. Over 303 programs at `O0` the machine code is byte-identical. 37 object files differed in DWARF line rows: R3311 fixed the rows in `with` and `try` bodies, and the rest wait on R3161. ×16 peaks at 255,909 live ops, as before the move, under the arena's doubling (§Measurement, "What R3237 moved"). |
| Argument conventions | R3238 (landed 2026-12-18) | `lower-arg-conventions` runs over `kgen.func` (`transforms::lower_arg_conventions`), the caller half of upstream's `LowerArgConventions` at each `kgen.call`, picking the arguments it loads and spills by MIR's rule (`mir::{loaded_call_operands, spilled_call_operands}`), so the import sits directly behind `lower-memory` in both concrete pipelines. Every op it makes, the lifetime end after the call included, is at the call's location, in both copies. Its 13 goldens now compute on `!kgen.simd` lanes and call methods directly, so the dialects can import them. The machine code of every sampled program is unchanged (§Measurement, "What R3238 moved"). `eliminate-duplicate-functions` (R3312) and `lower-memory`'s rebind of entry registers (R3313) still run on MIR alone. |
| Duplicate functions | R3312 (landed 2026-12-18) | `eliminate-duplicate-functions` runs over `kgen.func` (`transforms::eliminate_duplicate_functions`) and merges each of its 3 goldens as MIR's copy does, the 2 old ones rewritten on `!kgen.simd` lanes and a recursive pair added. It runs above `lower-memory`, so the import does not move; R3313 moves it. |
| Behind the elaborator | R3313 (landed 2026-12-18) | `lower-arg-conventions` holds upstream's callee half (`lowerFuncOp`), the rebind of an instance's entry registers `lower-memory` did on MIR alone, run before its caller half in both copies and in each compile-time fragment. Both copies of `eliminate-duplicate-functions` compare bodies up to the numbering of their values, as MLIR's region equivalence does. The elaborated symbol passes now run after `lower-memory` in both native paths, so the import sits directly behind the elaborator's `lower-memory` (§Measurement, "What R3313 moved"). |
| The elaborator | R3250 (landed 2026-12-18) | The lowering reads the elaborator's module (`native::elaborate`) in both pipelines, `compile_mir` and the CLI's, and refuses a program with any instance the elaborator refuses (`Elaborated::whole`). `import_concrete_for_lowering` is gone: `lowering_detail::place_for_lowering` gives the elaborator's ops the one location and the names it gave, and the entry facts come from the signatures `lower-kgen-to-llvm` records. Over 194 programs at `O0` every module equals the old one up to function order, private-constant numbering, and which duplicate survives, with the same locations, and each refusal reads the same. |
| Uniqued locations | R3223 | Drop `#mojito.uniqued_loc` once a release uniques locations. |
| Definition generator | R3198 (landed 2026-12-17) | Not yet. `crates/mojito-dialect` defines 128 ops, 90 by hand and 38 by four macros. A generator alone would remove about 1,140 of the hand-written ones' 5,055 code lines, before its definition files are counted. R3291 counts again once stages W3 and W4 have added their ops (§Definition generator). |
| Upstream legality | R3199 | Replace the walker with `check_dialect_legality` once a release carries it. |

## Passes before the lowering

The lowering starts from the elaborator's module over the dialects, at the
point `CompiledProgram::concrete_before_final_passes` cuts the concrete
pipeline, the optimizing one or `MANDATORY_PIPELINE`. What is left of it
runs over the module's `kgen.func` ops (`kgen_to_llvm::finish_staged`).
`lower-memory`, the pass over every body that opens both pipelines, has
nothing to do there: the elaborator builds each instance lowered, as
upstream's does.
The elaborator's symbol passes run first, as upstream's
`buildFirstOptPipeline` opens: `eliminate-duplicate-functions`, then
`eliminate-dead-symbols` (`ELABORATED_SYMBOL_PASSES`). The body passes
then run in the order the pipeline names them
(`ConcretePipeline::final_body_passes`):

- the optimizing pipeline runs `lower-arg-conventions` and `mem-2-reg`,
  then `automatic-inline`, then `sroa`, `mem-2-reg`, and `canonicalize`,
  then `sroa`, `mem-2-reg`, `sccp`, `canonicalize`, and `cse`;
- the mandatory one runs `lower-arg-conventions` and `mem-2-reg`, then
  `always-inline`, then `sroa`, `mem-2-reg`, and `canonicalize`.

`lower-arg-conventions` (`transforms::lower_arg_conventions`) is
upstream's `LowerArgConventions`, its callee half first, as
`LowerArgConventionsPass` runs `lowerFuncOp` before it walks the calls.
The callee half rebinds each entry argument a body lowered before the
elaborator instantiated it binds as its generator did, not as the
instance does (`mir::entry_rebinding`): an address the instance passes by
value becomes the value, stored into a fresh `pop.stack_allocation` that
stands for the old argument (`applyPointerTransform`), and a value it
passes by address becomes the address, loaded from
(`applyValueTransform`). The function's `funcTypeGenerator` is retyped by
its arguments (`FuncOp::retype_arguments`). Each prologue op sits at the
location of the old argument's first user, as MIR places it; upstream puts
it at the argument's own location (R3314). In the caller half, at each
`kgen.call` it
loads an argument passing a `!lit.ref` where the instance's callee takes
the value, a `deinit` receiver the instance makes register-passable
included, then stores each owned argument of a type kept in memory into a
temporary of its own. MIR's copy decides which
(`mir::{loaded_call_operands, spilled_call_operands}`), from the callee's
declaration and the arguments' types. At each `kgen.call_indirect` that
spreads no pack it does the same by the callee value's function type
(`mir::{loaded_indirect_call_operands, spilled_indirect_call_operands}`),
as MIR's pass reads a `call.indirect` (R3330): a call through a
`def(element: T)` value keeps the template's reference to a `read` operand,
which the instance at `T = Int` passes by value. After elaboration no
method or witness call is left, so it reads those two ops alone.

Above the import, only `lower-memory` runs on MIR, and it changes none of
the elaborator's bodies but those whose slots the elaborator wrote.

`eliminate-duplicate-functions` (`transforms::eliminate_duplicate_functions`)
is the first pass over the ops. Two `kgen.func`s are duplicates when
their bodies are equivalent by Pliron's `region_eq`, MLIR's
`isRegionEquivalentTo`, locations included but not value names, which
MLIR's IR does not hold, and their ops carry the same location and
attributes but their symbol. While the
pass compares, each function spells its references to itself as no
symbol is spelled, so a recursive function matches its duplicate, as
MIR's copy does. A merge rewrites each reference MIR's
`replace_symbol_uses` reaches (`symbol_uses::replace_symbol_uses`): a
`kgen.call`'s and a `mojito.closure_make`'s callee, a variant op's
constructor, a function constant, and an operator call's or indirect
call's resolved method. It also redirects each struct's member table. A
function anything else names stays (`SymbolUses::named`), as MIR's
`pinned` keeps it. MIR's copy numbers a body's registers in the order it
names them before it compares, so both copies merge bodies alike up to
the numbering of their values.

The inliner (`transforms::automatic_inline`) is upstream's
`AutomaticInline` at an optimization level: `automatic-inline` at the
optimizing pipeline's, with its nested pipeline, and `always-inline` at
`-O0`, where `getInlineThreshold` is 0, so only always-inline callees are
spliced, and upstream's builder nests no pass. At `-O0` both copies follow
the calls of always-inline callees alone, which give upstream's splices
for every program the pin accepts, since the pin rejects a cycle of
always-inline calls (R3304). A module imported for the lowering keeps no
result span, so each `kgen.call` carries its own site
(`mojito_call_site`), which the splice gives a `kgen.source_loc` of the
callee, where upstream reads the call op's location (R3092). Once its walk
ends, the inliner erases each function it left dead, as upstream's
`isFunctionDead` finds them, and so does MIR's copy
(`transforms::eliminate_dead_symbols::erase_dead_functions`, R3310): on
`trait_defaults` ×16 it erases 1,474 functions, and the last
`eliminate-dead-symbols` erases 1.

The symbol passes and the translation check follow. Each pass in turn:

1. `sroa` (`transforms::sroa`), on both pipelines.
   - It is upstream's `SROA`: `ReplaceStructs` and `ReplaceArray` split an
     aggregate allocation into one per part, and `ReplaceStack`'s
     `foldRoundTrips` folds a bitcast that only round trips back to an
     allocation it keeps, at most `loopLimit` rounds.
   - Which parts a type splits into is
     `mojito_dialect::aggregate_parts`, which MIR's copy reads too. The
     dialects' copy asks the users through `pointer_uses`, in preorder,
     since Pliron's use lists keep no program order.
   - As MIR's copy does, it names what it plans first (the part allocations
     and part loads) and the extractions of each split store as it rewrites,
     so both copies leave the same text. An error slot never splits, since
     `mojito.body` and `lit.try` name theirs by register.
2. `mem-2-reg` (`transforms::mem_2_reg`), on both pipelines.
   - It is upstream's `Mem2Reg`: a store beneath a region op makes the
     allocation variant across it, and the edges into each region a
     terminator enters, out of the op, and from the op into a region carry
     its value. Upstream's `CFGAnalysis` (`hlcf::cfg`) lists those edges,
     and each interface adds the operands and arguments
     (`insert_variants`, `insert_argument_to_region`).
   - As MIR's copy does, it also asks that each load and stored value be of
     the allocation's type, origins aside, and leaves an error slot in
     memory, since `mojito.body` and `lit.try` name theirs by register. A
     value promoted at other origins than the load's makes a
     `lit.ref_to_pointer` whose types differ in origins alone, which its
     verifier allows, as `pop.load`'s does.
   - A lifetime marker that loses every allocation stays, empty, as
     upstream's `Mem2Reg` leaves it (`eraseOperands`), and `canonicalize`
     erases it: a marker's effects fall on its operands, so one naming none
     has none and is trivially dead, as MLIR's `wouldOpBeTriviallyDead`
     finds it.
   - A `lit.try`'s stub `else`, which stands for none, always takes the
     carried values and passes them on, so export still reads no `else`.
3. `sccp` (`transforms::sccp`), on the optimizing pipeline alone.
   - It asks each region op and terminator where control goes under the
     constants known so far (`ControlFlowNode::entry_targets`,
     `ControlFlowTerminator::branch_targets`), as upstream's
     `getEntryTargets` and `getBranchTargets` take attributes.
   - It folds by each op's own fold, and leaves its constants through the
     `OperationFolder` that `canonicalize` uses too
     (`transforms::fold_utils`), over those it made alone.
   - Its walk is the MIR copy's, not upstream's (R1262).
4. `canonicalize` (`transforms::canonicalize`, §Canonicalization), on both
   pipelines. The import builds each pass by name
   (`transforms::pass_named`).
5. `cse` (`transforms::cse`), on the optimizing pipeline alone.
   - It is nested on each `kgen.generator` and `kgen.func`
     (`transforms::on_each_function`), as upstream nests it on both. The
     module initializer is left as it is, as no MIR pass rewrites one.
   - Two ops match by Pliron's `operation_eq`, which ignores locations. A
     `kgen.source_loc`'s call sites are an attribute, so two at different
     sites stay apart.
   - What an op does is its declared effects (`effects::op_effects`). The
     dialects' round-trip tests check that each op declares exactly its MIR
     instruction's.
   - It merges only a register-passable trivial value or a `!lit.ref`
     (`transforms::trivial_types`), since MIR's registers also hold what
     upstream keeps in memory.
   - MLIR's pass also erases an op nothing reads. Neither copy does:
     `canonicalize` runs before each.
6. `dead-argument-elimination` (`transforms::dead_argument_elimination`), on
   the optimizing pipeline alone.
   - It changes each function and its calls in place, where upstream builds
     new calls.
   - Whether an op uses what it reads is its declared effects, as for `cse`.
   - It exports, reduces, and imports a function's declaration with MIR's
     `declaration_without_arguments`.
7. `eliminate-dead-symbols` (`transforms::eliminate_dead_symbols`).
   - Upstream follows symbol uses with an `AttrTypeWalker` over every
     attribute and type. Pliron has no walker into a type's or attribute's
     fields, so the pass exports each type, constant, and declaration to the
     MIR value it stands for, once, and searches it with MIR's
     `SymbolTable`.
   - It runs over the program after elaboration only. R3259 runs it over
     generators.
8. `check-llvm-translation` (`mojito_dialect::transforms::translation_check`), on the
   optimizing pipeline alone, as the driver runs
   `SpecializedProgram::translated`.
   - Upstream has no such pass: its conversion to LLVM and LLVM's verifier
     report these.
   - A finding is a failed function instantiation and prints as the MIR
     path's does. Only a value no LLVM type holds reads otherwise: it names
     its op, as upstream does, where MIR names a register.

Each pass's cases are modules in dialect text under
`tests/dialect_passes/<pass>/` (`tests/dialect_pass_test.rs`), over
generators too when upstream nests it on them.

A `kgen.source_loc` that crosses is converted by `lower-kgen-to-llvm`, as
upstream's `ConvertKGENSourceLoc` converts one its fold left.

- Upstream's fold reads the op's `callsite` location, whose locations hold
  lines and columns. MIR's sites are byte ranges, so the import places each
  one and the op keeps the points (`mojito.source_sites`). No pass reads
  source text.
- A site is placed by the driver's `SourceTexts`, at the call's `(` in the
  file's absolute path. An op's debug location is placed by the compile's own
  sources, so the import takes two locators.

## Canonicalization

`canonicalize` (`transforms::canonicalize`) is nested on each
`kgen.generator` and `kgen.func`, as upstream nests MLIR's `Canonicalizer`.

- **A fold is an op's own** (`fold::FoldInterface`), as upstream's
  `X::fold` is: a constant, or a value the op reads. `fold::Canonicalize` is
  upstream's `X::canonicalize`, on the ops that have one there (`pop.load`,
  `pop.store`, `kgen.param.assert`, `kgen.call_indirect`), and on
  `mojito.drop_reg`, a gap.
- **MIR and the dialects share each rule** (`mojito_dialect::fold`), which
  asks an operand's type and constant alone.
- **The rounds are MIR's**, not a worklist, so the two copies leave the same
  registers and constants in the same order.
- **A region op's patterns sit where upstream's do.**
  - `hlcf::canonicalizers` is `HLCFOpsCanonicalizers.cpp`.
  - `canonicalize::patterns` is what `Canonicalizer.cpp` adds to it.
  - `lit::canonicalizers` folds unread `lit.try` values, which no pattern of
    upstream's does (R3301).
- **A pattern rewrites through a `rewriter::PatternRewriter`**, at once, as
  MLIR's does, where MIR's defers the renaming to the end of a walk.
- **A new op takes the `if`'s location**, as upstream's `op.getLoc()` gives
  it. MIR's pass leaves a hoisted terminator without one.
- **New results are named only in a module that exports.** A lowering import
  names the error slots alone (`rewriter::error_slots`), so `PatternRewriter`
  names nothing there. A `try` that `simplify-cf` removes there takes its
  slot's name with it (`rewriter::forget_removed_slots`). Otherwise every
  later pass would read the function as an exporting one and fuse the
  locations of the ops it makes (R3311). A `try` without an `else` has unnamed values in either module.
- **A value takes an op's place only at the op's type** where a control-flow
  edge or a `lit.ref_to_pointer` reads that type, since the dialect verifier
  holds each to it, as MLIR's holds every fold. MIR's types differ by origin
  there and its verifier lets them, so MIR drops a few conversions the
  dialects keep. A kept one is no machine code.
- **`kgen.source_loc` folds** once its call-site chain reaches the frame its
  `inline_count` names, where upstream's count has gone negative.

The two copies agree on every case. Over 63 programs they also agree at the
optimizing pipeline's last `canonicalize` on 6,244 of 6,246 functions, and at
the mandatory pipeline's on 21,686 of 22,166. Of the rest:

- 476 differ by the conversions above alone.
- The `main` of `simd_comparison_dunders` also holds two `Bool`s as a
  `kgen.struct.create` of a constant, where MIR's holds the constant. The
  value is the same. MIR reads its constants once for each walk and the
  dialects as they change, so patterns may apply in another order, which is
  the likely cause and was not isolated.
- The other three hold a `kgen.source_loc`, which MIR's pass does not fold.

## Measurement

R3197 measured exit criterion 3 on 2026-12-17, R3216 again the same day
after R3214, R3215, and its own changes, and R3219, R3220, and R3221 the
focused lane after theirs, which is the table below; R3222 measured ×16
alone, and R3225 ×16, the benchmarks, and a sample of the corpus. R3251
measured both lanes again on 2026-12-18, once the import had ended, and its
section holds the current verdict. Each used step 2's harness
(`hlcf-dialect.md` §Measurement), extended by a second comparison:
`examples/pliron_dialect.rs`'s `mir` and `dialects` modes and
`scripts/bench-pliron-dialect run --comparison lowering`. R3257 deleted that
comparison with the MIR-to-LLVM lowering it measured against, so the
tables below are the record and the commands under §Reproducing no longer
run.

### What is compared

- **Both modes** compile the input to its drop-elaborated program
  (`elaborated_mir`) and take it to a verified `llvm` dialect module, as a
  native compile does before its cleanup passes.
  - `mir` elaborates with `mono`, runs the concrete pipeline and
    `lower_memory` over MIR, and lowers by `lower/`
    (`mojito_pliron::lower_to_llvm`).
  - `dialects` imports the generators, elaborates them
    (`Compiler::elaborate_generators`), runs the final passes and the
    pipeline (`mojito_pliron::finish_staged_program`), and lowers and
    checks legality (`mojito_pliron::lower_finished_to_llvm`).
- **Two windows** are timed in each run since R3251:
  - **the lowering** (`lowering_*`), criterion 3's comparison: `lower/`
    from the `LoweredMir`, against the conversions from the elaborator's
    module once the passes have run over it, with the time of
    `place-for-lowering`, which readies that module before the passes.
    The passes are outside it on both sides.
  - **the whole path** (`path_*`), from the drop-elaborated program both
    share, the import of generators and both elaborators included.
  - Until R3250 the measured window started from the concrete program
    before its final passes, and before R3226 from the final program after
    `lower_memory`, so the tables before R3251's measure the lowering
    alone.
- **Time** is the window's alone.
- **Memory** is the most the process's live heap grew during the window,
  counted by the tool's allocator. Resident memory would hide the lowering
  behind what the front end freed. Until R3251 the count was the thread's,
  which missed what both elaborators allocate on their own thread.
- The whole paths go to `path-summary.tsv`, and the same pairs' whole
  processes, wall time and peak resident memory as step 2 measured them,
  to `process-summary.tsv`.
- The phases are the `--timings` spans of the lowering, so `mojito
  compile --timings` prints them too.

### Inputs

- **Focused lane:** the eleven `benchmarks/compile` inputs and
  `trait_defaults` repeated 16 and 32 times. Step 2's ×64 does not
  elaborate: it passes the elaborator's 4,096-instance budget.
- **Corpus lane:** the focused set and every `assets/ok` fixture but the
  four that do not elaborate (R3180, R3204, R3205) and five the
  MIR-to-LLVM lowering refuses, which the dialect path lowers and runs
  (R3217): 2,093 inputs. From R3251 to R3330 the one the lowering
  through the dialects refused was left out too, `DIALECTS_REFUSE` in the
  script, now empty; R3251 measured all 2,093 and left it out of its
  aggregates.

### Focused lane

Release build, three alternating pairs, one input at a time. Limits:
time strictly below 1.20, memory strictly below 1.30.

| Input | MIR ms | Dialects ms | Time ratio (lower to upper) | Heap KiB, MIR / dialects | Heap ratio | Verdict |
|---|---|---|---|---|---|---|
| `add` | 2.3 | 4.4 | 1.86 (1.77 to 1.96) | 717 / 1,662 | 2.32 | fail |
| `collections_many` | 105.2 | 152.2 | 1.46 (1.38 to 1.54) | 33,379 / 44,743 | 1.34 | fail |
| `empty` | 0.3 | 0.4 | 1.28 (0.94 to 1.62) | 188 / 190 | 1.01 | time inconclusive, heap pass |
| `generic` | 2.1 | 4.1 | 1.95 (1.85 to 2.05) | 703 / 1,668 | 2.37 | fail |
| `hello` | 1.4 | 2.8 | 2.03 (1.88 to 2.19) | 442 / 1,162 | 2.63 | fail |
| `keyed` | 15.2 | 22.6 | 1.49 (1.48 to 1.50) | 6,773 / 8,770 | 1.29 | time fail, heap pass |
| `nested_generics` | 16.2 | 26.7 | 1.65 (1.63 to 1.67) | 6,936 / 9,962 | 1.44 | fail |
| `stdlib_heavy` | 16.8 | 27.4 | 1.63 (1.58 to 1.68) | 7,032 / 9,833 | 1.40 | fail |
| `trait_defaults` | 28.2 | 38.2 | 1.35 (1.33 to 1.37) | 8,567 / 15,028 | 1.75 | fail |
| `tstring` | 3.1 | 5.6 | 1.78 (1.68 to 1.88) | 1,072 / 1,944 | 1.81 | fail |
| `tuple` | 3.9 | 6.8 | 1.75 (1.73 to 1.78) | 1,209 / 2,700 | 2.23 | fail |
| `trait_defaults` ×16 | 491.5 | 679.9 | 1.38 (1.36 to 1.40) | 126,137 / 143,316 | 1.14 | time fail, heap pass |
| `trait_defaults` ×32 | 1,034.5 | 1,461.9 | 1.41 (1.38 to 1.44) | 251,546 / 284,718 | 1.13 | time fail, heap pass |
| All thirteen, summed per run | 1,718.5 | 2,432.8 | 1.41 (1.41 to 1.42) | 251,546 / 284,718 | 1.13 | time fail, heap pass |

Median phase times on ×16 after R3225, in milliseconds (five runs; 430
functions; 187,063 imported ops; final modules of 210,037 ops from MIR and
216,360 through the dialects):

| Phase | Dialects | MIR |
|---|---|---|
| `import` | 137 | |
| `guard-pointer-offsets` | 16 | |
| `lower-kgen-to-llvm` | 105 | |
| `lower-global-pop-to-llvm` | 18 | |
| `lower-pop-to-llvm` | 127 | |
| `lower-control-flow` | 41 | |
| `reconcile-unrealized-casts` | 2 | |
| `llvm-legality` | 26 | |
| `convert-debuginfo-to-llvm` | 25 | |
| `verify-module` | 139 | 109 |
| Everything | 644 | 486 |

### Corpus lane

R3216's run, not repeated since. Two alternating pairs, six inputs at a
time, each input's pairs serial. A heap aggregate is its largest input's:
over all 2,093 inputs that is `trait_defaults` ×32, now at 1.13.

| Aggregate | MIR s | Dialects s | Time ratio | Heap KiB, MIR / dialects | Heap ratio | Verdict |
|---|---|---|---|---|---|---|
| All 2,093 inputs | 14.9 | 26.4 | 1.77 (1.75 to 1.79) | 251,546 / 434,558 | 1.73 | fail |
| Without the two stress inputs | 13.4 | 23.8 | 1.77 (1.76 to 1.79) | 33,379 / 63,147 | 1.89 | fail |

- Per input, time: median 1.84, p90 1.99, largest 2.61
  (`pack_overload_variadic_position`). 2,060 inputs fail and 33 are
  inconclusive; none passes.
- Per input, heap: median 2.06, p90 2.42, largest 2.72
  (`int_literal_bool_lane`). Eight pass, among them `empty`, `math_exp`,
  and `simd_pow_dunders`.

### The whole compile

The front end and the elaborator take most of a compile, so the same
pairs compared as processes stay below both limits:

| Aggregate | MIR s | Dialects s | Time ratio | Peak KiB, MIR / dialects | Memory ratio |
|---|---|---|---|---|---|
| Focused lane | 44.3 | 45.1 | 1.018 | 2,380,524 / 2,449,928 | 1.030 |
| Corpus lane | 1247.4 | 1261.4 | 1.011 | 2,380,724 / 2,515,688 | 1.056 |
| Corpus lane without the two stress inputs | 1211.1 | 1224.0 | 1.011 | 609,228 / 609,356 | 1.000 |

This is not what criterion 3 bounds, and the process stops before the
cleanup passes and LLVM, which both paths share.

### What the measurement fixed

The first run measured 9.0 time and 4.4 heap on ×16. Three causes went
with it:

- **The type converter recomputed every type.** Each query exported the
  type and laid it out again, 23% of the lowering. `TypeConverter` now
  caches both, as MLIR's `TypeConverter` caches its conversions: 3.36 s to
  2.36 s on ×16.
- **An operand was cast where its converted value was at hand.**
  `llvm_lowering_utils::cast` now finds the value of the wanted type up
  the operand's own casts, as MLIR's `ConversionValueMapping` does. The
  casts before `reconcile-unrealized-casts` fell from 335,310 to 190,778,
  and the heap peak from 570 MB to 372 MB; the final module is the same.
- **Placing a span scanned the source text from its start**, the fault
  R3051 fixed in the shadow. `token::LineIndex` now places it by a
  search, for both lowerings and `SourceTexts`: the import of ×16 fell
  from 1,392 ms to 354 ms.

### What R3214 saved

R3197 measured 4.37 time and 2.88 heap on the focused lane, and 3.55 and
2.88 on the corpus lane. On ×16 alone, three runs of each build in
turn, medians, with the MIR lowering at 489 ms and 126,136 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 2,159 | 1,718 |
| Time ratio | 4.41 | 3.51 |
| Heap peak, KiB | 363,633 | 346,360 |
| Heap ratio | 2.88 | 2.75 |
| `import`, ms | 345 | 252 |
| `locate-ops`, ms | 104 | |
| `guard-pointer-offsets`, ms | 131 | 62 |
| `reconcile-unrealized-casts`, ms | 269 | 204 |
| Imported module, MB | 196 | 152 |
| Its locations, MB | 65 | 49 |

The module shrank by 44 MB and the peak by 18 MB, because the peak came
later, among the casts R3215 then removed.

### What R3215 saved

On ×16 alone, three runs of each build in turn, medians, with the MIR
lowering at 491 ms and 126,136 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 1,701 | 1,455 |
| Time ratio | 3.47 | 2.96 |
| Heap peak, KiB | 346,360 | 297,837 |
| Heap ratio | 2.75 | 2.36 |
| `llvm-legality-ops`, ms | 45 | 28 |
| `reconcile-unrealized-casts`, ms | 201 | 7 |

The casts each pass leaves for the next, all read: 81,508 after
`lower-kgen-to-llvm`, 81,913 after `lower-global-pop-to-llvm`, 22,904
after `lower-pop-to-llvm`, and none after `lower-control-flow`, where
190,778 were left before. The final module is the same 236,472 ops.

### What R3216 saved

On ×16 alone, medians, with the MIR lowering at 490 ms and 126,137 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 1,455 | 798 |
| Time ratio | 2.96 | 1.63 |
| Heap peak, KiB | 297,837 | 218,207 |
| Heap ratio | 2.36 | 1.73 |
| `import`, ms | 249 | 138 |
| `guard-pointer-offsets`, ms | 61 | 37 |
| `lower-kgen-to-llvm`, ms | 240 | 111 |
| `lower-pop-to-llvm`, ms | 320 | 169 |
| `lower-control-flow`, ms | 107 | 72 |
| `convert-debuginfo-to-llvm`, ms | 91 | 27 |
| `llvm-legality`, ms | 52 | 29 |
| `verify-module`, ms | 279 | 168 |
| Imported module, MB | 152 | 121 |

The causes a sampling profile named:

- **Each op owned its location.** The 184,209 located ops of the import
  share 7,458 locations, yet each was built for its op, call-site chain
  included, and copied in full for every op a conversion wrote. That was
  41% of the import and most of `convert-debuginfo-to-llvm`. An op now
  holds a key to the context's one copy, as an MLIR op does.
- **The same facts were computed at every op.** The import built a type
  for each register (39% of it), `lower-kgen-to-llvm` laid a struct out
  again at each of its ops (30%), and `lower-pop-to-llvm` searched a list
  of about 60 forms for each op (24%) and the module for each struct
  declaration (15%).
- **Most of the unexplained verification time was the allocator's.** The
  passes freed the locations' small blocks one at a time, and glibc
  joined them at the first large allocation after, which was the
  verifier's: 118 ms of it went when its fast bins were turned off, while
  the MIR path's did not move. With the locations shared there is nothing
  to join.

### What R3219 saved

On ×16 alone, medians, with the MIR lowering at 490 ms before and 503
after, and 126,137 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 798 | 752 |
| Time ratio | 1.63 | 1.53 |
| Heap peak, KiB | 218,207 | 210,867 |
| Heap ratio | 1.73 | 1.67 |
| `guard-pointer-offsets`, ms | 37 | 31 |
| `lower-control-flow`, ms | 72 | 64 |
| `verify-module`, ms | 168 | 148 |
| Ops after `guard-pointer-offsets` | 232,121 | 209,593 |
| Ops at the peak | 333,972 | 311,444 |
| Ops in the final module | 236,472 | 216,360 |

A check is now one `mojito.trap_if` where it was an `hlcf.if` of two
regions, and the function's checks share one block per trap category. As
`compile --emit plir --native-opt 0` prints the two modules, each holds
16,238 `llvm.cond_br` and 7,160 `llvm.call` ops; the dialect path's holds
21,297 `llvm.br` ops and the MIR path's 21,726.

### What R3220 saved

Counted by reader after `lower-global-pop-to-llvm` on ×16, 26,573 of the
81,913 casts were read by nothing but another cast, a struct of one field
being that field, and most of the rest had a twin or a reader that needed
no cast:

- **One cast per value and type**, where the value is defined, and none of
  another cast: 31,745 fewer ops at the peak.
- **A reader takes the value itself** when its lowering reads no more of
  the operand's type than the LLVM type it converts to (an address loaded
  or stored through or retyped, a condition, a scalar an edge carries) or
  the scalar the native ABI holds it as (the lane ops, from a value spelled
  as another type of that scalar): 32,051 fewer. An aggregate is always
  read at its type, which lays out its storage.

On ×16 alone, medians, with the MIR lowering at 503 ms before and 487
after, and 126,137 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 752 | 731 |
| Time ratio | 1.53 | 1.50 |
| Heap peak, KiB | 210,867 | 143,339 |
| Heap ratio | 1.67 | 1.14 |
| `lower-pop-to-llvm`, ms | 167 | 150 |
| `lower-control-flow`, ms | 64 | 51 |
| Ops at the peak | 311,444 | 247,648 |
| Casts after `lower-kgen-to-llvm` | 81,508 | 17,540 |
| Casts after `lower-global-pop-to-llvm` | 81,913 | 18,117 |
| Casts after `lower-pop-to-llvm` | 22,904 | 5,110 |

Of the 18,117, about 14,000 pass a value yet to convert to an `llvm` op
already written, such as a field `kgen.struct_create` stores, and 3,162 are
aggregates a `pop.store` writes. The final module is the same 216,360 ops.

### What R3221 saved

On ×16 alone, medians, with the MIR lowering at 487 ms before and 491
after, and 126,137 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 731 | 680 |
| Time ratio | 1.50 | 1.38 |
| Heap peak, KiB | 143,339 | 143,316 |
| Heap ratio | 1.14 | 1.14 |
| `lower-global-pop-to-llvm`, ms | 15 | 17 |
| `lower-pop-to-llvm`, ms | 150 | 131 |
| `lower-control-flow`, ms | 51 | 42 |
| `llvm-legality-ops`, ms | 17 | 6 |
| `reconcile-unrealized-casts`, ms | 5 | 1 |
| `convert-debuginfo-to-llvm`, ms | 22 | 28 |
| `verify-module`, ms | 144 | 141 |
| Ops after `lower-global-pop-to-llvm` | 247,648 | 249,026 |

Each pass of the group reads a function the one before it just read, and
`lower-pop-to-llvm` no longer finds each op's function from the op.

**Nesting does not gather a function's ops.** A pass that rewrites an op
erases it, and the next op written takes that slot, so the group's ops land
in their own function's slots whether the three passes run over one function
or over the module. Counting how far each op's slot is from that of the op
before it, in the module's order, shows the same scatter either way:

| ×16 | Ops | Over 16 slots from the op before | Over 1,024 |
|---|---|---|---|
| Before the group | 249,026 | 64,463 | 48,345 |
| After it, nested | 216,360 | 83,926 | 42,330 |
| After it, each pass over the module | 216,360 | 83,312 | 42,932 |
| The module copied into a fresh context | 216,360 | 860 | 857 |

The far ops are there before the group runs: the import fills the arena in
order, and what the module's passes then write, `guard-pointer-offsets`'
checks and `lower-kgen-to-llvm`'s and `lower-global-pop-to-llvm`'s ops, goes
to the arena's end. Verifying the copy takes 106 to 115 ms the first time,
so about 30 ms of the verification is still the scatter.

### What R3222 saved

On ×16 alone, medians of five alternating runs, with the MIR lowering at
487 ms and 126,137 KiB:

| ×16 | Before | After |
|---|---|---|
| Lowering, ms | 682 | 657 |
| Time ratio | 1.40 | 1.35 |
| Heap peak, KiB | 143,316 | 143,316 |
| `llvm-legality-ops`, ms | 6 | none |
| `llvm-legality`, ms | 26 | 26 |

The walk itself was 6 ms of the 25; the rest is spread over the other
phases, within a few ms each.

### What R3225 saved

Medians of five runs on the sample (every twelfth `assets/ok` fixture,
174 inputs, six at a time), summed, and of ×16 alone:

| | Sample before | After | ×16 before | After |
|---|---|---|---|---|
| MIR lowering, ms | 1,135 | 1,123 | 489 | 486 |
| Lowering, ms | 1,851 | 1,685 | 671 | 644 |
| Time ratio | 1.63 | 1.50 | 1.37 | 1.32 |
| Time ratio less the import | 1.26 | 1.13 | 1.09 | 1.04 |
| `guard-pointer-offsets`, ms | 105 | 62 | 31 | 16 |
| `lower-kgen-to-llvm`, ms | 369 | 316 | 109 | 105 |
| `lower-pop-to-llvm`, ms | 358 | 332 | 134 | 127 |

Which declarations a lowering reads, counted over 45 programs:

| Declarations | Declared | Read |
|---|---|---|
| Structs | 1,561 | 1,420 |
| Functions | 1,159 | 1,159 |
| Traits | 1 | 0 |

- **A module declares little it never reads**, so waiting for a type to ask
  for its struct would save a tenth of the structs at most. Since R3563 none
  is exported: the converter reads a struct's own op when a type asks for it.
- **The cost was exporting the same thing again.** Each declaration rebuilt
  every type and parameter expression it names, and each op that asked for
  one rebuilt it too. A Pliron handle is unique to its node in its context,
  so `ExportContext` keeps what each stands for.
- **And exporting what no lowering reads**: a struct's associated members,
  witness tables, and explicit-destroy facts.
- A function's declaration is read once, by the conversion of its op, and
  no longer held.
- The signature's types lower through the converter's cache, and a
  function's parameter bindings are computed once on both paths.
- `guard-pointer-offsets` asked for every op's effects. An op that reads no
  offset pointer needs them only to end a check earlier in its block.

### What R3226 moved

The import now sits above the final passes, so the lowering's phases hold
them, and the import takes the functions they would have removed. A native
compile's `--timings`, release build, the median of five runs in ms:

| Phase | `hello_world` before | After | `collections_many` before | After |
|---|---|---|---|---|
| `mir-concrete` | 61.5 | 59.5 | 2,324 | 2,276 |
| `pliron-compile` | 3.1 | 4.7 | 194 | 272 |
| its `import` | 0.7 | 1.1 | 36 | 55 |
| its `dead-argument-elimination`, over MIR | | 0.4 | | 24 |
| its `eliminate-dead-symbols` | | 0.5 | | 11 |
| its `resolve-source-locations` | | under 0.1 | | 0.9 |
| its `check-llvm-translation` | | under 0.1 | | 1.3 |
| The whole compile | 191.6 | 191.9 | 3,262 | 3,328 |

- The import costs half again as much, as expected until the inliner runs
  over the ops (R3237) and leaves nothing dead to import.
- `eliminate-dead-symbols` took 16 ms over MIR.
- The rest of what `pliron-compile` gained is copying the program. One copy
  remains after R3292, since `lower_memory` takes its program by value.
- The MIR path's phases did not move.

### What R3292 moved

`dead-argument-elimination` now runs over the ops, so the MIR program is no
longer pruned before the import. Measured as R3226 was, in ms:

| Phase | `hello_world` before | After | `collections_many` before | After |
|---|---|---|---|---|
| `mir-concrete` | 59.5 | 59.7 | 2,276 | 2,281 |
| `pliron-compile` | 4.7 | 4.6 | 272 | 259 |
| its `import` | 1.1 | 1.1 | 55 | 56 |
| its `dead-argument-elimination` | 0.4 | 0.5 | 24 | 11 |
| its `eliminate-dead-symbols` | 0.5 | 0.4 | 11 | 8.9 |
| The whole compile | 191.9 | 190.4 | 3,328 | 3,297 |

- The "before" columns are R3226's. `mir-concrete`, which this did not move,
  differs by under 1% between the two sets of runs.
- A caller now keeps the pure ops that computed an operand it no longer
  passes, as upstream's does. LLVM removes them above `O0`.

### What R3227 moved

The last `cse` now runs over the ops. Measured as R3226 was, in ms:

| Phase | `hello_world` before | After | `collections_many` before | After |
|---|---|---|---|---|
| `mir-concrete` | 60.7 | 58.8 | 2,273 | 2,243 |
| its last `cse` | 0.7 | | 46 | |
| `pliron-compile` | 4.8 | 5.1 | 260 | 282 |
| its `import` | 1.1 | 1.1 | 56 | 56 |
| its `cse` | | 0.6 | | 22 |
| The whole compile | 196.4 | 190.4 | 3,282 | 3,279 |

- The whole compile differs by no more than its runs do.
- A hash of each op's handles in place of Pliron's `operation_hash`, which
  walks its types, took the 22 ms to 13. It is not worth a second copy of
  what `operation_eq` compares.
- **Constants declared no effects**, so `op_effects` took one for an op that
  may do anything, a call included, and `guard-pointer-offsets` checked an
  offset pointer again after each constant. So did
  `kgen.is_run_in_comptime_interpreter`, `kgen.source_loc`,
  `mojito.store_to_mem`, and `mojito.value_copy`. Each now declares its MIR
  row's. Of the 522 programs, 6 lose between 1 and 4 checks, and each then
  makes as many as through the MIR lowering. With the old answers put back
  in that pass alone, every object file is byte-identical.

### What R3229 moved

The last `canonicalize` now runs over the ops. The "before" build differs in
the seam alone. Medians of five runs of a release build, in ms:

| Phase | `hello_world` before | After | `collections_many` before | After |
|---|---|---|---|---|
| `mir-concrete` | 59.3 | 57.6 | 2,246 | 2,156 |
| its `canonicalize`s | 1.7 | 0.9 | 160 | 79 |
| `pliron-compile` | 5.1 | 5.7 | 277 | 318 |
| its `import` | 1.1 | 1.1 | 56 | 56 |
| its `canonicalize` | | 0.9 | | 42 |
| its `cse` | 0.6 | 0.3 | 22 | 19 |
| The whole compile | 159.7 | 157.0 | 3,170 | 3,112 |

- The lowering gains the pass, at about half what the MIR pass took.
- **Two of 28 programs change at `O0`**, `reflection_source_location` and
  `debug_assert_default_mode`. Their locations fold before `cse` and the
  symbol passes, as upstream's do, so more merges after them. Both print
  what the VM prints.
- With the pre-elaboration passes off, 25 of the 28 are refused before and
  after, at `mojito.literal_materialize` (R3090). Of the other three, two
  are byte-identical, and `closures` has the same code and one more row in
  its line table, a hoisted `return`'s.

### What R3230 moved

`sccp` now runs over the ops. Medians of five runs of a release build, in
ms:

| Phase | `hello_world` before | After | `collections_many` before | After |
|---|---|---|---|---|
| `mir-concrete` | 57.7 | 58.1 | 2,139 | 2,144 |
| its `sccp` | 0.2 | | 14 | |
| `pliron-compile` | 5.5 | 6.0 | 308 | 331 |
| its `import` | 1.0 | 1.1 | 55 | 55 |
| its `sccp` | | 0.6 | | 27 |
| its `canonicalize` | 0.8 | 0.5 | 38 | 34 |
| its `cse` | 0.3 | 0.3 | 18 | 18 |
| The whole compile | 174.4 | 174.3 | 3,193 | 3,225 |

- **The machine code of all 288 programs is unchanged** at `O0`. Two object
  files differ, in one line number each: `reflection_source_location` and
  `debug_assert_default_mode`. A subprogram's line is its first located
  op's (R3163). In `main` that is now another of the constants its source
  locations fold to, since `sccp` folds them before `canonicalize` does, as
  upstream's does. Both print what the VM prints.
- The two copies of `sccp` leave the same text for every function of those
  programs, 116,003 with the pre-elaboration passes on and off, but the
  five that hold a source location, which MIR has no fold for.
- With the pre-elaboration passes off, 192 of the programs are refused
  before and after, 190 of them at `mojito.literal_materialize` (R3090) and
  two that do not elaborate. The other 96 are byte-identical.

### What R3231 moved

`mem-2-reg` now runs over the ops, last on the mandatory pipeline too, so
the import there sits directly behind `sroa`.

- **The object files of 312 programs are byte-identical** at `O0`, against
  a build of the commit before: 261 of every eighth `assets/ok` fixture with
  the pre-elaboration passes on, and 51 of every sixteenth with them off.
  The other 80 of those are refused before and after with the same words,
  79 at `mojito.literal_materialize` (R3090).
- **The two copies leave the same text** for each function of 392 programs
  staged just above the pass, every eighth fixture on the optimizing
  pipeline and every sixteenth on the mandatory one, as for the 36 cases
  under `tests/dialect_passes/mem-2-reg`, through `kgen.func` and
  `kgen.generator` alike.
- **The import for the lowering names a `lit.try` handler's error slot**,
  as it names the function's. Without the name the pass took the slot of a
  `try` whose handler reads nothing for an allocation like any other, and
  promoted it where MIR's pass keeps it.
- **The import for the lowering takes a body whose splices are not yet
  cleaned** (`MirFunction::fresh_splices`). The last `mem-2-reg` cleans
  them, and on the mandatory pipeline that is now the dialects' copy. The
  round trip still refuses them, since export would not give them back.

### What R3232 moved

`sroa` now runs over the ops, and with it the first `mem-2-reg` and
`canonicalize` behind the inliner, so the import sits directly behind
`automatic-inline`, and behind `always-inline` on the mandatory pipeline.
Medians of five runs of a release build, in ms:

| Phase | `hello_world` before | After | `collections_many` before | After |
|---|---|---|---|---|
| `mir-concrete` | 58.2 | 56.4 | 2,144 | 2,041 |
| its `sroa`s | 0.2 | | 20 | |
| its `mem-2-reg`s | 0.2 | 0.1 | 13 | 5 |
| its `canonicalize`s | 0.9 | | 80 | |
| `pliron-compile` | 6.4 | 7.4 | 361 | 439 |
| its `import` | 1.1 | 1.1 | 57 | 56 |
| its `sroa`s | | 0.6 | | 32 |
| its `mem-2-reg`s | 0.5 | 0.4 | 20 | 29 |
| its `canonicalize`s | 0.6 | 1.2 | 39 | 78 |
| The whole compile | 191.1 | 190.4 | 3,265 | 3,235 |

- **The machine code of all 298 programs that compile is unchanged** at
  `O0`, against a build of the commit before: 261 of every eighth
  `assets/ok` fixture with the pre-elaboration passes on, and 130 of every
  sixteenth with them off, of which 93 are refused before and after with
  the same words, most at `mojito.literal_materialize` (R3090).
- **One object file differs, in one line number**:
  `debug_assert_default_mode`, whose LLVM IR is the same but for value
  names. The `canonicalize` behind the inliner now runs over the ops, where
  a source location folds on its own op, which MIR's has no fold for, so
  `main`'s first located op, which gives its subprogram's line (R3163), is
  another constant, as in "What R3230 moved". It prints what the VM prints.
- **The two copies leave the same text** for each function of 651 programs
  staged above each `sroa`: every eighth fixture above the first and
  above the second on the optimizing pipeline, and every sixteenth above
  the one on the mandatory pipeline, as for the 24 cases under
  `tests/dialect_passes/sroa` that reach the pass, through `kgen.func` and
  `kgen.generator` alike.
- **Those 24 cases are now ones the dialects can import.** Eighteen of
  them were rewritten: each `+` or `*` on the `Int` struct now computes on
  its `!kgen.simd` lanes, four declare `SIMD`, and three gained `decls`
  rows for the functions they call (`forwarded_from_kept_slot` also no
  longer passes a `String` where a literal's constructor is called). In the
  four that newly declare `SIMD`, an `Int` allocation now splits into its
  `_mlir_value`, as a program's does. The 25th, `struct_named_call`, is an
  error case, whose input the loader refuses before any pass runs.

### What R3237 moved

`automatic-inline` and `always-inline` now run over the ops, so the import
sits above the inliner of both concrete pipelines. Medians of three runs of
a release build on the focused lane, in ms and KiB. The lowering's window
now starts above the inliner on both paths, so it holds the inliner after
the move and not before:

| ×16 | Before | After |
|---|---|---|
| The MIR path's lowering | 1,740 ms, 770,768 KiB | 6,418 ms, 842,096 KiB |
| The dialect path's lowering | 1,468 ms, 484,314 KiB | 4,432 ms, 375,425 KiB |
| Its `automatic-inline`, nested passes included | | 2,858 |
| The MIR path's `automatic-inline`, the growth of its `elaborate` phase | | 4,757 |
| The dialect path's whole process, `/usr/bin/time` | 10.9 s, 1,311 MB | 9.2 s, 880 MB |

- **The focused lane's ratios fall** from 0.85 time and 0.63 heap to 0.67
  and 0.44 over all inputs, since the dialects' inliner is the faster.
- **The op arena does not double.** On ×16 the import holds 223,513 ops,
  the inliner's peak is 223,703, and 204,055 are left after it. The
  lowering still peaks at 255,909 after `lower-global-pop-to-llvm`, as it
  does with the seam unmoved, under the 262,144 slots at which the arena
  doubles. ×32 imports 443,257 ops and peaks at 508,901 both ways. These
  counts came from a temporary probe counting the live ops after each
  pass, and after each function inside the inliner.
- **The machine code of all 303 programs that compile is unchanged** at
  `O0`, against a build of the same tree with the seam unmoved: 261 of
  every eighth `assets/ok` fixture with the pre-elaboration passes on,
  and 131 of every sixteenth with them off, of which 89 are refused before
  and after with the same words, at `mojito.literal_materialize` (R3090).
  `debug_assert_default_mode`'s object, one line apart since R3232, is
  now byte-identical: its source location keeps its call site.
- **37 object files differed in DWARF alone**, 27 in the line table and 10
  also in their `DW_TAG_inlined_subroutine` ranges. R3311 found two causes.
  - In `with` and `try` bodies, `simplify-cf` left a removed `try`'s slot
    named. Every later pass then read the function as an exporting one,
    fused the locations of the ops it made, and left them at line 0. The
    slot now loses its name with the `try`.
  - The rest come from MIR. On the dialects, the branch into a call's error
    region, which a raise spliced in place takes, keeps the caller's
    location, as upstream's caller ops do (`template_method_raises`, a
    `for` loop's exit through `__next__`). MIR's lowering locates it from
    the enclosing op instead. A function's `hlcf.return` keeps the location
    it was imported with, where MIR's lowering locates it from the register
    it returns after the nested pipeline. Both happen because a `MirTerm`
    carries no location (R3161).
  - Over every sixteenth `assets/ok` fixture since then, 121 of 131 objects
    are byte-identical with the seam unmoved, and the other 10 differ only
    in those rows.
- **MIR's mandatory splice is upstream's.** It no longer erases the
  caller's unread ops after a splice, walks a spliced body again, splices
  a call other than a direct one, names spliced lifecycles, or records a
  fresh splice, as `automatic-inline`'s did not. Of the two that changed
  code, the re-walk spliced the calls a callee kept after its own run,
  which upstream's `inlineNode`, walking only the call sites it gathered
  first, does not; without it a self-recursive `@always_inline` function
  no longer overflows the compiler's stack (R925).
- **`canonicalize` no longer panics** on a chain of conversions through
  two references (`tests/dialect_passes/canonicalize/conversion_chain_through_two_references`):
  a fold whose target `retype_reference_readers` replaced now targets the
  `mojito.pointer_convert` that replaced it. It hit 14 programs with the
  pre-elaboration passes off.

### What R3238 moved

`lower-arg-conventions` now runs over the ops, so the import sits directly
behind `lower-memory`. Object files at `O0`, against a build of the
previous tree, with the same caches:

- **With the pre-elaboration passes on**, 260 of the 261 objects of every
  eighth `assets/ok` fixture are byte-identical through the dialects, and
  all 65 of every sixteenth through MIR. The machine code of the other,
  `field_view_beside_field_store`, is unchanged. Two of its line rows
  went, at line 0: the lifetime end after a call whose owned argument
  was spilled is now at the call's location, where MIR's copy had left it
  unlocated. Upstream's pass builds every op it makes at a call site at
  the call's location, and both copies now do.
- **With them off**, every sixteenth fixture (131): 40 are byte-identical,
  89 are refused before and after, at `mojito.literal_materialize`
  (R3090), and 2 differ in DWARF alone. In those two a function returning
  a parameter or a local now has a row at the span of the load
  `mem-2-reg` removes, since the import sits above it. A `MirTerm`
  carries no location (R3161).
- **What `lower-memory` changes there.** Over every twelfth fixture (174),
  run on the VM with a temporary probe, `lower-memory` changed 1,143
  bodies of the elaborator's output, in 91 programs. Each was its rebind
  of entry registers. Its slot lowering changed none of the 8,749 bodies
  it lowered again, and its result slots none. So the import cannot pass
  above it until that rebind runs over the ops (R3313).
- **What `lower-arg-conventions` rewrites there.** Over the same programs,
  its caller half here and over the elaborator's compile-time fragments
  rewrote only direct calls: 20,079 loads at 19,878 calls, and 2,317
  calls with temporaries. No call through a bound, a function value, or a
  method op met it.

### What R3313 moved

The rebind of an instance's entry registers left `lower-memory` for
`lower-arg-conventions`' callee half, upstream's `lowerFuncOp`, and the
elaborated symbol passes now run after `lower-memory`, so the import sits
directly behind the elaborator. Object files at `O0`, against a build of
the previous tree, with separate caches:

- **With the pre-elaboration passes on**, 260 of the 261 objects of every
  eighth `assets/ok` fixture are byte-identical through the dialects, and
  all 63 objects of every thirty-second through MIR (2 more are refused
  before and after, in the same words). The other, `if_to_select`, now
  merges `use_same$REMOVED_ARG` into `use_true$REMOVED_ARG` on both paths:
  once each has lost its unused argument, the two bodies are alike but
  for their register numbers, which MLIR's region equivalence does not
  compare. Only the call targets move, and its output is unchanged on the
  VM and both native paths.
- **With them off**, every sixteenth fixture (130): 37 are byte-identical,
  and 93 are refused before and after in the same words.
- **The duplicate merge.** `debug_assert_default_mode`, whose pair MIR's
  identity once kept apart by register numbering alone, compiles to the
  same objects before and after on both paths.
- **The heavy round trip.** `concrete_before_final_passes` now holds the
  elaborator's dead and duplicate instances, which the import admits; the
  `CONCRETE_ROUND_TRIPS` sweep checks the corpus in the nightly lane.
- **The bench window.** `lowering_ns` of `scripts/bench-pliron-dialect`
  starts at the import, so it now includes the two symbol passes on the
  dialects' side, and MIR's side no longer does.

### Where the rest went with the import

At R3313, on ×16 the dialect path takes 158 ms more than the MIR path's 486, 0.32
of it, where the budget is 0.20:

| Cause | ms | Share of the MIR lowering | Entry |
|---|---|---|---|
| The import from MIR, which upstream's pipeline has no counterpart for | 137 | 0.28 | R3250 (W1.26) |
| The one legality walk, which the MIR path has no counterpart for | 26 | 0.05 | none: the check of the finished module |
| The final verification, beyond the MIR path's 109 ms | 30 | 0.06 | none: Pliron's one op arena |
| `convert-debuginfo-to-llvm` | 25 | 0.05 | R3223 |
| The conversions, 309 ms with the reconciliation, beyond the 377 ms the MIR path lowers in | -68 | -0.14 | |

- **The verification** takes longer over nearly as many ops, 216,360 to
  the MIR path's 210,037. Pliron keeps every op of a context in one arena,
  where MLIR allocates each, so an op a later pass inserts sits far from
  its neighbors, and upstream's nesting does not change that ("What R3221
  saved"). Copying the module to gather it costs more than the 30 ms it
  saves, so no entry owns the cause.
- **The import alone is over the budget**, so criterion 3 cannot be met
  while the path builds its module from MIR ("Without the import").

The rows sum to 150 ms; the rest is between the phases.

The heap is 1.13 times the MIR path's on the focused lane, within the
budget of 1.30:

- On ×16 the module holds 187,063 ops imported, 208,222 after
  `guard-pointer-offsets`, 237,197 after `lower-kgen-to-llvm`, 249,026
  after `lower-global-pop-to-llvm`, and 216,360 at the end. Pliron's op arena doubles as it passes 262,144 slots
  of 256 bytes, and never shrinks, so the peak has to stay under that.
- Nine of the thirteen inputs are still over 1.30 on their own. In the two
  looked into, the casts are not the cause. On `hello`, now at 2.47, the
  import takes 605 KiB where the whole MIR lowering takes 442 (R3250).
  `trait_defaults`, at 1.72, holds 18,190 ops at its peak, 1,377 of them casts, so it would pass
  the arena's doubling at 16,384 without them.

### Without the import

The dialect path's time less its `import` phase, against the MIR
lowering's, before and after R3225. It projects what ending the import
leaves; it measures no such path:

| Input | Time ratio | Less the import, before | After |
|---|---|---|---|
| `trait_defaults` ×16 | 1.32 | 1.09 | 1.04 |
| `hello` | 1.85 | 1.51 | 1.34 |
| `add` | 1.71 | 1.42 | 1.27 |
| `stdlib_heavy` | 1.50 | 1.22 | 1.13 |
| The eleven benchmarks summed | 1.40 | 1.15 | 1.06 |
| Every twelfth `assets/ok` fixture, 174 summed | 1.50 | 1.26 | 1.13 |

- Both sums would pass the 1.20 limit.
- 106 of the 174 would pass on their own, where 15 did. What is left of a
  small program's cost is spread over the passes, with no one cause: each
  op is written, read, and verified as an op of its own.
- R3251 (W1.27) measured the path once the import had ended: less the
  import there is less to do, but each op the conversions read lies
  farther from the last (§What R3251 measured).

### What R3251 measured

Both lanes on 2026-12-18, with the import ended (R3250) and the two
windows of §What is compared.

The focused lane, release build, three alternating pairs, one input at a
time, medians:

| Input | MIR ms | Dialects ms | Time ratio | Heap ratio | Path time ratio | Path heap ratio |
|---|---|---|---|---|---|---|
| `add` | 2.3 | 4.1 | 1.72 | 0.51 | 1.05 | 1.22 |
| `collections_many` | 103.6 | 147.5 | 1.42 | 0.18 | 0.83 | 1.00 |
| `empty` | 0.3 | 0.1 | 0.23 | 0.03 | 1.36 | 0.99 |
| `generic` | 2.3 | 3.6 | 1.55 | 0.41 | 1.07 | 1.37 |
| `hello` | 1.4 | 2.5 | 1.79 | 0.71 | 1.13 | 1.54 |
| `keyed` | 15.3 | 23.3 | 1.53 | 0.16 | 0.99 | 1.04 |
| `nested_generics` | 15.9 | 26.0 | 1.62 | 0.20 | 0.92 | 1.16 |
| `stdlib_heavy` | 17.4 | 27.0 | 1.55 | 0.18 | 0.95 | 1.16 |
| `trait_defaults` | 28.9 | 39.8 | 1.39 | 0.14 | 0.89 | 0.68 |
| `tstring` | 3.2 | 5.6 | 1.75 | 0.41 | 1.04 | 1.23 |
| `tuple` | 3.9 | 6.8 | 1.71 | 0.42 | 1.04 | 1.26 |
| `trait_defaults` ×16 | 502.4 | 795.0 | 1.59 | 0.07 | 0.81 | 0.49 |
| `trait_defaults` ×32 | 1,054.1 | 1,722.3 | 1.63 | 0.07 | 0.76 | 0.48 |
| All thirteen | 1,752.9 | 2,808.2 | **1.60** | **0.07** | **0.80** | **0.48** |

The corpus lane, two alternating pairs, six inputs at a time. One input,
`assets/ok/template_method_callable_parameter.mojo`, is refused by the
lowering through the dialects (R3330), so the aggregates are over the
other 2,092:

| Aggregate | MIR s | Dialects s | Time ratio | Heap ratio | Path time ratio | Path heap ratio |
|---|---|---|---|---|---|---|
| All 2,092 inputs | 15.3 | 25.4 | **1.65** | **0.07** | **1.01** | **0.48** |
| Without the two stress inputs | 13.7 | 22.8 | 1.66 | 0.18 | 1.02 | 0.82 |

- Per input, the lowering's time: median 1.66, p90 1.84, largest 4.19
  (`comptime_pow_applies_dunder`). Three pass and 79 are inconclusive.
  Every input passes in heap.
- Per input, the whole path: time median 1.04 and p90 1.08, 2,084 below
  1.20; heap median 1.22 and p90 1.30, 1,912 below 1.30, the largest
  1.60 (`comptime_if_symbolic_conditional_conformance`).
- The whole processes: 0.85 in time and 0.41 in peak resident memory on
  the focused lane, 1.006 and 0.41 on the corpus lane.

The lowering's heap passes for a reason that says little: the conversions
rewrite ops in an arena the elaborator has already grown, where `lower/`
builds its module from nothing. The whole path's heap is the fairer
comparison, and it passes on both aggregates; a small program pays for its
imported generators there (`hello` at 1.54).

**Where the time goes.** On ×16, medians of three, with the MIR lowering
at 502 ms, 114 of them its verification:

| Cause | ms | Share of the MIR lowering | Entry |
|---|---|---|---|
| `place-for-lowering`, which rewrites every op of every raw instance before the passes | 135 | 0.27 | R3328, landed: 24 ms after it ("What R3328 saved") |
| The conversions, 499 ms, beyond the 388 the MIR lowering takes before its verification | 111 | 0.22 | R3329: measured, not to be fixed ("What R3329 measured") |
| The final verification, 166 ms | 52 | 0.10 | R3329, as above |
| The type converter and the time between phases | 7 | 0.01 | |

- **`place-for-lowering`** is 7,393 ms of the corpus lane's 15,337: 0.48
  of the MIR lowering. Less it, the lowering is 1.17 on the corpus lane and
  1.34 on the focused lane, which its two stress inputs carry: per input
  the focused median is then 1.12.
- **It has no one hot spot.** Of its 130 ms on ×16, reading each op's
  fused spans and uniquing them takes 80, unnaming the values 33, and
  setting the locations 18. It runs over the elaborator's 2,379 items and
  206,797 ops, where 695 items and 191,786 ops are left after the passes.
- **Where the ops lie.** Copied into a fresh context after the passes
  (`clone_operation_into_context`), the module converts in 413 ms rather
  than 501 and verifies in 158 rather than 168. The copy takes 380 ms, so
  it costs more than it saves, as at R3221, but it now saves about 100 ms
  where R3221 measured 30 on the verification of a copy: the elaborator
  and the passes write ops through the arena's freed slots ("What R3221
  saved", "Nesting does not gather a function's ops").
- **What is left once both go**: about 25 ms of the conversions and 45 of
  the verification on ×16, for about 1.11 on ×16, under the limit. No
  entry owns it.

The counts by phase, the op counts, the copy, and the split of
`place-for-lowering` came from temporary probes, not the harness.

### What R3328 saved

The elaborator now places each generator for the lowering as it imports
it (`GeneratorModule::placed`, `lowering_detail::Placement`): each op
gets one uniqued location and each call its site, as at
`place-for-lowering`, but the values keep the register names the
elaborator counts by. Each instance clones ops already placed, and
`place-for-lowering` is left one walk that unnames the values and places
only what elaboration made, skipping every placed op without regions.

- **The export reads the placed form.** A placed location stands for its
  op alone: `op_spans` gives no result spans for it, and
  `with_unknown_span_at` and `fused_location` keep it. The register a
  value exports to comes from its name, which the placement keeps.
- **Calls the passes mint keep their site.** `SourceSitesAttr::pass_call_site`
  copies the call site of the call a pass replaces, which the placement
  used to derive from the new call's result span.
- **Register names are interned.** `register_name` hands out a `'static`
  spelling per register, so the import and every clone share it rather
  than allocating each name.

The focused lane, release build, three runs, medians, `place-for-lowering`
against the MIR lowering:

| | Before ms | After ms | Before ratio | After ratio |
|---|---|---|---|---|
| `trait_defaults` ×16 | 75.6 | 24.4 | 0.150 | 0.050 |
| All thirteen | 268.2 | 83.6 | 0.153 | **0.048** |

- The lowering's time ratio over the lane went from 1.48 to 1.38, and
  ×16's from 1.45 to 1.37. The elaborate phase summed over the lane went
  from 8,495 ms to 8,108, and the whole path from 25,655 ms to 25,148
  (0.79 to 0.77 of the MIR path).
- **What is left** of `place-for-lowering` on ×16 is mostly inherent while
  the elaborator names values: about 9 ms first touching each op and 10
  freeing the name lists. The placement goes once each op is written at its
  own location (R3160).
- **The objects.** Over 403 sampled `assets/ok` programs at `O0` through
  `--native-lowering dialects`, every object is byte-identical to the one
  before but `read_argument_convention_at_compile_time`'s, whose debug
  line table gains one row: an instance's `return x` keeps the returned
  value's span from the import, where the callee half of
  `lower-arg-conventions` used to lose it. The machine code and the LLVM
  IR are unchanged.
- **A call in a construction fragment** (`import_ops`) that a pass
  rewrites before `place-for-lowering` can come out without a call site:
  the fragment is imported after the generators' placement, so the call
  it replaces has no site to pass on. No reflection reads a site there,
  and the sampled objects match.

### What R3329 measured

The conversions and the final verification are slower over the module the
passes leave than over a copy of it, but the op arena's slots cause only
about a quarter of the difference, and no gather costs less than it saves.

On `trait_defaults` ×16, release build, five runs, medians:

| Module the conversions read | Conversions and verification, ms | Its making, ms |
|---|---|---|
| The one the passes leave | 650 to 661 | |
| A copy in a fresh context (`clone_operation_into_context`) | 555 | 380 |
| A copy in the same context, after its free slots were taken | 574 | 153 |
| A fresh copy whose ops take their original slots | 581 | 376 |
| The same, its blocks also in their original slots | 593 | 378 |
| The original, each op's attributes cloned again in module order | 653 | 23 |
| The original, its arena's free slots taken first | 649 to 653 | 3 to 10 |

So of the roughly 100 ms:

- **The ops' slots** cost about 27 ms (581 against 555), and the blocks'
  about 12 (593 against 581).
- **The context the elaborator grew**, its types, attributes, and other
  uniqued state, costs about 19 ms (574 in the same context against 555
  in a fresh one).
- **The rest**, about 40 ms, is what each op owns on the heap outside its
  attributes: its operand, result, and use vectors, laid down where the
  elaborator and the passes allocated them. Its attributes cost nothing
  measurable.
- **Freed slots are not the cause.** Taking every free slot before the
  passes or before the conversions, so that new ops go to the arena's end,
  changes nothing.

**Where the slots scatter.** Counting each op's slot distance from the op
before it, in the module's order:

| ×16 | Items | Ops | Over 16 slots | Over 1,024 |
|---|---|---|---|---|
| The elaborator's module | 2,379 | 206,797 | 27,310 | 1,208 |
| After `eliminate-dead-symbols` | 2,184 | 205,727 | 27,082 | 1,202 |
| After `lower-arg-conventions` | 2,184 | 223,535 | 47,010 | 20,469 |
| After `automatic-inline` | 710 | 191,933 | 100,521 | 41,782 |
| Before the conversions | 695 | 191,786 | 100,522 | 41,781 |

The elaborator's module is gathered: its arena holds 270,236 slots, so
about 63,000 were freed while it was built, yet its ops lie mostly in
module order. Of the 1,684 items the passes drop, the symbol passes erase
195, and `automatic-inline` erases the rest once it has inlined them. The scatter is
written by `lower-arg-conventions`, which inserts ops into each function,
and by `automatic-inline`, which splices clones of callees into callers.
Building fewer instances would not change either.

**Why nothing is filed.** Each cause is how in-place rewriting lays out
IR, upstream's as well: MLIR allocates each op with `malloc`, which reuses
freed memory as Pliron's arena reuses freed slots, and upstream gathers
nothing before its lowering to LLVM. A gather costs at least the 153 ms of
a same-context clone to save at most 100. `docs/non-goals.md`, "Gathering
the dialect lowering's ops into module order", records what would reopen
it. The probes that made these tables were temporary.

### What R3254 measured

`run --vm-input dialects` runs the elaborator's finished module on the VM
in about the time `run` takes on concrete MIR, and with less heap on most
programs. It is not a gate.

Release build with `--features pliron-dialect`, `/usr/bin/time`, five runs,
medians:

| Fixture | MIR, s | Dialects, s | Ratio | MIR peak RSS, MB | Dialects, MB |
|---|---|---|---|---|---|
| `hello_world` | 0.15 | 0.16 | 1.07 | 52 | 59 |
| `library_snake_case_members` | 1.09 | 1.01 | 0.93 | 171 | 147 |
| `runtime_error/file_open_invalid_mode` | 1.51 | 1.40 | 0.93 | 217 | 187 |
| `comptime_collections` | 1.20 | 1.27 | 1.06 | 302 | 256 |
| `template_method_simd_leaf` | 1.08 | 1.03 | 0.95 | 190 | 181 |

Both runs compile the program and elaborate it, and the compile-time
applications run exported MIR in both; the dialect run skips `mono`'s
bodies, the MIR clone, and `lower-memory`, and pays for the import of the
generators and the passes over the module. Over 279 sampled fixtures, 220
from `assets/ok`, every `ctfe` fixture, and 50 from `assets/runtime_error`,
the two runs printed, wrote, and exited alike in a debug build, but for one
that took longer than 300 s on both.

### The step 3 decision

Exit criterion 3 is **not met**. Without the import, the lowering's time
is 1.60 on the focused lane and 1.65 on the corpus lane, where the limit is
1.20; its heap is met on both, at 0.07. The whole paths, from the
drop-elaborated program both share, are within both limits on both lanes'
aggregates: 0.80 and 1.01 in time, 0.48 and 0.48 in heap. The owner then
made criterion 3 a measurement (§Exit criteria): R3328 (landed, "What
R3328 saved") owned the time left as an optimization, R3329 found the rest
inherent to rewriting in place ("What R3329 measured"), and R3255 (W1.31)
waited only on R3330, since landed, which owned the one refusal.

### Reproducing

These are the commands as they ran before R3257 deleted the `lowering`
comparison and R3508 the script and its example.

```sh
export LLVM_SYS_231_PREFIX="$(scripts/llvm-prefix)"
scripts/bench-pliron-dialect inputs
cargo build --release --features backend-pliron --example pliron_dialect
scripts/bench-pliron-dialect run --comparison lowering --bin target/release/examples/pliron_dialect --inputs target/pliron-dialect/lowering-focused-inputs.tsv --out target/pliron-dialect/lowering-focused --warmup 0 --runs 3
scripts/bench-pliron-dialect run --comparison lowering --bin target/release/examples/pliron_dialect --inputs target/pliron-dialect/lowering-corpus-inputs.tsv --out target/pliron-dialect/lowering-corpus --warmup 0 --runs 2 --jobs 6
```

Each run writes `summary.tsv` for the lowering, `path-summary.tsv` for
the whole paths, and `process-summary.tsv` for the processes.

The machine: AMD Ryzen 7 9800X3D, Linux 7.2.15, governor `powersave`,
Rust 1.100.1, a desktop session idle beside it. The heap and op counts by
pass, the profile, and the verification of a copied module came from
temporary probes, not the harness.

## Definition generator

**Not yet** (R3198, 2026-12-17). Decided again on 2027-01-01: the registration
and effects macros landed in its place, and a generator waits for the Pliron
release with bytecode (R3291), since that release may change what the derives
write. The counts below are of 2026-12-17.

On 2027-01-01 `crates/mojito-dialect` writes out 110 ops, 119 attributes, and
29 types. The 150 ops below were the wrong thing to count: a generator would
write attributes and types too.

### What was counted

`crates/mojito-dialect` holds 22,136 code lines outside its tests, comments
and blank lines left out. It defines 128 ops, 34 types, and 27 attributes,
and registers `builtin.module` beside them. Four macros define 38 of the ops
(`lane_op!` 20, `scalar_op!` 10, `index_op!` 6, `reduce_op!` 2). The other 90
are written out, in 5,055 code lines:

| Part of a definition | Ops or items | Code lines | What could write it |
|---|---|---|---|
| `#[pliron_op]` and its interface list | 90 ops, 19 distinct lists | 806 | A definition file would hold the same facts |
| Builder that passes its arguments to `new_op` | 33 | 111 | A generator |
| Builder that also sets attributes | 31 | 367 | A generator |
| Builder that computes something | 12 | 195 | Hand |
| Attribute accessor, one read | 36 | 252 | Pliron's derive, today |
| Attribute accessor that decodes or refuses | 7 | 78 | Hand |
| Other accessors and helpers | 38 | 159 | Mostly hand |
| Effects (`SideEffects`, `MemoryEffectsInterface`, `ScalarEffects`) | 73 impls on 45 ops | 438 | One macro, today |
| Other interfaces (control flow, calls, functions) | 28 impls | 346 | Hand |
| Verifier | 79 | 2,143 | See below |
| `impl` lines around the functions | 80 | 160 | Goes with its contents |

- **Accessors.** Pliron 0.20 already generates operand, result, and attribute
  accessors from `#[pliron_op]`'s `operands`, `results`, and `attributes`
  fields. No definition uses them. The definitions read an operand by its
  number in 30 places.
- **Operand segments.** No op uses `OperandSegmentInterface`. The four call
  ops split their operands through the one `RaiseEdgeInterface`. Upstream
  declares `AttrSizedOperandSegments` on one op of its 186 in these four
  dialects, so segments are no reason for a generator.
- **Types and attributes.** Every one is a derive with no verifier of its
  own, in 536 code lines. Five hold a closed enum whose Rust mirror is
  written twice more, to import and to export it (182 code lines).

### What the verifiers check

The definitions refuse a malformed op at 264 places. 180 of them state what
an ODS constraint states:

| Refusal | Places |
|---|---|
| An operand, result, or attribute is of a type class | 77 |
| An attribute is present and of its kind | 48 |
| Two types match, or one is the other's element | 28 |
| The parent or the body's ops are of a kind | 15 |
| A count of operands, results, or regions | 12 |
| Anything else: bounds, symbols, control flow, values | 84 |

By op, 67 of the 128 have a verifier made of such constraints alone: the 38
the macros define and 29 of the hand-written ones, in 666 code lines. 11 more
have no verifier. The other 50 need code with or without a generator. ODS
leaves upstream in the same place: 75 of its 186 ops set `hasVerifier` or
`hasRegionVerifier`, and 48 declare a builder by hand.

### The decision

- A generator alone would remove the 64 uniform builders (478 lines) and the
  29 declarable verifiers (666), 1,144 in all. Its definition files would
  name about 190 operands, results, and attributes to do it, which leaves
  about 950, or 10.6 per hand-written op.
- The files of `pliron-derive` that write accessors and interface impls alone
  (`derive_op.rs` and `derive_entity.rs`) are 800 code lines. A generator adds
  a schema, builders, a vocabulary of type constraints, and a build step. Put
  at twice that, 1,600 lines, it pays for itself at 150 hand-written ops.
  The factor of two is an estimate, the other numbers are counts.
- The other uniform lines, 690 of accessors and effects, need no generator.
  Since 2027-01-01 `declare_effects!` (`effects.rs`) declares what each op does
  to memory, in place of `simd_effects!` and `atomic_effects!`, and
  `op_attributes.rs` reads and writes an op's attribute.
- An interface's `impl` is registered by a table of its file
  (`registration.rs`), in place of 234 uses of Pliron's `#[op_interface_impl]`
  and its two fellows. With the proc macros built optimized (`Cargo.toml`),
  expanding the crate's macros takes 0.68 s where it took 1.12 s, and a clean
  check 7.9 s of CPU time where it took 8.8 s.
- The verifiers share no helper: their 349 refusals have 299 different texts.
- The count can get there. Upstream has about 80 ops in these dialects that
  Mojito lacks, some 50 of them in `lit`, where stage W3 of
  `docs/pliron-backend-pivot-plan.md` adds its slots, references, and
  ownership ops. R3291 counts again once W3 and W4 have landed.
- Upstream's definitions are generated, so hand-written ones stay a
  difference from its structure until then. A generator would still best live
  in Pliron (`docs/pliron-future.md`, "Recommendation for dialect
  definitions").

### Counting again

This prints the hand-written ops, the number to hold against 150. An op a
macro defines is indented, so it is not counted:

```sh
rg -c '^#\[pliron_op\(' crates/mojito-dialect/src | awk -F: '{ n += $2 } END { print n }'
```

The line counts and the sorting of the refusals came from temporary probes.
A refusal a helper makes counts once, and toward each op whose verifier
reaches the helper. The whole-module symbol checks and the control-flow edge
checks are no op's verifier and are left out of the sorting by op.

## Verification per slice

- `cargo build`, `cargo build --features pliron-dialect`, and
  `cargo build --features backend-pliron,pliron-dialect` (through
  `scripts/llvm-prefix`).
- The AGENTS.md Clippy command.
- The slice's named tests, the isolation test
  (`cargo nextest run --test backend_isolation_test`), and
  `target/debug/mojito run --backend pliron` on the fixtures the slice
  converts, built with `--features backend-pliron`.
- `MOJITO_PARITY_ONLY=<fixtures> cargo nextest run --features
  backend-pliron,pliron-dialect --test heavy
  the_parity_manifest_runs_through_the_dialects` checks chosen fixtures
  through the path in seconds; it skips the ratchet and the stale-cause
  check.
- The heavy sweeps and the full suites are the nightly gate's.
