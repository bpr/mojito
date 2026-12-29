# mojo-lite grammar

Grammar for the implemented subset of mojo-lite, written as a **PEG** (parsing
expression grammar). It covers everything currently implemented; update it *before*
adding syntax. mojo-lite is a **subset of Mojo** — every construct here is
valid Mojo, restricted (the grammar may tighten Mojo but never invent syntax it
lacks). A direct `ref` struct field (`var f: ref[o] T`) is a parse error, as
at the pin. The `Origin._subtree` casts, whose fixtures live under
`assets/extensions/` (`docs/non-goals.md`), are upstream syntax the pinned
build rejects semantically rather than a grammar extension. This grammar is
pure syntax: it has no semantic actions or type annotations.

(Supersedes the earlier `mojo-lite.ebnf`.)

## Why PEG

PEG alternation `|` is **ordered**: the first alternative that matches wins, so the
grammar is unambiguous by construction and matches how the recursive-descent / Pratt
parser actually behaves. Left recursion is permitted and is used here for the
left-associative operators.

## Notation

```
rule: alt1 | alt2 | ...    a rule; alternatives are tried left-to-right (ordered)
rule:                      may also be written one alternative per line:
    | alt1
    | alt2
e1 e2        sequence
e1 | e2      ordered choice (first match wins)
( e )        grouping
[ e ]   e?   optional (zero or one)
e*           zero or more
e+           one or more
s.e+         one or more e separated by s     (e.g. ','.expression+ )
'text'       literal terminal (keyword or punctuation)
UPPER        a token produced by the lexer (NAME, INT, STRING, NEWLINE, ...)
&e  !e  ~    positive lookahead / negative lookahead / cut -- available, but no
             current rule needs them
```

## Starting rule

```
file: [statements] EOF
```

`EOF` is the lexer's end-of-input token (`Token::Eof`). Blank lines produce no tokens,
so they never appear in the grammar.

### Comments and keywords (lexer)

`#` begins a comment that runs to the end of the line; the lexer discards it and emits
no token (there is no `COMMENT` token). A **comment-only line** (optional spaces then
`#…`) is treated exactly like a blank line — it produces no `NEWLINE` and never affects
indentation (no `INDENT`/`DEDENT`), so you can comment freely at any indent level. An
**inline** comment (`x = 1  # note`) is dropped but the line's `NEWLINE` is still emitted,
and a `#` inside `( … )`/`[ … ]` is skipped like any other continuation whitespace.

Following the reference tree-sitter Mojo grammar, reserved words split into the ones Mojo
**shares with Python** (`def return pass None and or not if elif else while for in break
continue raise assert try except finally import from as`, plus the `True`/`False` literals) and
the **Mojo-only** ones (`var struct trait comptime raises guard`, and upstream's
`__generator_type`, `__is_run_in_comptime_interpreter`, and the deprecated `__guard`). `Token::keyword` is the single
lookup table. Soft/contextual words such as `mut` (in `mut self`) are **not** reserved — they
lex as identifiers, so they stay usable as ordinary names, matching Mojo. `enum` and `union`
are too: the lexer emits either keyword only where a statement starts with it followed by a
name that is not a keyword (`enum Color:`), and lexes it as an identifier everywhere else.

The words of syntax Mojito does not implement — `match` and `case` (pattern
matching), `class`, `del`, and `yield` — are keywords too, as in current Mojo:
a variable, parameter, field, or imported name spelled by one is a parse
error unless stropped (`` `match` ``), and declaration checking rejects a free
or nested function named by one. A method may still be named `match` or
`case`, and a member access (`s.match()`) still admits every one of them.
`guard` is reserved the same way: `var guard = 1` and `def guard(...)` are
parse errors, while a method or member named `guard` (`s.guard()`) parses.

**Line joining.** A logical line may span several physical lines two ways. *Implicit*:
inside `( … )` / `[ … ]` newlines and indentation are suppressed (the brackets carry the
continuation). *Explicit*: a **backslash immediately before a newline** (`\` then `LF` or
`CRLF`) joins the two physical lines — no `NEWLINE` is emitted and the continued line's
indentation is not significant (matching Mojo's `line_continuation` lexer token). A
backslash *not* immediately followed by a newline is a lex error.

## Statements

```
statements: statement+

statement: compound_stmt | simple_stmt NEWLINE

simple_stmt:
    | var_decl
    | assignment
    | unpack_assignment
    | destructure_assignment
    | augmented_assignment
    | comptime_stmt
    | comptime_assert_stmt
    | assert_stmt
    | return_stmt
    | raise_stmt
    | import_stmt
    | 'pass'
    | 'break'
    | 'continue'
    | mlir_op_stmt
    | expression
# The two `__mlir_op` forms accepted, upstream's `lit.ownership.mark_initialized` and
# `lit.ownership.mark_destroyed` over a place, in the bundled modules that reach
# compiler-private storage (`Tuple.__init__`, `Tuple.consume_elements`).
mlir_op_stmt: '__mlir_op' '.' mlir_ownership_op '(' '__get_mvalue_as_litref' '(' expression ')' ')'
mlir_ownership_op: '`lit.ownership.mark_initialized`' | '`lit.ownership.mark_destroyed`'
# Outside that statement, `__get_mvalue_as_litref(place)` is an ordinary call
# expression, the place's `!lit.ref` value.
# Any other `__mlir_op` form is an expression, an ordinary call of a stropped
# member of `__mlir_op` with named attributes in brackets. The checker admits
# upstream's `pop` ops (`add sub mul div floordiv rem neg abs shl shr cmp cast
# simd.splat simd.and simd.or simd.xor round floor ceil trunc fma
# simd.select simd.extractelement simd.insertelement simd.reduce_and
# simd.reduce_or`) and `index` ops (`add sub mul divs and shrs cmp`), with
# the attributes `pred`,
# `fastmathFlags`, and `_type`, and `pop.call_llvm_intrinsic`, with the
# compile-time expression attributes `intrin` (`"llvm.ctpop".value`),
# `_type`, and `hasSideEffects` (`False.__mlir_i1__()`), and the LLVM
# dialect's `llvm.intr.trap`, which takes nothing, and
# `lit.mojo.version.major`/`minor`/`patch`, which take nothing and give the
# language version's `index` component; every other name is rejected.
mlir_op_expr: '__mlir_op' '.' NAME ['[' mlir_op_attr (',' mlir_op_attr)* ']'] '(' [expression (',' expression)*] ')'
mlir_op_attr: NAME '=' (mlir_attr | type | expression)
# A bracketed attribute is one application of its pieces in any expression
# position, whatever their count: a backtick-stropped piece is attribute text,
# and any other argument (`+`-prefixed or not) is an operand KGEN splices in.
mlir_attr: '__mlir_attr' ('.' NAME | '[' expression (',' expression)* [','] ']')

compound_stmt:
    | function_def
    | struct_def
    | enum_def
    | trait_def
    | if_stmt
    | guard_stmt
    | while_stmt
    | for_stmt
    | match_stmt
    | with_stmt
    | try_stmt
    | comptime_if_stmt
    | comptime_guard_stmt
    | comptime_for_stmt
    | comptime_match_stmt
```

A simple statement is one logical line terminated by `NEWLINE` (no `;`, hence no
multiple-statements-per-line). `assignment` is listed before `expression` so `x = e`
is taken as an assignment rather than a bare expression that then chokes on `=` — PEG
ordering does the disambiguation. A compound statement carries its own block and is
not `NEWLINE`-terminated at this level.

### var_decl, assignment, return

```
var_decl: 'var' NAME [':' type] '=' expression   # annotation optional (inferred var)
assignment: assign_target '=' expression
unpack_assignment: target (',' target)* ','? '=' expression   # a top-level comma ⇒ tuple unpacking
destructure_assignment:
    | 'var' declared_display (',' declared_item)* ','? '=' expression   # every leaf declares
    | 'ref' declared_display (',' declared_item)* ','? '=' expression
    | display_target (',' target_item)* ','? '=' expression
    | target_item (',' target_item)+ ','? '=' expression   # a nested or declaring element
display_target: '(' [target_item (',' target_item)* ','?] ')' | '[' [seq_target (',' seq_target)* ','?] ']'
target_item: 'var' (NAME | display_target) | 'ref' (NAME | display_target) | display_target | target | '_'
seq_target: target_item | '*' target_item                 # at most one star
declared_display: display_target                           # leaves are NAME | '_' | nested displays
declared_item: NAME | '_' | declared_display
augmented_assignment: assign_target aug_op expression
aug_op: '+=' | '-=' | '*=' | '/=' | '//=' | '%=' | '**=' | '&=' | '|=' | '^=' | '<<=' | '>>='
assign_target: conditional                         # any expression; the checker rejects a non-lvalue
target: assign_target                              # a destructuring leaf, likewise any expression
comptime_stmt: 'comptime' NAME [params_decl] [':' type] where_clause* '=' expression
return_stmt: 'return' [expression]
raise_stmt: 'raise' expression
```

`var x: T = e` **declares** a new (mutable) variable. The annotation is **optional**:
`var x = e` **infers** the type from `e` (a numeric literal materializes to its default
kind — `var x = 5` is `Int`, `var f = 3.5` is `Float64`); an inferred `var` of a value
that can't be stored in a binding — a closure or the non-first-class `range` — is a
checker error. `x = e` **re-assigns** an already-declared variable (the value must keep
the declared type — a checker rule, not expressible in the grammar). The parser takes any expression as the
target, as upstream does, and the checker rejects one that is not an lvalue
("expression must be mutable": `1 = 2`, `a + b += 1`). An lvalue is a `NAME`
or a **place** — a field
(`p.x = e`) or index (`xs[i] = e`) chain, nested freely (`p.items[i].x = e`). The
checker requires the place's root to be a mutable location: any variable, or
`self` inside a `mut self` method (writing a field of a read-only `self` is an
error). A place write mutates the root variable's binding **in place** (value
semantics: only that binding changes). A **call** — a function or method call,
or a place chain rooted at one — is a target only when it returns a mutable
reference (`bump(k) = 9`, `p.x_ref() += 1`, `pick(p).y = 4`), `rebind`'s
`ref` overload among them (`rebind[Dest](place) = e`): the write goes
through the returned reference. A call returning a value or an immutable
reference is a checker error, as in Mojo.

`x = e` on an **undeclared** name is a **checker error** (`AssignToUndeclared`):
Mojito requires `var` to introduce a new binding, matching Mojo's move to a single
declaration pathway. A `var` is **block-scoped** — one declared inside an
`if`/`while`/`for` body is not visible after that block, so a value used after a
branch must be `var`-declared before it. A `var x: T` without an initializer is
in scope immediately, but reads still require every reachable path to have
initialized it first.

**Tuple unpacking** binds each target to the corresponding element of the tuple
`e` (a top-level comma in the target list is what marks the statement as a
destructuring). The **declaration** form `var a, b = e` introduces each target as
a fresh `var`; the **bare** form `a, b, … = e` requires every target already in
scope — a `NAME` re-assigns it (keeping its type) or a place (`p.x`) is written,
and an undeclared target is the same `AssignToUndeclared` error. A trailing
comma is allowed (`a, = t`). The destinations' subexpressions are evaluated
first, then the value tuple **once**, then each element is bound to its target.

**Destructuring assignment** generalizes unpacking to a recursive target
(`docs/notes/pattern-matching-evidence.md` records the pin's behavior). A
target leaf is an existing name or place (written), `var NAME` / `ref NAME`
(declared), or `_` (discarded, not read); tuple displays nest freely and a
bracketed display destructures a sequence, with one optional `*` element
taking the slice between the fixed prefix and suffix:
`(var a, (ref b, _)) = pair`, `(xs[0], (xs[1], a)) = v`, `var (x, (y, z)) =
e`, `var (p, q), r = (7, 8), 9`, `var [first, *middle, last] = values`,
`[x, y] = values`. A `var`/`ref` before a display distributes to every leaf
name in it. A flat comma list of names and places (`a, b = t`, `var a, b =
t`, the `unpack_assignment` spelling) is the same statement with a flat
tuple target. A statement-initial `(` or `[` opens a target only when `=`
follows and no leaf declares: `(a + 1).foo()`, `(a, b)`, and
`[1, 2].append(3)` remain expressions, while `(var a, b)` without `=` is an
error. The star of a sequence target takes any target item (`*_`,
`*rest`, `*var rest`, `*xs[0]`, `*[g, *h]`), and a second star is an error.
Tuple targets and sequence targets, starred ones included, run
(`docs/features.md`, Bindings); a nominal subscript leaf of a tuple target
(`xs[i]`) and a sequence target nested in a tuple target are parsed and
rejected by the checker until their roadmap entries land.

**Augmented assignment** `target OP= e` means `target = target OP e` for the seven
arithmetic and integer bitwise/shift operators. The target obeys the same place
rules, and the operator/result must
type-check like the expansion (`i /= 2` is an error when `i: Int`, since `/` yields
`Float64`). The place — and any index inside it — is evaluated **once** (so
`xs[f()] += 1` calls `f` a single time). Still unsupported: chained assignment
(`a = b = c`). `return` outside a function is a checker error.

A place may also be a **SIMD lane** — `v[i] = e` (and `v[i] += e`) writes lane `i`,
where `e` is a same-dtype scalar or a splatting literal (`v[0] = 5`), wrapped to the
element width like construction. A lane may be reached through a field, e.g.
`vec.data[i] = e`.

### import_stmt

```
import_stmt:
    | 'import' dotted_name ['as' NAME]
    | 'from' from_module 'import' import_targets
dotted_name: '.'.NAME+                      # e.g. mypackage.mymodule
from_module: dots [dotted_name]             # leading dots = relative; may be dots only
dots: ('.' | '...')*                        # '.' is 1 level, '...' (Ellipsis) is 3
import_targets: '*' | ','.import_target+
import_target: NAME ['as' NAME]
```

`import mymodule [as alias]` imports a whole module (dotted paths allowed:
`import mypackage.mymodule`). `from module import name [as alias], ...` imports specific
names, `from module import *` imports all (discouraged in Mojo, but valid). The module
may be **relative** — leading dots give the level (`from .mymodule import X`, `from .
import X`, `from ..pkg import X`); because the lexer tokenizes `...` as a single
ellipsis, a 3-dot level (`from ...pkg import X`) is read as one `...` (plus any further
`.`). **`from module import …` is now resolved** by a link pass (`src/module.rs`): when
a file path is given (`mojo-lite run FILE`), the module is loaded from a `.mojo` file
relative to the importing file's directory (`collections` → `collections.mojo`, dotted
`a.b` → `a/b.mojo`, relative dots climb directories). Ordinary directories may
form intermediate namespaces. A directory containing `__init__.mojo` is a source
package, wins over a same-named source module, and imports in that initializer re-export names
from the package. Every prefix of an absolute dotted import becomes a namespace;
submodules otherwise require an explicit import or initializer re-export.
Top-level declarations (`def`/`struct`/`trait`/`comptime`, excluding
`main`) receive module-qualified internal identities before being flattened. Plain
qualified imports, module/member aliases, wildcard privacy for underscore names,
lexically scoped imports, dots-only sibling imports, transitive imports, and collision
isolation are resolved by the linker. A second explicit import may repeat the same
target, but it cannot bind the same local name to a different declaration; an exact
self-import is diagnosed without disabling distinct mutual-import cycles. Executable
top-level code is invalid rather than an import-time side effect. Compiled package
artifacts and imports from stdin remain unsupported.

### function_def

```
function_def: decorators 'def' NAME [params_decl] '(' [params] ')' function_effect* [capture_list] ['->' result_type] where_clause* [accesses_clause] ':' block
decorators: decorator*
decorator: '@' dotted_name ['(' [args] ')'] NEWLINE   # general — any name; the checker validates each site (see Decorators below)
dotted_name: NAME ('.' NAME)*
params: ','.param_item+ [',']
param_item:
    | '/'                                  # positional-only marker
    | '*'                                  # keyword-only marker (bare)
    | [convention] '*' NAME ':' type       # *args; `var *args: *Ts` may be transferred
    | 'var' '**' NAME ':' type             # keyword variadic collector
    | [convention] NAME ':' type ['=' expression]   # regular, optional default
convention: 'imm' | 'mut' | 'var' | 'out' | 'ref' [origin_spec] | 'deinit'
function_effect: 'raises' [type] | 'thin' | 'abi' '(' ... ')'
function_type_where: where_clause*   # after the optional '->' result; binds to the
                                     # INNERMOST function type (a nested function-type
                                     # result consumes a following 'where' itself)
capture_list: '{' [capture_entry (',' capture_entry)* [',']] '}'
where_clause: 'where' expression
accesses_clause: '__accesses' '(' (STRING | ','.access_specifier+ [',']) ')'
access_specifier:
    | ('none' | 'imm' | 'mut') expression  # the origin's access: an argument, field, or element path, or an origin
    | 'nested_origins' '=' expression      # at most once; no mode exists for it to name yet
capture_entry:
    | [('imm' | 'mut' | 'ref' | 'var')] NAME ['^']
    | ('imm' | 'mut' | 'ref' | 'var') ['^']
origin_spec: '[' ','.expression+ ']'   # origins (an expression, a named origin, origin_of(...), or '_'),
                                       # plus at most one AddressSpace operand, in any position
reference_binding: 'ref' NAME '=' expression
```

`__accesses`, `none`, and `nested_origins` are contextual names, not keywords.
The STRING form is `"__unsafe_nested_origins_read_only"` or
`"__unsafe_nested_origins_read_none"`, alone in the clause, and promises what the
decorator of that name does. A second clause is a parse error. A clause on a
function type is not supported yet.

Every parameter is typed; omitting `-> type` means the function returns `None`. The
full Mojo parameter grammar is **parsed**. **Default values** (`b: Int = 2`) and a
trailing **`*args` homogeneous variadic** (`*values: Int`, a `VariadicList[T, is_owned]` in the body)
are *implemented* for non-generic free `def`s. Generic
`[*Types: Bound](var *values: *Types)` declarations also accept heterogeneous
values, check each value against `Bound`, and support pack length queries and
compile-time iteration/indexing for statically evident call arguments.
Specialization exposes the concrete type at each pack index. A transferred pack
can round-trip through `Tuple[*Types](*values^)`; this is a Tuple construction
rule, not general spreading into fixed-arity calls. Homogeneous `var **kwargs: T` is
also implemented: the call builds an owned self-hosted `StringDict[T]` of the
unmatched keyword pairs, in call order, and passes it to the collector. Free,
generic, instance, static, and bounded-trait calls share this binder. A collector
can be consumed and forwarded as the final call argument with `**kwargs^`; the
callee must also declare a compatible collector, and no keyword the callee's
named parameters leave over may join the forward. The declaration-side `var` is
required; bare `**kwargs: T` is rejected, while call-site forwarding keeps the
`**kwargs^` spelling. A single `out result: T` is a caller-transparent named
result, on a function or a method (`def flip(deinit self, out result:
Pair)`); a second named result, and one beside a `->` result, are rejected
as upstream rejects them.
A `convention` word is only a convention when a parameter name follows it, so `imm`,
`mut`, `ref`, etc. remain usable as parameter names (`def f(imm: Int)`, `def f(ref:
Int)`). The legacy `read` convention is a hard error with a migration
diagnostic (`'read' was removed; use 'imm'`), matching upstream's removal;
`read` survives only as an ordinary parameter name (`def f(read: Int)`).
Ordering is parsed leniently. The **`ref` convention** (parametric-mutability
reference) may carry an **origin specifier** — `ref[origin] x` — whose contents (an
arbitrary expression treated as `origin_of(...)`, a named origin, or `_` for an unbound
origin) are retained in the AST for checked resolution. The checker classifies the
operands by type, as upstream does: one whose type is `AddressSpace`
(`AddressSpace.generic`, `AddressSpace(1)`, or a binder `a: AddressSpace`) is the
reference's address space, in any position and at most once (`ref[o, a] x`,
`ref[AddressSpace.generic] x`); every other operand is an origin, the origins
forming a union. A specifier naming no address space, and a bare `ref`, is in
`AddressSpace.generic`; one naming no origin infers it as a bare `ref` does. A member may be wrapped in
the immutable-origin capability cast `ImmOrigin(origin)` (equivalently
`Origin[mut=False](origin)`), which pins the reference's capability
to read-only independent of the inner origin parameter's own `mut=` while
keeping its provenance (the upgrade direction, `MutOrigin(origin)`, is
rejected). The removed `Origin[mut=...].cast_from[origin]` spelling still
parses and is rejected by the checker, since `Origin` declares no
`cast_from`. The call
form is also an ordinary origin argument (a struct or
`Pointer` origin slot, an `unsafe_origin_cast` target), and a bracket
holding it is classified by its base as any bracket is. Named
`Origin[mut=...]` parameters and the `//` infer-only marker are likewise
retained; the marker is followed by `,` or the closing `]`, so `[T: Copyable
// U: AnyType]` is upstream's "expected ']' for parameter list". Any other
bound name, `ImmOrigin` and `MutOrigin` included, records as spelled: those
two are library aliases of `Origin`, and the check resolves an origin alias
in a bound as any type. `Origin`'s `mut` is infer-only (before its `//`), so
a positional argument (`o: Origin[True]`) parses and is the check's
"invalid call to 'Origin': unexpected parameter", as on the pin.
Signature-level origin inference and substitution remain deferred.
Origin positions also recognize two member projections as ordinary member
syntax (no dedicated productions): `base._get_owned_interior["tag"]` names a
collection-owned interior generation, and the terminal `base._subtree` names
the experimental conservative subtree form — accepted in `Pointer` origin
arguments and `origin_cast` targets, rejected in `ref [...]` clauses.
A bracketed projection index accepts a qualified struct binder as well as an
expression, so a parameterized associated type applies over the enclosing
struct's own origin (`Self.InnerType[Self.o]`, upstream's spelling, alongside
the bare `Self.InnerType[o]`).
An optional `params_decl` list (see **Parameterization** below) makes the
function generic: its type/value parameters are in scope as bare `NAME`s in the
signature and body (e.g. `def first[T: Copyable & Movable](p: Pair[T]) -> T`, or
`def repeat[count: Int](msg: String)` with `count` a value parameter).

A `where` clause accepts either a constraint expression or the current
diagnostic form `(constraint, "message")`. The latter must be a two-element
tuple whose second element is a string literal. The checker retains the message
with the compiled constraint and reports it when specialization fails; the
message does not change implication or conditional-conformance semantics.
A declaration may carry several trailing clauses (`where (c1, "m1") where
(c2, "m2")`); each clause is retained independently and a failing application
reports the failing clause's own message.

The optional **`raises`** effect (before a capture list and `->`) marks a function that may raise an
error (Mojo's `def` is non-raising by default). An error type may follow (`raises
ValidationError`); a contextual `where` after a bare `raises` starts the
declaration's constraint clauses rather than naming an error type (`def f(...)
raises where conforms_to(T, Deinitable):`), so an error type literally named
`where` is not expressible. Calls must be protected by `try` or propagated by an enclosing
function with the same concrete error contract. Effects survive free/method
overload selection, callable values, trait requirements, and bounded dispatch;
`raises Never` is nonraising. Methods and trait requirements take the same
optional effect. `thin` and `raises` may appear in either order; the parser
normalizes the sequence while retaining the raising contract. The removed
`capturing` effect is a parse error with the pin's text ("the 'capturing'
function effect is no longer supported; use a closure capture list like
'{var}' or '{mut x}' instead") wherever it is spelled: a declaration, a
method, a lambda, or a function type.

A current Mojo closure writes its capture list directly after declaration effects:
`def inner() raises {imm x, mut y}:`. A bare captured name means `imm`; bare
`imm`/`mut`/`ref`/`var` supplies the convention for otherwise-unlisted free
variables. `imm` and `mut` retain immutable or mutable references, `ref` retains
the captured origin's mutability, `var name` copies at declaration time, and
`var name^` (or `name^`) transfers at declaration time. Only `var` or a bare
name may carry `^`, and at most one default convention is allowed. `{}` is an
explicit empty environment. A reference capture stores a live handle but does
not hold a persistent loan from declaration until invocation: intervening outer
access remains legal, and an `imm` closure observes the then-current value when
called. The call is still checked under the capture's access convention. The removed
`unified {capture-list}` spelling is rejected with a contextual parse error
pointing at the current post-effects `{...}` position. The removed legacy
closure decorators are parse errors on any `def` or method, with the pin's
texts: `@parameter` and `@__parameter` ("'@parameter' closures are no longer
supported; remove the decorator and declare the captures in a capture list
like '{var}' or '{mut x}'", naming the spelling used), and `@__copy_capture`
and `@__move_capture` ("'@__copy_capture' is no longer supported; list the
captures in a capture list like '{var x}' instead").

### Parameterization (generics)

```
params_decl: '[' ','.param_marker_or_decl+ ']'
param_marker_or_decl:
    | '//'                                   # infer-only marker
    | '/'                                    # positional-only marker
    | '*'                                    # keyword-only marker (bare)
    | param_decl
param_decl: ['*'] NAME ':' expression ['=' expression]
                                             # a type/callable parameter (or pack), or a value parameter
```

A `//` after a bare `*` or after a pack is the pin's "cannot specify '//' marker
after '*' marker in parameter list". The other orders the pin rejects are not
checked.

A bound is one expression, as upstream parses it (`|`, `==`, `not`, and a
ternary are inside it), converted in the type context as an annotation is
and classified:

- an `&` composition (however parenthesized), with at most one function
  type in any position, is the bound's members, each kept as its
  expression, and its callable bound (`T: (Copyable & Movable)`, `T:
  m.Greet & Copyable`, `F: def(Int) & Copyable`, `F: (def(Int) -> Int) &
  ImplicitlyCopyable`); a second function type is the pin's "trait
  composition must not contain more than one closure type"; the check
  requires every other member to be a trait, and a member that is not is
  the left operand's missing `__and__`, as at the pin (`x: List[Int] &
  Copyable` is "'AnyStruct[List[Int]]' does not implement the '__and__'
  method");
- a lone function type is the callable bound;
- a lone name (a trait, `Self`, `ImmOrigin`) is the one bound;
- any other type (`Self.T`, `M.A`, `SIMD[...]`, `Origin[mut=e]`,
  `type_of(x)`, `None`, a generator type) is the value type, an origin
  binder's included: the check classifies it by the type it resolves to. Linking resolves a module-qualified
  name (`T: m.Greet`, `v: m.V`) to the declaration it names, so the check
  classifies it by what it resolves to, as `from m import Greet` spells it.

An expression no type converts from is "expected a type, found an
expression".

The `/` positional-only and bare `*` keyword-only markers parse
(`slice[output_width: Int, /, *, offset: Int = 0]`), but the parameter
list does not record them yet, so a bracket argument binds by position or
keyword whichever side of a marker its parameter sits (R1735).

A value parameter's `type` may be an earlier type parameter of the same list
(`[T: Copyable, //, v: T]`, `[T: Copyable, //, *vs: T]`) or, on a method,
`Self.NAME` naming the enclosing struct's type parameter (`def pick[v:
Self.T](self)`), and the checker reads a lone bound naming an earlier type
binder as that binder's type. A qualified type is a value parameter's type
too (`[x: M.A]`, `[t: AnyType, //, raw: _MLIR.KGENParamListType[t]]`): the
bound converts to the same associated lookup, member application, or
dependent projection a type annotation produces.

A **trait-valued parameter** is a value parameter typed by the trait
metatype, spelled `type_of(Trait)` (`[Tr: type_of(AnyType)]`, `[Tr:
type_of(Copyable & Hashable) = Copyable, //, n: Int]`). Its argument is a
trait or a `&` composition of traits (`g[Copyable]()`, `g[Tr=Movable]()`).
The bound converts to the `type_of(...)` type; `type_of` without
parentheses stays an ordinary bound name.

A **generator-typed parameter** is a value parameter whose type is a
`generator_type` (`[G: __generator_type[Idx: Int] Int]`, see **Types**). Its
argument is a parameterized `comptime` declaration read unapplied (`Twice`,
`S.k`, `T.get`) or another generator parameter, which the body applies
(`G[3]`). The bound converts to the generator type.

A `params_decl` list may follow the name in a `struct` or `def` header, declaring
compile-time **parameters**. Each `NAME: X` is either a **type parameter** — when `X`
is one or more trait names joined by `&` (`T: Copyable & Movable`) — or a **value
parameter** — when `X` is a concrete type (`n: Int`). The parser accepts both forms
uniformly; the checker classifies each by whether the annotation names a trait or a
type. Every type parameter must carry a bound (Mojo requires this — no unconstrained
parameters; least restrictive is `AnyType`); a bound names a **built-in** trait
(`AnyType`, `Copyable`, `Movable`, …) or a user `trait`. A type parameter is *opaque*
apart from its bound traits' methods. **Value parameters** accept the supported
scalar and aggregate compile-time value types and are usable in a function body
(or as `Self.n` inside a struct) and in generic identity; scalar-dependent types
are limited to the explicitly implemented type constructors.

Current Mojo also permits a function type as a generic bound (`F: def(Int) ->
Int`). Mojito retains that shape as a dependent checked callable constraint:
conventions, effects, reference origins, and the result type survive substitution,
nominal conformance, bounded indirect dispatch, HIR, and the verified ops. Traits
compose with the function type as further requirements of the binder, on
either side of it (`F: ImplicitlyCopyable & RegisterPassable & def[width:
SIMDLength](SIMD[DType.int32, width]) -> SIMD[DType.int32, width]`, `F:
def(Int) & Copyable`). A function type's result is one expression that takes
a later `& Trait`, so `F: def(Int) -> Int & Copyable` is a parse error and
the result is parenthesized to compose (`F: (def(Int) -> Int) &
Copyable`). A thin function, and a closure whose captures
all are, satisfies `TrivialRegisterPassable`. The
function type may declare its own parameter list, as in
`F: def[T: ImplicitlyCopyable](T) -> T`; binder names are alpha-equivalent, while
arity and bounds remain part of the checked contract. As upstream, a
parameter of a function type's own list may be its type alone
(`Some[def[Int]() -> T]`, `Array`'s `fill_with_unrolled`): a bracket entry
that is not `name: bound` is the bound of a binder no source names. A function type with its
own `def[...]` parameters may carry trailing `where` clauses constraining them
(`F: def[w: Int](Int) thin -> None where (w > 0, "msg")`): the clauses lower
onto the contract's parameter declarations (binder references alpha-renamed),
explicit specializations through the parameter evaluate them (`F[0]` fails the
example), and binding a CONSTRAINED function to a contract that does not
declare the matching clause is an error while the unconstrained-into-
constrained direction stays allowed. The clause binds to the innermost
function type. Subset limits: the clause requires the contract's own
`def[...]` parameter list (upstream also accepts binder-less clauses), plain
function-type annotations reject clauses, and the `comptime Kernel = def[...]
... where (...)` alias spelling stays behind the function-type comptime-alias
gap. An explicit `thin` qualifier instead declares a compile-time
callable-value parameter, which takes a function or a capture-free nested
`def`; a closure is a run-time value and goes through a closure-trait binder
`F: def(...)` taken as an argument (`f: F`). Such a parameter may default to a selected function, an
earlier callable parameter, or a compile-time conditional of those values. The
default is a symbolic runtime-reification plan, not a function/closure `CtValue`.

A leading `'*'` declares a **pack**: a variadic type parameter (`*Ts: Copyable &
Movable`) or, on a `def` only, a variadic value parameter (`*ns: Int`). A pack
must still carry its bound (bare `[*Ts]` is rejected; this is stricter than
current Mojo). On a `def`, a type pack pairs with a `*args: *Ts` runtime
parameter (heterogeneous variadic; see **def_stmt**). On a `struct`, a type pack
makes the struct **variadic-generic**: compile-time elaboration specializes the
struct per instantiation, expanding pack-typed member annotations such as
`Tuple[*Self.Ts]` to the concrete element list. A member spells the struct's
own pack `*Self.Ts` (an indexed element `Self.Ts[i]`, its length
`Self.Ts.length`); the bare `Ts` belongs to the struct header — the parameter
list, the conformance clauses, and the trailing `where`, where `Self` is not
available — and a member naming it bare is rejected with current Mojo's
`unqualified access to struct parameter 'Ts'; use 'Self.Ts' instead`.
A variadic struct currently supports exactly one type-parameter pack and no
other compile-time parameters. It is instantiated with explicit bracket
arguments (`Pair[Int, Bool](...)`) or by a bare construction whose pack the
checker infers from the constructor it selects (`Pair((1, True))` through a
`Tuple[*Self.Ts]` field, `Bag(7, "x")` through a `var *args: *Self.Ts`
collector); a constructor naming the pack nowhere leaves it uninferable. A
variadic struct may also be applied over an enclosing generic
declaration's own parameters (`Variant[*Ts]` in `def f[*Ts]`, `Variant[T,
String]` in `def g[T]`): the application stays symbolic in the retained
template and each specialization spells the concrete struct.

**Supplying parameters.** Parameters are supplied with a bracketed argument list before
the call/construction parentheses, or as type arguments in an annotation:

```
param_args: '[' ','.param_arg* ']'   # empty brackets apply nothing (`Tuple[]`)
param_arg:
    | [NAME '='] (type | expression)       # a positional/named type or comptime value
    | '*' typelist_expr                    # a spread of a type list
typelist_expr: expression                  # a pack, `Self.` pack, or a postfix chain over one
```

A bracket operand is one `expression`, as upstream's `parseSubscriptSuffix`
parses it, whatever the capitalization of the name it starts with:
`Pair[Int]`, `L[1]`, `L[0] * 2`, and `Ts[0] == Int` are all expressions, and
the checker decides whether each denotes a type or a value. An operand is a
`type` only where the type grammar alone spells it: a function type
`def(...)`, a `ref` type, and a `*` pack. The scalar names are expressions
like any other name (`List[Int]`, `materialize[Int8.max]()`), and so are
`Self` (a name), `Self.T` (a member access on it), and `None` (the `None`
value, which a type parameter rejects). A member's one bracket operand in a
type (`M.Of[Int]`, `M.Buf[3]`) is the subscript the checker classifies, and
the member's application when a call follows (`M.Of[Int]()[0]`).

A **spread** argument `'*' typelist_expr` supplies a whole argument list from
a type list. Its operand is a pack (`*Ts`, or a struct's own `*Self.Ts`), or
a type-list expression over packs: a reversal (`*Ts.reverse()`) or a
concatenation (`*TypeList._concat[Self.Ts.values, OtherTs.values]()`), as
upstream's `Tuple.reverse` and `Tuple.concat` spell their result types. The
spread of a pack keeps the pack's own type node; any other operand parses as
a spread expression. A bracket holding one spread after a name parses as a
subscript like any other, and the checker reads it as the application its
base denotes (`Tuple[*Ts.reverse()]`). A `Self`-rooted
chain an operator continues (`storage[Self.Ts.length - 1 - i]`) is the value
expression it starts, and `Self.Ts.values` is a value argument like a `def`'s
own `Ts.values`. A call on a type is a value expression too: `Self.width()`
calls a static method of the enclosing struct, a call ending a `Self`-rooted
member chain (`Self.l.doubled()`) calls a method of that member, and an applied type is a
subscript expression like any other (`Grid[n]`), which a member continues as
the postfix chain it starts (`Grid[n].cells()`).

`ref` is never a type: upstream reads `ref[o] T` in a bracket as the
expression `ref[o]` followed by a stray type, so `Tuple[ref[o] Int]`,
`List[ref[o] Int]`, and `List[ref Int]` are rejected with "expected ']' in
call argument list" at the referent. A reference inside a bracketed
function type (`f: def(ref[o] Int) -> ref[o] Int`) is part of that function
type and stays accepted.

A type parameter receives a `type`; a value parameter receives a **comptime value
expression** — an `Int` expression over literals, `comptime` constants, and the
arithmetic operators `+ - * // % **` (and unary `-`) — evaluated at compile time
(`Pair[2 + 3]` is `Pair[5]`). A `def` **or struct** may also declare a
`[dtype: DType]` value parameter whose argument is a `DType.<dt>` spelling;
each application monomorphizes, so `Scalar[dtype]`/`SIMD[dtype, w]` positions
in fields, signatures, and bodies resolve at the concrete dtype (`DType.<dt>`
remains invalid as a runtime value). A **struct** may further declare a
**struct-typed value parameter** (`struct Tagged[..., e: Extent]`):
the argument expression — a constructor or static-method call such as
`Extent.square(4)` — evaluates through VM-backed compile-time execution
and **freezes** as a compile-time struct instance that keys the
specialization (the same frozen value at two sites is one type). Freezing
requires fieldwise construction (`@fieldwise_init` or a hand-written
field-mirroring `__init__`) and recursively freezable fields (`Int`s, `Bool`s,
nested freezable structs — never pointers), and the evaluated bodies must pass
the compile-time purity walk. Bare parameter reads in method bodies fold to
the frozen value's construction; field reads on a frozen value fold to
constants. Explicit `param_args` may bind positionally or by
name (`Pair[Int]`, `FixedBuffer[8]`, `Foo[Int, 5]`, `borrow[origin=origin_of(x)]`).
An **origin** slot additionally accepts the placeholder spellings `_` and `...`
(`Span[Int, _]`, `Span[Int, ...]`): the slot is explicitly marked inferred, the
application counts as complete, and concrete-storage positions (struct fields,
uninitialized locals) reject the placeholder exactly like an omitted slot.
Any other slot accepts them as unbound markers, positionally or by keyword
(`Add[10, _]`, `Add[a=_, b=5]`), and a `...` only as the list's last,
positional argument (`Add[b=1, ...]`): a `_` leaves its own slot unbound, a
trailing `...` every slot left, and the application is a partial binding
(`docs/features.md`, Generics).
A variadic compile-time pack consumes its available positional segment while a
required suffix can be named, so packs and semantic-only `Origin` parameters may
be interleaved without changing source argument identity. If the bracket list is
**omitted**, the checker infers type parameters from argument types and applies
declared value/type/callable defaults in declaration order; any remaining
required unsolved parameter is an error.

### struct_def

```
struct_def: decorators 'struct' NAME [params_decl] [conformance] where_clause* ':' struct_block
conformance: '(' ','.conditional_conformance+ ')'
conditional_conformance: trait_composition ['where' expression] | 'not' trait_composition ['else' STRING]
trait_composition: expression    # each '&' member one trait entry
struct_block: NEWLINE INDENT struct_member+ DEDENT
struct_member: field | struct_comptime | method
field: 'var' NAME ':' field_type NEWLINE
field_type: type    # a leading 'ref' is rejected, as at the pin (docs/non-goals.md)
struct_comptime: 'comptime' NAME [params_decl] [':' type] where_clause* '=' expression NEWLINE
method: decorators 'def' NAME [params_decl] '(' [receiver [',' params] | params] ')' ['raises' [type]] ['->' result_type] where_clause* [accesses_clause] ':' block
receiver: [convention] 'self' [':' type]    # instance method or any __init__; absent ⇒ a @staticmethod (no self)
                                            # an __init__'s params may hold 'out' 'self' [':' type] after other parameters
```

An optional `params_decl` list after the name makes the struct generic
(`struct Pair[T: Copyable & Movable]:`, or `struct FixedBuffer[size: Int]:` with a value
parameter, or the variadic-generic `struct Pair[*Ts: Copyable & Movable]:` — see
**Parameterization**). Inside the struct body, refer to the struct's own type
parameters as `Self.T`, value parameters as `Self.n` (an `Int` value), and a pack as
`Self.Ts` (`*Self.Ts` in a spread), and to the struct type itself as `Self` (see
**Types**); a method's own `[...]` parameters, a pack included, keep their bare names.

An optional `conformance` list — a parenthesized, comma-separated list of trait names
after the name (and after any `params_decl`) — declares that the struct **conforms** to
those traits (`struct Duck(Copyable, Quackable):`). The checker verifies the struct
implements every method required by each *user* trait (with a matching signature);
built-in traits (`Copyable`, …) impose no checked requirements. Conformance is
**explicit/nominal** (matches Mojo): a struct satisfies a `[T: Trait]` bound only if it
declares that trait here.

An entry `not NAME` **opts out** of the trait, upstream's spelling of
`NAME where False`; `not NAME else "reason"` is `NAME where (False,
"reason")`, and a `not Deinitable` reason is the diagnostic for abandoning a
value. Any trait may be opted out, and an opted-out trait's requirements and
defaults are not asked for. The parser records each `not` entry's span
(`conformance_opt_outs`), and the check rejects, in the pin's words, a trait
both listed and opted out ("trait 'T' must not be listed and also opted out
with 'not'; remove one of the entries") and a trait opted out twice, judging
the entries by the traits they resolve to, so `Greet` and `m.Greet` naming
one trait are one entry; a listed `T where False` counts as listed. The
`else` reason is one string literal (a parenthesized run of adjacent
literals included).

An entry may be a trait composition (`A & B`, `(A & B)`), which the list
flattens into its traits, as upstream folds a struct's conformances into one
canonical trait: `A & B where C` conditions each trait on `C`, and `not`
takes the whole composition, so `not (A & B)` and `not A & B` both opt out
of each (with the `else` reason, if any, on each). A trait's refinement list
(`trait C(A & B):`) accepts compositions the same way. A `comptime` constant
bound to a composition is not yet a list entry (R2145).

Each entry is an expression, as upstream parses it, kept in the AST as its
`&` members (`Struct::conforms`, `Trait::refines`). Linking resolves a
module-qualified member (`struct S(m.Greet)`, `trait H(m.Greet)`, `not
m.Greet`, `m.Greet where C`) to the name of the trait it names, as `from m
import Greet` spells it; the check rejects a member that names no trait.

Struct declarations, methods, and associated `comptime` members accept the same
trailing `where` clauses as free functions. An associated `comptime` member
may take parameters whether its body is a type (`comptime Buf[n: Int] =
Fixed[n]`) or a value (`comptime get[idx: Int]: Int = Self.values[idx]`,
applied as `S[1, 2].get[0]`); a trait requirement may be parameterized only
when it is a type. A parameterized associated
member is checked when projected with concrete arguments; its availability may
depend on either the enclosing struct parameters or its own parameters. The
diagnostic tuple form retains its message through those checks.

### enum_def

```
enum_def: decorators ('enum' | 'union') NAME [params_decl] [conformance] where_clause* ':' enum_block
enum_block: NEWLINE INDENT enum_member+ DEDENT
enum_member: enum_case | struct_comptime | method | 'pass' NEWLINE
enum_case: 'case' ','.NAME+ NEWLINE                                  # in an enum
         | 'case' NAME '(' [','.type+ [',']] ')' NEWLINE             # in a union
```

`enum` and `union` are the declarations of upstream's enum proposal
(`Mojo/proposals/enums.md`). The pinned Mojo has both, takes one case per line,
and reserves the two words; Mojito's case list and contextual keywords are
extensions (`docs/non-goals.md`, R3655). Neither the pin's deprecated `__enum`
nor `__union` is accepted.
The header is a `struct_def` header, so its conformance list may opt an enum out of
its implicit `ImplicitlyCopyable`, `Copyable`, `Movable`, or `Deinitable` conformance
with `not` (`enum Token(not Copyable):`). The body holds `case` declarations, associated
`comptime` members, and methods, in any order, and may be empty (`pass`).

An enum case carries no payload: `case red` or a list, `case red, green, blue`. A
union case always carries one payload in parentheses: `case eof()` carries `Tuple[]`,
`case ident(String)` a `String`, and `case span(Int, Int)` a `Tuple[Int, Int]`; each
union case is declared on its own. The parser rejects an enum case with parentheses, a
union case without them or listed with another, a labeled payload (`case c(a: Int)`), a
decorated `case`, a `var` field ("enums may not have additional stored state"), a method
whose body is `...`, `@fieldwise_init`, and an `enum` or `union` declared inside a
function, a struct, or a trait. The declaration is an ordinary struct whose members the
compiler generates from its cases (see `docs/notes/enums.md`).

### trait_def

```
trait_def: 'trait' NAME [conformance] ':' trait_block         # conformance here = super-traits (refinement)
trait_block: NEWLINE INDENT trait_member+ DEDENT
trait_member: trait_method | trait_comptime | 'pass' NEWLINE  # `pass` declares nothing (`trait Named(Sized): pass`)
trait_method: decorators 'def' NAME [params_decl] '(' receiver [',' params] ')' ['raises' [type]] ['->' result_type] where_clause* [accesses_clause] ':' NEWLINE INDENT (trait_req | block) DEDENT
trait_req: [STRING NEWLINE] '...' NEWLINE                    # a pure requirement; the STRING is a triple-quoted docstring
trait_comptime: 'comptime' NAME [params_decl] ':' type where_clause* ['=' expr] NEWLINE
                                                              # a compile-time member requirement, optionally defaulted
```

A `comptime` requirement may declare a default (`comptime K: Int = 3`), the
member a conformer that omits it takes, read with `Self` as that conformer
(`comptime K2: Int = Self.K * 2`).

A `trait` declares **method requirements**: each is a `def` header (with the implicit
`self` first parameter, like a struct method) whose body is exactly `...` (the ellipsis
token), optionally preceded by a triple-quoted docstring — a requirement, not
an implementation. A docstring followed by statements begins a default body. A conforming struct must supply
matching methods and associated `comptime` members. Receiver conventions and
associated type/value facts participate in conformance and generic bounds.
Raising requirements retain their optional concrete error family. A nonraising
implementation may satisfy one; a raising implementation may not widen it.
A trait method, requirement or default, may carry decorators, parsed as a struct
method's are; the checker accepts the inline-level ones (`@always_inline`,
`@no_inline`, `@inline(level)`), validated as a function's are, and a default's
member function takes the level they name, and the documentation ones
(`@doc_hidden`, `@stable`, `@deprecated`). `@staticmethod`, `@export`,
and `@__unsafe_nested_origins_read_only`, which the pin accepts there, are
unsupported; `@parameter`, `@__parameter`, `@__copy_capture`, and
`@__move_capture` are parse errors as on any `def`; any other name is rejected as at the pin.

Two further valid-Mojo trait forms are parsed but rejected by the checker:
**trait inheritance / refinement** (`trait Bird(Animal, Named):` — a
parenthesized super-trait list, reusing the struct `conformance` grammar), **default
method implementations** (a real block body instead of `...`). **Generic traits** `trait T[U]:` are **not**
valid current Mojo (verified — only conforming *structs* are parameterized), so per the
strict-subset rule no trait `[type_params]` is parsed. Also deferred: trait runtime
fields (Mojo has none — members are `comptime`).

A struct is a value type with typed `var` fields and `def` methods. The body has at
least one member; fields and methods may interleave.

- **`self`** is the implicit first parameter of every method (its type is the
  enclosing struct). It may carry an annotation: on an initializer's `out self`
  the annotation is the initializer's refined result type (`def __init__(out
  self: W[2], *, two: Int)` on `struct W[n: Int]`), an instance of the
  enclosing struct whose arguments define the struct parameters it spells, so
  `W(two=7)` infers `n = 2` and `W[3](two=7)` is no candidate; on any other
  receiver, and on a trait requirement's, the annotation must be `Self`. An
  initializer's `out self` may instead follow other parameters, whose places
  its annotation then reads (upstream's `__init__[IterableType: Iterable](ref
  iterable: IterableType, out self: List[IterableType.IteratorType[
  origin_of(iterable)].Element])`); it is no parameter, so the `/` and `*`
  markers keep indexing the parameters, and a `self` after other parameters
  with any other convention is rejected, as at the pin. An initializer with
  no `self` that declares its result (`def __init__(x: W[_]) -> W[x.n +
  1]`) is the initializer whose `out self` is that result, following every
  parameter, as upstream's result is the initializer's `self` argument: the
  parser builds that receiver, so the construction infers the struct's
  parameters from the result and a result that is no instance of the struct
  is rejected as an annotated `out self`'s is. By default `self` is **read-only** (a method may read `self.field`
  and call `self.method(...)` but not assign a field). Declaring the receiver **`mut self`**
  makes `self` writable: the method may do `self.field = e` (and call other `mut self`
  methods), and those mutations are **written back** to the receiver — so `c.increment()`
  persists. A `mut self` method must be called on a mutable place (a variable or a
  field/index chain), never a temporary. Ordinary `imm`/`mut`/`var`/`ref`
  parameters execute, and one `out name: Type` parameter denotes a named result
  that callers receive like an ordinary return value. Receiver conventions
  include lifecycle `out self` and `deinit self` plus `var`/`ref self`.
- **Decorators** use a **general grammar** — any dotted name with optional call
  arguments, one or more, stacked before a `def` or `struct` (or a struct or trait method).
  They are parsed into the AST, and the parser acts on `@fieldwise_init` only: it generates
  a constructor taking the fields in declaration order, so `NAME(v1, v2, ...)` builds an
  instance (an ordinary call — see `primary`). A struct without it has no constructor (a
  checker error to construct). The checker validates every decorator against the site
  it decorates, as the pin resolves a decorator by name for each declaration kind
  (`checker/decorators.rs`). Every site accepts `@doc_hidden`, `@stable(since=…)` or
  `@stable(recursive=…)`, and `@deprecated(message | reason=… | use=…)`, with the
  pin's argument checks. A struct also accepts `@fieldwise_init`,
  `@explicit_destroy("message")`, which needs a conditional `Deinitable` conformance,
  and `@__nonmaterializable(T)`, whose one argument is a type.
  A `def` or method also accepts the inline levels and
  `@__unsafe_nested_origins_read_only` (argument exclusivity, `docs/features.md`); a
  method also `@staticmethod`, and an `__init__` `@implicit`. `@align(n)`,
  `@unavailable`, `@export`, and `@fieldwise_init("implicit")` are unsupported. A
  removed `@register_passable` gets the pin's removal text; any other name is an
  "unsupported compiler decorator" when it names a declaration and a "use of unknown
  declaration" otherwise.
- **Dunder methods** (`__init__`, `__eq__`, `__add__`, …) are ordinary methods by name and
  parse as such. **Receiver conventions** `imm`/`mut`/`var`/`out`/`ref self` participate
  in checking and lowering, including lifecycle `out self` and origin-bearing reference
  receivers. A `@staticmethod` (no `self`) checks and executes through the ordinary
  function call ABI. Every `__init__` is static, its `out self` the result, so a
  `@staticmethod` `__init__(out self, …)` has the receiver an undecorated one has.
  In any other `@staticmethod`, a leading `self` (with an optional convention other
  than `out`) is an ordinary parameter whose omitted annotation is `Self`, as at the
  pin; `out self` there, or a `self` after the first parameter, still needs one; on a parameterized struct it also dispatches through an
  explicit `Type[Args].method(...)` receiver or a bare `Type.method(...)`
  receiver with the struct's parameters inferred from the argument types (see
  the parametric-static-receiver note under **Expressions**). Unsupported
  receiver combinations are diagnosed by the checker.
- Type and value **parameters** and trait **conformance** are supported (see
  **Parameterization** and `conformance`; value parameters take `Int`-family
  scalars, `StringLiteral`s, `DType`s, and frozen struct instances), but not
  inheritance, operator overloading, or `@value`. There is no member **write**
  (`p.x = e`) yet.

### Control flow

```
if_stmt:
    | 'if' condition ':' block elif_stmt
    | 'if' condition ':' block [else_block]
elif_stmt:
    | 'elif' condition ':' block elif_stmt
    | 'elif' condition ':' block [else_block]
else_block: 'else' ':' block
condition: expression | 'case' case_patterns '=' expression_list

guard_stmt: 'guard' condition 'else' ':' block

while_stmt: 'while' condition ':' block ['else' ':' block]

for_stmt: 'for' loop_target 'in' expression ':' block ['else' ':' block]
loop_target: target_item (',' target_item)*     # a comma forms a tuple; no trailing comma
# Each top-level item parses above `in`; a bare NAME declares (never assigns).

match_stmt: 'match' expression_list ':' NEWLINE case_block+
    | 'match' expression_list ':' NEWLINE INDENT case_block+ DEDENT
case_block: 'case' case_patterns ['if' expression] ':' suite
expression_list: expression (',' expression)* ','?        # a comma forms a tuple

with_stmt: 'with' ','.with_item+ ':' block
with_item: expression ['as' NAME]
```

A boolean condition is any `expression` (the checker requires `Bool`). A
**`case` condition** (`if case (var x, 0) = get():`, `elif case [a] = xs:`,
`while case .some(item) = next():`) evaluates its right-hand side when the
branch is reached and succeeds when the pattern matches, binding the
pattern's names in that body only; a `while case` re-evaluates per
iteration and runs its `else` on the first failure. A `comptime if`
chain's `case` branch is built, as upstream checks it, as a `comptime match`
over the value (`StmtKind::ComptimeMatch` with `if_case`): the pattern's case,
then the rest of the chain as its `case _`. `while` / `for`
support loop `else`; `break` bypasses it.

A **`guard` statement** (`guard case (0, value) = pair else: return -1`,
`guard n > 0 else: continue`) is upstream's `parseGuardStmt`: its
continuation is the rest of the enclosing block, which runs when the
condition holds, and its `else` block runs when it fails. A `case`
condition's bindings land in the **enclosing** scope, so the statements after
the guard see them and a name the scope already declares (before or after the
guard) is a redefinition error; the `else` block does not see them. The
`else` block must not fall through: the parser appends upstream's
`hlcf.unreachable` marker with its fallthrough error (`StmtKind::Unreachable`)
and the checker reports "guard 'else' block must not fall through" unless it
returns, raises, breaks, continues, calls a `Never` function, or loops
forever. `comptime guard cond else: …` is the compile-time form: the parser
nests the rest of its block as the then-arm of a `comptime if` (a `comptime
match` for a `case` condition), as upstream's `openComptimeGuards` does, so
its bindings are compile-time values in a child scope, which may shadow; the
fallthrough rule is judged on the source, whichever arm an instance selects.
Rejected, as at the pin: a guard at module scope ("'guard' must be contained
in a function", "'comptime guard' must be contained in a function"), a guard
as a same-line suite (`if c: guard d else:`), and the deprecated `__guard`
spelling and semicolon-separated clauses (`guard a; case .some(x) = o else:`),
which the pin still accepts with a warning.

A `for` target is upstream's
`parseTargetListExpr`: the destructuring `target_item` grammar of an
assignment, where a comma list forms a tuple and a star is valid only inside a
`[...]` display. Unlike an assignment, a bare `NAME` in a loop target always
declares, binding its piece immutably (upstream's `Bind` pattern: a reference
to the piece, never a copy), so `for x, y in pairs` shadows an outer `x`.
`var`/`ref` leaves (`for (var a, _) in pairs`, `for ref (a, b) in pairs`),
nested and sequence targets (`for i, (x, y) in nested`, `for [f, *rest] in
rows`), and places (`for p.x, p.y in pairs`, `for q[0] in xs`) follow the
assignment's rules; the loop binds each element to a hidden immutable binder
and destructures it at the top of each iteration, so a `ref` leaf of `for
ref (a, b)` is immutable. A simple target is a single `NAME`, optionally
introduced with `ref` for mutable list-element iteration; its
iterable is any `expression` whose nominal type supplies the checked iteration
protocol. The implicit prelude provides this for `Range`, `List`, `Set`, and
`Dict`, and user structs may provide the same methods. `for ref` runs the
ordinary reference-yielding iterator protocol: the bundled List/Set iterators
(and any user iterator with a parametric-mut origin) yield element references
whose mutability resolves from the source at the loop site; a `ref` target
over a generic `Iterable` bound is rejected because the abstract contract
yields values. `for var item in
collection^` moves the collection and successively transfers its elements,
including non-Copyable elements. An early exit destroys an implicitly deletable
residual collection; it is rejected when residual linear elements would require
explicit destruction. The bundled List owned iterator still requires
`Deinitable` elements even for guaranteed full exhaustion; lifting that
restriction is tracked with the associated-iterator/origin work. `break` /
`continue` outside a loop are checker errors.

### match_stmt and patterns

```
match_stmt: 'match' expression_list ':' NEWLINE case_block+
    | 'match' expression_list ':' NEWLINE INDENT case_block+ DEDENT
comptime_match_stmt: 'comptime' match_stmt
case_block: 'case' case_patterns ['if' expression] ':' suite

case_patterns: pattern (',' pattern)* ','?               # a comma forms a tuple pattern
pattern: or_pattern ('as' NAME)*                        # `as` binds looser than `|`
or_pattern: closed_pattern ('|' closed_pattern)*
closed_pattern:
    | '_'                                               # wildcard
    | NAME                                              # binds the value (`case Int:` binds `Int`)
    | 'var' NAME | 'ref' NAME                           # binds a mutable copy / a reference
    | literal                                           # INT | FLOAT | STRING | 'True' | 'False' | 'None' (rejected: `== None`)
    | '-' (INT | FLOAT)                                 # a negative number literal (`-1`, `- 2.5`)
    | '==' unary_expression                             # explicit equality (`== -3`, `== f(x)`)
    | '(' ')' | '(' pattern ')' | '(' pattern (',' pattern)* ','? ')'   # grouping or tuple
    | '[' [seq_pattern (',' seq_pattern)* ','?] ']'     # sequence, at most one star
    | '{' [NAME '=' pattern (',' NAME '=' pattern)* ','?] '}'          # contextual struct fields
    | head                                              # `.red`, `Color.red`
    | head '(' [pattern_arg (',' pattern_arg)* ','?] ')'               # `Point(x=0)`, `.some(x)`, `.eof()`
seq_pattern: pattern | '*' closed_pattern
head: '.' NAME | NAME ('.' NAME)* | NAME '[' param_args ']' ('.' NAME)*
pattern_arg: pattern | NAME '=' pattern                 # keyword fields (struct) or a payload (union-like)
```

`match` evaluates its subject once (a comma list forms a tuple) and tries
the cases in order; the first whose pattern matches and whose guard is true
runs. Cases either share the `match` indent (Mojo style) or sit one level
in (Python style); a case body may follow the `case` line. A `match` needs
at least one case, and `case` outside a `match` is an error. A bare name
binds (immutably) rather than naming a value. A negative number literal
(`-1`, `- 0x10`, `-2.5`) is a literal pattern, as at the pin. Any other
signed operand (`-x`, `-(1)`, `+1`), an arithmetic expression, or a
subscript is not a pattern — write `== expr`, whose operand is parsed at
unary precedence (`== a | b` is `(== a) | b`).
`var`/`ref` take one name (`var ref x` is rejected as redundant). The
checker decides whether a call-shaped head is a struct pattern (keyword
fields, `Point(x=0, y=yv)`) or an enum case with exactly one positional
payload subpattern (`.some(x)`, `Optional.some(0)`); a payload-free case
takes no parentheses (`.none`). Only over a `union` declaration does every
case take parentheses, and positional subpatterns other than exactly one
form a tuple pattern over the payload (`.eof()`, `.span(a, b)`). A `*`/`**` argument there is a syntax error. A sequence pattern's star takes a closed pattern (`*_`, `*rest`,
`*var rest`, `*[a, b]`), never an `as` pattern or a `|`, and a second star
is an error. A mapping pattern (`{"k": v}`, `{k: v}`) is upstream's
dictionary literal in pattern position, which upstream has not implemented:
the parser rejects its key with the pin's "expression is not a valid match
pattern; use '==' to compare against its value" (`docs/non-goals.md`).
`comptime match` has the same shape over a compile-time subject,
and like `comptime if` it belongs in a function body: at module scope the parser
reports upstream's "'comptime match' must be contained in a function". Every
pattern form is parsed; which ones the checker accepts is
`docs/features.md`'s Control flow row.

### with_stmt

```
with_stmt: 'with' ','.with_item+ ':' block
with_item: expression ['as' NAME]
```

A `with` statement enters one or more **context managers** for the duration of its
block (`with open(p) as f:`, `with lock():`, or several comma-separated
`with a() as x, b() as y:`). Each `with_item` is a context `expression` with an
**optional** `as NAME` binding (Mojo's protocol: `__enter__` runs on entry — its
result bound to `NAME` if present — and `__exit__` on exit). The `as` target is a
plain `NAME`; the **parenthesized** and **tuple-target** forms are not in the Mojo
docs, so (strict-subset) they are not parsed. The checker desugars the statement by the
manager's declared methods — a consuming `__enter__` whose result stands in for
the manager to the block end, a plain `__exit__` run by `try`/`finally`, or both
`__exit__` overloads with the error-taking one deciding whether a body error
propagates — and splices the desugar into the checked tree, so a raising exit
follows the ordinary effect rules (see `docs/features.md`, Contexts).

### try_stmt

```
try_stmt: 'try' ':' block except_clause* [else_block] [finally_clause]
except_clause: 'except' [except_head] ':' block
except_head: 'as' NAME | type_expr 'as' NAME | NAME
finally_clause: 'finally' ':' block
```

`try` runs its block; if it raises, control jumps to the first `except` clause that
takes the raised error; `else` runs only when the block did *not* raise; `finally`
always runs. At least one of `except` / `finally` is required. The clauses are tried
in source order, as upstream's `parseTryStmt` routes them:

- `except T as e:` takes an error whose type converts implicitly to `T` (the type
  itself included) and binds it, converted, to the mutable `e`.
- `except NAME:` is such a type filter, binding nothing, when `NAME` names exactly
  one struct declaration; otherwise (a local, a `comptime` alias, an unknown name)
  it binds the caught error to `NAME`, the legacy spelling.
- `except:` and `except as e:` take every error no earlier clause took; their type
  is the one those errors unify to (see `raise_stmt`).
- An error type no clause takes is an error at the `try`
  (`unhandled error types in try body: 'T'`), and a clause no raise reaches warns
  `unreachable 'except' clause`.

The parser rejects a head other than a bare `NAME` without `as`, a binding that is
not a plain `NAME` (`except T as (e):`), and the pin's deprecated `__as` spelling.
Errors are raised with `raise` (see
`raise_stmt`), whose operand is an `Error` (from the built-in `Error(msg)` constructor)
or a `String` (auto-wrapped). Re-raise a caught error with the transfer sigil:
`raise e^`. The checker rejects a statically unhandled effect; dynamically raised
errors that a valid `raises` entry point does not catch surface as runtime errors.

### block

```
block: NEWLINE INDENT statements DEDENT
```

Only the indented form — there is no inline `if x: y` body. `INDENT` / `DEDENT` come
from the lexer's offside rule. An empty body is written `pass`.

## Expressions

Lowest precedence first; each level falls through to the next. The left-recursive
rules (`comparison`, `bitwise_or`, `bitwise_xor`, `bitwise_and`, `shift`, `sum`,
`term`, `primary`) encode left associativity.

```
expression:
    | conditional ':=' expression # named expression (walrus); the checker requires an lvalue target
    | lambda_expr
    | conditional
lambda_expr:
    | 'lambda' [params_decl] ['(' [params] ')'] function_effect* [capture_list] ['->' result_type] ':' conditional
conditional:
    | disjunction 'if' disjunction 'else' expression   # ternary `a if c else b` (implemented)
    | disjunction

disjunction:
    | conjunction ('or' conjunction)+
    | conjunction
conjunction:
    | inversion ('and' inversion)+
    | inversion
inversion:
    | 'not' inversion
    | comparison
comparison:
    | bitwise_or (compare_op bitwise_or)+   # chained: `a < b < c` (implemented — each operand once, short-circuits)
    | bitwise_or compare_op bitwise_or      # a single comparison stays an `Infix`
    | bitwise_or
compare_op: '==' | '!=' | '<=' | '<' | '>=' | '>' | 'in' | 'not' 'in' | 'is' | 'is' 'not'
bitwise_or:
    | bitwise_or '|' bitwise_xor
    | bitwise_xor
bitwise_xor:
    | bitwise_xor '^' bitwise_and  # whitespace-separated; an adjacent `^` is the transfer sigil
    | bitwise_and
bitwise_and:
    | bitwise_and '&' shift
    | shift
shift:
    | shift '<<' sum
    | shift '>>' sum
    | sum
sum:
    | sum '+' term
    | sum '-' term
    | term
term:
    | term '*' factor
    | term '/' factor
    | term '//' factor
    | term '%' factor
    | factor
factor:
    | '+' factor
    | '-' factor
    | '~' factor
    | power
power:
    | primary '**' factor
    | primary
primary:
    | primary '.' NAME '(' [args] ')'    # method call
    | primary '.' NAME                   # field access / value-parameter read (Self.n)
    | atom [param_args] '(' [args] ')'   # call/construction, optionally with explicit params
    | NAME param_args                    # parameterized type or explicitly specialized function value
    | primary '[' ','.subscript_arg* ']' # index/slice arguments; empty brackets
                                         # (`p[]`) are the pointer dereference
    | primary '^'                        # transfer sigil; lowered and ownership-checked as a move
                                         # (adjacent to its operand and binding tightest:
                                         # `p + q^` transfers `q`; `a ^ b` is bitwise xor)
    | atom
atom:
    | NAME
    | '.' NAME ['(' [args] ')']   # leading-dot contextual member (`.red()`); the base
                                  # type is inferred from the expected type; postfix
                                  # chains attach normally
    | 'comptime' '(' expression ')'   # compile-time evaluation in a runtime position; the
                                      # result materializes (it must be implicitly copyable)
    | INT
    | FLOAT
    | (STRING | TSTRING)+         # adjacent family concatenates; any TSTRING retains interpolation
    | 'True'
    | 'False'
    | 'None'
    | '__is_run_in_comptime_interpreter'  # a run-time Bool: True while the comptime
                                          # interpreter runs the body (ExprKind::IsRunInComptimeInterpreter)
    | list_literal
    | brace_literal
    | tuple_or_group
list_literal:
    | '[' [','.expression+ [',']] ']'
    | '[' expression comprehension_clauses ']'
brace_literal:
    | '{' '}'                              # empty Dict or Set in a collection context; elsewhere the initializer list `T()` of the contextual type
    | '{' ','.expression+ [','] '}'        # Set display; the initializer list `T(a, b)` at any other contextual type
    | '{' [','.expression+ ','] ','.(NAME '=' expression)+ [','] '}' # initializer list `T(a, kw=b)` of the contextual type
    | '{' ','.(expression ':' expression)+ [','] '}' # Dict display
    | '{' expression comprehension_clauses '}'       # Set comprehension
    | '{' expression ':' expression comprehension_clauses '}' # Dict comprehension
comprehension_clauses: ('for' loop_target 'in' expression | 'if' expression)+
# A parenthesized form is a Tuple when it has a comma (or is empty), else grouping.
tuple_or_group:
    | '(' ')'                                       # empty tuple ()
    | '(' expression ',' [','.expression+] [','] ')' # tuple (a,) (a, b) (a, b,)
    | '(' expression ')'                            # grouping (e)

subscript_arg:
    | NAME '=' subscript_operand  # keyword operand: a keyword subscript (`s[byte=i]`),
                                  # a keyword slice (`s[byte=a:b]`, read-only like
                                  # every nominal keyword subscript), or a keyword
                                  # parameter (`Origin[mut=True]`), by base
    | subscript_operand
subscript_operand:
    | slice_literal
    | expression                  # also a type, kept as the type value it spells
slice_literal:                    # one expression, an operand of its subscript, as
                                  # upstream's `SliceLiteralNode` (`ExprKind::SliceLiteral`)
    | [expression] ':' [expression] [':' [expression]]
args: ','.arg+ [',']              # positional args/spread, then keyword args/forwarding
arg: NAME '=' expression | forwarded_kwargs | spread_arg | expression
spread_arg: '*' expression        # a specialized runtime pack, normally transferred as `*args^`
forwarded_kwargs: '**' expression # expression must be a final transferred value (`kwargs^`)
```

Keyword arguments (`f(x=1, y=2)`; a positional argument may not follow a keyword
one) are matched to parameters by name and compose with positional arguments,
defaults, homogeneous `*args`, and `var **kwargs` across free, generic, constructor,
instance, static, and bounded-trait calls. Builtins accept keywords only where
their declared intrinsic contract does.

Notes:

- **Leading-dot contextual member references** (`var c: Color = .red()`,
  `takes_color(.of(7))`, `[.red(), .of(3)]` under a `List[Color]` annotation,
  `return .red()` — upstream 2026-08): the parser builds the chain over a
  compiler-internal `$contextual` base; the checker resolves it against the
  expected type (concrete structs only) and checks the chain rooted at the
  base type, under identities derived from the written chain's, as the
  construction spelled for it; the arena hands HIR that construction. Without a
  contextual type the form rejects with a targeted diagnostic. Implemented
  first slice: static-method calls with postfix chains in expected-type
  positions, and bare `.member` comptime value members (`return .RED`, read
  as the struct's `Color.RED`). Recorded subset gaps: parametric statics
  (`.make[4]()`), non-struct expected types (upstream resolves members on any
  expected type), generic expected types, and leading-dot in type positions.
- **Parametric static receivers**: a compile-time application of a struct name
  followed by a method call (`Dict[Int, String].fromkeys(...)`) is a static
  call on the instantiated struct. There is no dedicated production: the
  checker classifies the receiver by what its name denotes, whether the
  bracket parsed as a parameter application (`Dict[Int, String]`) or a
  subscript (`Box[String]`). The bare spelling `Dict.fromkeys(keys, 0)` infers the struct's
  parameters from the call's argument types; parameter defaults fill in.
- **A single comparison is an `Infix`; a chain of ≥ 2 (`a < b < c`, `0 <= i < n`) is a
  `Compare` node** — implemented as `(a < b) and (b < c)` with each operand evaluated
  **once**, left to right, short-circuiting (a false link stops the rest). Result `Bool`.
- **Membership `x in c` / `x not in c`** share the comparison level and return
  `Bool` (`not in` is two words). Nominal receivers dispatch their checked
  `__contains__`; the implicit prelude supplies it for `List`, `Set`, `Dict`,
  `Range`, and compatible `Tuple` specializations. `String` retains its intrinsic
  substring path. In infix position `not` can only begin `not in`; note that the
  prefix form `not x in c` instead parses as `not (x in c)` (the same truth
  value).
- **A lambda expression** `lambda [params] [(args)] [effects] [{captures}]
  [-> Type]: expr` is an anonymous single-expression function value; `lambda`
  is a reserved word. Every part except the `:` and body is optional
  (`lambda: None` is the minimal form). The body is one expression at the
  conditional level — a trailing ternary belongs to the body, while `:=`, `,`,
  and statement structure do not, so `f(lambda: x, y)` passes a lambda and a
  second argument. Arguments must be parenthesized and typed and take the same
  conventions as `def` parameters; effects and the brace capture list follow
  the `function_def` grammar. An omitted `-> Type` fixes the return type to
  `None` — it is never inferred — and an omitted capture list imm-captures the
  body's free variables (the lambda is thin when it captures nothing), while
  an explicit `{}` captures nothing and any explicit capture entry or
  convention (or a lambda-owned `[params]` list) makes the lambda a closure.
  The parser lowers each lambda to a hidden nested `def` whose body is
  `return <expr>`, so checking and lowering reuse the nested-closure pipeline.
- **The walrus / named expression `target := e`** binds looser than every operator (so
  `(n := a + b)` is `n := (a + b)`). Its target is any lvalue an assignment
  takes — a `NAME` already in scope (a walrus updates a binding, it never
  introduces one), a field, a subscript, or a call returning a mutable
  reference — and a non-lvalue is a checker error. It evaluates the target's
  subexpressions, then the right side once, stores it as `=` does (a nominal
  subscript through its `__setitem__`), and yields the stored value.
- **`primary` is left-recursive over `.NAME` (field access) and `.NAME(args)` (method
  call)**, which chain (`a.b.c`, `p.m().n`). The plain call form `atom '(' [args] ')'`
  is a *free* call whose callee must be a `NAME` — a free function, a built-in, or a
  struct constructor — so `(f)(x)` works but `f(x)(y)` does not (the result of a call is
  not a `NAME`; chain through a method instead).
- **`[` after a `primary` is disambiguated by what follows**: `NAME '[' param_args ']'
  '(' args ')'` is a call/construction with explicit compile-time parameters;
  `primary '[' subscript_arg, ... ']'` *not* followed by `(` is a **subscript**.
  The parser never asks what the base denotes; the checker classifies the
  bracket by it, as upstream's `SubscriptNode::emitLCVIR` does. Over a name
  that denotes a function the operands bind its parameters, positionally or
  by keyword, and the result is a function value naming that instance
  (`twice[4]`, `pair[b=3, a=4]`, `ident[Point]`, and an origin-generic
  `borrow[origin_of(value)]` invoked later through its origin-specialized
  callable type); empty brackets bind none (`total[]()`). Over a name that
  denotes a type the bracket is a parameterized type value, and over any
  other value it is a subscript. Every such bracket is one subscript node
  whatever its base or operands: one positional operand is an `Index`,
  anything else a `MultiIndex`. An operand that parses as a `type` (a
  scalar name, `Self`, `def(...)`) is the type value it spells, and `None`
  is the `None` value, so a type parameter rejects `List[None]` as the pin
  does. Over a member of a type (`S[Int].Of[Bool]`, `P.plus[1, 2]`,
  `P.plus[a=1]`) the checker reads the subscript as the member's
  application, as at the pin.
  A **named** bracket argument is a keyword operand over any base: over a
  value, `s[byte=i]` is a keyword subscript dispatching to a keyword-only
  `__getitem__`/`__setitem__` overload; over a type or a callable
  (`Origin[mut=True]`, `SIMD[width=4]`, `pair[b=3, a=4]`) it binds the
  parameter it names. A named argument whose value is a slice (`s[byte=a:b]`,
  `s[byte=:b]`, `s[byte=::2]`) is a **keyword slice**: the slice binds a
  keyword-only `__getitem__` parameter, read-only like every nominal keyword
  subscript. A slice literal is upstream's `T(lower, upper, stride,
  __slice_literal__=None)` for a parameter of type `T`, an omitted operand
  passing `None` (a second colon with no step changes nothing): it binds
  every parameter type with a `__slice_literal__` constructor accepting its
  operands — `ContiguousSlice` for an omitted or `None` stride,
  `StridedSlice` for an `Int` one, `Slice` for any, and a user struct
  declaring one — at one cost, so two such overloads are ambiguous, and an
  inferred parameter takes the literal's default type (`ContiguousSlice`
  for an omitted or `None` stride, `Slice` otherwise). All three are
  upstream's library structs: the two kinds are import-only (`from
  std.builtin.builtin_slice import ContiguousSlice, StridedSlice`), and
  `Slice` is a prelude name. Mixed/multiple arguments dispatch through
  variadic `__getitem__`/`__setitem__`. Nominal List slicing receives the
  constructed slice value through its ordinary `__getitem__` as any other
  user receiver; it is not a VM collection shortcut. Lists, tuples, SIMD
  values, unsafe pointers, and supported user indexing protocols provide
  reads; writable containers also support indexed assignment.
- **`^` (transfer sigil)** is a postfix that marks an ownership *move* of its operand
  (`x^`, `raise e^`). It is the sigil when it abuts the last token of its
  operand, a closing parenthesis included (`(s)^`, `(lambda {var t^} -> Int:
  t.id)^`); a whitespace-separated `^` is bitwise xor. The ops represent whole-value and
  projected-field moves;
  ownership analysis rejects use-after-move, double moves, conditional moves,
  and invalid partial-move uses.
- **`factor`** has unary `+`, `-`, and `~`. Unary `-` applies to `Int`
  and `Float64` (not `UInt`); `~` applies to integers and `Bool` (and to a
  user struct through `__invert__`). Unary `+x` is the call `x.__pos__()`, and
  over a literal it is the literal.
- **`power` (`**`) is right-associative and binds tighter than unary `-`** (so
  `-2 ** 2` is `-(2 ** 2)` and `2 ** 3 ** 2` is `2 ** (3 ** 2)`); its right operand is a
  `factor`, so `2 ** -1` is `2 ** (-1)`.
- **Arithmetic operators and their result types** (numeric, no mixing — see Numbers):
  `+ - * / // % **` take same-type operands and return that type (`+` also concatenates
  `String`); `/` is `SIMD.__truediv__`'s `pop.div`, so `Int / Int` truncates
  toward zero to an `Int`, and only an `IntLiteral` or `FloatLiteral` pair
  divides exactly into a `FloatLiteral`. Integer `/` by zero traps at run
  time and is rejected at compile time; integer `//` / `%` by zero is a
  runtime error.
- **`args`** accepts positional arguments followed by keyword arguments. A final
  `**kwargs^` consumes an owned `StringDict` into a compatible collector. Callee
  signatures may use defaults, `/`, bare `*`, homogeneous `*args`, and homogeneous
  `var **kwargs`; structural matching is shared by checking and VM frame binding.
- A specialized heterogeneous runtime pack can be unpacked as `*args` (or
  transferred as `*args^`). An unpack must fall within the target's variadic
  collector; parameters after the collector are supplied by keyword. A lone
  unpack passes the collector whole, so linear elements are never synthesized
  as illegal `args[i]^` moves. As in current Mojo, several unpacks and plain
  positional arguments may share the collector (`show("[", *args, "]")`), which
  then binds their concatenation; forwarding to a non-variadic target is
  rejected.
- **Collection displays and comprehensions** are homogeneous. Set/dictionary
  elements must be Hashable, dictionary keys evaluate before values, and
  generator/filter clauses evaluate left to right with normal nested-loop scope.
  A `for` clause takes a loop target as the `for` statement does; the checker
  accepts a tuple target (nested, with `var`/`ref` leaves) and rejects a
  sequence or place target in a clause.

## Types

```
type:
    | annotation_expression       # any expression read as a type
    | '*' NAME | '*' 'Self' '.' NAME  # a variadic type-pack reference
annotation_expression:            # the expression grammar at ternary level, including
    | expression                  # a function_type, a generator_type, and `( expression )`
generator_type: '__generator_type' [params_decl] expression   # result read at ternary level
function_type: 'def' [params_decl] '(' [','.function_type_param+] ')' fn_effect* ['->' result_type]
result_type: 'ref' origin_spec type | type    # `ref` is the result's convention; type read at ternary level
function_type_param:
    | 'var' '**' NAME ':' type
    | [convention] [NAME ':'] type
fn_effect: 'thin' | 'raises' [type] | 'abi' '(' ... ')'
```

As upstream parses an annotation, it is one whole expression (the
expression grammar at ternary level, as a function type's result and a
generator type's result are), converted in the annotation's type context
by the checker (`emit_expr_type`). Only a `*` pack and a contextual `ref` keep their
own forms:

- `None` is the none type (a bracket operand reads the same expression but
  keeps `None` a value); `Self` is the enclosing type; any other `NAME`,
  whatever its case, is a named type the checker resolves.
- `B.NAME` is the enclosing struct's own parameter or member on `Self`
  (`Self.T`) and an associated member on any other base (`C.Element`,
  `__mlir_type.index` — the Indexer requirement's return spelling —
  and `` __mlir_type.`!kgen.none` ``).
- A subscript of a `NAME` other than `Self` applies it (`Pair[Int]`,
  `tl[1]`). On any other base, one compile-time value is a dependent
  projection (`Self[0]`, `M.Buf[3]`, `values.Ts[i]`), and any
  other list applies a member (`M.A[1, 2]`).
- `type_of(expression)` is the type of its operand.
- A `def` function type and a `__generator_type` are the type they spell;
  a parenthesized annotation (`(Int)`) is its operand.
- Any other expression (a construction `Pair[Int](1, 2)`, a conditional
  `Int if c else Float64`, a method call, an operator) is the compile-time
  value the checker evaluates in the type context. One that evaluates to a
  type is that type (`var x: Int if True else Int`); one that does not is a
  check error ("expected a type, found a value" for `x: 3`). As the base of
  a subscript a value is its `__getitem_param__` projection.

`None` is a reserved keyword. `Bool` is a plain `NAME`, the prelude's
`std.builtin.bool.Bool` struct, which a program's own `struct Bool` shadows.
`Int`, `UInt`, and `Float64` are plain `NAME`s too: the prelude's `comptime`
aliases of `std.simd` (`Scalar[DType.int]`, `Scalar[DType.uint]`, `Scalar[DType.float64]`),
which a program's own declaration of the name shadows, as it does `Int8` or `Scalar`. `String` is an ordinary `NAME` resolving to
the prelude's nominal self-hosted `String` struct; `StringLiteral` is an ordinary `NAME` too,
the bundled `std.builtin.string_literal` struct, bare or applied (`StringLiteral[value]`). As a
run-time parameter annotation the bare name auto-parameterizes (`StringLiteral[_]`, inferred per
call); elsewhere it is not concrete. A string literal implicitly converts wherever the nominal `String`
is expected (the struct's `@implicit` literal constructor). Any other `NAME` is a **struct type**
(`Point`), a **type parameter** in scope (a bare `T` inside a generic `def`), or a
**parameterized struct type** with arguments (`Pair[Int]`, `Pair[T]`, or the value form
`FixedBuffer[8]` / `Pair[2 + 3]`); the checker resolves which. A `param_args` entry is a
`type` or a comptime value `expression` (see **Parameterization**); the checker, not the
capitalization of a name, decides which an expression operand denotes. `Self.T` names one
of the enclosing struct's type parameters (Mojo spelling — a bare `T` is not in scope
inside a struct body); bare `Self` names the enclosing struct type (in a struct method)
or the conforming type (in a trait method). Inside a value-parameterized struct, bare
`Self` as a *type* is not supported (a value parameter can't appear in a type).
A **function/closure type** can retain its own compile-time parameters, parameter
conventions, origins, result-reference origin, and `thin`/`raises` effects. The
removed `capturing` effect is a parse error; checked callable environments
distinguish default, thin, closure storage, and canonical concrete
capture-origin sets with read/write access. For example,
`def[o: Origin[mut=True]](ref[o] Int) -> ref[o] Int` is the nominal
contract implemented by a matching `__call__`. `thin` marks a non-capturing
function pointer; the default function type can carry an environment. These facts
parse into the `ExprKind::FunctionType` expression node (upstream's), in an
annotation, a bracket operand, or an alias body alike, whose parameter types,
result, and typed error are annotation expressions; they participate in callable conformance, escape and
indirect-call checking, and are preserved in checked HIR and the call ops.
Own `def[...]` binders form a nested generic scope for a callable constraint or
compile-time callable value; a parametric function type is not an ordinary
runtime-parameter annotation.
`type_of(expression)` is upstream's magic function and parses into
`Type::TypeOf` in a type, and into a call expression in a bracket argument
or a `comptime` binding, with its operand retained, whatever the operand.
The checker reads every spelling alike: the operand's type, typed without
being evaluated (`var y: type_of(x) = 3`, `List[type_of(x)]()`, `comptime
T = type_of(x)`, `type_of(x) == Int`). A trait or a `&` composition of
traits gives the trait metatype (displayed `AnyTrait[Copyable]`, which has
no source spelling). In a signature the operand reads the parameters
declared before it (`y: type_of(x)`, `-> type_of(self.v)`); a later one is
an unknown name. A literal's type carries its value (`type_of(3)` is
`IntLiteral[3]`, `type_of(N + 2.5)` over `comptime N = 4`
`FloatLiteral[6.5]`); a type (`type_of(Int)`, R1176) is a checker error.
A named type whose head is a compile-time value rather than a type is the
value's subscript (`var x: tl[1]` over `comptime tl = TypeList.of[...]()`),
upstream's `__getitem_param__`; the value alone is "expected a type".
`generator_type` is upstream's `__generator_type[params] Result`
(`ParserExprs.cpp`'s `parseGeneratorType`): the type of a parameterized
`comptime` declaration read unapplied, its parameter list and the type its
application yields. `__generator_type` is a keyword. It parses into the
`ExprKind::GeneratorType` expression node wherever a type does, and as an expression too (an alias
body, `comptime Gen = __generator_type[Idx: Int] Int`), as `def` function
types do. A missing result is a parse error ("Expected an expression").
The result is one whole expression, so a `&` composition after it is the
whole result (`[G: __generator_type[T: Copyable] Copyable & Defaultable]`),
never further bounds of the parameter it types. A trait or an `&` chain
of traits converts as the trait value it composes (the checker's
`trait_value`, which an associated member's annotation uses too); any
other result is typed as an annotation, so an `&` whose left operand is
no trait is that operand's missing `__and__`. Any other operator
(`A & B | C`, `Int == Int`) is a compile-time value the checker evaluates
and rejects. A function type's result is a whole expression too, converted
as an annotation, so in `def(Int) -> Int & Copyable` the result is
`Int & Copyable`, which the checker rejects as no type.
A **member application** `type '.' NAME param_args` reads a type's
parameterized `comptime` member (`S[Int].Of[Bool]`, `M.Pair[A, B]`,
`_MLIR.KGENParamListType[Int]`) and parses into `Type::Assoc` with the
bracket list as its arguments, which the checker binds as an alias
application binds its list. A single compile-time value after a member
(`M.Buf[3]`, `Self.Ts[i]`) stays a projection subscript, which the
checker reads as the member's application when the member is
parameterized and as a dependent index otherwise.
A struct **construction** in type position (`TypeList[Trait=AnyType,
Ts.values]()`) parses into `Type::Value`, a compile-time value kept whole.
A construction through an applied member (`M.Of[Int]()`,
`TypeList.of[Trait=AnyType, Bool, Int]()`) is one too, kept as the call the
expression grammar parses.
It is a type only as the base of a subscript: `TypeList[Trait=AnyType,
Ts.values]()[i]` reads the construction's `__getitem_param__[i]`, as at the
pin, in a parameter, a result, a local annotation, and a bracket type
argument. A construction alone is a checker error ("expected a type, not a
value" at the pin). In a bracket list, a construction continues the postfix
chain it starts, so `rebind[TypeList[Ts.values]()[i]](x)` passes the
subscript as its argument.
A **`ref` result** `-> ref[origin] T` is the result slot's convention, as
upstream reads it, not a type: the declaration keeps the specifier
(`ret_reference`) beside the referent annotation `T`, one whole expression.
The specifier's operands classify as a parameter's do (an `AddressSpace`
operand is the result's address space, upstream's `ref[Self.origin,
Self.address_space] Self.T`). Signature checking substitutes
parameter/receiver origins at calls and rejects invalid escapes. The origin
is required: `-> ref T` is a parse error ("'ref' result requires an origin
specifier"), as at the pin. A field's `ref` (`var f: ref[o] T`, or an
origin-less `var f: ref T`) is a parse error, "'ref' patterns are only
valid on the left side of an assignment", as at the pin. `ref` is
contextual only after `->` and after a field's `:`, and only when a `[` or
a type-starting token follows; anywhere else (a local's or parameter's annotation, a bracket
argument) `ref[o] T` is the expression `ref[o]` and a stray referent, which
fails to parse, as at the pin.

A `NAME` is also a **SIMD type** when it is `SIMD[DType.<dt>, <width>]`,
`Scalar[DType.<dt>]`, or one of the
**scalar aliases** (`Int` / `UInt` / `Float64`, and the fixed-width `Int8` / `Int16` / `Int32` / `Int64`, `UInt8` / `UInt16`
/ `UInt32` / `UInt64`, `Float32`) — see **SIMD** — or a **`List[T]`** (see
**Collections**). These are recognized by the checker, not reserved words.

`ref NAME = place` is an executable local reference binding. It aliases variable,
field, or indexed storage without copying; indexed operands are evaluated once at
the binding. The lifetime check's loan analysis extends the owner through the reference's
last use and rejects overlapping mutation across branches, joins, loops, moves, and
calls. Origin unions in signatures, origin parameters, and reference returns are
retained syntax but do not yet have interprocedural semantics.

`comptime NAME [: type] [where clause] = expression` declares a
**compile-time constant** (`comptime N: Int where (True, "enabled") = 8`).
The right-hand side must be a comptime integer expression (literals, other
`comptime` constants, and arithmetic/bitwise/shift operators); its `IntLiteral`
value remains arbitrary precision until a declared value-parameter or runtime
scalar context materializes it. The constant is usable both as a value parameter
argument (`FixedBuffer[N]`) and as an ordinary `Int` at runtime. (Mojo removed
`alias`; `comptime` replaces it.)

A module-scope **generic alias** `comptime Alias[params]: Type where ... = ...`
declares a parametric abbreviation: the body is a type expression, a
**Bool proposition** (a predicate alias such as `comptime IsSmallCopy[T] =
conforms_to(T, Copyable) and IsTriviallyCopyable[T]`), or a compile-time
**value** (`comptime twice[n: Int] = n * 2`, or with a value annotation
`comptime plus_one[n: Int]: Int = n + 1`, which the body converts to). A type-bodied alias
application (`Alias[Int]`, in any type position) validates arity, bounds,
defaults, and the declared `where` clauses before expanding to the aliased
type. A predicate-alias application (`IsSmallCopy[T]`) is a compile-time Bool
proposition valid exactly where `conforms_to` and the `IsTrivially*`
predicates are: `where` clauses, conditional-conformance conditions, and
`comptime if` — not in type positions. Predicate-alias parameters take no
bounds beyond `AnyType` (spell requirements in the body) and no defaults.
Aliases lower sequentially, so a body may reference only already-declared
names (self-reference is an unknown type; an alias may expand an earlier
alias, including a predicate alias expanding an earlier one). A
value-bodied alias application (`twice[k]`, `Twice[3]`, `plus_one[n=3]`)
validates like a type-bodied one and is a compile-time value wherever one
is accepted. Origin parameters, aliases in function bodies, and using an
alias as a constructor callee or bare value are rejected. Repeated trailing `where` clauses are
retained independently on every declaration that accepts a clause (see
**function_def**).

The same constraint positions accept the current-Mojo `TypeList`
vocabulary: `TypeList.of[Trait=..., T1, ...]()` (a construction through
the bundled struct's `of` alias) and `TypeList[Ts.values]()` (the pack
adapter) carry `length` (deprecated alias
`size`) as an Int operand and
`any[P]()`/`all[P]()`/`all_conforms_to[Trait]()`/`contains[T]()` as
propositions (`P` an `IsTrivially*` spelling or a one-parameter predicate
alias); a compile-time TypeList value also binds with `comptime`, measures
with `len`, indexes with compile-time bounds checking, and drives
`comptime if`. A list reverses with `.reverse()` and lists concatenate with
`TypeList._concat[A.values, B.values]()`; the result measures and indexes
like any list, over closed lists and over packs still open alike.

```
comptime_if_stmt:  'comptime' if_stmt      # 'comptime' 'if' … 'elif' … 'else' …
comptime_guard_stmt: 'comptime' guard_stmt # its continuation is the rest of the block
comptime_for_stmt: 'comptime' for_stmt     # 'comptime' 'for' NAME 'in' expression ':' block
                                           # a destructuring target is a parse error
comptime_assert_stmt: 'comptime' 'assert' expression [',' expression]
assert_stmt: 'assert' expression [',' expression]
```

`comptime assert cond[, message]` is a **compile-time assertion**, allowed only
in a function body: at module scope and among a struct's or trait's members
the parser reports upstream's "'comptime assert' must be inside a function;
move this into a function body". Parentheses around the condition are an
ordinary parenthesized expression, so `comptime assert (\n cond\n), "m"` spans
lines and `comptime assert(c, "m")` asserts a tuple, as upstream reads both.
The elaborator judges the assertion per reached instance; for the rest of its
block its condition is known, as a `comptime if` arm's is.

`assert cond[, message]` is a **run-time assertion** under the same placement
rule, with upstream's "'assert' must be inside a function; move this into a
function body" at module scope and in a struct or trait body. `assert` is a
reserved word, so it names no variable. The message is one expression: a
second comma ends the statement early, a parse error. Parentheses read as for
`comptime assert`, so `assert(c, "m")` asserts a tuple. The parser keeps the
statement (`StmtKind::Assert`); the linker lowers it to a call of the standard
library's `debug_assert(cond[, message])` at the condition's location, by that
function's linked identity, so a `debug_assert` the program declares does not
capture it, as at the pin.

`comptime` also prefixes an `if` or `for` to give a **compile-time conditional**
(`comptime if cond:` — with `elif`/`else` like a normal `if`) or a **compile-time,
unrolled loop** (`comptime for i in range(1, 5):`). These are Mojo's *modern*
spellings — the older `@parameter if` / `@parameter for` are **deprecated** (mojo-lite
follows current Mojo, per the strict-subset rule, and does not accept the `@parameter`
forms). Both are **implemented** by a compile-time **elaboration pass** (`src/comptime.rs`,
run between parsing and checking): `comptime if` evaluates its conditions at compile
time and keeps only the taken branch — the others are **dropped before type-checking**,
so an unselected branch may contain code valid only for other specializations; `comptime
for` unrolls over a compile-time **`range(...)` or a compile-time tuple/list**
(`comptime for s in ("a", "b"):`), substituting the loop variable with its literal value
in each body copy, bounded by an iteration **quota**. Each copy, like a selected
`comptime if` arm, is a scope of its own, as upstream's: a kept block that declares a
binding is emitted as an elaborator-only `StmtKind::Scope` (no source spelling), so a
`var` in the body is one binding per iteration and may shadow a local of the enclosing
block. A zero-step range is empty
in both direct unrolling and VM-backed CTFE, so it produces no body copies and
does not consume loop fuel. Shared compile-time values
are `Int`/`Bool`/`String`/`Tuple`/`List` (integer arithmetic & comparisons, `and`/`or`/
`not`, `String` `+`/`==`, indexing a comptime tuple/list) and it reads `comptime NAME`
constants. **CTFE:** a `comptime` context may call a **pure top-level function** through
the same HIR, elaborator, and register-VM execution machinery as runtime code, under a shared fuel
budget (`comptime CAP = next_power_of_two(17)`).
**Materialization:** module-level `comptime` constants are inlined as literals into runtime
code (values, value-parameter arguments), so a top-level comptime value is usable inside
functions. Deferred: compile-time *type* values, CTFE of methods/generic functions, and
comptime constants of non-`Int`/`Bool` kind as value parameters.

## Implicit prelude and intrinsics

These facilities are not grammar — they are ordinary `NAME`s used in calls.
Public collections and `range` are declarations supplied by the implicit
self-hosted prelude; scalar conversion and a few host services retain compiler
intrinsics. Ordinary lexical bindings still shadow an implicit name.

- `range(stop)` / `range(start, stop)` / `range(start, stop, step)` — prelude
  overloads constructing the nominal `Range` struct (half-open `[start, stop)`).
  `Range` participates in the same checked `__iter__`/`__next__` protocol as
  nominal collections and user iterable structs; a zero step produces an empty
  iterator in the bundled proof implementation.
- `Int(x)` / `UInt(x)` / `Float64(x)` — numeric conversions: one argument of type
  `Int`, `UInt`, `Float64`, or `Bool`, producing the named type. (`Float64`→integer
  truncates toward zero; `Bool` is 0/1.)
- `print(...)` — writes intrinsic values or user structs that declare `Writable`
  and are streamed through `Writable.write_to` into a `Writer`, separated by a space
  and followed by a newline; returns `None`. Keyword arguments (`sep=` / `end=`)
  are not supported. This hook is the first-pass formatter boundary; the complete
  `repr`, reflective defaults, and String replacement fields share the Writer path.
- `Error(msg)` — constructs an `Error` from a `String` (see **try_stmt**).
- `String(x)` — materialize any `Writable` value into a buffered `String` (uses
  display writing, so `Bool` is `True`/`False` and `Float64` keeps a decimal point).
  Lets you build messages: `"n = " + String(n)`.
- `abs(x)` — absolute value of a numeric, preserving its type.
- `min(a, b)` / `max(a, b)` — `std.math`'s library overloads, which the prelude
  exports: a `SIMD` pair (`y: type_of(x)`, a literal materializing to its
  default type) or a `Comparable` value followed by any number of others. A
  module loaded while the prelude bootstraps, or a program linked without the
  prelude, reaches a builtin rule instead: two numeric arguments unified like
  an operator, returning their common type.
- `round(x)` — round a `Float64` to the nearest whole `Float64` (ties round half away
  from zero).
- `len(x)` — the length of a `String` (in bytes) or the result of the selected
  nominal `__len__` method (including List, Set, Dict, Range, and Tuple) → `Int`.
- `List[T]()` / `List[T](a, b, …)` / `List(a, b, …)` — call a concrete
  specialization of the nominal prelude `List` struct (see **Collections**).
- `IsTriviallyMovable[T]` / `IsTriviallyCopyable[T]` / `IsTriviallyDeinitable[T]`
  — Bool-valued compile-time predicates (not traits): the type conforms to
  `TrivialRegisterPassable`, or the base lifecycle capability holds and the
  corresponding operation is compiler-generated with recursively trivial
  fields. Usable in `comptime` control and bindings, `where` clauses, and
  conformance conditions; rejected as type-parameter bounds.

## Numbers

`Int` is a 64-bit signed integer, `UInt` a 64-bit unsigned integer, and `Float64`
an IEEE binary64 value. Source numeric literals are not those runtime types:
`IntLiteral` uses an arbitrary-precision integer, while finite `FloatLiteral`
uses an exact rational and preserves negative zero. Literal-only arithmetic and
compile-time folding therefore do not round or overflow between operations. Two
*concrete* numeric types never mix in one operator — `var i: Int = 1` then `i +
f` (with `f: Float64`) is a type error; convert first.

**Literal coercion.** Numeric literals are flexible: an `INT` literal coerces to `Int`,
`UInt`, or `Float64`, and a `FLOAT` literal to `Float64`, materializing to whatever the
context wants. So `var u: UInt = 0`, `var f: Float64 = 3`, `u + 1`, and `1 / 2` (=
`0.5`) all work without an explicit conversion. A literal combined only with other
literals stays a literal (`var u: UInt = 1 + 2`); combined with a concrete numeric it
takes that type (`u + 1 : UInt`). The explicit conversions `Int(x)` / `UInt(x)` /
`Float64(x)` are still needed to convert *between concrete* numeric types. Integer
materialization uses destination-width two's-complement wrapping; float materialization
rounds the exact value once to binary32 or binary64. The ops represent this boundary
with an explicit `mojito.literal_materialize`.

## SIMD

`SIMD[DType.<dt>, <width>]` is a fixed-width vector of `<width>` lanes of element type
`<dt>` — a built-in **parameterized** type. `<width>` is a comptime `SIMDLength`
(upstream's library struct, bundled as `std/builtin/simd_length.mojo`; an
`Int` or literal converts to one) and must be positive, though not a power of
two (the pin admits `SIMD[DType.float32, 3]`); `_` in a
construction infers the width from its explicit lanes. The transitional
`SIMDSize` spelling was removed upstream (2026-08) and rejects like any
unknown name. `<dt>` is written `DType.<dt>` where
`DType` is a built-in namespace (`DType.<dt>` is valid only inside a `SIMD[...]`
argument, never as a value).

- **Element types (`<dt>`)**: platform-sized `int`, `int8` / `int16` / `int32` / `int64`, `uint8` / `uint16` /
  `uint32` / `uint64`, `float32`, `float64`, `bool`. (The wider integers and the
  low-precision floats of real Mojo are not included.) Integer arithmetic is
  **bit-accurate** — it wraps at the element width; `float32` rounds each result to single
  precision, `float64` keeps full double precision.
- **Scalar aliases**: `Int8`…`Int64`, `UInt8`…`UInt64`, `Float32` mean `SIMD[DType.<dt>,
  1]`; `Byte` is exactly an alternate spelling of `UInt8` (there is no separate
  byte-string literal family). **`Float64` is unified with `SIMD[DType.float64, 1]`** — they are the same type
  (as in real Mojo), so a `Float64` splats into a `float64` vector, a `float64` vector's
  lane reads/writes as a `Float64`, and either annotation names the same type; internally
  a width-1 `float64` keeps `Float64`'s native representation. `Int` similarly
  canonicalizes with `Scalar[DType.int]` while retaining its native VM representation.
- **Construction**: `SIMD[DType.int32, 4](1, 2, 3, 4)` takes exactly `<width>` element
  arguments; `SIMD[DType.int32, 4](7)` **splats** one value across all lanes. A scalar
  alias constructs a width-1 vector: `Int32(5)`. **Explicit construction converts**
  runtime values: an integer source (`Int`, `UInt`, any width-1 integer scalar, or —
  for integer targets — any `Intable` value through `__int__`) wraps to the element
  width or converts numerically into float lanes, and a float source adjusts
  precision across float widths. A float source never converts to an integer lane —
  spell the truncation (`Int(x)`) first. Implicit contexts (bindings, operator
  splats) stay literal-exact.
- **Generic widths**: a `def` may take its width as a `[w: SIMDLength]` value
  parameter and use it in `SIMD[...]` positions; each call monomorphizes, and an
  invalid bound width is rejected during checked elaboration. (A struct-parameter
  width stays deferred.) `v.length` is the vector's `SIMDLength` parameter, and a
  `SIMDLength` converts to any vector through `SIMD`'s `@implicit
  __init__(SIMDLength)` (`Int(w)`, `n * w`, `var x: Int = v.length`).
- **Operators** (elementwise, both operands the same SIMD type; a numeric *literal*
  converts to the other operand's type through `SIMD`'s declared `@implicit`
  literal initializer, so `Int8(x) + 2.5` fails that instance's float-dtype
  assert): `+ - *` on any numeric element type, `/` on
  `float32`, and unary `-v` on numeric lanes (integer lanes wrap). Comparisons
  `== != < > <= >=` return a `SIMD[DType.bool, <width>]` mask.
  (`// % **` on SIMD and mixed-width broadcast are deferred.)
- **Methods**:
  - `v.cast[DType.<dt>]()` converts elementwise: integer targets re-wrap at the new
    element width, float targets convert numerically (`float32` rounds), and a float
    source truncates toward zero into integer lanes; `bool` casts are deferred.
  - `mask.select(t, f)` blends elementwise through a `bool` mask; the two cases
    share one dtype at the mask's width (a scalar/literal case splats).
  - `v.reduce_add()` / `reduce_mul` / `reduce_min` / `reduce_max` collapse numeric
    lanes to the width-1 scalar (integer `add`/`mul` wrap per step; `DType.int`
    results are the native `Int`); `mask.reduce_and()` / `reduce_or` yield `Bool`.
  - `v.shuffle[*mask]()` and `v.shuffle[*mask](w)` gather lanes by
    compile-time indices, one per receiver lane, each below twice the width,
    from the receiver's lanes followed by `w`'s (or its own again); `v.join(w)`
    appends `w` at twice the width. All three are upstream's declared
    methods. (`rotate_*`/`interleave` are deferred.)
- **Lane read**: `v[i]` (`i` an `Int`) returns lane `i` as the width-1 scalar
  `SIMD[DType.<dt>, 1]`.
- **Lane write**: `v[i] = e` sets lane `i` (see **assignment**); `e` is a same-dtype
  scalar or a splatting literal, wrapped to the element width. `v[i] += e` works too.

## Collections

Public `List`, `Set`, `Dict`, `Range`, and heterogeneous `Tuple` values are
self-hosted nominal structs supplied by the implicit prelude. Collection
displays lower to their constructors, and comprehensions call ordinary
`append`, `add`, or `__setitem__` methods. The VM has no native public
List/Set/Dict/Range representation; only compile-time lists and the private
heterogeneous runtime-pack carrier remain compiler-owned aggregates.

`List[T]` is a growable homogeneous value type. It is `Copyable` when `T` is
`Copyable`; otherwise a transfer requires `^`, so assigning or passing a linear
List is not an implicit copy.

- **Construction**: `List[T]()` (empty), `List[T](a, b, …)` (explicit element type), or
  `List(a, b, …)` / the literal `[a, b, …]` (element type **inferred** from the
  arguments — numeric literals unify, so `[1, 2.0]` is `List[Float64]`). An empty
  literal `[]` and empty `List()` can't infer `T`, so use `List[T]()`.
- **`len(xs)`** calls the selected nominal `__len__` → the number of elements.
- **Index read**: `xs[i]` (`i` an `Int`, in `0..len`) → the element (type `T`). Negative
  indices are not supported yet; a runtime out-of-range index is an error.
- **Slice read**: `xs[start:stop]` or `xs[start:stop:step]` preserves omitted,
  negative, and strided bounds in the `ContiguousSlice` (no step value, or
  `None`) or `StridedSlice` (an `Int` step) its literal constructs and invokes
  List's ordinary checked `__getitem__`; the contiguous overload returns a `Span` over the list, the
  strided one an eager `List[T]` copy. The contiguous overload is
  strict — a negative, out-of-range, or reversed bound aborts (an uncatchable
  trap) instead of normalizing; only strided slicing keeps
  `StridedSlice.indices()` normalization.
- **Iteration**: `for x in xs:` binds `x` to each element (type `T`).
- **Mutation**: `xs[i] = e` (index assignment) and the mutating methods `append(e)`,
  `insert(i, e)`, `remove(e)` (removes the first equal element), `pop([i])` (removes and
  returns the last element, or the one at index `i`), `clear()`, `reverse()`, and
  `extend(other)` (append all of another `List[T]`). A `List` is a value type, so these
  mutate the list in place at its **place** — a variable (`xs.append(e)`) or a field/index
  chain rooted at one (`bag.items.append(e)`, `p.rows[i].clear()`) — never a temporary or
  call result (a checker error).
- **Queries** (read-only, allowed on any list): `count(e)` (number of equal elements) and
  `index(e)` (index of the first equal element; a runtime error if absent). `remove`,
  `count`, and `index` compare elements, so they require an **equatable** element type
  (`Int`/`UInt`/`Float64`/`Bool`/`String`/`None`). Negative scalar indexes and
  complete standard-library APIs such as `sort` remain outside the proof subset.

`Set[T]` and `Dict[K, V]` are likewise nominal proof-library structs, not deferred
syntax or VM values. Set/dictionary displays and comprehensions infer homogeneous
types and construct them through ordinary calls. Set provides checked add,
membership, sizing, value iteration, and writing; Dict provides checked key
lookup/update, membership, sizing, key iteration, borrowing key/value/item
views, and writing. Their current generic bounds and APIs are narrower than
Mojo's full standard library.

`Tuple[T1, …, Tn]` is a nominal **fixed-size, heterogeneous** value type whose
protocol conformances are synthesized conditionally from its elements.

- **Construction**: the literal `(a, b, …)` (`()` empty, `(a,)` a 1-tuple; a plain `(e)`
  is grouping). Element types are inferred; element-wise coercion means `(1, 2)` fits
  `Tuple[Float64, Float64]`.
- **Index read**: `t[i]` where `i` is a **compile-time constant** `Int` (a literal or a
  `comptime` value) — required because the elements are heterogeneous, so the result type
  depends on the (statically known) index. A runtime index, or one out of range, is a
  checker error.
- **Immutable**: no element write (`t[0] = e` is rejected), though the whole `var` can be
  re-assigned.
- **Unpacking**: declaration destructuring (`var a, b = t`) and simultaneous
  assignment (`a, b = t`) check arity, evaluate the tuple once, and bind or write
  each destination. Tuple does not currently declare the runtime `Iterable`
  protocol; compile-time pack/tuple iteration is a separate elaboration path.

`Pointer[T, origin]` is the built-in low-level pointer — a handle to contiguous
heap storage of element type `T`. The pin declares no `UnsafePointer`, so that
name is unknown unless a program declares it; `MutPointer`/`ImmPointer` fix the origin argument's mutability.
`origin` has no default: a type position must bind it (`MutUntrackedOrigin`
is the origin of heap allocations) or unbind it with `_` or `...`, and one
leaving it open (`var y: Pointer[Int] = p`, a field, a parameter, a
`comptime` alias, a nested type argument) fails to infer it, as the pin
reports. In expression position `Pointer[T]` is the partial application
`Pointer[T, _]`: `Pointer[Int](to=x)` infers the origin from its
initializer, while a static call through it (`Pointer[Int].unsafe_dangling()`)
fails to infer the parent struct's parameters. Unlike the value-type collections, a pointer **aliases**:
copying it preserves allocation identity and the typed element offset, so two copies
refer to the *same* storage (this is what lets
a value-type struct own mutable heap storage, e.g. a self-hosted `List`).

- **Allocation** is layout-based through `std.memory`:
  `alloc(Layout[T](count=n))` (with optional `alignment=`) returns an
  `Allocation[T]` owning its storage through a `ThinAllocation[T]`;
  `allocation.unsafe_ptr()` exposes the raw pointer and `dealloc(allocation^)`
  releases it. Both owners are linear (`not Deinitable`): implicit
  drop is a checker error. `unsafe_alloc[T](n, alignment=…)` is the
  raw-pointer migration spelling; `alloc` is a prelude name, the rest import
  from `std.memory`. The static `Pointer[T].alloc[_aligned]` surface is
  rejected in user code with the pin's "'Pointer[Int, _]' value has no
  attribute 'alloc'" — it survives only as the compiler-private heap
  primitive `Pointer[T, MutUntrackedOrigin].alloc[_aligned]` inside bundled
  stdlib sources.
- **Dereference**: the empty subscript `ptr[]` reads, and `ptr[] = e` (and
  `ptr[] += e`) writes, the pointee at offset 0 — current Mojo's direct
  dereference spelling. Empty brackets on a non-pointer value are a checker
  error, and `p[None]` is not a dereference.
- **Load / store**: `ptr[unsafe_offset=i]` (current Mojo's keyword spelling)
  reads the pointee at offset `i`, and `ptr[unsafe_offset=i] = e` (and
  `+= e`) writes it; the pointer keyword subscript is a place, so `ref r =
  ptr[unsafe_offset=i]` aliases the pointee and a `mut` argument writes back
  through it, and the base may be a field chain (`self.p[unsafe_offset=i]`).
  A store needs the pointer origin's mutable capability, not a mutable
  binding: a pointer parameter is written through. Positional `ptr[i]`
  reads, and `ptr[i] = e` (and `ptr[i] += e`) writes, the same pointee (an
  `Int` offset; the positional forms are upstream-deprecated and stay
  accepted as a bridge until the next re-pin); `e` must be a `T`.
- **`unsafe_*` operations** (current Mojo's vocabulary): `unsafe_offset(i)` is
  provenance-preserving element arithmetic; `unsafe_write(value)` moves — and
  `unsafe_write(copy=v)` copies — a value into the pointee at offset 0;
  `unsafe_take_pointee()` moves the initialized pointee out (leaving the slot
  uninitialized); `unsafe_deinit_pointee()` destroys it (element must be
  `Deinitable`); `unsafe_free()` releases the allocation.
- **Arithmetic/comparison**: `ptr + i` and `ptr - i` preserve provenance;
  subtracting pointers from the same allocation returns their element distance.
  Equality compares allocation identity and offset.
- **`free()`** (deprecated upstream alias of `unsafe_free()`): invalidates the
  allocation and every alias. Non-base frees,
  double frees, use-after-free, and out-of-allocation access are runtime errors.
- **Dangling**: `Pointer[T, origin].unsafe_dangling()` creates a non-null placeholder
  that can be stored but not dereferenced or freed (the pre-rename
  `dangling()` spelling rejects with a rename hint).

## Tokens (lexical structure)

Terminals above are produced by the lexer. Character classes: `letter` = ASCII
`A`–`Z` / `a`–`z`, `digit` = ASCII `0`–`9`.

```
NAME:  (letter | '_') (letter | digit | '_')*       # minus the reserved words below
INT:                                                 # currently stored signed-64; '-' is the operator
    | dec_digits                                     #   decimal
    | '0' ('x'|'X') hex_run                           #   hex 0xFF
    | '0' ('o'|'O') oct_run                           #   octal 0o77
    | '0' ('b'|'B') bin_run                           #   binary 0b0111
digit_run: digit (digit | '_')*                       # repeated/trailing `_` is current Mojo
dec_digits: digit_run                                 # leading-zero decimal is only `0`/all-zero
hex_run: (hex | '_')+                                 # each based run must contain a real digit
oct_run: (octal | '_')+
bin_run: ('0' | '1' | '_')+
FLOAT:
    | dec_digits '.' (digit | '_')* exponent?        # `2.`, `2.5`, `2.e3`
    | '.' digit_run exponent?                        # `.5`
    | dec_digits exponent                            # no point, but exponent makes it floating
exponent: ('e' | 'E') ('+' | '-')? digit_run
STRING:                                              # prefixes are case-insensitive
    | ['r'|'R'] ('"' | "'") (string_char | escape)*  ('"' | "'")
    | ['r'|'R'] ('"""' | "'''") (any_char | escape)* ('"""' | "'''")
    # raw forms retain backslashes; non-raw triple forms suppress `\\` + newline
escape:                                              # fully decoded to real chars
    | '\a' | '\b' | '\f' | '\n' | '\r' | '\t' | '\v' | '\\' | '\"' | "\'"   # simple
    | '\' octal [octal [octal]]           # one-to-three octal digits, value <= 255
    | '\x' hex hex                        # 2-hex-digit code point (0–255)
    | '\u' hex hex hex hex                # 4-hex-digit Unicode scalar
    | '\U' hex hex hex hex hex hex hex hex # 8-hex-digit Unicode scalar
    # each numeric escape names a Unicode scalar, encoded UTF-8 into the string;
    # a non-scalar value (e.g. a surrogate) or a missing/bad digit is a lex error.
    # NB: `\u`/`\U` are the exact-hex-digit forms — Mojo has NO `\u{…}` brace form.
TSTRING:                                             # interpolation; parsed into sub-exprs
    | t_prefix STRING-body-with '{' expression '}'  and  '{{' '}}' literal braces
t_prefix: case_insensitive('t' | 'rt' | 'tr')
    # raw/interpolated prefixes may appear in either order/case. Interpolation
    # boundary scanning respects braces inside nested strings, comments, and
    # nested t-strings; Writable-checked values construct the self-hosted lazy
    # `TString` (literal segments plus interpolation snapshots, formatted at
    # write time).
```

Reserved keywords (cannot be an unquoted `NAME`):

```
var  def  struct  trait  comptime  return  pass  None  and  or  not
if  elif  else  while  for  in  break  continue
raise  try  except  finally  raises
import  from  as
```

`True` / `False` lex directly to boolean literals, so they are reserved too.
Any name may be **stropped** with backticks: `` `var` ``, `` `with space` ``, and
`` `with#symbol` `` each lex as one ordinary `NAME` whose value is the text between
the delimiters. A stropped name cannot span a newline.
The type names `Int` / `UInt` / `Bool` / `String` / `Float64`, the decorator name
`fieldwise_init`, the built-in trait names (`AnyType`, `Copyable`, `Movable`, …), the
type-alias `Self`, and `self` are **not** reserved (they are ordinary `NAME`s that are
special only by position). Punctuation tokens include `@` (decorator), `.` (member
access), `&` (trait-bound conjunction), `...` (the ellipsis marking an unimplemented
trait-method requirement), `^` (the transfer sigil), and `[` / `]` (type-parameter and
type-argument lists).

Structural tokens (significant-indentation / offside rule):

- `NEWLINE` — ends a logical line; suppressed inside parentheses or brackets `[ ]`;
  blank lines emit nothing; one is synthesized at end-of-input if the last line lacks a
  trailing newline.
- `INDENT` / `DEDENT` — emitted when leading-space width increases / decreases (one
  `DEDENT` per level unwound); an unmatched dedent is an error. Indentation is ignored
  inside parentheses or brackets `[ ]`.
- `EOF` — end of input, after unwinding open `INDENT`s.

Whitespace (spaces, tabs, `\r`) between tokens is insignificant; there are no
comments.

Integer bitwise and shift operators, augmented assignment, matrix-multiply protocol
dispatch, and chained comparisons are supported.

## Example derivations

(1) `-a + 10 * 2`  →  `(-a) + (10 * 2)`

```
expression → disjunction → conjunction → inversion → comparison → sum
sum:
    | sum:                                  (left operand)
    |     term: factor: '-' factor
    |                   → '-' primary: atom(NAME a)
    | '+'
    | term:                                 (right operand)
          term:   factor: primary: atom(INT 10)
          '*'
          factor: primary: atom(INT 2)
```

`term` (`*`) binds tighter than `sum` (`+`); `factor` (unary `-`) binds tighter than
`term`, so `-` attaches to `a` alone.

(2)
```
if x < 0:
    pass
elif x == 0:
    pass
else:
    pass
```
```
if_stmt:
    'if'  comparison(x < 0)  ':'  block
    elif_stmt:
        'elif'  comparison(x == 0)  ':'  block
        else_block: 'else' ':' block
```

Each `block` is `NEWLINE INDENT pass NEWLINE DEDENT`; the `elif` / `else` keywords sit
at the `if`'s indentation, so the `DEDENT` closing one arm's block lands the parser
back where it picks up the next.
