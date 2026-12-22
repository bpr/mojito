# Dialect pass tests

`tests/dialect_pass_test.rs` runs one trial per `<pass>/<case>.mlir` here,
after MLIR's `mlir-opt` golden tests. The directory names a pass over the
dialects (`mojito::dialect::transforms::pass_named`), and every such pass
has a directory. A case is a `builtin.module` in dialect text, as
`mojito opt` prints it: a trial reads it
(`mojito::dialect::print::parse_module`), checks that it prints back as it
reads (`print::named_text`), verifies it, runs the pass, verifies it again,
and compares the printed module with `<case>.expected` (`UPDATE_EXPECT=1`
rewrites it).

```sh
cargo nextest run --test dialect_pass_test
```

A case holds `kgen.func` ops, the elaborator's concrete output, or
`kgen.generator` ops, the program before elaboration. A pass of the
pre-elaboration pipeline alone (`remove-unused-params`, `inline-parametric`,
`eliminate-dead-symbols`) reads generators, and so does
`lower-semantic-cf`, which reads them before `lower-lit`, keeping their
slots; a pass of the concrete
pipeline alone (`automatic-inline`, `always-inline`,
`dead-argument-elimination`, `eliminate-dead-concrete-symbols`,
`eliminate-duplicate-functions`, `lower-arg-conventions`) reads funcs; a
pass upstream nests on either reads the case's own form. Values keep the
names the import gives them, `r<N>` after the register each stands for,
since a pass over generators reads a value's register by its name. The
module links no package: every callee the case calls is a function of the
module.

Upstream runs `eliminate-dead-symbols` over generators and again over the
concrete program, where every call names its callee.
`eliminate-dead-concrete-symbols` is the directory of the second run, and
`eliminate-dead-symbols` the first's.

`always-inline` is `automatic-inline` at upstream's `-O0`: its cases mark
the callees it splices `always`, `nodebug`, or `builtin`, and leave an
undecorated callee's call in place. A case pinning the splice of a generic
callee belongs under `inline-parametric`, since `automatic-inline` splices
concrete bodies alone.

## Error cases

A case with a `<case>.error` file beside it expects failure, after
`mlir-opt -verify-diagnostics`: reading the text, the verifier before or
after the pass, or the pass itself refuses it, and the report is compared
with `<case>.error`. A MIR input the MIR verifier refuses is a `lower-lit`
error case under `tests/mir_passes`, since `opt` refuses it as it loads.

## Adding a case

Write it from a real compile, keeping what the case pins:

1. Write a small Mojo program and print its artifact as the
   pre-elaboration pipeline reads it: `MOJITO_PRE_ELABORATION=0 mojito
   emit-mir prog.mojo > prog.mir` (`docs/artifact-format.md`). For a pass
   of the concrete pipeline, print the concrete program instead. The
   program is valid Mojo: run it at the pin too, since Mojito still
   accepts some programs the pin rejects.
2. Trim it to the functions the case is about and what they name:
   `scripts/trim-artifact prog.mir FUNCTION... | mojito opt - > case.mir`,
   naming each generator to keep (`main` and the library bodies the
   program reaches become `kgen.extern_generator`s unless named, and are
   dropped unless a kept op names them). The script also shortens every
   path in the location aliases to a bare file name, and `opt` verifies
   the cut.
3. Import it: `mojito opt --emit-dialect case.mir > <pass>/<case>.mlir`.
   A body that keeps its slots is lowered by `lower-lit` first, as the
   pipeline lowers every body before the dialects read it. The import
   refuses a shape the pipeline never makes, such as a call of a function
   the module does not declare. A case about a later run of the pass,
   which reads bodies earlier passes changed, holds the module as that run
   reads it: run the passes before it over the import
   (`mojito opt --pass remove-unused-params …`) and keep their output as
   the `.mlir`, naming them in a comment atop `<case>.mojo`
   (`inline-parametric/transparent_wrapper_priced.mojo`).
4. Bless the expectation: `mojito opt --pass <pass> <pass>/<case>.mlir >
   <pass>/<case>.expected`, or `UPDATE_EXPECT=1 cargo nextest run --test
   dialect_pass_test`, then read it and check it shows what the case is
   about.

A `lower-semantic-cf` case reads a body before `lower-lit`, which step 3
would run, so its `.mlir` is the module the parametric import makes of
the trimmed program (`mojito::dialect::import::import_parametric_program`,
as `check-lifetimes` imports a compile's bodies), its `traits` list
emptied, passed once through `mojito opt` to print as it reads. The MIR
of step 1 is then the program's lowering, before drop elaboration
(`CompiledProgram::mir`). Its `finally_in_a_func` error case is
`simplify-cf/try_with_raise_kept`'s `kgen.func` with its `finally`
region ending in `lit.try_yield`.

Keep the program beside its case as `<case>.mojo`
(`eliminate-dead-symbols/unreached_generics.mojo`).

`mojito opt --pass NAME [--pass NAME]… FILE` runs passes over a case by
hand and prints the module.
