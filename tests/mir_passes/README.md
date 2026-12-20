# MIR pass tests

`tests/mir_pass_test.rs` runs one trial per `<pass>/<case>.mir` here, after
MLIR's `mlir-opt` golden tests. The directory names a registered pass
(`analysis::pass_named`). A trial checks the input is canonical, runs the
pass through `analysis::opt` (which verifies after the pass), prints the
`functions:` section with `mir::text::disassemble_functions`, and compares
it with `<case>.expected`. Only that section is pinned, so a MIR format bump
breaks no expected file; the reader still loads an input written at an older
minor version.

## The dialect trials

The same target runs each case again through
the pass over `kgen.func` ops that stands for the directory's
(`mojito::dialect::transforms::pass_named`), as
`dialect_pass::<pass>::<case>`: the case is imported, verified, run, verified,
and exported, and its whole text must be the MIR pass's output, whose
`functions:` section the MIR trial compares with `.expected`. A module counts
no registers, so the MIR pass's bodies are trimmed to the registers they name
first. A pass upstream nests on generators as well
(`RegisteredPass::generators`) runs over the case's `kgen.generator` ops too,
and over those alone when the case holds a generic function or a declaration
without a body, which no concrete program does; one that runs before
elaboration alone, as `remove-unused-params` and the `eliminate-dead-symbols`
run over generators do, runs over no concrete module
(`RegisteredPass::concrete`). A case `UNIMPORTABLE` names (below) passes
its dialect trial when the import refuses it. A directory no such pass answers is
named in `NOT_PORTED` (`tests/mir_pass_test.rs`). An unlisted one fails, as
does a listed one whose pass has been ported. A case of a ported pass that
spells a shape a later slice ports is named in `PARTIAL`, beside the roadmap
entry that owns the shape: its trial over generators passes while the two
passes' programs differ, or the dialects' pass refuses it, and fails once
they agree, so its row goes with the slice that makes it match.

A case must be one the dialects can import: a built-in operator takes
`!kgen.simd` lanes (`kgen_simd { … }`), not the `Int` struct, and every
callee has a `decls` row and a body, as the elaborator leaves every concrete
callee (a `print` a case keeps as a call is declared `inline: never`). A
method is called by a direct `call` of it, receiver first, as the
elaborator leaves a resolved method call.

Each case of the inliners' directories is also imported, checked to export
as it came, and priced function by function as MIR prices its body
(`dialect_price::<pass>::<case>`,
`mojito::dialect::transforms::inline_cost`): an `automatic-inline` case on
its `kgen.func`s, elaborated, and an `inline-parametric` case on its
`kgen.generator`s, before elaboration. An `automatic-inline` case holding a
generic body, which no concrete program does, is not priced, and an
`inline-parametric` case `UNIMPORTABLE` lists passes while the import
refuses it. Each importable `inline-parametric` case `PARTIAL` does not list
is also run through the pass on both sides and each function it leaves
priced as the next price reads it
(`dialect_fresh_price::inline-parametric::<case>`): MIR's with the splices
its run recorded in the body (`MirFunction::fresh_splices`), the dialects'
with the records their run handed out (`InlineParametricRun::fresh`).
`fresh_splice_priced` is the case whose kept call those records alone
decide. A case
pinning the splice of a generic callee, as `ref_result_pointer_binder_inlined`
does, belongs under `inline-parametric`, whose callee is declared
`inline: always`, since `automatic-inline` splices concrete bodies alone.
`always-inline` is the same pass at upstream's `-O0`: its cases, seeded
from `automatic-inline`'s, mark the callees it splices `always`,
`nodebug`, or `builtin`, and leave an undecorated callee's call in place.
An error case (`<case>.error`) has no dialect
trial: its input never reaches the pass, as `mlir-opt
-verify-diagnostics` checks the verifier, and its MIR trial already pins
the refusal.

```sh
cargo nextest run --test mir_pass_test dialect_pass
```

Each case of `remove-unused-params` and `inline-parametric`, whose input is
what `remove-unused-params` reads, the pipeline's first pass, is imported as
generators, and each generator's unused arguments are found on its
`kgen.generator` as MIR finds them in its body
(`dialect_census::<pass>::<case>`,
`mojito::dialect::transforms::unused_arguments` against
`mojito::analysis::unused_arguments_through_calls`), with each callee's
removals at hand: the arguments the MIR pass records it removed. Each
generator's unread compile-time parameters, and the callees that relied
on, are found so too (`mojito::dialect::transforms::unused_parameters`
against `mojito::analysis::unread_parameters_through_calls`), over the
body without the arguments the generator's record removed, with each other
callee's, nested body's, and lifted body's recorded removals at hand. An input the import
refuses, a snippet the pipeline never makes, is named in `UNIMPORTABLE`
(`tests/mir_pass_test.rs`) until it is rewritten from a real compile
(R3263); a listed case that imports fails.

Upstream runs `eliminate-dead-symbols` over generators and again over the
concrete program, where every call names its callee.
`eliminate-dead-concrete-symbols` is the directory of the second run, and
`eliminate-dead-symbols` the first's.

## Error cases

A case with a `<case>.error` file beside it expects failure, after
`mlir-opt -verify-diagnostics`: the trial runs the pass through
`analysis::opt`, skips the canonical check, and compares the error's
report with `<case>.error`. `opt` verifies its input when it loads it, so
an input that does not verify fails at load, before the pass runs
(`elaborate-drops/double_drop.mir` is the doubled-drop reproducer). A pass
whose output does not verify is pinned by a unit test in
`analysis::opt` instead. Create an empty `<case>.error` and bless it as
below. Labels are `<pass>/<case>.mir`, so the reports hold no machine path.

## Adding a case

1. Write a small Mojo program outside the repository and print its MIR with
   `mojito emit-mir`. A pass in `analysis::PIPELINE` takes this post-drop
   form; emit it with `MOJITO_PRE_ELABORATION=0`, or the pipeline will
   already have run (`eliminate-dead-symbols` would have removed what its
   case is about). The CLI prints that form structured, every region one
   block, as `mir::verify` requires of every body (MIR text 1.88 has no
   CFG terminator, and `opt` refuses an older artifact holding one at
   load), as Mojo has no `cf` dialect. This form is also past `lower-lit`, so it holds no
   `lifetime.keep_alive` or `interiors.invalidate`. `elaborate-drops` takes
   pre-drop MIR, which
   the CLI does not print, so for it emit with drop elaboration skipped in a
   scratch build, or rebuild the printed body's regions by hand (`if`,
   `loop`, `break`/`continue`/`yield`, as in
   `simplify-cf/*.mir`) and remove the `drop.*` lines (when no copy
   elision or deinit refinement is in play). Its output keeps the
   regions, as every pipeline pass reads them. A
   `lower-lit`
   case needs the markers, so emit it with a binary from before the pass or
   from pre-drop text, as for `elaborate-drops`.
2. Trim the artifact by hand to the case's own functions, their `decls`
   rows, the `structs` rows they name, and the `traits` rows their calls
   through a trait bound (`__trait_dispatch.…`) bind, with the traits those
   refine; the verifier checks such a call against its requirement, as it
   checks a direct call against its declaration. Rename the program's own
   `files` path to a bare file name.
3. Make it canonical: `mojito opt case.pre.mir > <pass>/<case>.mir`.
4. Bless the expectation:
   `UPDATE_EXPECT=1 cargo nextest run --test mir_pass_test`, then read the
   new `<case>.expected` and check it shows what the case is about.

## Lowered cases

Every pass after `lower-lit` reads lowered MIR: no slot, one entry
register per parameter, and memory as `pop.stack_allocation`s, GEPs,
loads, and stores. A case written with slots runs `lower-lit` first: the
harness prepends it for every pass but `elaborate-drops` and `lower-lit`
itself, and fails a case whose body keeps its slots past it. Its
`.expected` is therefore lowered too. A case named `lowered_*` is
written in lowered form already, which `lower-lit` leaves as it is. A
body's `remove-unused-params` removals survive the lowering.
Write one from a slot-form case of a concrete body: remove its `drop.var`
and `consume.var` lines, which concrete MIR holds none of, then
`mojito opt --pass lower-lit case.pre.mir > <pass>/lowered_<case>.mir`.
A `ref` binding a `loans.establish` defined in older text has no store
left, so rewrite its reads as loads of the bound storage. `opt` verifies
a program all of whose bodies are lowered with the lowered verifier too.
A parametric case comes straight from `emit-mir` with
`MOJITO_PRE_ELABORATION=0`, whose program bodies `lower-lit` has already
lowered (`inline-parametric/lowered_generic_constructor.mir`). A call in
such text passes every argument its callee defaults, as MIR lowering
fills each one at the call.

`mojito opt --pass NAME [--pass NAME]… FILE` prints the whole artifact after
the passes, for inspecting a case by hand.
