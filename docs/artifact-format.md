# Mojito Artifact Format, Version 35.0

This document is the normative description of a Mojito artifact: what
`mojito emit-mir` writes, and what `mojito exec` runs and `mojito opt`
reads and writes. The code that owns it is
`crates/mojito-dialect/src/artifact.rs` (`dialect::artifact`). Format 1, MIR
text, is retired: nothing writes or reads it (`docs/non-goals.md`).

## The module

An artifact is the text of one `builtin.module @main`, the dialects' module
of the program it holds, as `docs/notes/hlcf-dialect.md` describes each op.
The module carries the version as an attribute, which its print gives its
own line:

```text
builtin.module @main
  [mojito_artifact_version: mojito.artifact_version <35, 0>]
{
  ^block1v1():
    lit.trait_decl ...
```

`mojito.artifact_version<major, minor>` (`ArtifactVersionAttr`, under the key
`mojito_artifact_version`) is the format's version. Major 1 is MIR text, major
2 typed a declaration's `mut` and memory-only `read` arguments by their values,
where 3 types them `!lit.ref<T, *[0,k]>` over the signature's implicit origins,
major 3 typed a declaration's `ref` result by its value, where 4 types it
`!lit.ref<T, o>`, major 4 typed a function type's by-address arguments and
`ref` result by their values, beside contracts naming argument slots, where 5
types them as a declaration's, major 5 typed a memory-only `var` or `deinit`
argument by its value, where 6 types it over its implicit origin, major 6
could name an interior tag or an element index by its parameter's position,
where 7 names the parameter itself, major 7 wrote every parameter
expression as one `kgen.param_expr`, or as a bare `<TYPE | KIND>` inside
another attribute, where 8 writes each under its own class's name
(`kgen.param_decl_ref`, `kgen.param_index_ref`, `kgen.unknown`, `mojito.hole`,
and `mojito.param` for every other kind), major 8 wrote an expression over a
parameter list as a kind of `mojito.param`, where 9 writes each under its own
class's name (`kgen.param_list`, `kgen.param_list_size`, `kgen.param_list_get`,
`kgen.param_list_tabulate`, `kgen.param_list_concat`,
`mojito.param_list_satisfies`, `mojito.param_list_contains`, and
`mojito.param_list_index_of`), major 9 wrote an operator, an application, and
an identity as kinds of `mojito.param`, where 10 writes the first two as
`kgen.param_expr<opcode, [operands]> : TYPE` and the last as
`kgen.param_identical<a, b>`, major 10 wrote as an opcode of `kgen.param_expr`
each operation upstream has a class for, where 11 writes it under that class's
name (`kgen.cast_to_builtin<x> : TYPE`, `kgen.simd_splat<x> : TYPE`,
`pop.string_concat<a, b>`, `interp.store_to_mem<x> : TYPE`), major 11 wrote
the operators over literals, a negation, and a difference as opcodes too, where
12 writes `pop.int_literal_bin<Add, a, b>`, `pop.int_literal_cmp<Lt, a, b>`, the
same two of `float_literal`, `pop.int_to_float_literal<x>`,
`pop.float_to_int_literal<x>`, `pop.simd_neg<x>`, and `pop.simd_sub<a, b>`, major 12 wrote the opcodes
`bool_xor`, `simd_cmp_eq`, `simd_cmp_lt`, `simd_cmp_le`, and `floordiv`, where 13
writes `xor`, `eq`, `lt`, `le`, and `floor_div_s`, and `simd_cmp_ne`, where 13
writes the `xor` of an `eq` with `true`, major 13 wrote the opcode `pow`,
and `floor_div_s` and `mod` over an `Int`, where 14 writes the `apply` of
`SIMD`'s dunder, major 14 wrote a type that names a parameter, a struct
value, a field's read, a partial binding, a conformance, a triviality, and a
reflection query as kinds of `mojito.param`, where 15 writes each under its
class's name (`kgen.type<T> : TYPE`, `lit.struct<[fields], call> : TYPE`,
`lit.struct_extract<x, "field"> : TYPE`, `kgen.bind_params<g [args]> : TYPE`,
`kgen.type_conforms_to_trait<T, trait>`, `mojito.type_is_trivial<Copyable, T>`,
`kgen.struct_field_types<T> : TYPE`, and the like), major 15 wrote a type's
member as a kind of `mojito.param` with no trait, and a `kgen.call_param`'s callee
as `kgen.get_witness<T, "Trait", "requirement" : TYPE>` over a bare type, where 16
writes both as `kgen.get_witness<x, "Trait", "member"> : TYPE` over a parameter,
major 16 wrote a struct type's or a call's origin argument with its kind alone
(`Origin<o, Origin>`, `Origin<o, Set>`), where 17 writes its type
(`Origin<o : lit.origin <m>>`, `Origin<o : lit.origin_set >`), major 17 declared
no origin on a function lifted from a compile-time expression (`$comptime$f$c0`,
`$default$f$x`), where 18 declares each one the expression names and binds it in the
function's application (`mojito.param <TYPE | Origin(o)>`), major 18 named a
positional collector's origin by one number, `Binder(131072)`, that no function
declared, where 19 declares it on the function as `args.origin._mlir_origin` and
`args.origin`, gives it each call's collector's, and declares on a closure's storage
struct each enclosing origin the closure names, major 19 named an origin
parameter by a number, `Binder(2)`, which its declaration repeated
(`Origin<"f", 2, 2, false, Some(1)>`), where 20 names the declaration, as every
other parameter's use does (`Binder(<"f", 2, "o">)`,
`Origin<"f", 2, false, Some(<"f", 1, "$_mlir_origin_o">)>`), and major 20 gave a
type to a cast, an untracked origin, and an unsafe-any one alone
(`Untracked(lit.origin <Known(true)>)`, `MutCast<Local(3) : lit.origin <Known(false)>>`),
where 21 gives every origin its own (`Untracked : lit.origin <Known(true)>`,
`Local(3) : lit.origin <Known(true)>`), and prints a holder's type after `as` where
it is not the origin's, major 21 did so for a reference, a reference pack, and
an access set (`Local(3) : lit.origin <Known(true)> as lit.origin <Known(false)>`),
where 22 casts the origin
(`MutCast(Local(3) : lit.origin <Known(true)>) : lit.origin <Known(false)>`) and
each member of a union to the union's type, and major 22 did so for an origin
argument, a set's origins a union (`Origin<Local(3) : lit.origin <Known(true)> as
lit.origin <Known(false)>>`, `… as lit.origin_set`), where 23 casts the argument's
origin and spells a set by its own class
(`Set[Local(3) : lit.origin <Known(true)>] : lit.origin_set`), each member without
its cast, and major 23 wrote an origin as a variant of one payload, where 24 gives
each kind its class (`mojito.local_origin <3> : lit.origin <Known(true)>` for
`Local(3) : …`, `kgen.param_decl_ref <"f", 2, "o">` for `Binder(<"f", 2, "o">)`,
`lit.origin_field <…, "x">`, `lit.origin_union [] : …` for `Untracked : …`), and a
function's origin argument as an `Origin` struct value for a kind of
`mojito.param`. `as` is gone. Major 24 ended a `mojito.loans` with the interior
its slot held the loans at (`mojito.loans <[…], Absent>`), where 25 writes the
loans alone (`mojito.loans <[…]>`). Minor 25.1 adds a linear trait's
`linearTypeErrorMsg` and its declaring module (`mojito.trait_decl <"M">`). Major
25 listed in a `mojito.struct_decl` the fields whose own types must be explicitly
destroyed, which 26 leaves out, and 26 marks the `lit.try` around a `for` loop's
`__next__` (`mojito_loop_step`). Major 26 wrote a value that an aggregate holds
bare (`Constant(Tuple[Bool(true)])`), where 27 writes it as a constant with its own
type (`Constant(Tuple[mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>])`),
and it wrote a stored reference as `StoreToMem[…]`, where 27 writes `StoreToMem(…)`.
Major 27 wrote the constant operand of a constraint bare (`Value(Bool(true))`),
where 28 writes it as a constant with its own type
(`Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)`).
Major 28 wrote an `index`, `i1`, or `ui8` constant as a `mojito.param`, where 29
writes an integer attribute (`mojito.integer <3: index>`, `builtin.integer <1: i1>`,
`builtin.integer <7: ui8>`).
Major 29 wrote any other lane constant as one of five kinds of `mojito.param`
(`mojito.param <T | Constant(Int(3))>`), where 30 writes them all as
`kgen.simd <3 : T>`: its lanes, then its type, which gives them their dtype
(`kgen.simd <true : T>`, `kgen.simd <1, 2 : T>`). A float is quoted, in its shortest
decimal or as `"inf"`, `"-inf"`, or `"nan"`, or as `"nan(0x7ff8000000000001)"` with
its bits. Upstream's text writes equal lanes once, and this one writes each.
Major 30 wrote a literal, a string, a dtype, `None`, a target, and a deferred
attribute as a `mojito.param` too, where 31 writes `pop.int_literal <3>`,
`pop.float_literal <5|2>` (or `<neg_zero>`), `mojito.string <"k" : T>`,
`kgen.dtype_constant <int>`, `kgen.none`, `kgen.target <triple = "…", …>`, and
`kgen.deferred <"#pop.fmf<fast>">`. A library literal is a struct of no field, and
its type holds its number or text (`mojito.param <lit.struct <"IntLiteral"
[Val(pop.int_literal <3>)]> | Constant(Struct<"IntLiteral" []>)>`).
Major 31 typed a constant parameter list with one type for each element
(`mojito.meta_tuple <(T, U)>`), where 32 writes `kgen.param_list <T>`, and writes a
struct's field names as `kgen.string` constants, not `StringLiteral`s.
Major 32 wrote an aggregate constant as a `mojito.param`
(`mojito.param <T | Constant(Struct<"P" ["x": …]>)>`), where 33 writes a list as
`kgen.param_list <…>`, a `!kgen.struct`'s value as `kgen.struct <…>`, a variant as
`kgen.variant <value, 0>`, an array as `pop.array <…>`, and a struct as
`lit.struct <["x": …]>`, each before its type. A struct value that still holds a
parameter labels the text it is spelled by (`spelling : …`).
Major 34 wrote a closed type, a trait, a generator, a function, and memory as a
`mojito.param` (`mojito.param <kgen.type  | Constant(Type(T))>`), where 35 writes a
type or a trait as `kgen.type <T> : …`, a generator as
`kgen.gen <body, [types], names, [declarations]>`, a function as
`kgen.func_symbol <f, [arguments]> : …`, a pointer into frozen memory as
`interp.memref <[cells], offset> : …`, a pointer by its address as
`interp.pointer <0> : …`, a stored reference as `interp.store_to_mem <value> : …`, and
a removed argument as `interp.uninitmem <T>`. No text holds a `mojito.param`.
A reader refuses a module without the attribute
("not an artifact"), another major, or a newer minor. A module without the
attribute is plain dialect text, the form `mojito emit-dialect` and `mojito
import-mojo` print and the pass goldens under `tests/dialect_passes` hold.
`import-mojo` prints what the emitter built, linking `std`, its drops not
elaborated and its ownership not checked, so its module is no artifact.

## Content

The module is the program's own, as the elaborator reads it: its
generators after the pre-elaboration pipeline. `link::link_package` joins
the package it links to it.

- Each package body the program's elaboration reached is cloned into it, as
  a linked executable holds only what its entry points reach.
- Every declaration of the package is materialized
  (`Declarations::materialized`), a function's as a
  `kgen.extern_generator`, so the module links no package and carries no
  `dependencies` attribute.
- Its traits come first, by name, then its structs, its generators, and its
  bodiless declarations, the program's own before the package's.
- The module is verified before it is printed: each op's verifier, then
  each call's callee against the module's symbols (`verify_symbol_uses`,
  no package).

## Given names

A value is printed with its given name, `r<N>`, joined to Pliron's unique
id (`r14_v3`). The given name is the value's register: the passes, the
elaborator, the VM's loader, and the export read it (`value_register`),
and attributes such as `mojito.try_error_slots` name registers by number.
So an artifact keeps its given names, and the reader refuses a text with
them erased. MLIR's value names are cosmetic; this is a divergence, filed on
the roadmap.

## Locations

Each op's location is the fused span the emitter gives it, with the line
and column of its source, and the text ends in Pliron's location alias table (`!N = ...`). The reader
keeps the span's offsets and file; `exec` places nothing.

## Determinism

The module is cloned into a fresh context and printed once
(`print::named_text`): given names come from registers, and the unique ids
from the fresh context's allocation order. Two writes of one program give
the same bytes, and a read artifact reprints to the bytes it was read
from.

## Reading

`read_artifact` parses the text as a module into a fresh context
(`print::parse_module`), checks its version, verifies it as above and by
`verify-parameters`, and checks that each value is named. What it declares is
its own ops, whose verifiers check each signature. A module that
links a package is refused. Text that begins with `mojito-mir ` is format 1 and
is refused by name, with how to upgrade it.

`run_artifact` then lowers a body that keeps its slots with `lower-lit`,
elaborates from the entry roots, cloning the generators of the module it
read, finishes the concrete program with the
optimizing pipeline, and runs it on the VM. `mojito opt FILE` with no pass
prints the artifact it read, and `--pass elaborate-generators` elaborates it,
which leaves plain dialect text of `kgen.func`s.

## Cost

The module text is 1.28 to 1.40 times format 1's bytes (hello_world: 4.0 MB
to 5.2 MB). Pliron's parser dominates the read: in release, `exec` of
hello_world's artifact takes about 0.45 s, against 0.14 s for format 1. A
Pliron bytecode would win it back; that waits on a Pliron release.

## Frozen artifacts

`tests/snapshots/artifacts/*.mlir` are the frozen format 1 artifacts,
written at minors 1.0 to 1.291, as the last build that read them converted
them, and `vm_lowered_memory_ops.mlir`, written by hand in format 2. `tests/artifact_exec_test.rs` runs them. A rule
added to the dialects' verifiers holds them too, so one that breaks it is
repaired to what a compiler writes, as `vm_aggregate_ops.mlir` was when its
struct recorded none of the members its ops name.
