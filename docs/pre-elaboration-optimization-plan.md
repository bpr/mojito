# Pre-Elaboration Optimization: Staged Plan

**Status:** plan recorded 2026-10-13. Stages 1 (R777), 2 (R778), 3
(R779), 4 (R780), 5 (R781), and 6 (R782, its intraprocedural core) have
landed, as has stage 11's `Mem2Reg` in its no-variant case (R787), and so
has the post-elaboration pipeline (R840). The scheduled
tasks are [`docs/roadmap.md`](roadmap.md) tracks `measure` (counting and
testing) and `pmir` (the passes); this document is their design record and
is updated as stages land.

**Goal.** Shrink each generic body once, before the elaborator copies it,
as upstream does, so that the cost of generic instantiation grows with what
a program uses rather than with the slack in every generic body it reaches.

## What Mojo does

Upstream's compiler walkthrough
(`Mojo/docs/compiler/MojoCompilerWalkthrough.md` in the `modular` repository,
"Phase 3: Pre-Elaboration Optimization") runs a pass pipeline on the
parametric KGEN IR after the semantic checks, the lifetime checks, and
destructor insertion, and before the elaborator instantiates anything. Its
stated reason is "fewer, smaller, simpler generators are faster to
instantiate (e.g. better for elaborator caching)". The passes it names
are below, as the walkthrough lists them. `Mojo/docs/compiler/manual/PassesAndIR.md`
lists each once, in the order `RemoveUnusedParams`, `EliminateDeadSymbols`,
`SROA`, `Mem2Reg`, `Canonicalizer`, `InlineParametric`, `SCCP`, and so on,
but the pinned compiler runs them in repeated rounds. `mojo build
--mlir-timing --mlir-timing-display=tree` on a small generic program shows:

```text
RemoveUnusedParams, EliminateDeadSymbols,
'kgen.generator' Pipeline: SROA, Mem2Reg, Canonicalizer
InlineParametric, RemoveUnusedParams, EliminateDeadSymbols,
'kgen.generator' Pipeline: SROA, Mem2Reg, SCCP, Canonicalizer
RemoveUnusedParams, EliminateDeadSymbols, InlineParametric,
'kgen.generator' Pipeline: SROA, Mem2Reg, Canonicalizer
RemoveUnusedParams, EliminateDeadSymbols,
'kgen.generator' Pipeline: CSEPass
ElaborateGenerators
'kgen.func' Pipelines: SROA, Mem2Reg, SCCP, Canonicalizer, CSEPass
```

That tree is the default level. The pin's pipeline builder
(`Mojo/lib/Compiler/Pipeline/Pipeline.cpp`, `buildGenerateLibraryPipeline`
and `buildFirstOptPipeline`) gates the passes by optimization level:

- At every level: `EliminateDeadSymbols`, one `InlineParametric`
  (`nodebugOnly`) before elaboration, and after it `LowerArgConventions`,
  `Mem2Reg`, `AutomaticInline`, and the guaranteed `SROA`, `Mem2Reg`, and
  `Canonicalizer`.
- At `-O1` and above: the generator `SROA`/`Mem2Reg`/`SCCP`/`Canonicalizer`
  rounds and the second `InlineParametric`.
- At `-O2` and above: `RemoveUnusedParams`.

So `MOJITO_PRE_ELABORATION=0` is not the pin's `-O0`: the switch also drops
the one `InlineParametric`. It keeps the pin's every-level
post-elaboration passes (`analysis::MANDATORY_PIPELINE`):
`lower-arg-conventions`, the `mem-2-reg` the pin runs between it and
`AutomaticInline` (R2988), `always-inline` with its fold of each
single-exit inlined scope, and the guaranteed `sroa`, `mem-2-reg`, and
`canonicalize` (R2167). A default that only `RemoveUnusedParams` keeps from being
evaluated is evaluated at the pin's `-O0` too (`unused_argument_instances`
prints `side`), so that difference is the pin's, not a defect. A pin probe
of compile-time output must compile a fresh copy of the source: `mojo run`
reuses a cached compilation, and a cached run prints nothing at compile
time.

So `SCCP` is always followed by a `Canonicalizer`: MLIR's `SCCP` replaces
values it proves constant but never rewrites a terminator, and the
`Canonicalizer` keeps the arm of an `hlcf.if` whose condition is now static
(`RemoveStaticCondition`). Upstream uses no `cf` dialect: its generators
hold run-time control flow as structured `hlcf` region ops until
`LowerControlFlow`, after elaboration.
Upstream also folds again on each concrete function after elaboration;
Mojito's post-elaboration pipeline runs `simplify-cf`, `sccp`, and
`canonicalize` there, on the instances' regions (R840, R881,
`docs/architecture.md` §Post-Elaboration Pipeline).

| Pass | Purpose, as the walkthrough states it |
|---|---|
| `SROA` | Scalar replacement of aggregates, on generators |
| `Mem2Reg` | Promote memory to registers, on generators |
| `Canonicalizer` | Apply rewrite patterns |
| `InlineParametric` | Inline `nodebug` functions and small functions before elaboration |
| `SCCP` | Sparse conditional constant propagation |
| `ApplyInliner` | Handle `apply` operator inlining |
| `EliminateDeadSymbols` | Remove unreferenced generators |
| `RemoveUnusedParams` | Clean up unused parameters |

Inlining at this stage is deliberately narrow. The walkthrough restricts it
to `always_inline_no_debug` functions and "certain small functions",
because inlining too much before elaboration "increases pressure on the
elaborator and reduces cache granularity".

## What Mojito does

Nothing. No pass transforms MIR between drop elaboration and the
elaborator, and none transforms it after. `native::mono` copies each generic
body exactly as lowering and drop elaboration left it, once per distinct
instance key (`InstanceKey`: template, owner, and every argument), for both
backends. `docs/parametric-mir-plan.md` named pre-elaboration optimization
among what it did not attempt; this plan is that attempt.

The arrangement upstream's order implies is already in place:

- every body is checked once, with its parameters symbolic;
- ownership is checked and drops are inserted on the parametric MIR, before
  the elaborator (`CompiledProgram::elaborated_mir`, `src/compiler.rs`);
- an imported package body is emitted when the elaborator first reaches it,
  and its drops are inserted then, before the package's finish
  (`dialect::package::BodyFinish`, set in `src/package.rs`), once per body
  and not once per instance;
- the elaborator instantiates only what a worklist from the entry roots
  reaches.

So the pipeline has two seams and they are both per generator: the
program's own bodies after `elaborate_drops_program`, and each package body
in the finishing hook after `elaborate_drops_function`.

The program seam now runs the dialects' copy of the pipeline on the
program's `kgen.generator` ops, imported right after `lower-lit`
(`CompiledProgram::lit_lowered_mir`), as upstream builds it after
`LowerLIT` (R3262), and the package seam runs the same copy on each
package body as it is first materialized, in the package's one context
(R3358 and R3500, W2.5b and W4.11b of `docs/pliron-backend-pivot-plan.md`). MIR's copy has no production
caller left.

## Measure first

A pass is worth landing only if it shrinks what the elaborator produces, or
the work it does, on real programs, and only if it changes no program's
behavior. The `measure` track makes both visible:

1. **Expansion counters** *(done, R771)*. Under `--timings`, `elaborate`
   reports `generators`, `generator_instances`, `generator_instructions`
   (the reached generic bodies), `generator_instance_instructions`, and
   `concrete_instructions` (the whole concrete output), and the same three
   sizes in blocks (`generator_blocks`, `generator_instance_blocks`,
   `concrete_blocks`, R836); `docs/performance.md` §3 defines them. The ratio of `generator_instance_instructions` to
   `generator_instructions` is the expansion the passes attack.
2. **A corpus report and a committed baseline** *(done, R772)*.
   `scripts/instantiation-report` runs the counters over `assets/ok` and
   `benchmarks/compile` and writes one row per fixture, plus a `total` row,
   to the committed `benchmarks/instantiation.tsv`, so a pass's effect is a
   diff of that file; `docs/performance.md` §3 records the first numbers.
3. **A ratchet** *(done, R773)*. `scripts/instantiation-report --check`,
   the overnight gate's last step, fails when the concrete instruction total
   over the fixtures elaborated in both the baseline and the fresh run
   differs from the committed one, or when a fixture stops elaborating, so a
   later change cannot give back what a pass won without committing it.
4. **Benchmarks that instantiate a lot** *(done, R774)*.
   `benchmarks/compile/collections_many.mojo` reaches many instances of the
   bundled collections, `nested_generics.mojo` nests generic types deeply,
   and `trait_defaults.mojo` calls trait defaults through many conformers;
   `docs/performance.md` §3 records their counters.
5. **A switch and a differential.** The pre-elaboration pipeline can be
   turned off (*done, R777*: `MOJITO_PRE_ELABORATION=0`, or
   `Compiler::with_pre_elaboration(false)`), and a corpus test checks that every
   `assets/ok`, `assets/extensions/ok`, and `assets/runtime_error` fixture
   prints and traps the same with it on and off (*done, R775*: the
   `pre_elaboration::*` group). The VM stays the oracle: a pass is correct
   only if the VM cannot tell it ran.
6. **Pass tests.** *Done, R776.* A pass is tested as MIR text in, MIR text
   out, through the existing textual round trip (`mir::text`), beside a
   focused fixture that runs: a pass adds its cases under
   `tests/mir_passes/<pass-name>/` (`tests/mir_passes/README.md`), and
   `mojito opt --pass NAME` runs it by hand.

## The passes

Each pass runs on parametric MIR, must keep it verifying
(`mir::verify` runs after each pass under debug builds), and must keep
every instruction that does not declare itself free of effects, as MLIR
does (`MirInstr::would_be_trivially_dead`): no drop, consume, or ownership
mark defines a result, and each counts as an effect. The passes live in `mojito-analysis`, beside drop
elaboration, which already rewrites MIR; the root crate wires them into both
seams, so no new crate edge is needed.

In order:

1. **The seam** *(done, R777)*. An empty pipeline (`analysis::PIPELINE`)
   at both seams, with the switch, so the later passes are additions to a
   list; `docs/architecture.md` §Pre-Elaboration Pipeline describes it.
2. **Dead generators** (`EliminateDeadSymbols`) *(done, R778)*. Drop the
   program's own generic bodies that no root reaches before the other
   passes run. The elaborator already ignores them, so this saves pass
   time, not output size. It never applies to a package build, which never
   reaches the program seam. Dead concrete functions and struct
   declarations go too, rooted at the entry roots and the compilation's
   exports (R834).
3. **Cleanup** (`Canonicalizer`, first part) *(done, R779)*. Remove
   unreachable blocks and instructions whose results nothing reads and that
   have no effect, in the `canonicalize` pass, which the later
   `Canonicalizer` stages extend with patterns rather than replace. Lowering
   leaves few of either: generator-instance instructions fall by about 1 %
   (`docs/performance.md`).
4. **Copy propagation** (`Canonicalizer`, second part) *(done, R780)*.
   Forward an identity copy's operand to its readers, so lowering's
   temporaries do not survive into every instance: a `value.copy` of a
   scalar, pointer, `None`, or SIMD lane folds (`MirInstr::forwarded_operand`).
   A copy of a register-passable trivial aggregate (vector SIMD,
   `StringLiteral`, a `TrivialRegisterPassable` struct) folds too
   (`MirDeclarations::copy_is_identity`; R930 lifted its sole-reader
   condition once an owned parameter's callee copies such a value), as
   upstream's loads of such values are SSA values; any other struct copy,
   a tuple's included, or a type-parameter copy may run `__copyinit__` and
   stays; a type-parameter copy that an instance makes trivial is forwarded by the
   post-elaboration `canonicalize` (R840; R839 records the question).
   *Pass-through blocks (R836).* `canonicalize` also threads empty blocks
   that only jump on, folds a branch whose arms meet, and merges a block
   into its single jump predecessor: corpus concrete blocks fall by 10.4 %,
   generator-instance blocks by 13 %. These are MLIR's CFG patterns
   standing in for upstream's structure, where a join or latch is no
   block; the structural gap is its own `pmir` entry.
5. **Constant propagation** (`SCCP`) *(done, R781)*. The `sccp` pass folds
   what is constant without the parameters: built-in operators,
   literal materializations to `Int` and `Float64`, and identity copies over
   scalar constants (`MirInstr::folded_constant`), and nothing where the
   compile-time folder and the VM could disagree. A second `canonicalize`
   after it folds the branches it decides, as upstream's second round
   runs `SCCP, Canonicalizer`. A parameter read is left to the elaborator,
   which folds the read per instance, and the post-elaboration pipeline then
folds the operators over it (R840);
   a materialization to `UInt` or a one-lane SIMD type folds to a typed
   `Const::Value` (R841), and so does a literal splatted to a SIMD type
   of any width (R847). Generator-instance
   instructions fall by 6.5 % (`docs/performance.md`), almost all of it
   literal materializations.
6. **Unused parameters** (`RemoveUnusedParams`) *(done, R782)*. The
   `remove-unused-params` pass records on each generic body
   (`MirFunction::removed_params`) its own compile-time parameters that
   neither its body nor its signature reads, and the elaborator leaves
   their arguments out of the instance key and the instance symbol
   (`f$mono` for `f[n]` whose every argument went). The read analysis
   (`mir::unread_parameters`) is a structural walk of the body's and the
   signature's serialized form, as MLIR walks every attribute and type,
   plus a value parameter's slot reads; a parameter read only by another
   parameter's default is unread, as on the pin, and a drop of a scalar
   slot is no read. It runs in each of `PIPELINE`'s rounds, as upstream's
   does, and each run records the unread set afresh: a parameter only
   grows removable as the cleanup passes erase reads, so the last round's
   run decides (R869). Upstream also
   rewrites the generator's signature and its callers' arguments; Mojito
   keeps both and binds the argument the body never reads. A runtime
   argument a free function never uses but to drop a value whose drop runs
   no code goes first, as upstream's `identifyUnusedArguments` does
   (`MirFunction::removed_args`, R997): the parameters only its type named
   are then unread, and the pass adds the generator's clone without the
   argument, upstream's `_REMOVED_ARG` clone (`f$REMOVED$ARG`), and
   rewrites every direct call in the program to call it and pass no
   operand for the argument (R1263), keeping the full one for any other
   use. The package seam clones a package body the same way, and every
   call of a package generator, from the program or another package body,
   names its clone (R3101), as the pin's program calls a package's
   `ignores_REMOVED_ARG`. The pass walks
   the call graph callees first, as upstream's does, so a parameter only
   forwarded to a removed callee parameter is removed too (R907); a
   forward around a cycle stays a read, as on the pin. A nested body
   removes the enclosing parameters it never reads, and its enclosing
   function reads through it only the rest (R908). A static method
   removes the struct parameters it never reads, and a static call's
   receiver forwards them (R909). A nested `def`, captures included, and a
   borrowed `*args` lose their unused arguments as a free function does
   (R1014): a nested body's calls by name are direct calls (R1037) and
   reduce as any direct call's, and only a body a closure or function
   value names keeps its full generator, which reads every binder. The
   pin goes further than this core: it
   removes a nested generic `def`'s own unread parameters, a `comptime
   for` nested body's, a struct parameter a method with a receiver
   ignores or that only spells a by-address argument's type, and a few
   forwards Mojito still counts; each is a `pmir` entry.
   Corpus generator instances fall by 16 of 30 543
   (`docs/performance.md`): the bundled library has almost no unread
   parameter, so the stage's effect is the program's own and the
   interprocedural residues'.
7. **`@always_inline` reaches MIR.** A function's MIR declaration records
   the inline level its decorator names, as upstream's function op does:
   `always`, `nodebug`, `builtin` (`@always_inline("builtin")`), or `never`
   (`@no_inline`), with `automatic` for none (`InlineLevel`, MIR text 1.61).
   The checker rejects the operands and conflicting pairs the pin rejects.
   `@inline(level)`, which the pinned std spells far more often, is not yet
   read, so the bundled library's markings wait on it.
8. **Restricted inlining** (`InlineParametric`, landed for closed
   callees). `inline-parametric` opens the second round, after the first
   `canonicalize`, runs again in the third, before its `canonicalize`, as
   upstream's does (R869), and runs at both seams: over the program's own bodies
   callees first (the call graph's strongly connected components
   bottom-up), and over each package body as it is finished. It replaces a
   call to an `@always_inline("nodebug")` or `@always_inline("builtin")`
   function with the callee's finished body, so the callee's drops come
   with it, and every inlined register takes the call site's location. A
   callee on a cycle of such calls stays a call. The pin's restriction,
   observed through elaboration diagnostics (a `comptime assert` in the
   callee fails inside the caller's instantiation once it is inlined):
   - `nodebug` and `builtin` callees inline at any size (640 statements
     still inline), with loops, branches, early returns, `raises`, `mut`
     and owned parameters, `ref` results, keyword and default arguments,
     variadics, value parameters, struct methods and constructors, nested
     `def`s, transitive chains, and calls inside the caller's `try`; a
     `nodebug` destructor is inlined at the value's death.
   - Plain `@always_inline` callees inline only below a size bound, a
     count of the operations left after the first round: 31 `s += x`
     statements inline and 32 do not, ten `if`s and not eleven, seven
     `if`/`else`s and not eight, four `while` loops and not five, fifteen
     `s += f(x)` calls and not sixteen, one `print` of an `Int` and not
     two, and no `for range` loop. Mojito's `inline_cost` prices its own
     MIR to the same boundaries (R923, R1075), and prices a body spliced
     since the last `mem-2-reg` before any cleanup, as the pin measures a
     callee right after splicing its own callees.
   - Nothing else inlines: a plain `def`, `@no_inline`, a trait-dispatched
     call, and a few `String`-literal shapes stay calls; a recursive
     `@always_inline` function is an error. A callee holding a `try`
     inlines below the bound, as Mojito's does (R1288).

   Mojito inlines a callee whatever its compile-time parameters, binding
   every binder kind the call's arguments reach through one map
   (`ParamBindings`) and one substitution over the body, as upstream
   substitutes every parameter alike (R1078): type and value binders,
   callable binders bound to the function the call's register names,
   packs, an owner's binders from the receiver's or constructed type's
   arguments with its origin arguments binding nothing, and `where`
   clauses and conditional availability dropped as judged at the call. A
   `read` argument binds the caller's place the call retained or loaded,
   through a reference the block made or a reference register included,
   or a fresh slot for an owned, scalar, or trivially copied one, or one
   the caller lends its owned temporary through. What still keeps a call:
   a copy- or move-capturing body a sibling captures (R1104) and a
   raising `deinit` callee passed a field, which takes a copy of it
   (R1106); a small plain `@always_inline` callee inlines too
   (R923); a callee that reaches a cycle of followed calls keeps its
   call, as on the pin (R924); the pin's refusal Mojito lacks is R925 (a
   recursive `@always_inline` function, an error on the pin). The
   corpus holds no `nodebug` or `builtin` callee outside
   `assets/ok/always_inline_nodebug_calls.mojo`, so the stage's corpus
   effect waits on the bundled library's markings (stage 10), as
   `EliminateDeadSymbols`' waits on the passes after it.
9. **Trait default wrappers** (landed, R785). A trait default is its
   trait's member `Trait.method`, one function over `_Self`, reached
   through a forwarding wrapper per conformer. Upstream's
   `synthesizeDefaultTraitMethodWrapper` marks every wrapper
   `@always_inline("nodebug")`, and Mojito's wrapper declaration carries the
   same level (`CheckedDefaultWrapper::INLINE`), so `inline-parametric`
   replaces a statically resolved call with the wrapper's forwarding call
   and the wrapper instance drops out of the concrete program.
   - A call reached by trait dispatch keeps the wrapper instance, on the
     pin too: the callee is unknown before elaboration, and upstream's
     post-elaboration pipeline has no inliner.
   - The pin also inlines a parametric conformer's wrapper (`B[k].m`) and
     the `mut self`, raising, generic, and keyword-call shapes, which
     Mojito inlines too (R916–R920).
10. **The bundled library marks what upstream marks.** Upstream's std puts
    `@always_inline` on most small methods. Mojito's bundled std has none, so
    the inliner has nothing to act on until the library carries upstream's
    markings.
11. **Memory traffic** (`Mem2Reg`, `SROA`). Promote a generic body's
    variable slots to registers, and split aggregates.
    - `Mem2Reg` landed as `mem-2-reg` (R787) for its no-variant case, at
      both seams: in the first three rounds over generators' locals,
      including those whose types name the generator's binders (R1266), and after elaboration behind `lower-arg-conventions`, which
      stores each register-passable argument into a local first, as
      upstream's `LowerArgConventions` does. Once drops are elaborated, a
      slot of a type with no destructor and an identity copy carries no
      ownership effect, so no ownership state is rewritten.
    - A slot whose reads merge two stores is carried through region
      values on a structured body, as `processRegion` carries it (R927),
      a `try` included, through `lit.try`'s results and its handler's and
      `else`'s arguments (R1264).
    - `SROA` landed as `sroa` (R928) before each `Mem2Reg`, at both seams,
      with `struct.create` as its value-level construction and upstream's
      `kgen.struct` folds in `canonicalize`. It splits a struct whose
      fields the slot type's arguments resolve (R1266), whatever its drop
      runs, a memory-only slot once the calls taking it by address are
      inlined (R1267), and a register-passable struct argument the entry
      stores into a local (R1268); pointer fields (R2181, R2182) still keep the
      slot.
12. **Generator CSE** (`CSEPass`) *(done, R926)*. The fourth round ends
    with the post-elaboration `cse`, which walks a structured body's
    regions with MLIR's scoping, so `PIPELINE` now holds every pass of the
    pin's four rounds.

`ApplyInliner` has no counterpart: Mojito has no `apply` operator.

## What would stop a stage

- A pass that changes any `assets/ok` output under the differential. The
  pass is wrong, whatever the counters say.
- A pass whose corpus effect is within noise. It is not landed, and the
  reason goes to `docs/non-goals.md`. A pass that only removes work for the
  passes after it, as `EliminateDeadSymbols` does, is judged with them.
- The native debug-correlation premise (`tests/heavy/`) failing because an
  instruction lost its span. A pass keeps each surviving instruction's span
  and gives an inlined instruction its call site's.

## Documents touched as stages land

- `docs/architecture.md`: the pipeline gains its pre-elaboration stage at
  the seam's landing.
- `docs/performance.md`: each pass records its corpus numbers.
- `docs/mir-text-format.md`: the `@always_inline` attribute.
- `docs/features.md`: only where a program's behavior is visible, which for
  an optimization pass should be nowhere.
