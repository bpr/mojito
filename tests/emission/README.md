# Emission tests

`tests/emission_test.rs` runs one trial per `<directory>/<case>.mojo` here,
after upstream's `Mojo/test/mojo-parser`: a case is a Mojo program with the
ops expected of it written beside each function, and its `# RUN:` lines name
the point of the pipeline they are matched at. The matcher is
`tests/filecheck/mod.rs`, a subset of LLVM's `FileCheck`.

```sh
cargo nextest run --test emission_test
cargo nextest run --test emission_test emission::exprs::subscripts
```

A trial writes the ops it matched to
`target/tmp/emission/<directory>/<case>.<PREFIX>.mlir`, whether it passes or
fails, and a failure names the file. Read it to write a check. It holds the
functions of the case's own program alone, each op on a line, with its types
in full. LLVM's `FileCheck <case>.mojo --input-file <that file>` reads the
same lines and prints a longer report.

| Directory | What its cases hold |
| --- | --- |
| `decls` | signatures, slots, parameters, and the collectors a call builds |
| `exprs` | literals, operands, operators, receivers, subscripts, members, closures, and function values |
| `statements` | control flow and iteration |
| `params` | compile-time values, branches, arguments, defaults, and templates |
| `lifetimes` | loans, temporaries, and where each value dies |
| `lowering` | what is lowered before the elaborator, and after it |

## The `# RUN:` lines

Each is one of these, spelled exactly. The runner calls the driver at that
point and starts no process.

| Command | Ops |
| --- | --- |
| `mojito import-mojo %s` | what the emitter built, no pass run and no ownership checked |
| `mojito import-mojo %s \| mojito opt -lower-semantic-cf -check-lifetimes` | with each destructor inserted, slots kept |
| `mojito emit-mir %s` | what the elaborator reads |
| `mojito emit-mir %s \| mojito opt -elaborate-generators` | the instances the VM runs. It alone needs a `main` |

Then ` | FileCheck %s`, with ` --check-prefix=NAME` when a case has more
than one. Check a claim at the earliest point that shows it. The last two
cost seconds in a debug build, and the first two almost nothing.

## Writing a case

- Begin each function's checks with a `CHECK-LABEL` on its generator, so that
  no check matches in another function:
  `kgen.generator {{.*}}mojito_symbol: builtin.string "name"`.
- Capture every printed value (`[[SLOT:[a-z0-9_]+]] = lit.var_decl`) and never
  write its number, nor an origin's or a block's.
- Never match a file's path. Cases are read by their absolute path.
- Spell a type only as far as the claim needs.
- A `CHECK-NOT` passes on any text it misspells. Its text must be what a
  positive check matches, in this case, another, or a golden of
  `tests/dialect_passes`. Before keeping any check, change what it reads and
  see it fail.
- A `CHECK-NOT` guards only the gap between the checks around it. Repeat it in
  each gap it must hold across.
- A name is not read in the check that defines it. To state that two parts of
  a line are equal, capture the first and read it in a `CHECK-SAME`.
- `{{.*}}` takes the longest match, so one followed by text that the line
  repeats, as an op's type repeats its operands', skips to the last of them.
  Spell what stands between, or use `{{[^,]*}}`.
- An op's callee is named again in its attributes. To count calls, match
  `kgen.func_symbol <"name"`.
- The program is valid Mojo: the pin compiles it, with a `main` appended when
  it has none. `union` stands for the pin's `__union`. A program that
  `check-lifetimes` refuses, here and in the pin, still emits ops to match. It
  has a file of its own, whose header says so
  (`lifetimes/stale_reference.mojo`).

A `CHECK` directive that is misspelled, a name no check defined, and a name
defined under a `-NOT` are errors.
