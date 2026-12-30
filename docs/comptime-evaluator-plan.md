# One Compile-Time Evaluator, One Compile-Time Value: Staged Plan

**Status:** plan recorded 2026-11-29 at `403f3f4a9`, as Redesign D
(`redesign.md` §6). D1, D2, D3, D5, and D6 have landed (2026-11-29). The
slices are entries on [`docs/roadmap.md`](roadmap.md)'s `pmir` track, one
per slice below, chained by their Depends bullets. This document is their design record.
Update it as slices land.

**Scope rule.** A slice covers the shapes the corpus and the bundled
library spell. If the new path cannot yet serve a rarer shape, the checker
rejects that shape with an explicit error and `docs/non-goals.md` lists it
with a spelling that runs. The slice does not file it as a new
prerequisite, and it never adds a Depends bullet for a shape that no corpus
fixture or library function needs. This is the rule
`docs/call-application-plan.md` adopted on 2026-11-27, for the same reason.

**Goal.** A compile-time call is checked by the same call check as a
run-time call. It becomes an application that names the overload that check
resolved, as upstream's `CallEmitter::emitCallInParamContext` does. Only two
things then give a compile-time quantity its value:

- the shared canonicalizer (`ParamContext` and `param_expr::fold`), for
  operators over closed operands and for the bodies of
  `@always_inline("builtin")` callees;
- the elaborator's interpreter, for every other application.

The checker never selects a callee by a rule of its own, and never builds a
struct value a call would return. Above the elaborator, a compile-time
quantity is a `ParamExpr`. A `CtValue` is only a closed leaf of one, or a
result the interpreter returns.

## What Mojo does

- **One call emission, two outputs.** `emitCallUnchecked`
  (`Mojo/lib/MojoParser/UncheckedCallEmission.cpp`, around line 1994) emits
  a call's arguments through `CallEmitter::emitArgValues`, after ordinary
  overload resolution. Then:
  - in a parameter context (no builder), or for an `@always_inline("builtin")`
    callee whose arguments are all parameter values (`shouldEmitParameterCall`,
    line 1906), it calls `emitCallInParamContext` (line 1279);
  - otherwise it emits an IR call.

  No second resolver exists for compile-time positions.
- **What `emitCallInParamContext` rejects.** A raising callee ("cannot call
  raising function"), an async one, and a dynamic argument
  (`emitErrorForDynamicValueInParameter`). A `ref` argument becomes a
  `StoreToMemAttr`, and implicit origins bind to immortal references. The
  result is `#pop.apply` (`POC::Apply`, or `POC::ApplyResultSlot` for a
  memory-only result) over the resolved callee's symbol. The one exception
  is an inline-builtin callee: `SharedState::foldInlineBuiltinFunction`
  (`SharedState.cpp:2935`) folds its body in place, and the call keeps its
  sugar.
- **Sema canonicalizes; it does not interpret.**
  `ParserEvaluationContext::getAndFold` (`ParserEvaluationContext.h`)
  builds each attribute and simplifies it with the shared
  `ParameterEvaluator` (`Mojo/lib/KGENDialect/ParameterEvaluator.cpp`), the
  same simplifier the elaborator uses. A `#pop.apply` stays an apply.
- **The elaborator interprets.** `IREvaluator::evaluateApplyLike`
  (`Mojo/lib/Elaborator/IREvaluator.cpp:346`) demands the callee from the
  worklist and interprets it, caching on `(FuncOp, ParameterExprArrayAttr)`.
  It writes the result back as an attribute.
  `Mojo/test/kgen/transforms/lift-and-fold-apply.mlir` shows
  applications kept unevaluated in a generator's signature
  (`!pop.array<apply(:(index) -> index @pass, N), index>`).
- **A parameter value is an attribute.** A type's parameter is a
  `TypedAttr`, whether closed or symbolic. No wrapper turns a symbolic
  expression into a value.

## What Mojito does

These facts were measured at `403f3f4a9`.

**Already Mojo-shaped (no slice):**

- **The elaborator is the one interpreter.** Since R9 (2026-10-09), a
  compile-time application below the check is a request.
  `native::mono` evaluates it on first demand
  (`Specializer::demand_application`), running the instance's closure as
  concrete MIR on the VM under one fuel budget. The AST route and the
  `mojito-vm → mojito-checker` edge are gone
  (`docs/notes/ctfe-request-path.md`).
- **The elaborator's `eval_ct` holds no arithmetic.**
  `native/mono/symbolic.rs:18` does the shared replacement, answers
  reflection queries, demands applications, and extracts the constant.
  `closed_argument` keys an instance by an unevaluated closed application,
  as the pin keys `S[h(3)]` by its `#kgen.apply`. This is upstream's
  substitute-then-simplify, so it stays.
- **`builtin_fold.rs` (1,562 lines) is upstream's
  `foldInlineBuiltinFunction`.** It folds each `@always_inline("builtin")`
  body once into the parameter expression a call substitutes into. It
  stays. Its own gaps are standalone entries: R2008, R2049, R2051, and
  R2052.
- **Operators fold in one canonicalizer.** `compile_dependent_ct_expr`
  builds every compile-time expression with `ParamContext`, and
  `mojito_types::param_expr::fold` (1,409 lines) folds closed operators
  (`kgen::param` and its `scalar` since R3586).
  `constraints.rs`'s `where` checks (`validate_constraint_in_environment`,
  `fold_closed_constraint`) read that same folder. That is upstream's
  constraint simplification, not a second evaluator.
- **`mojito-comptime` (3,671 lines) evaluates nothing** (R1388). It
  normalizes declarations only.

**Not Mojo-shaped (the slices):**

1. **A second AST integer evaluator (removed by D1).** `Checker::eval_ct` and
   `eval_ct_integer` (`checker/constraints.rs:69–113`) walk `Expr` syntax
   for `Int` arithmetic, beside the builder. Callers:
   - `indexing.rs:167` and `indexing.rs:178`, a tuple index's storage
     type;
   - `indexing.rs:1419`, `tuple_storage_element`;
   - `statements.rs:2510`, a local `comptime` integer binding.
2. **A second call resolver for compile-time positions.** The resolver
   lives in `comptime_validation.rs` (8,647 lines):
   - The builder's call arm resolves a call through
     `called_application` → `applied_call` → `selection_at` (lines
     2502–3780).
   - `selection_at` takes the callee by the name the call spells and looks
     its candidates up in a table keyed by that spelling,
     `Checker::applicable_functions`.
   - It reads the run-time check's overload (`run_time_overload`, the
     node's `overload_target` fact) only as a hint. When that overload's
     slots do not fit, it falls back to every overload
     (`candidates(None)`) and ranks them itself.
   - A miss answers `None`, so the caller reports the generic "not an
     associated comptime expression" (`constraints.rs:3723`) and not the
     overload failure.
3. **A second signature reader.** The table is built from syntax:
   - `applicable_declarations` (lines 1170–1450) and
     `ApplicableShape::applicable` (lines 7617–7800) read each `def` and
     static method's parameters from the AST.
   - Slot types come from `SlotType` (22 uses) and `declares_slot_type`.
   - It drops a callee with a callable binder (`callable_bound`), with a
     `mut`/`out`/`deinit` parameter, or with a slot type outside the
     list.
   - `classify_applicable_signatures` and
     `reclassify_signatures_over_folded_builtins` resolve those slots
     before the struct's own `comptime` members register.
   - `compile_application_constraints` emits each callable's `where`
     clauses from a rebuilt scope (`in_signature_clause_scope`).
   - The table is serialized into the package (`mojito-checked/package.rs`;
     `interface.rs`, 8 uses).
4. **The checker built struct values a call returns.** Removed by D5
   (R2697): a construction, a display element's included, is its
   `__init__`'s application, which the interpreter evaluates.
5. **Two currencies wrap each other.**
   - `ParamKind::Constant(CtValue)` is a closed leaf, as an attribute is.
   - But `CtValue::Expr(ParamExpr)` wraps a symbolic expression back into
     a value (218 references in 42 files: 108 in the checker, 47 in
     `mojito-types`, 25 in MIR, 22 in `native`).
   - The checker hands out compile-time results in that "transport form":
     `ct_value` → `ct_transport` (`constraints.rs:2260`), read through
     `eval_associated_ct` (19 calls in 8 files).
   - A type's value argument is `TyArg::Val(CtValue)` (483 references in
     59 files), so a symbolic argument is always the wrapped form.
   - Both are gone since D7 landed (R2768, 2026-12-01): a value argument
     is a `ParamExpr`, and `CtValue::Expr` is deleted.

The probes for this plan are under `target/probes/plans/D/`. At the pin,
`callable.mojo` prints `5`, `alias.mojo` prints `5`, and `conv.mojo` prints
`2`. Mojito rejects all three: "not an associated comptime expression",
"cannot use a dynamic value in a parameter list", and "'Int' conversion of
a symbolic 'Float64' value".

## The target invariant

A compile-time call is a node of the ordinary call check. Its callee is the
overload that check resolved, named by identity, and its operands are bound
by `call.rs`. It is either the folded body of an inline-builtin callee or a
`ParamKind::Apply` of that callee. No checker code selects, ranks, or
classifies a compile-time callee, and none constructs the value a call
returns. A compile-time quantity above the elaborator is a `ParamExpr`, and
a `CtValue` appears only as `ParamKind::Constant`'s closed payload.

## Slices

Each slice is a cut-over that deletes the old form, so `cargo build` lists
its sites. They are in dependency order.

### D1. Delete the checker's AST integer evaluator (R2694)

Landed 2026-11-29: the four callers read the builder's folded constant
(`ct_int_index` in `indexing.rs`, and the local `comptime` fold in
`statements.rs`).

- Delete `Checker::eval_ct` and `eval_ct_integer`. The four callers read
  `compile_dependent_ct_expr(expr)` folded, and take its constant
  (`as_constant`, `to_i64`).
- A tuple index is then whatever the builder folds: an alias, a
  `comptime` constant, or an inline-builtin call.
- Acceptance: `rg 'fn eval_ct' crates/mojito-checker` finds nothing, and
  the tuple-index fixtures under `assets/ok` print as before.

### D2. A module display constant is its literal constructor's application (R1728)

Landed 2026-11-29: `closed_module_constant` no longer freezes a display,
and `module_lifted_application` keeps the lifted application at its
initializer's type, the `Array` its literal constructor builds or the
collection its annotation names, so a parameter slot converts it as it
converts a display. A closed tuple constant still folds to a raw
`CtValue::Tuple` through the builder, which `aggregate_application`
bridges; D5 removes that.

- This is the existing entry, kept as it is. It goes before D3 because
  D3's fallback deletion needs it: `Span([4, 5, 6])` resolves to `Span`'s
  `List` overload at run time, and to its `Array` overload only because the
  display is a raw list today.
- R1730 gave the bundled `Array` upstream's `__literal_size__`
  constructor, so the application has the pin's shape.

### D3. A compile-time call takes its overload from the call check (R2695)

Landed 2026-11-29: `selection_at` applies the overload the call check
resolved, found by its symbol (`overloads_of`), and a call through a type
alias selects among the aliased struct's initializers. The every-overload
fallback is deleted: a display argument is built at the resolved
overload's slot type, so `Span([4, 5, 6])` applies `Span`'s `List`
initializer, as at the pin. A rejected call reports its run-time check's
error (`run_time_call_rejection`). The compile-time ranking is deleted
(R2764, 2026-12-01): a tie the call check does not resolve selects
nothing. The table fallback, `staged_simd_construction`, and
`literal_initializer_body` went with R2743 (2026-12-01).

- `selection_at` takes the callee from the node's resolved overload
  (`overload_target`, `run_time_overload`) and looks the table up by that
  overload's identity, not by the spelled name. This is what lets an alias
  callee (`WW(5)`, `V(5, 6)`) apply.
- Delete the every-overload fallback (`candidates(None)`) and the
  compile-time ranking (`overload_rank` in `comptime_validation.rs`).
- A call whose check fails reports the check's own error. The generic
  "not an associated comptime expression" stays only for a construct that
  is not a call at all.
- Absorbs R1646, R2000, and R1847.

### D4. The applicable table reads checked signatures, not syntax (R2696, then R2740–R2743, R2745, R2756, and R2757)

Partly landed 2026-11-29 (R2696). The rejections narrowed first: a callable
binder and a function-typed run-time parameter no longer drop a callee from
the table, and the elaborator runs a function an argument names in the
callee's fragment, so `g[mk[inc](4)]()` and `g[ap(inc, 4)]()` print `5`
(closing R1731). A scalar conversion of an operand of another type is the
application of the initializer it resolves, and a vector alias (`Int`)
constructs its `SIMD` instance (closing R396). The table itself stays. It
cannot be deleted in one session, because about 2,900 of the bundled
library's 8,182 compile-time selections run before their callee's
signature registers. What remains is chained in this order:

- R2740 (landed 2026-11-29): a method call or a subscript with a contract
  applies the call check's `CheckedCallContract` (`contract_selection`)
  instead of re-binding against the table.
- R2745 (landed 2026-11-30): a static method call through a type
  records its contract where it stands in a compile-time position
  (`record_static_call_contract`), and its application applies it.
- R2756 (landed 2026-11-30): a direct call of a module or capture-free
  nested `def` and a construction record their contract where they stand
  in a compile-time position (`record_direct_call_contract`,
  `record_construction_contract`), and their application applies it. One
  evaluated before its callee registers still binds against the table
  (R2743), as does one whose callee the table has not classified (R2743).
- R2757 (landed 2026-11-30): an operator applies the dunder call its
  check bound at its occurrence (`bound_operator`), reflected or not,
  typing an occurrence the check has not reached in place. One in a
  builtin body the folds phase folds registers its struct's dunders on
  demand (R2759, R2742).
- R2741 (landed 2026-11-29): a struct's member types and method
  signatures are items `Checker::with_demands` retries after registering
  the method groups and module `def`s they read on demand
  (`checker/demand.rs`), so a struct's own `comptime MAX = Self(x)` is
  typed by its call check in the types pass.
- R2746 (landed 2026-11-30): module constant predeclarations and folds,
  aliases, and traits are items served on demand too, with
  `Demand::{Alias, Trait}` recorded by the alias and trait tables.
- R2747 (landed 2026-11-30): a struct's `comptime` members and fields
  are a demand from the traits phase on (`Demand::Types`), and the
  applicable-signature classification and `where`-clause emission after
  the builtin folds serve their reads on demand.
- R2759 (landed 2026-11-30): the builtin-folds phase serves its reads
  too, with members demandable from the end of the shells phase on and a
  `Fold` demand, keyed by the applicable entry's binder owner since an
  entry has no symbol before it classifies, which `serve_fold` answers by
  classifying the callable when it has not and folding it. Each fold
  attempt runs under a probe, so a fold leaves no fact on the builtin's
  own body.
- R2758 (landed 2026-11-30): struct shells, their defaults, the
  shells-phase alias rounds, and the trait constants' bindings are items
  served on demand, with a struct's shell a demand (`Demand::Shell`) and
  its members demandable from the start of the shells phase. R2762 landed
  with it: a generic module `comptime` is a demand too. A shells-phase
  parameter conversion through a builtin initializer still waits for the
  folds, which classify its table entry (R2743).
- R2760 (landed 2026-11-30): a struct's members register one by one, as
  upstream emits each (`Demand::Member`), after a header step compiling
  its conditions and `where` clauses, and its fields are their own demand
  (`Demand::Fields`), so a member constructing `Self(n)` through the
  fieldwise initializer binds through the call check.
  `register_signature_type_members` is gone.
- R2761 (landed 2026-11-30): a demanded module `comptime` the builder
  cannot read settles as a value when it types as one, as upstream's
  `emitExprType` decides. R2770: such a value binds when it settles.
- R2763, R2765 (landed 2026-11-30): a struct's types do not wait for its
  conformed traits, and the folds before the shells serve shell and
  struct-type demands (filed from R2748, whose library spellings of
  `NoneType` and `Optional` landed 2026-11-30).
- R2764 (landed 2026-12-01): `selection_at`'s own ranking goes, and a
  demanded method group or trait's failure is the error.
- R2773 (landed 2026-12-01): a module `comptime` no longer waits for the struct types
  (`AliasRegistration::AwaitsTypes`).
- R2772 (landed 2026-12-01): every other demanded registration's
  failure is the error (`give_up`, `unservable`, `next_phase` go), and
  so is a shell's in the shells phase (`deferred_shells` goes).
- R2742 (landed 2026-12-01): builtin bodies fold, and are judged and
  scanned, over the registered signature (`registered_slots`), which
  each demands, and a `return {…}` is typed against the declared result.
  A construction whose contract does not apply still falls back to the
  table (R2743), and a module value constant is unbound in the folds
  (R2770).
- R2743 (landed 2026-12-01): the syntax-built reader and the staged
  vector-alias constructions are deleted (closing R2075). A call applies
  the contract its check bound and nothing else (`contract_selection`,
  its callee found by symbol through `listed_callee`), a registration
  publishes its overload symbol into the entry, a parameter conversion
  reads the `SelectedConversion` the check selected, a display reads its
  literal constructor's `MethodSig`, and a vector alias's construction
  is its contract's application. The listing admits any parameter and
  result type, so 19 more library builtins fold. Two contracts the table
  used to stand in for are recorded now: a collector over the callee's own
  type pack (`String(a, n)`) and a fieldwise construction by keyword
  (`Extent(rows=2, cols=3)`).
- R2749 (landed 2026-12-01): the package keeps only each builtin's
  folded body and assertion flag, by symbol (`FoldedBuiltin`), and an
  importer builds a package callable's entry from its lowered declaration
  (`ApplicableFunction::imported`).

The end state, as first planned:


- Delete `applicable_declarations`, `ApplicableShape`, `SlotType`,
  `declares_slot_type`, `classify_applicable_signatures`,
  `reclassify_signatures_over_folded_builtins`, and the rebuilt-scope
  constraint emission (`compile_application_constraints`,
  `in_signature_clause_scope`).
- An application's slots, conventions, defaults, collector, and `where`
  clauses come from the selected overload's registered signature, at the
  first demand.
- Rejections narrow to the pin's (raising, async, dynamic argument, an
  unmaterializable origin in the result). Anything else the elaborator
  cannot yet run is rejected explicitly and listed in `docs/non-goals.md`,
  under the scope rule.
- The package keeps only what `fold_builtin_bodies` needs, keyed by
  overload identity, so `PACKAGE_FORMAT` is bumped.
- Absorbs R2007 and R2075. R396 and R1731 closed with R2696.

### D5. A construction is its initializer's application, not a frozen value (R2697)

Landed 2026-11-29: `display_application`'s fallback was the only path
into the freeze, so it and `frozen_construction`, `frozen_struct_value`,
`frozen_display`, and `element_value` are deleted. A display element's
construction is its initializer's application, which `closed_argument`
already keyed instances by. The probe's divergence was not the freeze:
a run-time read of a whole value parameter (`p[0]` over `p: Tuple[Int,
Tag]`, `p.get()`, `show(p)`) never checked that its type is
`ImplicitlyCopyable`. `reject_display_crossing` now rejects it with the
pin's materialization error
(`assets/type_error/value_parameter_receiver_crossing.mojo`).

- Delete `frozen_construction`, `frozen_struct_value`, `frozen_display`,
  and the freezing arms of `closed_module_constant` and
  `display_application`.
- A non-builtin construction in a compile-time position is its
  `__init__`'s `ParamKind::Apply`. The elaborator evaluates it, and
  `closed_argument` keys instances by it.
- A `CtValue::Struct` is built only by an inline-builtin fold, a
  `#lit.struct` attribute, or the interpreter's result.
- Absorbs R1727. R2453 then reduces to `lit_struct_attribute`.

### D6. The checker answers compile-time queries with `ParamExpr` (R2698)

Landed 2026-11-29: `fold_ct_expr` hands out the folded `ParamExpr`, and
its callers read a closed value through `as_constant` and a type, closed or
open, through `ParamExpr::as_type`. `slot_value`, `declared_member_value`,
and `check_raw_list_member` take the expression too. The wrapped form is
made only where a `TyArg::Val` or an associated member (`info.associated`)
stored it, through `ParamExpr::into_held_value`, which D7 deleted
(2026-11-30, R2755). D7 deleted `CtValue::Expr` (2026-12-01, R2768):
`TyArg::Val` holds the expression itself.

- Delete `ct_value`, `ct_transport`, and `eval_associated_ct`. Their 19
  callers in 8 checker files take the folded `ParamExpr` and read a
  constant through `as_constant`.
- The checker constructs no `CtValue::Expr`, which D7 deleted.

### D7. A type's value argument is a parameter expression (R2750–R2755)

- `TyArg::Val` holds a `ParamExpr`, as upstream's type parameter is a
  `TypedAttr`, and `CtValue::Expr` is deleted: 483 `TyArg::Val` and 218
  `CtValue::Expr` references in `mojito-types`, the checker, MIR (its text
  form, with a schema bump), `native`, `mojito-symbol`, and the VM.
- Mangling and the specialization key read the closed constant, so their
  spellings do not change.
- It is staged encapsulate-first, swap-last, so the tree builds and runs
  the same after every step:
  - **A (landed, 2026-11-30).** `mojito-types` has a `TyArg` value API
    whose meaning does not depend on the payload (`impl TyArg`: `value`,
    `expr`, `type_list`, `deferred`, `as_value`, `as_residual`,
    `value_expr`, `type_list_elements`, and the value queries), and its
    own sites use it. The literal-type slots, `array_type_of`,
    `place_origins_with`, and `push_type_pack` take or return the
    `TyArg`. `impl TyArg`'s doc lists the payload's owners, the only
    code R2755 edits.
  - **B (landed, 2026-11-30).** The checker's type resolution,
    inference, and constraints (`type_resolution.rs`, `constraints.rs`,
    `generics.rs`, `call_inference.rs`) build and read a value argument
    through the API:
    - The solved-value maps (`solve_value_args`, `solve_applied_args`,
      `AssocBindings::values`, `DependentValues::named`, and their
      `declarations.rs` callers) hold the value argument itself, a
      `TyArg`, not a `ParamExpr`: a placeholder (`Deferred`,
      `RemovedArg`) is a solution and has no `ParamExpr` form before G.
    - `TyArg::binding` is the expression a value binder bound to an
      argument takes (what `ParamContext::constant` of the payload gave),
      and `ParamBindings::from_named_arguments` binds a solved map
      through it. `TyArg::held` wraps a `CtValue` that a not-yet-moved
      helper returns; it and `ct_value` are the bridge C deletes.
    - The checker builds no residual `ConstraintOperand::Value`: the
      trivial-lifecycle hook's residual is an `Expr` operand.
    - A constraint's `Expr` operand that replaces to a type is a type
      argument, so a type `eq` compares two types. No corpus program
      reaches that arm.
    - Left for later steps: `constraints.rs`'s associated-member stores
      (C), and `tyarg_is_symbolic`'s match on a closed aggregate's
      `CtValue::Expr` elements (G).
  - **C (landed, 2026-11-30, R2751).** The rest of the checker builds
    and reads a value argument through the API, and `TyArg::held` and
    `TyArg::ct_value` are deleted:
    - An origin's `mut=` slot value (a `Bool`, a `Deferred` placeholder,
      or a binder read) is a value argument: `origin_mutability_slot`,
      `OriginBindings::{mutabilities, read_mutabilities}`, and the
      brackets' and conversions' mutability lists hold the `TyArg`.
    - `StructInfo::associated` holds a `ParamExpr`, a closed member as
      the constant its value alone types (`PACKAGE_FORMAT` 293). R2755's
      divergence covers the declared attribute type it keeps none of.
    - Declarations' environment maps, `trait_solutions`, and reflection's
      answers hold a `TyArg`, as the solved maps do; R2766 (2026-12-01)
      makes them `ParamExpr`.
    - `TyArg::value_list` builds a value pack's list of its elements'
      arguments, which R2754 retargets to the tabulation.
    - Four matches read a residual element of a closed aggregate and are
      R2754's: `tyarg_is_symbolic`, `value_is_closed`, `ct_value_ty`'s
      `Expr` arm, and `aggregate_application`'s element.
    - A type pack's `TypeList` over a trait binder its instance binds
      closed holds the trait value, no longer the constant wrapped as a
      residual.
  - **D (landed, 2026-11-30, R2752).** MIR lowering, the verifier, and
    the MIR text reader build and read a value argument through the API:
    - The verifier's generic argument map (`GenericArgumentMaps::values`)
      holds a `ParamExpr`, each argument's `TyArg::binding`.
    - `ParamBindings::from_named_values` takes a name → `ParamExpr` map,
      and `TyArg::is_elaborated_symbolic` answers the concrete-MIR check.
    - MIR builds no residual `ConstraintOperand::Value`, and the text
      reader reads an older artifact's `operand_value(ct_expr …)` as the
      `Expr` operand (a folded one as its constant).
    - `ScopeWalk::value`'s `Expr` arm reads a residual element of a
      closed aggregate and is R2754's, with the four above.
  - **E (landed, 2026-11-30, R2753).** The elaborator, `mojito-symbol`,
    checked metadata, analysis, the VM, and the Pliron backend build and
    read a value argument through the API. A site that may read a type
    pack's element list asks `type_list_elements` before `as_value` or
    `as_residual`.
    - The elaborator's value bindings (`Bindings::values`) and instance
      keys (`InstanceArg::Value`) hold a `ParamExpr`, as upstream binds
      and keys by one attribute (the bindings hold the dialects' own
      attribute since R3557). A closed value goes through
      `kgen::param::value::elaborated_constant`, which admits a function
      symbol whose arguments keep a closed application unevaluated; a
      closed application keyed unevaluated is the application itself
      (`closed_argument` returns it). Every key spelling reads a
      constant's value display, so instance names do not change.
    - The residual `ConstraintOperand::Value(CtValue::Expr)` arms in
      `availability.rs` and `specializer.rs` are gone: no producer
      remains after B and D.
    - `AddressSpaceSlot` reads and writes only a `TyArg`
      (`of_argument`, `argument`).
    - `ct_bindings` still leaves out a constant holding an application
      unevaluated, as `ParamContext::constant` rejects it, until R2152.
    - `AssociatedMember::values` and `bind_mutability_reads`' bound list
      hold a `TyArg`, as the checker's maps do; R2766 (2026-12-01) makes
      them `ParamExpr`.
  - **F (landed, 2026-11-30, R2754).** An open type list has one form,
    the tabulation `ParamContext::type_list` builds
    (`param_list.tabulate(n, [idx] type_sequence[…][idx])`), displayed
    and keyed by its elements. This is the one step that changes a
    representation.
    - `ParamContext::type_list` is total: a list no element of which has
      a free parameter is the constant tuple, any other the tabulation.
      `TyArg::type_list`, and `TyArg::value_list` over types, build it.
    - `rewrite_value` rewrites an open list's types through `rewrite_ty`
      and rebuilds the list, so every `TyRewrite` (21) sees them as it saw
      a tuple's, whatever its `expr` hook does.
    - The checker's open-tuple readers read `type_list_elements`; an open
      list now binds (`TyArg::binding`), so `bound_parameter_value`'s
      fallback is gone and `DependentValues`' side table holds only a
      list no binding covers. `tyarg_is_symbolic` answers an open list
      symbolic.
    - MIR text 1.245 writes the list as `ct_expr(param_list_tabulate …)`,
      and reads an older `ct_tuple` of types as it. `PACKAGE_FORMAT` 294.
    - The value half landed with R2767 (2026-12-01): a value pack's list
      holding a residual is one `ParamKind::ListLiteral` node, upstream's
      `#kgen.param_list<[…]>` attribute (`ParamContext::value_list`), typed
      as the list of its elements' one kind. It binds, so `DependentValues`'
      side table is gone, and the matches on a residual element of a
      closed aggregate (`tyarg_is_symbolic`, `value_is_closed`,
      `aggregate_application`, `ct_value_ty`, `ScopeWalk::value`,
      `substitute_arg`'s mixed list, `infer.rs`' element walk) with it.
      MIR text 1.246 writes it as `ct_expr(param_list …)`.
      `PACKAGE_FORMAT` 297.
  - **G, first half (landed, 2026-11-30, R2755).** An open type in a
    value argument is its type node, `TypeShape`, as `type_shape` builds
    it, where it was a closed `CtValue::Type`.
    - `TyArg::held` is the one normalizer every owner builds through, so
      `as_value` answers only a closed value and an open type reads
      through `as_type_value` or `spelled_value` (a key or spelling's
      value, a type node as its type).
    - `ParamExpr::into_held_value` is gone. `rewrite_value` and
      `erase_value_origins` rewrite a type node's type and rebuild it, and
      `ct_value_symbolic_in` answers it by its type.
    - Readers that read an open type through `as_value` now ask
      `as_type_value` or `spelled_value`: the overload and instance keys,
      the instance name and pin printer, specialization encoding, the
      verifier's compatibility, scope, and conflict checks, and the
      checker's metatype-at-value-slot check, `argument_value_ty`,
      `listed_type`, `mentioned_binder`, and type `eq` constraints.
    - Output, instance names, and MIR text are unchanged (the writer
      still spells a type node `ct_type`). `PACKAGE_FORMAT` 295.
    - A value list's open type element is its type node inside the list
      node (R2767).
  - **G, second half (landed, 2026-12-01, R2768).** The payload is a
    `ParamExpr`. A closed argument is a constant node, a placeholder a
    constant node built by `ParamContext::placeholder` (a function symbol
    over a binder is R2152's; a deferred slot is its binder's reference
    since R2776), and
    `CtValue::Expr` and `ParamExpr::into_value` are deleted. A type member
    oracle answers a `ParamExpr`. Output, instance names, and MIR text are
    unchanged; `PACKAGE_FORMAT` 298. A closed argument keeps its closed
    attribute type since R2769, and one naming a binder since R2824,
    a substitution rewriting it with the value. Two closed arguments
    compare by the type, then the value, since R2825.
  - **B's maps (landed, 2026-12-01, R2766).** A solution is one
    `ParamExpr`, as upstream's unifier binds a parameter to one typed
    attribute: the solved maps B kept as `TyArg`, the maps C and E kept
    for the same reason (the declarations' environment and
    `trait_solutions`, reflection's answers, an origin's `mut=` slot,
    `AssociatedMember::values`, `bind_mutability_reads`' bound list),
    hold the node. `ParamContext::value_argument` and `argument_node`
    build it as `TyArg::value` and `TyArg::expr` hold it.
    `ParamBindings::from_named_arguments` and `TyArg::binding` are gone:
    `from_named_values` binds no placeholder, and a binder bound to an
    argument takes its `value_expr`. Output is unchanged.
- Common probes for every step, each printing as before: the
  `assets/ok` fixtures `application_type_pack`, `application_value_pack`,
  `application_struct_parameter`, `dependent_struct_value_parameter`,
  `comptime_frozen_struct`, `auto_parameterized_value_parameter`,
  `callable_contract_forwarded_pack_element`,
  `struct_origin_mutability_binder_read`,
  `origin_mutability_binder_where_clause`,
  `pointer_field_symbolic_origin_mut_parameter_write`,
  `comptime_application_argument`, and `application_where_clause`.

## Out of scope

- **The deferred slot.** `CtValue::Deferred` is gone (R2776): a binder no
  argument decides is its own declaration reference, as upstream's is.
  D4 removes its callable-binder use.
- **Lifted thunks** (`$comptime$<owner>$c<k>`, `lifted_application`). MIR
  lifts a body's compile-time expression that is not a bare call into a
  function the elaborator runs. Upstream composes the attribute instead.
  Both evaluate in the one interpreter, so this is a structure gap for the
  `pmir` track, not an evaluator one.
- **Attribute payloads**: R2613 (a `String`'s representation), R2225 (a
  `!kgen.dtype` code byte), and R522 (aliasing in a frozen pointer). These
  are about what a closed value holds, which D does not change.
- **The scalar kinds as library structs** (`redesign.md` §12 4(b)). That
  is G's to plan.

## What would stop a slice

- **A compile-time call whose node the call check does not type**, for
  example a synthesized spelling no node holds. The slice types it through
  the check's evaluation probe (`run_time_typing`), which already reads
  the callee from the node. It never restores a syntactic selector.
- **Instance growth.** If keying an instance by an unevaluated
  construction (D5) splits instances a frozen value merged, the `measure`
  ratchet shows it. The slice files the growth, as the batch runner does,
  and does not restore the freeze.
- **Fuel.** If interpreting a construction where the checker froze one
  exhausts the compilation's fuel budget on a corpus fixture, the slice
  raises the budget and records why. It does not freeze again.
