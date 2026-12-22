# MIR pass tests

`tests/mir_pass_test.rs` runs one trial per `<pass>/<case>.mir` here, after
MLIR's `mlir-opt` golden tests, for the passes `mojito opt` runs over an
artifact before the dialects' registered passes: drop elaboration
(`elaborate-drops`) and `lower-lit`. Both run on the dialects since R3275;
no pass runs on MIR. Every pass after `lower-lit` reads dialect text, and
its cases are under `tests/dialect_passes`
(`tests/dialect_passes/README.md`).

The directory names a registered artifact pass
(`dialect::transforms::artifact_passes::artifact_pass_named`). A trial
checks the input is canonical, runs the pass through that module's `opt`,
and prints the `functions:` section with `mir::text::disassemble_functions`,
comparing it with `<case>.expected`. `opt` imports every body keeping its
slots (`import_parametric_program`), each counting the registers it names,
runs the pass over the module (`check_lifetimes::elaborate_drops`, or
`lower_lit::lower_lit`), verifies the module, and exports it, each body
again counting the registers it names, verified as MIR. Only the
`functions:` section is pinned, so a MIR format bump breaks no expected
file; the reader still loads an input written at an older minor version.

The module initializer is elaborated as production elaborates it: the
drops at its stores, its destructor calls, and the lowering of its copies
and moves alone.

The import needs each callee declared, each register a body counts
named, and each memory-only operand of a borrowing callee passed by
address, as production bodies have them, so a case spells an `Int`
operator as a call of a declared function (`int_add`) and declares each
overload of `print` it calls (`print1`, `print2`). A memory-only value a
borrowing callee reads is the `ref.make` of its slot, and one an owning
callee takes is passed by value (`take`); a case about a register's death
borrows a register-passable struct (`register_drop_named.mir`'s `Noisy`
row), which stays in its register and is passed by value. Each body's
`registers` equals the registers it names.

## Error cases

A case with a `<case>.error` file beside it expects failure, after
`mlir-opt -verify-diagnostics`: the trial runs the pass through `opt`,
skips the canonical check, and compares the error's report with
`<case>.error`. `opt` verifies its input when it loads it, so an input
that does not verify fails at load, before the pass runs
(`elaborate-drops/double_drop.mir` is the doubled-drop reproducer). The
`lower-lit` directory holds the inputs the MIR verifier refuses at load,
whatever pass they name: a receiver passed by value to a by-address
dispatch, a default or call naming a struct rather than its `__init__`, an
indirect call's result of the wrong type, and a `pointer.destroy` in a
lowered body. Create an empty `<case>.error` and bless it as below. Labels
are `<pass>/<case>.mir`, so the reports hold no machine path.

## Adding a case

1. `elaborate-drops` takes MIR as the lowering leaves it, which the CLI
   does not print, so rebuild a printed body's regions by hand (`if`,
   `loop`, `break`/`continue`/`yield`) and remove the `drop.*` lines (when
   no copy elision or deinit refinement is in play). Its output keeps the
   regions, as `lower-lit` reads them. A `lower-lit` case needs the
   `lifetime.keep_alive` and `interiors.invalidate` markers, so write it
   from pre-drop text run through `mojito opt --pass elaborate-drops`.
2. Trim the artifact by hand to the case's own functions, their `decls`
   rows, the `structs` rows they name, and the `traits` rows their calls
   through a trait bound (`__trait_dispatch.…`) bind, with the traits those
   refine. Rename the program's own `files` path to a bare file name.
3. Make it canonical, and bless the expectation:
   `UPDATE_EXPECT=1 cargo nextest run --test mir_pass_test` rewrites an
   input's `functions:` section that is not canonical, then the new
   `<case>.expected`; read it and check it shows what the case is about.

Since R3285 nothing prints MIR text, which these cases spell: `emit-mir`
and `mojito opt` print an artifact module (`docs/artifact-format.md`). So
a new case is written from an existing case's text, until both passes'
cases move to `tests/dialect_passes` (R3454).

`mojito opt --pass NAME [--pass NAME]… FILE` prints the whole artifact after
the passes, as a module, for inspecting a case by hand.
