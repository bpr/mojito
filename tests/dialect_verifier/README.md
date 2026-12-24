# Dialect verifier tests

`tests/dialect_pass_test.rs` runs one trial per `<dialect>/<case>.mlir` here,
in the shape of upstream's verifier tests (`kgen-errors.mlir`,
`kgen-verify-errors.mlir`, `hlcf-errors.mlir`, which `kgen-opt
-verify-diagnostics` runs with no pass). The directory names the dialect of
the op whose rule the case pins. A case is a `builtin.module` in dialect
text, as `mojito opt` prints it.

- A case with a `<case>.error` file is refused, and the report is compared
  with that file (`UPDATE_EXPECT=1` rewrites it).
- A case without one verifies, and prints back as it reads.

Each op's own verifier runs, then the module's symbol uses
(`kgen::call::verify_symbol_uses`), as after each pass of a debug build. A
rule that needs only the op belongs to the op's `Verify`. One that needs a
declaration, such as whether an argument is passed by address, belongs to the
symbol uses.

```sh
cargo nextest run --test dialect_pass_test dialect_verifier
```

## Adding a case

Each rule has a clean module and a refused one. The refused one is the clean
one with an operand, a type, or an attribute edited by hand, cut to the
function it is about, so the two differ in what the rule reads alone.

1. Write a small Mojo program and run it at the pin.
2. Print it with `mojito import-mojo prog.mojo | mojito opt --link -`, cut it
   with `scripts/trim-artifact`, and pass it through `mojito opt -`, as
   `tests/dialect_passes/README.md` describes for a case read before it is
   lowered. A struct or a trait no rule reads can be deleted from the module,
   and so can a struct's conformances. A struct whose field a place steps
   to stays: the case is read with no package, so only the module can
   declare it.
3. Keep the program beside the clean case as `<case>.mojo`, whose comment
   names the refused cases made from it and any edit the clean one has.
4. Edit a copy for each refused case, and read its report: it must be the
   rule's, not that of an earlier check the edit also broke.
