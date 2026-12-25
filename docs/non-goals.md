# Non-Goals And Deliberate Limits

Decisions *not* to act, and why. Nothing here is scheduled work:
[`docs/roadmap.md`](roadmap.md) is the task list and holds only what we
intend to do next. An item lands here when we have considered it and chosen
to leave it alone — because upstream behaves the same way, because the cost
is not justified, or because the capability is kept on purpose.

An item leaves here only when the reason expires: upstream pins a rule,
upstream lands a feature, or the cost calculation changes. Then it becomes a
roadmap checkbox.

## Deferred Options

### Cranelift alternate backend

Not planned: Pliron is Mojito's supported route to LLVM and optimized
binaries. The verified `kgen.func` waist deliberately permits a Cranelift backend, so
this stays an option rather than a plan.

- Build it only if portability, build cost, or upstream risk justifies it.
- It must implement the same acceptance slices over the shared
  target/layout/runtime ABI and the differential corpus.
- It must not fork language semantics or become a required compiler layer.

### The Stage A1 canonical-text bridge (A1 rejected)

Not planned: the Stage A1 shadow core, as built, passed four of its five
falsifiers and failed the fifth, overhead. The record is
[`docs/notes/pliron-a1.md`](notes/pliron-a1.md).

What stays deferred is this bridge, not the direction. A Pliron-based
substrate standing where MLIR stands for Mojo is the project's long-term aim,
and the investigation reopened on 2026-11-09 now that the architecture is
largely Mojo-shaped; see [`docs/pliron-future.md`](pliron-future.md),
"Direction". A rebuilt bridge becomes roadmap work when its first step is
scheduled.

- The failed condition is compile time on the predeclared stress row. Gate
  ×64 compiles 1.62 times as slowly under the shadow, 1.54 to 1.69 at three
  median absolute deviations, against a limit of 1.20.
- `stdlib_heavy` fails too, at 1.45. Gate ×16 straddles the limit at 1.19.
  Peak memory is unchanged on every row.
- Measured 2026-09-30 at `1967fe1d`, Pliron `477e6b0`, LLVM 23.1.0, release
  build, ten alternating pairs, on an Intel Core i7-10875H.
- The cost is the canonical text round trip: 79 to 85% of the added time on
  the failing rows is one print and one parse of the core module.
- The corpus aggregate was not measured, because it could not reverse a
  failing stress row.
- What is rejected is this bridge as built. Representation, locations,
  lifecycle, conversion totality, and default-build isolation all held.
- Optional Pliron-to-LLVM emission stays the supported native backend, and
  the parametric front-end work of the roadmap's `pmir` track does not depend on
  this.
- The bridge is retried when a canonical form needs no print and parse at
  the pin, or the pinned printer and parser are several times faster, and the
  same focused lane then passes. That fix is the first step of the reopened
  investigation.
- The first half holds at Pliron 0.20.0 (2026-12-11). Canonical text is a
  clone into a fresh context and one print (#309), and equality needs no
  text (`operation_hash`). The focused lane, rerun with a hash instead of
  the per-compile round trip, passes: Gate ×64 1.09, `stdlib_heavy` 1.02
  ([`docs/notes/pliron-a1.md`](notes/pliron-a1.md), "Focused lane rerun").
  The bridge's retry condition is met, and the new bridge is the
  `hlcf`-shaped dialect of `docs/pliron-future.md`'s step 2, scheduled in
  the roadmap's `dialect` track (`crates/mojito-dialect`,
  [`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md)).

### Mapping patterns

Not planned while upstream has none: upstream's pattern-matching proposal
(`Mojo/proposals/pattern-matching.md`, §9) specifies mapping patterns and
lists them under *Implementation status* as not yet implemented.

- The pin reads `case {"a": x}` as a dictionary literal in pattern
  position and rejects it: "expression is not a valid match pattern; use
  '==' to compare against its value". Mojito's parser rejects the key with
  the same sentence (`assets/parse_error/match_mapping_pattern.mojo`).
- `{name=p}` stays the contextual struct-field pattern.
- Reopen when the pin accepts `case {"k": v}`.

## Kept On Purpose

### `enum` and `union` follow upstream's enum proposal

Not to be removed: Mojito declares payload-free cases with `enum` and
payload-carrying cases with `union`, as upstream's enum proposal
(`Mojo/proposals/enums.md`, 2026-11-07) splits the declaration (owner's
decisions, 2026-10-25 and 2026-11-15). The pinned Mojo spells the two
declarations `__enum` and `__union`; Mojito spells them without the leading
underscores. Every `enum` and `union` program is rejected at the pin, and
Mojito does not accept `__enum` or `__union`. The proposal's `guard` statement is no extension: upstream
stabilized it as `guard` in `4e3c928b6e`, and Mojito rejects the `__guard`
spelling the pin keeps only as a deprecated one.

- The storage follows the pin's `__enum` (`docs/notes/enums.md`): an enum
  case is the pin's case without a payload, and a union case one with a
  payload, an empty `()` being `Tuple[]`.
- Matching and reflection run on the proposal's `SumType`, `EnumLike`, and
  `UnionLike` traits, which replace the pin's one `EnumLike` protocol. The
  bundled `Optional` and `OptionalReg` are `UnionLike`, and `Bool` and
  `FastMathFlag` are `EnumLike`. A program written against the pin's
  members is rejected.
- Case patterns follow the pin's rule, which keys on the declaration: only a
  `union` declaration's cases always take parentheses, as the pin's
  `__union`'s do. `Optional`'s and any other hand-written conformer's cases
  match as the pin's enum cases (`case .some(x):`, `case .some:`,
  `case .none:`).
- `case .some(x)` over `Optional[Tuple[]]` is rejected ("enum case 'some'
  has no associated value"), where the pin binds `()`. `UnionLike` lists a
  one-value payload as `T`, where the pin's protocol lists `Tuple[T]`, so
  `some`'s `Tuple[]` payload cannot be told from `none`'s. No fixture or
  library function matches it; write `case .some:` and read `opt.value()`.
  Reopen with the move to the pin's one `EnumLike` protocol.
- What the proposal adds beyond the pin: an enum's cases listed on one
  line, its implicit `ImplicitlyCopyable`, and its derived `Equatable`,
  `Comparable`, and `Hashable`; and union case patterns whose several
  subpatterns form one tuple pattern.
- `enum` and `union` are contextual keywords: only `enum Name` or
  `union Name` starting a statement declares one, so each stays an
  ordinary name elsewhere, as at the pin.
- The fixtures live under `assets/extensions/<folder>/{enum,union}_*.mojo`,
  with the hand-written conformers in `enum_like_*.mojo`,
  `union_like_*.mojo`, and `match_*.mojo` there. `Optional`'s case patterns,
  which the pin compiles, are ordinary fixtures.
  Those carried over from the pin's `__enum` were checked against the pin's
  output under that spelling.
- Reopen when upstream settles the keywords: if it keeps the
  double-underscore spellings, accept them beside or instead of these; if
  it adopts `enum` and `union`, promote the fixtures to the ordinary
  folders. Likewise when a pin declares the three traits: the fixtures
  spelling them return to the ordinary folders.

These are the two admitted extensions under the match-or-subset rule
(`AGENTS.md` invariant 1).

### Interior-reference and unsafe-memory strictness exceeds the pin

Not to be relaxed: Mojito tracks interior references — references, pointers,
and views whose origin names a container's owned interior — and traps on
unsafe-memory misuse the pinned Mojo leaves undefined. The 2026-09-12 error-folder sweep, with its 2026-09-13
divergence triage, measured the gap at 33 fixtures the pin compiles and runs
while Mojito rejects or traps; the 2026-09-21 re-pin left 32, upstream having
made a var-less introduction an error of its own
(`conformance/assets-mojo-errors.tsv`, family `subset`); R196's landing
left 31. R1082 withdrew two more: a `ref` binding names an origin, as
upstream's does, and borrows nothing exclusively, so an access to its owner
beside it is no longer rejected. R1623 withdrew one more: `Int`'s `%` by
zero is `SIMD.__mod__`, which yields `0`. R1624 withdrew one more: an
integer literal's `//` by zero is `IntLiteral.__floordiv__`'s
`#pop<int_literal_bin>`, which yields `0`. R387 withdrew one more: a
compile-time `print` runs, its output the elaboration's. R1160 withdrew seven
more: a pointer or view whose origin names a whole place keeps it alive and
borrows nothing exclusively, as upstream's does, so only the end of that
place's value beside it (a move, a destruction) is rejected. Invariant 1
permits it: Mojito may reject valid Mojo.

- Four `ownership_error` fixtures report `invalidated interior reference` where
  the pin tracks nothing and runs. `assets/ownership_error/reference_row_iteration_invalidated_by_row_append.mojo`
  is the one to cite: the pin runs it to completion printing dangling addresses,
  so the strictness is catching real undefined behavior rather than rejecting a
  sound program.
- Seven `runtime_error` fixtures trap on use-after-free, double-free, and reads of
  uninitialized `MaybeUninit` storage; the pin runs each one to exit 0.
- `external_call_unknown_callee.mojo` names Mojito's own mechanism, the libc
  allowlist, which has no upstream counterpart to agree with.
- `mapping_key_ref_write.mojo` and `set_element_ref_write.mojo` reject a write
  through a `for ref` key or set element. The pin accepts it and then answers
  membership from a stale hash index (`set-ref-write-gap`).
- `pointer_to_place_offset_traps.mojo` traps at offset 1 of a pointer to a
  single local, which the pin reads from the neighboring stack slot.
- `span_implicit_return_escape.mojo` rejects returning a frame-local `List` as a
  `Span`; the pin returns a dangling view.
- `typelist_index_out_of_range.mojo` bounds-checks a `TypeList` index. The pin
  has no check and yields the malformed type `Int, Bool[2]`, failing only at a
  later use.

The fixtures in the same sweep where Mojito's rejection is *not* deliberate are
the opposite case and stay on `docs/roadmap.md` as `divergence` rows.

### Divergences retained across re-pins

The behavioral-divergences track in `docs/roadmap.md` (`divergences`) burns divergences to
zero. These three are exempt and are re-probed at every nightly re-pin rather
than fixed.

- `deinit-body-field-loop-read` (`output-diff`): the pinned Mojo destroys a
  `deinit self` field that is read only inside a loop body at the
  destructor's entry and then reads the destroyed value. That is an upstream
  bug Mojito does not reproduce.
- `defined-shift-overflow` (`mojito-only`): Mojito masks a shift amount to
  the word (`& 63`), so `UInt(1) << UInt(70)` has an answer. The pin's
  over-wide shift is poison, which it cannot even fold. Mojito's result is a
  deliberate contract in [`docs/native-abi.md`](native-abi.md) that both
  backends keep, and any defined value is a valid refinement of poison.
- `defined-float-to-int-edges` (`output-diff`): `Int(f)` saturates out of
  range and converts a NaN to zero, the same `docs/native-abi.md` contract.
  The pin's conversion is poison there, so it folds those branches to
  arbitrary values.

### Rust runtime services that stay in Rust

The `mojo-shape` track of `docs/roadmap.md` lists the Mojito stdlib shortcuts to port back to pure
Mojo. These three are not on it: upstream draws the same boundary, so a Mojo
implementation would be the wrong shape, not a better one.

- `mjrt_abort` (`os.abort`'s report and trap, through `external_call`)
- allocation
- traps

The VM's own integer formatting (`ExactNum`'s `Display`,
`crates/mojito-vm/src/runtime.rs`) stays Rust too, for a different reason:
every program-visible text path, sized `SIMD` lanes included, formats
integers through `SIMD.write_to`'s stdlib `_write_int`, and what is left is
not program output. Its callers are runtime diagnostics, which upstream's
C++ compiler writes.

## Not To Be Fixed

### Addressing every `read` operand in lowering

Upstream's IR generation passes a concrete register-passable `read`
argument by value, under its `imm` convention; only a memory-only one, or
one whose type is still a parameter, goes by address (`imm_mem`) until
`LowerArgConventions` loads it. Mojito does the same (R677, plus
`lower-arg-conventions` over `mojito_ir::call_bindings::loaded_call_operands`), so it does not address an `Int` or
`Bool` `read` operand for a later pass to load (R2252).

- The pin's compile-time interpreter runs the unlowered instance, and it
  shows the split: `assets/ok/read_argument_convention_at_compile_time.mojo`
  prints `3 5` at compile time, where addressing the concrete operand
  would print `5 5`.
- Reopen only if a pin dump shows its IR generation emitting `imm_mem` for
  a concrete register-passable `read`.

### An unused argument's default runs with the pipeline off

With `MOJITO_PRE_ELABORATION=0`, a call that omits an argument its callee
never reads still evaluates the default, so
`assets/ok/unused_argument_instances.mojo` prints `side` (R2166). The pin
does the same at `-O0`, because it runs `RemoveUnusedParams` only at `-O2`
and above (`docs/pre-elaboration-optimization-plan.md` §What Mojo does).
The `pre_elaboration::*` differential checks only the pipeline-on run of
that fixture (`PIPELINE_DECIDES` in `tests/corpus_test.rs`).

- Reopen only if the pin starts running `RemoveUnusedParams` at every
  level, so that a fresh `mojo run -O0` of the fixture stops printing
  `side`.

### Direct `ref` struct fields are rejected, as at the pin

Withdrawn 2026-11-27 (owner's decision): `var f: ref[o] T` is rejected at
parse with the pin's "'ref' patterns are only valid on the left side of an
assignment" (`assets/parse_error/ref_struct_field.mojo`). Reference storage
is spelled `Pointer[T, origin]`, as upstream spells it. The extension, kept
since 2026-09-09, ran a second representation of stored references beside
`Pointer` through the checker, the IR, ownership analysis, and both backends.

- The bundled iterators that held a `ref` source (`_ListIter`,
  `_ListReversedIter`, `_OptionalIter`, `_ArrayIter`, `_TakeDictEntryIter`)
  hold a `Pointer` built by `Pointer(to=self)`, as upstream's `_ArrayIter`
  does.
- The extension's 117 fixtures and the tests built on them were deleted.
  The `pointer_field_*` fixtures in the ordinary folders cover the `Pointer`
  spelling.
- Nothing declares a `ref` field, and no machinery for one remains:
  closure capture storage holds each by-reference capture as a `!lit.ref`
  value field, as upstream's `ClosureEmitter` does.
- Reopen when upstream accepts a `ref` field.

### Rare origin-binder shapes stay rejected

The pin accepts each shape below, and Mojito rejects it with a checker
error (owner's triage, 2026-11-27). Completing the call record of
`docs/call-application-plan.md` drew each one in as a prerequisite, and
supporting them cost more than the programs they admit. Each shape has a
spelling that runs, given beside it.

- A function value with a `_` hole over a type or value binder:
  `comptime f = first[_, 6]`, then `f[1](2)`, is "cannot infer type
  parameter 'n'". An origin hole whose binder has an infer-only `mut=`
  sibling is "not a compile-time constant here". Spell the binders at the
  call. A local alias with an origin hole runs, through an indirect call
  where the pin calls directly (formerly R2641, R2642).
- An origin binder with a default (`[o: ImmOrigin = ImmAnyOrigin]`) is
  refused at its declaration as unsupported (formerly R2648). The pin's
  `std.ffi._null`, whose `origin` defaults to `MutUntrackedOrigin`, is not
  bundled for it.
- A static method does not bind its struct's origin binders from its
  arguments: `V.mk(Pointer(to=y))` is "no overload matches". Spell
  `V[origin_of(y)].mk(…)` (formerly R2649).
- An initializer's default does not solve its struct's origin binders, so
  `def __init__(out self, s: StringSpan[Self.o] = StaticString("init"))` is
  a type mismatch at its declaration (formerly R2661).
- A compile-time parameter of a view type does not bind its origin or
  `mut=` binders through a spelled `mut=` slot, as in `c: Span[mut=m, Int,
  o]` or a bare struct's auto-parameterized `mut`. Nor does it bind them
  through the argument's conversion: `g["abc"]()` over `g[c:
  StringSpan]()` is a type mismatch. Pass the view itself, `g[StringSpan(
  "abc")]()` (formerly R2662, R2663).
- A compile-time expression reading an origin's `mut=` binder (`comptime
  for i in range(Int(m) + 1)` over `o: Origin[mut=m]`) is "parameter
  constant names parameter `m` … that no enclosing declaration binds"
  (formerly R2664). The library's implicit `mut=` binders, which R2666
  found unresolved with the pre-elaboration pipeline off, were an
  elaborator gap instead (an undecided binder is now erased) and leave
  this shape as it was.
- A result that is itself an associated application over an argument's
  place, where no call binds the member's arguments before it resolves,
  is unsupported at its declaration (`check_member_view_return`, R2653):
  a concrete base's member over a parameter's origin (`-> List[Int].
  IteratorType[origin_of(xs)]`, which resolves at the declaration), a
  method's member over a non-receiver argument's origin (`-> C.
  IteratorType[origin_of(other)]`), and a method's member of an abstract
  base over a receiver field's origin (`-> Self.C.IteratorType[origin_of(
  self.items)]`). Only a top-level result is judged. Declare a free
  function generic over the base instead, `def f[C: Iterable](ref xs: C)
  -> C.IteratorType[origin_of(xs)]` or `def view[C: Iterable](ref h:
  Holder[C]) -> C.IteratorType[origin_of(h.items)]`
  (`assets/type_error/assoc_result_*.mojo`). The concrete base's route is
  a struct-slot contract: the member's origin binder at a top-level origin
  slot of its `ParameterizedMember` template, recorded as an ordinary
  `ViewReturnSlot::Struct`. The methods' route is the member contract on
  the method path (`method_calls/call_contract.rs`).
- An associated member read through an abstract base (`Self` or a bound
  parameter) whose infer-only parameter no origin argument governs
  (`comptime M[K: AnyType, //, U: AnyType]: AnyType` applied as
  `T.M[Int]`) is unsupported at the application: an application carries
  the member's whole list, and the only infer-only parameters it derives
  are the origins' `mut=` binders (R2672). No trait requirement in the
  library or the corpus declares one. Spell the base as a concrete struct,
  whose member application binds every parameter from its bracket
  (`member_application`).
- A raw `!kgen.scalar<bool>` binder declared in source as an origin's
  mutability, the spelling of a bare `ref` argument's implicit pair
  (``def r[m: __mlir_type.`!kgen.scalar<bool>`, o: __mlir_type[`!lit.origin<`,
  m, `>`], //](ref[o] x: Int)``), is "unsupported feature". A
  `Mutability::Param` names its binder without the binder's type, and only
  the implicit `x_is_mut` is known to be raw
  (`ast::is_ref_mutability_binder`, R2812). Spell `ref x`, or `[m: Bool,
  //, o: Origin[mut=m]](ref[o] x: Int)`.
- An origin binder that only a `**kwargs` element names (`def total[o:
  ImmOrigin](var **kw: Pointer[Int, o])`) is not solved from the keywords
  the call collects, which is a type mismatch for the keyword. Declare the
  argument, `def total[o: ImmOrigin](a: Pointer[Int, o])`, and pass it by
  name.
- Reopen a shape when a library or user program the corpus needs
  spells it, and only then. Its fix must not reach any other shape.

### A subscript or conversion collecting `**kwargs` is rejected

The pin runs both shapes below, and Mojito rejects each with a checker
error (2026-12-23).

- `s[1, a=2]` over `def __getitem__(self, i: Int, var **kw: Int)`, or a
  `__setitem__` like it: a subscript's checked contract names no keyword its
  accessor leaves to no parameter. Spell `s.__getitem__(1, a=2)`.
- An `@implicit` initializer declaring `**kwargs` beside its one argument.
  Leave the collector to a second initializer.
- No corpus fixture or bundled library function spells either.
- Reopen when one does.

### A projection below `._subtree` is rejected

`origin_of(self)._subtree._subtree` and
`origin_of(self)._subtree._get_owned_interior["x"]` are rejected as "'_subtree'
is a terminal origin projection", where the pin accepts and runs both
(`assets/type_error/subtree_double_projection_rejected.mojo`,
`subtree_projection_below_rejected.mojo`).

- A subtree origin already designates its base and every descendant, so a
  projection below it names no smaller set of places Mojito tracks.
- No corpus fixture or bundled library function spells one.
- Spell `origin_of(self)._subtree`, which runs and covers the same places.

### Native SIMD: signed-zero min/max is unspecified

Float `reduce_min` / `reduce_max` fold through `llvm.minnum` / `llvm.maxnum`,
which is the VM's `f64::min` / `max`, and neither side specifies the result
of `min(-0.0, +0.0)`.

- Fixtures avoid mixed-sign zeros in min/max reductions.
- Revisit only if upstream pins a rule.

### Memoizing an infix operator's dunder selection per operand types

The checker resolves `a < b` through the same overloaded method selection as
an explicit `a.__lt__(b)`, and both cost the same.

- Measured 2026-11-08 on a release build: 40 sites of either take 3.2 ms of
  `check_program.bodies`, about 0.015 ms per site more than a plain function
  call, so a memo would save under 1 ms on `simd_compare_all_dtypes.mojo`.
- A memo keyed on operand types would need invalidation across scopes and
  conversions for no measurable gain (R1575).
- Reopen if an operator site's `check_program.bodies` cost exceeds twice a
  plain call's on a release build.

### Short-circuiting a `comptime for` iterator's per-step applications

The elaborator steps a `comptime for` iterator by running the library stubs
`paramfor_has_next`, `paramfor_next_iter`, and `paramfor_next_value` on the
VM for each element, about 3N+2 applications per loop instance, as
upstream's `processComptimeForOp` runs them through its interpreter. No
built-in rule folds `range` or any other iterator around them.

- Measured 2026-11-10 on a debug build over ten loops of 111 elements: the
  stubs' VM calls took 25 ms, their argument and instance bookkeeping about
  10 ms, and each stub instance's fragment about 1 ms once, of a 1.65 s run
  whose bulk is the package-body lowering a hello-world program pays as
  well (R897).
- The VM call's own setup (`VmBackend::call_concrete` at the time) is under 4 µs of a call's 88 µs;
  the rest is the VM interpreting the stub bodies.
- Reopen if a release profile shows the stub applications above a tenth of
  a range-loop program's elaboration.

### Gathering the dialect lowering's ops into module order

The lowering through the dialects converts the module the concrete
pipeline's passes leave in place, so its ops, blocks, and what each op owns
lie where the elaborator and the passes wrote them. Nothing gathers them
first, as upstream gathers nothing before its lowering to LLVM.

- Measured 2026-12-18 on `trait_defaults` ×16, release build: the
  conversions and verification take about 650 ms over that module and 555
  over a copy in a fresh context. Of the difference, the ops' slots are
  about 27 ms, the blocks' 12, the context the elaborator grew 19, and
  the ops' operand, result, and use vectors about 40 (R3329).
- Every gather costs more than it saves: the fresh copy takes 380 ms and a
  copy in the same context 153. Taking the arena's freed slots first, so
  new ops go to its end, saves nothing.
- The scatter is written by `lower-arg-conventions` and `automatic-inline`
  rewriting in place, as MLIR's `malloc`ed ops scatter under the same
  passes (`docs/notes/dialect-lowering.md`, "What R3329 measured").
- Reopen if a Pliron release offers a gather cheaper than the time it
  saves, or keeps an op's operands and results inline as MLIR does, or if
  the difference grows past a fifth of that lowering's time again.

### `Pointer(to=<temporary>)` is unsupported

`View(Pointer(to=make_list()), 0)` reports `Pointer(to=...) requires a place
expression`.

- A temporary bound to an explicit `ref[Self.o]` constructor parameter covers
  the same fixture point
  (`assets/ok/pointer_field_ctor_temporary_explicit_init.mojo`).

### A pointee destroy of compiler-private storage is refused

`unsafe_deinit_pointee()` of a pointer to `Variant` or tuple storage, a value
whose type has no `__deinit__` but whose destroy runs code, names no
destructor (`lower-lit` makes it the call of `Deinitable.__deinit__`'s
witness), and an instance that cannot expand it by type is refused.

- No program spells such a pointee: the storage types are the private fields
  of `Variant` and `Tuple`, and every struct with droppable fields has a
  `__deinit__`, synthesized where it declares none.
- A pointer to the `Variant` or `Tuple` itself destroys it through that
  struct's `__deinit__` (`(p + i).unsafe_deinit_pointee()` over a
  `List[Variant[Int, String]]`'s elements).

### An untracked origin cast frees its source

Casting a tracked pointer to an untracked origin at its source's last use
(`s.unsafe_ptr().unsafe_origin_cast[ImmUntrackedOrigin]()`) frees the source
before the pointer is read.

- Upstream does the same, so this is parity, not a defect.

### An owned pack outlives a literal-index element read

`print(a[0])` as the last use of `var *a: *Ts` prints the element and then
destroys the pack. The pinned Mojo destroys the whole pack first and then
prints the element it read out of it.

- The pin's order reads a destroyed value: an element holding a `String`
  prints that string after the element's `__deinit__` ran and its field was
  freed (2026-10-02). It is an upstream defect, not a rule to copy.
- The same happens at the pin for `a[1]` and for an element handed to a read
  parameter (`show(a[0])`).
- A `comptime for` over the pack, a homogeneous `var *a: T` collector, and a
  read `*a: *Ts` pack consume the element first on both sides, which is the
  order Mojito keeps everywhere.
- A reference bound to an element (`ref r = a[0]`, then `print("before")`,
  then `print(r)`) names the pack's own origin, as at the pin, so `a` ends
  at the subscript on both sides and its elements die before `before`
  prints. Reading `r` then reads a destroyed element: the native backend
  prints it, as the pin does, and the VM traps on the read (R2197,
  2026-12-03).
- Probe:
  `conformance/probes/owned_pack_literal_index_destroyed_before_use.mojo`.
- Revisit when a re-pin prints the element first, and promote the probe to
  `assets/ok/` then.

### A store over an element stales an iterator taken from it

`var it = ys[0].codepoints()`, then `ys[0] = String("zz")`, then a loop over
`it` is rejected with "use of invalidated interior reference
'origin_of(ys["element"]).subtree'". The pinned Mojo compiles it and prints
the replaced element's codepoints.

- The pin's program reads bytes the store destroyed: with a heap-sized string
  as the element it prints the freed string (2026-10-02). It is an upstream
  defect, not a rule to copy.
- The pin stales a view only when its return origin names an interior below
  the element. `codepoints()` returns `origin_of(self)`, which names the
  element itself, and a store over the element does not stale that at the
  pin.
- Mojito lends such a view the whole subtree below the element, so a store
  over the element stales it. A view that names an interior
  (`ys[0].rstrip()`) lends exactly `ys["element"]["bytes"]`, as at the pin.
- The same shape over a local (`var it = s.codepoints()`, then
  `s = String("zz")`) runs on both sides: the view names the local itself,
  whose loan excludes nothing.
- Growing the list under the iterator is rejected on both sides.
- Probe: `conformance/probes/list_element_iterator_after_store.mojo`.
- Revisit when a re-pin rejects the store, and move the probe to
  `assets/ownership_error/` then.

### A nested callable contract's binders are not told from its enclosing contract's

Every anonymous callable contract declares its binders under its own
owner, `$callable:<declaration>:<parameter>` (a nested contract's owner
extends its enclosing contract's), and canonicalizes them to `$contract`
slots for alpha-equivalence. A nested contract's binders therefore keep an
identity distinct from the enclosing contract's; what remains unsupported is
the shape itself, which the pin rejects.

- The pinned Mojo rejects every shape that reaches it (2026-09-26): a runtime
  `f: def[U: Writable](U, T) -> None` fails with "value cannot be converted
  from type value '$0' to an instance of '$0'", and the compile-time
  `f: def[U: Writable](U, T) -> None` parameter with "missing required
  argument: 'move'".
- Revisit when the pin accepts a nested generic contract that names an
  enclosing binder.

### MIR text artifacts (format 1) are not read

`mojito exec` and `mojito opt` refuse an artifact in MIR text, which
`emit-mir` wrote before it wrote the dialects' module (R3285), and name the
way to upgrade it. R3286 deleted the reader.

- An artifact is a compiled program, and its source compiles again.
- The reader held 291 minor versions of upgrades to a form nothing writes,
  and was one of the last users of the import from MIR.
- To upgrade one, run `mojito opt FILE` of a build from 2026-12-22 to
  2026-12-23, which reads both formats and prints the module.
- Reopen if someone holds format 1 artifacts whose source is lost.

### A package struct parameter whose type has no spelling is not auto-parameterized

Auto-parameterization spells each implicit binder's type from a package
struct's checked parameter (`auto_parameterize/parameters.rs`'s
`type_spelling`). A few checked types have no source spelling there,
among them an open struct application holding an origin argument, a raw
`OriginSet` attribute, a residual expression other than a binder, an
associated type applied to arguments, and a callable bound with a
collector, a reference parameter or result, or a capture set. A bare or `_`-holed annotation
naming such a struct keeps its spelling, and the check rejects it ("cannot
infer type parameter ... from the arguments").

- No bundled library struct declares such a parameter (2026-12-04):
  `_MapIterator`'s `Function: def(var InnerIteratorType.Element) ->
  OutputType` is plain and spells.
- Spelling that runs: bind that parameter in the annotation, declaring
  its binder on the function yourself.
- Revisit when a library struct declares such a parameter.

### A raising implicit conversion or iteration does not join a `try`'s unification

Inside a `try` with an `except`, a raise site with no conversion seam (an
implicit conversion through a raising `@implicit` initializer, or a raising
iteration) must raise the type the body unifies to. Mojito rejects one
whose type differs ("raising operation produces 'AErr', but this context
propagates 'Error'"), where upstream's `finalizeErrorSlots` converts it at
its raise like any other site.

- The same sites already take no conversion at function level, so the
  rule is one rule in both contexts.
- No corpus fixture or bundled library function spells such a site
  (2026-12-06).
- Spelling that runs: construct explicitly (`take(C(-2))` instead of
  `take(-2)`), which is a call whose error converts in its error region,
  or move the raising iteration into its own `try`.
- Revisit when a library function spells one.

### A function-local `comptime` of a list-valued `__mlir_attr` is rejected

A function-local `comptime ptrs = __mlir_attr[`#kgen.param.expr<variadic_ptr_map, `,
L, `, 0: index>: `, _MLIR.KGENParamListType[__mlir_type.`!kgen.type`]]` over a
pack's list (`Ts.values`, or a local `comptime L` bound to it or to a
compile-time call over it) is rejected with "type mismatch for the
attribute ...: expected a value, found ParamList[Type]", where the pin
runs it. A function-local attribute binding takes a value, and a
parameter list is none.

- No corpus fixture or bundled library body spells one (2026-12-13): the
  bundled `VariadicPack` spells its `variadic_ptr_map` as a struct member.
- Spelling that runs: a struct `comptime` member, as
  `assets/ok/builtin_rebind_param_list.mojo`'s `P._pointers`.
- Revisit when a library body spells one.

### A `ref` clause naming an argument that is no `ref` is rejected

`def total(a: List[Int], ref [a] b: List[Int])` is rejected with "a 'ref'
argument's origin naming an argument that is not itself a 'ref' (an
implicit origin); name an origin parameter both share instead". Upstream
gives the by-address argument `a` an implicit origin
(`#lit.implicit.origin.ref`) and types `b` as `!lit.ref` over it. Mojito
types a declaration's `ref` arguments as `!lit.ref<T, o>` but has no
implicit origin for a by-address one to name.

- No corpus fixture or bundled library function spells one (2026-12-14).
- Spelling that runs: make the named argument a `ref` too (`ref a:
  List[Int], ref [origin_of(a)] b: List[Int]`), or bind an origin
  parameter both arguments name.
- R3168 lifts it, typing by-address arguments over `Origin::Implicit`.

### `pop.global_constant`'s `alignment` attribute is rejected

``__mlir_op.`pop.global_constant`[value=v, alignment=…]()`` is rejected
with "the 'alignment' attribute of 'pop.global_constant' is not
supported; omit it". Upstream's op takes an optional `alignment`
(`POPOps.td`), which raises the global's alignment above its type's.

- No corpus fixture or bundled library function spells one (2026-12-16):
  upstream's `global_constant` omits it.
- Spelling that runs: omit `alignment`; the global takes its type's
  alignment.
- Revisit when a library body spells one.

### A raising callee called with no raise edge is not spliced before elaboration

`inline-parametric` keeps a call of an always-inline raising generator
that passes no raise edge (R3348).
Upstream's `kgen.call` always passes its error argument, so its
`InlineParametric` never meets such a call. The lowering omits the edge
only where the call's contract cannot raise, at `E = Never`.

- No program splices one: a census of every `assets/ok` and
  `assets/ownership_ok` fixture and every `inline-parametric` golden found
  every such call kept (2026-12-19).
- Spelling that runs: none is needed. The call stays and runs, as
  `assets/ok/trait_default_typed_raises_parameter.mojo` and a
  `raises Never` caller of an `@always_inline` `raises E` callee at
  `E = Never` show.
- Reopen when a fixture's pre-elaboration call of an always-inline raising
  generator has no edge and an instance error type a caller's error slot
  could hold, or when calls at `E = Never` keep their edge as upstream's
  `kgen.call` keeps its error argument.

### A callee read with removed arguments is not spliced as its reduced generator before elaboration

The dialects' `inline-parametric` keeps a call of a callee whose body
records removed arguments (`Unported::RemovedArguments`), where it could
admit the callee's reduced generator, the body without those arguments
(R3261). Upstream's `RemoveUnusedParams` rewrites every direct call to
name the `_REMOVED_ARG` clone first, so its `InlineParametric` never reads
a callee with removals through its own name.

- No program splices one: the R3261 probe read 197 package callees with
  removed arguments, such as `TypeList.__len__`,
  `ParameterList.__len__`, and `Tuple.__len__$ov$SelfRead`, over every
  `assets/ok` and `assets/ownership_ok` fixture, and every call of one
  was kept (2026-12-19).
- Spelling that runs: none is needed. The call stays and runs.
- Reopen when a probe finds a call whose callee's reduced generator would be
  spliced.

### A `for` over a parameter bounded only by its own `__iter__` is rejected

`for _ in a` over `a: T` with `T: Walkable`, a trait declaring `__iter__`
and an associated iterator type without refining `Iterable`, is rejected
with "type mismatch for for-loop iterable: expected a type conforming to
Iterable, found T". The pin accepts it, calling the bound's `__iter__` and
its iterator's `__next__` as it would a struct's
(`Checker::iteration_protocol`, `crates/mojito-checker/src/checker/iteration.rs`).

- No corpus fixture or bundled library function spells one (2026-12-20):
  a generic `for` bounds its iterable by `Iterable`.
- Spelling that runs: call the protocol, `var it = a.__iter__()` and a
  `while True` around `it.__next__()` in a `try` whose `except` leaves the
  loop (`tests/dialect_passes/inline-parametric/bound_iteration_own_origin.mojo`).
- Reopen when a fixture or library body iterates such a bound.

### A membership test over a parameter bounded by `__contains__` is rejected

`x in t` over `t: T` with `T: Holds`, a trait declaring `__contains__`, is
rejected with "operator 'in' is not defined for Int and T". The pin
accepts it, calling the bound's `__contains__` as it would a struct's.

- No corpus fixture or bundled library function spells one (2026-12-21):
  a membership test's container is a concrete struct.
- Spelling that runs: call the requirement, `t.__contains__(x)`, which the
  check resolves through the bound.
- Reopen when a fixture or library body tests membership in such a bound.

### `f.__call__(x)` on a `def(...)` bound is rejected

`f.__call__(x)` over `f: F` with `F: def(Int) -> Int` is rejected with
"type 'F' has no method '__call__'". The pin accepts it, calling the
bound's one requirement as `f(x)` does.

- No corpus fixture or bundled library function spells one (2026-12-21).
- Spelling that runs: `f(x)`.
- Reopen when a fixture or library body spells the requirement's name.

### The native backend does not check a plain `p[]` of a freed pointer

`p[]` with no offset reads its pointee through a pointer the native code
never looks up in the allocation registry, so a use after free there is
undefined natively, as at the pin, which checks no access at all (R2896).
The VM checks every access and traps. The native check covers only an
address a `pop.offset` computes (`guard-pointer-offsets`).

- Checking the reference `p[]` makes tripled the checks in a program and
  ran the `benchmarks/native` program `alloc_pointer` 7 times slower and
  `collections_many` 4 times slower (2026-12-25), for a check upstream
  does not make.
- `assets/runtime_error/allocation_use_after_dealloc.mojo` is therefore one
  of the heavy sweep's `UNDEFINED_RUNS`: it compiles natively and is not run.
- An address a region carries out (a loop argument, an `if` result) or a
  function returns is not followed either.
- An opt-in `--sanitize address` build, as the pin has, is R3633.
- Reopen when a registry lookup costs little enough to run at every access.
