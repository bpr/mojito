# MIR pass tests

`tests/mir_pass_test.rs` runs one trial per `<pass>/<case>.mir` here, after
MLIR's `mlir-opt` golden tests, for the passes that still run on MIR:
drop elaboration (`elaborate-drops`) and `lower-lit`. Every pass after
`lower-lit` runs on the dialects, and its cases are dialect text under
`tests/dialect_passes` (`tests/dialect_passes/README.md`).

The directory names a registered pass (`analysis::pass_named`). A trial
checks the input is canonical, runs the pass through `analysis::opt`
(which verifies after the pass), prints the `functions:` section with
`mir::text::disassemble_functions`, and compares it with `<case>.expected`.
Only that section is pinned, so a MIR format bump breaks no expected file;
the reader still loads an input written at an older minor version.

## The op phase on the dialects

Each `lower-lit` case with a `<case>.expected` also runs as
`mir_pass::lower-lit::<case>::dialect_ops`: the input, imported keeping
its slots, goes through the dialects' copy of the op phase
(`dialect::transforms::lower_lit_ops`), is exported, and goes through
MIR's type phase (`mir::lower_lit_types`); the printed `functions:`
section must be the same `<case>.expected`. An input the parametric
import refuses fails that trial, so a `lower-lit` case holds only forms a
drop-elaborated body can.

Each such case also runs as `mir_pass::lower-lit::<case>::dialect_lit`:
both phases run on the dialects (`dialect::transforms::lower_lit`), and
the exported body must print the same `<case>.expected`.

## Destructor insertion on the dialects

Each `elaborate-drops` case with a `<case>.expected` also runs as
`mir_pass::elaborate-drops::<case>::dialect_drops`: each body is imported
keeping its slots and gets, from the dialects' copy of destructor
insertion
(`dialect::transforms::check_lifetimes::LifetimeCheck::insert_destructors`),
the drops at its stores, its deaths, and its partly built receiver's
drops, then copy elision
(`LifetimeCheck::optimize_copy_destroys`), then the destructor calls
(`LifetimeCheck::emit_destructor_calls`: pack refinement, memory-only
registers' drops through storage, and each death's destructor named and
called), then its copies and moves named and lowered to their
constructors' calls (`LifetimeCheck::lower_copies_and_moves`); the
module initializer gets the drops at its stores, the destructor calls,
and the lowering of its copies and moves alone. So the whole pass runs
on the dialects. Each is exported, counting the registers MIR's body
counts (those copy elision erased included); the printed `functions:`
section must be the same `<case>.expected`.
The import needs each callee declared, each register a body counts
named, and each memory-only operand of a borrowing callee passed by
address, as production bodies have them,
so a case spells an `Int` operator as a call of a declared function
(`int_add`) and declares each overload of `print` it calls (`print1`,
`print2`). A memory-only value a borrowing callee reads is the
`ref.make` of its slot, and one an owning callee takes is passed by value
(`take`); a case about a register's death borrows a register-passable
struct (`register_drop_named.mir`'s `Noisy` row), which stays in its
register and is passed by value. Each body's `registers` equals the
registers it names.

## Error cases

A case with a `<case>.error` file beside it expects failure, after
`mlir-opt -verify-diagnostics`: the trial runs the pass through
`analysis::opt`, skips the canonical check, and compares the error's
report with `<case>.error`. `opt` verifies its input when it loads it, so
an input that does not verify fails at load, before the pass runs
(`elaborate-drops/double_drop.mir` is the doubled-drop reproducer). The
`lower-lit` directory holds the inputs the MIR verifier refuses at load,
whatever pass they name: a receiver passed by value to a by-address
dispatch, a default or call naming a struct rather than its `__init__`, an
indirect call's result of the wrong type, and a `pointer.destroy` in a
lowered body. A pass whose output does not verify is pinned by a unit test
in `analysis::opt` instead. Create an empty `<case>.error` and bless it as
below. Labels are `<pass>/<case>.mir`, so the reports hold no machine
path.

## Adding a case

1. `elaborate-drops` takes pre-drop MIR, which the CLI does not print, so
   emit it with drop elaboration skipped in a scratch build, or rebuild a
   printed body's regions by hand (`if`, `loop`,
   `break`/`continue`/`yield`) and remove the `drop.*` lines (when no copy
   elision or deinit refinement is in play). Its output keeps the
   regions, as `lower-lit` reads them. A `lower-lit` case needs the
   `lifetime.keep_alive` and `interiors.invalidate` markers, so emit it
   with a binary from before the pass or from pre-drop text, as for
   `elaborate-drops`.
2. Trim the artifact by hand to the case's own functions, their `decls`
   rows, the `structs` rows they name, and the `traits` rows their calls
   through a trait bound (`__trait_dispatch.…`) bind, with the traits those
   refine (`scripts/trim-mir-artifact` keeps them). Rename the program's
   own `files` path to a bare file name.
3. Make it canonical: `mojito opt case.pre.mir > <pass>/<case>.mir`.
4. Bless the expectation:
   `UPDATE_EXPECT=1 cargo nextest run --test mir_pass_test`, then read the
   new `<case>.expected` and check it shows what the case is about. An
   `elaborate-drops` or `lower-lit` case must also pass its dialect
   trials, none of which is ignored, so it holds only forms the
   parametric import takes.

`mojito opt --pass NAME [--pass NAME]… FILE` prints the whole artifact after
the passes, for inspecting a case by hand.
