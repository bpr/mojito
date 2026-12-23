# Mojito Artifact Format, Version 2.0

This document is the normative description of a Mojito artifact: what
`mojito emit-mir` writes, and what `mojito exec` runs and `mojito opt`
reads and writes. The code that owns it is
`crates/mojito-dialect/src/artifact.rs` (`dialect::artifact`). Format 1, MIR
text, is described in `docs/mir-text-format.md`; it is still read, and no
longer written.

## The module

An artifact is the text of one `builtin.module @main`, the dialects' module
of the program it holds, as `docs/notes/hlcf-dialect.md` describes each op.
The module carries the version as an attribute, which its print gives its
own line:

```text
builtin.module @main
  [mojito_artifact_version: mojito.artifact_version <2, 0>]
{
  ^block1v1():
    lit.trait_decl ...
```

`mojito.artifact_version<major, minor>` (`ArtifactVersionAttr`, under the
key `mojito_artifact_version`) is the format's version. Major 1 is MIR
text, so the module format starts at 2. A reader refuses a module without
the attribute ("not an artifact"), another major, or a newer minor, as the
format 1 reader refuses a newer minor. A module without the attribute is
plain dialect text, the form `mojito emit-dialect` and `mojito import-mojo`
print and the pass goldens under `tests/dialect_passes` hold. `import-mojo`
prints bodies whose drops are not elaborated, which `exec` would run
without a destructor, so its module is no artifact.

## Content

The module holds the artifact program (`CompiledProgram::artifact_mir`):
the program's own generators after the pre-elaboration pipeline, and the
package bodies its elaboration reached, as a linked executable holds only
what its entry points reach.

- Every declaration is materialized (`Declarations::materialized`), so the
  module links no package and carries no `dependencies` attribute.
- The import is `import::import_parametric_program`: each lowered body is
  a `kgen.generator`, a body keeping its variable slots holds them (only
  `mojito opt` writes one, from a format 1 artifact), and each bodiless
  declaration is a `kgen.extern_generator`. Each body counts the registers it names and no
  more.
- The module is verified before it is printed: each op's verifier, then
  each call's callee against the module's symbols (`verify_symbol_uses`,
  no package).

## Given names

A value is printed with its given name, `r<N>`, joined to Pliron's unique
id (`r14_v3`). The given name is the value's register: the passes, the
elaborator, the VM's loader, and the export read it (`value_register`),
and attributes such as `mojito.try_error_slots` name registers by number.
So an artifact keeps its given names, and a text with them erased does not
read back. MLIR's value names are cosmetic; this is a divergence, filed on
the roadmap.

## Locations

Each op's location is the fused MIR span the import gives it, with the line
and column the writer's source map fills (`CompiledProgram::source_point`),
and the text ends in Pliron's location alias table (`!N = ...`). The reader
keeps the span's offsets and file; `exec` places nothing, as it placed
nothing for format 1.

## Determinism

The module is cloned into a fresh context and printed once
(`print::named_text`): given names come from registers, and the unique ids
from the fresh context's allocation order. Two writes of one program give
the same bytes, and a read artifact reprints to the bytes it was read
from.

## Reading

`read_artifact` dispatches on the text:

- Text that begins with `mojito-mir ` is format 1, loaded and verified as
  MIR (`mir::text::load_artifact`), its diagnostics at spans of the text.
- Anything else is parsed as a module into a fresh context
  (`print::parse_module`), its version checked, verified as above, and
  exported to the program it stands for (`export_program`, no package),
  which is verified as MIR, whose verifier holds rules no op's verifier
  does yet (R3286).

`run_artifact` then lowers a body that keeps its slots with `lower-lit`,
elaborates from the entry roots, cloning the generators of the module it
read (a format 1 artifact is imported as one first), finishes the concrete program with the
optimizing pipeline, and runs it on the VM. `mojito opt FILE` with no pass
writes any artifact it reads in this format, so it upgrades a format 1
artifact.

## Cost

The module text is 1.28 to 1.40 times format 1's bytes (hello_world: 4.0 MB
to 5.2 MB). Pliron's parser dominates the read: in release, `exec` of
hello_world's artifact takes about 0.45 s, against 0.14 s for format 1. A
Pliron bytecode would win it back; that waits on a Pliron release.

## Frozen artifacts

`tests/snapshots/mir/*.mir` are format 1 artifacts written at minors 1.0 to
1.291, three of them real compiles trimmed to the bodies their entries
reach (`frozen_*.mir`). `frozen_artifacts_and_their_new_forms_run_alike`
(`tests/artifact_exec_test.rs`) reads each, writes its module form, reads
that back, and requires the same program and the same run.
