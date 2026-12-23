# Mojito Textual MIR Format, Version 1.291

This document is the normative specification of Mojito's textual verified-MIR
artifact, artifact format 1. Since R3285 an artifact is written in format 2,
the dialects' module (`docs/artifact-format.md`): nothing writes a format 1
artifact, and its minor stays 1.291. `exec` and `opt` still read one
(`dialect::artifact::read_artifact`), and `mojito opt FILE` upgrades it. The
text below stays the normative description of what they read, and of the
MIR text the package format's bodies spell. The Rust data model in
`crates/mojito-mir/src/mir.rs` and
`crates/mojito-mir/src/mir/ir.rs` remains the in-memory authority; this format
is its stable inspection and interchange boundary. `docs/vm-instruction-set.md`
explains execution semantics, while this document defines syntax and
serialized data.

Version 1.291 is implemented end to end for inspection and loading: canonical
in-memory disassembly, full-grammar assembly parsing, and artifact-loading
verification (`mir::text::load_artifact`, which reports canonical-verifier
findings at artifact source spans). Lossless print → parse → print round trips
are enforced byte-for-byte over the drop-elaborated MIR of every executable
corpus fixture's own bodies by the `roundtrip::*` group of
`tests/corpus_test.rs`, and
`mojito exec [FILE]` loads a verified artifact, elaborates it to concrete MIR
from `main` and module initialization, and runs it on the register VM
(`artifact::run_artifact`). The artifact itself stays drop-elaborated MIR,
which may be generic; it is always elaborated before it runs.

## Compatibility

Every artifact begins with exactly:

```text
mojito-mir 1.291
```

The writer (`disassemble`, which no longer writes an artifact) emits 1.291.
The reader accepts 1.0 through 1.291; *Schema 1.0*
below says how a 1.0 artifact is read, and *Binder identity* under *Types*
how a binder without an identity is.

The two unsigned decimal components are major and minor versions. A consumer
must reject an unknown major version. Within major version 1, a newer minor may
add fields only to an `optional { ... }` record or add named capabilities to the
header. Unknown optional fields and capabilities may be skipped; unknown
required fields, types, instructions, terminators, or enum tags are errors. A
semantic or executable addition therefore requires consumer support and cannot
be hidden in optional metadata. Removing or changing existing syntax requires a
new major version.

Minor version 1 respells one value family — compile-time parameter
expressions — and is therefore not an optional addition: a 1.0 consumer
rejects a 1.1 artifact at the header, which is the intended failure, and a 1.1
consumer reads both. Every other spelling, the concrete `ct_*` values
included, is byte-identical between the two.

Minor version 2 gives every binder record — a `param` type and a
`type_param`/`value_param` declaration — the `owner` and `slot` fields that
carry its declaration's identity, the same fields a `param_decl_ref` already
carries. A 1.1 consumer rejects them as unknown required fields, which is the
intended failure; a 1.2 consumer reads 1.1 by giving each binder an identity
per spelling (*Binder identity* under *Types*).

Minor version 3 carries that identity on the two instruction operands that
still named a binder by spelling. `type.construct` gains `owner` and `slot`
beside `param`, and a `param_arg` gains `binder`: `absent`, or the
`present(binder { owner, slot, name })` of the enclosing declaration's type
binder the argument forwards (`hash[Self.H](key)`). A 1.2 consumer rejects both as
unknown fields, which is the intended failure. A 1.3 consumer reads an older
`type.construct` by its destination register's type (*Binder identity* under
*Types*), and an older `param_arg` as forwarding no recorded binder.

Minor version 4 carries that identity on the operands of a `where` clause and
on a callable default's parameter. The `param` field of `conforms`,
`conforms_pack`, `pack_predicate`, and `pack_contains`, and the operand of
`operand_param`, `operand_pack_length`, and `default_parameter`, is a
`binder { owner, slot, name }` record where it was a bare symbol. A 1.3
consumer rejects the record, which is the intended failure. A 1.4 consumer
reads an older bare symbol as the binder of that spelling in the parameter
list declaring the clause, or as an unbound reference when that list declares
none (*Binder identity* under *Types*).

Minor version 5 carries that identity on a deferred slot. The operand of
`ct_deferred` is a `binder { owner, slot, name }` record where it was a bare
symbol, and an elaborator marker, which an older artifact spelled as a
deferred slot, is `ct_marker`. A 1.4 consumer rejects both, which is the
intended failure. A 1.5 consumer reads an older bare symbol as an unbound
reference of that spelling, or as the marker the symbol spells (`$local`,
`$type`, `$tuple-origin:<id>:<imm|mut|param>`). Schema 1.185 withdrew the
markers, so a consumer since rejects both `ct_marker` and those spellings.

Minor version 6 carries that identity on a pack query. The `pack` field of
`param_pack_query` is a `binder { owner, slot, name }` record where it was a
bare symbol. A 1.5 consumer rejects the record, which is the intended
failure. A 1.6 consumer reads an older bare symbol as an unbound reference of
that spelling. Schema 1.166 replaced the record with the pack operand.

Minor version 7 carries the expression a value argument denotes. A
`param_arg` gains `expr`: `absent`, or the parameter expression over the
enclosing declaration's value binders that the argument was built from
(`successor[n, 1 + n]()` records `1 + n`). Its `value` register is unchanged.
A 1.6 consumer rejects the field, which is the intended failure. A 1.7
consumer reads an older `param_arg` as recording no expression.

Minor version 8 carries the spelled receiver of a static call. A `call` gains
`receiver`: `absent`, or the type the call's receiver spells on a generic
struct, in the caller's binder scope (`Pair[Self.U].count()` records
`Pair[U]`). No runtime argument of such a call need carry the struct's
parameters, so the elaborator binds them from this type; a resolved call in
concrete MIR records `absent`. A 1.7 consumer rejects the field, which is the
intended failure. A 1.8 consumer reads an older `call` as recording no
receiver.

Minor version 9 carries a struct member's `where` clauses
(`availability` on a declaration), each struct's conformance rows
(`conformances`), and the declared traits (`traits`). An older artifact reads
as carrying none.

Minor version 42 adds each struct's declared conformances (`declared`, the
same `conformance` records, in declaration order) and records each declared
trait as `trait { name: symbol, refines: [symbol...] }`, its parents in
declaration order, where `traits` held bare names; a struct's
`conformances` hold only its lifecycle rows. An older artifact's struct
reads as declaring nothing, and its trait as refining nothing.

Minor version 44 adds each trait's own requirements, defaulted or not, in
declaration order, one per overload:
`trait { name: symbol, refines: [symbol...], requirements: [requirement {
name: symbol, arity: int }...] }`, `arity` counting the spelled parameters
the receiver aside. A lookup of `Trait.method` reads a trait's overload set
from them. An older artifact's trait reads as requiring nothing.

Minor version 45 drops a `param_arg`'s `binder`: a type argument is
compile-time data on the call, carried by its instantiated arguments, and
its slot holds neither a register nor the binder it forwards. A 1.45
consumer reads an older `param_arg`'s `binder` and ignores it.

Minor version 46 carries a struct's parameterized associated types
(`parameterized_associated_types` on a `struct` record, after
`associated_types`): a list of `parameterized_associated_type { name:
symbol, params: [param...], type: type }`, sorted by name. `params` lists
the member's parameters in application order, each `type_param(binder)`,
`value_param(binder)` (by spelling, `value_param(symbol)`, before 1.240),
or `origin_param(int)` keyed as `type` names it; since 1.240 the list is
the member's whole one, its infer-only `mut=` binders included. The elaborator answers `C.IteratorType[origin_of(xs)]` from
them once `C` is bound to an instance, and elaborated MIR carries an empty
list. An older artifact reads as carrying none.

Minor version 47 adds a loan's `setup` flag, after `shared`. A setup loan
holds a by-value call operand's reference-producing lvalue (an accessor or
a `ref`-returning call) until its call's setup reads it: it keeps its owner
live and carries its interior generation, excludes no access and no other
loan, and every read through its reference reads its owner. An older
artifact's loans read as not setup loans.

Minor version 48 gives each trait requirement its signature, after
`arity`: `dispatch`, the `__trait_dispatch.*` symbol a call through a bound
selects it by, then `param_names`, `param_types` (`Self` spelled `Self`),
`param_conventions`, and `variadic_index`, as a `decl` record spells them.
Ownership analysis passes a call through a bound its arguments by these
conventions, as it does a concrete call by its callee's declaration. An
older artifact's requirement reads with an empty `dispatch` and no
parameters, so such a call passes its arguments by address.

Minor version 10 adds the signature origin `sig_carried(type)`: the source of
a transfer effect whose body stores a value of a type over its binders. It
stands for every origin that type names once the binders are bound. A 1.9
consumer rejects the spelling, which is the intended failure.

Minor version 11 adds the instruction `type.name`: the unqualified spelling
of a type that names a compile-time parameter, which only a template holds.
The elaborator replaces it with a string `const` spelled from the
substituted type, so elaborated MIR holds none. A 1.10 consumer rejects the
instruction, which is the intended failure.

Minor version 12 carries a struct's unparameterized associated types
(`associated_types` on a `struct` record): a list of
`associated_type { name, type }`, sorted by name, each type over the
struct's own binders. The elaborator solves `C.Element` from them once `C`
is bound to an instance, and elaborated MIR carries an empty list. An
older artifact reads as carrying none.

Minor version 13 carries the compile-time arguments the checker solved for a
call of a generic `def`: a `call` gains `instantiated_args`, a list of type
arguments in declaration order and in the caller's binder scope
(`bytes[Int]()` records `[Int]`). A type parameter no runtime parameter or
result spells is bound from here by the elaborator; a resolved call in
concrete MIR records an empty list. An older artifact reads as carrying none.

Minor version 15 adds the `comptime_branch` terminator: a `comptime if` a
generic body keeps, whose condition is a constraint over the body's binders
rather than a register. A 1.14 consumer rejects it at the terminator, which
is the intended failure; every other spelling is unchanged, and the reader
still accepts every earlier minor.

Minor version 17 carries a whole pack spread into a callee's collector: a
`call` gains `spread`, `absent` or `present(N)`, the position in `args` of
the argument that is the caller's collector (`show(*args)`), a
`VariadicPack` over a pack still a parameter, which only a template holds.
The elaborator replaces the argument with the bound pack's element places,
so elaborated MIR records `absent`. An older artifact reads as recording no
spread.

Minor version 18 lets a SIMD instruction's lane slots stay symbolic: the
`dtype` and `width` fields of `simd.make`, `simd.cast`, and `simd.bits` (now
`simd.bitcast`) take
`ct_expr(...)`, the parameter expression a generator names (`Scalar[dt](x)`
in a `DType`-keyed `def`), exactly as the `simd` type record's slots do. The
elaborator closes them per instance, so elaborated MIR holds known slots. A
1.17 consumer rejects the spelling, which is the intended failure.

Minor version 19 carries the arguments of a type parameter's construction
through its bound's initializer: `type.construct` gains `kwargs` and
`kwarg_places`, spelled and aligned as a `call`'s, which `T(copy=x)` fills
with the `Copyable` initializer's borrowed source and `T()` leaves empty.
The elaborator replaces the instruction with the bound type's construction,
so elaborated MIR holds none. An older artifact reads as constructing with
no argument.

Minor version 20 adds the constant `param(param-expr)`: a compile-time query
read as a runtime value (`Ts.length`, `len(Ts)`, `Ts.contains[X]()`,
`Ts.all_conforms_to[T]()` of a `def`'s own pack), upstream's
`kgen.param.constant` with a symbolic attribute. The elaborator folds it to
an `int` or `bool` per instance, so elaborated MIR holds none. A 1.19
consumer rejects the spelling, which is the intended failure.

Minor version 21 lets `type.construct` build an element of a type pack
(`Ts[i]()`, `Self.Ts[i]()`): it gains `element`, `absent` for a type
parameter's own construction, or the `present(param_arg { … })` whose
`value` register a reader may inspect and whose `expr` is the index the
elaborator evaluates, a literal one included. `param` then names the pack.
The elaborator replaces it with the selected element's default
construction, so elaborated MIR holds none. A 1.20 consumer rejects the
field as unknown, which is the intended failure; an older artifact reads as
constructing the parameter itself.

Minor version 22 carries a method's own solved compile-time arguments: a
`call.method` gains `instantiated_args`, as a `call` did in version 13, in
declaration order and in the caller's binder scope (`s.name[Int]()` records
`[Int]`). The elaborator binds the method's own binders from them, and a
resolved call in concrete MIR records an empty list. An older artifact reads
as carrying none.

Minor version 23 adds the instruction `value.rebind { dest, value }`:
`rebind[Dest](x)` read as a value in a generator, `dest` typed `Dest` and
`value` typed the operand's own type, as upstream's `kgen.rebind`. The
elaborator asserts the two types equal per instance, after deciding its
`comptime_branch`es, and erases the instruction, so elaborated MIR holds
none and a mismatch fails the instance. A 1.22 consumer rejects the
instruction as unknown. A rebound place carries its own step from minor
version 37.

Minor version 24 carries a whole pack spread into a method's collector: a
`call.method` gains `spread`, as a `call` did in version 17, the position in
`args` of the caller's collector (`Sink().take(*args)`). The elaborator
replaces it with the bound pack's element places, so elaborated MIR records
`absent`. An older artifact reads as recording no spread.

Minor version 27 adds the constant `value(ct-value)`, a closed vector- or
struct-typed parameter value read as a runtime value (`Self.key` of an
`AHasher[key: U256]` instance, `Self.e` of a `Tagged[e: Extent]` one): the
elaborator folds a binder read to it, the VM materializes it, and native
lowering builds the vector or the fieldwise struct. It adds the parameter
expression `param_field { base, name, type }`, a field of a struct-typed
parameter value that is still a parameter (`Self.e.rows`), which folds once
its base is constant. A 1.26 consumer rejects both spellings, which is the
intended failure.

Minor version 29 adds the parameter expressions `param_list_tabulate {
count, element }` and `param_list_concat { lists }`, the lists a
`TypeList.reverse()` and a `TypeList._concat[...]()` over packs still open
compute, and admits one as the sole argument of a struct type that spreads
it (`Tuple[*TypeList._concat[Self.Ts.values, OtherTs.values]()]`, the result
type of `Tuple.concat`). The elaborator closes it to the instance's element
types. A 1.28 consumer rejects both spellings, which is the intended failure.

Minor version 32 adds `enclosing` to a function declaration: `absent`, or
the `present(symbol)` lowered name of the function or method a nested `def`
or lambda is declared in. The nested body may name that declaration's
binders, and its enclosing declaration's in turn, without capturing them;
the elaborator instantiates it under the enclosing instance's bindings, and
concrete MIR records `absent`. A 1.31 consumer rejects the field, which is
the intended failure. A 1.32 consumer reads an older declaration as nested in
nothing.

Minor version 33 adds the instruction `type.construct_expr { dest, type }`:
the construction of the type a compile-time parameter expression denotes,
through the `Defaultable` initializer the checker proved of it (`FT()` and
`types[i]()` over `reflect[T].field_types()`). Only a template holds one;
the elaborator writes the closed type's default construction, so elaborated
MIR has none. A 1.32 consumer rejects the instruction, which is the
intended failure.

Minor version 35 adds `region_binders` to a function declaration: the
`param_decls`-shaped binders of the compile-time regions of the enclosing
body that a nested function is declared in, today the index of each
enclosing `comptime for`, outermost first. The nested body and signature
may name them; the elaborator instantiates the body once per unrolled copy
of the region, and concrete MIR records `[]`. A 1.34 consumer rejects the
field, which is the intended failure. A 1.35 consumer reads an older
declaration as declared in no region.

Minor version 36 carries a struct's compile-time value members
(`associated_values` on a `struct` record): a list of
`associated_value { name, value }`, sorted by name, each value a parameter
expression over the struct's own binders (`7`, `Self.n + 1`), and adds the
parameter-expression node `param_type_member { subject, name, type }`, the
value member `name` of a subject type that is still a parameter (`T.K`),
typed by the member's declared value type. The elaborator answers the node
from the bound instance's `associated_values`, so elaborated MIR carries
neither. A 1.35 consumer rejects the node, which is the intended failure; a
1.36 consumer reads an older struct as carrying no value members.

Minor version 37 adds the projection `rebind`: `rebind[Dest](place)` read or
written as a place in a generator, the step typed `Dest` and placed after the
operand's own projections, so a later projection addresses `Dest`, as
upstream's reference overload applies `kgen.rebind` to the pointer it
returns. The step selects no storage. The elaborator asserts its type equal
to the one it applies to per instance and erases the step, so elaborated MIR
holds none. A 1.36 consumer rejects the projection, which is the intended
failure.

Minor version 40 carries a whole pack spread into a generic nested `def`'s
collector: a `call.indirect` gains `spread`, as a `call` did in version 17,
the position in `args` of the caller's collector (`count(*args^)`). The
elaborator replaces it with the bound pack's element places before it names
the lifted body's instance, so elaborated MIR records `absent`. An older
artifact reads as recording no spread.

Minor version 82 carries values across a loop's boundary, as upstream's
`hlcf.loop` results and `hlcf.break` operands do: a `loop` gains `results`
and a `break` gains `values`, the registers that define the results of the
loop it leaves. An older artifact's loop had no results and its break
carried nothing, so the reader reads either field's absence as an empty
list; the writer always writes both.

Minor version 83 carries values from one iteration of a loop to the next,
as upstream's `hlcf.loop` operands, body block arguments, and
`hlcf.continue` operands do: a `loop` gains `operands` and `arguments`,
the operands defining the body's arguments on entry, and a `continue`
gains `values`, defining them for the next iteration. An older artifact's
loop took no arguments and its continue carried nothing, so the reader
reads each field's absence as an empty list; the writer always writes all
three.

Minor version 84 carries values into the later regions of an `if` and a
`match`, as upstream's `hlcf.if.elifcond.yield` values and `hlcf.match.next`
operands do: an `elif` gains `condition_arguments` and `then_arguments`, an
`if` and a `match` gain `else_arguments`, each `match` case becomes a
`case { arguments, body }` record, and an `if.elifcond.yield` and a
`match.next` gain `values`. An `if.elifcond.yield`'s values define its own
arm's arguments and the next region's (the next elif's condition, or the
else region), and a `match.next`'s the next case's (the else region's after
the last). An older artifact's regions took no arguments and its
terminators carried nothing, so the reader reads each field's absence as an
empty list and a bare region in `cases` as a case without arguments; the
writer always writes them.

Minor version 85 carries values out of a `match` and through a `comptime
for`, as upstream's `hlcf.match` results and `hlcf.comptime.for` operands,
body arguments, and results do: a `match` gains `results`, which each
`match.complete` and the else region's `yield` define, and a
`comptime.for` gains `results`, `operands`, and `arguments`, the operands
defining the body's arguments on entry, each `comptime.for.continue`
defining them for the next iteration, and each `comptime.for.break` the
results. `match.complete`, `comptime.for.break`, and
`comptime.for.continue` gain `values`. An older artifact's ops carried no
values, so the reader reads each field's absence as an empty list; the
writer always writes them.

Minor version 86 adds the constant `uninitmem`, upstream's
`kgen.param.constant #interp.uninitmem`: the value of a slot `mem-2-reg`
promotes where the slot holds nothing, typed by its register. A 1.85
consumer rejects the spelling, which is the intended failure.

Minor version 88 withdraws the CFG terminators `jump`, `branch`,
`comptime_branch`, `comptime_for.iterator`, and `escape`. MIR has no CFG
above a backend, as upstream has none above LLVM: every region, the body
included, holds one block, which the verifier requires, as upstream's
`hlcf` regions are `SizedRegion<1>`. The reader still accepts an older
minor that spells none of them, and names one it meets as an unknown
terminator.

Minor version 89 adds a struct declaration's `witness_tables`, the
witness table of each conformance it declares, which `inline-parametric`
folds a call through a bound by (*Struct declarations*). An older artifact
carries none, which the reader takes as empty.

Minor version 90 makes `raise` a terminator, `raise { src: %rN }`, where it
was an instruction followed by its region's normal terminator: as
upstream's `raise` ends its block, it ends any region, leaving every
enclosing one for the nearest `try`'s raise edge or the function. The
reader still accepts an older minor that spells no `raise`, and names one
it meets as an unknown instruction.

Minor version 91 gives each raising instruction its raise edge: the
`raises` field of a `call`, `call.indirect`, `call.method`, `unary`,
`binary`, and `subscript_call` is `absent` or
`present(raises { type: <type>, flag: %rN, error: %rM })`, the error
type beside the instruction's error flag and error, which are results of
the instruction, as upstream's throwing `lit.call` returns an `i1` error
flag and writes its error out. The instruction is followed in its block by
its error region, an `if` on the flag whose `then` region hands the error
on (a `raise` of it until inlining makes it a break), nothing between them
reading the instruction's results. An `iterator_call`'s `raises` stays
`option<type>`. The reader still accepts an older minor whose instructions
raise nothing, and names a `present(<type>)` it meets as an expected
`raises` record. Schema 1.193 replaces the error register by the error
slot the instruction writes (below).

Minor version 92 labels each `try` and each raise, as `LowerSemanticCF`
labels each `lit.try` `try<N>` and lowers a raise to `lit.try.raise
"<label>"` or `lit.error_return`: a `try` carries `label: tryN`, numbered
per function, and a `raise` carries `label: present(tryN)`, raising to
the handler of the nearest `try` carrying the label whose body holds it,
or `label: absent`, leaving the function. A `try` holds no `finally` any
more, and no raise-edge `cleanup` list, and `return.cleanup` is gone: MIR
lowering copies each `finally` before every exit that crosses it, as
`lowerTryFinally` does (R884). The reader still accepts an older minor:
it numbers its `try`s in preorder and gives each `raise` the label of the
nearest `try` with a handler whose body holds it, what the older raise
reached; it accepts `finalbody: absent` and an empty `cleanup`, and
rejects a `finally` region, a non-empty `cleanup`, and `return.cleanup`.

Minor version 291 gives a `try` its `finally` back, as `lit.try`'s
`finally` region before upstream's `lowerTryFinally`: a `try` holding one
writes `finalbody: present(<region>)` after `orelse`, and one holding none
writes no `finalbody`. The dialects' `lower-semantic-cf` copies it before
each exit of the other parts, at the head of every seam that imports the
MIR lowering's bodies, so a body `lower-lit` lowered holds none, which the
verifier checks (R3392). The reader still accepts an older minor, whose
`try` holds no `finally`: it rejects a `finally` region there as minor 92
does.

Minor version 93 gives a `try` `lit.try`'s region values, which
`mem-2-reg` carries a slot stored inside a `try` part through, as
upstream's `Mem2Reg` does (R1264): a `try` carries `results`,
`handler_arguments`, and `else_arguments` register lists, a `try.yield`
`values`, defining the `else`'s arguments or the `try`'s results, and a
`raise` `values`, defining the handler's arguments of the `try` it names,
as `lit.try.raise`'s operands do. The reader accepts an older minor's
`try`, `try.yield {}`, and `raise` as carrying no values.

Minor version 94 withdraws `iter.try_next`. A `for` loop over a raising
iterator calls its `__next__` as a `call.method` with its raise edge
inside a `try` whose handler leaves the loop, as upstream's `emitForStmt`
calls it inside a `lit.try` (R890), and the `iterator_call` record goes
with it. The reader still accepts an older minor that spells no
`iter.try_next`, and names one it meets as an unknown instruction.

Minor version 95 has every call build the positional collector it passes,
as upstream's call builds the `VariadicPack` (R1102): a `call`,
`call.method`, or `call.indirect` of a callee declaring `*xs` passes a
`tuple.make` of its overflow operands, typed the collector's slot, as its
last positional operand, its `spread` that operand's position, and a
subscript (`index.multi`, `index.multi_set`) passes it as one index
operand its contract names. `spread` therefore no longer marks only a
whole pack a caller spreads, and elaborated MIR keeps it; the verifier
rejects a call of a declared collecting callee that records none, so an
older artifact's call passing the overflow one operand at a time is
refused. Each trait requirement also spells its call shape after
`variadic_index`: `required`, `positional_only`, `keyword_only`,
`variadic`, and `kw_variadic`, as a `decl` record spells them, from which
a call through a bound whose requirement has no body builds its
collector. An older requirement reads as requiring every parameter and
collecting nothing.

Schema 1.96 adds `variadic_convention` after a trait requirement's
`kw_variadic`: its positional collector's convention, `present(var)` for a
`var *xs` one, whose collector a call through the bound builds as an owned
`VariadicList`. An older requirement reads it as `absent`. A homogeneous
collector a call builds is now the `struct.create` of its
`VariadicList[T, is_owned]` over the `tuple.make` of the overflow operands,
the call's `spread` naming the list.

Schema 1.97 adds upstream's fixed-size array type `pop_array { size,
element }` (`!pop.array<size, element>`) and its constructor `array.create
{ dest, elems }` (`pop.array.create`). The array of element pointers a call
builds for its callee's `*xs: T` is now one, stored in the caller's
`__passed_varargs__` slot, where 1.96 built a `tuple.make`. A 1.96 consumer
rejects both as unknown, which is the intended failure.

Schema 1.98 adds `deinit_receiver` after a `call.method`'s `recv_writes`:
whether the callee's receiver is `deinit` (upstream's `DeinitMem`), so the
call itself consumed its `recv_place` (since 1.200 the storage its
receiver's `ref.make` addresses), as upstream's call consumes its
operand (`memConsume`). The verifier requires it to match the callee's
declared receiver convention. An explicit destroy is the call alone: no
`consume.var` of a whole receiver follows it, and `consume.place`, which
ended a part, is withdrawn. An older `call.method` reads as consuming
nothing, so an older artifact holding a `deinit`-receiver call fails
verification at load, as does one holding a `consume.place`.

Schema 1.99 gives `drop.reg { reg }` a `destructor`, as `drop.var` has:
the death of an owned register (upstream's direct `ValueToDestroy`), whose
named destructor drop elaboration writes as the `deinit`-receiver
`call.method` on the register itself. Both backends run an unnamed one.
The verifier now also rejects an owned register ended twice on some path,
and an operand reading an owned register some path has ended. An older
artifact holds no `drop.reg`, so it reads unchanged, but one whose
lowering read a register back after storing it into a slot fails
verification at load.

Schema 1.100 replaces a `call.method`'s `deinit_receiver` with
`receiver_convention: option<convention>`, the callee's receiver
convention, as upstream's call carries each operand's convention. A
`deinit` one consumes `recv_place`, as 1.98's flag did; with no
`recv_place`, a `var` or `deinit` one consumes the receiver register. The
verifier requires the call to take ownership of its receiver exactly as
its callee's declaration does. A 1.98 or 1.99 `deinit_receiver: true`
reads as `present(deinit)`, and `false` or an absent field as `absent`.

Schema 1.101 makes a variant store take its payload by move, as
upstream's `init_pointee_move` does: `variant.make`, `variant.set`, and
`variant.replace` end their `value` operand, and their `constructor` names
the payload's `__moveinit__`, no longer its `__copyinit__`. The spelling is
unchanged, but an older artifact's constructor names a copy, which the
verifier now refuses there, so the package format moves to
`mojito-package 91` and an older package is rebuilt.

Schema 1.102 gives `conforms` and `conforms_pack` an `operand:
constraint-operand` in place of their `param` binder, upstream's
`type_conforms_to_trait` operand, so a test `inline-parametric` substitutes
at a concrete binding holds the bound type (`operand_type`) or a pack's
bound list (`operand_value` of a type tuple, or `operand_expr` over the
caller's binders). An older artifact's `param` reads as `operand_param`.
The package format moves to `mojito-package 92`.

Schema 1.103 adds `variant.tag { dest, variant }`, the index of a variant's
active alternative as an `Int`, which an `enum` storage's
`get_discriminant()` reads, and the `ct_variant { alternatives, index,
payload }` compile-time value, a frozen variant whose `payload` is absent
for an alternative of type `NoneType` (an enum case without a payload;
`NoneType` is the `std.builtin.none` struct). An
older artifact holds neither. The package format moves to `mojito-package
93`, whose source statements also carry an `enum` declaration's cases.

The package format moves to `mojito-package 94` when a checked call,
operator, subscript, display, or implicit conversion records whether its
callee returns its result through memory (`IndirectResult`,
`ConversionIndirectResult`), upstream's `ByRefResult` convention, which
MIR lowering reads to give such a result its call-result slot. The MIR
text is unchanged.

Schema 1.104 drops the `contiguous_slice` and `strided_slice` descriptor
kinds: `ContiguousSlice` and `StridedSlice` are library structs, and a
slice literal bound to one is a call of its `__slice_literal__`
constructor whose result the subscript passes like any index, so a
descriptor is always `slice`. An older artifact spelling either kind no
longer loads. The package format moves to `mojito-package 95`, whose
checked subscripts record each slice literal as the descriptor or the
constructor call it binds (`CheckedSliceLiteral`).

Schema 1.105 withdraws `slice.get`, the `slice_arg` subscript argument,
and `field.get`'s `constructors` field: `Slice` is the library struct
upstream declares, so every slice literal is a call of its parameter
type's `__slice_literal__` constructor whose result the subscript passes
as an `index` argument, and a read of a `Slice` bound is an ordinary
field read. An older artifact holding any of them no longer loads. The
package format moves to `mojito-package 96`, whose checked subscripts
record each slice literal as the constructor call it binds.

The package format moves to `mojito-package 97` when a checked read
argument records whether its type is proven register-passable
(`RegisterPassableRead`), which upstream passes by value: MIR lowering
retains the place of every other read argument, which upstream passes by
address. The MIR text is unchanged.

The package format moves to `mojito-package 98` when a checked `def`
records whether it declares a capture list (`capture_list`), for which
MIR lowering builds the closure's storage struct, as upstream's
`constructClosure` does. The MIR text is unchanged.

Schema 1.106 withdraws the `copy` closure-capture mode: every capturing
lambda builds its storage struct where it stands, as upstream's
`resolveAnonymousClosure` does, and a lambda used as a value moves the
storage into its closure, so a capture is a `reference` or the `move` of
a lambda's storage. An older artifact holding a `copy` capture no longer
loads.

Schema 1.107 passes a raise's error through its `try`'s error slot, as
upstream's `lit.try` takes the `__try_error__` declaration `parseTryStmt`
makes as its `$err` operand (R1293): a `try` carries `error:
option<$vN>`, the slot (the `except` clause's binding, when it binds
one), the handler record gives way to the handler's bare block list, and
the `raise` terminator splits into `try.raise { label: tryN, values }`,
which carries no error because the raise stored it into the slot first,
and `error_return { src: %rN }`, which raises out of the function. The
reader still accepts an older `raise` and handler record: a raise naming
a `try` becomes a store of its error into that `try`'s slot (the
handler's old `error_var`, or a fresh `$try_error<N>` declared before the
`try`) followed by its `try.raise`, and one naming none an
`error_return`. The package format moves to `mojito-package 99`.

Schema 1.108 passes a raise out of the function through the function's
error slot, as upstream's raise outside every `try` stores into the
raising function's error argument, the slot `findNearestErrorSlot`
returns there, before its `lit.error_return` (R1437): a raising function
carries `error_slot: $vN`, a local slot typed as its error, and
`error_return {}` carries no error, because the raise stored it into the
slot first. A nonraising function carries no `error_slot` field. The
reader still accepts an older `error_return { src: %rN }`, or a `raise`
naming no `try`: it becomes a store of its error into the function's
error slot, a fresh `$error` the reader adds to a raising function or to
one holding such a raise, followed by its `error_return`. The package
format moves to `mojito-package 100`.

The package format moves to `mojito-package 101` when a checked slice
literal records whether its `__slice_literal__` constructor returns
through memory (`CheckedSliceLiteral::indirect_result`), as a call's
`IndirectResult` does: MIR lowering binds such a literal to a
call-result slot its subscript reads in place, keyword or positional.
The MIR text is unchanged.

Schema 1.109 withdraws `iter.init`'s `mode` and `prepare`: a `for` loop
or comprehension over a nominal iterable calls its `__iter__` as an
ordinary `call.method`, with its error region when it raises, and stores
the iterator into a slot of its own, as upstream's `emitForStmt` does, so
`iter.init { source, dest }` starts only compiler-private storage, which
names no `__iter__` (R1286). An older artifact spelling either field no
longer loads. The package format is unchanged.

The package format moves to `mojito-package 102` when a trait default's
wrapper records its default's `/` and `*` markers
(`CheckedDefaultWrapper::{positional_only, keyword_only}`), which MIR
lowering declares it with, and a chained comparison's link and an
operator record no `NegatedEquality` adjustment, since an `Equatable`
struct's `!=` calls the `__ne__` the bundled trait defaults (R705). The MIR
text is unchanged.

The package format moves to `mojito-package 103` when a chained
comparison's link records its dunder's method-call contract and the
compile-time arguments a generic dunder's call solved
(`CheckedCompareLink::{call, instantiated_args}`), since a struct operator
is checked as that method call (R1357). The MIR text is unchanged.

Schema 1.110 withdraws `ct_reflected` and `meta_reflected`: a
`reflect[T]` handle is no compile-time value of its own, since only the
check and `native::mono` answer a reflection query, each answer a
parameter attribute (R1383). An older artifact spelling either no longer
loads. The package format moves to `mojito-package 106`, whose `CtValue`
records lose the handle's variant.

Schema 1.111 gives `pack_predicate` and `pack_contains` an `operand:
constraint-operand` in place of their `param` binder, and makes
`operand_pack_length`'s operand a constraint operand where it was a
binder, as upstream's `TypeList` queries take the list as an operand, so
a query `inline-parametric` substitutes at a concrete binding holds the
bound list (`operand_value` of a type tuple, or `operand_expr` over the
caller's binders) (R1342). An older artifact's `param`, and a bare binder
under `operand_pack_length`, read as `operand_param`. The package format
moves to `mojito-package 107`.

Schema 1.112 adds upstream's generators (R808): the type `generator {
params: [param-decl...], result }` (`!kgen.generator`, spelled
`__generator_type[Idx: Int] Int`), the constant `ct_generator { params:
[param-decl...], body: param-expr }` (`#kgen.gen`, a parameterized
`comptime` declaration read unapplied), and the parameter expression
`param_bind_params { generator, args: [present(param-expr) | absent...],
type: meta }` (`#kgen.bind_params`), a generator that is still a parameter
applied, `absent` leaving a slot unbound. The package format moves to
`mojito-package 108`.

Schema 1.113 declares a value pack (`*vs: T`, `variadic: true`) with the raw
list it binds: its `value_param`'s `type` is `param_list(T)`, as upstream's
implicit `vs.values: !kgen.param_list<T>` binder is typed, where an older
record wrote the element `T` (R1151). A `value_param` with `variadic: true`
in an artifact of schema 1.112 or older reads its `type` as the element and
wraps it. The package format moves to `mojito-package 109`.

Schema 1.114 adds `refined_bound: [<symbol>, …]` after the other fields of a
`call.method` and a `subscript_call` whose receiver is an archetype the
checker selected the call through a bound other than the one its type spells:
a type parameter a `where` clause or `comptime if` refines, as upstream
rebinds such a receiver to `downcast(T, Traits)` (`maybeRefineParamType`), or
an associated projection. The field names the requirement's traits, so a
call through a requirement only the refinement declares binds that
requirement's conventions (R1365). A call recording none omits it, as every
older artifact does. The package format moves to `mojito-package 110`.

Schema 1.115 makes an `index.multi_set`'s `value_keyword` the string the
store passes its value under, the name of the first declared `__setitem__`'s
last argument (upstream's `SubscriptDLValue::setterValueName`): a store
always passes its value by keyword (R1373). An older record's `true` reads as
`"value"`; its `false`, a positional value, no store passes any more. The
package format moves to `mojito-package 112`.

Schema 1.116 adds the constant `function_instance { function, arguments }`:
a generic function's value names its instance at the compile-time arguments
its bracket bound (`twice[4]`, `ident[Point]`), as upstream's symbol
reference names a specialization, where `function(symbol)` named only the
template and the elaborator had no binding for a parameter no runtime
argument spells (R1371). No older artifact holds one. The package format
moves to `mojito-package 113`.

Schema 1.117 adds the dtype `uint`, upstream's `DType.uint`: `UInt` is
`Scalar[DType.uint]`, as `Int` and `Float64` are the width-one `int` and
`float64` vectors, and a `simd { dtype: uint, ... }` type or lane names it
(R1389). The three scalar types keep their `Int`, `UInt`, and `Float64`
spellings. No older artifact holds the dtype. The package format moves to
`mojito-package 114`.

The MIR schema is unchanged by the checked `SimdStorage` adjustment, upstream's
`v._mlir_value` read of a SIMD value's `!kgen.simd` storage, which a packaged
body may hold (R1391). The package format moves to `mojito-package 115`.

Schema 1.118 adds `scalar.cast { dest, value, target }`, the built-in
scalar conversion `Int(x)`, `UInt(x)`, `Float64(x)`, or `Bool(x)` of a
scalar operand, upstream's inlined `pop.cast` or compare (R857). It carries
its target, so no backend resolves a conversion by a callee's bare name and
a program's own `def UInt` is never taken for one. An older artifact's
`call` of the bare name over a scalar operand no longer runs on either
backend; the elaborator still turns one over a type parameter into the cast
or, at a struct, into the conversion dunder's `call.method`. The checked
`ScalarCast` adjustment records the conversion, and the package format
moves to `mojito-package 116`.

Schema 1.119 adds `pop { dest, op, operands }`, an upstream `pop` lane op
no built-in operator computes: `op` is `div` or `rem` (truncating; also
`index.divs`), `abs` (wrapping), `round` (half to even), `floor`, `ceil`,
`trunc` (the identity on integer lanes), or `fma`, over operands of the
destination's SIMD type (R1392). The other admitted `__mlir_op` `pop` and
`index` ops lower to `binary`, `unary`, `simd.make`, and `simd.cast`. The
checked `MlirOp` adjustment records the op, and the package format moves to
`mojito-package 117`. Schema 1.145 moves `div` to `binary div`.

Schema 1.120 adds upstream's `pop.simd` lane ops as four instructions
(R1393): `simd.select { dest, mask, on_true, on_false }`, `simd.extract {
dest, value, index }`, `simd.insert { dest, value, element, index }`, and
`simd.reduce { dest, value, op }` with `op` `and` or `or`. A lane is a
width-one vector of the vector's dtype (a `Bool` may stand for a `bool`
lane an insert writes), an index is an `Int`, a `UInt`, or an
`IntLiteral`, and one outside the lanes traps. They compute the
`__mlir_op` lane ops and the compiler `SIMD`'s `select`, `reduce_and`,
`reduce_or`, and lane subscripts, so `index.get` no longer carries the
`simd` intrinsic, which the verifier rejects (and the reader, since,
cannot spell), and a lane read or write is a whole-vector `place.load` or
`place.store` around the instruction. The
checked `SimdReceiverOp` adjustment records a method's op, and the package
format moves to `mojito-package 118`.

Schema 1.121 adds `llvm.intrinsic { dest, intrinsic, has_side_effect,
args, spread }`, upstream's `pop.call_llvm_intrinsic` (R1394): a call of
the LLVM intrinsic `intrinsic` names, a `!kgen.string` constant, with the
`Bool` constant `has_side_effect`, over `args`. In a template either
constant may be a `param(...)`, and `spread` the position of a
heterogeneous collector the call passes as its elements. Concrete MIR
closes both constants to a name in the intrinsic table and a `Bool`, keeps
no spread, and types the registers as a signature the intrinsic takes. The
checked `LlvmIntrinsic` adjustment records the call, and the package format
moves to `mojito-package 119`.

The package format moves to `mojito-package 120` when a package's
compile-time-applicable callables carry their inline level and an
`@always_inline("builtin")` callable's folded body, the parameter
expression a call in an importer's type substitutes its arguments into
(R1395). The MIR schema is unchanged.

The package format moves to `mojito-package 121` when a package's
compile-time-applicable callables carry their `where` clauses, spelled and
compiled over the callable's argument slots, which a call in an
importer's type checks as a runtime call does (R1472). The MIR schema is
unchanged.

The package format moves to `mojito-package 122` when a package's
compile-time-applicable callables include every struct's `__init__`, the
synthesized fieldwise one included, marked as constructing the instance a
call in an importer's type builds (R1483). The MIR schema is unchanged.

Schema 1.122 adds `param_struct_value { fields: [field { name: symbol,
value: param-expr }...], spelling: param-expr, type: meta }`, the struct
value a call of an `@always_inline("builtin")` `__init__` folds to, upstream's
folded construction (R1525). Its identity is its fields, in declaration
order; `spelling` is the `param_apply` of the `__init__` it folded from,
which a diagnostic shows and the elaborator answers. The package format
moves to `mojito-package 123`, since a package's compile-time-applicable
`__init__` may carry its folded body as the field list it stores.

The package format moves to `mojito-package 124` when a package's
compile-time-applicable callables include `@always_inline("builtin")`
methods with `self`, whose `self` and `Self`-typed slots and `Self` result
take the instance a call is made on (R1526). The MIR schema is unchanged.

Schema 1.123 adds the type `index`, upstream's MLIR builtin
`__mlir_type.index`, and `builtin.cast { dest, value }`, upstream's
`pop.cast_from_builtin` and `pop.cast_to_builtin`, which retype an `index`
as its `!kgen.scalar<index>` storage (an `Int`) or back (R1516).
`Int.__mlir_index__()`, `Int(mlir_value=i)` over an `index`, and an
`Indexer` subscript's normalization each lower to one, and `pop` over
`index` registers is `index.divs`. The package format moves to
`mojito-package 125`, since the checked type and `MlirOp` vocabularies
grow.

Schema 1.124 adds `ct_index(n)`, a compile-time value of the MLIR builtin
`index` (upstream's `N : index` attribute), the binding of a parameter of
type `__mlir_type.index`; a `const` of it is read at `index`. Parameter
expressions gain the unary operators `cast_to_builtin` and
`cast_from_builtin`, the casts between `Int` and `index` (R1531). The
package format moves to `mojito-package 126`, since checked parameter
values and expressions may carry them.

Schema 1.125 adds `select { dest, condition, on_true, on_false }`,
upstream's `pop.select`: `on_true` where the one-lane `bool` `condition`
(a `Bool`'s `!kgen.scalar<bool>` storage, `b.__mlir_bool__()`) is set, else
`on_false`, both cases of `dest`'s trivially register-passable type
(R1534). The package format moves to `mojito-package 127`, since the
checked `MlirOp` vocabulary grows and the bundled library gains
`std.utils._select`.

The package format moves to `mojito-package 128` with schema 1.125
unchanged (R1539): the bundled library gains upstream's
`std.builtin.simd_length`, the checker's `SimdLengthBinders` table is gone,
`v.length`'s checked adjustment carries its `SIMDLength` parameter, and the
checked adjustments gain `SimdFromLength` and rename `LiteralConstruction`
to `ConvertedArgument`.

Schema 1.126 holds a symbolic `simd` width as the `SIMDLength` value
upstream's `SIMD[dtype, length: SIMDLength]` slot holds, not its `Int` lane
count (R382): a `SIMDLength` binder, or the `param_struct_value` an `Int`
width converts to, spelled by `SIMDLength.__init__$ov$Int`. A 1.125 or older
artifact's `Int` width is read as that conversion of it. The package format
moves to `mojito-package 129`.

The package format moves to `mojito-package 130` with the schema unchanged
(R185): an infix `SIMD` comparison is upstream's builtin dunder, a `Bool`
whose body is the `binary` lane mask, a `simd.reduce` unless it has one
lane, and a `scalar.cast` to `Bool` (negated for `!=`), and the checked
adjustments gain `InstanceAssertion`, the dunder's or the implicit `Bool`
to mask constructor's `comptime assert` of one lane, which MIR emits as a
`comptime.assert` before the node.

Schema 1.127 gives `pop` six more ops (R1517): `max` and `min`
(upstream's `pop.max` and `pop.min`: signed or unsigned by the lanes,
`llvm.maxnum` and `llvm.minnum` over float lanes, or and and over `bool`
ones), and `ult`, `ule`, `ugt`, and `uge`, `index.cmp`'s unsigned
predicates, which compare two `index` operands into a `Bool`. `simd.cast`
is upstream's `pop.cast` to and from `bool` lanes too: a `bool` lane widens
to 0 or 1, and a lane cast to `bool` is its low bit. The package format
moves to `mojito-package 131`, since the checked `MlirOp` vocabulary grows.

Schema 1.128 adds `is_run_in_comptime_interpreter { dest }` (R1546),
upstream's `kgen.is_run_in_comptime_interpreter`: a `Bool` that is `True`
while the comptime interpreter runs the function and `False` in the
compiled program. The VM answers it per run, under CTFE fuel or not; a
native backend writes `False`; no pass folds it. The package format moves
to `mojito-package 132`, since the checked op vocabulary grows.

The package format moves to `mojito-package 133` (R1547), since the checked
adjustments gain `KgenStructExtract`, upstream's `kgen.struct.extract` of a
literal struct's element, which MIR lowers to the tuple-storage `index.get`
it already has; the MIR schema does not change.

Schema 1.129 adds the type `kgen_simd { dtype, width }` (R1397), upstream's
`!kgen.simd<width, dtype>` vector storage: the type of a `SIMD`'s
`_mlir_value`, of the `__mlir_type[`!kgen.simd<`, ...]` and
`` __mlir_type.`!kgen.scalar<dtype>` `` spellings, and of `pop` op operands
and results. The package format moves to `mojito-package 134`.

The package format moves to `mojito-package 135` (R1549), since the bundled
library gains `std.simd`, whose `SIMD` the prelude exports; the MIR schema
does not change.

The package format moves to `mojito-package 136` (R1550), since the bundled
library gains `std.sys.info` and `std.builtin.dtype`, `SIMD` declares its
conversion members and their traits, and an overload that takes no run-time
parameter keys its compile-time parameter names into its symbol; the MIR
schema does not change.

Schema 1.130 gives `binary { op: ne }` over float operands upstream's
`pop.cmp ne` meaning, the ordered predicate (`fcmp one`): a NaN operand is
unequal to nothing, as no other comparison holds over one either, and a
float `scalar.cast` to `Bool` is `__bool__`'s ordered `pop.cmp ne` against
zero, so a NaN is `False` (R1553). A source `!=` is `__ne__`, `not ==`, and
lowers to no `binary ne`. A 1.129 artifact's float `binary ne` is read with
the 1.130 meaning. The package format moves to `mojito-package 137`, since
`SIMD` declares its comparison members, `Comparable`, and `Equatable`, an
infix comparison beside a `SIMD` is its dunder's call, and
`CheckedCompareLink` loses R185's `assertions`.

Schema 1.131 renames `simd.bits` to `simd.bitcast` and gives it upstream's
`pop.bitcast` meaning: the operand's bits read as the result type of the
same total width, lanes packed little-endian with lane 0 lowest and a
`bool` lane one bit, so the lane count may differ. The elaborated-MIR
verifier rejects a closed bitcast that changes the bit width. A 1.130
artifact's `simd.bits` zero-extended each lane into a wider unsigned lane, a
meaning the new instruction does not have, so an older artifact holding it
no longer loads; `to_bits` now lowers to a `simd.cast` of a `bool` lane to
`uint8`, a same-width `simd.bitcast`, and a widening `simd.cast`. The
package format moves to `mojito-package 140`, since `__mlir_op` admits
`pop.bitcast` and the bundled library gains `std.memory.unsafe` and
`std.builtin.dtype`'s `_integral_type_of` and `_unsigned_integral_type_of`.

The package format moves to `mojito-package 141`, with the schema still
1.131: `to_bits` and `_to_bits_signed` are now library members of the
bundled `std.simd`, upstream's bodies over `bitcast`, and the checked
`SimdToBits` adjustment is gone.

Schema 1.132 adds the type `KgenDeferred`, upstream's `!kgen.deferred`,
and the constant `ct_mlir_attr("text")`, an untyped
`` __mlir_attr.`text` `` of that type. The package format moves to
`mojito-package 142`, since the bundled `std.simd` declares
`FastMathFlag` and `SIMD.fma`, `std.math` declares `fma`, and the
compiler's `__fma__` rule is gone.

Schema 1.133 adds the type `i1`, upstream's MLIR builtin `i1`, which
`index.cmp` and the unsigned `pop` compares now define, and lets
`builtin.cast` convert between `i1` and a `Bool`'s `!kgen.scalar<bool>`
storage. A condition may be an `i1`. The package format moves to
`mojito-package 143`.

Schema 1.134 types a string literal by its text: a literal register is
spelled as the application `struct_type { name: StringLiteral, arguments:
[value_arg(ct_kgen_string("ab"))] }`, which the reader bridges back to the
literal type, and a symbolic text as its `ct_expr`. The value-less
`StringLiteral` kept its atom until 1.174. The package format moves to
`mojito-package 147`.

Schema 1.135 gives a `KgenString` a run-time form: a register, slot,
parameter, or result may hold one, and `pop` gains `string.size` and
`string.address`, which read a run-time `KgenString` operand's byte length
(an `index`) and the address of its bytes (a static `Pointer[UInt8]`). The
package format moves to `mojito-package 148`.

Schema 1.136 adds the type `KgenTarget`, upstream's `!kgen.target`, whose
values are `ct_kgen_target("#kgen.target<…>")`, the attribute's text. The
package format moves to `mojito-package 150`.

Schema 1.137 lets a `pop_array`'s `size` be `ct_expr(<param-expr>)`, an
`index`-valued expression a template's parameter spells, and adds the
constant `ct_pop_array { element, elements }`, upstream's typed
`#pop.array` attribute, and the instructions `array.repeat { dest, value }`,
`array.get { dest, array, index }`, and `array.replace { dest, array, value,
index }` (`pop.array.repeat`, `pop.array.get`, `pop.array.replace`), whose
`index` is a constant. The package format moves to `mojito-package 152`.

Schema 1.138 adds a struct declaration's optional `module`, the dotted
path of its declaring module, and the reflection queries `name()`,
`name[qualified_builtins=True]()`, and `base_name()` to `param_reflect`.
The package format moves to `mojito-package 153`.

Schema 1.139 gives `comptime.assert` its own `message`, `absent` or
`present(<constant>)`: a `string` constant, or a `param` constant the
elaborator evaluates to the message text for an instance the assertion
fails, where the message had ridden as a `with_message` around the
condition. The reader takes a record without the field as before, the
`with_message` text its message. The package format moves to
`mojito-package 154`.

Schema 1.140 adds the types `kgen_pointer { element }` and
`lit_ref { element, origin }`, upstream's `!kgen.pointer<T>` and
`!lit.ref<T, origin>`, and the instruction `pointer.convert { dest, value }`,
which retypes an address among them and a `pointer`. The package format
moves to `mojito-package 155`.

Schema 1.141 adds the instruction `array.gep { dest, array, index }`,
upstream's `pop.array.gep`: the `kgen_pointer` to element `index`, a
run-time `index` register, of the `pop_array` the `kgen_pointer` `array`
addresses. The package format moves to `mojito-package 156`.

Schema 1.142 adds the lane mask `lane_attribute { value: <param_expr> }`, a
`simd.shuffle` mask a template computes from its parameters (upstream's
`SIMD._shuffle_list` passes `mask._mlir_value` of a `StaticTuple`
parameter), which elaboration closes to its lanes and verifies. The package
format moves to `mojito-package 157`.

The package format moves to `mojito-package 158` when a package interface's
compile-time applicable callables record their positional collector apart
from their runtime parameters, with its position and element type, so a
callable with a `*xs` collector or a pack binder is applied by a
compile-time call; the MIR schema is unchanged.

Schema 1.143 adds the `#kgen.target` field `stdlib_plugin = "…"`, written
after `triple`, the name of the stdlib plugin the target selects. A reader
takes `"default"` where an attribute omits it. The package format moves to
`mojito-package 159`.

Schema 1.144 adds the compile-time value `ct_none`, the `None` value of
upstream's `!kgen.none` type, which a `NoneType` slot also holds (a
`NoneType = None` parameter default, an `OptionalReg[T] = None`
member). The package format moves to `mojito-package 160`.

Schema 1.145 lowers `pop.div` and `index.divs` to `binary div`, as
`pop.floordiv` lowers to `binary floordiv`, and the writer no longer emits
the `pop` op `div`. `binary div` is upstream's `pop.div`: its operands and
destination are one type, integer lanes truncate toward zero, wrap the
overflowing `MIN / -1`, and trap on a zero divisor, and float lanes
divide. An older text's `binary div` over integer operands was true
division into a `Float64` destination and is not reinterpreted. The
package format moves to `mojito-package 161`.

Schema 1.146 adds the parameter-expression operator `dtype_to_ui8`,
upstream's `pop.dtype.to_ui8`: a `DType`'s code as a `UInt8`, whose mask
bits the folded bodies of `DType`'s builtin predicates test
(`where dtype.is_floating_point()`). The package format moves to
`mojito-package 162`.

Schema 1.147 adds the parameter-expression operator `store_to_mem`,
upstream's `store_to_mem`: its operand stored in compile-time memory, the
immutable reference a compile-time call passes at a `ref` parameter
(`apply(bc, store_to_mem(s))`). Over a constant it folds to
`ct_store_to_mem`, so concrete MIR holds no node. The package format
moves to `mojito-package 163`.

Schema 1.148 removes the instruction `layout.size_of`: `std.sys.info`'s
`size_of` and `align_of` are library bodies over KGEN's `get_sizeof` and
`get_alignof`, parameter-expression applications (`kgen.get_sizeof`,
`kgen.get_alignof`) the elaborator answers under the compilation's target.
The package format moves to `mojito-package 164`.

Schema 1.149 removes the lane masks `lane_shuffle` and `lane_join`:
`SIMD`'s `shuffle` and `join` are library bodies over `_shuffle_list`,
whose `pop.simd.shuffle` mask is a `lane_attribute`. The package format
moves to `mojito-package 165`.

Schema 1.150 removes the lane mask `lane_slice`: `SIMD`'s `slice` is a
library body, an element loop or `llvm.vector.extract`. The package format
moves to `mojito-package 166`.

Schema 1.150's package format moves to `mojito-package 167` when a
package's compile-time application records mark a method's `ref self`
receiver, which an application passes stored in compile-time memory.

It moves to `mojito-package 168` when a package's compile-time application
records keep an overloaded `def`'s key apart from the symbol the check
spelled from its typed signature.

It moves to `mojito-package 169` when a package's overloaded methods are
declared under the symbol the check spells from their typed signatures.

It moves to `mojito-package 170` when the checked `SimdReceiverOp` adjustment
is removed: `SIMD`'s `reduce_and` and `reduce_or` are library bodies.

Schema 1.151 adds the types `PopIntLiteral` and `PopFloatLiteral` and their
values `ct_pop_int_literal` and `ct_pop_float_literal`. The package format
moves to `mojito-package 171`.

Schema 1.152 types a numeric literal by its value, as 1.134 did a string
literal by its text: a literal register is spelled as the application
`struct_type { name: IntLiteral, arguments: [value_arg(ct_pop_int_literal(4))] }`
(`FloatLiteral` over `ct_pop_float_literal`), which the reader bridges back
to the literal type, and a symbolic value as its `ct_expr`. The value-less
`IntLiteral` and `FloatLiteral` kept their atoms until 1.172. The package
format moves to `mojito-package 172`.

Schema 1.153 gives the parameter operator `int_literal_convert` the result
type as its first operand, `(type, literal)`, as `simd_splat` and `cast`
take theirs, and adds `float_literal_convert` of the same shape: upstream's
`#pop.int_literal_convert<v> : T` and `#pop<float_literal_convert<v>> : T`,
which `SIMD`'s literal initializers read. The package format moves to
`mojito-package 173`.

The MIR schema is unchanged now that `v._mlir_value` on a `SIMD` is a
`field(_mlir_value)` projection or `field.get` of the struct, which the
checked `SimdStorage` adjustment no longer makes the vector's own register
or place (R1811). A packaged body's `SIMD` stores and reads change shape, so
the package format moves to `mojito-package 174`.

Schema 1.154 gives `binary { op: ne }` over float operands the meaning
upstream's `pop.cmp ne` has at `1.3.0.dev2026110105`, the unordered
predicate (`fcmp une`): a NaN operand is unequal to everything, and a float
`scalar.cast` to `Bool` is `__bool__`'s unordered `pop.cmp ne` against
zero, so a NaN is `True`. Every other float comparison stays ordered. A
1.153 artifact's float `binary ne` is read with the 1.154 meaning. The
package format moves to `mojito-package 175`.

The MIR schema is unchanged now that `Bool` is the declared struct, which
the text still spells `Bool`: `b._mlir_value` is a `field.get` of it and an
initializer's store to it a `field(_mlir_value)` store, which the checked
`BoolStorage` adjustment no longer makes a `scalar.cast` (R1612). A packaged
body's `Bool` reads and stores change shape, so the package format moves to
`mojito-package 176`.

Schema 1.155 removes the instruction `type.name`: `_unqualified_type_name[T]()`
is the `StaticString` application `reflect[T].name()` builds, over the
reflection query `unqualified_name()`, which the elaborator answers per
instance. The checked `TypeName` adjustment goes with it, so the package
format moves to `mojito-package 177`.

Schema 1.156 adds the projection `field_at(ct_expr(param-expr))`, upstream's
`lit.ref.struct.ger` at an index: the field a template's
`reflect[T].field_ref[idx](s)` designates while `T` or `idx` is still a
parameter, whose type is its dependent `projection_tys` entry. Elaboration
closes it to `field(symbol)` per instance, so concrete MIR holds none. The
checked `ReflectedField` adjustment comes with it, so the package format
moves to `mojito-package 178`.

Schema 1.157 withdraws the capture mode `move`, with the capture's
`constructor` and `destructor`: no checked program converts a closure's
storage to a run-time callable, so a `closure.make` captures each place by
reference and a closure value owns nothing. A capture is
`closure_capture { place }`; a 1.156 or older artifact's capture may spell
`mode: reference`, and one spelling `move` is rejected. The package format
moves to `mojito-package 179`.

A declaration's residue no longer has an `Elaborated` table: a module
constant is held once, as its declaration's check rows and its lowered
integer value, so the package format moves to `mojito-package 180`.

A struct declaration's residue holds each conditional-conformance
condition compiled, over the struct's own binders, rather than as its
source expression, so the package format moves to `mojito-package 181`.

A synthesized member's provenance names the conformance gating it, in
place of a copied `where` clause, and a type parameter no longer carries
parameter-local constraints, so the package format moves to
`mojito-package 182`.

Schema 1.158 gives a compile-time test its `Bool` parameter value, the
`i1` attribute upstream's `hlcf.comptime.if` and `kgen.param.assert`
take: `comptime.if` carries `values`, one `absent` or `present(<constant>)`
per condition, and `comptime.assert` carries `value: <constant>`, each a
`bool` once closed or a `param` constant. The elaborator decides a test
from its value where present and from its constraint otherwise. Both
fields are omitted while no condition has a value, which is how a 1.157 or
older artifact reads. The checked `ComptimeCondition` adjustment carries
the value too, so the package format moves to `mojito-package 183`.

Schema 1.159 declares a value pack `*vs: T` as upstream's two binders
(R1491): an infer-only `value_param` named `vs.values` of type
`param_list(T)`, placed after the leading infer-only binders, and the
`variadic: true` `value_param` `*vs` of type `struct_type { name:
ParameterList, arguments: [type_arg(T), value_arg(ct_expr(<the list
binder's param_decl_ref>))] }`. A body reference to the pack names the list
binder; an application binds it to the list and the visible binder to
`ct_struct { name: ParameterList, fields: [] }`. Every binder after the
list's slot moves up one. A 1.158 or older artifact that declares a value
pack reads as the two binders (R1911): the old binder's identity becomes
the list binder's, at the slot after the leading infer-only binders, the
visible binder takes the slot after the old pack's, and every other binder
from the list's slot on moves up one, in every reference the artifact
holds. A struct type's arguments, a call's `instantiated_args`, a
`function_instance`'s and a `checked_evaluate`'s arguments, and a
`param_apply`'s arguments aligned with the old binders gain the visible
binder's `ct_struct { name: ParameterList, fields: [] }` (a type pack's
`TypeList`) at its slot. A parameter list declaring two packs is rejected.
The package format moves to `mojito-package 184`.

Schema 1.160 declares a type pack `*Ts: Tr` the same way (R1492): the
infer-only, `variadic: true` `type_param` named `Ts.values`, whose bounds
are the element trait and which a spread names as `*Ts`, placed after the
leading infer-only binders, and the `variadic: true` `value_param` `*Ts`
of type `struct_type { name: TypeList, arguments: [value_arg(<the trait
value>), value_arg(ct_expr(<the list binder's param_decl_ref>))] }`. An
application binds the list binder to the list (or a forwarded spread) and
the visible binder to `ct_struct { name: TypeList, fields: [] }`; `Tuple`,
`Variant`, and `TString` keep spelling their arguments element by element.
A 1.159 or older artifact's type pack reads as the two binders the same
way (R1911), the old `type_param` renamed `Ts.values` and made infer-only,
its visible binder's trait value its trait-parameter bound or the trait
set of its bounds. The package format moves to
`mojito-package 185`.

Schema 1.161 adds the type `lit_ref_pack { elements, origin }`, upstream's
reference pack `!lit.ref.pack<:param_list<Trait> Ts, origin>`, the field
the bundled `VariadicPack` holds: one `lit_ref` to each element of a type
list, its `elements` a `tuple`'s (a type-pack spread standing for the pack
until it is bound). The package format moves to `mojito-package 186`.

Schema 1.162 adds the instructions `lit.ref.pack.create { dest, elems }`,
upstream's `lit.ref.pack.create`, which builds `dest`'s `lit_ref_pack` from
one reference per element (a `pointer`, `lit_ref`, or `ref` to it), and
`kgen.struct.load_indirect { dest, pack }`, upstream's
`kgen.struct.load_indirect`, which loads every element of the
`lit_ref_pack` `pack` into `dest`'s `tuple`. A call builds the first for a
`read` collector's `VariadicPack`; the elaborator expands the second once
the pack is bound, so concrete MIR holds none. The package format moves
to `mojito-package 187`.

Schema 1.163 removes the instructions `variant.set_init_with` and
`variant.deinit_with`: the bundled `Variant.set(init_with=)` and
`Variant.deinit_with` call their callable in the body, as upstream's do,
and hand the storage the produced value (`variant.set`) or take the
payload out of it (`variant.take`). The checked adjustments go with
them, so the package format moves to `mojito-package 188`.

The package format moves to `mojito-package 198` when a checked implicit
conversion records the materialization of its `@__nonmaterializable`
source (`ConversionMaterializesSource`, and the call boundary's
`MaterializeSource`), which MIR lowering emits as the target's
constructor call before the converting one (R1864). The MIR text is
unchanged.

The package format moves to `mojito-package 217` when a call that
records no contract records the conventions its selected callee binds its
arguments by (now `CheckedCallee::conventions`), and the per-operand
`ReadTemporaryArgument` and `ForwardedArgument` adjustments are gone
(R1419). The MIR text is unchanged.

The package format moves to `mojito-package 210` when a checked slice
literal records how the `None` it passes as `__slice_literal__` reaches
the marker's `NoneType` parameter (`CheckedSliceLiteral::marker`), as an
omitted operand's already did (R2097). The MIR text is unchanged.

The package format moves to `mojito-package 213` when a checked call
holds its bracket arguments per declared parameter, in declaration order
(`CheckedParameter`), as upstream's call op holds one attribute per
declared parameter (R2120). The MIR text is unchanged.

The package format moves to `mojito-package 214` when a selected call's
contract holds its compile-time arguments per declared parameter
(`CheckedCallParameter`), a run-time operand named by its source
occurrence rather than its bracket position (R2121). The MIR text is
unchanged.

Schema 1.194 makes `kgen.struct.load_indirect`'s `pack` upstream's
operand, the `tuple` of `kgen_pointer`s a `lit_ref_pack` lowers to, which
`VariadicPack.get_loaded_kgen_pack` reaches through `get_as_kgen_pack`'s
`rebind` of the pack; the verifier rejects a `lit_ref_pack` operand, and
the elaborator expands the load into one tuple-storage `index`,
`pointer.convert` to a `lit_ref`, and `ref.read` per element. A
`value.copy` may read a `lit_ref_pack` at that `tuple` (`mem-2-reg`'s
read of the pack's slot through the discharged `rebind`), and a place
whose `rebind` step was discharged keeps the rebound type. The syntax
is unchanged. An older artifact's load of a `lit_ref_pack` is upgraded as
it loads: a `rebind` of the pack to its pointers, which the load then
takes. The package format moves to `mojito-package 218` with it, when a
checked `kgen.struct.load_indirect` records its op (now
`MlirOpKind::StructLoadIndirect`) (R1922).

Schema 1.200 passes a `deinit` receiver as upstream's call takes it: a
memory-only one as a mutable `ref.make` of the storage the call consumes,
its `DeinitMem` operand, and a register-passable one as the owned value
moved out of that storage (a forwarding `var.use` of a whole slot, a
`place.move` of a part). A `deinit` call carries no `recv_place`; the
storage it consumes is the place its receiver's `ref.make` addresses
(`MirInstr::consumed_receiver`), and the verifier rejects one that keeps
a receiver place. The syntax is unchanged. An older artifact's `deinit`
call is upgraded as it loads (`deinit_receivers::upgrade_deinit_receivers`,
which reads the receiver place the reader kept aside rather than the IR's
field, left empty): the load of its receiver place becomes that `ref.make`, retyped as the reference,
or the move. The package format moves to `mojito-package 225` with it,
when the check records a by-value consume (now `ImplicitOp::Consume { by_address: false }`) on a
register-passable `deinit` receiver (R2267).

Schema 1.201 takes a `call.indirect`'s callee as the operand alone, as
upstream's indirect call takes the closure or function value: the
instruction's `callee_place` is always `absent`, and the verifier rejects
one that names a place. A pass wanting the storage the callee was read
from follows its defining load (`mir::callee_slots`). The syntax is
unchanged. The reader reads and drops an older artifact's
`callee_place`, so its `call.indirect` loads with the field cleared. The package format moves to
`mojito-package 226` with it (R2269).

The package format moves to `mojito-package 229` when a checked generic
`for` loop's `__iter__` and `__next__` record the bound they select their
requirement through (`IterationProtocol::prepare_refined_bound`,
`CheckedIteratorCall::refined_bound`), which lowering writes as the
calls' existing `refined_bound`; the MIR text schema is unchanged (R2319).

The package format moves to `mojito-package 230` when a chained
comparison's link carries the interior invalidations its own call makes
(`CheckedCompareLink::interior_invalidations`); the MIR text schema is
unchanged (R2322).

Schema 1.208 adds upstream's `!lit.origin<mut>` type, `lit_origin {
mutable }`, the type of an origin's raw `_mlir_origin` attribute and of a
value parameter an `_LitOriginTypeOfMut[mut]` alias annotates. `mutable`
is a boolean, or `ct_expr(<param-expr>)` for a `Bool` a template's
parameter spells. The package format moves to `mojito-package 236` (R2369).

Schema 1.209 gives a struct instance an argument for each of its origins'
`mut=` binders, at the binder's declared position, as upstream's instance
holds an attribute for every declared parameter (`Span[True, Int, {o}]`):
the origin's mutability where it decides one, and `ct_deferred(<binder>)`
where nothing does yet (an unbound origin's, or one an origin binder or a
`ref` parameter decides). An older artifact's instances gain the slot on
read (`upgrade_struct_instance_mutability`): the origin's static mutability,
else `ct_deferred`. The package format moves to `mojito-package 237`
(R2372).

Schema 1.210 adds upstream's `!lit.origin.set` type, `lit_origin_set`,
the type of `std.origin`'s `OriginSet`. The package format moves to
`mojito-package 239`, whose checker interface carries the module
`comptime` declarations whose value is an origin (R2343).

Schema 1.211 adds `origin_mut_cast { base, mutable }`, upstream's
`#lit.origin.mutcast<base> : !lit.origin<mutable>`, the origin
`base.unsafe_mut_cast[mutable]()` builds: `mutable` is a boolean, or
`ct_expr(<param-expr>)` for a `Bool` a template's parameter spells. A cast
to `False` keeps its `origin_immutable(origin)` spelling, which is
`ImmOrigin(origin)`. The package format moves to `mojito-package 240`
(R2380).

Schema 1.212 adds `param_origin { origin, type: meta }`, upstream's
`!lit.origin` attribute as a parameter expression: the origin a
`#kgen.bind_params` binds a generator's origin binder to, typed by the
binder's `Origin[mut=m, _mlir_origin=origin]` value type (R2358).

Schema 1.213 spells a struct member's receiver, and every spelling of its
own struct in its body, at every declared parameter, as upstream's `Self`
is (`::Span[$0, $1, $2, $3]`): each binder as itself, an origin's `mut=`
binder deferred to itself (`ParamDecl::self_arguments`). An older member
spells its owner bare (`struct_type { name: S, arguments: [] }`), which
reads as that spelling at load (`nested::upgrade_bare_owner_spellings`,
for a function whose root enclosing declaration is a member of a struct
declaring parameters). The verifier now rejects an application to no
argument of a struct declaring parameters, unless it is keyed on one type
pack (`Tuple()`). The package format moves to `mojito-package 241`
(R2364).

Schema 1.214 declares a closure storage's origin binders in its list
(`__origin_<capture>`, fixed by the reference field's mutability), one per
reference field, after the enclosing binders, so its instance's captured
origins sit at their binders and the verifier's instance rule holds for it
as for any struct. An older storage declares its enclosing binders alone,
which read with those origin binders appended (removed in 1.241: an older
storage's reference fields were declared `ref`, which the reader now
rejects). The package format moves to `mojito-package 242`.

Schema 1.217 gives the reference type `ref` and the callable contract
`ref_sig` the same optional `address_space` field: the space a reference's
storage lives in, and the space a `ref[origin, address_space]` clause names.
It is omitted for the generic space, so every older record reads unchanged.
The package format moves to `mojito-package 245`.

The checked adjustments `PointerOriginCast` and `PointerConvert` are gone:
`Pointer`'s casts, `_get_kgen_pointer`, and its `_mlir_value=` and `copy=`
constructions are calls of the declared struct's members, and a `_mlir_value`
field read lowers to `pointer.convert` by its object's type. The package
format moves to `mojito-package 247` (R2206).

Schema 1.218 gives the pointer origin `pointer_static` a mutable form,
`pointer_static { mutable: true }`, upstream's
`ImmStaticOrigin.unsafe_mut_cast[True]()` (a static string's bytes reached
through `Pointer.unsafe_mut_cast[True]()`); the immutable static origin stays
the bare atom `pointer_static`, so every older record reads unchanged. The
package format moves to `mojito-package 248` (R2431).

Schema 1.219 spells a pointer type's overload key `Pointer$<element>` (an
opaque pointer's `Pointer$None`), the declared struct's name, where it spelled
`UnsafePointer$`. The heap-primitive builtin callees are `Pointer.alloc` and
`Pointer.alloc_aligned`, and `UnsafePointer.unsafe_dangling` is gone beside
`Pointer.unsafe_dangling`: the pin declares no `UnsafePointer`. The package
format moves to `mojito-package 249` (R2416).

Schema 1.220 adds the pointer origin `pointer_union { members, mutability }`,
a `Pointer` whose origin argument is a union such as `origin_of(x, y)`:
`members` lists two or more concrete origins (places, and static, untracked,
or unsafe-any origins), and a record whose members normalize to fewer, or
name an origin binder or the receiver, is a parse error. Every older record
reads unchanged. The package format moves to `mojito-package 250` (R2429).

The package format moves to `mojito-package 251` with schema 1.220
unchanged: the packaged checked facts lose the `PointerOffset` adjustment,
since `Pointer.unsafe_offset` and the pointer operators now run the declared
bodies (R2207).

Schema 1.221 withdraws the intrinsic subscript `pointer`: every pointer
subscript is a call of a declared `Pointer.__getitem__`, and
`__get_litref_as_mvalue(r)`, the place a `!lit.ref` refers to, lowers to the
`pointer.convert` of `r` to the `ref` its checked reference result names. A
reader rejects the tag. The package format moves to `mojito-package 252`,
whose checked facts gain the `LitRefPlace` adjustment (R2474).

The package format moves to `mojito-package 253` with schema 1.221
unchanged: a pointer type is the declared `Pointer` struct's application
rather than a variant of its own, so a packaged type's encoding changes
while the `pointer` record keeps its fields (R2210).

Schema 1.222 gives `lit_ref` and `lit_ref_pack` the reference record a
`ref` writes: `lit_ref { referent, origin, mutability }` and
`lit_ref_pack { elements, origin, mutability }`, an `origin` beside a
`mutability` where each spelled one pointer provenance, since a `!lit.ref`
stores the `RefTy` a `ref` does. A reader still accepts the older
`lit_ref { element, origin }` and `lit_ref_pack { elements, origin }`,
reading the provenance as its parts. The package format moves to
`mojito-package 254` (R2211).

Schema 1.223 gives `index.multi_set` the `kwargs` list `index.multi`
carries, `keyword { name, value }` records of the store's keyword index
actuals (`s[k=1] = 5` over `__setitem__(mut self, *, k: Int, value: Int)`).
The stored value is passed after them, under `value_keyword`, so its
contract source is the keyword one past the last index's, as upstream's
`SubscriptDLValue::emitStore` appends it. An older record, whose setter
passed no keyword index, reads with an empty list. The package format moves
to `mojito-package 255` (R2480).

Schema 1.225 gives a struct record the optional `ref_fields: [symbol,
...]` list, sorted, before `register_passable` (written only when
non-empty): the fields its declaration marks `ref`
(`MirStructDeclaration::ref_fields`, from `CheckedField::reference`; a
closure storage's by-reference capture is a `!lit.ref` value field and is
not listed). Lowering decides from it, never
from a field's `ref` type, whether a member place holds a reference that a
read goes through and a borrow forwards (`place_holds_reference`), as
upstream decides it from the field declaration. An older struct, which
recorded no such fact, reads with every field typed by the `ref` tag (not
`lit_ref`) as a `ref` field, since a field was then typed `ref` exactly
when it was declared so. The checked field and capture records gain
`reference` and `binds_reference`, so the package format moves to
`mojito-package 259` (R2506). (Removed in 1.241, with the `ref` field.)

Schema 1.224 gives a function header the optional `ref_bindings: [$vN,
...]` list after `returns_reference`, the slots that bind a reference
(`MirFunction::ref_bindings`), upstream's `!lit.ref`-valued bindings. It
is written only when non-empty. An older function, which recorded no such
fact, reads with every `ref`-typed slot as a binding, since a slot then
bound a reference exactly when it was typed as one. The package format
moves to `mojito-package 257` (R2488).

Schema 1.226 writes one reference record, `ref { referent, origin,
mutability }`, for every reference: upstream's one `!lit.ref` type, whose
reads a declaration decides (`ref_bindings`, `ref_fields`), never the
record's tag. A reader still accepts `lit_ref` in both its forms as an
alias of `ref`. An artifact older than 1.224 infers its `ref_bindings`, and
one older than 1.225 its `ref_fields`, from the rows written with the
`ref` tag, not the `lit_ref` one. The package format moves to
`mojito-package 260` (R2511).

Schema 1.227 gives a `trait` record its compile-time parameters,
`param_decls`, after `name`: upstream's one `_Self: Trait` binder, owned by
the trait at slot 0, which encloses each of its members as a struct's
binders enclose its methods. A trait member's declaration no longer lists
`_Self` among its own `param_decls`, its receiver is typed by the trait's
binder, and a wrapper's forwarding `call.method` instantiates no argument
for it. A reader of an older record, or of a bare trait name, gives the
trait that one binder. The package format moves to `mojito-package 262`
(R2216): a trait member's recorded signature no longer holds `_Self`.

Schema 1.235 gives a `place.store` to a place ending at a `ref` field one
meaning: it stores the handle it is given into the field's slot, its source
typed as the field declares it. Writing the referent is a `place.load` of
the field's handle and a `ref.write` through it, as upstream loads the
field's `!lit.ref` and stores through it, after destroying the referent it
replaces. A whole `ref` binding's slot still writes its referent. In 1.234
such a store whose source was typed as the referent (or untyped) wrote
through the stored handle instead; an older artifact's such stores are split
as it loads, into a load of the handle into a fresh register and a
`ref.write` of the stored value through it, destroying nothing, as the
older store did not (`call_addresses::split_stored_handle_stores`, after
every other upgrade). The syntax is unchanged. The package format moves to
`mojito-package 282` (R2589). (Removed in 1.241, with the `ref` field.)

Schema 1.236 adds `atomic { dest, op, reference, operands, ordering,
failure_ordering, syncscope }`, `std.atomic`'s atomic `pop` ops (R2611): a
`pop.load` or `pop.store` carrying an `ordering`, `pop.atomic.rmw`,
`pop.atomic.cmpxchg`, and `pop.fence`. `op` is `load`, `store`,
`rmw.xchg`, `rmw.add`, `rmw.sub`, `rmw.max`, `rmw.min`, `cmpxchg`,
`cmpxchg.weak`, or `fence`; `reference` is the address as an untracked
`ref`, `absent` for a fence; `operands` are a store's value, an rmw's
operand, or a cmpxchg's expected and desired values. `ordering` (a
cmpxchg's success ordering) and `failure_ordering` are
`#pop.atomic_ordering<…>` attribute constants and `syncscope` a
`!kgen.string` one: `param(...)` in a template, closed in concrete MIR,
where the op must take them. The package format moves to `mojito-package
283`: a module alias's record keeps its declared parameter spelling, which a
program's auto-parameterization reads.

Schema 1.237 gives a `subscript_call` its accessor's application,
`instantiated_args: [<ty_arg>...]` after `param_decls`, as a `call` and a
`call.method` carry theirs: one argument per binder of `param_decls`, in
the caller's binder scope (`value_arg(ct_int(1))` for `t[1]` and for each
element a tuple destructuring reads through `Tuple.__getitem_param__`).
It is written only when non-empty, so a call of an accessor declaring no
binder, or one naming an instance, reads as before. A reader of an older
artifact gives every subscript call none, which the verifier then rejects
for a generic accessor (`verify_application`); the record is not
upgraded. The package format moves to `mojito-package 284` (R2631).

Schema 1.239 gives an `origin_binder` the raw binder its declared type
names as its `_mlir_origin`: the optional `mlir_origin: <u32>`, the
`origin` index of a `lit: true` sibling, for `o: Origin[mut=m,
_mlir_origin=r]` and for an alias-typed `[o: O]` over `comptime O =
Origin`, whose implicit `$_mlir_origin_o` it names. A call binds that raw
binder, and the `mut=` binder governing it, from the origin it binds `o`
to, as upstream infers both from `o`'s type. It is written only when
present; an older artifact's binder names none, and the verifier rejects a
link to a binder its list does not declare raw. The package format moves
to `mojito-package 286` (R2637).

Schema 1.240 lists every parameter of a `parameterized_associated_type`,
its infer-only `mut=` binders included, as upstream's application carries
its whole list, and names a value parameter by its binder,
`value_param(<binder>)`, which the member's template reads. An associated
application (`assoc { base, member, arguments }`) carries one argument per parameter, a
`mut=` binder's the mutability its governed origin argument gives it
(`IteratorType[False, ImmOrigin(l)]`), so a projection the inliner or the
elaborator closes binds the member's own `mut=` binder and value
parameters. An older row names a value parameter by spelling, which no
lookup binds, and reads as absent. The package format moves to
`mojito-package 287` (R2672).

Schema 1.241 removes the `ref` field, as upstream has none: a struct record
writes no `ref_fields`, and a field typed by a reference record is an
ordinary `!lit.ref` value field, whose `place.load` yields the reference
and whose `place.store` stores one. A reader rejects a 1.241 record that
spells `ref_fields`, and an older struct that declares a `ref` field (a
non-empty `ref_fields` list from 1.225, or before it a field typed with
the `ref` tag) with a diagnostic naming the fields: its loads, stores, and
borrows of such a field have no value-field reading. The 1.214
closure-origin upgrade and the 1.232, 1.233, and 1.235 `ref`-field
upgrades are gone with it. The checked field and interface records drop
their `ref`-field facts, so the package format moves to
`mojito-package 288` (R2668).

A literal's materialization, a function's inflation, an index
normalization, a `rebind`, and a truthiness test are checked nodes of
their own, `CheckedOp::Implicit` over an `ImplicitOp`, which wrap their
operand's node, where each was a checked adjustment on the operand. The
text is unchanged, so the schema stays; the package format, which
serializes the checked nodes, moves to `mojito-package 300` (R2709).

An `@implicit` constructor conversion is a checked node of its own too,
`ImplicitOp::Construct` over an `ImplicitConstruct`, where it was nine
checked adjustments on its operand. The text is unchanged; the package
format moves to `mojito-package 301` (R2710).

A temporary a borrow holds in a hidden slot is a checked node of its own,
`ImplicitOp::MaterializeTemporary` over a `MaterializedTemporary` (the
slot's owner and lend), where the owner was a field of eight checked
adjustments. The text is unchanged; the package format moves to
`mojito-package 302` (R2711).

A copy, a borrow, and an uncopied compile-time load are checked nodes of
their own, `ImplicitOp::{Copy, Borrow { mutable }, LoadNoCopy}`, and a
`^`'s verdict is a field of `CheckedOp::Transfer`, where all of them were
checked adjustments. The text is unchanged; the package format moves to
`mojito-package 303` (R2712).

How a call passes an argument is a checked node of its own,
`ImplicitOp::{Retain, Read { in_place, by_address }, Consume { by_address
}}`, and whether an op returns its fresh value through a slot is the
op's `result` field, a `ResultConvention`, where all of them were checked
adjustments. The text is unchanged; the package format moves to
`mojito-package 304` (R2713).

A reference result's read is a checked node of its own,
`ImplicitOp::ReadReference { reference }` over its call, and
`reflect[T].field_ref[idx](s)` is the op `CheckedOp::FieldRef { base,
step }`, where both were checked adjustments. The text is unchanged; the
package format moves to `mojito-package 305` (R2714).

A builtin MLIR op is the checked op `CheckedOp::Mlir { op: MlirOpKind,
operands, result }`, which the seal installs in place of the call or
member read that spells it, where sixteen checked adjustments named it.
The text is unchanged; the package format moves to `mojito-package 306`
(R2717).

An address builtin or an inline-storage operation is the checked op
`CheckedOp::Address { op: AddressOp, operands, result }`, which the seal
installs in place of the call that spells it, where eleven checked
adjustments named it. The text is unchanged; the package format moves to
`mojito-package 307` (R2715).

A variant storage's construction, method, or projection is the checked
op `CheckedOp::Variant { op: VariantOp, operands, result }`, which the
seal installs in place of the call or subscript that spells it, where
eight checked adjustments named it. The text is unchanged; the package
format moves to `mojito-package 308` (R2716).

A call-shaped checked op carries the callee it applies as its own
attribute, `CheckedCallee` (its resolved target, selected contract,
solved application, parameterized method's declarations, generic
callable value's contract, argument conventions, environment accesses,
and raised error's conversion), which the seal sets from the call's
facts, where eight checked adjustments held them. The text is unchanged;
the package format moves to `mojito-package 309` (R2718).

A call's loans are fields of its `CheckedCallee` (the arguments a view
construction borrows, a view result's interior tags, and the interior a
returned reference points into), a variant projection's interior is a
field of `VariantOp::Project`, and the interiors a node invalidates are
its `EffectFacts::invalidations`, where four checked adjustments held
them. The text is unchanged; the package format moves to
`mojito-package 310` (R2719).

A reflected operator is a checked op of its own, `CheckedOp::Reflected`; a
chained comparison's `CheckedOp::Compare` carries the dunder each link
calls; an instance method called through its type is the method call on
its first argument, a method-call spelling of a callable field is an
`Invoke` of the field's read, and a bare element call is the spelled
`(base[i])(args)`, where five checked adjustments held them. The text is
unchanged; the package format moves to `mojito-package 311` (R2720).

A `for` loop's and a comprehension clause's iteration protocol, a
destructuring's per-element extraction, an augmented store's in-place
dunder, and a name assignment's store invalidations are fields of the
statement's op, and a nominal subscript used as a place carries its
accessor pair as its op's `CheckedSubscriptLValue`, where five checked
adjustments and the value node's write effects held them. The text
format is unchanged (a store's invalidation markers, now emitted once
after its value, shift register numbering); the package format moves to
`mojito-package 312` (R2721).

What a construction builds is an attribute of its op's callee,
`CheckedCallee::construction` (`CheckedConstruction`): a collection
display's or comprehension's constructor and insertion protocol, an
`Array` literal's constructor, and the type a type parameter, a pack
element, or a reflected field type's construction builds, where five
checked adjustments held them; a comprehension's op carries a callee for
it. A spelled sugar's construction is a fact of its own
(`NodeFacts::spelled_construction`), never encoded, and a lifted display's
`ComptimeDisplay` no longer wraps its construction. The text is unchanged;
the package format moves to `mojito-package 313` (R2722).

A slice literal is a checked node of its own, `CheckedOp::SliceLiteral`,
an operand of its subscript as upstream's `SliceLiteralNode` is: its op
carries the initializer it calls (`CheckedSliceLiteral`) and how that call
returns (its `ResultConvention`, where `CheckedSliceLiteral` recorded an
`indirect_result` flag). `CheckedOp::Slice`, the slice and keyword-slice
`CheckedSubscriptArg`s, and the `SliceDescriptors` adjustment are gone; a
store through `__setitem__` is the subscript's `CheckedSubscriptLValue::Set`.
The text is unchanged; the package format moves to `mojito-package 314`
(R1422).

Schema 1.248 adds an optional `reference_binders` list to a function
declaration (*Declarations*): the origin binder a `ref[o]` parameter's
clause makes its handle as mutable as, so a `ref.make` of the parameter's
storage is typed `mutability_param(o)` as the checked body types the
binding, where it was the synthetic id a bare `ref` infers (schema 1.250
names the origin binder's `mut=` binder instead). The package format moves
to `mojito-package 316` (R2652).

Schema 1.249 adds two interior path segments beside `interior(symbol)`: a
`StringLiteral` parameter's tag, `interior_expr(param-expr)`, which
`o._get_owned_interior[name]` names in a template, and a `ref` contract's
tag binder by index, `interior_binder(N)`. The package format moves to
`mojito-package 317` (R2802).

A library declaration record no longer carries the applied-module-constant
table: an importer reads whether a package constant is bound to an
application from its module-scope compile-time facts, as the check that
lifted it bound it. The text is unchanged; the package format moves to
`mojito-package 318` (R2777).

A library struct's recorded source parameter list no longer carries an
origin binder's `mut=` beside its value type: the parser reads
`Origin[mut=e]` as the binder's value type. The text is unchanged; the
package format moves to `mojito-package 319` (R2396).

Schema 1.250 names a symbolic mutability by the `Bool` binder that
decides it, `mutability_param(binder { owner, slot, name })`, as
upstream's `!lit.origin<m>` holds the `#kgen.param.decl.ref<"m">` an
origin binder `o: Origin[mut=m]` declares; a pointer's `mut` argument is
that binder's read. An older artifact's `mutability_param(N)`, which named
the origin binder whose `mut` it read, no longer loads. The package format
moves to `mojito-package 320` (R2818).

A checked node reading a compile-time value at run time is the op
`ParamConstant { value, literal_target, applications }`, as upstream's
`kgen.param.constant`, where it was its syntax op beside a `ParamValue`
adjustment. The text is unchanged; the package format moves to
`mojito-package 321` (R2782).

A compile-time expression the check lifted is the operand of an outermost
`ParamConstant` whose `lifted` names it and whose value is the lifted
function's application, as upstream's `kgen.param.constant` of a
`#pop.apply`, and a local display binding's sequence is its
`CheckedStmtOp::Comptime`'s `display`, the alias op's attribute. A checked
node no longer encodes an `adjustments` attribute, which is gone with
`SemanticAdjustment`. The text is unchanged; the package format moves to
`mojito-package 322` (R2783).

A checked slice literal is a sugar the seal replaces by the construction
the check spelled for it, `T(lower, upper, stride,
__slice_literal__=None)`, so `CheckedOp::SliceLiteral` keeps only its
operands and `CheckedSliceLiteral` and `OmittedSliceOperand` are gone. The
text is unchanged; the package format moves to `mojito-package 323`
(R2781).

A chained comparison's link records whether its right operand's
mirrored comparison answers it (`CheckedCompareLink::reflected`, `0 < v`
calling `v.__gt__(0)`), as a lone operator's `CheckedOp::Reflected` does.
The text is unchanged; the package format moves to `mojito-package 341`
(R2901).

Schema 1.275 drops a struct record's `fieldwise_init` field: a keyword
construction of an `@fieldwise_init` struct binds its keywords by the
parameter names of the synthesized `S.__init__` declaration, as any
call's are, so no lowered fact marks the decorator. An older artifact's
field is read and ignored. A package's checker residue keeps the
struct's fieldwise bit until the check resolves the synthesized
initializer as an overload (R218). The package format moves to
`mojito-package 349` (R1415).

A package's checker residue records each trait default's spelled
parameter defaults (`DefaultShape::defaults`), so a compile-time call of
an inheriting struct's wrapper that omits a defaulted argument applies the
trait member's default, as upstream's wrapper carries the trait function's
signature. The text is unchanged; the package format moves to
`mojito-package 350` (R2009).

A parameter expression's `dtype_to_ui8` node is typed the builtin `ui8`,
as upstream's `pop.dtype.to_ui8` yields, and the new `dtype_from_ui8`
node is `pop.dtype.from_ui8`. A package's checker residue now holds the
folded body of every `@always_inline("builtin")` member of `struct
DType`, which the check decides a `DType` predicate through. The package
format moves to `mojito-package 351` (R2008).

The verifier rejects an `index.get`, `index.multi`, or `index.multi_set`
that names an accessor: MIR lowering names each as the call of its
accessor once the argument fill has placed its operands
(`mir::call_subscript_accessors`), as upstream's `a[i]` and `a[i] = v` are
`kgen.call`s of `__getitem__` and `__setitem__`, its compile-time index an
instantiated argument alone. The text and the reader are unchanged, and
no package holds MIR, so neither format moves (R3116).

A chained comparison's link records whether its dunder takes a `read`
receiver by value (`CheckedCompareLink::receiver_by_value`), since a middle
operand's own node records no read. The text is unchanged; the package
format moves to `mojito-package 361` (R3432).

Schema 1.291 gives a `try` its `finally` region back, `finalbody:
present(<region>)`, written only when the `try` holds one: MIR lowering
keeps it as `lit.try`'s `finally`, and the dialects' `lower-semantic-cf`,
upstream's `lowerTryFinally`, copies it (see *Compatibility*, minor 291).
The package format moves to `mojito-package 360`, since a package body
holds the MIR lowering's `try` (R3392).

Schema 1.290 removes the instruction `param_list.address`: the bundled
`ParameterList.get_span` is upstream's body, which addresses the list's
elements through `global_constant`'s `pop.global_constant` over the
list's `#pop.variadic_to_array`, the new parameter-expression operator
`variadic_to_array` (operands: the element type and the list), which
folds to the closed `!pop.array` of the list's values. A template's
`pop.global_constant` holds its value as a `param(...)` constant. An
older artifact holding `param_list.address` no longer loads. The package
format moves to `mojito-package 359`: 358, announced for R3178, never
reached the constant (R492).

Schema 1.289 makes an initializer's `out self` its result, as upstream's
`out` argument is (Signatures.cpp): its declaration has no receiver
(`has_receiver: false`, no `receiver_convention`) and its `return_type`
is the type it initializes. A declaration may end with `byref_result:
true` after `synthesized`, written only when true: the result passes in
memory, through its last slot, past the keyword collector, which a
lowered call's `result` operand addresses
(`FunctionDeclaration::byref_result`, upstream's `hasMemoryOnlyResult`).
An initializer passes its result so when its struct does not declare
`RegisterPassable` or it raises, and otherwise returns the value. Its body
binds `self` to the slot after its arguments: the trailing parameter of a
`byref_result` one, whose exits return nothing, and else a local the
exits return. The reader upgrades an older artifact's initializer
declarations and bodies to this form (`mir::upgrade_initializer_results`).
The package format moves to `mojito-package 358` (R3178).

Schema 1.288 adds a `call`'s `result: %rN`, written last and only when
present: the address of the storage the call passes as its callee's
`byref_result` argument, upstream's result slot (Signatures.cpp). From
`lower-memory` on, a direct call of an initializer whose `out self` stays
in memory passes one: its struct does not declare `RegisterPassable`, or
it raises (`mir::passes_result_slot`). The call's `dest` is then its
`None`, the callee's `out self` is bound to the slot, and the caller loads
the value after the call, past its error region when it raises
(`mir::pass_result_slots`); after elaboration, a slot whose instance
returns its result as a value is promoted back, the value stored into it,
as `LowerArgConventions` rewrites a call site. The verifier refuses a slot
passed in an unlowered body or to a callee returning its result as a
value, and a lowered call that passes none where its callee keeps its
result in memory. An older artifact's calls pass none. The package format
moves to `mojito-package 357` (R3084).

Schema 1.287 removes a declaration's `kw_variadic_index`: the keyword
collector binds the slot past the regular arguments and the positional
collector, as upstream's argument list places its pog, so the call layout
derives its place (`CallLayout::new`). The reader accepts the field in an
older artifact and ignores it. The package format moves to
`mojito-package 356` (R3070).

Schema 1.286 types a declaration's `ref` argument by its `!lit.ref<T,
o>`, as upstream's signature types it, and a `ref` receiver by
`receiver_ref` (*Declarations*); the declaration loses its `param_writes`
mask and `reference_binders` list, which the types answer. The reader
converts an older artifact's declaration: a `ref` argument whose
`reference_binders` entry names a binder is typed over it at that binder's
`mut=`, one the mask says writes and that names none is an untracked
mutable reference, and any other keeps its value type. The package format
moves to `mojito-package 355` (R3069).

Schema 1.285 removes a `fn` record's copy of its signature
(`param_types`, `owned_params`, `deinit_params`, `ref_params`,
`returns_reference`, `return_type`, `raises`, and `error_type`): a body
reads its signature from its declaration, as upstream's body reads it
from its generator (`mir::Signature`, `MirDeclarations::signature`). A
regular parameter is typed by the declaration, and the receiver and
collectors by their entry registers (a `!kgen.pointer` entry's pointee)
or, in slot form, their slots. A body no declaration declares (the module
initializer's) takes no parameters, returns `None`, and does not raise.
The verifier refuses a declared body whose `params` differ from the slots
its declaration declares or whose receiver or collector its entry does not
type, and an undeclared body that takes parameters
(`mir::signature_findings`). The reader still accepts the eight fields
before 1.285 and ignores them, refusing them from 1.285; a body of an
older artifact that kept parameters or a result without a declaration no
longer verifies, and must be re-emitted (R3147).

Schema 1.284 required a declared body's copy of its signature to be its
declaration's, the receiver and collectors typed by their entry registers
or slots; the syntax was unchanged (R3146).

Schema 1.283 gives an inlined op's location MLIR's call-site chain,
`callsite(callee at caller)`: a splice of a plain `@always_inline` or
automatically inlined callee keeps each op's own span and stacks the
call onto its outermost frame, written
`loc: callsite { callee: "sym", loc: loc {…}, caller: <loc or callsite> }`,
where `callee` is the inlined function's MIR symbol, `loc` the op's own
span in it, and `caller` the call's location, itself a `callsite` when
the call was inlined too. A `nodebug` or `builtin` callee's ops still
take the call's `loc`. An op never inlined keeps its `loc` record, so a
1.282 artifact reads unchanged.

Schema 1.282 gives each op its own location, as every MLIR op carries
one: an instruction record ends in `loc: loc { file, start, end }` when
the op lowered from source, the `loc` record without its `origin`. Lowering
locates each op at the statement or expression it lowers, a pass's
replacement ops take the location of the op they replace, and an inlined
body's ops take the call's (but see 1.283). An op that defines nothing (a `pop.store`, an
`atomic` store or fence, an `external_call` of `mjrt_free`, the lifetime
markers) is located as one that defines a register is. An op with no
source construct, such as a drop at a terminator, has no `loc`. The
reader takes an older artifact's ops as unlocated (R3145).

Schema 1.281 keeps a register's location and type only while its value
exists, as MLIR erases a value's location and type with the op defining
it: a function's `locations` name only registers an entry or an
instruction defines, and its `register_types` only registers something
defines or reads. The verifier rejects a stray entry
(`mir::verify`'s register-table rule), and every pipeline seam retires
them (`mir::retire_unnamed_registers`). A finished body's `registers`
count is one past the highest register it names
(`mir::trim_registers`). The syntax is unchanged; `load_artifact`
retires an older artifact's stray entries before it verifies, and the
reader alone keeps them (R3121).

Schema 1.280 gives an op that yields nothing no destination, as
upstream's op has no result: an `atomic` store or fence, an
`external_call` of a `void` callee (`mjrt_free`, `mjrt_abort`), and an
`llvm.intrinsic` with `_type=None` (`llvm.assume`, `llvm.donothing`,
`llvm.trap`). The three instructions write `dest` as `absent |
present(%rN)`, and the verifier requires it absent exactly for those
forms. Where the expression's `None` value is read, lowering writes a
`const none` after the op, as upstream installs the `None` parameter
value, and canonicalization erases it where nothing reads it, as it now
erases a side-effect-free op with no results. The reader reads an older
artifact's bare `dest: %rN` as present and moves the register of an op
that yields nothing into a `const none` right after it
(`upgrade_none_results`). The package format moves to `mojito-package
354` (R3120).

Schema 1.279 marks each value's lifetime in a stack allocation with an
op, as upstream's `LowerLIT` does: `pop.stack_alloc.lifetime.start {
values: [%rA, …] }` before a store defines the variable the allocations
hold, and `pop.stack_alloc.lifetime.end { values: [%rA, …] }` after the
point its value dies, each operand a `pop.stack_allocation` named once.
`pop.stack_allocation` loses its `lifetimes` and `ends` counts, which the
reader reads past in an older artifact, whose allocations then carry no
markers: `inline_cost` prices each marker op over a priced allocation,
one op whatever its operand count. The markers have the `ALLOCATES` and
the new `FREES` effects, so no pass drops one as dead, and every pass
that erases or splits an allocation erases or splits its markers. The
package format moves to `mojito-package 353` (R3119).

Schema 1.278 builds a construction of a type parameter, a pack element,
or a type a parameter expression denotes (`T()`, `Ts[i]()`, `FT()`,
`T(copy=x)`) as upstream's sema does: the `call.param` of the
initializer's `get_witness`, which takes no receiver, so `call.param`'s
`recv` is now `absent | present(%rN)`. The witness's type is the
constructed one and its destination's; its trait is the one declaring the
initializer among the type's bounds or the traits they refine,
`Defaultable` where only a conformance proves it, and `Copyable` for
`T(copy=x)`, whose `__init__(out self, *, copy: Self)` is
`"__trait_dispatch.__init__$ov$Self$kw$copy"`; its `args` are the
initializer's, the `copy=` source alone. The instructions
`type.construct` and `type.construct_expr` are gone: the reader reads an
older artifact's as that `call.param`, at its destination register's
type, naming the declaring trait among a type parameter's bounds or
`Defaultable` (`mir::upgrade_initializer_witnesses`), and an older
`call.param`'s bare `recv: %rN`. The elaborator and `inline-parametric`
fold the call at a closed type into the type's own construction
(`mir::construct_type_parameters`). The package format does not move: no
package holds MIR (R3117).

Schema 1.277 adds `call.param`, a call through a trait bound, as
upstream's `kgen.call_param` of `#kgen.get_witness<T, @Trait, "name">`:
its `callee` is `get_witness { type, trait, requirement }`, the receiver's
type through any reference, the trait declaring the requirement (the
bound the call was selected through or a trait it refines), and the
requirement's dispatch symbol, and its other fields are a `call.method`'s
but `method`, `resolved`, and `refined_bound`, which the witness replaces.
Lowering, the inliner, and `remove-unused-params` write each `call.method`
of a requirement some bound declares as a `call.param`
(`mir::call_resolved_methods`), and the reader so upgrades an older
artifact's. A `call.method` of a `def(...)` bound's `__call__`, or of a
dispatch symbol no bound declares, stays one. The package format does not
move: no package holds MIR (R3087).

Schema 1.276 adds the parameter-expression operator `rebind`, upstream's
`#kgen.param.expr<rebind, x> : T`, over the result type and `x`: the
``__mlir_op.`kgen.rebind` `` an `@always_inline("builtin")` body folds to.
It is `x` once `x` is a value at `T`, so a node is one the instance closes,
which the elaborator judges as it judges a value rebind. The package
format moves to `mojito-package 352` (R3025).

Schema 1.273 gives `pop.stack_allocation` the optional `ends` field
(`MirInstr::StackAllocation::ends`), written only when it differs from
`lifetimes`: how many `lit.var.lifetime.end`s `CheckLifetimes` places
in the storage, one per point the variable's value dies (a destruction
of the whole slot or a move out of it, as drop elaboration places
them), each ending whatever value reaches it, so it may be fewer than
the values the storage holds (each arm of an `if` overwriting it) or
more (one arm reading it while another overwrites it). `lower-memory`
counts it, and `inline_cost` prices each end apart from each start. An
older artifact reads it as `lifetimes`, one end per value. The package
format moves to `mojito-package 347` (R3006).

Schema 1.274 gives `comptime.assert` the optional `spliced` field
(`MirInstr::ComptimeAssert::spliced`), written only when `true`: a call
graph pass spliced the assertion in with its callee's body. A `comptime
if` arm that leaves drops such an assertion with the tail after the op
unjudged, as the pin judges only the tail's own assertions there. An
older artifact reads it as `false`. The package format moves to
`mojito-package 348` (R3017).

Schema 1.272 gives `pop.stack_allocation` the optional `lifetimes`
field (`MirInstr::StackAllocation::lifetimes`), written only when it is
not 1: how many values `CheckLifetimes` brackets in the storage, each by
a `lit.var.lifetime.start`/`end` pair, one per `var.store` that defines
the variable it holds, a reassignment included, but not an update in
place through a reference. `lower-memory` counts it, and `inline_cost`
prices each pair. An older artifact reads every allocation as holding one
value. The package format moves to `mojito-package 346` (R2998).

Schema 1.271 gives a struct record the optional `transparent_wrapper`
field (`MirStructDeclaration::transparent_wrapper`), written only when
true: the struct carries `@__transparent_wrapper`, which upstream's
`LowerLIT` replaces by its one field, so `inline_cost` prices creating one
and reading its field as no operation, and any other struct's as one
each. An older artifact, written when every register-passable struct of
one field was priced so, reads each struct of one field as one. The
package format moves to `mojito-package 345` (R3001).

Schema 1.270 makes a conformance test one proposition, as upstream's
`#kgen.type_conforms_to_trait` takes a type or a type list:
`conforms_pack` is gone, and a pack's test is a `conforms` over an
`operand_values` list, which the reader rejects before 1.270. A test over
a list of known elements is written as the `and` of one `conforms` per
element (`constraint_bool(true)` for none), as
`TypeConformsToTraitAttr::get` normalizes it, and a `param_pack_query`
whose query is `pack_conforms` is built the same way. An older
`conforms_pack { operand, trait }` reads as `conforms` over
`operand_values(operand)`, normalized as it loads, and a 1.270 artifact
naming `conforms_pack` is rejected (R1343). The package format moves to
`mojito-package 344`.

Schema 1.269 adds `pop.global_constant { dest, value }`
(`MirInstr::GlobalConstant`), upstream's `pop.global_constant`: the
`kgen_pointer` to a read-only copy of the closed constant `value`, laid
out once for the program at the element type of `dest`'s pointer.
`stack-reuse` makes one of an allocation that only ever holds a large
array constant (upstream's `optimizeReadOnlyMemory`); the verifier checks
that `dest` is a `kgen_pointer`, and the reader rejects it before 1.269
(R2073). The package format moves to `mojito-package 343`.

Schema 1.268 adds `lit.ref.pack.concat { dest, packs: [%rA, …] }`
(`MirInstr::ConcatRefPack`), upstream's `lit.ref.pack.concat`, the
`lit_ref_pack` of the concatenation of its operand packs' elements, which
a call builds when it mixes plain arguments and unpacked packs in one
`*args: *Ts` collector, and `kgen.struct.concat { dest, structs: [%rA, …] }`
(`MirInstr::StructConcat`), the literal struct `lower-lit` makes of it, as
`LowerLIT` makes a `kgen.struct.concat`. The elaborator expands a
`kgen.struct.concat` into `struct.extract`s and one `struct.create`, so
concrete MIR holds neither; the reader rejects both before 1.268 (R2897).
The package format moves to `mojito-package 342`.

Schema 1.267 gives a `try` upstream's variadic `exceptRegions`: a
`try` holds at least one handler (`TryOp::verify`), each with its own
error slot, arguments, and region, and a `try.raise` names the handler
it enters by index (`lit.try.raise`'s `$handlerIndex`). The `error`,
`handler_arguments`, and `handler` fields spell handler 0, and `handler`
is always `present`: a `try` nothing raises to holds the stub upstream's
`parseTryStmt` gives a `try`/`finally`, a region holding only
`unreachable {}`. A `try` with more than one handler adds
`extra_handlers: [handler { error, arguments, region }...]` after
`handler`, and a `try.raise` entering a handler other than 0 adds
`handler: N` after `label`; both are written only then. The reader
reads an older minor's `handler: absent` as the stub, keeping the
`try`'s `error` slot, and rejects `extra_handlers` before 1.267
(R2946). The package format moves to `mojito-package 340`.

Schema 1.266 adds the element path segments `element(N)`,
`element_expr(param-expr)` and `element_binder(N)`: upstream's
`#lit.origin.element` projection (`o._get_element[index]`), a direct
element of a tuple or variadic pack, at a closed index, at an `Int`
parameter only an instantiation decides, and at a `ref` contract's
binder index (R2903). The package format moves to
`mojito-package 339`.

Schema 1.265 adds `value.move { dest, value, constructor? }`, a move
of the owned register `value` into `dest` through the `__moveinit__`
`constructor` names, which `lower-memory` writes for a `var.use move`
of a symbolic type, or one naming a constructor, in a body it lowers
before the elaborator; the elaborator calls the constructor each
instance names, or reads `dest` as `value` when it names none, so
concrete MIR holds none (R2881). The package format moves to
`mojito-package 338`.

Schema 1.264 lets a template's `kgen.struct.gep` take its `index` as
a `ct_expr(...)`, the parameter `reflect[T].field_ref[idx]` or a
`comptime for` variable names, which the elaborator closes per
instance, as `pop.variant.bitcast`'s index already could (R2880). The
package format moves to `mojito-package 337`.

Schema 1.263 adds what `lower-memory` writes (R2867,
[`docs/memory-lowering-plan.md`](memory-lowering-plan.md) M2): a
function's `entry_registers`, the register each parameter binds, in
order; a `closure.make`'s `captured`, the registers holding the
addresses of the storage it captures; and an error slot (a raise
edge's, a `try`'s, or a function's) spelled `%rN`, the register
holding its allocation's address, beside the slot spelling `$vN`.
The package format moves to `mojito-package 336`.

Schema 1.262 adds upstream's lowered memory ops, which nothing emits
yet (R2866, [`docs/memory-lowering-plan.md`](memory-lowering-plan.md)
M1): `pop.stack_allocation { dest, name? }`, fresh storage for one value
of the element type of `dest`'s `kgen_pointer`, with the source name of
the variable it holds; `kgen.struct.gep { dest, container, index }`, the
`kgen_pointer` to field `index` (a decimal) of the struct `container`
addresses; `pop.load { dest, pointer }` and `pop.store { value, pointer
}`; `pop.variant.bitcast { dest, variant, index }`, the `kgen_pointer` to
alternative `index`'s payload; and `pop.variant.discr_gep { dest, variant
}`, the `kgen_pointer` to the tag, a `kgen_simd` of one `ui32` lane. The
package format moves to `mojito-package 335`.

Schema 1.261 adds the optional `index.multi_set` field `value_slot`,
written last: the position its `value` binds among the store's placed
operands when an index follows it, as a setter declaring a keyword-only
index after its value parameter (`__setitem__(mut self, i: Int, v: Int,
*, off: Key)`) binds `c[1, off=k] = v` as the call
`c.__setitem__(1, v, k)`. A store without it passes its value after its
indexes. The package format moves to `mojito-package 334` (R2842).

Schema 1.260 adds the optional binder field `keyword_only: true` to
`type_param`, `value_param`, and `origin_binder`: a parameter declared
after a bare `*` or a pack, which only a keyword argument binds
(`Pointer`'s `address_space`). A record without it is not keyword-only.
The package format moves to `mojito-package 333`, whose declaration
interfaces also drop a module alias's parameter spelling, since a
program's auto-parameterization reads a package struct's and alias's
checked parameters (R2819).

Schema 1.259 adds the origin tag `origin_of_param(id)`, upstream's
`origin_of(o)`: the origin of a place whose reference is at the binder
`o`, as a signature's `origin_of(x)` over a `ref[o] x` argument names
it. It is the storage `o` names wherever origins convert, but an
abstract associated application's arguments compare it apart from
`origin_param(id)`. The package format moves to `mojito-package 332`
(R2801).

Schema 1.258 adds the `TyArg` tag `origin_set_arg(origin)`: an
`OriginSet` parameter's argument, upstream's `!lit.origin.set` attribute,
where `origin_arg` is an `Origin` parameter's `!lit.origin<m>`. The two
compare apart, and any set converts to any other where two origins must
agree. An older artifact's `origin_arg` in a set slot reads as an origin;
the package format moves to `mojito-package 331` (R2809).

Schema 1.257 adds `variant.copy { dest, variant, index, constructor? }`:
fresh `Variant` storage of `variant`'s type holding alternative `index`,
its payload copied in place from `variant`'s by the `__copyinit__`
`constructor` names, or bit for bit where it names none, as an arm of
upstream's `_DefaultVariantStorage.__init__(copy=)` writes
`unsafe_write(copy=)` through `pop.variant.bitcast`. The elaborator
writes a copy of `Variant` storage whose copy runs code as a `variant.is`
switch over these, so concrete MIR copies no `Variant` storage by type.
The package format moves to `mojito-package 330` (R2835).

Schema 1.256 adds `struct.extract { dest, base, index }`, upstream's
`kgen.struct.extract`: element `index` of the literal struct `base` (a
`tuple`, or a `lit_ref_pack` as the struct of its element references),
its `index` a constant as `array.get`'s is. MIR lowering emits it for
`kgen.struct.extract` and `lit.ref.pack.extract`, which used to be a
`tuple_storage` `index.get`, and the elaborator for a pack's spread
elements. `struct.create` now also builds a literal struct, and
`lower-lit` makes each `lit.ref.pack.create` the `struct.create` of its
references, so concrete MIR holds neither `lit.ref.pack.create` nor an
`index.get`. The package format moves to `mojito-package 329` (R2832).

Schema 1.255 withdraws `uninit.make`, `uninit.take`, `uninit.destroy`,
and the `uninit_payload` projection, the operations of the
compiler-private `__UninitStorage[T]`: `MaybeUninit` holds upstream's
`!pop.array<1, T>` and works it through `unsafe_ptr()`, so nothing
reaches them. The checked `AddressOp::UninitStorage*` ops go with them.
An older artifact spelling one no longer loads. The package format moves
to `mojito-package 328` (R2623).

Schema 1.254 withdraws `variant.set` and `variant.replace`, and
`variant.take` loses `checked`: it moves the selected payload out
whatever the tag, as upstream's `_VariantStorage.unwrap` takes the
pointee. `Variant.unwrap` and `Variant.replace` test the tag and abort
in their library bodies, as upstream's do; `Variant.set` is upstream's
`self = Self(value^)`, and `unsafe_replace` takes the payload out and
assigns `Self(value^)`. The checked `VariantOp::Set` and
`VariantOp::Replace` go, and `VariantOp::Take` loses `checked`. An older
artifact spelling `variant.set`, `variant.replace`, or a checked
`variant.take` no longer loads; an unchecked take loads. The package
format moves to `mojito-package 327` (R2735).

Schema 1.253 withdraws `iter.init`, `iter.has_next`, and `iter.next`. A
`for` loop or comprehension always calls its iterable's `__iter__` and its
iterator's raising `__next__`, as upstream's `emitForStmt` does: the
checker's protocol now always names both (`IterationProtocol`'s `prepare`,
`next`, and `exhaustion` are required), and a loop over a homogeneous
variadic collector calls `VariadicList.__iter__`. An older artifact
spelling any of the three no longer loads. The package format moves to
`mojito-package 326` (R2732).

Schema 1.252 adds the op `external_call { dest, symbol, args }`,
upstream's `pop.external_call`: a call of the libc function `symbol`, a
row of the closed `mojito_types::ffi` table, over the loaded values
`args`, defining `dest` at the declared return type (`None` for a `void`
callee). MIR lowering writes a checked `external_call[...]` as this op,
where it was a `call` of the name `external_call` carrying the callee as
its first instantiated argument. The reader reads an older artifact's
such `call` as the op. The package format moves to `mojito-package 325`
(R2726).

Schema 1.251 adds the `pop` op `offset`, upstream's `pop.offset`: one
`kgen_pointer` operand moved by one `!kgen.scalar<index>` operand's count
of elements, defining a register of the pointer's type. MIR lowering
writes a checked `pop.offset` as this op, where it was the pointer
`binary add` over an untracked `Pointer`, and concrete verification
refuses a `binary` or `unary` over anything but lanes of one scalar or
SIMD storage type, or `Bool`. An older artifact's pointer `binary add`
still reads, and fails that verification when elaborated. The package
format moves to `mojito-package 324` (R2725).

Schema 1.247 writes a binder no argument decides as its declaration
reference, `ct_expr(param_decl_ref { … })`, as upstream's undecided
parameter is its `#kgen.param.decl.ref`, where it was a `ct_deferred`
slot. A reader reads an older artifact's `ct_deferred` in a value argument
as that reference, of an unrecorded kind, and rejects one anywhere else,
where no constant can hold it. `CtValue::Deferred` is gone, so the package format moves to
`mojito-package 299` (R2776).

A value argument is held as its parameter expression, a constant node
when closed, where it was a compile-time value wrapping a residual. The
text is unchanged, so the schema stays: a constant is written as its
value, a type node as `ct_type`, and any other residual as `ct_expr`, which
only a value argument reads. The package format, which serializes the
node, moves to `mojito-package 298` (R2768).

Schema 1.246 writes a value pack's list holding an element that is still a
parameter (`Scalar[dtype](…)` coefficients, `StringSpan` message packs, a
forwarded `SIMDLength` mask) as the list node, `ct_expr(param_list {
elements })`, where it was a `ct_tuple` holding `ct_expr` elements. A
reader reads an older artifact's tuple as the list it denotes, so one
holding a residual becomes the node. The package format moves to
`mojito-package 297` (R2767).

Schema 1.245 writes an open type list in a value argument, a pack bound
to types one of which is still a parameter, as the tabulation selecting
among them,
`ct_expr(param_list_tabulate { count, element: param_select { … } })`,
where it was a `ct_tuple` of `ct_type`s; a closed list is still the
`ct_tuple`. A reader reads an older artifact's `ct_tuple` of types as the
list it denotes, so an open one becomes the tabulation. The package format
moves to `mojito-package 294` (R2754).

A value argument holding a type that is still a parameter is that type's
node, `TypeShape`, where it was a closed `CtValue::Type`. The text still
writes and reads it as `value_arg(ct_type …)`, so the schema stays 1.245;
the package's binary encoding of the argument changes, and the package
format moves to `mojito-package 295`.

A package keeps, of the checker's compile-time call table, only each
builtin callable's folded body, under the callable's symbol
(`FoldedBuiltins`); an importer builds every other fact of a package
callable's entry from its lowered declaration. The text is unchanged, and
the package format moves to `mojito-package 296` (R2749).

Schema 1.244 removes the `kwargs` list of `index.multi` and
`index.multi_set` and a store's `value_keyword`, as upstream's `s[byte=i]`
and `a[k=i] = v` are the positional calls `s.__getitem__(i)` and
`a.__setitem__(i, v)`: a subscript passes one operand per slot of its
accessor's layout, a store's `value` last, and each contract argument's
source is the `positional` index of its operand. A reader rejects a 1.244
subscript that spells either field, skips an older one's empty list and
value name, reading an older store's `keyword(0)` value source as the
operand after its indexes, and rejects an older subscript passing a
keyword index. `type.construct` keeps its `kwargs`. The package format
moves to `mojito-package 291` (R2679).

Schema 1.243 removes the `kwargs` list of `call`, `call.method`, and
`call.indirect`, as upstream's call has no keyword operand: a call passes
one operand per slot of its callee's layout, the fill having placed each
keyword argument at the parameter it names. A reader rejects a 1.243 call
that spells `kwargs`, skips an older call's empty list, and rejects an
older call whose list is not empty, which has no positional reading
without binding it against its callee. `type.construct`, `index.multi`,
and `index.multi_set` keep their `kwargs`. The package embeds MIR text,
so its format moves to `mojito-package 290` (R2678).

Schema 1.242 removes a call's `conventions` list, as upstream carries none:
a call's conventions are its callee's declaration's, read at the parameter
each operand binds (a keyword operand's at the parameter it names), so
`call` and `call.method` write no `argument_convention` records, and
`call_argument` loses its `writes` field, which `param_writes` on the
callee's declaration answers. A reader rejects a 1.242 call that spells
`conventions`, and skips an older artifact's list and `writes`. The
checked argument records drop their `writes` bit, so the package format
moves to `mojito-package 289` (R2629).

Schema 1.238 gives a converted default its conversion's application:
`checked_construct`'s optional `arguments: [<ty_arg>...]`, one per binder
the converting constructor declares, over the binders of the declaration
holding the default, as the checker recorded them at the default's
conversion. Each call that takes the slot substitutes its own bindings
into them and passes them as the constructor call's `instantiated_args`,
as upstream's default is an expression whose call carries its own
parameter attributes. It is written only when non-empty. An older
artifact's default has none, and its call binds the constructor's struct
prefix to the parameter type's arguments, padding the constructor's own
binders with their placeholders. The package format moves to
`mojito-package 285`.

Schema 1.234 spells a `Pointer`'s provenance as upstream's
`Pointer[mut, T, origin]` arguments: the `pointer` record is
`pointer { element, origin, mutability }` (with `address_space` as before),
its `origin` an ordinary origin and its `mutability` the `mut` argument,
as a `ref` record spells its own. The record keeps the parts the type
holds, so a pointer round-trips unchanged; a reader rejects an origin no
pointer holds at its mutability (`Origin::canonical_pointer_parts`). The
`pointer_*` provenance records are gone; a reader of an older artifact
still reads them, as the `origin` field of an older `pointer` or
pre-1.222 `lit_ref`/`lit_ref_pack`, each as the origin and mutability it
names. The package format moves to `mojito-package 281` (R2585).

Schema 1.233 gives a `place.load` of a place ending at a `ref` field one
meaning: it loads the handle the field's slot stores, typed as the field
declares it, as upstream loads the field's `!lit.ref`, and the referent's
value is a `ref.read` of that handle. A whole `ref` binding's slot still
reads its referent. In 1.232 such a load whose destination was typed as the
referent (or untyped, which the reader inferred as the referent) read
through the stored handle instead; an older artifact's such loads are split
as it loads, into a load of the handle into a fresh register and a
`ref.read` of it into the original destination
(`call_addresses::split_stored_handle_loads`, after every other upgrade).
The syntax is unchanged. The package format moves to `mojito-package 280`
(R2582). (Removed in 1.241, with the `ref` field.)

Schema 1.232 gives a `ref.make` one meaning: a borrow of the storage its
place designates. A place ending at a `ref` field designates the field's
slot, so a `ref.make` of it is typed `ref (ref T)`, and the handle the field
stores is a `ref.read` of that borrow, typed as the field declares it, as
upstream loads a field's `!lit.ref`. In 1.231 a `ref.make` of such a place
whose destination was typed as the stored handle forwarded the handle
instead; an older artifact's such `ref.make`s are split as it loads, into a
fresh borrow of the slot and a `ref.read` of it into the original
destination (`call_addresses::split_stored_handle_forwards`, after every
other upgrade). The syntax is unchanged. The package format moves to
`mojito-package 279` (R2494). The `ref`-field half was removed in 1.241,
with the `ref` field.

Schema 1.231 gives a `param` type record the optional `trait_param:
binder {...}` after `callable_bound`, written only for an existential
`Some[Tr]` whose anonymous binder is bounded by a trait-valued binder
(`Tr: type_of(Writable)`), upstream's symbolic `ParamType` metatype: its
`bounds` hold that binder's declared trait set, which a substitution
binding the binder replaces with the trait it receives. An older record
has none. The package format moves to `mojito-package 275` (R2554).

A checked expression no longer carries a `contextual_base` attribute: a
leading-dot chain reaches the arena as the construction rooted at its base
type, so no `$contextual` node needs one. The package format moves to
`mojito-package 276` (R2568).

A checked unit no longer encodes declarations beside its nodes, and a
statement's mask no longer names a `declaration`: a declaration is its
statement node, whose op names what it declares and which holds the
binding and its type, as upstream's symbol is its op. The package format
moves to `mojito-package 277` (R768).

A spelled construction's `SpelledConstruction` adjustment names its
construction's node rather than carrying the construction's syntax, as an
op names its operand's value. No sealed node holds one, since the arena
hands off the construction in the sugar's place, but the adjustment's
schema changes, so the package format moves to `mojito-package 278`
(R2570).

Schema 1.230 gives a trait `requirement` record its parameters'
`defaults` after `param_types`, encoded as a `decl`'s are: the attribute a
call through the bound that leaves the slot out materializes, whatever the
witness declares, as upstream's requirement function type carries it. A
literal is its constant, a recorded conversion its `checked_construct`, and
any other default the `checked_evaluate` of its lifted
`$default$Trait.method$param` function. A requirement with a body holds
none, since its member's `decl` declares them; an older record reads every
slot as `absent`. The package format moves to `mojito-package 265` (R769):
a trait method op names its symbol, and a requirement declaring a
parameter default is a lowering unit of its own.

The package format moves to `mojito-package 266` (R2535): the checker
residue's module `def` results and the source parameters of a struct
record hold their annotations as the parsed expressions upstream keeps,
which the checker converts in its type context when it reads them, in
place of the converted type. The MIR schema does not change.

The package format moves to `mojito-package 267` (R2536): a `def`
function type and a `__generator_type` in the checker residue are their
own expression nodes, as upstream parses them, with their parameter
types and results held as annotation expressions. The MIR schema does
not change.

The package format moves to `mojito-package 268` (R2537): a result's
and a direct `ref` field's `ref[...]` in the checker residue is the
slot's convention (`ret_reference`, `Param::reference`) beside the
referent annotation, as upstream reads a result convention, rather than
a reference type. The MIR schema does not change.

The package format moves to `mojito-package 269` (R2538): a pack-spread
annotation (`*Ts`, `*Self.Ts`) in the checker residue is the spread
expression upstream parses, rather than a `*`-prefixed type name. The
MIR schema does not change.

Schema 1.229 completes a trait requirement's function type after its
`variadic_convention`, as upstream's trait declares it:
`receiver_convention`, its receiver's declared convention (`present(var)`
for `var self`, `present(mut)` for `mut self`, `absent` for a `read`
one), by which a call through the bound passes, borrows, or consumes its
receiver as a concrete call does by its callee's declaration;
`param_decls`, its own compile-time parameters as a `decl` spells them;
and `return_type`, its result over `Self`. An older requirement reads
them as `absent`, `[]`, and `NoneType`. The package format moves to
`mojito-package 264` (R758): a trait's checked method op holds its
requirement's checked signature, recorded at the trait's method sites,
and a default no longer holds its own.

Schema 1.228 gives a `struct` record its optional `provided_defaults`, the
inherited defaults an own member provides, which its methods' overload
sets count: every inherited default is a stub of its conformer in the
check's overload prescan, so a spelled method sharing a default's name is
an overload and its symbol spells its signature (`S.write_to$ov$…`). The
package format moves to `mojito-package 263` (R2217): a struct's checker
residue no longer leaves its overload sets to its spelled methods alone, a
trait's `DefaultShape` holds no syntactic overload key, and a module type
alias's lowered part no longer records its spelling.

The package format moves to `mojito-package 261` (R2215): a trait's
checker residue records each default's signature as its trait's method
(`DefaultShape::signature`, over the member's `_Self` binder) in place of
its callable type, a trait default's lowering unit is its trait's shell
holding that method (`UnitKind::TraitMember::index`), and its lowered
declaration takes a receiver. The MIR schema is unchanged.

The package format moves to `mojito-package 258` (R2490): a struct's
interface residue carries the fields its declaration marks `ref`
(`StructInfo::ref_fields`), which decide a field's read-through and its
fieldwise parameter's `ref` convention. The MIR schema is unchanged.
(Removed in 1.241, with the `ref` field.)

The package format moves to `mojito-package 256` (R2468): a packaged
method's checked signature carries its custom receiver type under
`@__allow_legacy_custom_self_type` (`CheckedSignature::receiver`, the
`MethodReceiver` annotation site), and its interface residue keeps it for
call resolution. The MIR schema is unchanged: a receiver parameter's type
was already spelled per function.

Schema 1.216 gives the types `pointer`, `kgen_pointer`, and `lit_ref` an
optional `address_space` field, upstream's `AddressSpace` parameter of
`Pointer[T, origin, address_space=...]`, `!kgen.pointer<T, as>`, and
`!lit.ref<T, origin, as>`: a known space's number, or a template's
`ct_expr(...)` over an `AddressSpace`-valued binder. It is omitted for the
generic space `0`, so every older type reads unchanged. Two pointer types
in different known spaces are distinct, and only a `pointer.bitcast` moves
an address between them. The package format moves to
`mojito-package 244`.

Schema 1.215 adds the `pop` op `pointer_to_index`, upstream's
`pop.pointer_to_index`: one `kgen_pointer` operand's address as a
`!kgen.scalar<index>`, the storage of an `Int`. The checked handoff records
upstream's pointer `__mlir_op`s as their op (now `MlirOpKind::Pointer`),
which MIR lowering writes onto `pointer.convert`, `pointer.bitcast` (now
also between two `kgen_pointer`s), the pointer `binary add`, this op,
`ref.read`, and `ref.write`. The package format moves to
`mojito-package 243`.

Schema 1.207 adds two origin spellings a struct's origin argument can
hold, as upstream's `_mlir_origin` attribute can: `origin_projected { base,
path }`, an interior or subtree projection over an origin binder or the
receiver, and `origin_unsafe_any { mutable }`, the unsafe-any origin, which
an older artifact spelled `origin_untracked`. A `PointerOrigin` is a view of
an origin plus its mutability (`PointerOrigin::parts`/`from_parts`), so its
own spellings are unchanged. The package format moves to `mojito-package
235` (R2209).

Schema 1.206 orders a struct instance's arguments by its declared
parameter list, as upstream's `!kgen.struct` attributes are: each origin
binder's `origin_arg` sits at its binder's position among the binders an
instance holds, every declared parameter but an origin's `mut=` binder,
where an older instance carries its origins as a tail after its type and
value arguments (`B[o: ImmOrigin, T: Copyable]` at `Int` is `B[origin_arg(…),
type_arg(Int)]`, not `B[type_arg(Int), origin_arg(…)]`). A closure
storage's captured origins still follow its binders, its declared list
naming no binder for them. The verifier rejects an instance of a struct
declaring an origin binder that holds other than one argument per such
binder, each origin in place; a static call's spelled receiver stays
exempt. A struct record no longer carries
`origin_params`: an instance's origins are keyed by its declared origin
binders. A 1.168–1.205 artifact's `origin_params` naming an id its
`param_decls` declares no origin binder for reads as an infer-only origin
binder after the rest, and every older instance's origin tail moves into
place at load (`nested::upgrade_struct_instance_arguments`). The package
format moves to `mojito-package 234` (R762).

Schema 1.205 gives a call's `instantiated_args` a value for every
parameter its callee declares, as upstream's call op holds one attribute per
declared parameter: each origin binder's solved origin (`origin_arg`) and
each `mut=` binder's mutability (`ct_bool`, or a read of the caller's
`mut=` binder that decides it, an implicit `self_is_mut` among them) in
place beside the type and value binders' solutions, a construction's
struct prefix included; the caller's instance closes such a read, as
upstream's call reads the caller's implicit `self_is_mut`. The verifier rejects a
call whose solved arguments bind any other list. A call in an older
artifact, whose solved arguments bind the argument view, is widened at load,
each origin binder's slot `origin_unbound` and each `mut=` binder's
deferred; since R2639 the verifier rejects those placeholder slots, so
such an artifact loads but does not verify. The package format moves to `mojito-package 233`, a call's
recorded instantiation holding the whole list (R2350).

The same schema's verifier also rejects an empty `instantiated_args` on a
`call`, `call.method`, or `call.indirect` whose callee declares parameters,
and a non-empty one on a call naming an instance, which declares none
(R2627): a call carries its callee's application, and an instance is its
generator already applied. A subscript call still carries none. Text that
leaves a generic callee's application out is rejected, not upgraded; no
schema bump was needed, since the field was already written.

Schema 1.204 gives every call its callee's whole declared parameter list,
origin binders and their `mut=` binders in place, as upstream's call op
holds one attribute per declared parameter: a `call.method`'s,
`call.indirect`'s, and subscript call's `param_decls` is the selected
callee's or generic callable contract's whole list, and the verifier
compares it with that list (a `call`'s, which carries none, binds its
declaration's). An explicit origin argument (`f[ImmStaticOrigin, 3]()`) is
a `param_arg` named by its origin binder, with no register. A call's
`instantiated_args` still bind the list's argument view (R2350). A call
in an older artifact, whose `param_decls` is the argument view, is given
its callee's whole list at load. The package format moves to
`mojito-package 232`, a selected call's contract holding the whole list
(`CheckedCallContract::param_decls`) (R2349).

Schema 1.203 adds an optional `writes: true` to the
`argument_convention` and `call_argument` records: the slot's declared
contract writes through the caller's place — a `mut`, `var`, or `deinit`
parameter, or a `ref` whose declared origin is statically mutable
(`DeclarationEffect::param_writes`'s rule). The loan check reads a recorded
`ref` as a write only where it is set, so a `ref` whose mutability the
callee infers (`ref x: T`) lends a mutable actual as a shared read, a trait
requirement's slot included, with no declaration to consult. The writer
emits the field only when it is set; an absent field reads as `false`, and
in an artifact before 1.203 as the convention's exclusive access (a `mut`,
`ref`, `var`, or `deinit` slot writes). The package format moves to
`mojito-package 228` with it (R2244). (Removed in 1.242, with the
`argument_convention` record.)

Schema 1.202 drops the operand place fields of every call-shaped
instruction, as upstream's `lit.call` names no storage beside its
operands: `call`, `call.indirect`, and `call.method` lose `arg_places`
and `kwarg_places` (and `call.indirect` its `callee_place`, `call.method`
its `recv_place`), `type.construct` loses `kwarg_places`, `index.get` its
`base_place` and `index_place`, `index.multi` its `object_place`,
`arg_places`, and `kwarg_places`, and `index.multi_set` its
`receiver_place`, `arg_places`, and `value_place`. An operand its callee
takes by address is the `ref.make` of the caller's storage, the only
record of it (`mir::OperandAddresses`); one passed by value names none. A
1.202 artifact naming one of those fields is rejected as an unknown
field. The reader still requires them of an older artifact and keeps them
beside the IR, in `mir::LegacyOperandTables`, for the load-time upgrades
of artifacts older than 1.200 alone. The package format is unchanged, as
no package holds MIR (R2191).

Schema 1.199 passes a `def(...)` bound's callee to its `__call__`
requirement call as an immutable `ref.make` of the callee's place (the
reference a place holding one stores), as upstream's requirement call takes
a `!lit.ref` of its `read self`; the verifier requires that reference
wherever the call keeps the callee's place. Struct declarations drop
`mut_self_methods`, which only the VM's receiver write-back read: a 1.199
reader rejects the field, and reads and drops it below 1.199. An older
artifact's bound calls are addressed as it loads
(`bound_calls::upgrade_bound_receivers`, over the receiver places the
reader kept aside). The package format moves to
`mojito-package 224` with it (R2254).

Schema 1.198 passes a by-address operand whose retained place holds a
reference (a `ref` field, a `ref` binding's slot) as that reference: a
`ref.make` of the `ref` field's place typed as the stored reference, which
forwarded it until schema 1.232 split it into a borrow of the slot and a
`ref.read`, or of the binding's slot through itself, rather than a value
read through it. The verifier's rule requiring a reference at a `mut` or
`ref` slot covers these operands. The syntax is unchanged. An older
artifact's such operands are forwarded as it loads
(`call_addresses::upgrade_stored_handles`, over the operand places the
reader kept aside). The package format moves to
`mojito-package 223` with it (R2187).

Schema 1.197 adds an optional `by_address: true` to the
`argument_convention` and `call_argument` records: the callee receives that
argument's storage, not a value, because its parameter is declared `mut` or
`ref`, or is a `read` whose declared type (before the call's substitution)
the check did not prove register-passable, upstream's `!lit.ref` argument.
Lowering forms the argument's `ref.make` from it. The writer emits the field
only when it is set; an absent field, as in every artifact before 1.197,
reads as `false`. The package format moves to `mojito-package 221` with it
(R2245). (The `argument_convention` record was
removed in 1.242.)

Schema 1.196 adds an optional `conventions: [argument_convention
{ source, convention }, ...]` to `call` and `call.method`: the effective
convention the selected callee binds each source argument by (`source` is
`positional(N)`, indexing `args`, or `keyword(N)`, indexing `kwargs`;
`convention` is `option<convention>`), as upstream's call carries each
operand's convention in its callee's type. A call that records no checked
binding omits it, as does every artifact before 1.196; the loan check then
classifies a retained place by the callee's declaration. The package format
moves to `mojito-package 220` with it (R1931). (Removed in 1.242: the
declaration answers for every call.)

Schema 1.195 adds `pointer.bitcast { dest, value }`, upstream's
`pop.pointer.bitcast`: `Pointer.unsafe_bitcast[U]()` retypes a `pointer`'s
element with its address and origin unchanged. The package format moves
to `mojito-package 219` with it, when a checked `PointerConvert` records
whether it is that bitcast (R221).

Schema 1.193 makes a raise edge's `error` the slot the instruction writes
its error into when it raises, `present(raises { type, flag: %rN, error:
$vM })`, as upstream's throwing `lit.call` takes the slot
`findNearestErrorSlot` returns as its `ByRefError` argument (R1438): the
enclosing `try`'s error slot, the function's, or, when the error converts
to the error type its context raises, a slot of its own (`$edge_error<N>`)
that the error region reads with a `move` `var.use` and converts into the
nearest. The error region's `then` region opens with an
`ownership.mark_initialized` of the slot, which `lower-lit` erases, and
raises through it with nothing stored. The flag stays the instruction's
one raise-edge result. An older edge's error register is upgraded as it
loads: the edge writes a fresh `$edge_error<N>` slot, and its error
region opens by marking that slot initialized and moving it into the
register, which the region's old body stores on.

Schema 1.192 passes every `mut` or `ref` argument of a `call` or resolved
`call.method` that binds by its callee's declaration as a reference to the
caller's storage, a `ref.make` of the place the call retains, as upstream's
`lit.call` takes a `!lit.ref` operand; the verifier rejects a value there
(R1920). The syntax is unchanged. An older artifact's calls are upgraded as
it loads (`call_addresses::upgrade_call_operands`, over the operand places
the reader kept aside): each by-address operand its
contract binds becomes a reference, as lowering forms it, and an
argument no contract binds (a requirement call over a pack element's
receiver) becomes one where it reads back a `ref.make` of its retained
place or loads a memory-only one.

Schema 1.190 adds the type `any_struct(type)`, upstream's struct metatype
`AnyStruct[S]`, the type of a struct type read as a value (R2115). It is
compile-time only: no concrete register, slot, or signature holds one.

Schema 1.189 gives `closure.make` an `arguments` list after its
`captures`: the compile-time arguments a bracket bound to a generic nested
`def`'s own parameters (`var f = inner[1]`), naming that instance's
closure as `function_instance` names a function's (R71). The elaborator
names the instance, so concrete MIR holds an empty list; an older
artifact's `closure.make` carries none.

Schema 1.188 lets a function symbol carry the compile-time arguments a
bracket bound, upstream's symbol reference to a specialization
(`run[twice[4]]`, a default `= twice[4]`, `S[twice[3]]`, a callable pack's
element): `ct_func_symbol { function, arguments }` and
`default_symbol { function, arguments }` beside the positional forms, which
still name a function itself (R2110). The elaborator names the instance, so
concrete MIR holds only the positional form. The package format moves to
`mojito-package 216`.

Schema 1.187 names every compile-time argument by the declaration it
binds: a `param_arg`'s `name` is the declared parameter's (each element of
a pack names the pack), written positionally or by keyword alike, and the
list is in the callee's declaration order, as upstream's call op holds one
attribute per declared parameter (R2122). No consumer binds an argument by
its position any more, so a `param_arg` whose `name` is `absent` binds no
declaration (an erased origin argument), and an older artifact's positional
argument carrying a register is rejected at load. A call through a callable
contract or a trait requirement names the contract's declarations; the
elaborator renames them to its witness's by position, as a conformance
maps a requirement's parameters to its witness's. The package format moves
to `mojito-package 215`, the checked call's declared parameters now naming
their declarations (`CheckedParameter::declaration`).

Schema 1.186 adds the parameter declaration `origin_binder`, upstream's
origin parameter (`o: Origin[mut=m]`, `o: OriginSet`) declared in place in
its list (R761). The check's struct parameter list holds one per origin
parameter, its `mut=` binder an ordinary infer-only `value_param`, and
every binder's `slot` is its declared position, origin parameters counted.
A `generic_func` type's `decls` hold the whole declared list, an
`origin_binder` per origin parameter (R2126), and so do the lists MIR
lowers: a struct row's `param_decls`, a function's or method's, and an
initializer's struct prefix (R2127). A call's `param_decls` stayed its
callee's argument view, without the origin binders and their `mut=`
binders, until schema 1.204; an artifact written before
R2127, whose declarations hold that view, still loads, since every
positional reader takes the view of a declaration's list. The package
format moves to `mojito-package 212`, and to `mojito-package 231` when
its declarations hold the whole lists and every struct row is projected
from its lowered declaration (R2127).

Schema 1.185 withdraws the compile-time value `ct_marker` (an elaborator
classification of a name: `marker_local`, `marker_type`,
`marker_tuple_origin`, `marker_applied`), which no compiler phase has
produced since the comptime value rewrite was removed (R2114). An older
artifact holding one, or a pre-1.5 deferred slot spelling one (`$local`,
`$type`, `$applied`, `$tuple-origin:…`), no longer loads. The package
format moves to `mojito-package 211`.

Schema 1.184 adds the compile-time value `ct_func_symbol("symbol")`,
upstream's `#kgen.func.symbol<@symbol>`: a thin function's symbol bound
to a callable-typed parameter, which joins generic identity (a struct
instance `S[seven]`, a callable pack's list, a callable binder's
binding). It replaces `ct_string` at a callable-typed slot, which only
concrete MIR held; an older artifact's string there reads as a string.
The package format moves to `mojito-package 208` (R92).

Schema 1.183 adds the instruction `kgen.source_loc { dest, inline_count,
location }` (R1979), upstream's `kgen.source_loc{inlineCount}`: the
`(line, column, file)` `Tuple` of the call site `inline_count` frames out
along `location`, its call-site chain, innermost first, each a `site {
path, start, end }` naming its file by path. `inline_count` is a constant,
a parameter constant in a template body. The inliner extends the chain;
the driver resolves each op to constants after the post-elaboration
pipeline, so a run-time body holds none. The package format moves to
`mojito-package 207`.

Schema 1.182 adds the parameter-expression operator `load_from_mem`
(R1990), upstream's `load_from_mem`: the value its operand, a reference
into compile-time memory, designates. A compile-time call of a callable
returning a reference (`l[0]`, `t.__getitem_param__[0]()`) is its
`apply` at the reference, read by the operator. Over a frozen reference
(`ct_store_to_mem`) it folds to the referent, so concrete MIR holds no
node. The package format moves to `mojito-package 206`.

Schema 1.181 adds the optional field `fastmath` to `binary`, `pop`, and
`simd.cast` (R1600): upstream's `fastmathFlags` attribute on the
`pop.add`, `pop.sub`, `pop.mul`, `pop.fma`, or `pop.cast` the instruction
computes, a constant (`ct_mlir_attr("#pop.fmf<contract>")`, or a
template's `ct_expr(...)`) written only when the op has one. The package
format moves to `mojito-package 205`.

Schema 1.180 adds the type `kgen_address_simd { width }` (R1520),
upstream's KGEN vector of addresses `!kgen.simd<width, address>`, with
`simd`'s width slot. The package format moves to `mojito-package 204`.

Schema 1.179 adds the field `receiver: option(type)` to the constant
`function_instance`: a static of a parametric struct read as a value names
the struct instance it is read through (`P[Int].st`, `Self.gst[3]`), as
upstream's symbol reference names the struct's specialization and the
method's together, and the elaborator binds the struct's parameters from
it (R1794). An older artifact's constant carries none. The package format
moves to `mojito-package 203`.

Schema 1.178 removes the `Error` type tag, the builtin callee `Error`,
and the methods `$write_formatted` and `$write_repr_formatted` (R1938):
`Error` is the bundled library struct `std.builtin.error.Error`, an
ordinary nominal record over its `_error` `String`, constructed by its
declared initializers, and every value writes through its declared
`write_to` and `write_repr_to`. A raise of a string stores the `Error`
its checked `@implicit` conversion built. The checked adjustments
`InvertedWrite` and `InvertedReprWrite` go with them, so the package
format moves to `mojito-package 202`.

Schema 1.177 removes the `DType` type tag and `checked_dtype` (R1936):
`DType` is the bundled library struct `std.builtin.dtype.DType`, an
ordinary nominal record over one `kgen_dtype` field. A `DType` value is
the `ct_struct` of that field, `ct_dtype(name)` and the `dtype(name)`
constant are only the `#kgen.dtype.constant` attribute, typed
`kgen_dtype`, and a run-time `DType` default is a `checked_evaluate`. The
package format moves to `mojito-package 201`.

Schema 1.176 adds the parameter-expression operators `simd_cmp_eq`,
`simd_cmp_ne`, `simd_cmp_lt`, `simd_cmp_le`, `simd_reduce_and`, and
`simd_reduce_or` (R1574): `pop.cmp` over two `!kgen.simd` storages, a
`bool` mask (`gt` and `ge` are `lt` and `le` over swapped operands), and
`pop.simd.reduce_and`/`reduce_or` of a mask, a `Bool`, which `SIMD`'s
builtin comparison members fold to. The package format moves to
`mojito-package 200`.

Schema 1.175 adds a struct record's optional `register_passable` field
(R1524): whether the struct declares `RegisterPassable` or
`TrivialRegisterPassable` unconditionally, decided on the template before
the elaborator decides an instance's conditional `declared` rows, so an
instance of a conditionally register-passable struct still answers no.
An older artifact's answer is decided from its `declared` rows and traits
when it is read. The checked struct declaration gains the field, so the
package format moves to `mojito-package 199`.

Schema 1.174 removes the value-less `StringLiteral` atom (R1861): a
string literal's type always carries its text, as upstream's
`StringLiteral[value]` does, so every literal register is the
`struct_type` application 1.134 introduced, and the reader rejects a bare
atom. An older artifact's register row may still spell one; the reader
gives that register the text of the `string` `const` defining it, as 1.172
does a numeric literal's, and rejects a bare row no such `const` defines.
The compiler's type encoding loses the value-less variant, so the package
format moves to `mojito-package 197`.

Schema 1.173 adds `checked_construct`'s optional `parameter` field
(R1964): the constructor parameter a converted default's numeric literal
materializes at (`literal.materialize` plus `struct.create`) before the
converting constructor runs, as upstream converts a written conversion's
literal source. It is written only when present; an older artifact's
default has none and passes its literal unconverted. The checked
adjustment `ConversionSourceLiteral` joins it, so the package format moves
to `mojito-package 196`.

Schema 1.172 removes the value-less `IntLiteral` and `FloatLiteral` atoms
(R1849): a numeric literal's type always carries its value, as upstream's
`IntLiteral[value]` does, so every literal register is the `struct_type`
application 1.152 introduced, and the reader rejects a bare atom. An older
artifact's register row may still spell one; the reader gives that
register the value of the literal `const` defining it, and rejects a bare
row no literal `const` defines.

Schema 1.171 lets a `literal.materialize` target be a multi-lane or
symbolic-width `kgen_simd` storage (R1836), as `#pop.int_literal_convert`
is typed at `Self._mlir_type` at any width: the converted lane fills every
lane, and an `IntLiteral` into a `bool` vector is rejected. An implicit
literal conversion at a vector is that conversion plus `struct.create`,
where it was a `simd.make` splat of the unconverted literal; older
artifacts read unchanged.

Schema 1.170 types `literal.materialize`'s `target` at a `kgen_simd`
storage only (R1837), as upstream's `#pop.int_literal_convert` and
`float_literal_convert` attributes are typed at `!pop.simd`: an `Int`,
`UInt`, `Float64`, or `Scalar[dt]` value is a `struct.create` over the
conversion, and the verifier rejects a `SIMD` struct target. An artifact
below 1.170 whose target is a `SIMD` struct reads as the conversion into a
fresh register typed at the struct's storage, located where the old
destination was, followed by `struct.create` of the old destination; it
verifies only when it declares `SIMD`, as every emitted artifact does.

Schema 1.169 types a parameter expression's `cast_from_builtin` at
`Int`'s `!kgen.scalar<index>` storage (R1835), as upstream's
`pop.cast_from_builtin[_type=!kgen.scalar<index>]` is typed, and
`cast_to_builtin` takes that storage: an `Int` operand is its
`param_field` `_mlir_value`. `Int(mlir_value=i)` over an `index` is a
`param_struct_value` of `Int` whose `_mlir_value` is the cast, spelled
`param_apply` of `$scalar_from_storage` when no call spells it. An
artifact below 1.169 whose `cast_from_builtin` records `meta_value(Int)`
reads as that struct value.

With schema 1.169 the checked adjustments `SplatScalar` and
`SimdFromLength` are withdrawn (R1843): a scalar splatted into a vector and
a `SIMDLength` converted to one are calls of `std.simd`'s declared
`@implicit` initializers, recorded as any other `ImplicitConversion`. The
MIR schema is unchanged; the package format moves to `mojito-package 195`.

Schema 1.168 adds a struct record's `origin_params: [origin_param(N)...]`
(R1875): the id of each explicit origin parameter, in the order an
instance's origin arguments follow its `param_decls`-aligned prefix, so a
member template naming the struct's own origin (`Span`'s `IteratorType` is
`_SpanIter[T, origin_arg(origin_param(2))]`) binds it from an instance's
arguments, as upstream's substitution binds a struct's origin parameters.
It is written only when the struct has one; an older artifact reads as
having none. The package format moves to `mojito-package 194`. Schema
1.206 retires the field (see above).

Schema 1.167 withdraws the constraint a compile-time test carried beside
its `Bool` value (R1905): `comptime.if` holds `values: [<constant>...]`,
one per arm, and `comptime.assert` `value: <constant>`, each a `bool`
constant or the `param` constant of a `Bool` parameter expression, the one
`i1` attribute upstream's `hlcf.comptime.if` and `kgen.param.assert` take.
Both fields are required, and `conditions`/`condition` are unknown fields.
An artifact below 1.167 still reads: each test's written value where
present, else the value its constraint spells (a connective's
`not`/`Cond`, a comparison's `infix`, a conformance or pack proposition's
node, `x == True` the value `x`), and an artifact error for a condition no
parameter expression spells. The checked `ComptimeCondition` adjustment
carries the value alone and `InstanceAssertion` its value and message, so
the package format moves to `mojito-package 193`.

Schema 1.166 makes a pack query's `pack` an operand, as upstream's
`pop.variadic.size` and `TypeList` queries take their pack: a `param-expr`
that is the pack binder's `param_decl_ref` in a template, or the list a
substitution bound it to (`ct_tuple` of the elements) once one does, so
`inline-parametric` keeps the `Bool` value of a test over a callee pack it
binds. The reader decides by the field's shape, not the minor: a
`binder { owner, slot, name }` record (1.6 through 1.165) reads as the
reference to that binder, of the meta the artifact declared it with (a
type pack's `meta_param_list(meta_type)` when the binder is declared later
or not at all), and below 1.166 a bare symbol reads as an unbound reference
of that spelling. The package format moves to `mojito-package 192`.

Schema 1.165 adds the method `$write_repr_formatted`, the representation
twin of `$write_formatted`, which an intrinsic receiver's `write_repr_to`
(`DType`, `Error`) lowers to; the builtin callees `String` and `repr` are
gone, since both are library code. The package format moves to
`mojito-package 190`.

Schema 1.164 adds the types `ui8`, upstream's MLIR builtin `ui8`, and
`kgen_dtype`, upstream's `!kgen.dtype`, and the `pop` ops `dtype.to_ui8`
and `dtype.from_ui8` between them. `builtin.cast` also converts between
`ui8` and a `UInt8`'s `!kgen.scalar<ui8>` storage, and a `kgen_dtype`
register holds the `dtype` constant. The package format moves to
`mojito-package 189`.

The package format moves to `mojito-package 191` with the schema
unchanged (R1904): the checked `InstanceAssertion` adjustment carries its
assertion's `Bool` parameter value beside the constraint, which MIR emits
as its `comptime.assert`'s `value`.

Artifacts are UTF-8, use LF logical newlines, end in exactly one LF, and contain
no byte-order mark. The header is followed by one artifact record:

```text
artifact {
  features: [],
  files: [],
  structs: [],
  decls: [],
  functions: []
}
```

Version 1.0 defines no capabilities, so `features` is canonically `[]`.
`MirProgram::invariant_errors` is deliberately absent: findings are a local
verifier result, never trusted artifact input.

## Lexical Grammar

The notation below is EBNF. Literal punctuation is quoted.

```text
digit       = "0" … "9" ;
hex         = digit | "a" … "f" ;
uint        = "0" | ("1" … "9"), { digit } ;
sint        = [ "-" ], uint ;
bare        = ("A" … "Z" | "a" … "z" | "_"),
              { "A" … "Z" | "a" … "z" | "_" | digit } ;
tag         = bare, { ".", bare } ;
string      = '"', { scalar | escape }, '"' ;
escape      = '\\"' | '\\\\' | '\\n' | '\\r' | '\\t' |
              '\\u{', hex, { hex }, '}' ;
symbol      = bare | string ;
reg         = "%r", uint ;
var         = "$v", uint ;
block       = "bb", uint ;
file-id     = "file", uint ;
list        = "[", [ value, { ",", value }, [ "," ] ], "]" ;
record      = tag, "{", [ field, { ",", field }, [ "," ] ], "}" ;
field       = bare, ":", value ;
option      = "absent" | "present", "(", value, ")" ;
```

Spaces, tabs, and newlines separate tokens. `#` begins a comment through the
next LF outside a string. Comments are accepted but canonical output emits none.
Keywords listed by `mir::text::RESERVED_WORDS` cannot be bare symbols.

Strings contain Unicode scalar values. Canonical output escapes quote,
backslash, LF, CR, and tab with their short forms, every other control scalar as
lowercase `\u{hex}` without leading zeroes, and leaves other scalars literal.
This grammar is independent of Mojo source literals. Symbols use a bare spelling
only when `mir::text::is_bare_identifier` permits it; otherwise they use a
string.

All lists are ordered and length-delimited by brackets. `absent`, `present(x)`,
empty lists, empty strings, `none` values, and zero are distinct.

## Canonical Ordering and Identities

- `%rN`, `$vN`, `bbN`, and `fileN` preserve their numeric identities. A parser
  must not renumber them.
- File records are sorted by `(path, module)` and assigned dense IDs from zero.
- Struct and function declarations are sorted by their `name`/`lowered_name`
  symbol bytes. Struct fields and function parameters remain declaration-ordered.
- Functions retain `MirProgram::functions` order; names must be unique.
- Blocks retain vector order and must be densely named `bb0..bbN`.
- Numeric maps (`var_types`, `reg_types`, locations) are sorted by numeric key.
- Sets and semantic maps are sorted by their serialized key. Origin unions and
  capture sets use their already-canonical semantic order.
- Record fields appear in the order specified here. A version 1.0 canonical
  emitter never omits a required field, even when it is empty or false.
- These ordering rules bind the emitter. A parser requires the dense `fileN`
  and `bbN` identities but otherwise accepts record fields and unordered
  tables in any order; reprinting restores the canonical order.

Each region, a `try`'s `body`, `handler`, and `orelse` included, introduces a new local `bbN` namespace; its one block is `bb0`.

## Source Files and Locations

```text
file {
  id: file0,
  path: present("src/main.mojo"),
  module: present("main")
}

loc { file: file0, start: 10, end: 14, origin: present($v0) }
```

Paths and modules may independently be `absent`. Offsets are unsigned UTF-8 byte
offsets into the named source when it is available; source contents are not part
of the artifact. `start <= end` is required. A register location is either
`absent` (generated/no source) or `present(loc {...})`; `(0, 0)` is an ordinary
source range, not a synthetic sentinel. An op's location (schema 1.282) is
its instruction record's trailing `loc` field, the record without `origin`,
or a `callsite` record of such records for inlined code (schema 1.283),
and an op with none omits the field. `SyntaxId` is omitted because occurrence
identity has already been resolved before MIR.

## Declarations

### Struct declarations

```text
struct {
  name: Box,
  fields: [field { name: value, type: Int }],
  param_decls: [],
  explicit_destroy_message: absent,
  explicit_destructors: [],
  explicit_destroy_declared: false,
  explicit_destroy_fields: [],
  conformances: [],
  declared: [],
  associated_types: [],
  parameterized_associated_types: [],
  associated_values: []
}
```

`explicit_destructors` contains `destructor { name: symbol, raises: bool }`
records sorted by name: every named `deinit self` method the struct
declares, whether or not the struct is `Deinitable`. A struct that is not
`Deinitable` carries an explicit-destruction obligation:
`explicit_destroy_message` is `present` with its message (the
`@explicit_destroy` text when `explicit_destroy_declared` is `true`, else
the default message), and `explicit_destroy_fields` lists each direct field
whose type carries its own obligation as `field { name: symbol, struct:
symbol }`, sorted by name. A `Deinitable` struct's message is `absent`, its
`explicit_destroy_declared` `false`, and its `explicit_destroy_fields`
empty. Schema 1.41 added the last two fields and widened
`explicit_destructors` to every struct; a 1.40 or older artifact reads as
undeclared with no obligated field. `provided_defaults` (schema 1.228,
written only when non-empty) lists `provided_default { name: symbol,
arity: N }` records, in the order the struct reaches them: each inherited
trait default an own member provides, the stub upstream's struct declares
and drops once its signatures resolve, which the struct's method overload
sets still count. `associated_types` contains
`associated_type { name: symbol, type: type }` records sorted by name,
`parameterized_associated_types` the minor-46 records sorted by name, and
`associated_values` contains `associated_value { name: symbol, value:
param-expr }` records sorted by name. `origin_params` (schemas 1.168
through 1.205 only, written only when non-empty) lists the id of each
explicit origin parameter as `origin_param(N)`, in the order of an
instance's origin tail after its `param_decls`-aligned prefix.
`register_passable: true` (schema
1.175, written only when true) says the struct declares
`RegisterPassable` or `TrivialRegisterPassable` with no condition,
directly or through a refining trait: upstream's declaration-level
register-passability, decided on the template, which every instance keeps.
`transparent_wrapper: true` (schema 1.271, written only when true) says
the struct carries `@__transparent_wrapper`, which upstream's `LowerLIT`
replaces by its one field; an older artifact's struct of one field reads
as one.

A struct that declares a parameterized compile-time value member (`comptime
get[idx: Int]: Int = Self.values[idx]`) carries
`parameterized_associated_values: [parameterized_associated_value { name:
symbol, params: [param-decl...], value: param-expr }, ...]` after
`associated_values` (schema 1.80), sorted by name: upstream's generator,
its body over the struct's binders and its own `params`, every one in
declaration order. The elaborator answers a `param_type_member` read with
arguments (`T.get[0]`) from it, binding the read's arguments to `params`
by position, so elaborated MIR carries none. An older artifact, or a
struct that declares none, omits the field.

A struct that owns a lifecycle member carries `members: [member { name:
symbol, symbol: symbol }, ...]` after `associated_values` (schema 1.65):
its member table, sorted by name, then symbol, naming the function that
is its `__deinit__`, `__copyinit__`, or `__moveinit__`. A concrete struct's
table also names each full instance, never the generator a call names
without its unused arguments, of every other special method
or trait requirement its type reaches
(`mir::MirDeclarations::reached_from_type`), keyed by the template's method
spelling with any overload qualifier (`__eq__$ov$Self`), so a generic or
overloaded member has several entries. A drop, copy, move, display, hash,
or other such dispatch of a value runs the member the table names, never
one composed from the struct's name. MIR lowering records a template's
declared lifecycle members (`S.__deinit__`); the elaborator records each
concrete struct's instances, so an owner-less member shared by every
instance of its struct (`DBox.__deinit__$mono`, `WBox.write_to$mono`)
appears in each instance's table. The concrete verifier reports a table
naming a function the program does not define, a key that is no
lifecycle member nor reached from the struct's type, or a second entry for
a lifecycle member.
The writer omits the field when it is empty, the reader takes an absent
field as empty.

A struct carries `module: "<dotted path>"` (schema 1.138), the module
that declares it (`std.collections.list`, an entry module's file stem),
which qualifies its name in `reflect[T].name()`. The writer omits the
field when it is empty, the reader takes an absent field as empty.

A struct that declares a conformance to a trait with method requirements
carries `witness_tables: [witness_table { trait: symbol, witnesses:
[witness { requirement: symbol, member: symbol }, ...] }, ...]` after
`members` (schema 1.89), as upstream's struct conformance carries its
witness table: one table per declared conformance, sorted by trait, each
entry keyed by the requirement's dispatch symbol
(`__trait_dispatch.__len__$ov$SelfRead`) and naming the template member
that satisfies it, a written method or a synthesized trait default, its
parents' requirements included. A call through a bound whose receiver
`inline-parametric`'s substitution made the struct names the member its
table records. Elaborated MIR carries none, which the concrete verifier
checks. The writer omits the field when it is empty, the reader takes an
absent field as empty.

### Function declarations

```text
decl {
  lowered_name: add,
  param_names: [lhs, rhs],
  param_types: [Int, Int],
  defaults: [absent, absent],
  required: [true, true],
  variadic: absent,
  variadic_convention: absent,
  variadic_index: absent,
  kw_variadic: absent,
  kw_variadic_convention: absent,
  positional_only: absent,
  keyword_only: absent,
  param_decls: [],
  has_receiver: false,
  receiver_convention: absent,
  param_conventions: [absent, absent],
  return_type: Int,
  returns_reference: false,
  raises: false,
  error_type: absent,
  ref_params: [false, false]
}
```

The parameter names, types, defaults, required mask, conventions, and reference
mask have equal lengths. A `ref` argument's type is its `!lit.ref<T, o>`
(`ref { referent: T, origin: …, mutability: …, address_space: … }`), as
upstream types the argument: its origin is the binder or origin its clause
names (a bare `ref x`'s implicit `x_is_origin`), and its mutability the
clause's, `mutability_param(m)` under a `mut=` binder `m`. A call's operand
for it is still a reference to the caller's storage; the body's parameter
holds the value type `T` (`FunctionDeclaration::value_ty`). Variadic conventions are independent of the fixed
parameter list. Indexes use runtime ABI slot numbering. The keyword
collector has no index: it binds the slot past every other, as upstream's
argument list places its pog. Receiver presence and
convention are separate because a plain receiver has an absent convention.
A nested function's `enclosing` names the declaration it is nested in; the
verifier's binder scope for its body is its own `param_decls` and
`region_binders`, then each enclosing declaration's, then the struct of the
outermost method.

A declaration may end with `inline: always`, `nodebug`, `builtin`, or
`never` after `region_binders` (schema 1.61): the inline level its
`@always_inline`, `@always_inline("nodebug")`, `@always_inline("builtin")`,
or `@no_inline` decorator names, as upstream's function op records it. The
writer omits the field for `automatic`, the level of an undecorated
function, and the reader takes an absent field as `automatic`; any other
spelling is an error. A package record carries the level beside the rest of
the declaration (package format 65).

A declaration may end with `receiver_ref: ref { referent: Self, … }` after
`synthesized` (schema 1.286): a `ref` receiver's `!lit.ref<Self, o>`, as
upstream types argument 0, its origin and mutability those its clause
names, as a `ref` argument's type holds them. The writer omits it for every
other receiver. Whether an argument writes through its caller's place (a
`mut`, `var`, or `deinit` one, or a `ref` whose type is statically
mutable) and the mutability a `ref` argument's handle has are read off
these types (`FunctionDeclaration::writes`, `handle_mutability`).

A declaration may end with `byref_result: true` after `synthesized`
(schema 1.289): its result passes in memory, through its last input, the
slot after the keyword collector, which a lowered call's `result`
operand addresses; its `return_type` is that slot's type, and its body
returns nothing. The writer omits the field for a result returned as a
value.

A declaration may end with `synthesized: true` after `inline` (schema
1.70): the compiler synthesized the function for a struct that declares
none, as upstream synthesizes a `__del__`, `__copyinit__`, and
`__moveinit__` for a struct without one (`S.__deinit__(deinit self)` with
an empty body, `S.__copyinit__(out self, *, copy: Self)` and
`S.__moveinit__(out self, deinit existing: Self)` storing each field of the
source into `self`'s; all `nodebug`). The writer omits the field for a
function the source declares, and the reader takes an absent field as
false. A package record carries the flag beside the rest of the
declaration, and a package unit may be a struct's synthesized destructor
(package format 67), copy constructor, or move constructor (package format
68).

Abstract dispatch requirements (`__trait_dispatch.*`) have no concrete declaration record;
a `__trait_dispatch.*` method's parameter contract is its trait requirement's (minor version 48).
Their complete `subscript_call`, `call.method` (a generic `for` loop's call of
`__trait_dispatch.__next__$ov$`), or stored `func`/`generic_func` callable
contract at the instruction is the declaration of record and must be
verified before the elaborator resolves the call through the receiver's
witness table.

## Functions and Blocks

```text
fn {
  name: add,
  registers: 3,
  vars: 2,
  var_names: [lhs, rhs],
  params: 2,
  var_types: [var_type { var: $v0, type: Int },
              var_type { var: $v1, type: Int }],
  register_types: [reg_type { reg: %r0, type: Int }],
  locations: [reg_loc { reg: %r0, location: absent }],
  blocks: [
    bb0 {
      instructions: [var.use { dest: %r0, var: $v0, mode: copy }],
      terminator: return { value: present(%r0) }
    }
  ]
}
```

Counts are explicit and checked against referenced identities. A body's
signature — its parameter types and conventions, its result, and its
raising effect — is its declaration's `decl` row (schema 1.285), and
`params` counts the slots that declaration declares, receiver and
collectors included. Register types are explicit and are not re-inferred
from mnemonics.

A function with a `ref` binding carries `ref_bindings: [$vN, ...]` after
`params` (and `entry_registers`) (schema 1.224), ascending: the slots that hold a
reference their reads go through, upstream's `!lit.ref`-valued bindings.
The binding position decides membership, never the slot's type. The
verifier requires a binding to be typed as a reference; a `ref`-typed
slot that is no binding holds a `!lit.ref` value.

A raising function carries `error_slot: $vN` after `error_type` (schema
1.108): the local slot its raises out of the function store their error
into before `error_return`, upstream's error argument. It holds nothing
on entry, the error at each `error_return`, and nothing at a `return`, so
drop elaboration destroys an error a `finally`'s `return` overrides. The
verifier requires the field exactly when `raises` is true.

A generic body may carry `removed_params: [param_id { owner: "f", slot: 0 },
...]` between `locations` and `blocks` (schema 1.60): the function's own
compile-time parameters and, for a method, its struct's, or a nested
function's enclosing declarations' parameters, sorted by owner and slot, that the pre-elaboration pass
`remove-unused-params` (upstream's `RemoveUnusedParams`) found its body and
signature never read, which the elaborator leaves out of an instance's
identity. The writer omits the field when it is empty, as it is on every
concrete function, and the reader takes an absent field as empty. The
verifier takes each removed binder out of the body's scope and reports a
removed parameter the body still reads. A package does not encode it: a
package holds its bodies before the pipeline that computes it.

Such a body may also carry `callee_removed_params: [callee_params { callee:
"leaf", params: [param_id { owner: "leaf", slot: 0 }] }, ...]` right after
`removed_params` (schema 1.62): each callee whose removed parameters
`removed_params` discounted a forward to, with those parameters, and each
nested body it names that removed a parameter, sorted by callee. Upstream's
`RemoveUnusedParams` rewrites such a call without the arguments; Mojito
keeps the call, so the verifier reads the body with those arguments, and
the instructions that only computed them, dropped
(`mir::without_removed_forwards`), and a named nested body reading only
what its listed removals keep, before it checks `removed_params`. The
writer omits the field when it is empty, the reader takes an absent field as
empty, and a package does not encode it.

Such a body may also carry `removed_args: [$v0, ...]` right after
`callee_removed_params` (schema 1.64): the parameter slots its body uses
only to drop a value whose drop runs no code, ascending, which
`remove-unused-params` found unused (upstream's `identifyUnusedArguments`).
Its `removed_params` are those the body reads with these arguments gone
(`mir::without_removed_arguments`), and the elaborator instantiates that
reduced body for a direct call, which passes no argument for them, and the
full body, keeping every parameter, for any other use. The verifier reports
a listed slot the body uses otherwise. The writer omits the field when it is
empty, the reader takes an absent field as empty, and a package does not
encode it.

Such a body may also carry `callee_removed_args: [callee_args { callee:
"fa", args: [$v0] }, ...]` right after `removed_args` (schema 1.66): each
callee whose removed arguments the body's `removed_args` and
`removed_params` relied on dropping a forward to, with those arguments,
sorted by callee. Upstream's `RemoveUnusedParams` rewrites such a call to
the clone without them; Mojito keeps the call, so the verifier reads the
body with their operands, and the instructions that only computed them,
dropped (`mir::without_removed_argument_forwards`) before it checks
`removed_args`. The writer omits the field
when it is empty, the reader takes an absent field as empty, and a package
does not encode it.

## Values, Types, and Semantic Records

Lowercase tags below are reserved canonical spellings. A nullary tag is written
as a bare word; a positional payload uses parentheses; named payloads use a
record.

### Constants

`Const` is one of `int(sint)`, `float(bits_hex)`,
`int_literal(decimal)`, `float_literal(exact)`, `bool(true|false)`,
`string(string)`, `function(symbol)`, `function_instance { function:
symbol, arguments: [ty-arg, ...], receiver: option(type) }` (schema 1.116;
`receiver` 1.179), a generic function's value at the compile-time arguments
its bracket bound, or a parametric struct's static at the struct instance
it is read through, which the elaborator
rewrites to its instance's `function` and concrete MIR never holds, `none`,
`param(param-expr)` (schema
1.20), a parameter expression read as a runtime value — a pack's
`length`, membership, or conformance — which a generator carries, the
elaborator folds per instance, and concrete MIR never holds, or
`value(ct-value)` (schema 1.27), a closed `ct_simd` or `ct_struct`
parameter value read at runtime, or `uninitmem` (schema 1.86),
uninitialized memory of the register's type, which may be copied, stored,
and dropped but never read as a concrete value. Concrete `float` stores the
exact IEEE-754 binary64 bits as 16 lowercase hex digits. `IntLiteral` uses
arbitrary-precision decimal. `FloatLiteral` uses its canonical exact spelling
and may never round through host `f64`: `-0.0` for negative zero, `{n}.0` for
an integral value, and the reduced `{numer}/{denom}` rational otherwise —
compile-time folding produces exact non-decimal rationals such as `1/3`, so an
exact decimal form does not exist in general. A parser accepts a non-reduced
rational; reprinting reduces it.

`CheckedConst` uses `checked_int`, `checked_float`, `checked_bool`,
`checked_string`, or `checked_none` with the same fidelity rules, plus
`checked_construct { target, arg }` for an
implicit-conversion default (schema 1.173 adds an optional
`parameter: <type>`, the constructor parameter a literal `arg`
materializes at, and schema 1.238 an optional `arguments: [ty-arg, ...]`,
the conversion call's compile-time application), and `checked_evaluate("function")` for a
default lowered as a function. Schema 1.43 adds the applied form
`checked_evaluate { function, arguments: [ty-arg, ...] }`: the function's
own compile-time parameters, in declaration order, written over the
binders of the declaration holding the default, as a conformer's trait
default wrapper reaches its trait member's default. Concrete MIR carries
only the positional form.

`CtValue` uses `ct_int`, `ct_uint`, `ct_index` (schema 1.124), `ct_float_bits`, `ct_int_literal`,
`ct_float_literal`, `ct_bool`, `ct_string`, `ct_tuple`, `ct_list`, `ct_dict`,
`ct_set`, `ct_dtype`, `ct_simd`, `ct_struct { name, fields }`, `ct_type`,
`ct_trait([trait, ...])` for a trait or a `&` composition of
traits used as a value (schema 1.76), `ct_kgen_string("text")` for a
string literal's KGEN string, its `value` parameter (schema 1.79),
`ct_mlir_attr("text")` for an untyped `` __mlir_attr.`text` `` (schema 1.132),
`ct_pop_array { element, elements: [value, ...] }` for a `#pop.array`
attribute of type `!pop.array<len, element>` (schema 1.137),
`ct_generator { params, body }` for a generator, upstream's `#kgen.gen`:
a parameterized `comptime` declaration read unapplied, its body naming its
own parameters and nothing else (schema 1.112),
`ct_func_symbol("symbol")` for a thin function's symbol, upstream's
`#kgen.func.symbol` (schema 1.184), and
`ct_func_symbol { function, arguments }` for a specialization of one, its
bracket's arguments in declaration order (schema 1.188),
`ct_expr(param-expr)` for a residual
parameter expression,
`ct_deferred(binder)` for a slot whose value arrives later and which is no
part of generic identity (schema 1.185 withdrew `ct_marker`). A deferred
slot names the binder whose slot it fills by a `binder { owner, slot, name
}` record. It means one of two things: a binder a type leaves undecided
(a struct instance's `mut=` slot nothing decides yet), or a callable-value
parameter the VM reifies, which no current checker path writes. In a
call's `instantiated_args` the verifier rejects a `ct_deferred` slot, and
an `origin_unbound` one, as a placeholder the elaborator cannot substitute
(R2639), a `__copyinit__` or `__moveinit__` call's application included.
So is either placeholder nested in an argument's own type (`T = Span[mut,
Int, _]`), at any depth.

`ct_pointer { offset: int, slots: dangling | [ct-value | absent, ...] }`
(schema 1.39) carries frozen memory. `absent` is an uninitialized slot;
`dangling` is a pointer without an allocation, distinct from `[]`, a live
zero-length allocation. Offsets count elements and can be negative. The
checked pointer type supplies the element layout when a backend allocates
and writes fresh storage. Nested pointers and strings are recursive values.

`ct_store_to_mem(ct-value)` (schema 1.56) carries a frozen reference into
compile-time memory, upstream's `#lit.store_to_mem`: the value it reads.
A backend thaws it as a fresh compile-time memory slot holding that value;
it has no run-time form.

`ct_none` (schema 1.144) is the `None` value of upstream's `!kgen.none`
type, which a `NoneType` parameter also holds, inside a `ct_struct` of
`NoneType` too. A backend thaws it as the `None` value.

`ct_removed_arg` (schema 1.63) is a struct argument that mentions a
parameter its instance's generator removed, upstream's `_REMOVED_ARG`. It
stands in a value or a type slot of a concrete struct type
(`Box$mono$V_REMOVED_ARG`), whose declared fields read no erased argument;
the verifier treats that type as agreeing with every instance of the same
template that matches its other arguments. It has no run-time form.

### Parameter expressions

A parameter expression is typed and canonical
(`docs/notes/param-expr-attributes.md`). Operands print in canonical order, a
declared parameter by its owner symbol and slot, a signature binder by depth
and index; no address or process-local key is written.

```text
param_constant(ct-value)
param_constant  { value: ct-value, type: meta }
param_decl_ref  { owner: "symbol", slot: N, name: symbol, type: meta }
param_index_ref { depth: N, index: N, type: meta }
param_expr      { op, type: meta, operands: [param-expr...] }
param_identical { left, right }
param_conforms  { subject, trait }
param_trivial   { lifecycle, subject }
param_type_shape(type)
param_origin    { origin, type: meta }
param_select    { elements: [type...], index }
param_list_get  { list, index }
param_list_tabulate { count, element }
param_list_concat { lists: [param-expr...] }
param_list      { elements: [param-expr...] }
param_field     { base, name: symbol, type: meta }
param_reflect   { subject, query }
param_type_member { subject, name: symbol, args: [param-expr...], type: meta }
param_pack_query { pack, query }
param_apply     { function: "symbol", type: meta, args: [param-expr...] }
param_bind_params { generator, args: [present(param-expr) | absent...], type: meta }
param_struct_value { fields: [field { name: symbol, value: param-expr }...], spelling, type: meta }
```

A constant prints positionally when its type is the one its value spells,
and as the record (schema 1.191) when it is typed otherwise, as a typed
attribute keeps its type: a struct constant bound to a
`ParameterList[Int, values]` binder keeps that type, which `ct_struct` does
not spell.

`param_list_get` is an element of a parameter list that is still a parameter
(a pack element). `param_list_tabulate` and `param_list_concat` (schema 1.29)
are lists computed from packs still open, upstream's `param_list.tabulate`
and `param_list.concat`: the list of `count` elements whose element `i` is
`element` with its index bound to `i`, which `element` names as
`param_index_ref { depth: 0, index: 0 }` of the tabulation's own binder, and
the elements of `lists` in order. `param_list` (schema 1.246) is a value
pack's list of its elements, upstream's `#kgen.param_list<[…]>` attribute,
when one of them is still a parameter: a list of constants is the
`param_constant` tuple and a list of types the tabulation. Its meta-type is
`meta_param_list` of its elements' one meta-type, or the tuple of theirs
when they differ. `TypeList.reverse()` is a tabulation and
`TypeList._concat[...]()` a concatenation. Such a list is the one argument
of a struct type that spreads it (`Tuple[*Ts.reverse()]`), a
`dependent_parameter` whose expression has the meta-type
`meta_param_list(meta_type)`. A trait-valued parameter (`meta_value(any_trait(...))`)
is the element type of the raw list it bounds (`TypeList`'s `values:
param_list(dependent_parameter(Trait))`), also a `dependent_parameter`. `param_field` is a field of a struct-typed parameter value
that is still a parameter (schema 1.27), `param_reflect` a reflection query over a symbolic subject
(`is_struct()`, `field_count()`, `field_names()`, `field_types()`,
`field_index["name"]()`, `field["name"].T`, and, schema 1.138, the
`!kgen.string` type names `name()`, `name[qualified_builtins=True]()`, and
`base_name()`, and, schema 1.155, `_unqualified_type_name`'s
`unqualified_name()`), `param_type_member` a
compile-time value member of a symbolic subject type (`T.K`, schema 1.36),
applied to `args` when the member is parameterized (`T.get[0]`; schema
1.80, written only when non-empty), and `param_apply` a compile-time
application of a callable symbol, never folded (schema 1.14;
`docs/notes/param-expr-attributes.md` §Register types). Only the elaborator
below MIR evaluates one; a 1.37 artifact's `evaluated` field is read and
dropped (schema 1.38). `param_bind_params` (schema 1.112) is upstream's
`#kgen.bind_params`: a generator still a parameter (`G[3]` over `G:
__generator_type[Idx: Int] Int`) bound to `args` in its parameters'
order, `absent` leaving a slot unbound. Its `type` is the generator type's
result once every slot is bound, else the generator over the open slots.
Binding a `ct_generator`, or a `param_type_member` read unapplied, folds
when the node is built, so concrete MIR holds none. `param_struct_value`
(schema 1.122) is the struct value a builtin `__init__`'s call folds to:
two with equal `fields` are one value whatever their `spelling`, a
`param_field` of one is the field, and the elaborator answers it by
running its `spelling`, so concrete MIR holds none.

`op` is one of `add`, `mul`, `neg`, `sub`, `div`, `floordiv`, `mod`, `pow`,
`shl`, `shr`, `and`, `or`, `xor`, `eq`, `lt`, `le`, `bool_and`, `bool_or`,
`bool_xor`, `cond`, `dtype_to_ui8` (schema 1.146), `store_to_mem`
(schema 1.147), `load_from_mem` (schema 1.182), or `simd_cmp_eq`, `simd_cmp_ne`, `simd_cmp_lt`,
`simd_cmp_le`, `simd_reduce_and`, `simd_reduce_or` (schema 1.176), or `rebind`
(schema 1.276). `meta` is `meta_value(type)`, `meta_type`,
`meta_tuple([meta...])`, `meta_list([meta...])`,
`meta_set([meta...])`, `meta_dict([meta_entry { key, value }...])`, or
`meta_param_list(meta)`. A pack query's `pack` (schema 1.166) is the
`param-expr` list it queries: the pack binder's `param_decl_ref`, or the
list a substitution bound it to. Its
`query` is `pack_length`,
`pack_conforms(symbol)`, `pack_predicate { predicate, all }`,
`pack_contains(param-expr)`, or `pack_index_of(param-expr)` (schema 1.31:
upstream's `_get_type_index[element, *Ts]()`, the first position of the
element type in the pack, else `-1`).

Parsing re-enters the canonicalizing constructors, so a parsed expression is
canonical whatever order the text spelled its operands in, a bad arity or
operand domain is a diagnostic at the expression, and a `param_expr`'s recorded
`type` must be the type it builds to. An unknown or unbound parameter
(`param_hole`) never crosses into MIR and is rejected; every other form is
read back, a pack element and a reflection query included.

### Types

The complete `Ty` tag set is:

```text
Int UInt Bool Float64
None Never Infer Self
TypeType KgenString PopIntLiteral PopFloatLiteral KgenDeferred KgenTarget
index i1 ui8 kgen_dtype
func { environment, params, names, return_type, required, variadic,
       kw_variadic, positional_only, keyword_only, raises, error_type,
       conventions, ref_params, ref_return, transfers }
generic_func { environment, param_decls, params, names, return_type, required,
               variadic, kw_variadic, positional_only, keyword_only, raises,
               error_type, conventions, ref_params, ref_return, transfers }
overload([type...])
generator { params, result }
param { owner, slot, name, bounds, callable_bound }
assoc { base, member, arguments }
dependent_parameter(param-expr)
struct_type { name, arguments }
simd { dtype, width }
kgen_simd { dtype, width }
kgen_address_simd { width }
comptime_list(type) param_list(type) any_trait([trait...]) any_struct(type) trait_type([trait...])
tuple([type...]) runtime_pack([type...])
pop_array { size, element } variadic_pack(type) variant([type...])
lit_origin { mutable } lit_origin_set
pointer { element, origin, mutability }
kgen_pointer { element }
lit_ref_pack { elements, origin, mutability }
ref { referent, origin, mutability }
```

`Int`, `UInt`, `Bool`, and `Float64` are not types of their own: they are
the compact spellings of the library structs `SIMD[DType.int, 1]`,
`SIMD[DType.uint, 1]`, `Bool`, and `SIMD[DType.float64, 1]`, and any other
`SIMD` application keeps the compact `simd { dtype, width }` record. Every
other library struct is a `struct_type`.

`TyArg` tags are `type_arg`, `value_arg`, `origin_arg`, and
`origin_set_arg` (schema 1.258: an `OriginSet` parameter's argument). DTypes and all AST
operators/conventions use their lowercase source-independent enum names;
conventions are `read`, `var`, `mut`, `out`, `ref`, and `deinit`. A `simd`
slot is a dtype or an integer, or `ct_expr(<param-expr>)` for a lane still
symbolic, a width's expression the `SIMDLength` it holds (schema 1.126); the verifier keeps a symbolic slot out of every artifact, so that
form only serves lossless round trips, and a closed expression folds back to
the canonical concrete type on read.

`pop_array { size, element }` (schema 1.97) is upstream's fixed-size array
`!pop.array<size, element>`: `size` elements of one type, laid out at the
element's stride. `size` is a count, or `ct_expr(<param-expr>)` for an
`index` a template's parameter spells (schema 1.137), which elaboration
closes. A constant element projection (`[i]`) into one must stay below
`size`. `array.create` and `array.repeat` build one, and its constant is
`ct_pop_array`.

`param_list(type)` (schema 1.75) is upstream's raw parameter list
`!kgen.param_list<type>`, the type of `ParameterList`'s `values` parameter. It
types compile-time parameter declarations only: elaborated MIR rejects a
register, slot, or signature that holds one.

`any_trait([trait, ...])` (schema 1.76) is upstream's trait metatype
`AnyTraitType`, spelled `type_of(Trait)` in source: the type of a trait used
as a value, over its canonical trait set. Like `param_list`, it types
compile-time parameter declarations only.

`any_struct(type)` (schema 1.190) is upstream's struct metatype, displayed
`AnyStruct[S]`: the type of a struct type read as a value (`_ = Int`). It is
compile-time only, as `any_trait` is; a discard of one lowers to nothing.

`TypeType` (schema 1.77) is upstream's KGEN metatype `!kgen.type`
(`_MLIR.KGENTypeType`), the type of every type and trait, which the pin prints
`__TypeOfAllTypes`. It is compile-time only, as `any_trait` is; a type binder
it types records the bound `__TypeOfAllTypes`.

`KgenString` (schema 1.79) is upstream's KGEN string type `!kgen.string`, the
type of a `StringLiteral`'s `value` parameter, whose values are
`ct_kgen_string`. Since schema 1.135 it has a run-time form, which a native
backend lays out as a string literal's `{ data, len }` descriptor.

`KgenDeferred` (schema 1.132) is upstream's `!kgen.deferred`, the type of
an untyped MLIR attribute and of a function result returning one, whose
values are `ct_mlir_attr`. It is compile-time only, as `any_trait` is.

`PopIntLiteral` and `PopFloatLiteral` (schema 1.151) are upstream's
`!pop.int_literal` and `!pop.float_literal`, the types of an `IntLiteral`'s
and a `FloatLiteral`'s `value` parameter, whose values are
`ct_pop_int_literal(4)` and `ct_pop_float_literal(2.5)`, spelled as the
exact literal. Like `KgenDeferred`, they have no LLVM type.

`KgenTarget` (schema 1.136) is upstream's `!kgen.target`, the type of a
compilation target's attribute (`CompilationTarget._mlir_value`), whose
values are `ct_kgen_target`, spelled as the attribute
`#kgen.target<triple = "…", stdlib_plugin = "…", arch = "…", features =
"…", data_layout = "…", index_bit_width = N, simd_bit_width = N>`
(`stdlib_plugin` since schema 1.143). Like `KgenDeferred`, it has no
LLVM type: the VM holds one as an attribute value, and translation rejects
one a function signature or call still carries.

`ui8` (schema 1.164) is upstream's MLIR builtin `ui8`, what
`pop.dtype.to_ui8` gives and `pop.cast_to_builtin` gives from a `UInt8`'s
`!kgen.scalar<ui8>` storage; both backends hold it as that `UInt8`.
`kgen_dtype` (schema 1.164) is upstream's `!kgen.dtype`, the type of a
`#kgen.dtype.constant<…>` attribute, which both backends hold as its
one-byte code; a `DType` is held as this one field.

`i1` (schema 1.133) is upstream's MLIR builtin `i1`, what
`Bool.__mlir_i1__` returns and `pop.cast_to_builtin` gives from a `Bool`'s
`!kgen.scalar<bool>` storage. It is a register type of its own, which the
verifier never compares equal to a `Bool`; `builtin.cast` converts it to and
from that storage. Both backends store it as they store a `Bool`.

`kgen_simd { dtype, width }` (schema 1.129) is upstream's vector storage
`!kgen.simd<width, dtype>` (`!kgen.scalar<dtype>` at width one), the type of
a `SIMD`'s `_mlir_value` field and of `pop` op operands, with `simd`'s slots.
It is a type apart from the `simd` it stores, but both backends hold it as
that vector, and the verifier compares the two as one held representation:
`_mlir_value` reads the vector's register, and `mlir_value=` constructs the
vector from its storage.

`kgen_address_simd { width }` (schema 1.180) is upstream's vector of
addresses `!kgen.simd<width, address>`, LLVM's `<width x ptr>`: `width`
untyped pointers, the base-pointer operand of `llvm.masked.gather` and
`llvm.masked.scatter`. Its lane is KGEN's `address` dtype, which no public
`DType` names, so it is a type apart from `kgen_simd`. Both backends lay it
out as `width` pointers.

`kgen_pointer { element }` (schema 1.140) is upstream's raw address
`!kgen.pointer<T>` in the default address space, the field a `Pointer`
wraps (`Pointer[T, o]._mlir_type`), and `lit_ref { element, origin }`
(schema 1.140) upstream's reference value `!lit.ref<T, origin>`
(`Pointer[T, o]._mlir_lit_ref`), with a `pointer`'s origin vocabulary.
Both backends hold either as a `pointer`. The verifier compares two of a
kind by element, erasing origins as it does for a `pointer`, and takes a
`lit_ref` as a reference capability, as `ref.make` builds one.

Since schema 1.222 `lit_ref { referent, origin, mutability }` holds the
fields a `ref` holds, an `origin` beside its `mutability`; since schema
1.226 the writer spells it `ref`, and a reader takes `lit_ref` as that
record's alias.

`lit_ref_pack { elements, origin }` (schema 1.161) is upstream's
`!lit.ref.pack`, one `lit_ref` to each of `elements` under the one origin
(with its `mutability` since schema 1.222).
Both backends hold it as an aggregate of the elements' addresses, the
`!kgen.struct` of `!kgen.pointer`s upstream lowers it to.

`index` (schema 1.123) is upstream's MLIR builtin `__mlir_type.index`, what
`Indexer.__mlir_index__` returns and an `index` op computes over. Both
backends hold it as the `Int` a `builtin.cast` gives it from.

`generator { params: [param-decl...], result }` (schema 1.112) is
upstream's generator type `!kgen.generator`, spelled `__generator_type[Idx:
Int] Int`: the type of a `ct_generator` and of a parameter taking one. Its
`params` are its own binders, which `result` may name. It is compile-time
only, as `any_trait` is.

`trait_type([trait, ...])` (schema 1.78) is upstream's `TraitType`: a trait,
or a composition, used as a type, the type of every type conforming to its
canonical trait set. It is a raw list's element (`param_list(trait_type([AnyType]))`
is `!kgen.param_list<AnyType>`, a list of types) and is compile-time only, as
`any_trait` is.

`ParamDecl` is
`type_param { owner, slot, name, bounds, trait_param, callable_bound, default, infer_only, variadic, constraints[, keyword_only] }`
or
`value_param { owner, slot, name, type, default, callable_default, infer_only, variadic, constraints[, keyword_only] }`
or (schema 1.186)
`origin_binder { owner, slot, name, origin, mutability, infer_only[, lit][, mlir_origin][, keyword_only] }`,
an origin parameter whose `origin` is the source index an
`origin_param(int)` names it by and whose `mutability` is
`mut_fixed(bool)`, `mut_binder(binder { owner, slot, name })` (the sibling
`Bool` binder its `mut=` names), or `origin_set`. `lit: true` marks a
binder holding the raw `!lit.origin` attribute, and `mlir_origin` (schema
1.239) is the `origin` index of the raw sibling its `_mlir_origin=` names.
`keyword_only: true` (schema 1.260), written last in each record, marks
a binder declared after a bare `*` or a pack.
A variadic `value_param`'s `type` is the raw list `param_list(T)` the pack
binds (schema 1.113), and each value it binds has the element type `T`.
Callable defaults use `default_symbol` (positional, or the record
`default_symbol { function, arguments }` for a specialization, schema
1.188), `default_parameter`, or
`default_if { condition, then_value, else_value }`. A type parameter's
`trait_param` (schema 1.78; `absent` when an older record omits it) is
`present(binder { owner, slot, name })` when a trait-valued sibling bounds it
(`T: Tr`, upstream's `ParamType`), its `bounds` then that sibling's declared
trait set.

#### Binder identity

A binder's `owner` (a quoted declaration symbol) and `slot` (its position in
the declaration's parameter list) are its identity, exactly as in
`param_decl_ref`; `name` is its source spelling and carries no identity. A
`param` type names the binder it uses by the same two fields, so a use and its
declaration agree by identity, and two declarations that both spell `T` stay
apart. In a 1.1 artifact, whose binders carry only a spelling, every binder
spelled `n` reads as one identity per spelling (owner `$mir-1.1:n`, slot `0`),
which is what a 1.1 artifact meant. A `type.construct` without `owner` and
`slot` constructs the binder its destination register is typed by, when that
binder carries the spelling, and reads as a 1.1 binder otherwise.

A `where` operand or a callable default names its binder by a
`binder { owner, slot, name }` record. An operand no declaration binds — an
origin's mutability parameter, which is erased from its declaration's
parameter list, or an associated member's own parameter — is an unbound
reference: owner `$unbound:<name>`, slot `0`, identified by its spelling.

`GenericConstraint` is a prefix tree. Its tags map one-to-one to the public
variants: `with_message { condition, message }`, `conforms { operand, trait }`,
`pack_predicate { operand, predicate, all }` (whose predicate is
`predicate_trivial` or `predicate_alias`), `pack_contains { operand,
element }`, `trivial`, `eq`, `ne`, `lt`, `le`, `gt`, `ge`, `and`, `or`,
`not`, `constraint_bool`. Constraint operands are `operand_param`,
`operand_value`, `operand_type`, `operand_pack_length(constraint-operand)`
over the list it measures, `operand_values(constraint-operand)`, a type
list where a type or a type list may stand (a `conforms` over a pack's
element list), and `operand_expr(param-expr)` for an
arithmetic operand. A value parameter's
`default` and a `default_if` condition are parameter expressions.

### Schema 1.0

A 1.0 artifact spells a parameter expression as a name-only tree —
`ct_param(symbol)`, `ct_value(ct-value)`, `ct_neg`, and `ct_add`, `ct_sub`,
`ct_mul`, `ct_floor_div`, `ct_mod`, `ct_pow` as `{ left, right }` records — a
finite type selection as `dependent_index { elements, index }`, and both a
parameter reference and a deferred slot in value position as `ct_param`. The
1.1 reader translates these into the canonical graph and the writer never
emits them; in a 1.1 artifact they are errors.

A 1.0 name carries no type, so it resolves through the value parameters the
artifact declares (`value_param { name, type, ... }`, callable-valued ones
excluded). Exactly one declared type gives a typed reference. None gives a
deferred slot in value position, read as an unbound reference of that
spelling, and an error in expression position. Several
different declared types are an error that asks for a 1.1 re-emission: nothing
in a 1.0 reference chooses between them, and the reader does not guess.

### Origins and callable environments

Origin path segments are `field(symbol)`, `any_index`, `interior(symbol)`,
`interior_expr(param-expr)` and `interior_binder(N)` (schema 1.249: a tag
only an instantiation decides, a template's `StringLiteral` parameter
expression or a contract's binder index), `element(N)`,
`element_expr(param-expr)` and `element_binder(N)` (schema 1.266:
upstream's `_get_element[index]`, the same three operand forms over an
`Int` index), and `subtree`. Origins are `origin_param(id)`, `origin_of_param(id)` (schema 1.259:
upstream's `origin_of(o)` of a binder), `origin_self`,
`origin_place { root: $vN, path }`, `origin_union`, `origin_static`,
`origin_untracked { mutable }`, `origin_unbound`, `origin_immutable(origin)`
(a cast to `False`), `origin_mut_cast { base, mutable }` (schema 1.211: any
other mutability cast, `mutable` a boolean or `ct_expr`),
`origin_projected { base, path }` (schema 1.207: an interior, element,
or subtree projection over an `origin_param` or `origin_self` base,
upstream's `_get_owned_interior`/`_get_element`/`_subtree` over a binder),
and
`origin_unsafe_any { mutable }` (schema 1.207: upstream's
`Imm/MutUnsafeAnyOrigin`, distinct from the untracked origin). A `pointer`
record spells its `origin` argument as one of these and its `mut` argument
as a mutability (schema 1.234). Before 1.234 a pointer's provenance was one
pointer origin record, `pointer_place`, `pointer_param`, `pointer_self`,
`pointer_static` (the atom for `ImmStaticOrigin`,
`pointer_static { mutable: true }` for its mutable cast, schema 1.218),
`pointer_untracked`, `pointer_unsafe_any`, or
`pointer_union { members, mutability }` (schema 1.220: two or more concrete
origin members, `origin_of(a, b)`), which a reader still reads as the origin
and mutability it names; all fields of each record are required.

Mutability is `immutable`, `mutable`, or `mutability_param(binder)`, the
`Bool` binder that decides it (schema 1.250). Signature
origins are `sig_self`, `sig_param(index)`, `sig_bound(origin)`, `sig_static`,
`sig_untracked`, `sig_unsafe_any`, `sig_projected`, `sig_union`, `sig_infer`,
and `sig_carried(type)`. Signature
mutability is `sig_immutable`, `sig_mutable`, `sig_bool_param(index)`, or
`sig_infer`. A `RefSig` is `ref_sig { origin, mutability }`.

Capture access is `read` or `write`. A capture set is
`capture_set([capture_origin...])`. Callable
environments are `default`, `thin`, or `capturing(capture_set)`.

Every transfer, call argument, boundary, result adapter, iterator call, generic
instantiation, subscript call, closure capture, and capture access is a tagged
record containing all fields of its same-named checked/MIR structure in the
public field order. Enum variants use snake-case tags. No source AST expression,
span-keyed lookup, or inferred default is permitted in these records.

## Places, Loans, and Interior Metadata

```text
place {
  root: $v0,
  root_type: present(Box),
  projections: [
    projection { op: field(value), type: Int }
  ],
  type: present(Int),
  through: present($v1)
}

loan {
  place: place {...},
  mutable: false,
  interior: present(interior_origin {
    root: $v0,
    path: [interior(element)]
  }),
  shared: false,
  setup: false
}
```

Projection operations are `field(symbol)`, `index(%rN)`, `const_index(uint)`,
`variant(variant-index)`, `rebind` (schema 1.37), whose
type is the rebind's target, and `field_at(ct_expr(param-expr))` (schema
1.156), a template's field at a symbolic index. A `variant-index` (schema
1.31) is a known alternative's `uint`, or `ct_expr(param-expr)` in a
template: upstream's `_get_type_index[T, *Ts]()`, spelled
`param_pack_query { pack, query: pack_index_of(element) }`, which
elaboration closes per instance. The `index` fields of the `variant.*` instructions are
`variant-index` values too; concrete MIR holds only the `uint` form. Each projection pairs with its resulting
type, preserving `projection_tys`. Root and terminal types retain their explicit
optionality for compatibility MIR, although verified production artifacts
require them.

`MirPlace::through`, loan mutability, the shared flag of a `Pointer(to=place)`
alias loan, the setup flag of a call operand awaiting its read, interior roots/paths, destination domains, invalidation exceptions,
and capture accesses are semantic data even when the VM erases them. Verification must prove that a through slot is a compatible
reference capability, mutable loans do not recover unavailable permission, and
canonical interior identities agree with their executable place/reference
origin relationship.

## Instructions

Every instruction is `mnemonic { field: value, ... }`. Field names and order are
the `MirInstr` variant's public fields in `src/mir/ir.rs`; their values use the
schema types above. A located op (`MirOp::loc`) adds a final `loc: loc { … }`
field (schema 1.282). This table is exhaustive and freezes the variant mapping:

| MIR variant | Mnemonic |
|---|---|
| `EstablishLoans` | `loans.establish` |
| `InvalidateInteriors` | `interiors.invalidate` (pre-drop and drop-elaborated only: `lower-lit` erases it before the pre-elaboration pipeline, and concrete verification refuses one) |
| `MakeRef` / `ReadRef` / `WriteRef` | `ref.make` / `ref.read` / `ref.write` |
| `CopyValue` / `Rebind` | `value.copy` / `value.rebind` — a `value.copy` carries `constructor: "<symbol>"` after its operands when it names the `__copyinit__` it runs, as `var.use` does (schema 1.68) |
| `MoveValue` | `value.move` — carries `constructor: "<symbol>"` after its operands when it names the `__moveinit__` it runs; only a body lowered before the elaborator holds one (schema 1.265) |
| `MakeClosure` / `KeepAlive` | `closure.make` / `lifetime.keep_alive` (`lifetime.keep_alive` as `interiors.invalidate`: `lower-lit` erases it; schema 1.71: a `closure_capture` of mode `move` carries `constructor: "<symbol>"` after its `mode` when it names the `__moveinit__` it runs, as `var.use` does; schema 1.73: an owned capture carries `destructor: "<symbol>"` after its `constructor` when it names the `__deinit__` its value runs at the closure's death, as `drop.var` does; schema 1.106 withdraws mode `copy`; schema 1.157 withdraws mode `move` and with it `constructor` and `destructor`: a capture is `closure_capture { place }`, a reference to its place, and a 1.156 or older artifact's capture may spell `mode: reference`; schema 1.189: `closure.make` carries `arguments: [<ty_arg>…]` after `captures`, a bracket's arguments to a generic nested `def`, empty in concrete MIR) |
| `Const` / `MaterializeLiteral` | `const` / `literal.materialize`, whose `target` is a `kgen_simd` storage from schema 1.170, of any width from 1.171 (schema 1.148 removes `layout.size_of`, schema 1.155 `type.name`) |
| `ScalarCast` | `scalar.cast { dest, value, target }` (schema 1.118): `target` is `Int`, `UInt`, `Float64`, or `Bool`; the built-in scalar conversion a `call` of the bare name was before |
| `BuiltinCast` | `builtin.cast { dest, value }` (schema 1.123): one of `dest` and `value` is an `index` and the other an `Int`, the bits unchanged, or (schema 1.133) one is an `i1` (or a `Bool`, as both backends hold it) and the other a `Bool`'s `!kgen.scalar<bool>` storage, or (schema 1.164) one is a `ui8` and the other a `UInt8`'s `!kgen.scalar<ui8>` storage |
| `PointerConvert` | `pointer.convert { dest, value }` (schema 1.140): `dest` and `value` are each a `pointer`, a `kgen_pointer`, or a `lit_ref` of one element, the bits unchanged: upstream's `struct.create` and `struct.extract` of a `Pointer`'s `_mlir_value`, and `lit.ref.to_pointer` |
| `PointerBitcast` | `pointer.bitcast { dest, value }` (schema 1.195): `dest` and `value` are each a `pointer`, of any two elements and origins of one mutability, or each a `kgen_pointer` (schema 1.215), the bits unchanged: upstream's `pop.pointer.bitcast`, the body of `Pointer.unsafe_bitcast[U]()`. The VM runs one only where the two elements are one type up to origins, and refuses any other |
| `IsRunInComptimeInterpreter` | `is_run_in_comptime_interpreter { dest }` (schema 1.128): a `Bool`, `True` exactly while the comptime interpreter runs the function; never folded before a backend reads it |
| `SourceLoc` | `kgen.source_loc { dest, inline_count, location: [site {...}] }` (schema 1.183): the `(line, column, file)` `Tuple` of the call site `inline_count` frames out along the call-site chain `location`; resolved to constants by the driver after the post-elaboration pipeline |
| `Pop` | `pop { dest, op, operands }` (schema 1.119): `op` is `div` (before schema 1.145, which writes `binary div`), `rem`, `abs`, `round`, `floor`, `ceil`, `trunc`, `fma`, `max`, or `min` (schema 1.127), taking 2, 2, 1, 1, 1, 1, 1, 3, 2, or 2 operands of the destination's SIMD type, or `ult`, `ule`, `ugt`, or `uge` (schema 1.127), comparing two `index` operands into an `i1` (a `Bool` before schema 1.133), or `string.size` or `string.address` (schema 1.135), reading one `KgenString` operand's byte length into an `index` or its bytes' address into a static `Pointer[UInt8]`, or `dtype.to_ui8` or `dtype.from_ui8` (schema 1.164), converting one `kgen_dtype` operand to its `ui8` code or one `ui8` code to its `kgen_dtype`, or `pointer_to_index` (schema 1.215), reading one `kgen_pointer` operand's address into a `!kgen.scalar<index>`, or `offset` (schema 1.251), moving one `kgen_pointer` operand by a `!kgen.scalar<index>` count of elements into a register of its type; an integer division by zero traps; schema 1.181 adds an optional `fastmath` constant, a `pop.fma`'s `fastmathFlags` |
| `StoreToMem` | `store_to_mem { dest, src }` (schema 1.56): moves `src` into compile-time memory, which is never destroyed, and sets `dest` to an immutable reference to it — upstream's `store_to_mem`. Only a lifted compile-time evaluation's body holds one |
| `UseVar` / `DefVar` | `var.use` / `var.store` (schema 1.49: `var.store` adds `in_place`, true when the slot is the preceding non-raising call's result storage; schema 1.68: a copying or moving `var.use` carries `constructor: "<symbol>"` after its `mode` when it names the `__copyinit__` or `__moveinit__` it runs, as upstream's copy/move insertion names the constructor at each site: the template member in a parametric body, its instance in concrete MIR; the writer omits the field when the use names none, the reader takes an absent field as none, and the verifier reports a use naming an undeclared function, a borrow or forward naming any, or a copy or move naming other than the constructor its struct's member table records) |
| `MovePlace` / `LoadPlace` | `place.move` / `place.load` |
| `UnOp` / `BinOp` | `unary` / `binary` (schema 1.53: both add `raises: option<type>`, the error type of the operator method's call, as a call's `raises`; schema 1.91: `raises` is `option<raises { type, flag, error }>`, as a call's; schema 1.181: `binary` adds an optional `fastmath` constant, a `pop.add`/`sub`/`mul`'s `fastmathFlags`) |
| `CallParam` | `call.param` (schema 1.277: `dest`, `callee: get_witness { type, trait: "<symbol>", requirement: "<symbol>" }`, `recv` (schema 1.278: `absent` for an initializer's witness, `present(%rN)` otherwise), then a `call.method`'s `raises`, `reference_result`, `result_adapter`, `args`, `recv_writes`, `receiver_convention`, `capture_accesses`, `param_arg_regs`, `param_decls`, `instantiated_args`, `spread`, and `adapter_constructor`) |
| `Call` / `CallIndirect` / `MethodCall` | `call` / `call.indirect` / `call.method` (schema 1.196: `call` and `call.method` carry an optional `conventions` after their other fields, before `call.method`'s `refined_bound`, the effective convention each source argument is bound by; schema 1.100: `receiver_convention: option<convention>` after `recv_writes`, the callee's receiver convention: a `deinit` one consumes the storage its receiver's `ref.make` addresses, and a register-passable `var` or `deinit` one consumes `recv`; schema 1.98 spelled `deinit_receiver: bool`; schema 1.95: `spread` is the position of the collector operand the call passes, the `tuple.make` it builds or a caller's spread pack; schema 1.71: a `call.method` with a `result_adapter` carries `adapter_constructor: "<symbol>"` after its operands when the adapter's copy of the referent names the `__copyinit__` it runs, as `value.copy` does; schema 1.114: a `call.method` selected through a refined archetype bound carries `refined_bound: [<symbol>, …]` last; schema 1.288: a `call` carries `result: %rN` last when it passes its callee's result slot; schema 1.91: `raises` is `absent` or `present(raises { type, flag: %rN, error: %rM })`, the error type and the instruction's error flag and error, which its error region tests and raises; schema 1.193: `error: $vM`, the error slot the instruction writes when it raises) |
| `PointerStorageTake` / `PointerStorageDestroy` | `pointer.take` / `pointer.destroy` — a `pointer.destroy` carries `destructor: "<symbol>"` after `element` when it names the element's `__deinit__`, as `drop.var` does (schema 1.73); `lower-lit`, or the elaborator for a symbolic element, lowers both to a `ref.read` through an untracked `!lit.ref`, so concrete MIR holds none; through schema 1.254 also `UninitStorage` / `UninitStorageTake` / `UninitStorageDestroy`'s `uninit.make` / `uninit.take` / `uninit.destroy` (schema 1.73: an `uninit.destroy` carried `destructor: "<symbol>"` after `element`) |
| `MarkInitialized` | `ownership.mark_initialized` (schema 1.28: `{ place }`, upstream's `lit.ownership.mark_initialized`; `lower-lit` erases it, so concrete MIR holds none) |
| `MarkDestroyed` | `ownership.mark_destroyed` (schema 1.30: `{ place }`, upstream's `lit.ownership.mark_destroyed`: the place holds no value from here and no destructor runs on it; `lower-lit` erases it, so concrete MIR holds none) |
| `GetField` | `field.get` (schema 1.105 withdraws the `constructors` field a slice descriptor's bound read carried from schema 1.69) |
| `Index` / `MultiIndex` / `MultiSet` | `index.get` / `index.multi` / `index.multi_set` (schema 1.105 withdraws `slice.get` and the `slice_arg` subscript argument: a slice literal's constructed value is an `index` argument) |
| `Store` / `StoreRef` | `place.store` / `place.store_ref` |
| `MakeStruct` | `struct.create { dest, fields: [%rA, …] }` (schema 1.87: upstream's `kgen.struct.create`, a struct value of `dest`'s register type built from one register per declared field, in declaration order, running no constructor; `sroa` emits it for a whole read of a split slot, and the verifier checks the result is a declared struct, the operand count, and, for a non-generic struct, each operand's type; schema 1.256: the result may be a literal struct, a `tuple` built from its elements or a `lit_ref_pack` from one reference per element, which is how `lower-lit` lowers `lit.ref.pack.create`) |
| `MakeTuple` | `tuple.make` — the elements of a heterogeneous collector or of a typed `Tuple[T, ...]` construction (schema 1.95: every call builds its callee's collector so, not only an inlined one) |
| `MakeRefPack` | `lit.ref.pack.create { dest, elems: [%rA, …] }` (schema 1.162: upstream's `lit.ref.pack.create`, the `lit_ref_pack` of `dest`'s register type built from one reference per element, in order; a call builds its callee's `read` `*args: *Ts` `VariadicPack` over it; schema 1.256: `lower-lit` makes it a `struct.create`, so concrete MIR holds none) |
| `ConcatRefPack` | `lit.ref.pack.concat { dest, packs: [%rA, …] }` (schema 1.268: upstream's `lit.ref.pack.concat`, the `lit_ref_pack` of `dest`'s register type holding its operand packs' elements in order, each operand a `lit_ref_pack` of the same mutability; `lower-lit` makes it a `kgen.struct.concat`, so concrete MIR holds none) |
| `StructConcat` | `kgen.struct.concat { dest, structs: [%rA, …] }` (schema 1.268: upstream's `kgen.struct.concat`, the literal struct of its operand literal structs' elements in order; the elaborator expands it into `struct.extract`s and a `struct.create`, so concrete MIR holds none) |
| `StructExtract` | `struct.extract { dest, base: %rA, index: <constant> }` (schema 1.256: upstream's `kgen.struct.extract`, element `index` of the literal struct `base`, a `tuple`'s element or a `lit_ref_pack`'s element reference; the index is a closed `index` constant or a template's parameter constant the elaborator closes) |
| `LoadIndirect` | `kgen.struct.load_indirect { dest, pack: %rA }` (schema 1.162: upstream's `kgen.struct.load_indirect`; schema 1.194: the `tuple` of the values the `tuple` of `kgen_pointer`s `pack` addresses, `VariadicPack.get_loaded_kgen_pack()` applying it to `get_as_kgen_pack()`, and the elaborator expands it) |
| `MakeArray` | `array.create { dest, elems: [%rA, …] }` (schema 1.97: upstream's `pop.array.create`, the `!pop.array` of `dest`'s register type built from one register per element, in order; a call builds the element `!lit.ref`s of its callee's `*xs: T` so, stored in its `__passed_varargs__` slot, whose `!lit.ref` it passes `VariadicList`'s `@implicit` constructor; an empty call's array has no elements) |
| `ArrayRepeat` / `ArrayGet` / `ArrayReplace` | `array.repeat { dest, value }` / `array.get { dest, array, index }` / `array.replace { dest, array, value, index }` (schema 1.137): upstream's `pop.array.repeat`, the `!pop.array` of `dest`'s register type holding `value` in every element, `pop.array.get`, element `index` of `array`, and `pop.array.replace`, `array` with element `index` replaced by `value`; `index` is a closed `index` constant, or a template's `param(...)` constant elaboration closes and checks against the array's size; the element is trivially register-passable, and the verifier checks the value against it and a closed index against a known size |
| `ArrayGep` | `array.gep { dest, array, index }` (schema 1.141): upstream's `pop.array.gep`, the `kgen_pointer` to element `index` (a `kgen_simd { dtype: int, width: 1 }` register, upstream's `!kgen.scalar<index>`) of the `pop_array` the `kgen_pointer` `array` addresses; it reads nothing and checks no bound, and the verifier checks the operand, index, and result types |
| `GlobalConstant` | `pop.global_constant { dest, value }` (schema 1.269): upstream's `pop.global_constant`, the `kgen_pointer` to a read-only, program-wide copy of the constant `value` at the element type of `dest`'s pointer: the bundled `global_constant`'s body, whose template holds `value` as a `param(...)` constant elaboration closes (`ParameterList.get_span`'s `variadic_to_array` of a pack's list, schema 1.290), and the op `stack-reuse` makes of an allocation that only ever holds a large array constant. The verifier checks that `dest` is a `kgen_pointer` |
| `StackAllocation` | `pop.stack_allocation { dest, name: "<symbol>"? }` (schema 1.262; `lifetimes` 1.272 and `ends` 1.273 through 1.278): upstream's `pop.stack_allocation` of count 1 with `markedLifetimes`, fresh storage for one value of the element type of `dest`'s `kgen_pointer`, holding no value until a store writes it and living until its frame returns; `name` is the source name of the variable it holds. The verifier checks that `dest` is a `kgen_pointer` |
| `StackAllocLifetimeStart` / `StackAllocLifetimeEnd` | `pop.stack_alloc.lifetime.start { values: [%rA, …] }` / `pop.stack_alloc.lifetime.end { values: [%rA, …] }` (schema 1.279): upstream's lifetime markers over stack allocations, the point a value of the variable each allocation holds begins (before the store that defines it) and the point it dies; the verifier checks that each operand is a `pop.stack_allocation` and none repeats. They run nothing on the VM, and the native backend lowers them to nothing yet (R3143) |
| `StructGep` | `kgen.struct.gep { dest, container, index: N }` (schema 1.262): upstream's `kgen.struct.gep`, the `kgen_pointer` to field `N` of the declared struct, `tuple`, or `SIMD` (its one `kgen_simd` field) the `kgen_pointer` `container` addresses, where a template's `N` may be a `ct_expr(...)` (schema 1.264) that elaboration closes to a decimal; it reads nothing, and the verifier checks the index and the result's element type |
| `PopLoad` / `PopStore` | `pop.load { dest, pointer }` / `pop.store { value, pointer }` (schema 1.262): upstream's `pop.load` and `pop.store` through a `kgen_pointer`, the result or stored value typed as its element |
| `VariantBitcast` / `VariantDiscrGep` | `pop.variant.bitcast { dest, variant, index }` / `pop.variant.discr_gep { dest, variant }` (schema 1.262): upstream's ops over a `kgen_pointer` to a `variant`, the `kgen_pointer` to alternative `index`'s payload (no tag check) or to the tag, a one-lane `ui32` `kgen_simd` at the variant layout's tag width; neither reads memory |
| `MakeVariant` / `VariantIs` / `VariantGet` | `variant.make` / `variant.is` / `variant.get`; through schema 1.253 also `VariantSet`'s `variant.set` (schema 1.71: `variant.make` and `variant.set` carry `constructor: "<symbol>"` after their operands when the payload names the constructor it runs, the `__copyinit__` through schema 1.100 and the `__moveinit__` from 1.101, which takes `value` by move; schema 1.73: `variant.set` carries `destructors: [present("<symbol>") | absent, ...]`, one entry per alternative, naming the `__deinit__` the replaced payload runs under that tag, omitted while it names none) |
| `VariantTag` | `variant.tag { dest, variant }` (schema 1.103: the active alternative's index as an `Int`, an `enum` storage's discriminant) |
| `VariantCopy` | `variant.copy { dest, variant, index, constructor: "<symbol>"? }` (schema 1.257: fresh storage of `variant`'s type holding alternative `index`, the payload copied in place by the named `__copyinit__`, or bit for bit where none is named; the verifier checks the operand is `Variant` storage, the result its type, the index in range, and the constructor the payload's recorded `__copyinit__`) |
| `VariantTake` | `variant.take { dest, variant, index }` (through schema 1.253 it carried `checked`, and `VariantReplace`'s `variant.replace` existed, carrying `constructor: "<symbol>"` from schema 1.71 as `variant.make` does; schema 1.163 removes `variant.set_init_with` and `variant.deinit_with`; schema 1.254 removes `variant.set` and `variant.replace`) |
| `MakeSimd` / `SimdCast` / `SimdBitcast` / `SimdShuffle` | `simd.make` / `simd.cast` / `simd.bitcast` / `simd.shuffle` — `dtype` is a dtype name or `ct_expr(...)`, `width` a lane count or `ct_expr(...)` (schema 1.18); a shuffle's `mask` is a list of lane indices, or a template's `pop.simd.shuffle` `lane_attribute { value: <param_expr> }` (schema 1.142), which elaboration closes (schema 1.26; schema 1.149 removes `lane_shuffle` and `lane_join`, schema 1.150 `lane_slice`); schema 1.181: `simd.cast` adds an optional `fastmath` constant, a `pop.cast`'s `fastmathFlags`, which LLVM lowering drops |
| `Select` | `select { dest, condition, on_true, on_false }` (schema 1.125): upstream's `pop.select`, `on_true` where the one-lane `bool` `condition` is set, else `on_false`; both cases are of `dest`'s trivially register-passable type |
| `SimdSelect` / `SimdExtract` / `SimdInsert` / `SimdReduce` | `simd.select { dest, mask, on_true, on_false }` / `simd.extract { dest, value, index }` / `simd.insert { dest, value, element, index }` / `simd.reduce { dest, value, op }` (schema 1.120): upstream's `pop.simd.select`, `extractelement`, `insertelement`, and `reduce_and`/`reduce_or` (`op` is `and` or `or`); a lane is a width-one vector of the vector's dtype, an index is a `kgen_simd { dtype: int, width: 1 }` register (upstream's `!kgen.scalar<index>`), and an index outside the lanes traps |
| `Atomic` | `atomic { dest: option<%rD>, op: load\|store\|rmw.<op>\|cmpxchg\|cmpxchg.weak\|fence, reference: option<%rR>, operands: [%rA, …], ordering: <const>, failure_ordering: option<const>, syncscope: option<const> }` (schema 1.236): `std.atomic`'s atomic `pop` ops through an untracked `ref` to the element; the orderings are `#pop.atomic_ordering<…>` constants and the scope a `!kgen.string`, each a `param(...)` in a template; `dest` is absent exactly for a store and a fence (schema 1.280) |
| `ExternalCall` | `external_call { dest: option<%rD>, symbol, args: [%rA, …] }` (schema 1.252): upstream's `pop.external_call`; `symbol` names a callee of the closed libc table, and `args` are its loaded operand values, within the callee's arity; `dest` is absent exactly for a `void` callee (schema 1.280); concrete verification checks each operand's type against the callee's C parameter and `dest`'s against its C result; the op may read and write any memory its pointer operands reach |
| `CallLlvmIntrinsic` | `llvm.intrinsic { dest: option<%rD>, intrinsic, has_side_effect, args: [%rA, …], spread: option<N> }` (schema 1.121): upstream's `pop.call_llvm_intrinsic`; `intrinsic` is a `!kgen.string` constant and `has_side_effect` a `Bool` constant, each a `value(...)` or, in a template, a `param(...)`; `spread` names a heterogeneous collector operand the elaborator replaces by its elements; the call is pure when `has_side_effect` is `false`; `dest` is absent for a call with `_type=None` and is never typed `None` (schema 1.280) |
| `Try` | `try { label: tryN, error: option<$vN>, results: [%rN...], body, handler_arguments: [%rN...], handler, extra_handlers?: [handler { error, arguments, region }...], else_arguments: [%rN...], orelse, finalbody?: present(region) }` — `lit.try`: `finalbody`, written only when present, is its `finally` region, which the dialects' `lower-semantic-cf` copies before each exit of the other parts (schema 1.291); `label` names it for the raises in its body (schema 1.92; before, a `try` named nothing and held `finalbody` and `cleanup`, see *Compatibility*); `error`, `handler_arguments`, and `handler` are handler 0's, and each `extra_handlers` record one more handler's, `lit.try`'s `exceptRegions` (schema 1.267; before, one optional handler); a handler's `error` is its error slot, the `__try_error__` declaration, which each raise entering it stores into and it reads (schema 1.107; before, the handler record's `error_var` bound the error); `results` are the op's, a handler's arguments are defined by every raise entering it, and `else_arguments` are the `else`'s, which the body's `try.yield` defines (schema 1.93) |
| `DeclareVar` | `var.declare` (schema 1.50: a `var x: T` slot's declaration point; no def, no use, a no-op on both backends, counted as a def site by region locality; unlike the lifetime markers it survives `lower-lit`, as upstream lowers `lit.var.decl` to an allocation) |
| `Drop` / `DropVar` / `DropPlace` | `drop.reg { reg }` / `drop.var { var }` / `drop.place { place }` — each carries `destructor: "<symbol>"` after its operand when it names the `__deinit__` it runs on the whole value, as upstream's destructor insertion names the `__del__` at each death: the template member in a parametric body, its instance in concrete MIR; the writer omits the field when the drop names none, the reader takes an absent field as none, and the verifier reports a drop naming an undeclared function or other than the destructor its struct's member table records (schema 1.67) |
| `ConsumeVar` | `consume.var` (a `deinit` parameter's or pack's end before the exit, upstream's exit `mark_destroyed`, which `lower-lit` erases with the lifetime markers, so drop-elaborated and concrete MIR hold none; schema 1.98 withdraws `consume.place`, as a `deinit`-receiver `call.method` consumes its receiver itself) |
| `Unsupported` | `unsupported { message: string }` |
| `If` | `if { results: [reg...], condition: %rN, then: [block...], elifs: [elif { condition_arguments: [reg...], condition: [block...], then_arguments: [reg...], then: [block...] }...], else_arguments: [reg...], else: [block...] }` — `hlcf.if` (schema 1.54); the region arguments (schema 1.84) are defined by the `if.elifcond.yield` entering each region, and the op enters `then`, the first elif's condition, and an `else` without elifs with none |
| `Loop` | `loop { results: [reg...], label: option<loopN>, operands: [reg...], arguments: [reg...], body: [block...] }` — `hlcf.loop` (schema 1.54), its `results` (schema 1.82) defined by the values of the `break` that leaves it, its body's `arguments` (schema 1.83) defined by its `operands` on entry and by the values of each `continue` that resumes it, one operand per argument; `loop4294967295` is upstream's `inlined_cf_scope`, the label `inline-parametric` wraps an inlined body in, which no source loop carries, its one result the call's |
| `Match` | `match { results: [reg...], cases: [case { arguments: [reg...], body: [block...] }...], else_arguments: [reg...], else: [block...] }` — `hlcf.match`: the cases in order, each a region that tests its pattern and runs its body, leaving by `match.next` (the next case, or `else` after the last) or `match.complete` (the op's end); `else` runs when no case completed and ends in `yield` (schema 1.74); a case's `arguments` and the `else_arguments` (schema 1.84) are defined by the `match.next`s leaving the region before, and the first case takes none; the `results` (schema 1.85) are defined by each `match.complete` leaving a case and by the else region's `yield` |
| `ComptimeIf` | `comptime.if { results: [reg...], values: [<constant>...], arms: [[block...]...], else: [block...] }` — `hlcf.comptime.if`, one arm per value (schema 1.54), each value the `Bool` parameter value upstream's op takes as its `i1` attribute, a `bool` constant or a `param` of `Bool` meta (schema 1.158; required, and the constraint beside it withdrawn, schema 1.167) |
| `ComptimeFor` | `comptime.for { results: [reg...], binder: <binder>, initial: <param_expr>, has_next: <param_expr>, next_iter: <param_expr>, next_value: <param_expr>, operands: [reg...], arguments: [reg...], body: [block...], else: [block...] }` — `hlcf.comptime.for`; the four sequence fields are the `ComptimeFor` terminator's; `else` is one block ending in `unreachable {}`; `body` is one block ending in `unreachable {}` that holds a `comptime.if` on `values: [param(<has_next>)]` (schema 1.167), whose arm is the suite and whose else arm is the stop arm, ending in `comptime.for.break`, as `LowerSemanticCF` leaves upstream's body (schema 1.54; the `slot` field and the `elements` source withdrawn, schema 1.57; the body's `has_next` test, schema 1.58); the `operands` define the body's `arguments` on entry and each `comptime.for.continue` for the next iteration, each `comptime.for.break` defines the `results`, and operands and results agree in number and type, as `ComptimeForOp::verify` requires (schema 1.85) |
| `ComptimeAssert` | `comptime.assert { value: <constant>, message: absent \| present(<constant>) }` — upstream's `kgen.param.assert`, a `comptime assert` over the function's binders (schema 1.81), `value` its condition's `Bool` parameter value (schema 1.158; required, and the constraint beside it withdrawn, schema 1.167), its message (schema 1.139) a `string` constant or the `param` constant of a compile-time `String` or `StaticString` expression, as upstream's `data_to_str` attribute; the elaborator judges it per reached instance, evaluating the message only for an instance it fails, which fails `constraint failed: MESSAGE`, and concrete MIR carries none |

`UseMode` is `copy`, `move`, `borrow_shared`, `borrow_mut`, or `forward` (schema 1.51: a whole-slot move an owned parameter takes, which runs no move initializer). Intrinsic
subscripts are `tuple_storage`, `variadic_storage`, and `comptime_list`
(schema 1.221 withdraws `pointer`). The reader no longer spells `simd`, which no writer has
emitted since schema 1.120 and the verifier rejected from then on; a lane
subscript is the declared `SIMD.__getitem__`/`__setitem__` call, and a
place indexing a vector fails verification. Result adapters currently contain only
`copy_iterator_reference`.

For `Try`, `body`, `handler`, and `orelse` each spell one block, as every
region of `if`, `loop`, `comptime.if`, `comptime.for`, and `match` does, and
as a function's `blocks` does: upstream's `SizedRegion<1>`, which the data
model holds as one `MirBlock`. The text keeps the one-entry list `[bb0 { … }]`
for it, as MLIR prints a region's entry block label only when it has
arguments; a reader rejects a list of any other length. Parametric and
concrete MIR alike hold them: the VM runs it as it stands, and Pliron lowers
its region ops to LLVM blocks itself. A `try` without a handler fails
verification, as does a `try.raise` naming a handler index its `try`
does not have. All call fields,
including caller places, capture accesses, compile-time arguments, instantiated
contracts, reference-result ABI, and checked subscript contracts, are required
as explicit options/lists. Backends must not reconstruct omitted selections.

## Terminators

| MIR variant | Canonical record |
|---|---|
| `Return` | `return { value: option<reg> }` |
| `TryYield` | `try.yield { values: [%rN...] }` — `lit.try.yield`: completes a `try` part, which goes on to its `else` or completes the `try`, its values defining the `else`'s arguments or the `try`'s results (schema 1.59; before, `falloff {}`, which the reader now rejects; schema 1.93 adds `values`, before which `try.yield {}` carried none) |
| `Yield` | `yield { values: [reg...] }` — `hlcf.yield`: ends an `if` arm, its values defining the op's results (schema 1.54) |
| `ElifCond` | `if.elifcond.yield { condition: %rN, values: [reg...] }` — ends an elif condition region with its `Bool` (schema 1.54); its `values` (schema 1.84) define the arguments of its arm and of the next region, one per argument |
| `Break` / `Continue` | `break { label: option<loopN>, values: [reg...] }` / `continue { label: option<loopN>, values: [reg...] }` — `hlcf.break`/`hlcf.continue`: the nearest enclosing `loop`, or the nearest carrying the label (schema 1.54); a break's `values` (schema 1.82) define the results of the loop it leaves, one per result, and a continue's (schema 1.83) the arguments of its next iteration, one per argument |
| `ComptimeYield` | `comptime.yield { values: [reg...] }` — ends a `comptime.if` arm (schema 1.54) |
| `ComptimeBreak` / `ComptimeContinue` | `comptime.for.break { values: [reg...] }` / `comptime.for.continue { values: [reg...] }` — the nearest enclosing `comptime.for` (schema 1.54); a break's `values` define its results and a continue's its body's arguments for the next iteration, one per register (schema 1.85) |
| `MatchNext` / `MatchComplete` | `match.next { values: [reg...] }` / `match.complete { values: [reg...] }` — `hlcf.match.next`/`hlcf.match.complete`: leave the nearest enclosing `match` case for the next case or for the op's end (schema 1.74); a `match.next`'s `values` (schema 1.84) define the next region's arguments, one per argument, and a `match.complete`'s (schema 1.85) the op's results, one per result |
| `TryRaise` | `try.raise { label: tryN, handler?: N, values: [%rN...] }` — `lit.try.raise`: leave every enclosing region for handler `handler` (0 when absent; schema 1.267) of the nearest `try` carrying `label` whose body holds it, its values defining that handler's arguments; the error is already in that handler's `error` slot (schema 1.107; before, `raise { src, label: present(tryN), values }`, schema 1.90 to 1.106, see *Compatibility*) |
| `ErrorReturn` | `error_return {}` — `lit.error_return`: raise the error the function's `error_slot` holds out of the function; the raise stored it there first (schema 1.108; schema 1.107 spelled `error_return { src: %rN }`, and before, `raise { src, label: absent }`, see *Compatibility*) |
| `Unreachable` | `unreachable {}` — `hlcf.unreachable` (schema 1.54) |

The structured terminators end only the region of their op; the verifier
rejects one anywhere else. A `try.raise` or `error_return` ends any
region, and the verifier rejects an `error_return` in a function that does
not raise. Concrete MIR keeps those of runtime control flow
until a backend lowers them.

Unknown terminators and instructions are fatal for schema major version 1.

## Complete Artifact Example

```text
mojito-mir 1.285
artifact {
  features: [],
  files: [file { id: file0, path: present("main.mojo"), module: absent }],
  traits: [],
  structs: [],
  decls: [decl {
    lowered_name: identity, param_names: [value], param_types: [Int],
    defaults: [absent], required: [true], variadic: absent,
    variadic_convention: absent, variadic_index: absent, kw_variadic: absent,
    kw_variadic_convention: absent,
    positional_only: absent, keyword_only: absent, param_decls: [],
    has_receiver: false, receiver_convention: absent,
    param_conventions: [absent], return_type: Int,
    returns_reference: false, raises: false, error_type: absent,
    ref_params: [false], availability: [],
    enclosing: absent, region_binders: []
  }],
  functions: [fn {
    name: identity, registers: 1, vars: 1, var_names: [value], params: 1,
    var_types: [var_type { var: $v0, type: Int }],
    register_types: [reg_type { reg: %r0, type: Int }],
    locations: [reg_loc { reg: %r0, location: present(loc {
      file: file0, start: 35, end: 40, origin: present($v0)
    }) }],
    blocks: [bb0 {
      instructions: [var.use { dest: %r0, var: $v0, mode: copy }],
      terminator: return { value: present(%r0) }
    }]
  }]
}
```

## Package Container

A compiled package (`mir::text::package`) holds one checked record per
lowering unit, one record per library declaration, and one module table
holding each module's link record, one file per package. The bundled library's is the
only producer today (`src/package.rs`). No part of a package is MIR text:
it is a header followed by bytecode records, as upstream's package is
MLIR bytecode throughout. The format line is `mojito-package 82`.

```text
mojito-package 82
<the header's length, 8 bytes little-endian>
<the header, as bytecode>
<the payload: every record, as bytecode, then the type section>
```

- The header (`PackageDirectory`, `postcard`) holds the package's identity
  (`package`, `compiler`; no library root, since the package names each
  file relative to its library's root and the reader joins its own,
  `mojito_checked::package::LibraryRoot`), the payload's length, and the payload
  ranges of the declaration directory and the type section. A reader refuses a header whose ranges leave the payload or
  whose payload length differs.
- The type section (`mojito_types::type_section`, format 29) holds every
  type the records hold once, as MLIR bytecode's attribute and type
  section does: a `u32` entry count, each entry's start and the last
  one's end as little-endian `u32` offsets, then the entries. An entry is
  `postcard` of the type's variant (`TyKind`) with each child type the
  `postcard` varint index of an earlier entry, and every record refers to
  a type by its index the same way. The writer keys an entry by its bytes,
  so equal types with different decorations (a callable's transfer
  effects, a display's spelling) keep separate entries. A reader refuses a
  section whose offsets are malformed, and decodes an entry the first time
  a record refers to it, sharing its node with every later reference.
- The declaration directory (`mojito_checked::package::DeclarationDirectory`)
  is read in place. Every name it holds is written once, in one string
  section, as an MLIR bytecode string section is: a LEB128 count, each
  string's LEB128 length in reverse order, then the strings' bytes. Ten
  tables follow, each table's row count first, then each table's rows of
  little-endian `u32` words, a name being its string's index:
  - the module table: each library module the build's link recorded,
    sorted by dotted name, with its source file's canonical path and the
    path its declarations are stamped with, each relative to the library's
    root, its link record's range, and the
    span of its module bindings, as upstream's package holds one module
    tree its importer's link and front end both read;
  - each library declaration, sorted by linked name, with its module's
    position, its record's range and residue offset, and the span of its
    checker table keys;
  - every struct declaration, sorted by name (the package order), as its
    declaration's position and its index in that record;
  - one row per function, in the order the bodies were lowered in, which
    `emit-mir` and the elaborator's candidate order observe: its name, its
    declaration's position and its index in that record, its runtime
    parameter count, its `ref_params` mask's span, and the range of the
    unit it lowers from (several functions may share one), as an MLIR
    function op names its symbol once and holds its region, so
    overload resolution and the loan analysis read a function's signature
    without decoding anything; and a by-name permutation of those rows
    (the package order of function declarations);
  - each declaration's keys, every checker table key sorted by table then
    key beside its declaration (the `Traits` range is the package's sorted
    trait list), every method by name beside each declaration whose
    struct declares it, each module's bindings sorted by name, and the
    mask words, 32 parameter slots a word.

  The build writes every table sorted as its lookups need, refusing a
  name two declarations hold, a body no declaration declares, and a
  declared function with no body. A reader builds only the strings'
  offsets, refusing a directory whose strings or tables overrun it; a
  lookup binary-searches the mapped rows, and a malformed row makes a
  lookup miss, never read outside the payload. A build also refuses a
  declaration whose module the link recorded no row for.
- A declaration's record is the declaration once, read by every phase. Its
  lowered part is `postcard` of `LoweredDeclaration`: every
  `MirStructDeclaration` and `MirFunctionDeclaration` the declaration
  lowers to (its own, its methods, and the functions nested in or lifted
  from it), its trait with the traits it refines, and the transfer and call-through effect summaries of its
  callables, each by its function's index in the record, and the integer
  value of the module constant the declaration is (`constant`), named by
  the declaration's row (format 23); it stores no overload set, which an importer finds by
  looking up the declarations under a name (format 20). Every list is sorted by
  name and every set and map written sorted, so equal declarations encode
  equal bytes. It names nothing the directory holds (format 21), as an MLIR
  bytecode op names its symbol by an index into the one string section:
  each function is its row in the function table (`function_rows`), whose
  name the decoder joins back, after checking the row places the function
  at its index in the record; its struct and trait are the declaration's
  own, named by the declaration's row; and a function's `ref_params` is
  derived from its `param_conventions`. The build refuses a record whose
  masks or names would not join back. The
  importer decodes it once per process, the first time any phase looks one
  of its names up (`PackageDeclarations`), as upstream's importer resolves a
  declaration from the package's bytecode on first lookup; one that does
  not decode is reported and refuses the elaboration. Its checker residue
  follows, opaque to the container: the checker's rows for the declaration
  (`checker::interface::DeclarationInterface`), each table sorted by key,
  less what the lowered part says. A keyed table is written as its values
  alone, and a projected struct or binding without its name: the keys are
  the declaration's span of directory keys, the projected structs are the
  `Structs` keys with a lowered struct, the projected bindings the
  `Bindings` keys with a lowered function of their name, and a projected
  struct's `ExplicitDestroy` key holds no row. A projected struct's method
  residue names its method by its function's index in the record, and the
  join splits that function's name back into the method's name and
  overload qualifier (format 23). The build refuses a residue
  whose names are not those its keys and lowered part imply, so the join
  restores each name from the string section. A struct's declared parameters, fields,
  destructors, and explicit-destruction obligation,
  each method's signature apart from what MIR does not carry (its
  reference signatures, view-return and origin facts, and overload
  qualifier), its default attributes included, and a `def`'s type apart from its callable
  environment, reference signatures, and transfers (when they are not its
  summary's) are the lowered part's; the package build refuses the
  package when one says other than the check, byte for byte. A residue
  holds no binding owner, span-keyed fact, syntax identity, or parameter
  hole, and a trait requirement holds each default as its attribute (a
  literal constant, or a parameter expression over the method's value
  parameters, format 51), never as syntax; its expressions decode stamped with the path the importer reached
  the module by, so a compilation decodes it, and joins it with the
  lowered part, the first time a lookup names one of its keys. One that
  does not decode fails the compilation. A module constant is held once,
  as its declaration's check rows (a module alias is only its `Aliases`
  row, and its type's spelling sits in its lowered part beside an integer
  constant's value, format 105; format 180 dropped the `Elaborated`
  table), and a declaration's residue holds the module-scope
  compile-time facts its names bind (tables `ComptimeDtypes`,
  `ComptimeParameters`, and `ComptimeValues`); no module has a checker
  record of its own.
- The importer maps the file (`PackageBytes`, `memmap2`) and decodes only
  the header eagerly. A cached package is written to
  a private partial file and renamed over its path, and removed only by
  unlinking, so a mapping's bytes never change under it. Link records are
  copied out of the mapping, once per process, since the linker that
  reads them sits below the package's declarations. The package holds
  no interface of its own: every program imports it (format 28 dropped
  the list of its top-level names a program once had to avoid).
- A unit's record is `postcard` of its file table (each file id's optional
  path, relative to the library's root; every node's module or source,
  and every checked site's and default wrapper's module, is a file id)
  and of its `checked_unit::CheckedUnit`. That holds the lowering unit's
  kind (a struct method's with its position and the symbol it lowers
  to), a
  wrapper's or trait default's declaration less its body, and the unit's
  `CheckedTables` (format 37): its checked expression and statement
  nodes, each node holding its own op, type, and
  attributes as the check left them, as upstream's body is typed ops; its
  root statements and a wrapper's; and each location a spelled sugar was
  written at, beside the node of the construction the check spelled for
  it. The nodes are a module `def`, a trait default's declaration, a
  module constant, or a struct shell holding only its name and the one
  method (none for a wrapper). A node's identity is its position, given
  back on decode. Each expression and statement node
  encodes as an MLIR bytecode op does behind its `OpEncodingMask`
  (`checked::encoding`, format 50): an encoding mask (a `u16` varint),
  then its always-present parts, then only the attributes the mask
  names, in the mask's bit order; an absent attribute (`None`, empty, or
  default effects) writes nothing. An expression's parts are its op,
  span, source, and syntax id; mask bits 0–1 hold its value category,
  and bits 2–9 name `ty`, `place_ty`, `binding`, `adjustments`,
  `binding_ty`, `effects`, `comprehension_bindings`, and
  `call_transfers`, most frequent first, so a common node's mask is
  one byte. A statement's parts are its op, span, module, and syntax id,
  bits 0–1 naming `binding` and `binding_ty`. No statement or expression is encoded
  as syntax: a declaration op encodes its symbol, its registered name for
  a method, and its checked signature (its compile-time parameters, each
  declared parameter's type, its result type, and its effect), a `def` op
  its explicit captures, a local `comptime` op the application it
  denotes, if any (format 52), and a struct shell its fields' checked types. An
  op's type operand encodes as the attribute the check resolved, a type,
  value, or origin. The facts of
  declaration sites (checked annotation types, compile-time parameter
  lists, declaration effects) are written as site-keyed rows beside
  them; a struct's own sites are left to its declaration record, and the
  importer gives a member's unit its struct's parameter list from there.
  It is written under `token::encoding_occurrences`, where a `SyntaxId`
  encodes as a number dense within the unit, in the order the encoding
  first meets it, or as its derivation, and a source path as its file
  id, so a site row keeps the occurrence it is keyed by; it is read under
  `token::decoding_occurrences`, which draws one fresh identity per number
  and derives a derived one from its decoded parent. Outside those scopes
  an AST node encodes no identity or path, as a link record's and a
  residue's do, and a `SourceSpan` does not encode. The package build's
  binding owners the nodes name are carried as bare numbers, under
  `origin::encoding_packaged_owners` (R561, R611). The importer lowers a
  unit once per process when the elaborator first reaches one of its
  functions (`PackageBodies`): it installs the unit's tables as its
  checked program over the package's own overload sets and constants
  (`CheckedProgram::installed`, with no arena rebuilt), lowers it to MIR,
  closes its register types against the package's declarations, then
  inserts the reached body's drops and verifies it. The build refuses a package whose
  units, read back and lowered alone, give any function other than the
  library's whole-program lowering.
- A link module record is opaque to the container: it is the linker's
  (`module::package::PackageModule`), `postcard` bytecode of the dotted
  names of the loads its link asked for and its export and namespace
  tables; its row in the module table names the module, and it holds no
  declaration. It decodes when the importer's link reaches the module; one
  that does not decode, or whose row names another source file, links from
  source.
- The importer refuses a package whose `compiler` or `root` differs
  from its own build identity, which covers the library's source, and
  the library root it links against.

## Serialization Inventory

| In-memory data | Treatment |
|---|---|
| `MirDeclarations`, `MirFunction`, blocks, instructions, terms | serialized |
| declaration defaults, conventions, effects, generic declarations | serialized |
| register/slot types and parameter ownership masks | serialized |
| places, loans, interiors, captures, checked call contracts | serialized |
| `Ty`, `TyArg`, `ParamDecl`, constraints, compile-time values | serialized |
| origins, reference signatures, callable environments | serialized |
| source module/path, byte span, optional origin slot | normalized and serialized |
| `SyntaxId` and source AST | deliberately omitted |
| `MirProgram::invariant_errors` | deliberately omitted and recomputed |
| hash-map/set iteration order | derived by canonical sorting |

An assembled artifact is not executable merely because it parses. The
consumer gate is `mir::text::load_artifact`: parse plus the canonical MIR
semantic verifier. Ownership analysis and drop elaboration are producer
obligations the schema cannot re-check — canonical artifacts serialize only
analyzed, drop-elaborated programs. Execution elaborates the loaded program
to concrete MIR and analyzes nothing again.
