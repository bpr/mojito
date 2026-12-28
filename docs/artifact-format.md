# Mojito Artifact Format, Version 2.3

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
  [mojito_artifact_version: mojito.artifact_version <2, 3>]
{
  ^block1v1():
    lit.trait_decl ...
```

`mojito.artifact_version<major, minor>` (`ArtifactVersionAttr`, under the
key `mojito_artifact_version`) is the format's version. Major 1 is MIR
text, so the module format starts at 2. A reader refuses a module without
the attribute ("not an artifact"), another major, or a newer minor. Minor 1
adds the function whose default a function type's argument takes
(`Declared<"use" []>`, `PogDefault::Declared`), where 2.0 held only that it has
one (`Elided`), which this reader still reads. Minor 2 adds where a function
type's `where` clause is written (`Located<clause, file, start, end>`,
`ConstraintPayload::Located`), and names a function type's own parameters by
position (`$contract`, and `$contract^1` a signature further out) where 2.1
gave each function type an owner of its own (`$callable:…`), which this reader
still reads. Minor 3 names the parameters of every other generator type the
same way, where 2.2 gave them all one owner (`$generator`), which this reader
still reads, and holds a generator that yields a function as one over a
generator of no parameters over the function. A module without the attribute is
plain dialect text, the form `mojito emit-dialect` and `mojito import-mojo`
print and the pass goldens under `tests/dialect_passes` hold. `import-mojo`
prints what the emitter built, linking `std`, its drops not elaborated and
its ownership not checked, so its module is no artifact.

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
