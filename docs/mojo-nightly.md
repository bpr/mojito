# Mojo Dev-Branch Tracking

Mojito tracks the latest dev branch of Mojo.

The comparison target rolls with upstream `main`; reproducible audits name an
exact upstream commit, Mojo build, audit date, and Mojito baseline. The
differential runner must likewise report its actual `mojo --version`. Advancing
the audit boundary records work to do—it does not claim that Mojito already
implements every change at that boundary.

## Pinned Build — `ef1d1adc4f8` (2026-12-25)

The pinned build is `Mojo 1.4.0.dev2026122505 (4a28708a)`, in the Pixi
environment `~/src/mojo/envs/mojo-2026122505`, and its sources are the
worktree `~/src/mojo/repos/modular-ef1d1adc` at upstream
[`ef1d1adc4f81980b6711b3968f6f65dfe4894c5a`](https://github.com/modular/modular/commit/ef1d1adc4f81980b6711b3968f6f65dfe4894c5a),
whose lockfiles pin that build. The window since the last audit,
[`ef5ce7a4dd…ef1d1adc4f8`](https://github.com/modular/modular/compare/ef5ce7a4dd1523b7e3beaac244717a7fe64527dd...ef1d1adc4f81980b6711b3968f6f65dfe4894c5a),
is recorded under **Current Audit** below.

## Current Audit — `ef1d1adc4f8` (2026-12-25)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`ef1d1adc4f81980b6711b3968f6f65dfe4894c5a`](https://github.com/modular/modular/commit/ef1d1adc4f81980b6711b3968f6f65dfe4894c5a), whose lockfiles pin `Mojo 1.4.0.dev2026122505` |
| Previous upstream audit boundary | [`ef5ce7a4dd1523b7e3beaac244717a7fe64527dd`](https://github.com/modular/modular/commit/ef5ce7a4dd1523b7e3beaac244717a7fe64527dd), `Mojo 1.3.0.dev2026120405` |
| Mojito baseline audited | `6acbde192` (working tree at re-pin, 2026-12-25) |
| Source delta | [Upstream comparison `ef5ce7a4dd…ef1d1adc4f8`](https://github.com/modular/modular/compare/ef5ce7a4dd1523b7e3beaac244717a7fe64527dd...ef1d1adc4f81980b6711b3968f6f65dfe4894c5a) |

The window has 1,703 upstream commits, 448 of them under `Mojo/`, and
crosses the 1.3.0 release (2026-12-17). Its evidence is the entries
`Mojo/docs/site/releases/v1.3.0.md` gained since the last audit and the
1.4.0 nightly changelog reset after it. One large change is in neither:
`4265ae9b681` removed every library API that 1.3 had deprecated. Each
language item below was probed on both compilers and is restated in its
entry. The stdlib diff of the bundled modules is not read yet (R3669).

**Struct fields take default values.** This is the window's main addition
to the language, and it has its own roadmap track, `field-defaults`:

- `var retries: Int = 3` sets the field before every handwritten `__init__`
  body, which may read or overwrite it (R3634).
- The type may be left out and is inferred from the value (R3635).
- `@fieldwise_init` makes a defaulted field's argument optional. Once a
  field without a default follows one with a default, the arguments from the
  first defaulted one on are keyword-only (R3636).
- A default that the initializer always overwrites is never built (R3637).
- A derived `Defaultable` uses the defaults (R3638), and
  `reflect[T].field_default[idx]` reads them (R3639).

The default is a compile-time expression that may name the struct's
parameters but no other field. Upstream calls the design a prototype, to be
discussed after the holidays, so its rules may still move. Until R3634
lands, Mojito parses a typed default and ignores it.

The other language changes:

- `enum` and `union` are official declarations and reserved words (R3655).
  An enum is always `Equatable` and `Hashable` and never `Comparable`
  (R3656), and matching goes through one trait, `EnumLike` (R3657).
- `Span(list)`, `StringSpan(string)`, and list iterators carry interior
  origins, so growing the owner invalidates them, as in Mojito since R3641.
- A `var` pattern binding moves out of nested tuples, struct fields, and
  union payloads (R3642), and a guard may not mutate the subject (R3645).
- A call's result may be assigned over the place its argument views, as in
  Mojito since R3643, a register-passable `read` argument whose destructor is
  trivial aliases nothing, as in Mojito since R3644, and tuple elements at two
  parametric indices may alias, as in Mojito since R3646.
- A lambda may leave out its parentheses and types (R3647), and its result
  type and `raises` are inferred (R3648).
- A reference-returning assignment target is evaluated before the right side
  (R3649), a function type takes a `mut *args` pack (R3650), and a `finally`
  keeps an error's type (R3652).
- A conditional type refines under `and` and `or` (R3653), and `Array`
  elements at constant indices have their own origins (R3654).
- `__accesses` takes a parametric `nested_origins=` mode, which the pinned
  library declares no type for (R3690).
- `__guard` and the `async` forms are gone. Mojito never accepted them.

The library's breaking changes: `ptr[i]` and `ptr + i` are gone (R3660), the
type generators are `PascalCase` (R3661), the triviality predicates are
`is_trivially_*` (R3662), the other deprecated names are removed (R3663,
R1826), `Pointer` holds a reference value (R3664), run-time `!kgen.string`
is gone (R3665), and the untracked origins gained `Unsafe` names (R3666). A
`bool` vector packs one bit per lane in memory (R3658), and `pop.cast` to
`bool` compares with zero (R3659). `std.enums` is new (R3668).

The re-pin turned up one Mojito bug: a field moved out before a nested loop
and restored after it was freed twice. It is fixed the way upstream fixed its
own in the window (`ab7c1134599`).

**Close-out record (2026-12-25).** All four sweeps and the conformance cases
ran against `Mojo 1.4.0.dev2026122505 (4a28708a)`.

- The `_ok` sweep ran 2165 fixtures and the pin rejects 161. Fifteen were
  respelled in place, `comptime_match_patterns` left the ledger, and
  `conformance/assets-mojo-rejects.tsv` holds the other 146 with their
  entries. Of the 2004 the pin accepts, 1977 print the same on both
  compilers. Six of the other 27 are new, for R3642, R3658, R3659, R3669,
  and one pin fault (`move_capture_of_value_bindings`).
- `--extensions` found the pin accepting seven of 28, which moved to
  `assets/ok`.
- `--errors` ran 1544 fixtures. 29 verdicts changed: 21 fixtures now run at
  the pin (`divergence` rows), and four now fail as Mojito says they should.
  The other four, and 24 whose verdict held, now fail first on a removed or
  changed API, so their own defect goes unexamined (`ledgered`).
- `--benchmarks` is clean over its 11 programs.
- Conformance passed 549 of 574 cases. The other 25 are the window's
  movement: 21 became `mojito-only`, two `mojo-only`, and two `output-diff`.
- The native CPU table has the same 79 CPUs and features. The pin's LLVM
  adds `razorlake`, which Mojito's 23.1.8 does not have (R3671).
- The Unicode case tables were regenerated for the first time since
  `a79fbdf59f2`. `upper()` and `lower()` follow the pin's added special
  mappings, and `isupper()` and `islower()` its rule for titlecase letters.

## Historical Audit — `ef5ce7a4dd` (2026-12-06)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`ef5ce7a4dd1523b7e3beaac244717a7fe64527dd`](https://github.com/modular/modular/commit/ef5ce7a4dd1523b7e3beaac244717a7fe64527dd), whose lockfiles pin `Mojo 1.3.0.dev2026120405` |
| Previous upstream audit boundary | [`a431ffa8af8ef7cb5bb4a11ec6409fed203107bb`](https://github.com/modular/modular/commit/a431ffa8af8ef7cb5bb4a11ec6409fed203107bb), `Mojo 1.3.0.dev2026110105` |
| Mojito baseline audited | `dcf635741` (working tree at re-pin, 2026-12-06) |
| Source delta | [Upstream comparison `a431ffa8af…ef5ce7a4dd`](https://github.com/modular/modular/compare/a431ffa8af8ef7cb5bb4a11ec6409fed203107bb...ef5ce7a4dd1523b7e3beaac244717a7fe64527dd) |

The window covers the unaudited `e6e596ce2c` pin and everything after it,
about 2,550 upstream commits. Its evidence is the 747 lines the 1.3.0
nightly changelog gained. The stdlib diff of every bundled module is
read (2026-12-07): what needs compiler work is filed (R189, R2033,
R2965, R2966, R2967, R2968); R2922 has landed. Every language item below was probed on
both compilers; the probes are under `target/probes/repin/` of the re-pin
session and are restated in each entry.

The window's language work, in the order to land it:

- A call splats a pack into a variadic pack beside other arguments,
  `show("[", *args, "]")` (R2897).
- A `try` block unifies the error types its calls raise (R2898), and takes
  several typed `except T as e:` clauses (R2899).
- `guard` is stable, with `comptime guard` (R2900). Mojito had planned the
  spelling as an extension of upstream's experimental `__guard`.
- A comparison tries the right operand's reflected method, `0 < value`
  (R2901).
- `var (x, y) = (a^, b^)` moves without copying (R2902), and a `var` case
  binding takes its element out of an rvalue tuple subject (R2906).
- Tuple and pack elements have their own origins, so two may be passed
  `mut` at once (R2903).
- A conditional type `A if c else B` refines to its arm under
  `comptime if c` (R2904).
- Interior origins: a reference into a `match` payload dies with the
  subject's reassignment (R2905), the library's pointers, spans, and
  iterators carry interior origins (landed with R2922), a call passing a
  value whose type names a mutable origin invalidates that origin's
  interiors unless it declares `__accesses(none o)` (landed with R2969), and the pin now accepts a
  field's origin returned as its holder's (R2928), a reassigned stale view
  (R2930), and a comprehension that transfers a consumed list's elements
  (R2931).
- A container passed immutably beside its element passed `mut` is an
  aliasing error, the receiver included (landed with R2923).
- The triviality flags are `__unsafe_is_trivially_*` (R2910), and MLIR
  index operands are `!kgen.scalar<index>` (R2924).
- Sequence patterns over elements that are tuples, structs, or sequences
  run at the pin (R2929).
- `Origin._subtree` is accepted at the pin, so its four fixtures stop
  being extensions (R2932).

The library's breaking changes: `Optional`'s cases are `some` and `none`
(R2907), `find()` returns `Optional[Int]` (R2908), constants and
enum-like members are `snake_case` (R2909), `Dict` and `Set` take a
`HasherBuilder` (R2913), file and `os` functions raise `IOError` (R2914
ported the type, R2954 moves the raises), `SIMD.shuffle()` takes lane
parameters (R2915), parameter keywords are
renamed (R2916), deprecated APIs are removed (R2920), the `hash` aliases
are `DefaultHasher` and `DefaultComptimeHasher` (R2925), and `print`'s
`file` is a `BorrowedFileDescriptor` (R2926). Two numeric fixes, a float `divmod`
by zero (R2911) and an integer exponent past 32 bits (R2912), arrived with
upstream's `__divmod__` and `_powi` bodies in R2917's library diff. Float printing rounds a halfway `Float32` to even
(added to R159).

**Close-out record (2026-12-06).** The three `assets/` sweeps ran against
`Mojo 1.3.0.dev2026120405 (06742f62)`. The `_ok` sweep runs 2039
fixtures: the pin rejects 72, and runs again the three the previous
re-pin ledgered as upstream regressions. Four were respelled in place (a
function named `guard`, now a keyword, and a trait that needed
`Deinitable`), and the 68 rows of `conformance/assets-mojo-rejects.tsv`
name their entries. Four are new upstream regressions: the pin crashes on
`for_destructuring_lifetimes`, `for_destructuring_targets`, and
`mlir_pop_array_operand_bits`, and misprints an MLIR type for
`variadic_pack_pointer_maps`. `--extensions` finds the pin accepting four
of 43 (R2932). `--errors` runs 1417 fixtures: 22 verdicts changed, 20 of
them fixtures the pin now runs (`divergence` rows naming R2901, R2903,
R2928, R2929, R2930, and R2931), and about fifty first complaints were
reworded or masked by the library's renames. Twelve `conformance/cases.tsv`
`run` rows became `mojito-only`. The native CPU table was regenerated: the
same 79 CPUs, with `cf` added to two, and LLVM stays 23.1.

Differential conformance against the same build passed 554 of 569
cases. Seven failures are the window's movement: three `run` cases
became `mojito-only` (R2920, R2925), `string-search-extras` became
`output-diff` (R2908), `literal-left-comparison` became `mojo-only`
(R2901), and `subtree-origin-cast` became a `run` row (R2932). The other
eight are Mojito regressions since the `e6e596ce2c` re-pin, unrelated to
the pin: a prelude name undefined in a loop's `else` block (R2927, two
cases and two `assets/ok` fixtures), origin inference for function values
(R2933, three cases), an overloaded function value (R2934), an augmented
subscript assignment (R2935), `MaybeUninit`'s triviality (R2936), and a
dropped call before `.length` (R2937).

## Historical Audit — `a431ffa8af` (2026-11-01)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`a431ffa8af8ef7cb5bb4a11ec6409fed203107bb`](https://github.com/modular/modular/commit/a431ffa8af8ef7cb5bb4a11ec6409fed203107bb), whose lockfiles pin `Mojo 1.3.0.dev2026110105` |
| Previous upstream audit boundary | [`cfd79ca736884aefbb5636bc8eacc79888b233c6`](https://github.com/modular/modular/commit/cfd79ca736884aefbb5636bc8eacc79888b233c6), `Mojo 1.2.0.dev2026101705` |
| Mojito baseline audited | `3379d712` (working tree at re-pin, 2026-11-01) |
| Source delta | [Upstream comparison `cfd79ca736…a431ffa8af`](https://github.com/modular/modular/compare/cfd79ca736884aefbb5636bc8eacc79888b233c6...a431ffa8af8ef7cb5bb4a11ec6409fed203107bb) |

The window crosses the 1.2.0 release (2026-10-22), so its evidence is two
documents: the entries the released
[`Mojo/docs/site/releases/v1.2.0.md`](https://github.com/modular/modular/blob/a431ffa8af8ef7cb5bb4a11ec6409fed203107bb/Mojo/docs/site/releases/v1.2.0.md)
gained after the previous audit's staged copy, and the 1.3.0 nightly
changelog reset after it. The stdlib diff of every module Mojito bundles was
read beside them. A local pinned worktree lives at
`~/src/mojo/repos/modular-a431ffa8` and the differential Pixi environment at
`~/src/mojo/envs/mojo-2026110105`.

The window's largest change removes legacy closures: the `capturing` effect
and the `@parameter`, `@__parameter`, `@__copy_capture`, and
`@__move_capture` decorators are errors, a nested function declares a
capture list instead, and a function passed as a compile-time parameter must
be `thin`. Mojito now rejects both with the pin's texts. The language otherwise gains a
`with` that borrows a named manager, a consuming error-taking `__exit__`,
`var` case bindings that take a payload out of an rvalue subject, `_` holes
nested in parameterized types, a float result for an integer literal to a
negative power, and negative number literals as patterns, and deprecates
`@explicit_destroy("...")` and `__del__`. The library renames
`ParameterList.size` to `length` and `isspace` to `is_ascii_whitespace`,
removes `Powable`, `CeilDivableRaising`, and `_Expable`, makes an integer
power abort on a negative exponent, and reshapes the descriptor, file,
`OwnedPointer`, and `Layout` surfaces. The compiler's `pop.cmp ne` over
floats became unordered, an unread `if` keeps the call in its `elif`
condition, and a nested residual match completes its enclosing case.

## `a431ffa8af` Prioritized Changeset

The order below is the recommended implementation order. Compatibility
aliases may be retained deliberately only while upstream itself keeps the
deprecated form.

### 0. The library's renames and removals

Status 2026-11-01: DONE — the bundled `ParameterList` declares `length`
(upstream renamed `size`), and the checker no longer reads a value pack's
`length` as a `TypeList`'s, so `values.length` reaches the declared member.
`String` and `StringSpan` declare `is_ascii_whitespace`, keeping `isspace` as
upstream's deprecated forward. `Powable` and `CeilDivableRaising` are gone
from `std.math`, the prelude, `SIMD`'s conformance list, and the checker's
modeled conformances: `**` on a type parameter reaches a user trait's
`__pow__`. `exp[T: _Expable]` is gone, as upstream replaced it with a
`ComplexSIMD` overload Mojito does not bundle. Fixtures and probes followed.

### 1. Integer powers abort on a negative exponent

Status 2026-11-01: DONE — `_powi` and `SIMDLength.__pow__` abort with
upstream's message, an integral base with a float exponent is a compile-time
error, and `_powf_scalar` takes an integral exponent past `Int32` through
`exp(log)` with the base's sign. The same port brings `SIMD.slice`'s offset
check (a multiple of the output width, where it was the target's vector
width) and `__divmod__`'s unguarded mask. `assets/ok/pliron_trap_pow_negative.mojo`
moved to `assets/runtime_error`. An integer literal to a negative literal
power is a float literal upstream (R1821).

### 2. `pop.cmp ne` over floats is unordered

Status 2026-11-01: DONE — the pin now runs `ne` unordered as well as folding
it so, so `Bool(NaN)`, `n.ne(n)`, and `any` over a NaN lane are `True`. The
VM, Pliron, and both compile-time folders follow, and MIR schema 1.154 gives
a float `binary ne` that meaning.

### 3. Negative number literals are match patterns

Status 2026-11-01: DONE — `case -1:` and `case - 2.5:` parse as literal
patterns, where any other signed operand still needs `==`.

### 4. An unread `if` keeps the call in its `elif` condition

Status 2026-11-01: DONE — `HoistYieldResults` erases an `if` with no read
result only when no `elif` condition region computes anything;
`assets/ok/if_unread_elif_call_skipped.mojo` became
`if_unread_elif_call_runs.mojo`.

### 5. Legacy closures are removed

Done: the `capturing` effect and the `@parameter` family reject with the
pin's texts, and the corpus moved onto capture lists and closure-trait
binders. The bundled handler APIs (R1433, R1124) and the run-time capturing
leniencies (R176) are withdrawn.

### 6. Language changes still to follow

- A `with` over a named manager borrows it (R1819).
- An error-taking `__exit__` may take `var self` or `deinit self` (R1820).
- An integer literal to a negative literal power is a float literal (R1821).
- A `match` cluster no longer keys an `== expr` or a concatenated string
  under the empty spelling (R1822).
- Initializers that differ only in a refined `out self` overload on the
  result (R1830).
- `@explicit_destroy("...")` is deprecated for `not Deinitable else
  "..."`, and a conditional `Deinitable where ... else "..."` reports its
  message when a value is abandoned (R1115, then the bundled library).
- A `_` hole nested in a parameterized argument type auto-parameterizes, as
  in Mojito, which prints a wrong value for it at a single caller (R1817).

### 7. Library surfaces still to follow

`FileDescriptor`, `BorrowedFileDescriptor`, and a consuming
`FileHandle.close` (R1824); `OwnedPointer(init_with=)` and `deinit_with`
(R1825); `Layout(length=)` and `Sized` (R1826); the plugin hooks' `__enum`
math ops (R1828); and the `OptionalPointer` aliases' deprecation (R230).

### 8. One upstream regression, recorded rather than matched

A `var` binding beside a literal in a tuple pattern over an rvalue subject
fails the pin's lifetime check ("use of uninitialized value '(pattern
child)'"); a named subject runs. Three fixtures sit in
`conformance/assets-mojo-rejects.tsv` as `upstream-regression`, and
`conformance/probes/var_case_rvalue_tuple_literal_sibling.mojo` watches the
pin. Of the previous window's three regressions, the `for … else` over
`range` is fixed (`loop-completion` is a `run` row again), and the explicit
`Tuple[*Ts](*args^)` application and `Tuple.reverse()` still fail.

**Close-out record (2026-11-01).** The differential conformance run against
the exact audited build (`mojo --version` reports `Mojo 1.3.0.dev2026110105
(ce3afc14)` from `~/src/mojo/envs/mojo-2026110105`) passed 546/561 before
this pass. The fifteen failures were the window's own movement: nine
callable cases on the removed closures (respelled, `run` again), two on
the `FileHandle` change (`mojito-only`, R1824), two on the unordered `ne`
(fixed), one on `Powable` (respelled), and `loop-completion`, back to `run`.
One row was added (`match-cluster-nested-completion`, promoted from its
probe).

The three `assets/` sweeps ran against the same build. `--extensions`
passes: the pin rejects all 86. The `_ok` sweep runs 1556 fixtures: the pin
rejects 43, 35 of them new. Seventeen were followed in place (the
`ParameterList` rename, `Powable`, `_Expable`, and the integer powers), and
eighteen are ledgered rows with roadmap tasks: eleven on the removed
closures, two on `FileHandle`, two on the plugin ops, and three on the
upstream regression above. Mojito's output differs on 18, two of them new:
the `elif` call (fixed) and the cluster keying (R1822). `--errors` runs 1022
fixtures: three verdicts changed (`file_read_closed_handle.mojo` now fails
to compile on the `FileHandle` change, `simd_element_list_too_few.mojo`
times out, and `refined_out_self_overload_on_result.mojo` runs, R1830), and
eighteen first complaints were reworded. Five are now masked by the closure
removal and moved to `ledgered`, and four keep `handler-argument` behind the
same complaint. `--benchmarks` passes over 11.

Every probe in `conformance/probes/` ran; the README records the result.
The native CPU table was regenerated (`scripts/gen-x86-cpu-table`) and lists
the same 79 CPUs and 230 features. The default Rust gate (`cargo build`,
Clippy, the manifest checker) ran in the same state; the full suite is the
nightly gate's.

## Confirmed Alignment And Audit-Only Work

Do not create duplicate implementation tasks for changes the stable baseline
already covers:

- Ordinary initialized values are movable by default. Conditional `Movable`
  opt-out (`Movable where False`) is now effective at transfer, `var`
  parameter/receiver, and capture sites (2026-08-09).
- Fresh local names already require explicit `var`, which is stricter than
  upstream's current warning. Package members already require explicit imports.
- Callable structs already need nominal callable-trait conformance;
  shape-compatible `__call__` alone is insufficient.
- Candidate implicit conversion already filters to `@implicit` constructors
  before selection; upstream's latest change is a compile-time performance win,
  not a semantic gap for Mojito.
- Custom method receiver types are already rejected; Mojito's parser admits
  only the ordinary `Self` receiver forms.
- Int and `Scalar[DType.int]`, current reflection field handles, `StringDict`
  kwargs storage/forwarding, origin-parameterized borrowed `Iterable`, and
  monomorphic `IterableOwned.IteratorOwnedType` are present.
- The two-root namespace-directory example — `foo.bar` and `foo.baz` imported
  from distinct `-I` roots sharing the `foo` prefix — is pinned permanently by
  `tests/module_test.rs` `two_roots_share_a_namespace_directory_prefix` and was
  hand-verified against the audited build (`mojo run -I root_a -I root_b`
  prints `3`, 2026-08-15). Source-package precedence and package
  `__init__.mojo` boundaries are unchanged.
- `range(..., step=0)` is empty in nominal runtime iteration, direct compile-time
  unrolling, and VM-backed CTFE.
- `Error` is treated as implicitly copyable by the current checked type facts,
  and the caught-error `raise e` shape is pinned by the `raise-caught-error`
  differential case (both compilers relay and print `caught boom`; Mojito's
  `print(e)` rendering was aligned to the bare message).
- Unhandled errors already print `unhandled error: …` to **stderr** on both
  backends (VM CLI via `eprintln!`, native via `mjrt_unhandled_error`),
  matching upstream's stdout→stderr change in this window.
- Upstream's range fixes are already covered or moot: `step=0` is empty
  everywhere; Mojito's `range()` overloads are Int-only (small-scalar strided
  wraparound cannot arise) and `reversed()` on ranges is a recorded
  out-of-subset limitation, so the reversed-near-limit and
  `reversed(reversed(...))` changes have no Mojito surface.
- `ceildiv` already derives the unsigned ceiling from floor division and
  remainder (no near-max overflow), and scalar float hashing folds the sign
  of zero before the value reaches the hasher.
- Parametric `raises` with any primary-expression type (`raises Self.Assoc`)
  already parses through `parse_type` in both signatures and function types.
- The bulk of this window's Removed entries name APIs Mojito never exposed —
  `InlineArray`, `ImplicitlyDestructible`/`ImplicitlyDeletable`, `ImmutSpan`,
  `as_immutable()`/`get_immutable()`, `String.as_string_slice()` and
  `String.set_byte_length()`, the pre-unification pointer aliases
  (`MutUnsafePointer` family), the raw memory helpers (`memcpy`/`memset`/
  `memcmp`/`uninit_*_n`/`destroy_n`), the `destroy_pointee`/`init_pointee_*`
  family and `Pointer.type`, `steal_data`/`OwnedPointer.take`/`Variant.take`
  (Mojito shipped `into_inner`/`unwrap` vocabulary from day one),
  `ConditionalType` + `std.utils.type_functions`, `trait_downcast`, the
  coroutine prelude types, and `.mojopkg` loading. Audit-only: no code change.
- Bridges that survive this window because upstream still carries the
  deprecated form: `UnsafePointer` (alias of `Pointer`), Tuple's
  `element_types` alias for `Ts`, and `@parameter if`/`@parameter for`
  (which Mojito never parsed — a subset stance, not a bridge). Newly
  deprecated upstream without Mojito surface: `Pointer.mut_cast`,
  `unsafe_ptr()` on always-valid holders (→ `ptr()`), and the
  `is_trivially_*()` function spellings Mojito already rejects in favor of
  the `IsTrivially*` predicates.
- From the `26cfe94f40` window: a bare assignment to an undeclared name is a
  hard error upstream too, so Mojito's long-standing `var` requirement is no
  longer stricter than the pin; `alias` is an ordinary identifier again, which
  Mojito always allowed; and the removed `@parameter if` / `@parameter for`
  forms were never parsed. Upstream's near-miss spelling suggestions, the
  compile-time wins (implicit-conversion filtering, geometric `List` growth,
  t-string encoding), and the fixes with no Mojito surface (base64 decoding,
  macOS `os.stat`, `PythonObject` reference counts, Apple-GPU intrinsics) are
  audit-only.
- From the `cfd79ca736` window: `()` was never a type in Mojito either, so
  only the `Tuple[]` spelling is new (R1120); `__async`/`__await`, the
  `Endian` type, `EnumLike`'s default `Writable` and `_enum_is_exhaustive`,
  `Coord`, `TargetAccelerator`, the `CompilationTarget` vendor predicates
  and the removed `has_*_gpu_accelerator()` functions, the TMA descriptor
  types, jemalloc in the compiler, the language server's address-space
  tokens, and the telemetry fix have no Mojito surface. The `std.math`
  functions that stopped calling the system libm (`atan`, `atan2`, `tan`,
  `gamma`, `lgamma`, `expm1`, `log`, `log10`, `log1p`, `logb`, `erf`,
  `erfc`, `cbrt`, `hypot`, `remainder`, `scalb`, `nextafter`, `acosh`,
  `asinh`, `atanh`, the Bessel functions) are audit-only until a sweep
  shows a last-ulp difference against Mojito's libm-backed leaves; none did
  in this run. `atof` rounding and long-mantissa fixes, `c_char` signedness
  on ARM, `SIMD.insert` of a `Scalar`, and recursive struct layouts through
  a parametric indirection have no fixture that reaches them. Passing `x^`
  to a borrowed argument now warns upstream; Mojito has no warning channel,
  and `conformance/probes/README.md` notes the pin's text.
- Deprecation warnings the `26cfe94f40` pin now prints over the `assets/`
  corpus, each naming a spelling that is scheduled to expire: positional
  `p[0]` on a `Pointer` (use `unsafe_offset=`), `UnsafePointer` (use
  `Pointer`), and a redundant trait composition such as `Copyable & Movable`.
  They are warnings today, so the fixtures still compile; the next window that
  turns one into an error is the one that reaches Mojito.

- From the `ef5ce7a4dd` window: semicolon-separated `if` and `guard`
  clauses were added (`bfcf3b8dc4`) and deprecated before the December
  release (`a0cd4ad50a`), so Mojito does not follow them. A partially
  bound type whose later parameter defaults on an unbound one
  (`NestedDeps[_]`) already runs. `f(items, items[0])` with a `mut` element
  and a `List.unsafe_ptr()` used after `append` already reject, the
  pointer with the pin's text. The `ref` convention over a
  parametrically mutable origin promising read-only access (`514f99ac31`)
  has no probe that tells the two compilers apart. Warnings Mojito has no
  channel for: a `match` over literals with no catch-all, a closure
  capturing an `UnsafeAnyOrigin` value, `@explicit_destroy` on a trait,
  and an unreachable `except`. The function-conversion error's
  explanation, the `--elaboration-stats` and `--parser-stats` reports, `mojo
  precompile --namespace`, the GPU and Python changes, and the macOS crash-report
  change have no Mojito surface. The library additions (`Dict.keep_if`,
  `Dict.get_or_insert`, `filter()`, `Iterator.count`, `fold`, and
  `reduce`, `SIMD.try_cast`, a three-argument `pow`, a raising `ord()`,
  `Path.devnull()`, typed `assert_raises`, `Span`'s `Equatable`, a
  `Writable` `VariadicPack`, `exit() -> Never`) wait for demand, as the
  `stdlib` track's rule says.
- From the `a431ffa8af` window: `List.insert` and `List.clear` are
  stabilized upstream and already bundled; a precompiled package no longer
  leaks names (`std.os.getenv` after `from std.os import getenv`), which
  Mojito already rejects; contextual member calls with run-time arguments
  (#7204), a trailing `finally` after a nested `try` (#6718), the folded
  `Int(UInt32.MAX)` (#7154), the Python-matching `startswith`/`endswith`
  edges, and `split("")` already agree. `String.isspace` was renamed in the
  previous window, which its audit missed. The `Optional` niche sizes,
  `normpath`, `ConvertibleToPython`, `ArcPointer.deinit_with`, the Apple M6
  targets, the AMD intrinsic moves, `CompiledFunctionInfo`, and the removed
  `StringSpan` mutability have no Mojito surface. `__del__` warns as
  deprecated for `__deinit__`, which Mojito already accepts.

## Monitored Or Deferred Movement

These changes should remain visible without displacing the CPU language work:

- `Atomic[T]` now takes a value type instead of a `DType`. Atomics and
  concurrency remain outside the current parity pass, but primitive
  concurrency is expected eventually (`docs/architecture.md`), so this shape
  is worth tracking.
- `CompilationTarget` is now a public type threaded through `size_of()`,
  `align_of()`, and `compile_info()`, with `CompilationTarget.current()` and a
  new `TargetAccelerator` carrying GPU metadata. Mojito's target facts
  live in `mojito-native-core` and its layouts in `mojito_dialect::layout`; this is the shape to
  mirror when that surface becomes user-visible.
- `Layout` and `Allocation` carry alignment as a keyword-only `Alignment`
  parameter instead of a runtime field, and only compile-time alignments are
  supported. Native layout work should follow that split rather than inventing
  a runtime alignment field.
- `mojo build`/`mojo run` gained `--mlir-timing`, `--llvm-timing`,
  `--timing-json`, and `--timing-file`. Mojito has its own `--timings`; the
  JSON shape is worth matching if the flags ever converge.
- The `@__doc_inline` decorator documents re-exported symbols in the importing
  module. Mojito has no documentation extraction, so this is a signal only.
- Experimental FP6 encodings are packed storage formats without general
  arithmetic or conversions. Revisit them after ordinary scalar/SIMD parity.
- `external_call(..., num_fixed_args=N)` runs over Mojito's closed libc callee
  table (`mojito_dialect::ffi`; the filesystem, directory, and environment
  calls the stdlib ports need). Platform C ABI forwarding beyond that table and
  dynamic library lifetime improvements depend on a real FFI/native boundary.
  Record them with native backend and ABI work.
- `size_of` now includes alignment padding. Implement it with observable CPU
  layout/ABI semantics, not by inventing VM-only sizes.
- Address-space expansion, GPU/MAX package moves, GPU APIs, and Python
  interoperability remain outside the current subset. GPU is a stretch goal
  (`docs/architecture.md`), so these are signals worth keeping visible rather
  than permanent exclusions.
- `__generator_type` and coroutine internals are useful signals for possible
  future generators/coroutines, but are not yet a public parity gate. Keep HIR
  and MIR extension points general rather than implementing this internal
  spelling. (This window privatized the coroutine prelude types and the
  `std.runtime.asyncrt` task API, reinforcing the deferral.)
- The `Bench`/`Bencher` family finished migrating from compile-time parameter
  closures to unified runtime-argument closures, and the parametric
  `benchmark.run[func]()` overloads were removed. Benchmarking is outside the
  subset; the unified-closure argument shape is the part to watch.
- `CompilationTarget` gained `is_arm()`/RISC-V predicates and re-based
  `is_x86()` on the triple; with the redundant `Int` overload removals in
  `std.bit`/`std.math` (Int is `Scalar[DType.int]`, the SIMD overloads absorb
  them), these are native-target and stdlib-breadth concerns, not language
  parity.
- `strip`/`lstrip`/`rstrip` now take `ImmStringSpan` chars; Mojito's strip
  family takes `StringSpan` chars (no `Imm*Span` aliases — recorded
  divergence on the Span origin-slot row).
- `atol()` now raises across the full out-of-`Int`-range and
  whitespace-only surface; Mojito has no `atol`/`Int(String)` parsing yet.
- `@align(N)` beyond natural alignment is now honored for every value
  including array/List elements — relevant to native-backend layout work,
  not the VM.

## Open Questions And Probes

Open questions, ambiguities, and known mismatches each get a minimal program
in [`conformance/probes/`](../conformance/probes/) runnable against both
compilers, with the question and the follow-up actions documented in the
file's header. Run the probes (and the re-probe list in that directory's
README) against the exact audited build at every re-pin.

## Review Policy

Before closing a language-parity milestone:

1. Fetch upstream `main` and record its full commit, commit date, and the Mojo
   version pinned by its current lockfiles. The rendered nightly page is a
   discovery aid, not the reproducible audit identity.
2. Diff from the preceding audit hash. Review every intervening language,
   library, removal, and fixed-behavior entry across both the active nightly
   changelog and any release document created by a changelog cutover.
3. Inspect the changed manual and standard-library declarations. Renames,
   conditional conformances, and compiler/stdlib handoffs are not always
   repeated in the condensed changelog.
4. Update `conformance/parity.tsv` first. A newly introduced mismatch becomes a
   documented subset/divergence until implementation and differential evidence
   justify `implemented`/`match`.
5. Update `roadmap.md`, grammar and architecture documentation, fixtures, and
   bundled Mojo sources affected by removed or renamed syntax.
6. Run differential conformance with a Pixi environment containing the exact
   audited build. Retain `mojo --version`, the upstream hash, and the Mojito hash
   with the results.
7. Regenerate the native CPU table (`scripts/gen-x86-cpu-table`). When the
   pin's LLVM major or minor version moves, re-diff
   `crates/mojito-native-core/src/target/x86_host.rs` against that LLVM's
   `llvm/lib/TargetParser/Host.cpp`, whose `sys::getHostCPUName` it ports.

## Historical Audit — `cfd79ca736` (2026-10-17)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`cfd79ca736884aefbb5636bc8eacc79888b233c6`](https://github.com/modular/modular/commit/cfd79ca736884aefbb5636bc8eacc79888b233c6), whose lockfiles pin `Mojo 1.2.0.dev2026101705` |
| Previous upstream audit boundary | [`26cfe94f400b71afd2cccf439fde95488910c48d`](https://github.com/modular/modular/commit/26cfe94f400b71afd2cccf439fde95488910c48d), `Mojo 1.2.0.dev2026092105` |
| Mojito baseline audited | `643802dc` (working tree at re-pin, 2026-10-17) |
| Source delta | [Upstream comparison `26cfe94f40…cfd79ca736`](https://github.com/modular/modular/compare/26cfe94f400b71afd2cccf439fde95488910c48d...cfd79ca736884aefbb5636bc8eacc79888b233c6) |

The window's evidence is the staged 1.2.0 release document
([`Mojo/docs/site/releases/v1.2.0.md`](https://github.com/modular/modular/blob/cfd79ca736884aefbb5636bc8eacc79888b233c6/Mojo/docs/site/releases/v1.2.0.md),
dated 2026-10-22, which absorbed the nightly changelog from the 1.1.0
cutover) plus the nightly changelog reset after it, which carries one entry
(`Tuple` elements need not be `Movable`; `Tuple(init_with=...)`). A local
pinned worktree lives at `~/src/mojo/repos/modular-cfd79ca7` and the
differential Pixi environment at `~/src/mojo/envs/mojo-2026101705`.

The window is dominated by one language feature: pattern matching left its
experimental `__match` spelling and shipped as `match`/`case`, with
`comptime match`, `if case`/`while case`, list destructuring and list
patterns, and `EnumLike` case patterns. Its vocabulary reaches Mojito
first: `match` and `case` are keywords (as `class`, `del`, and `yield`
already were at the pin), so none may name a binding without backticks.
Two renames reach the bundled library — `std.hashlib` is `std.hash`, and
`FileDescriptor` is `RawFileDescriptor` over a `c_int` — and `()` is
always a tuple value, `Tuple[]` the empty tuple's type. The library
movement is broad: `Tuple` elements need not be `Movable`, `Tuple` gains
`init_with` and `first_of`, `consume_elements`/`deinit_with`/`SIMD.reduce`
take their handler as a runtime closure, `Defaultable` synthesizes
`__init__`, `Array` slices into a `Span`, `Hasher` drops `__init__` and
`finish` borrows, and most of `std.math` stopped calling the system libm.
`async`/`await` became `__async`/`__await`. Two upstream regressions
surfaced in the differential run and are recorded as probes rather than
matched (section 7).

### Changeset — sections 0–2 closed; 3–6 filed (R1114–R1143); 7's `for … else` regression fixed upstream at the next pin

The order below is the recommended implementation order. Compatibility
aliases may be retained deliberately only while upstream itself keeps the
deprecated form.

#### 0. `match`, `case`, `class`, `del`, and `yield` are keywords

Status 2026-10-17: DONE — the five words lex as keywords (`Token::keyword`),
so a variable, parameter, field, or imported name spelled by one is a parse
error unless stropped, a free or nested `def` named by one is rejected by
the checker as before (now including `case`), and a method may still be
named `match` or `case` and called as one (`expect_member_name`).
`assets/parse_error/reserved_word_binding_name.mojo` and
`conformance/fixtures/reserved_method_name.mojo` pin both sides.

Probed at the pin: `var match = 1`, `def f(match: Int)`, and a `match`
field each fail to parse ("escape keyword 'match' with backticks to use it
as an identifier"), `def match` and `def case` are rejected ("cannot be
used as a function name in this context"), and `s.match()` / `s.case()`
run. `class`, `del`, and `yield` behave identically, which the previous
audits had not probed as binding names.

#### 1. `std.hashlib` is `std.hash`

Status 2026-10-17: DONE — the bundled package, every import in the stdlib,
fixtures, probes, tests, and docs, and the `__module$std$hash$…` symbol
spellings moved. The pin has no `hashlib` ("unable to locate module
'hashlib'"), which had flipped two probes to rejection.

#### 2. `FileDescriptor` is `RawFileDescriptor`

Status 2026-10-17: DONE for the name — the bundled struct, `std.io` and
prelude exports, `sys.stdout`/`stderr`/`stdin`, the checker's `print(file=)`
type name, the VM and Pliron descriptor readers, and the fixtures moved,
and the field is `_value` as upstream's. The pin takes its descriptor as a
`c_int`, aborts on a negative value, and exposes `-1` as a niche
(`UnsafeSingleNicheable`); that is R1127. The same change made
`external_call["write", c_ssize_t](1, …)` in a fixture conflict with the
stdlib's own `write(c_int, …)` declaration ("existing function with
conflicting signature"), so the fixture spells `c_int(1)` and
`c_size_t(len)` as upstream's `write_bytes` does.

#### 3. `match`/`case` pattern matching

`match subject:` with `case` arms over literals, `|` alternatives, guards,
name/`as`/`var`/`ref` bindings, tuple, struct, and list patterns,
`.Some(x)` cases of `EnumLike` types, explicit `== value` patterns, and
`comptime match`; `if case`/`while case`; `var [first, *middle, last] =
values`. The window's one large feature landed in slices: `match`, `if
case`, and `while case` run, and R1132–R1143 are the entries and residues
that remain (enum cases, sequences, iteration targets, `comptime match`).

#### 4. `where <cond> else "<message>"` and `not <Trait>`

Carried from the previous window, where they were described but never
filed: R1115 (the constraint-message spelling) and R1114 (the opt-out
spelling, now the manual's only spelling for explicit destruction,
`not Deinitable else "call 'cleanup()'"`).

#### 5. `Tuple` shape

`()` is a tuple value and `Tuple[]` the empty tuple's type (Mojito already
rejects `()` as a type; the spelling is R1120). `Tuple[*Ts: AnyType]` with
`Movable`/`Deinitable`/`Defaultable`/`RegisterPassable`/`ImplicitlyCopyable`
conditional on every element (R1121), `Tuple(init_with=…)` (R1122),
`Tuple.first_of[T]()` (R1123), and `consume_elements`/`deinit_with`/
`VariadicPack.consume_elements` taking the handler as a runtime closure
argument (R1124). `SIMD.reduce(closure)` has no Mojito surface: the
bundled vector exposes the `reduce_add` family only.

#### 6. Align in-subset library surfaces

- `Hasher` requires neither `__init__` nor a consuming `finish`; the
  collections bound `H: Hasher & Defaultable & Deinitable` (R1125).
- `Defaultable` provides a default `__init__()` over reflected fields
  (R1119).
- `Array` slices into a `Span` (R1126).
- Carried from the previous window with no Mojito spelling yet:
  `hash_bytes(ImmSpan[Byte])`, `TypeList.any()`/`all()`, `fill_with=`
  constructors, `deinit()`, the `Span` `unsafe_init_*`/`unsafe_assume_init`/
  `unsafe_deinit_elements` helpers, `CStringSpan`/`as_c_string_span` (the
  pin now warns on every `as_c_string_slice` in the corpus; the old names
  remain aliases), and the `std.simd` module home.
- No Mojito surface: `Endian` and `SIMD.to_endian`/`from_endian`
  (`from_bytes`/`as_bytes` are not bundled), `Coord.product[T]()`/
  `replace_dynamic`, `TargetAccelerator`, the kernel and GPU moves.

#### 7. Two upstream regressions, recorded rather than matched

- A `for … else` over `range` skips its `else` clause at the pin, while the
  same loop over a `List` runs it and the previous pin ran both.
  `conformance/cases.tsv` carries `loop-completion` as `output-diff`, and
  `conformance/probes/for_else_over_range.mojo` flips it back.
- The explicit application `Tuple[*Ts](*args^)` no longer constructs from a
  bounded pack ("cannot unpack a pack of type 'Movable' ('Ts.values') into
  a call that expects a pack of type 'AnyType'"), for every bound tried,
  while the inferred `Tuple(*args^)` runs. Every fixture, probe, and the
  bundled `std.collections.pack_tuple` spell the inferred form; Mojito
  accepts both, and `conformance/probes/tuple_explicit_pack_application.mojo`
  watches the pin.
- `Tuple.reverse()` declared `-> Tuple[*Ts.reverse()]`
  (`assets/ok/tuple_reverse_concat.mojo`) is rejected with "cannot
  implicitly convert" between two identically printed `Tuple[*…tabulate…]`
  types. The fixture sits in `conformance/assets-mojo-rejects.tsv` under the
  new `upstream-regression` family, which the sweep clears the day the pin
  accepts it again.
- The pin segfaults on `assets/type_error/variant_deinit_with_bad_handler.mojo`
  (a lambda of the wrong shape handed to `Variant.deinit_with`), which the
  error ledger records as `skip`, "rejected without a diagnostic".

**Close-out record (2026-10-17).** The differential conformance run passes
551/551 `conformance/cases.tsv` cases against the exact audited build:
`mojo --version` reports `Mojo 1.2.0.dev2026101705 (46f49943)` from the
`~/src/mojo/envs/mojo-2026101705` Pixi environment (pinning the conda nightly
that `cfd79ca736884aefbb5636bc8eacc79888b233c6`'s lockfiles pin); the Mojito
side is commit `643802dc` plus this uncommitted pass. The first run reported
nine failures, every one the window's own movement: `tuple-values`,
`empty-runtime-pack`, `variadic-method-type-params`,
`variadic-pack-upstream-spellings`, and `pack-bare-in-struct-header` on the
explicit `Tuple[*Ts](…)` regression (respelled), `print-keywords-file` and
`file-descriptor-stdout-order` on the `RawFileDescriptor` rename (followed),
`external-call-write-stdout` on the `write(c_int, …)` signature conflict
(respelled), and `loop-completion` on the `for … else` regression (now an
`output-diff` row), and the torn tenth was the runner reading `cases.tsv`
while it was being edited. One row was added (`reserved-word-binding-name`).

The three `assets/` sweeps ran against the same build. `--extensions`
passes: the pin still rejects all 71 extension fixtures (one by
segfaulting). The ordinary `_ok` sweep runs 1082 fixtures: the pin rejects
nine — the five `hasher-protocol` and one `layout-alignment` rows carried
from the previous re-pin, `template_method_binder_construction.mojo` joining
`hasher-protocol` (the pin's `Hasher` no longer requires `__init__`, R1125),
`tuple_reverse_concat.mojo` as the first `upstream-regression` row, and
`external_call_write_stdout.mojo`, since respelled — and Mojito's output
differs on 20, three of them new to the ledger: the window's own t-string
change (`tstring_lazy.mojo`, R1130) and two Mojito divergences the previous
pin shared but no sweep had ledgered, a late-initialized local's destruction
order (`try_raise_edge_drop_order.mojo`, R1129) and the move initializer of
a temporary handed to an owning collector
(`variadic_collector_forwarded_and_borrowed.mojo`, R1131). `--errors` passes
over 602 fixtures with no verdict changed; ten first complaints were
reworded by the re-pin and refreshed, four of them moving to the new
`handler-argument` burn-down family because the pin now rejects
`consume_elements[handler]()` and `deinit_with[…]()` for their spelling
before it reaches the defect each fixture pins (R1124), one to `skip` for the
segfault above, and `pliron_raise_iter_stop_unhandled.mojo` keeping `skip`
with a new reason the pin states and Mojito lacks: `main()` may raise only
`Error` (R1128).

Every probe in `conformance/probes/` ran; the README records the result.
The default Rust gate (`cargo build`, Clippy, the manifest checker) ran in
the same state; the full suite is the nightly gate's.

## Historical Audit — `26cfe94f40` (2026-09-21)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`26cfe94f400b71afd2cccf439fde95488910c48d`](https://github.com/modular/modular/commit/26cfe94f400b71afd2cccf439fde95488910c48d), whose lockfiles pin `Mojo 1.2.0.dev2026092105` |
| Previous upstream audit boundary | [`a79fbdf59f224d7a2242f2d1c29cf55d93489a91`](https://github.com/modular/modular/commit/a79fbdf59f224d7a2242f2d1c29cf55d93489a91), `Mojo 1.1.0.dev2026082605` |
| Mojito baseline audited | `2d27884` (working tree at re-pin, 2026-09-21) |
| Source delta | [Upstream comparison `a79fbdf59f2…26cfe94f40`](https://github.com/modular/modular/compare/a79fbdf59f224d7a2242f2d1c29cf55d93489a91...26cfe94f400b71afd2cccf439fde95488910c48d) |

This window crosses the 1.1.0 release (2026-09-17), so its evidence lives in
two documents instead of one. The released notes
([`Mojo/docs/site/releases/v1.1.0.md`](https://github.com/modular/modular/blob/26cfe94f400b71afd2cccf439fde95488910c48d/Mojo/docs/site/releases/v1.1.0.md))
carry everything from the previous pin up to the release, and the nightly
changelog was reset at the cutover
([`Mojo/docs/site/nightly-changelog.md`](https://github.com/modular/modular/blob/26cfe94f400b71afd2cccf439fde95488910c48d/Mojo/docs/site/nightly-changelog.md)),
so it carries only the four days after it. Upstream also moved the tree in this
window: `mojo/` is now `Mojo/`, and `mojo/docs/` split into `Mojo/docs/site/`
and a repo-level `docs/`. Paths named in the historical sections below are the
old ones. A local pinned worktree lives at `~/src/mojo/repos/modular-26cfe94f`
and the differential Pixi environment at `~/src/mojo/envs/mojo-2026092105`.

The window is unusually light on language change inside Mojito's subset, and
heavy on vocabulary that finally expired. Two removals reach the subset
directly: an implicit variable declaration is now an error rather than a
warning, and a walrus only *updates* a name already in scope. Three new
spellings are additive and unimplemented — `where <cond> else "<message>"`,
a `not <Trait>` conformance opt-out, and `@inline(value)` with the prelude
`InlineLevel` — and one is experimental, the `__match` / `case` pattern
matching introduced after the release. `alias` stopped being a reserved word,
which closes the burn-down family of that name. The library movement is
ordinary breadth (`hash_bytes`, `Span` initialization helpers, `fill_with=`
constructors, `deinit()`), with one narrowing that matters for view work:
`StringSpan` is immutable-only, and `MutStringSpan`/`MutStringSlice` are gone.

**Close-out record (2026-09-21).** The differential conformance run passes
517/517 `conformance/cases.tsv` cases against the exact audited build:
`mojo --version` reports `Mojo 1.2.0.dev2026092105 (e9569894)` from the
`~/src/mojo/envs/mojo-2026092105` Pixi environment (pinning the conda nightly
that `26cfe94f400b71afd2cccf439fde95488910c48d`'s lockfiles pin); the Mojito
side is commit `2d27884` plus this uncommitted pass. The first run of the suite
reported four failures, all of them the window's own drift: `walrus` and
`implicit-function-scope`/`late-initialization` because upstream turned an
implicit declaration into an error, and `hashable-user-struct` /
`dict-hasher-forwarding` because it changed `Hasher.update`. Three rows moved
(`mojo-only` → `reject` twice, `run` → `mojito-only` once) and four fixtures
were respelled.

The three `assets/` sweeps ran against the same build. `--extensions` passes:
the pin still rejects all 68 extension fixtures. `--errors` passes over 417
fixtures after the ledger refresh — 381 agree, 32 are deliberate strictness,
3 are divergences, 1 is not comparable — with two verdicts and two diagnostic
texts changed by the re-pin. The ordinary `_ok` sweep runs 596 fixtures: the
pin rejects six and Mojito's output differs on 18. Five of those six were the
hasher change and one the `Layout` alignment parameter; three were respelled
to a spelling both compilers take (`value.__hash__(hasher)` for a call,
`_update_with_simd` for a scalar leaf), and the remaining three are
`conformance/assets-mojo-rejects.tsv` rows with roadmap tasks. The
eighteenth output divergence was a real Mojito bug the re-pin exposed — the
affix tests compared a found position against a raw `start` — and is fixed, so
the ledger's seventeen rows are unchanged.

The full Rust gate ran in the same state (`scripts/check`).


### Changeset — sections 0 and 2 closed; 1 and 3 refiled, 4 and 5 carried forward

The order below is the recommended implementation order. Compatibility aliases
may be retained deliberately only while upstream itself keeps the deprecated
form.

#### 0. A walrus updates, and never introduces, a binding

Status 2026-09-21: DONE — `(n := 1)` on a name that is not in scope is
`AssignToUndeclared`, the same defect Mojito already reported for a var-less
`n = 1`; the pin reports "use of unknown declaration 'n'". `assets/type_error/
var_less_introduction.mojo` stops being a `subset` row and agrees with the pin,
and `conformance/fixtures/walrus_expressions.mojo` and
`assets/runtime_error/walrus.mojo` declare their target first.

Upstream made implicit variable declaration a hard error and restricted the
walrus to updating an existing variable. Mojito already required `var` for a
bare assignment, so only the walrus path introduced names.

#### 1. `where <condition> else "<message>"` and `not <Trait>`

Two additive spellings for constraints Mojito already has:

- A `where` clause's message is now written `where <cond> else "<message>"`,
  the preferred alternative to `where (<cond>, "<message>")`, which upstream
  will deprecate over time. Mojito parses the tuple form only, and reports
  `Unexpected token Else: Expected ':' before the function body`.
- A struct opts out of a trait with `not <Trait>` in its conformance list,
  preferred over `<Trait> where False`, and the opt-out carries the same
  `else "<message>"` spelling. Mojito parses `Movable where False` only, and
  reports `Unexpected token Not: Expected a trait name in the conformance
  list`.

Both are surface spellings over machinery Mojito has, so each is a parser and
diagnostic change plus the message plumbing, not a semantic one.

#### 2. `@inline(value)` and the `InlineLevel` prelude struct

`@inline(.always)`, `.nodebug`, `.never`, and `.automatic` select a function's
inline level, and the value may be any comptime expression, so one definition
can inline per instantiation. Two decorators that disagree (`@always_inline`
with `@no_inline`) are now an error rather than one silently winning, and
Mojito rejects that pair too. Mojito records `@always_inline`, `@no_inline`, and an
`@inline(value)` whose value is a spelled `InlineLevel` member in MIR, and
rejects any other compile-time value as unsupported (R940, R941).

#### 3. Experimental `__match` / `case` pattern matching

Introduced after the release for early testing, with literals, or-patterns,
guards, `var`/`ref`/`as` bindings, tuple and struct patterns, and `EnumLike`
types such as `Optional`. Exhaustiveness is not checked yet, and the spelling
stays `__match` while it is experimental. Mojito keeps `match` as an ordinary
identifier and has no pattern matching; this is the window's one large feature
and wants its own plan.

#### 4. Align in-subset library surfaces

- `StringSpan` provides immutable byte access only: `MutStringSpan` and
  `MutStringSlice` are removed, and so is `StringSpan`'s `mut` parameter.
  Mojito's bundled `StringSpan` still carries the mutability parameter.
- Hashing a byte sequence is `hash_bytes(ImmSpan[Byte])`; the pointer-and-
  length `hash()` overload is deprecated, and `hash()` keeps its `Hashable`
  meaning.
- `TypeList`/`ParameterList` `any_satisfies()`/`all_satisfies()` are now
  `any()`/`all()`.
- `List` and `Array[T, N]` gain a `fill_with=` constructor, `List.extend()`
  and `List.resize()` grow geometrically, and `Counter` accepts any iterable.
- `deinit()` is a free function for any `Deinitable`; `Span` gains
  `unsafe_deinit_elements()`, `unsafe_init_with()`, `unsafe_init_copy_from()`,
  `unsafe_init_move_from()`, and `unsafe_assume_init()`.
- `CStringSlice` is renamed `CStringSpan` (the old name stays as an alias) and
  `as_c_string_slice()` is `as_c_string_span()`; `ptr()` replaces
  `unsafe_ptr()` on always-valid holders.
- The `simd` module moved from `std.builtin` to `std.simd`. Mojito's `SIMD` is
  a compiler builtin with no module home, so `from std.simd import SIMD` fails
  to load; the prelude path is unaffected.

#### 5. Vocabulary that expired in this window

- `alias` is an ordinary identifier again — `var alias: Int = 1` compiles at
  the pin, which Mojito already accepted. The `alias-keyword` burn-down family
  in `conformance/assets-mojo-errors.tsv` is what this closes.
- `@parameter if` and `@parameter for` are removed (Mojito never parsed them),
  along with the legacy `fn`, `alias`, and `__comptime_assert` keywords,
  `.mojopkg` loading, and the pre-`unsafe_` raw memory spellings. None has a
  Mojito surface.
- `TString` no longer carries its format string as a parameter, which is
  visible in the pin's own diagnostics (`'TString'`, not
  `'TString[StringSpan("a")]'`), and an origin in a conversion diagnostic now
  prints as `origin_of(rhs.origin)` rather than `rhs.origin.mut`.

Sections 1 and 3 were filed at the next re-pin as R1115/R1114 and the pattern-matching plan (now R1132–R1143); section 4's surfaces that still have no Mojito spelling are listed under the `cfd79ca736` changeset.

## Historical Audit — `a79fbdf59f2` (2026-08-26)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`a79fbdf59f224d7a2242f2d1c29cf55d93489a91`](https://github.com/modular/modular/commit/a79fbdf59f224d7a2242f2d1c29cf55d93489a91), whose lockfiles pin `Mojo 1.1.0.dev2026082605` |
| Previous upstream audit boundary | [`ae386d1b20434e126aea8a32a2b625ed1343eaf5`](https://github.com/modular/modular/commit/ae386d1b20434e126aea8a32a2b625ed1343eaf5), `Mojo 1.1.0.dev2026080805` |
| Mojito baseline audited | `c0399a6` (working tree at re-pin, 2026-08-26) |
| Source delta | [Upstream comparison `ae386d1b204…a79fbdf59f2`](https://github.com/modular/modular/compare/ae386d1b20434e126aea8a32a2b625ed1343eaf5...a79fbdf59f224d7a2242f2d1c29cf55d93489a91) |

The evidence for this window is the accumulated post-v1.0 nightly changelog at
the pinned hash
([`nightly-changelog.md`](https://github.com/modular/modular/blob/a79fbdf59f224d7a2242f2d1c29cf55d93489a91/mojo/docs/nightly-changelog.md));
a local pinned worktree lives at `~/src/mojo/repos/modular-a79fbdf5` and the
differential Pixi environment at `~/src/mojo/envs/mojo-2026082605`. Note the
window's own churn: `Array` concatenation was introduced as `__add__` and
renamed to `concat` before the pin, so only the pinned surface counts.

This window completes the removal of the v1.0-cycle deprecated spellings —
several compatibility bridges Mojito deliberately retained now expire under the
match-or-subset rule — makes the `read` argument convention a hard error, and
adds two genuine language features: contextually inferred leading-dot member
references, and trailing `where` clauses on `thin` function types with a new
directional rule for binding constrained functions. Library movement inside the
proof subset is modest (`List` element bound loosened to `AnyType`, small
`Array`/`String` API growth); most remaining entries are outside the declared
subset and are recorded, not implemented.

**Close-out record (2026-08-26).** The full differential conformance run
passes 199/199 `conformance/cases.tsv` cases against the exact audited build:
`mojo --version` reports `Mojo 1.1.0.dev2026082605 (dd957314)` from the
`~/src/mojo/envs/mojo-2026082605` Pixi environment (pinning the conda nightly
that `a79fbdf59f224d7a2242f2d1c29cf55d93489a91`'s lockfiles pin); the Mojito
side is commit `c0399a6` plus this uncommitted pass. The full Rust gate is
green in the same state (`scripts/check`: 3371/3371 workspace tests, Clippy
with warnings denied, format and diff checks). All four changeset sections
completed in one pass; sixteen new fixtures joined `cases.tsv` (five as
documented one-sided rows) and the `SIMDSize`/`TypeList.size` probes were
promoted to rejection claims. One head behavior was first misread as
a regression: the head rejects its own `Tuple.consume_elements` docstring
example because the dependent handler element is opaque under the pack's
`Movable` bound (`len` finds no `Sized`); Mojito now rejects it too
(`tuple-consume-elements` is a `reject` row).

**Divergence burn-down (2026-09-08).** The three open probes (discarded-result
destruction, print-argument drop order, the `@__parameter` capture model) and
three divergences found while probing (`deinit self` field teardown timing,
struct fields destroying in declaration order, `Movable`-only `var`
parameters being linear) are fixed and pinned as `assets/ok`/`type_error`/`conformance`
fixtures; `pointer-provenance`, `projected-pointer-subscript`, and
`indexer-normalization` (respelled `-> __mlir_type.index`) run on both;
`advanced-origins`, `raising-explicit-destroy`, and `tuple-consume-elements`
are shared rejections; `std.memory` is a package and `unsafe_alloc` imports
only from `std.memory.alloc`. `subtree-origin-cast` (cited bridge) and
`reference-valued-aggregate` (extension with a roadmap removal task) remain
the only `mojito-only` rows; the residues are listed in the roadmap's
standing bullet.

**Divergence burn-down, second pass (2026-09-08).** The three residues are
closed on both backends: a `deinit self` body destroys each direct field of
the receiver at that field's own last use (`deinit-body-field-last-use`),
the move checker walks `try` regions with the precise raise-point rule
(`use-after-move-in-try-handler`/`-else`/`-after-try`, `double-move-in-try`,
`deinit-receiver-raising-in-try` reject; `move-after-last-raise-in-try`
runs), and the `Tuple.consume_elements` handler texts, `_ = element^`
abandonment, the `@explicit_destroy` abandonment/double-destroy texts, and
the `@__parameter` capture-list parse text match upstream verbatim. One
upstream bug is recorded instead of matched: a `deinit self` field read only
inside a loop body is destroyed at the destructor's entry and the loop reads
the destroyed value (`deinit-body-field-loop-read`, `output-diff`).

**Assets sweep (2026-09-12).** The ordinary `assets/` `_ok` folders were run
through the pinned build for the first time: 501 fixtures, 381 accepted, 120
rejected, and — comparing stdout on what both compilers ran — 19 that produce
different text. `scripts/sweep-assets-mojo` reproduces it in about a minute
and gates the result against
[`conformance/assets-mojo-rejects.tsv`](../conformance/assets-mojo-rejects.tsv);
`--extensions` asserts the inverse over `assets/extensions/`, the mechanical
re-probe `AGENTS.md` invariant 1 asks for. The mechanical families are closed
(`alias` as a binding name — still a reserved word at the pin; `Self.X` for a
struct parameter; upstream's import lines for `size_of`, `DivModable`, `Set`,
`IsTriviallyCopyable`, and `Optional`; a `Deinitable` pack bound; parameter
bindings in a `comptime` alias body; a `main` for three module-scope
snippets), leaving 102, each on a row in that file. Thirteen fixtures joined
`conformance/cases.tsv` as `run` rows; the fifteen `Origin._subtree` fixtures
moved to `assets/extensions/`, since the pin parses that spelling but rejects
every use of it.

**Error-folder sweep (2026-09-12).** The other five `assets/` folders were
oracled for the first time, and needed a different rule: both compilers reject
an error fixture, so `scripts/sweep-assets-mojo --errors` compares the *verdict*
the pin reaches — reject, compile-and-trap, run, or time out — and never the two
compilers' wording, which for most fixtures differs by design and which Mojito
reports without a source location outside the parser. All 318 fixtures carry a
row in
[`conformance/assets-mojo-errors.tsv`](../conformance/assets-mojo-errors.tsv)
holding that verdict, the pin's own first complaint (re-checked each run, so a
re-pin's rewording or an earlier complaint surfaces), and a family. 260 agree.
25 are `subset`: the pin accepts them and Mojito is deliberately stricter about
interior references, unsafe memory, and division by zero (`docs/non-goals.md`).
26 are `divergence` and 7 are still masked by a spelling the fixture did not set
out to test; both are roadmap entries. Fourteen fixtures were respelled to close
the mechanical families — `Self.Ts` for pack parameters, a `Deinitable` pack
bound, `std.sys` for `size_of`, `MutUntrackedOrigin` for `unsafe_dangling`, and
a `main` for the last four module-scope snippets, which the pin rejects outright.
The sweep also falsified two fixture comments: `var_less_introduction` claimed
to match upstream, which then only deprecated the form (the `26cfe94f40` pin
rejects it), and
`nominal_string_justify_fillchar` attributed its one-byte assertion to upstream,
which has none.

### Changeset — all four sections closed

Compatibility aliases were retained deliberately only while upstream itself
kept the deprecated form; every bridge listed in section 0 expired upstream
inside that window.

#### 0. Remove expired compatibility spellings and the `read` convention

Status 2026-08-26: DONE — `read` rejects at every convention position with
upstream's migration diagnostic (MIR text emits/accepts only `imm`;
`ArgConvention::Imm` internally); `SIMDSize`/`TypeList.size` reject; the
origin vocabulary is unified on the surviving set with targeted diagnostics
for removed spellings; `MaybeUninit` renamed with the head's triviality-gated
conformance header; `@__parameter` accepted (`@parameter` stays a warn-era
bridge; the capture model matches since 2026-09-08 — implicit per-binding
mutable capture, explicit capture list rejected —
`parameter-closure-capture-model`).

Upstream made the `read` argument convention a hard error and completed the
removal of the v1.0-cycle deprecated APIs. Mojito's corresponding bridges must
flip to rejection in the same pass, with contextual diagnostics naming the
surviving spelling:

- `read` → `imm` in argument conventions and closure capture lists
  (`src/parser.rs` convention words). MIR text is Mojito-owned: emit and accept
  only `imm`, and rename the internal `ArgConvention::Read` variant to `Imm`.
- `SIMDSize` (checker/comptime alias arms) and `TypeList.size` → rejection;
  `SIMDLength`/`length` are already the canonical spellings. Upstream also
  removed `SIMD.size` and `Array.size`, which Mojito never exposed.
- Origin aliases: upstream removed `ImmutOrigin`, `ImmutUnsafeAnyOrigin`,
  `StaticConstantOrigin`, `ExternalOrigin`, `MutExternalOrigin`,
  `ImmutUntrackedOrigin`, and `ImmutExternalOrigin`. Mojito's `ref[...]`
  resolver already speaks the surviving vocabulary, but the Pointer
  type-argument resolver and the `std.origin` export table still accept and
  export the removed `Immut*`/`StaticConstantOrigin` spellings while lacking
  surviving `ImmOrigin`/`ImmUnsafeAnyOrigin`. Unify both resolvers, the type
  display, and the export table on exactly the surviving set.
- `UnsafeMaybeUninit` → `MaybeUninit` (struct, compiler-private references,
  and the checker's triviality-gated conformance table). Verify at the pinned
  head whether the old name retains a deprecated alias; mirror its state.
- The `@parameter` decorator on parametric closures is renamed `@__parameter`.
  Accept the new spelling where the checker consumes the decorator; probe the
  old spelling's fate at the head and mirror it. (Probed 2026-09-08: it
  warns-and-runs, so the bridge stays; the capture model is aligned.)

#### 1. Constrain function types with trailing `where` clauses

Status 2026-08-26: DONE on inline `def[...]` bounds (clauses lower onto decl
constraints, alpha-renamed identity, directional binding, call-site
evaluation); binder-less clauses and the comptime alias spelling are
recorded mojo-only rows.

A `thin` function type can now carry trailing `where` clauses constraining the
parameters it declares, and binding a constrained function to a function type
that declares no matching `where` clause is an error (the unconstrained-into-
constrained direction stays allowed and free). The clause binds to the
innermost function type; a declaration-level `where` following a function-type
result requires the result parenthesized upstream. Mojito already parses and
checks parametric function types (`def[w: Int](Int) thin -> None`) end-to-end,
and explicit specializations of callable parameters already evaluate decl
constraints, so this lands as: `where` clauses on `Type::Func` lowered onto the
anonymous callable's parameter declarations, plus a directional
constraint-subset rule (with binder alpha-renaming) in the callable-bound
acceptance check. The `comptime Kernel = def[...] ... where (...)` alias
spelling stays blocked by the pre-existing function-type comptime-alias gap and
is recorded as a divergence, not implemented here.

#### 2. Contextually inferred member references

Status 2026-08-26: DONE for the first slice (static-method calls with postfix
chains in expected-type positions, via the `$contextual` sentinel resolved by
the checker and substituted in HIR), and bare value members (R484); parametric
statics, non-struct and generic expected types are recorded gaps.

A leading-dot form such as `.red` or `.hsb_to_rgb(120, 100, 50)` resolves
against the expected type of the expression; without a contextual type it is an
error. Upstream's surface covers bare `comptime` value members, static methods,
parametric static methods, parentheses, attribute chains, and typed collection
literals. Mojito's first slice: leading-dot **static method calls** (including
postfix chains) in every position that already flows an expected type —
annotated bindings and assignments, call arguments, return positions, and
typed collection-literal elements. A bare `.red` value member reads the
struct's `comptime` value member, as `Color.red` does; parametric statics and
generic expected types are recorded as subset gaps rather than
half-implemented.

#### 3. Align in-subset library surfaces

Status 2026-08-26: DONE except recorded gaps — `List[T: AnyType]` with
per-API `Movable` gates; Array lexicographic `Comparable` (Defaultable and
`concat`/`repeat` are mojo-only rows: generic `Self.T()` construction and
dependent result lengths); String `()`/`capacity_bytes`/`reserve_bytes`;
`MaybeUninit.write()`. StringDict `Writable`/`StringSpan` lookup stay
demand-first.

- `List`'s element type is now bounded by `AnyType` instead of `Movable`;
  individual APIs state their own `Movable`/`Copyable` requirements. Mirror the
  pinned head's `List` declaration shape onto the bundled List.
- `Array` grows `Defaultable` (when `T` is), lexicographic `Comparable` (when
  `T` is), consuming `concat` (`Movable`), and consuming `repeat` (`Copyable`).
- `String` stabilizations: `__init__(out self)` (already present),
  `__init__(out self, *, capacity_bytes: Int)`, and
  `reserve_bytes(mut self, new_capacity_bytes: Int, /)` — capacity is
  host-managed in the VM String bridges, so these may be semantic no-ops with
  the correct signatures.
- `Pointer`/`MaybeUninit` `write()` (safe, gated on trivially-deinitable
  pointees) and the `Pointer.unsafe_write(def() -> T)` closure overload —
  implement if the unified-closure argument shape is expressible on bundled
  methods; otherwise record the gap.
- `StringDict` conforms to `Writable` when its value type does, and
  `StringDict.__getitem__` accepts a `StringSpan` — demand-first growth on the
  existing StringDict.

## Historical Audit — `ae386d1b204` (2026-08-08)

| Role | Immutable revision |
|---|---|
| Audited Mojo dev head | [`ae386d1b20434e126aea8a32a2b625ed1343eaf5`](https://github.com/modular/modular/commit/ae386d1b20434e126aea8a32a2b625ed1343eaf5), whose lockfiles pin `Mojo 1.1.0.dev2026080805` |
| Stable Mojito implementation audited | `9118482492edc70b8d3b1d929900f8505ac10a80` from `/home/bpr/src/rust/projects/stable/mojito` |
| Source delta | [Upstream comparison `609afcd073…ae386d1b204`](https://github.com/modular/modular/compare/609afcd0735054872ba028f27531b7abec947ddc...ae386d1b20434e126aea8a32a2b625ed1343eaf5) |

Upstream cut the accumulated nightly record over to the staged v1.0.0 release
notes on August 6, so this audit read the release document and the short
post-cutover changelog together. The pass ran as nine ordered changeset
sections, all complete before the 2026-08-26 re-pin:

- **§0 lifecycle foundation** — canonical `Deinitable`/`__deinit__`, effective
  conditional `Movable`, `IsTrivially*` predicates (hard-renamed by the
  post-pin spot alignment to upstream `22b5036987`), `std.traits`/`std.origin`
  module homes.
- **§1 small gaps** — unified `{...}` rejection, bare `move:`, competing
  `__setitem__` pair, `def(...)` fields/elements gating, captured-Origin
  specialization limits, `var **kwargs`, duplicate/self imports, `range`
  step=0, `where (cond, "msg")`, reserved words; then repeated trailing
  `where` clauses and generic top-level comptime aliases.
- **§2 lambdas** — hidden-def-at-parse lambda expressions (committed
  `dec1918`).
- **§3 Array** — nominal `Array[T, length]` with uncontextualized list
  displays retargeted to Array.
- **§4 pointer/allocation model** — `Pointer` naming, `ptr[]`, `unsafe_*`
  vocabulary, layout-based `alloc`/`Allocation`, linear `std.memory`, and
  `UnsafeMaybeUninit` inline-uninit storage.
- **§5 views and strict bounds** — `Span`/`StringSpan` borrowed views, strict
  contiguous bounds through the `os.abort` trap, keyword slices, grapheme
  iteration.
- **§6 owning containers** — `AnyType` Optional/Variant with `init_with=`,
  `deinit_with` family, displacement `insert`, `OwnedPointer` with
  `into_inner`, owned-iteration bounds tightened to `Movable & Deinitable`.
- **§7 subtree origins** — terminal `origin._subtree` with conservative
  invalidation semantics and the `@implicit` `ref [origin]` conversion channel
  (implicit `List`→`Span`).
- **§8 scalar/SIMD/range/vocabulary** — `SIMDLength` spelling, scalar-range
  checker intercept, `TypeList` marker values, predicate aliases.

**Close-out record (2026-08-15).** The full differential conformance run
passed 176/176 `conformance/cases.tsv` cases against the exact audited build:
`mojo --version` reported `Mojo 1.1.0.dev2026080805 (7ade05af)` from a Pixi
environment pinning the `mojo ==1.1.0.dev2026080805` conda nightly; the Mojito
side was commit `a6bfe27` plus the close-out change. The close-out resolved
all twenty open-question probes (answers live in `cases.tsv` claims and
parity-row notes), re-confirmed the five-item re-probe table, fixed a
discovery-path regression for dependent callable bounds (`F: def(T) -> T`
residual signatures), aligned the origin-alias vocabulary (`ImmStaticOrigin`,
`ImmUntrackedOrigin`, `MutUnsafeAnyOrigin`), and reclassified the July-era
case rows whose behavior the head changed (implicit `def`-scope declaration,
the Dict projected-value refresh, raising explicit-destroy rollback, and
untracked-ref conversions became documented one-sided rows).

## Historical Stable-Baseline Audit — `609afcd0735` (2026-07-25)

The remainder of this section records the evidence used to establish the stable
Mojito baseline. References to “the pinned nightly” below mean this historical
hash, not the rolling dev-branch target.

The focused cases pass against `Mojo 1.0.0b3.dev2026072505`: heterogeneous
pack-bound rejection, homogeneous tuple-valued variadics, private runtime-pack
destruction, non-copyable indexed Tuple-transfer rejection, and
`Tuple.consume_elements` all match. Public `List`, `Set`, `Dict`, `Range`, and
`Tuple` values are nominal self-hosted structs; focused construction and
protocol dispatch plus concrete Range iteration have differential `run`
coverage. Concrete borrowed List iteration also matches: the iterator retains
the live source, so replacing `values[1]` after yielding the first element makes
the next yield observe the replacement.
The `Copyable` iterator-result refinement also matches: a concrete
`__next__ -> ref[o] T` may implement an abstract value-returning `__next__ -> T`,
and an abstract call observes a lifecycle copy of the referent. Mojito rejects
the reverse direction, mismatched referents, and non-`Copyable` elements, and
retains the adaptation explicitly through checked HIR and verified MIR.
The bundled borrowed contract now matches the nightly's shape: `Iterable`
declares the origin- and mutability-parameterized `IteratorType[...]` and
returns `Self.IteratorType[origin_of(self)]`, and the bundled List/Set iterator
borrows its source through a parametric-mut struct origin and yields element
references — `for ref` write-through runs the ordinary protocol with no
List-only desugaring. Remaining subset boundaries: a `ref` loop target over an abstract generic
`Iterable` bound is rejected (the abstract `__next__` contract yields values),
and `keys`/`values`/`items` borrowing views yield read-only references where
upstream's `values()` follows the mapping's mutability.
Mapping iterators now borrow their entries and yield key references; mapping
mutation during iteration is a lazily rejected error, matching Mojo's
documented programmer-error contract with a static/runtime diagnostic.
The interior-origin run/rejection cases also match: overlapping List element
references and direct element writes remain valid, while a structural mutation
or a user-declared interior-return contract makes an older generation stale.
Dictionary lookup likewise defines a fresh `"value"` owned-interior generation:
a later lookup invalidates an earlier value reference and ordinary field
projections below that value without invalidating the separate key-iteration
generation. A retained `ref` subscript argument is also revalidated after later
index arguments have run, so an intervening structural mutation makes the call
reject while a copied argument remains a source-ordered value read. A field
projected from a reference-returning Dict lookup executes that lookup once and
remains a valid direct reference or `mut`/`ref` actual in both compilers. Focused
subscript contracts match receiver, index/bound, then right-hand-side assignment
evaluation order; one-evaluation reference results passed to `mut`, and abstract
trait-bound indexing. Augmented subscript evaluation has two pinned paths. A
value-returning getter orders receiver and raw indices, RHS, getter-specific
argument conversions, `__getitem__`, the operator, setter-specific conversions,
then `__setitem__`; an index mutated by the getter is reloaded from its retained
place before the setter without reevaluating its source expression. A mutable-
reference getter instead establishes the lvalue before the RHS and writes the
result through that handle without calling `__setitem__`. A sole keyword-only
setter value also matches, including its selected `@implicit` conversion of the
computed result. Ordinary index operands may use a selected user
`@implicit` conversion, but a compiler-synthesized slice literal only widens
within the descriptor family and does not invoke an arbitrary user constructor;
the pinned compiler and Mojito reject that attempted wrapping before lowering.
For an augmented assignment on a user-defined value, the pinned compiler calls
the dedicated `__iadd__`/corresponding in-place dunder rather than the ordinary
binary method. Mojito matches this for variable, projected-field, and
nominal-subscript-element targets (both the value-getter and mutable-reference-getter
subscript paths), so `current-inplace-dunders` and `inplace-subscript-dunders` run
in both.
The pinned
nightly currently rejects a competing positional-only/keyword-only
`__setitem__` overload pair that Mojito resolves from the right-hand-side type;
that focused form is recorded as a Mojito extension pending upstream
clarification.

The pointer allocation surface has moved independently of those projection
semantics. This nightly accepts free `alloc[T](...)` and empty `pointer[]`
dereference and rejects the old static `UnsafePointer[T].alloc[_aligned]`
spelling used by Mojito. The manifest therefore keeps a Mojo-only current API
case and Mojito-only legacy/projection cases until the bundled memory API is
migrated.
Mojito also matches the nightly rule that bare `ref` is parametrically mutable:
an unspecialized body cannot write through it without an explicitly mutable
origin. Scope-stable pack cases now match as well: ordinary values shadowing a
runtime pack are not spread, a nested ordinary type parameter is not replaced
by an outer type pack, empty packs remain valid, and leaving a block or loop
restores the outer pack binding.
Nested generic definitions now specialize at their lexical declaration with
scope-qualified identities. Independent empty/nonempty instances, sibling pack
forwarding, captured outer packs, defaults, keywords, and method captures run;
the shared call matcher infers only the target's variadic overflow. Recursive
lifting now follows the complete lexical path at arbitrary depth and preserves
capture forwarding, effects, argument markers, reference returns, and named
results. One exact whole-pack collector may follow the fully supplied fixed
positional prefix and precede a keyword/default tail; it moves as one value and
therefore preserves linear elements. Mojito rejects multiple spreads and an
explicit positional argument after the spread, matching the pinned compiler
instead of treating pack concatenation as a future parity target.

The pinned closure spelling is an explicit capture list after declaration
effects: `{imm x}`, `{mut x}`, `{ref x}`, `{var x}`, move/default variants, and
`{}`. `var` snapshots when the nested declaration executes; reference captures
remain tied to live outer storage without holding a declaration-to-call loan, so
an `imm` capture sees intervening outer updates. Mojito retains the removed
`unified {...}` position only as a documented acceptance divergence. Callable
probes also confirm `function[origin_of(place)]` specialization and nominal
`def[...] (ref[origin] T) -> ref[origin] T` contracts: parameter conventions,
reference-result origins, and raising effects survive indirect dispatch. The
checker now retains unqualified, `thin`, `capturing[_]`, and
`capturing[origins]` environments as distinct callable-type facts. A supplied
`@parameter` closure resolves the `OriginSet` contract to concrete read/write
owner effects, which cross indirect/downward calls into loan analysis. Generic
callable bounds (`F: def(T) -> T`) are dependent checked constraints and calls
through `F` execute for monomorphic functions and nominal callable structs;
contracts with their own `def[...]` binders accept alpha-equivalent generic
functions and preserve contract-side invocation defaults. Explicitly qualified
callable-value parameters may default to a selected function, an earlier
callable parameter, or a compile-time conditional of those plans. These defaults
stay symbolic and are reified in declaration order rather than becoming
closure-valued compile-time data. Explicit Origin arguments participate in
direct overload and generic selection; they also compose with explicit ordinary
generic arguments in a function value, and an expected `def(...)` type selects
one specialized overload value. Variadic compile-time type/value packs can
appear before or after Origin parameters; source-layout binding preserves a
named Origin suffix. A scalar-controlled `comptime` branch can specialize around
a retained captured callback, leaving that callback on the residual signature
and rewritten call. `PayloadValue` still has no function or closure variant, so
this is not general callable CTFE. The pinned compiler likewise rejects an
uncontextualized overload value. Mojito additionally accepts an unqualified
stateful downward funarg and materializes a captured non-overloaded nested Origin
specialization; the pinned compiler rejects those forms, so they remain recorded
extensions.
Reference-returning calls now match across the structured `try` executor as well:
the direct and combined direct/method/projected/keyword/raising cases preserve
caller storage and agree with the pinned compiler.

A complete differential run after the earlier unified reference-call slice
reported 89 passing and 13 failing pre-existing `run` cases. The failures spanned closure
fixtures, literal families, lifecycle fixtures, core protocols, context
managers, reference iteration, interpolation, advanced origins, pointer
provenance, and keyword forwarding; one closure invocation trapped the nightly
compiler. The callable slice has since migrated the legacy closure and thin
function-value fixtures and added focused current-nightly cases, so those counts
are historical rather than a current total. The remaining failures need
fixture-versus-compiler triage and must not be read as regressions in pack
identity, Tuple destruction, or interior origins. Until a fresh complete run is
recorded, a passing `scripts/check` establishes the local compiler contract,
while the full differential harness remains intentionally reported as non-green.

## Historical `609afcd0735` Capability Ledger

The following table is preserved from the 2026-07-25 audit. “Current nightly”
inside this historical ledger means `609afcd0735`, not the rolling dev head.

| Area | Current nightly | Mojito consequence |
|---|---|---|
| Interior origins | Collections can bind element references to internal origins that are invalidated by structural mutation or reallocation without borrowing the entire owner forever. | Implemented as explicit checked origin/invalidation facts, grouped MIR generations (including union-valued returns), and forward CFG analysis with distinct normal/raising/return-or-escape channels for nominal collection methods, Variant operations, and user return contracts. Self-hosted collections declare and reuse this checked boundary without native collection inference. |
| Literal initializer inference | Partially specified collection annotations such as `List[_]` or bare `List` can infer element types from a literal initializer. | Implemented contextually before displays lower to the selected nominal collection constructors and methods; no VM-native collection shortcut remains. |
| Origin capability cast | `Origin[mut=False].cast_from[origin]` (and `ImmutableOrigin.cast_from`) downcasts an origin's capability to read-only in reference signatures; upcasts are unsafe and spelled through `MutableOrigin.cast_from` only in unsafe code. | Accept the downcast as the pinned head spells it, `ImmOrigin(o)` (equivalently `Origin[mut=False](o)`), in `ref[...]` result signatures, pinning the yielded capability to `Immutable` independent of the origin parameter's parametric `mut=`; reject the upgrade direction, and reject the removed `Origin[mut=...].cast_from[o]` spelling with a migration diagnostic. |
| Immutable convention | `imm` is the preferred spelling for the argument and closure-capture convention. `read` remains a synonym but is headed for deprecation. | Accept and emit `imm`; retain `read` only as a compatibility spelling. The linked commit `323dfd974e2f6fc83ce82a476d8fa5d51529eadf` documents this transition. |
| Linear-value trait | `ImplicitlyDestructible` was renamed to `ImplicitlyDeletable`; `is_trivially_destructible` likewise became `is_trivially_deletable`. | Reverse Mojito's previous vocabulary migration and update constraints, diagnostics, tests, and bundled sources. |
| String indexing | Current Mojo's String exposes byte/codepoint access through iterator and method APIs; the exact keyword-subscript spelling is not settled stable syntax. `Codepoint` constructs from `UInt32` scalars (`from_u32`, `to_u32`) and prints as its character; grapheme segmentation has no settled stable String API. | Mojito implements the roadmap's explicit keyword-indexed forms `s[byte=i]`/`s[codepoint=i]`/`s[grapheme=i]` over the self-hosted String (positional `s[i]` rejected as ambiguous). `codepoint=` yields a subset `Codepoint`: `Int`-based via `Intable` instead of `to_u32`/`UInt32`, Writable as its character, scalar-ordered; `Codepoint.from_u32(scalar)` constructs directly (Int-based, `None` for negatives/surrogates/beyond U+10FFFF), UTF-8-encoding its text in ordinary library code through runtime `Byte(Int)` conversions. `grapheme=`/`count_graphemes()` are Mojito-explicit spellings implementing a pinned UAX #29 subset (hand-maintained essentials classifier plus arithmetic Hangul; GB11 simplified to "never break after ZWJ"; GB9b Prepend omitted). Keyword subscripts themselves are a general Mojito feature documented in `docs/grammar.md`. |
| String type split | `String` is the standard runtime string; a `StringLiteral` implicitly converts and materializes to `String`, including for un-annotated bindings (`var s = "lit"` is a `String`). String slicing is a supported non-raising API surface. | Mojito matches the binding default: `: String` annotations resolve to the self-hosted nominal struct, a literal converts through the `@implicit` constructor, and an un-annotated `var s = "lit"` binding materializes the nominal String — narrower than Mojo's universal materialization, since aggregate elements, `comptime` bindings, and bare literal expressions stay `StringLiteral`. Nominal slicing is non-raising byte-wise library code with Python-normalized bounds and strides, matching the builtin literal slice; a cut inside a multibyte sequence keeps the raw bytes and renders lossily at the literal read-back. The result APIs live on `StringSpan` with upstream's signatures (`StringSpan` needles, `start`/`end`, the `split` overloads) and `String` forwards; `split`/`splitlines` return eager owned `List[String]` pieces where current Mojo returns views. Overloads differing only in `StringLiteral`-vs-`String` are legal (distinct symbols; a literal selects the exact overload), as upstream. |
| Lazy template strings | Current Mojo's `TString` (std.format.tstring) is origin-parameterized — `TString[origins, //, format_string, *Ts]` holds a borrowed `VariadicPack` of interpolation references, so exclusivity rejects mutating a captured value before the template is used. | Mojito's self-hosted prelude `TString[*Ts: Movable & Writable]` captures typed value snapshots at creation instead (an origin-parameterized reference pack is not yet expressible): copyable interpolations copy in, non-Copyable places snapshot as creation-time formatted strings, and mutating a captured variable afterward prints the snapshot rather than being rejected. Formatting defers to Writable `write_to` in both. `TString[...]` annotations are not spellable in Mojito. |
| Explicit destruction | `@explicit_destroy` no longer opts a type out of implicit deletion. A type narrows or removes `ImplicitlyDeletable` through conditional conformance, commonly `ImplicitlyDeletable where False`. The decorator is optional and only supplies an explanatory diagnostic; using it without a message is an error. | Separate the linearity fact from the diagnostic decorator and derive automatic deletion from conformance. |
| Move initialization | The consuming unified initializer is `__init__(out self, *, deinit move: Self)`; a bare `move:` parameter is rejected with a migration diagnostic. | Use the `deinit` argument convention in current fixtures and documentation while retaining bare `move:` only as an explicit Mojito compatibility spelling. |
| Constraints | Parameter-list `where` clauses were removed. One or more trailing declaration `where` clauses remain, and `(condition, "message")` retains a diagnostic. Type equality now uses `==`/`!=`; `_type_is_eq` was removed. Pack operands such as `Ts.values` work with `conforms_to`. | The removed placement rejects. Repeated trailing clauses, each with its own retained diagnostic tuple, run across functions/methods, structs, trait requirements, and comptime declarations (per-trait conditional-conformance conditions stay single-clause), and generic top-level comptime aliases expand through the checked alias registry; value-bodied aliases and constructor-through-alias calls are the remaining recorded subset gaps. |
| Closures and callables | Closures use a brace capture list after effects, with `imm`, `mut`, `ref`, `var`, moves (`x^`), and optional default conventions; the `unified` keyword was removed. Explicit origin specialization materializes origin-generic function values. Generic `F: def(...)` bounds are callable constraints, while `def(...) thin` / `capturing[origins]` in a parameter list denotes a callable value and its environment contract. Callable parameters may have defaults, anonymous callable contracts may declare their own generic binders, and compile-time control may specialize while a callable remains a residual argument. User structs must explicitly conform to a convention- and origin-bearing `def(...)` closure trait; compatible `__call__` alone is not enough. | Current capture syntax, recursively lifted declaration-time environments, monomorphic and generic-anonymous callable bounds/value parameters, symbolic callable defaults, `OriginSet` inference, explicit capturing-origin sets, residual callable specialization, read/write capture effects, conventions, raising effects, and reference results are checked and execute through indirect dispatch. Explicit Origin arguments participate in overload/generic candidate selection and may be interleaved with packs. `PayloadValue` remains closure-free and arbitrary callable CTFE is not claimed. Legacy `unified {...}`, unqualified stateful downward funargs (call positions only: a capturing closure does not erase its environment into plain `def(...)` storage — fields and collection elements reject it unless the storage declares `capturing[...]`), and captured nested Origin-specialized values are documented Mojito extensions. |
| Reflection | `Reflected.field_type[name]` became `Reflected.field[name]`; the result is a chainable reflected handle whose type is `.T`. `field_at[index]` is the by-index counterpart. | Implemented with current `reflect[T]` syntax, nested handle chaining, named/indexed diagnostics, and rejection of `field_type`. |
| Integer/SIMD model | `Int` is an alias for `Scalar[DType.int]`. SIMD-width inference uses `SIMDLength` (briefly named `SIMDSize`), or `_` for an unbound width. | Int/Scalar identity is implemented. `SIMDLength` is the width-parameter spelling (`SIMDSize` a deprecated, never-emitted compatibility alias) and the CPU-visible surface is semantically complete for the proof subset: runtime scalar-conversion construction (any `Intable` constructs integer scalars), unary negation, `cast[DType.target]()`, mask `select`, reductions, compile-time-mask `shuffle`, and def-level generic widths validated during checked elaboration. Deferred divergences stay pinned in `docs/grammar.md`/`parity.tsv` (`// % **`, mixed-width broadcast, bool casts, two-vector shuffle family, struct-parameter widths); hardware vector lowering is native-backend work. |
| Origins and pointers | Struct fields may not hide `UnsafeAnyOrigin`; use an explicit origin parameter or `UntrackedOrigin`. Implicit widening conversions to unsafe-any origins are deprecated or removed, and pointer optionals preserve concrete origins. | Hidden unsafe-any fields are rejected and there is no implicit unsafe-origin widening. `UnsafePointer(to=place)` infers a concrete place origin with executable owner loans; a place pointer coerces only to a declared origin parameter at aggregate-storage sites. |
| Imports and artifacts | Resolution order is source package, `.mojoc`, source module, then legacy `.mojopkg`. Relative imports require `from`; dotted absolute imports bind every prefix; intra-package implicit visibility is deprecated. Duplicate explicit local bindings and exact self-imports reject. | Source precedence, prefix namespaces, explicit intra-package visibility, duplicate-binding diagnostics, and canonical self-import diagnostics are implemented; provisional exports preserve distinct mutual cycles. `.mojoc`/`.mojopkg` loading remains in Packaging, Artifacts, And Developer Tooling. |
| Keyword variadics | A declaration or function type uses `var **kwargs`; forwarding remains `**kwargs^`, and the standard owning container is `StringDict`. | Homogeneous free, generic, instance, static, bounded-trait, and indirect collectors use owned `StringDict[T]` values; bare declaration-side `**kwargs` rejects, callable identity retains the collector role, and consuming forwarding runs through the shared binder and its specialization, ownership, origin, duplicate, and effect checks. |
| Borrowed iteration | `Iterable` exposes `IteratorType[iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]]`, and `__iter__(ref self)` returns `Self.IteratorType[origin_of(self)]`, allowing yielded references to retain source origin and mutability. `IterableOwned` separately exposes monomorphic `IteratorOwnedType`. A concrete `__next__ -> ref[o] T` may refine an abstract value result `T` when `T: Copyable`; the abstract caller receives a copy. | The bundled owned protocol now uses monomorphic `IteratorOwnedType`. Parameterized associated member declarations/applications are represented, and an abstract `origin_of(self)` argument now resolves concretely (via a symbolic self-origin that erases at runtime), so a conforming struct's `Self.IteratorType[origin_of(self)]` member resolves and conformance succeeds — including when the conformer spells that application directly as its `__iter__(ref self)` return type. Directional `Copyable` `__next__` refinement is checked, retained as an explicit abstract-call adapter, and executes for bounded calls and generic loops. The borrowed `Iterable` proof protocol still retains the legacy monomorphic `Iter` member: migrating it, removing concrete borrow bridges, and deriving source/yield origins generically remain the next borrowed-iteration work. |
| Owned iteration | `for var x in collection^` supports moving non-Copyable elements; collection deletion conformance is conditional on element capabilities. | Consuming collection iteration moves the source and each element, destroys implicitly deletable residual state on early exit, and rejects any abandoning path (early exit, unhandled raising calls, comprehension filters) when linear residual elements would be abandoned, naming their explicit-destroy obligation. The exhausted linear-element iterator is consumed through a `_finish(deinit self)` named destructor selected by the checker — a Mojito-internal bundled convention modeling the linear-types proposal's named destructors (current Mojo has no owned-iteration equivalent to compare against). |
| Tuple ownership | `Tuple` lifecycle conformances are conditional; `reverse`, `concat`, and `consume_elements` have consuming receivers, and `consume_elements` transfers elements, including non-`ImplicitlyCopyable` values, one at a time to a parameterized closure. Tuple indexing and destructuring do not provide an indexed partial-move place. | The public nominal `Tuple[*Ts]` folds lifecycle conformance per element. A consuming call can implicitly copy a fully `ImplicitlyCopyable` tuple; move-only receivers and `concat` operands require `^`. The dependent `def[index: Int](var element: Ts[index])` handler consumes private pack storage left-to-right, while public indexed transfer remains rejected. |

Python/NumPy additions and distributed facilities remain outside Mojito's
declared scope and are not intended. Concurrent facilities are outside this
pass, though the most primitive of them are expected eventually, and GPU
changes are tracked against a stretch goal rather than a permanent exclusion
(`docs/architecture.md`).
