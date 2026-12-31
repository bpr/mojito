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
`eliminate-dead-symbols`) reads generators, and so do the passes of
upstream's `buildLowerLITPipeline`, `lower-semantic-cf`,
`check-lifetimes`, and `lower-lit`, which read them keeping their slots, and
`verify-parameters`, which reads them at any point; a
pass of the concrete pipeline alone (`automatic-inline`, `always-inline`,
`dead-argument-elimination`, `eliminate-dead-concrete-symbols`,
`eliminate-duplicate-functions`, `ensure-no-parameters`, `kgen-verifier`,
`lower-arg-conventions`) reads funcs; a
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

`check-lifetimes` is upstream's `CheckLifetimes`: it checks initialization,
moves, origins, and loans, then inserts each destructor. It reads a body
after `lower-semantic-cf`, so its case holds no `finally` left to copy, and
it finds a destructor, copy, or move constructor in the module's
declarations, so a case declares each one its deaths call. The module
initializer is elaborated as production elaborates it: the drops at its
stores, its destructor calls, and the lowering of its copies and moves
alone. A memory-only value a borrowing callee reads is passed by the
address of its slot, so a case about a register's death borrows a
register-passable struct, which stays in its register
(`check-lifetimes/register_drop_named.mlir`). A `lower-lit` case needs the
markers that pass erases, so it holds a module `check-lifetimes` left.

`verify-parameters`, `ensure-no-parameters`, and `kgen-verifier` change
nothing, so their clean cases print as they read. Each of their refused cases
is a clean module beside it with one name, one type, or one record edited by
hand, listed atop the clean case's `.mojo`. A slot added to hold a refused
type is named `probe`.

## Error cases

A case with a `<case>.error` file beside it expects failure, after
`mlir-opt -verify-diagnostics`: reading the text, the verifier before or
after the pass, or the pass itself refuses it, and the report is compared
with `<case>.error`. A `check-lifetimes` error case is a compile's module
with an operand edited by hand, or the module `import-mojo` prints of a
program the pass refuses; its `<case>.mojo` says which
(`check-lifetimes/use_after_move.mojo`). Its report starts with the location
of the use it refuses, when the case keeps that of the value or the op, and is
otherwise the module's. A rule of an op's verifier, or of
the symbol uses, that no pass is about has its case in
`tests/dialect_verifier/`.

## Cases unit tests read

What a pass reads of a body, but does not print, is a unit test over a case's
input, read by `print::tests::pass_case`
(`crates/mojito-dialect/src/print.rs`): `owned_values` and `register_loans`
under `check-lifetimes` hold one generator for each fact
`transforms/check_lifetimes/tests/` asks.

## Adding a case

Write it from a real compile, keeping what the case pins. A case about one
rule over a few ops, such as which loads `cse` merges, may be written by hand
instead, in the form of `tests/dialect_verifier/README.md` ("A rule of one
op"): it has no `.mojo` beside it, and `mojito opt -` makes it canonical.

1. Write a small Mojo program and print its artifact as the
   pre-elaboration pipeline reads it: `MOJITO_PRE_ELABORATION=0 mojito
   emit-mir prog.mojo > prog.mir` (`docs/artifact-format.md`). The
   program is valid Mojo: run it at the pin too, since Mojito still
   accepts some programs the pin rejects.
2. Trim it to the functions the case is about and what they name:
   `scripts/trim-artifact prog.mir FUNCTION... | mojito opt - > case.mir`,
   naming each generator to keep (`main` and the library bodies the
   program reaches become `kgen.extern_generator`s unless named, and are
   dropped unless a kept op names them). The script also shortens every
   path in the location aliases to a bare file name, and `opt` verifies
   the cut.
3. Print it as dialect text: `mojito opt --emit-dialect case.mir >
   <pass>/<case>.mlir`, which refuses a shape the pipeline never makes,
   such as a call of a function the module does not declare. For a pass of
   the concrete pipeline, elaborate it too: `mojito opt --pass
   elaborate-generators case.mir > <pass>/<case>.mlir`, from `main` or,
   when the cut kept no `main`, from each generator of no parameters. Keep
   the body of each function those reach. A case about a later run of the pass,
   which reads bodies earlier passes changed, holds the module as that run
   reads it: run the passes before it over that text
   (`mojito opt --pass remove-unused-params …`) and keep their output as
   the `.mlir`, naming them in a comment atop `<case>.mojo`
   (`inline-parametric/transparent_wrapper_priced.mojo`).
4. Bless the expectation: `mojito opt --pass <pass> <pass>/<case>.mlir >
   <pass>/<case>.expected`, or `UPDATE_EXPECT=1 cargo nextest run --test
   dialect_pass_test`, then read it and check it shows what the case is
   about.

A `lower-semantic-cf`, `check-lifetimes`, or `lower-lit` case reads a body
before it is lowered, which `emit-mir` never prints. Start from
`mojito import-mojo prog.mojo | mojito opt --link - > prog.mlir`, the
module the passes begin from, in place of step 1, and skip step 3, since it
is dialect text already. `--link` declares what the program names of `std`,
which the module links:

```sh
scripts/trim-artifact prog.mlir FUNCTION... --extern S.__deinit__ |
  mojito opt --pass lower-semantic-cf - > check-lifetimes/<case>.mlir
```

`--extern SYMBOL` keeps a function no kept op names: before
`check-lifetimes` no op names a dying value's destructor, and the pass
refuses a death whose destructor the module does not declare. Give `opt`
the passes before the case's own: none for `lower-semantic-cf`, and
`check-lifetimes` too for `lower-lit`.

`lower-semantic-cf`'s `finally_in_a_func` error case is
`simplify-cf/try_with_raise_kept`'s `kgen.func` with its `finally`
region ending in `lit.try_yield`.

Keep the program beside its case as `<case>.mojo`
(`eliminate-dead-symbols/unreached_generics.mojo`).

`mojito opt --pass NAME [--pass NAME]… FILE` runs passes over a case by
hand and prints the module.
