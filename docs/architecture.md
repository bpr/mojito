# Architecture After Parsing

Companion references: [feature support](features.md),
[symbol ownership and navigation](symbol-map.md), and the
[VM instruction set](vm-instruction-set.md).

This document describes mojito after parsing. Its simplest input is the parsed
program:

```rust
Vec<ast::Stmt>
```

When the compiler is running from a file path, the first post-parse stage may
also parse imported modules and link them into that same shape. Lexing and
parsing are intentionally out of scope here; see [the frontend guide](frontend.md).
This file starts where the parser stops and follows a program through module
linking, compile-time elaboration, semantic checking, emission,
compiler analyses, drop elaboration, and execution on the register VM.

## Workspace Layout

Since the 2026-09 crate split, each pipeline phase is its own workspace crate
under `crates/`, and the root `mojito` crate is the facade: the driver
(`compiler::Compiler`, `artifact`), the CLI (`main.rs`), and a `lib.rs` that
re-exports every crate at its historical module path (`mojito::checker`,
`mojito::mir`, ...), so consumers and tests are unaffected by the split.

Dependency direction is enforced by Cargo. Bottom-up: `mojito-common`
(token/literal/errors/slot names, `OwnerId`) → `mojito-ast` (+ structural call
binding and the lang-item table) → `mojito-symbol` (callable identity, the
`SymbolRef` a type or an op names a declaration by) → {`mojito-lexer` →
`mojito-parser` → `mojito-module`, `mojito-native-core`} →
`mojito-dialect` → `mojito-checked` → `mojito-emit` →
`mojito-checker` → `mojito-vm` → {`mojito-native` →
`mojito-pliron` (feature-gated), `mojito-comptime`} → the root facade.
`mojito-checked`, `mojito-emit`, and `mojito-checker` sit on
`mojito-dialect`, as upstream's `MojoParser` sits on its dialects, and no
dialect, pass, VM, or backend depends on any of them. Note that the crate DAG is
not the pipeline order: `mojito-native` sits **above** the VM because the
elaborator owns its compile-time executor (`VmBackend::evaluate`), as upstream's
elaborator owns its interpreter (what a compile-time `print`
writes is the elaboration's output, `Elaborated::compile_time_output`, which the
CLI prints before a run's output or at compile time and an executable never
prints), and `mojito-comptime` sits above the checker because it elaborates the
program the check consumes. `mojito-dialect` may depend on `mojito-common`,
`mojito-ast`, `mojito-symbol`, and `mojito-native-core` (the target a layout is
for) alone: it holds the Pliron dialects shaped like upstream's `hlcf`, `kgen`,
`lit`, and `pop`, the one form of a type, a parameter, a compile-time value, and
an origin with them, and the tables of the `__mlir_op` operations, LLVM
intrinsics, and libc functions the library calls (`mlir`, `llvm_intrinsic`,
`ffi`). It needs `pliron` but never LLVM, so the default build holds it
([`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md)). A slot's
number and the tag of a shadowing slot's name (`mojito_common::slot`) are below
it. A program's declarations
(`mojito_dialect::declarations::Declarations`), a package's records of its own
(`package_declarations`), the values an op holds (registers, constants, a call's
compile-time arguments and contracts, places, loans, labels, source locations,
and effects), with the
ownership rules `check-lifetimes` and `lower-lit` read (the move, loan,
interior, and register-loan lattices, `ValueSet`, destructor and copy
insertion's rules, a call's parameter contract, a consuming load's lowering),
and the rules of calls, the inliners, instantiation, folds, memory lowering, and
unused parameters, over declarations, types, and constants alone
(`call_bindings`, `type_facts`, `fold::rules`, `inline_cost`, `splice`,
`instantiation`, `memory_rules`, `parameter_rules`, `struct_reads`,
`symbol_table`, `call_order`), sit in `mojito-dialect` beside the ops, as
upstream's sit in its dialect libraries (`LITUtils`, `KGENUtils`, the ops'
folders). The rules that classify a type (`type_facts`, `lifecycle_rules`,
`storage_parts`, `aggregate_parts`, `kgen::utils`), those over a struct's
fields and deaths (`struct_reads`, `destructor_rules`, `pack_spreads`,
`consumes`, `construction`), those that bind a call's operands
(`call_bindings`, `call_contract`, `callable_contract`, `memory_rules`), those
that instantiate and inline a call (`instantiation`, `splice`, `inline_cost`,
`symbol_table`), those for the parameters a callee reads
(`parameter_rules`, `parameter_reads`), and the lattices `check-lifetimes` reads
(`loan_lattice`, `register_loan_lattice`, `value_set`, R3554) are asked of a
Pliron type handle, a callee's
signature read from its own `!kgen.generator` or `!kgen.func`
(`call_contract::{CalleeSignature, CalleeResults}`), and of a struct through
`TypeDeclInfo` or the module's `KgenModule`. The verifiers of the ops and
the symbol uses compare the handles themselves (R3552, R3553), as upstream's
`verifyCallOp` does, and a fold reads its operands' types off their values
(`fold::rules::Operand`, R3703), as upstream's reads its op's `getType()`. A
symbol is spelled from the handles it names (`mangling`, R3556), as upstream's
`mangleParameterValues` spells its parameter attributes, and a diagnostic prints
one through `display`. The walk that spells a key is `mojito-symbol`'s, one for
the check's types and for the handles (`type_key::KeyForm`). The elaborator
binds an instance's parameters to type handles and parameter attributes, and
compares two types an instance holds as handles (`native::mono::Bindings`,
R3557), as upstream's elaborator binds its attributes. It substitutes them
with the one `ParameterReplacer` and `ParameterEvaluator`
(`native::mono::{closing, evaluator}`, R3558), whose context reads a
reflection, a member, and a conformance from the declaration ops, as
upstream's `IREvaluatorContext` does. An instance is keyed by its parameter
attributes (`native::mono::InstanceKey`, R3559), as a node of upstream's
elaborator is by its `ParameterExprArrayAttr`. It finds the struct instances a
body reaches, and the lifecycle members it runs, by the handles the body holds,
and makes each instance by cloning the struct's own op
(`StructDeclOp::instantiate`, R3727), as upstream makes a `StructInstanceOp` of a
`StructGeneratorOp`. It evaluates a compile-time value as the attribute the op
holds, and keys an application's result by its argument attributes
(`Specializer::evaluated`, R3728), as upstream's `concretizeParameterExpr` does.
It reads a declaration as the op that makes it (`KgenModule::callee`, R3729), a
function's parameters off its `!kgen.generator` (`DeclaredParams`), and closes
an instance's signature on that type (`Specializer::instance_signature`), as
upstream rewrites a generator's own type. The
rules only the emitter reads (`call_shape`, `call_defaults`,
`collector_rules`, `origin_loans`) sit in `mojito-emit`, as upstream's call
emission sits in its parser, and are asked of handles too: a call is shaped by
its callee's `!kgen.generator` or `!kgen.func` (`call_contract::CallShape`, by
which the check binds it too), and its loans by the origin
attributes of its types. A type answers for its own native layout
(`layout::DataLayoutInterface`, upstream's interface of that name), so whether an
owned argument stays in memory (`TypeDeclInfo::owned_in_memory`), a layout query
of the elaborator, and a constant's image (`materialize`) are asked of a handle.
Mojito's struct types stay nominal in the concrete program, so the asker's
`LayoutCx` says what a struct's fields are (`DeclaredFields`). The VM loads each
register, constant, and callee from its handle or attribute, and an evaluation's
result returns as an attribute. The LLVM lowering converts a type from its
handle too, and reads a struct's fields from its `lit.struct_decl`, so
`erase-type-symbols` erases those declarations only once every pass that
converts a type has run. A pass under
`mojito-dialect`'s `transforms` reads its ops alone and builds no op (R3388):
what an op's attributes hold comes from `attr_type_walker::held_parts`,
upstream's `AttrTypeWalker`, a replacement through them and the values' types
from `attr_type_replacer`, upstream's `AttrTypeReplacer`, by its client's policy
(`Replacement`: a call's binding, or the move of a closure storage's binders),
and the callees and lifecycle members a body runs from
`transforms::callee_reads`. `mojito-dialect` is a dependency of the root,
`mojito-native`, `mojito-vm`, and `mojito-pliron`, each edge required.
`mojito-emit` sits directly above `mojito-dialect` and depends on `mojito-ast`,
`mojito-checked`, `mojito-common`, `mojito-symbol`,
`mojito-dialect`, and `pliron`: it is the emitter, upstream's
`IREmitter`, which builds a body's `kgen.generator` straight from the checked
program's statements through the dialects' builders (stage W4 of
[`docs/pliron-backend-pivot-plan.md`](pliron-backend-pivot-plan.md)). It
declares the program before it emits a body, as upstream's emitter does
(`declare.rs`, over the closure analysis of `closure_analysis.rs` and the lifted
expressions of `comptime_thunks.rs`), and no other crate does. It builds the
frame of every lowering unit the program spells (a top-level `def`, a struct's
method or initializer, a trait default, and the wrapper of one a struct
inherits, with its receiver and its named result) and of the module initializer,
a function taking `*args` or `**kwargs` binding each collector's one slot by one
rule (`mojito_emit::declare::body_parameter_ty`), the statements and structured
control flow, places, leaf expressions, operators (an `and` or `or` whose result
is an operand's value included), and direct calls (their operands, call-result
slots, error regions, and transfers of their arguments' loans, `copy=`
constructions, and `pop.external_call`s), method calls, calls through a trait
bound and constructions through an initializer's witness (each the
`kgen.call_param` of its `#kgen.get_witness`, picked at the call site as
upstream's `emitCall` picks it, by
`mojito_dialect::call_contract::method_witness`), a truthiness test's `__bool__`
call, built as any method call on its operand, membership tests, and subscript
reads through an accessor (the call `a.__getitem__(i)` is, or, for a struct
declaring `__getitem_param__`, the method call `a.__getitem_param__[i]()`, whose
index is a parameter and is never emitted), and the reference an accessor
or a method returns (its call typed as the reference, read through its bare
handle or, when its origin borrows an argument or its consumer's setup reads it,
through a hidden slot holding its loans), and each argument a call leaves to its
default (built right before the call op by the rules of
`mojito_emit::call_defaults`), and the `VariadicPack` a call passes its callee's
`*args` (each element's address, or a value bound to a slot of the call's,
gathered in a `lit.ref.pack.create` right after the defaults, its referents kept
live after the call op, the owner a value was read out of among them; an owned
pack's every element such a value, its slot marked destroyed, since the callee's
pack destroys it; by the rules the fill shares, `mojito_emit::collector_rules`),
or the `VariadicList` of a homogeneous one (the element references in a
`pop.array.create` in the `__passed_varargs__` slot, and the call of the list's
`@implicit` constructor on it), a variadic accessor's indexes among them, and
the `StringDict` it passes its callee's `**kwargs` (its empty constructor's
result in a slot of the call's, one `_insert` per collected keyword, and the
slot forwarded as the last operand, built after the defaults and before the
`*args` collector, as the fill builds it; a forwarded `**kwargs^` is passed as
it is), and the closures a body declares: as upstream's `ClosureEmitter` emits a
closure where its declaration stands, the walk emits each nested `def` or lambda
there, its lifted body's generator framed in the scope its declaration sees and
returned beside the body's, over the closure analysis
(`mojito_emit::closure_analysis`). It builds a capturing closure's storage in a
slot, by its `__init__` over the captures, and calls and reads it there. The
lifted body is emitted first, knowing its captures and not the storage, as
upstream's `constructClosure` emits it. A capture is a local of the body holding
a reference (`BodyCapture`). One the capture list names is bound as the body
opens, as `createCaptureValues` binds it, and any other before the first step
that names it (`Emitter::bind_named_captures`), as `addCaptureValue` does. The
finished body then becomes the storage's method (`OpenUnit::lift_into_method`,
after `liftClosureIntoMethod`): it takes the storage as its leading `read`
parameter, and its head makes each reference to the field keeping the capture.
The storage's synthesized members and its `__call__` witness are emitted after
that method (`storage_members.rs`), by the rules
`mojito_emit::closure_analysis`' `ClosureStorage` states. Once everything
lifted under a storage is emitted, each reference to an enclosing binder the
storage declares as its own moves to it (`Emitter::own_storage_binders`), as
`liftClosure` replaces them. A call of any other closure is direct, and its
value is a `mojito.closure_make`. Each call op names the owners it accesses
through the closures it reaches, each an operand of the op (`CallTail`,
`CapturedAccesses`), which `check-lifetimes` reads as uses of them. A function
passed where a `def(...)` bound is wanted is the empty `kgen.struct_create` of
its inflated type (`Emitter::inflated_value`), a temporary the call's operand
rules then place. A body learns of its closures and of its lifted functions
where the walk reaches the statement or the expression that holds them
(`Emitter::{take_statement, take_expression}`): a statement takes its own, and a
construct that builds its parts at several points, an `elif` or a `case`
condition or a loop's iterable, takes each part where it builds it. Nothing is
read ahead of the statement being built, as in upstream's parser. A nested `def`
is a statement with a suite of its own, and its body is built by steps within the
body around it (`OpenClosure`, below). A closure the
walk never evaluates, a lambda in a compile-time argument, is emitted once its
statement is built (`Emitter::emit_unreached_closures`), and those of a suite
nothing builds, an untaken `comptime if` arm or a covered case, where the suite
stands (`Emitter::take_dead_parts`), since `check-lifetimes` reads them. A
body's closures are returned in declaration order wherever the walk reached
each, and its lifted functions in the order the walk took them. A unit's emission is every function it lowers to
(`emit_unit`): its body, or the fieldwise constructor and lifecycle members the
compiler synthesizes for a struct, built field by field, with the functions
lifted for its parameters' evaluated defaults and for its compile-time
expressions, which the declaration pass and the emitter find by one rule
(`mojito_emit::comptime_thunks::ComptimeThunks`). A local `comptime` binding
of a parameter expression has no slot and no op: each read is the expression, as
upstream's alias is its value attribute, and a display is built where it crosses
to run time. It refuses every other construct by a stable label, which fails the
compile. It is the production lowering: `src/emission.rs` emits the program's
module, and every pass from `lower-semantic-cf` to the elaborator runs on that
module in place, as upstream's pass manager runs over one module
(`CompiledProgram` holds it with its context, R3499). In `mojito-pliron`,
`kgen_to_llvm` lowers the concrete program's `kgen.func` ops to the `llvm`
dialect, the one native lowering; `lower/` keeps only the pieces it shares:
signatures, types, thunks, globals, and the atomic and foreign call helpers
([`docs/notes/dialect-lowering.md`](notes/dialect-lowering.md)). In
`mojito-native`, `native::elaborate` builds a program's instances as `kgen.func`
ops cloned from their `kgen.generator` ops, sharing `native::mono`'s worklist,
instance keys and names, and call binding, closing each parameter use of a
parametric instance with `mono`'s own rules, running each compile-time
application on `mojito-vm` over the instances it builds itself, unrolling each
`comptime for` it reaches as upstream's `processComptimeForOp` does, and
refusing by name every construct it has not taken yet. It runs on `mono`'s
elaborator stack. It is the only elaborator: `run`, `exec`, and the native
lowering elaborate with it (`Compiler::elaborate_generators`,
`artifact::run_artifact`), refusing a program with any instance it refuses
(`Elaborated::whole`); `mono` holds no work on bodies of its own. In
`mojito-vm`, `machine/dialect.rs` loads a concrete module's `kgen.func` ops into
the engine's `Op`s, as upstream's interpreter compiles a concrete function
(`FunctionIRBytecode::compile`), regions, terminators, and vector ops included.
It lays out the blocks and region ops the engine's cursor runs, so the engine
reads no IR once a program is loaded. `run` and `exec` run it: the generators
elaborated and placed for the VM (`lowering_detail::PlacementFor::Interpreter`,
which keeps each named allocation's name), the rest of the concrete pipeline run
over the instances by `mojito-dialect`'s `transforms::finish::finish_concrete`,
the driver the lowering through the dialects shares, and the module run by
`Backend::run_module`. Under the elaborator, a compile-time application's
fragment runs the elaborator's own instances, as upstream's `compileIfNecessary`
compiles a concrete function for its interpreter: once every member is built
(`mono::Blocker::Fragment`), `native::elaborate::fragments` clones them into a
module of the source's traits and clones of the struct instances made so far
(`mojito_dialect::import::fragment_module`), types each call by its instance,
runs upstream's interpreter passes over the clones at `-O0` alone
(`ElaboratorOptions::optimize_interpreter`), and the VM loads them before
`lower-arg-conventions` (`Backend::load_fragment`). `crates/mojito-runtime`
remains the independently versioned native C-ABI runtime, depending on nothing
above. `mojito-dialect` also owns the checked declaration metadata the emitter
carries (`declaration`: `StructDeclaration` and `FunctionDeclaration`) and a
compiled package's declaration records (`package_declarations`), so the
checker, the emitter, and the passes read one encoding of a library
declaration. `mojito-checked`'s `package` holds what only the check and its
importer read of a package: the file, whose units are checked programs, and the
name lookups over the modules a link reached (`PackageScope`). An importer
lends the package's context the emission of its units
(`dialect::package::UnitEmission`), as upstream's `ModuleLoader` sits above
the passes that run over what it loads. `mojito-checked`'s `ast_type` holds
`AstType`, upstream's `ASTType`: a dialect type's handle with the queries the
check asks of a type alone, each of which calls the rule the passes read. What
a type converts to, and which contract a function fulfills, no pass asks, so
`ast_type/conversions.rs` decides both, as upstream's `ExprConversions.cpp`
does over an origin rule of the dialect (`lit::origin`).

Every type in a row of the checker's declaration tables is an `AstType` in the
compile's context, made when the row is. A declaration's parameter list is a `TableParams`, a handle alone: the generator
that declares the list over nothing, as a struct's op holds its own. Every rule
of the check reads its parameters through
`kgen::declared_params::DeclaredParams` (`TableParams::generator`), and so does
`mojito-comptime` those of a package's struct or alias
(`InstalledInterfaces::{struct_parameters, parametric_alias_parameters}`), which
is why it depends on `mojito-dialect`.

The check builds a parameter list in the generator's own arrays as it reads each
parameter, as upstream's `TypeCheckedParamList` does
(`mojito_dialect::kgen::param_list::ParamList`). A later parameter's annotation,
default, and clause read the real ones before it (`Checker::classifying_params`),
and a function's list closes over its signature type (`ParamList::over`). A
parameter is named by its declaration and slot, so a list that moves one moves
every reference to it (`kgen::param::renaming::Renaming`).

Inference solves a declaration's parameters over handles
(`checker/generics/unify.rs`). What it solves for the type parameters is a
`SolvedTypes`, each parameter's handle, which goes into a declared type through
the dialects' `ParameterEvaluator`, as upstream's `getReboundType` puts it.
Values, origins, and `Self` go in through `ParameterReplacer`s of the check's
own (`checker/generics/replace.rs`, `checker/origins/subst.rs`). An access
contract is the dialects' (`lit::signature::AccessContract`), its roots and
accesses the signature's own origins, as upstream's `LIT_OriginAccessSetAttr`
holds them. A view result and an effect name an argument by its position
instead (`origins::argument_slot`): the receiver at `*[0,0]` and regular
argument `i` at `*[0,i+1]`, whether or not the signature gives that argument an
implicit origin. Upstream has no record of either: the callee's types say it.
No phase makes a node of a type, a parameter, a value, or an origin held in
another form.

A resolved call holds its types as handles: the selected method, the parameter
types an argument is bound at, the result, and the error
(`checker::{MethodCallResolution, SelectedMethodCall, BoundCall}`), and the
call's fact records them as they are.

A checked fact holds handles too: a node's type, a call's contract, a bracket
argument (a `PayloadTyArg`), a closure's storage, and a declaration's signature,
in `NodeFacts`, `CheckedTables`, and `DeclarationSites`. What the check hands on
is therefore read in the context it ran in, and nowhere else. The lift of a
body's closures, which rewrites each type naming one, does so on handles
(`checked/rewrite_types.rs`), and a package unit writes its types in the
dialects' own section and reads them into its importer's context
(`Package::unit`). A declaration's parameter list is its generator's handle
(`CheckedSignature::parameters`, `CheckedProgram::generic_parameters_at`), which
the emitter reads as a `ParamList`. So is the list a call's fact holds of its
callee, and a closure's of the parameters its body names. A parameter expression
is the attribute the check compiled (`ast_type::TableParam`), and the emitter
puts it in the op as it is. A lowered declaration holds that handle, with its
clauses and its members' values, beside its types (`FunctionTypes::param_list`,
`StructTypes`, `DeclaredTrait`), and code below the check reads a parameter list
off the declaration's op.

A type expression is built of handles too, as upstream's `emitExprType` gives an
`ASTType` (`checker/{type_resolution, annotations}.rs`). An annotation, a
struct's application, an associated type, a dependent type's resolution, and an
MLIR type each resolve to an `AstType`, built with the dialects' constructors
and in the canonical form the elaborator reads (`lit::application`). A row that
declares one holds it as it is. An argument is bound
as the attribute the application holds, a `PayloadTyArg` (`kgen/argument.rs`),
as upstream's `ParamInf` binds each parameter to a `TypedAttr`. A function
symbol's arguments are the same (`checker/function_symbol.rs`).

Inferring an expression gives a handle, as upstream's emitted value has an
`ASTType`, and takes the type its context expects as one
(`Checker::{infer, infer_with_expected}`). So does the rule of each expression
kind below `infer_impl`, and the type a scope answers for a name
(`Checker::lookup`). Conversions, raise sites, and the argument memo hold those
handles.

What a type conforms to is decided over handles too
(`checker/traits.rs`): by its declaration's row, by a parameter's bounds and
what the scope assumes of it, or by the one rule of its shape that the
elaborator also asks (`mojito_dialect::conformance`).

A compile-time expression compiles to a `ParamKey`, the attribute upstream's
parameter emitter gives (`Checker::{compile_dependent_ct_expr, fold_ct_expr}`),
and each scope, alias, struct member, and generator body holds one, a table's
row and a package's as a `TableParam`. The builder asks the check's declarations
of a query as it builds it (`Checker::get_and_fold`, upstream's `getAndFold`).
The compile-time call of a callable is a key as well
(`Checker::callable_application`), and so are a reflection and an op's
attributes. A closed value is such a key too, a constant one, which keeps the
type it was made with, as upstream's `TypedAttr` does. A module constant, a
default, and an `__mlir_attr` are such keys in the check, which asks for a
constant's class (`ParamKey::{isa, dyn_cast}`) only where its kind decides. A
fact holds the same key.

A `where` clause's solver (`checker/constraints.rs`) and overload ranking
(`checker/overload_support.rs`) ask what a type is of its handle as well, and
`Checker::value_type` gives the handle of an operand's type. So does the check
of compile-time code (`checker/{comptime_validation, comptime_iteration,
builtin_fold, reflection}.rs`, `checker/method_calls/mlir_op.rs`), and the
registration of a declaration (`checker.rs`, `checker/declarations.rs`), which
reads a parameter list from its generator through `DeclaredParams`.

Two overloads are one, and a method witnesses a requirement, when their
signatures' types are the same with each one's parameters its own by position
(`SignatureTypes`, `ast_type/signature.rs`, over the dialects'
`contract_identity`).

## Big Picture

The post-parse pipeline is:

```text
Vec<Stmt>
  -> module link
  -> source validation
  -> comptime elaboration
  -> check: every declaration, then
       their signatures (mojito_emit::declare_signatures)
  -> each body in turn: its check, then its emission
       (mojito_emit::ProgramEmitter): what each statement declares, then its
       slots and statements
  -> kgen.generator ops (mojito-emit), one module to the end
  -> lower-semantic-cf (each `finally` copied, dead code erased)
  -> check-lifetimes (ownership, borrow, and liveness, then drop elaboration)
  -> lower-lit
  -> pre-elaboration pipeline (on the generators)
  -> elaboration to kgen.func ops (native::elaborate)
  -> placement for the VM
  -> post-elaboration pipeline (finish_concrete)
  -> register VM
```

Normal whole-program clients use `compiler::Compiler`, which embodies this
ordering rather than requiring callers to compose stages manually:

```rust
let compiler = Compiler::default();
let program = compiler.compile_path(path)?;
let execution = compiler.execute(&program)?;
```

`CompiledProgram` exposes the check's nonfatal diagnostics (`warnings()`, the
`Warning` list `CheckedProgram` gathers from its facts per statement in source
order, each statement's in emission order; the CLI prints them after a
successful compile) and privately retains the `CheckedProgram`, its
declarations, and its one module, as `check-lifetimes` left it
(`compiler::ProgramModule`, with the `Context` that holds its ops, behind a
`Mutex`, since a `Context` is `Send` and not `Sync`). A compile has one such
context, as upstream's tools make one `MLIRContext`: the driver makes it
before the check (`mojito_dialect::registered_context`), the checker borrows it
mutably (`Checker`'s `ctx`, upstream's `SharedState::getContext`), as building an op
takes `&mut Context`, and the emitter, the
passes, and the elaborator then build and run in it. An imported package's
bodies are still finished in a context of their own (roadmap R3522). A consumer
takes the module and runs passes on it (`CompiledProgram::checked_module`), so
`run` and a native compile neither export nor import the program's own bodies.
A compile's module is read once, as upstream's pass manager runs once over it:
a second read of a `CompiledProgram` is an error, and a caller that needs two
reads compiles twice. A
consumer that inspects the ops takes the module itself:
`Compiler::import_source` returns the one the emitter built, before any pass
and with no ownership checked, and `CompiledProgram::module_at` the module at a
`ModuleStage`: after `check-lifetimes` (`Lifetimes`), as the elaborator reads
it (`Elaborable`), or elaborated and finished for the VM (`Concrete`). The
cases of `tests/emission/` are matched against these.

### The Bundled Library Is An Imported Package

Mojo imports a precompiled package without reading its source again. The
bundled library is imported the same way, as one compiled package per
compiler build (`src/package.rs`):

```text
build (once per compiler build, then cached):
  every std module -> link (recording each module) -> prepare
    -> elaborate (exporting
    the module value constants it folded) -> check (exporting each library
    declaration's rows) -> MIR -> ownership
    -> std package: interface + one record per library declaration
       (its MIR declarations, then the checker rows they do not say)
       + module table (each module's link
       record) + one checked record per lowering unit (its checked
       nodes and site facts; the build refuses a unit that, lowered
       alone, gives any function other than the library's MIR)

import (every compilation that links the bundled library):
  source -> link (each library module from its record)
    -> prepare -> elaborate (the program's own statements, the reached
       modules' declaration records and module constants as context)
    -> check (the reached modules' declaration records attached, each
       declaration's residue decoded on first lookup and joined with its
       MIR declarations; the program's own statements checked)
    -> the program's own declarations, declared before any body, with
       the package's declaration records attached (each decoded on first
       lookup)
    -> kgen.generator ops of the program's own bodies, emitted against
       them into one module, which each step below runs on in place
    -> lower-semantic-cf + check-lifetimes (own functions)
    -> lower-lit + the pre-elaboration pipeline (own functions)
    -> the elaborator (native::elaborate), which, when it first reaches a
       package body, emits the body's unit from the checked
       arena, inserts its drops, runs lower-lit, and runs the
       pipeline then, before importing it as a kgen.generator
    -> the rest of the post-elaboration pipeline over the kgen.func ops
       (finish_concrete) -> VM
```

- **The package file** (`checked_package::{write_package, read_package}`,
  `crates/mojito-checked/src/package/file.rs`) is a header followed by
  bytecode records, as upstream's package is bytecode throughout. The
  header holds the package's identity (package, compiler build identity,
  library root) and the byte range of the
  declaration directory
  (`dialect::package_declarations::DeclarationDirectory`). That directory holds every name once, in one string section, and places each
  library module once, by dotted name, with its link record, one record
  per library declaration, and one row per function, which names it once
  and holds its parameter count and the range of the unit it lowers
  from, as an MLIR function op names its symbol once and holds its
  region. The importer maps the
  file (`PackageBytes`), decodes its header, and reads the
  directory in place, looking a name up by binary search over the mapped
  rows; declarations and units decode from their own ranges on demand:
  Hello World, whose `print` reaches the library's `Writable` and `SIMD`
  code, decodes 76 declaration records and 113 bodies and lowers 110 units
  (the `package_*` counters of `run --timings`).
- **The type section** (`dialect::bytecode`) holds every type and
  attribute the package's records hold, once, as MLIR
  bytecode's attribute and type section does. Each dialect lists the fields
  of its own (`kgen::bytecode` and its siblings), as upstream's
  `BytecodeDialectInterface`s do, and an entry names its children by the
  indices of earlier entries. A declaration's record holds what the op of
  each struct, trait, and function it declares holds
  (`dialect::package_declarations::DeclarationForms`), between its lowered
  part and its checker residue. `kgen::module::load_package` attaches the
  section to a context (`bytecode::Section::attach`) and makes the package's
  ops from those forms, decoding no declaration. What an entry was read as
  is a node of one context, so each context has a table of its own: the
  compile's, attached before its first lookup, and the package's, which its
  bodies are finished in. The forms are also what a phase reads a package
  declaration's types from (`PackageDeclarations::{forms_at, function_types}`,
  through `Declarations::function_types`), as nodes of the context it runs in,
  as upstream's importer reads them off the op.
- **A unit's record** (`checked_unit::CheckedUnit`) is a package body as
  the check left it, as upstream's package holds each body's IR as its
  parser wrote it and its checks validated it, structured control flow
  included. A lowering unit (`CheckedProgram::lowering_units`) is a module
  `def`, one struct method (with its struct's name and the symbol it
  lowers to), an inherited default's wrapper, a struct's synthesized
  fieldwise constructor (`ProgramDeclarations::synthesizes_fieldwise_constructor`:
  an `@fieldwise_init` struct declaring no `__init__`),
  destructor, copy constructor, or move constructor
  (`ProgramDeclarations::{synthesizes_destructor, synthesizes_copy_constructor,
  synthesizes_move_constructor}`: a struct declaring no `__deinit__`,
  `__copyinit__`, or `__moveinit__` whose `IsTriviallyDeinitable`,
  `IsTriviallyCopyable`, or `IsTriviallyMovable` conformance is possible
  but not unconditional), a trait default, or a
  module constant's lifted applications; its record holds its checked
  tables (`CheckedProgram::units`, which copies each unit's nodes out of
  the whole program's checked tables, as upstream's unit is an op of its
  module, never re-emitted from its source: `CheckedTables::extract`
  renumbers the subtree under the unit's statement node in the order the
  check's nodes are built, through `CheckedOp::map_operands` and
  `CheckedStmtOp::map_operands`, a struct member's unit holding its
  struct as a shell naming the member alone): its expression and
  statement nodes, each carrying its own op, type, and attributes as
  upstream's ops do and encoding only the attributes it has, behind an
  encoding mask, as an MLIR bytecode op does, beside the facts of the unit's
  own declaration sites. A member's struct's parameter list is not in its
  record: the importer gives it from the struct's declaration record. The
  encoding numbers each occurrence densely within the unit and the
  decoding draws a fresh identity per number, keeping each derivation
  (`token::{encoding_occurrences, decoding_occurrences}`). A package body
  enters the pipeline at the emitter: the importer installs the unit's tables as
  its checked program (`CheckedUnit::program`, `CheckedProgram::installed`,
  over the package's own overload sets and constants, rebuilding no
  arena and no syntax: the installed program holds the unit's nodes alone,
  which the emitter walks), emits it into the package's context
  (`emission::emit_package_unit`), and then inserts drops, as
  upstream's importer lowers its semantic control flow and runs its
  lifetime pass on a body it materializes.
- **A declaration's record** (`dialect::package_declarations`) holds the
  declaration once, as upstream's package holds it in one op every phase of its importer reads.
  Its lowered part (`LoweredDeclaration`) is every struct and function
  declaration it lowers to (its own, its methods, the functions nested in or
  lifted from it); it holds no path-stamped
  syntax and decodes once per process, for the emitter, the elaborator, and the
  check alike. The checker residue follows: the declaration's rows of the
  checker's tables, less what the lowered part says, whose origins and types are
  nodes of the context reading them. The package build's check
  exports the rows (`checker::InterfaceExport`); once the library is lowered,
  `InterfaceExport::records` places every declaration in the record
  of the declaration its name belongs to (`DeclaringModules::declaration_of`,
  lifted names through `symbol::lifted_owner`) — a function's inflated type,
  which its signature alone determines, is its own record under no module
  (`package::SYNTHESIZED_MODULE`), found by name and reached by no link — and
  strips from each struct row its parameters, fields, destructors, and
  explicit-destroy message (the row keeps its fieldwise bit, the check's
  own until R218 makes the synthesized initializer an overload, since no
  lowered fact restates it), from each method its signature apart from what the
  emitter does not carry, and from a `def`'s type the same, after comparing
  each with its declaration, a type by its handle: a difference refuses the
  package, so no two copies diverge. A compilation's check decodes a residue and
  joins it with the lowered part and the forms (`DeclarationInterface::join`). A
  residue refers to each type of its rows by its entry in the type section, so
  the build encodes the residues inside `bytecode::encoding`, and an importer
  decodes one inside `bytecode::decoding`, into the compile's one context, which
  every lookup of its `InstalledInterfaces` passes, and which `join` reads the
  forms in.
- **The declarations** are attached, never copied
  (`mojito_dialect::declarations::link_declarations`): the importer's
  `Declarations` holds
  its own declarations and an `ImportedDeclarations`, the shared
  `PackageDeclarations` (the declaration records' lowered parts), to
  which the importer adds nothing. `Declarations::{function, structure,
  trait_declaration}` answer from the
  program's own declarations first, then the package's, so every phase
  looks a declaration up by name; only a consumer of the whole program
  (through `Declarations::materialized`) decodes them
  all. The verifier checks the program's own declarations; the package's
  were verified when it was written.
- **A module record** (`module::package::PackageModule`) is what linking
  the module from source produced, as upstream's `createBinaryPackageState`
  reads a package's module tree: the modules its link asked to load, in
  order, and its export and namespace tables. It holds no declaration:
  an importer reads every library declaration resolved, from its
  declaration record. It is bytecode (`postcard` over
  its serde form), under the module's row in the declaration directory's
  module table, which holds its dotted name and its canonical and stamped
  source paths (`PackageModules` is built from the table), and decoded
  when a link reaches the module. The importer's link
  (`module::link_*_with_package`) replays a record in place of reading,
  parsing, and resolving the module, finding each recorded load by name,
  and adds none of the module's declarations to the program. The
  link reports the table position of each module it read from a record
  (`LinkedProgram::packaged`), whose interfaces the compilation then
  installs by position. An import
  resolves against the package's module table at the library root's
  position in the search order (`Linker::find_at_root`), as upstream's
  importer finds a module in a package: no library file is probed,
  canonicalized, or read.
- **Every program imports the package.** The driver links once, against
  the package (`Compiler::compile_linking`); a program that cannot link
  against it is an error, never a compile of the library's source, as
  upstream's importer always reads `std.mojoc`.
- **A declaration's checker rows** (`checker::interface::DeclarationInterface`)
  are what the build's check resolved for one library declaration, as
  upstream's importer takes a package declaration `loadedFromBytecode`: its
  rows of the checker's tables, by linked name — a struct's or trait's checked
  signature (`StructInfo`, `TraitInfo`, a method's parametric origin writes
  included), an alias or module
  constant, its module-scope binding's type and callable origin facts, and the
  applicable functions and declared results a compile-time call reads. A table
  key belongs to the declaration it names, an overload's signature-qualified
  key or a member's `Owner.member` included. A module constant is held once, as
  its declaration's check rows, as upstream's package holds it as its
  declaration. A module alias, generic or not, travels only as the check's
  `Aliases` row, as upstream holds an alias only as its declaration: an
  importer's check reads it there, and the elaborator's prepare-time folds read
  a type alias's type through `InstalledInterfaces::type_alias`. A
  declaration's residue holds the module-scope compile-time facts its names
  bind (a bound dtype, a lifted constant's application, a kept compile-time
  value). Its lowered part holds its integer constant's one exact value
  (`package::LoweredDeclaration::constant`), and its type alias's spelling
  (`LoweredDeclaration::type_alias`), which the residue's integer row is joined
  back from, as upstream holds a constant once in its declaration's op; the
  build refuses a library whose check and lowering fold a constant to other
  values (`InterfaceExport::checked_constants`,
  `DeclarationInterface::project`). In every compilation the check folds each
  module integer constant once, first, before any declaration's symbol is
  spelled (`Checker::fold_module_constant`), and every reader of a folded
  constant — the checker and the emitter's lowering — reads them
  (`checked::package::ProgramConstants`, `CheckedProgram::constants`). Every
  symbol is spelled from a checked type (`symbol::TypeKey::of`), so a
  parameter annotated by an alias spells as the type it names; the overload
  scan folds nothing. It holds no overload set: as upstream's package holds
  none, an importer's name's overload set is the reached declarations a lookup
  finds under it, the plain name and its `$ov$` run of the by-name function
  table (`PackageScope`'s `OverloadLookup`). A `Trait.method` name's set is its
  trait declaration's requirements, every one, defaulted or not, as upstream's
  trait declares each (`TraitDeclaration::requirements`); a defaulted
  requirement's member function is its body, not another declaration of the
  name. The build refuses a library whose lowered declarations — functions,
  structs, and traits — imply other sets than its check scanned
  (`dialect::declaration::declared_overloads`). No module has a checker record
  of its own. The build's check exports the rows once the whole library is
  checked (`Checker::export_interfaces`); the declaration directory lists each
  module by path, and each declaration's record with every table key it holds
  and, for a struct, every method it declares. A residue holds no binding
  owner, span-keyed fact, syntax identity, or parameter hole, and encoding a
  table that holds one fails the build; a development build then compiles the
  library from source, after one warning. It is bytecode (`postcard`); a
  default argument or a conformance condition in it stays AST, stamped on
  decoding with the path the importer reached the module by
  (`ast::decoding_from`).
- **A declaration resolves on first lookup**, as upstream's importer resolves a
  package declaration from bytecode (`lookupAndResolveMangledDecl`,
  `resolveDeclFromBytecode`). The process indexes the declaration directory
  once (`checker::DeclarationInterfaces`); each compilation marks the modules
  its link reached and decodes no record
  (`checker::InstalledInterfaces::reaching`). The rows of a decoded record are
  nodes of the compile's context, which no table holds, since the checker's
  borrow of it is mutable: each lookup that may decode takes it as an argument.
  The checker's declaration-keyed
  tables (`checker::DeclarationTable`, `DeclarationSet`) hold the program's own
  entries over that handle: a lookup the own entries miss finds its key's
  declaration in the directory and decodes that residue the first time, once
  per compilation; a key list or a name-set membership
  answers from the directory alone. A module-scope compile-time fact
  the checker's own scopes miss is the installed declaration's of that name
  (`Checker::installed_comptime_parameter` and its siblings), below the module
  scope. A package module binding resolves below the module scope, with an
  owner from a block the check reserves for every reached binding, numbered as
  the modules were reached and then by name (`Checker::installed_binding`).
  Only a whole- table walk decodes every record of its table, and the check
  makes none on the importer path. A record that does not decode is a lookup
  miss and fails the compilation that reached it, never another: its verdict
  lives in the record's own cell, decoded once per process
  (`PackageDeclarations::decode`), and each compilation's view of the package
  notes the failed records its lookups reach (`ReachedFailures`). The check's
  view (`Installed`, its `PackageScope`, and the effect lookups) is refused
  after the check (`InstalledInterfaces::failures`); the emitter's
  (`ImportedDeclarations`) is a program verifier finding (the ops' verifiers),
  and the elaborator's reach through it is `MonoErrorKind::Decode`, which
  outranks the miss's own symptom. A package body's materialization has a view
  of its own: its unit's emission, its finish, and its verify each note what
  they reach, into that body's verdict (`PackageBodies::reached`, led into
  `PackageBodies::findings`), and the elaborator refuses a body whose verdict
  names one as `MonoErrorKind::Decode`, naming the body.
- **Above the waist no package body or declaration is prepared, elaborated, or
  checked again.** The driver partitions the link into the package's traits,
  borrowed, and the program's own statements (`Compiler::compile_importing`).
  The check-only `Compiler::check_source` runs the same front half
  (`Compiler::check_importing`) and stops before emission, as upstream checks a
  module against an imported package. `comptime::prepare_importing` rewrites
  the own statements alone, reading the package's traits, which a conformer
  inherits defaults from, and its SIMD, `!kgen.type`, and `!kgen.string`
  aliases as its build's check resolved them
  (`InstalledInterfaces::type_alias`). `comptime::elaborate_prepared`
  elaborates them alone, reading no package declaration, as upstream's emitters
  read a package declaration resolved, never its syntax. The check is given the
  program's own statements alone: it attaches the declaration records of the
  modules the link reached to its `Checker` (`Checker::attach_interfaces`),
  copying nothing in, then scans and checks the own statements over them. The checked arena and lowering therefore see
  the program's own statements alone.
- **Declaration** (`mojito_emit::declare_signatures`, `declare.rs`) declares
  the program's structs and frames before any body, as upstream's emitter
  declares each symbol first, and links the package's declarations
  (`declarations::link_declarations`). **Lowering** (`ProgramEmitter`) takes
  the bodies one at a time, each where its check ends, declares what each
  nests, lowers its checked statements against both, reads the checker's
  overload sets (`CheckedBody::overloads`: a shared `package::ProgramOverloads`, which
  asks the program's own sets and then the reached package declaration owning
  the name, `package::PackageScope`), and closes and verifies the program's own
  functions. The check states conformance facts for the program's own structs
  and traits alone (`Checker::state_struct_conformances`), and answers no struct for a
  trait ahead of use: a package struct's conformance to any trait an importer's
  clause asks is decided by the elaborator from the struct's declared
  conformances and the trait declarations' parents, as upstream decides a
  conformance when a clause asks it. Each struct's facts are stated once every
  declaration has registered and before any body is checked
  (`declarations.conformances`, `Checker::settle_conformances`), as upstream
  emits a struct's conformance tables ahead of its methods' bodies, so a body's
  facts are whole when its check ends. A conformance whose requirements nothing
  meets is reported after every body's errors, as at the pin.
- **The elaborator** (`native::elaborate::elaborate`, given the package's
  bodies) reads a callee
  the program does not define from the package. The body is lowered from
  its unit, drop-elaborated, and verified when first reached. Upstream's
  precompiled package likewise holds each body as checked, before its
  semantic control flow is lowered and its lifetime pass inserts
  destructors (the checks run at package build time but keep no rewrite),
  and its importer runs those passes on each body it materializes
  (`docs/notes/upstream-package-contents.md`).
- **Identity.** A package names each library file relative to the
  library's root (`std/collections/list.mojo`), as upstream's names
  `Mojo/stdlib/std/…`, and its declarations by linked name; the importer
  joins its own root back on when it reads the module table and decodes a
  unit (`package_declarations::LibraryRoot`), and the build refuses a package
  whose bytes name the root it was built under, so a package reads the
  same wherever it is installed. The build id (`MOJITO_BUILD_ID`, a digest
  of the compiler's sources and the bundled library's source, stamped by
  the root `build.rs`) alone keys it, so the importer reads no library
  source to find its package, as upstream's imports its installed
  `std.mojoc`. An installed compiler (`module::installed_prefix`) reads
  `<prefix>/lib/mojito/std.mojoc`, which `mojito precompile` writes and
  `scripts/package-pliron` ships, and refuses to compile when it is
  missing or another build's, as upstream's does; a development build
  writes its package to `target/mojito-cache` the first time it needs it,
  as upstream's build system builds `std.mojoc`. Editing the library takes a compiler rebuild,
  which every `cargo` command does, as an upstream toolchain keeps its
  package until the library is rebuilt. An installed bundle ships the
  package and no library source, as upstream's ships no `std` source:
  `module::installed_prefix` finds the bundle by its `share/mojito/`
  directory, and its library root names where the package's files are,
  not a directory that exists. `MOJITO_STD_PACKAGE=0` and
  `Compiler::with_std_package(false)` compile the library from source in a
  development build only; an installed compiler refuses them, and refuses
  to `precompile`.
- **Divergences.** Upstream's package holds each body as typed `lit` ops;
  Mojito's holds the body's syntax beside one record of the check's facts
  per occurrence, its checked handoff's own shape, and those facts still
  name the package check's binding owners (`docs/roadmap.md`,
  `mojo-shape` track: R616, R611). A module record holds no
  declaration: an importer reads every library declaration, trait
  defaults included, from its declaration record. A declaration's overload
  facts restate what its lowered functions imply (`pmir` track).

`native::elaborate` is the one elaborator below the waist, with `native::mono`
the specializer it shares (instance identity, parameter substitution, and
selection, never a body). The specializer is built over the generator module
and the program's declarations and holds no body. What it asks of a callee
before the elaborator clones it is the generator's header
(`dialect::header::GeneratorHeader`): the parameters and arguments
`remove-unused-params` removed, and its run-time parameter count. A method's
receiver is the first input of its declared type: the type its `self` spells, or
`Self`. Upstream reads the same off a generator's op, whose
region its bytecode reader loads only once the generator is materialized, so a
lookup alone materializes no package body as a generator here either. A direct
call of a generator that removed arguments names a clone without them, made on
the ops (`GeneratorModule::without_removed_arguments`). `Compiler` runs it from
the program's entry roots for each consumer, in that consumer's context: `run`
elaborates each generator placed for the VM, and a native compile places it for
the lowering. A body the elaborator refuses is `CompilerError::Elaborate`;
there is no other execution path. The compiler refuses a program whose own
bodies carry verifier findings (`CompilerError::Verify`), for every backend,
and the elaborator refuses a package body it materializes whose finish or
verify left findings (`PackageBodies::findings`, `MonoErrorKind::Verify`). The
verdict is the body's own, so a body no compilation reaches fails none, as
upstream's importer fails only the compilation that materializes a bad body. A
package declaration that does not decode is judged the same way: the elaborator
refuses one its lookups reached (`MonoErrorKind::Decode`), or one a package
body it materializes reached while it was lowered or finished
(`PackageBodies::reached`), and only an artifact, which materializes every
package declaration (`dialect::link::link_package`), reports every record that
does not decode.

The entry roots are defined once, by `kgen::module::entry_roots`: `main` and
the module initializer `__toplevel__`, each when the program defines it.
Source execution, artifact execution, and a native executable all elaborate
from them. A caller that wants another root (a scalar entry under test)
exports it (`Compiler::with_exports`): `kgen::module::elaboration_roots` adds
each exported function that declares no parameter, as upstream's
`ElaborateGenerators` starts from every exported generator with no input
parameter. A module with no root elaborates every generator declaring none,
which only `opt` meets.

The elaborator's instances are lowered, their generators having been through
`lower-lit`, so every pass after the elaborator reads lowered bodies, as
upstream's passes after `LowerLIT` do, and so do the symbol passes after them.
The lowered passes compare types as `LowerLIT` makes them
(`kgen::param::order::same_lowered`), so `lower-lit` bitcasts no address between
two types that differ only in origins or in reading a `!lit.ref.pack` as its
pointers, and the use census reads a `mojito.pointer_convert` as an address
cast, as `LowerLIT` makes a reference cast its operand. `Compiler::execute`
runs the elaborator's finished `kgen.func` ops through `Backend::run_module`,
the VM's one executable entry: the VM interprets a finished concrete program
and nothing else, which holds no variable slot and no place, each parameter an
entry register and every memory access a `pop.stack_allocation`, a GEP, a
`pop.load`, or a `pop.store`, as upstream's IR after `LowerLIT`; an
initializer's `out self` is its result, as upstream's `out` argument is: its
declaration takes no receiver and returns the struct, by value when the struct
declares `RegisterPassable` and the initializer does not raise, and otherwise
through a trailing `byref_result` slot (`FunctionDeclaration::byref_result`,
`kgen::decl::passes_byref_result`), its body binding `self` after its arguments; a
direct call of an initializer that keeps its result in memory passes the
address of a caller-allocated result slot as that last input
(`passes_result_slot`), and loads the value after it (`pass_result_slots`,
which `lower-memory`, the passes that call copies and moves, and the
elaborator's emission run, the last promoting a slot back where an instance
returns the value, as `LowerArgConventions` rewrites a call site), so the VM,
Pliron, and the inliner bind the callee's `out self` to the caller's storage;
and a parametric op or constant reaching it is a compiler invariant error,
since the elaborator closes each before a program runs and
`ensure-no-parameters` refuses a survivor. Compile-time evaluation runs the
elaborator's own instances of a fragment (`Backend::load_fragment`,
`VmBackend::evaluate`), loaded before `lower-arg-conventions`, so a fragment's
call passes a by-value parameter as the program's calls do. `sroa` and
`mem-2-reg` run on a lowered body, as ports of upstream's `SROA.cpp` and
`Mem2Reg.cpp` over the allocations. `inline-parametric` and `automatic-inline`
splice a callee with `transforms/inlining_utils.rs`, which binds each entry
argument as `parameter_bindings_of` passes its parameter and splices a resolved
method call and a checked subscript read or store as the direct call it is, the
receiver operand 0, never a `kgen.call_indirect`, as upstream's call graph
holds `kgen.call` edges alone, and `lower-arg-conventions` loads a body's
register-passable operands with `pop.load`. The concrete pipelines run these
passes, and so does the elaborator's input: `lower-lit` lowers memory, as
upstream's `LowerLIT` does, at both seams, on the dialects (upstream's
`buildLowerLITPipeline`). At the program seam it runs on the emitter's own
module, whose drops `check-lifetimes` elaborated as the program compiled
(`pre_elaboration::lower_lit_module`, in
`CompiledProgram::lit_lowered_module`), and the pre-elaboration pipeline then
runs on the same module. The package seam elaborates the drops of the emitter's
generator, in a module of its own, and lowers it
(`pre_elaboration::lower_lit_pipeline`) the first time a cycle walk or a finish
reads the body. `lower_artifact_module` lowers a module artifact in place,
whose bodies come with their drops elaborated. The slot forms of `sroa`,
`mem-2-reg`, `stack-reuse`, the inliner's binding, and `imm-arguments` are
gone: no body reaches a pass after `lower-lit` in slot form, and a body the
lowering could not lower whole would keep its slots, untouched by those passes,
until the concrete pipelines lower each instance. `lower-arg-conventions`
rebinds an instance's entry registers its concrete types pass differently, as
upstream's `LowerArgConventions` does in `lowerFuncOp` (`entry_rebinding`), and
what the elaborator adds to an instance of a lowered body is lowered ops, as
upstream's elaborator only ever sees lowered memory: a value it spills to pass
by address lies in a `pop.stack_allocation` of its own, stored and converted to
the reference the call passes, and a reference it reads is a `pop.load`. So
that instance is lowered, and the elaborator fails one that keeps a slot. A
body's `remove-unused-params` removals survive the lowering, since they name
parameters, which its entry registers bind in order. So a lowered generator's
reduced view (`GeneratorModule::without_removed_arguments`) erases each removed
parameter's dead spill, and a lowered caller's view without its callees'
removed arguments erases the allocations only their dropped operands read, as
`mem-2-reg` erases an allocation only stored to. The parameter-use walk reads a
memory op `lower-lit` writes (an allocation, a GEP, a load, a store, a
reference cast, a view `pop.pointer_bitcast`) by its layout alone, as it reads
the slot op it replaces. The corpus binary's `artifact` group compares the
production run with the serialized artifact's run per fixture.

`CompiledProgram::emit_mir` serializes the module the elaborator reads,
the package linked into it with the bodies its elaboration looked up
(`dialect::link::link_package`), in text (`dialect::artifact::write_artifact`,
`docs/artifact-format.md`); elaborating the artifact from its
entry roots looks up no other package body. What elaborates to find those
bodies is a copy of the module in the same context
(`dialect::import::copy_module`). Production
backends therefore never re-lower checked syntax. `CompilerError` identifies
the failing stage. Individual stage functions remain public seams for phase
tests and diagnostic tools; every executing test goes through `Compiler`
(a generic body forwarding its own `H`
into `hash[H](x)` binds the declaration default there, while `Compiler` binds
the caller's).

The design is an hourglass:

```text
parsed AST
   |
   v
module linker
   |
   v
source validation (every comptime arm, parameters symbolic)
   |
   v
comptime elaborator
   |
   v
semantic checker
   |
   v
MIR  <---- stable pre-elaboration waist
   |
   v
analysis + drop elaboration
   |
   v
kgen.generator ops (mojito-dialect)
   |
   v
elaborator (native::elaborate): kgen.func ops  <---- concrete handoff
   |
   v
register VM / native backend
```

The emitted `kgen.generator` ops are the pre-elaboration waist. Earlier phases preserve source
structure, perform declaration-time rewrites, and protect later phases from
unsupported syntax. Later phases consume the verified ops rather than
rediscover language semantics from the AST; the elaborator's verified `kgen.func` ops are what the VM and the
native lowering run.

## Design Goals

The architecture prioritizes:

- correct subset semantics over raw speed
- explicit control flow before ownership analysis
- explicit places before borrowing and partial moves
- deterministic ASAP destruction
- clean rejection of unsupported constructs
- a small compiler that is still recognizable as a systems-language
  implementation

mojito does not today reproduce Mojo's production architecture, and that
is now regarded as a mistake that must be corrected (`docs/pliron-future.md`).
Resembling Mojo's own implementation as closely as a small compiler can is a
goal, pursued in stages over a long horizon
(`docs/parametric-mir-plan.md` stages the pipeline order); the arrangements
described in this document are where the code stands, not an argument that
the distance from Mojo is right. Whether MLIR — or any backend IR — becomes the compiler's
internal layer is one of those staged questions
(`docs/pliron-backend-pivot-plan.md`, the roadmap's `waist` track), no longer
a standing exclusion.

What the current pass does not attempt is scope, not architecture: it targets
single-threaded CPU language semantics and leaves out parallelism, distributed
execution, Python interoperability, legacy `fn`/`owned` and other removed
source spellings beyond clear rejection diagnostics, and escaping closures with
the removed `escaping` effect — closure parity targets Mojo's current
non-escaping capture-list model. Two of those lines are drawn differently.
Concurrency in its most primitive form is expected: not tasks or parallel
execution, but the smallest primitives the language needs, on no schedule yet.
GPU is a stretch goal: we intend to reach it, but it is not on the immediate
horizon. Distributed execution and Python interoperability are the ones we do
not intend to pursue. The register VM is the executable specification. The
dialects' module in text is the serialized boundary
([`artifact-format.md`](artifact-format.md)); the prioritized native backends
are the Rust-native, MLIR-inspired
[Pliron](https://github.com/pliron-org/pliron) (its LLVM dialect emits LLVM IR;
`docs/roadmap.md` contains the staged adoption and fallback plan) and
Cranelift, with a C or C++ source backend as a possible addition.

Native-backend work is isolated from the default build as an invariant: the
default `mojito` build and `scripts/check` resolve `pliron`, Rust-only and
required for the dialects the VM runs, but no LLVM dependency
(`tests/backend_isolation_test.rs` guards the default feature graph). The supported backend lives in the workspace crate `crates/mojito-pliron/` behind the
optional `backend-pliron` feature — a compile path
(`mojito compile --backend pliron`, plus `run --backend pliron` for the
advertised subset) consuming the elaborator's `kgen.func` ops,
with its own gate (`scripts/check-pliron`, which also chains the Stage 0
spike gate) and a separate memory-heavy corpus lane
(`scripts/check-pliron-heavy`, `tests/heavy/`). Production execution stays on the register VM. The current pin
and promotion rationale live in `docs/notes/pliron-promotion.md`; the per-stage designs and recorded
VM/native divergence policies in `docs/notes/pliron-stage1.md` through
`docs/notes/pliron-stage4.md`.

The backend-independent half of that work has one owner: the un-gated `native`
surface (`crates/mojito-native-core/` for target/runtime-ABI below the dialects
and `mojito_dialect::layout` for the layout, re-exported with monomorphization
and mangling by `crates/mojito-native/`) holds the checked build configuration (target triple
with a pinned data-layout string, CPU features, optimization level, output
kind), the layout engine, the injective symbol mangler, and the runtime ABI
contract table, and the workspace crate `crates/mojito-runtime` implements the
versioned `mjrt_*` C ABI every produced executable links (never depending on
the `mojito` crate; the VM implements the same layouts). The normative contract
— scalar semantics, layouts, calling convention, reserved symbol namespaces,
per-symbol runtime rules, and the mechanical Rust/LLVM agreement checks — is
[`docs/native-abi.md`](native-abi.md); any later backend (Cranelift included)
consumes the same module and runtime.

Native backend support and its required gates are Linux-only, currently for the
single target defined in `docs/native-abi.md`. Supporting additional hosts or
targets requires a separate, explicitly resourced decision; it is not a Pliron
promotion condition.

### Native Backend Contract

The native architecture sits below the elaborator's `kgen.func` ops:

```text
source -> Compiler -> ownership-verified, post-drop verified MIR
                            |                 |
                            |                 +-> artifact: its generators' module, as text
                            v
              kgen.generator ops (mojito-dialect)
                            |
            elaboration (native::elaborate): kgen.func ops
                            |
         post-elaboration passes (finish_concrete), verified
                            |                 |
                            |                 +-> VM (Backend::run_module)
                            v
              kgen_to_llvm (LowerToLLVMPipeline)
                            |
                    Pliron LLVM dialect
                            |
            LLVM IR / bitcode / object / executable
                            |
                    versioned runtime ABI
```

Pliron is a required IR framework: `pliron` and the dialects are in the default
build, and the elaborator's `kgen.func` ops are the concrete handoff the VM and
the native lowering consume. The emitted `kgen.generator` ops remain the
pre-elaboration waist. The serialized artifact is the dialects' module of the
program's `kgen.generator`s (`docs/artifact-format.md`), which `exec` reads
back across that waist and elaborates as `run` does. Moving the waist further
is staged (`docs/pliron-future.md`, `docs/pliron-backend-pivot-plan.md`, the
roadmap's `waist` track). A backend consumes the elaborated program; it does
not import AST, checker, ownership, or call-binding policy. The native
interface accepts an emitted program, which it elaborates, a target
description, and an output kind, and returns textual IR, bitcode, an object, or
an executable plus structured diagnostics; `run --backend pliron` executes only
the advertised subset natively and rejects everything else with a contextual
diagnostic — never a silent VM fallback. Origin and ownership facts erase after
validation, while explicit drop ops remain executable behavior. Errors and
`try` lower as tagged outcomes and explicit CFG edges, each `finally` already
copied before the exits crossing it by the emitter; platform unwinding stays
out until it has its own semantic, ABI, and portability specification.

Region ops lower as upstream's `LowerControlFlow` lowers `hlcf` and `lit.try`
(`kgen_to_llvm/lower_control_flow.rs`). Each region's single block becomes an
LLVM block: `if` enters its regions with a conditional branch, `loop` and
`match` with a plain one, and each region terminator becomes a branch carrying
its values to the block it enters. A scalar value is a block argument; an
aggregate is copied into the entered block's staging storage and out into
storage of the block's own, so a `continue` permuting a loop's arguments stays
a parallel copy. A `break`, `continue`, `match.next`, or `match.complete`
resolves to the innermost region op it names (`region_exit`,
`RegionFrame::names`), a `try` part's exit too, and a raise to the landing
block of the handler it indexes of the `try` its label names, or to the
function's propagate block. A `try`'s exit, landing blocks (one per handler),
and `else` each take its values as an `if`'s exit does: a labeled raise carries
its handler's arguments, the body's `lit.try_yield` the `else`'s (the results
without one), and the handlers' and `else`'s the results; a landing block binds
them before it binds the staged error. `hlcf.unreachable` is
`llvm.unreachable`. The concrete program reaches the lowering structured, every
region one block, as the ops' verifiers require. Every owned register is
destroyed (`RegisterEnds`): drop elaboration places a `mojito.drop_reg` at each
owned register's death, and the operand that takes it ends it otherwise, so
Pliron keeps no register bookkeeping of its own and releases no register
temporary. A register whose type's `IsTriviallyDeinitable` row holds at its
arguments (`TypeDeclInfo::drop_runs_no_code`) owns nothing, as upstream's
`CheckLifetimes` binds a struct's `__unsafe_is_trivially_deinitable` witness to
the instance and calls no destructor where it is `True`. A `raise` of an owned
`String` register consumes it, so its buffer becomes the error's message (a
`String` error slot holds the `MjError` the raise converts it to, `held_error`
in `kgen_to_llvm/lower_kgen_to_llvm.rs`).

Variant storage lowering (the `__VariantStorage` primitive behind the
self-hosted `std.utils.Variant`) uses the shared native tag/payload layout and
dispatches destruction from the runtime tag. `Variant.unwrap` and
`Variant.replace` test the tag in their library bodies and abort, as upstream's
do, and `Variant.set` is upstream's `self = Self(value^)`, so the emitter's
only owning storage op is the unchecked `mojito.variant_take`. Multi-lane SIMD
is stored as a contiguous lane-aligned scalar aggregate and computed as LLVM
fixed vectors in SSA between loads and stores; the vector representation is
backend-private, and the VM's lane semantics remain the contract. User
`__moveinit__` and `__deinit__` bodies remain ordinary compiled the emitter
calls, with a `deinit self` callee whose elaborated drops destroy its
receiver's fields.

Optimization policy lives in one profile-to-pipeline table
(`crates/mojito-pliron/src/pipeline.rs`): every profile runs the same pliron
cleanup stage between whole-module verifications, and only `release` adds the
pinned external LLVM pipeline. External tools are resolved and version-checked
up front as a reportable toolchain object; the runtime archive validates by
provenance, digest, and its embedded ABI version before linking. Emission is
deterministic and failure-atomic: clean builds are byte-reproducible at both
profiles, emitted objects carry a validating link manifest consumed by the CLI
`link` verb, and executables default to DWARF line-level debug information
attached below the conversion boundary. The policy record is
`docs/notes/pliron-stage6.md`.

Dialect policy: lower directly to Pliron's LLVM dialect, and introduce a narrow
`mojito` Pliron dialect only for demonstrated needs such as runtime calls,
checked traps, explicit error propagation, target-independent aggregate
constants, or lifecycle normalization. Do not add an op set beside the
dialects. The `hlcf`/`kgen`/`lit`/`pop` dialects of `crates/mojito-dialect` are
that bridge: the emitter builds its bodies in them as `kgen.generator` ops
keeping their slots, which `check-lifetimes`, `lower-lit`, the pre-elaboration
pipeline, and the elaborator run on in one module, and the elaborator's
`kgen.func` ops are the concrete program the VM runs and the native lowering
lowers ([`docs/notes/hlcf-dialect.md`](notes/hlcf-dialect.md)). That policy
governs the backend as it exists. The stages of
`docs/pliron-backend-pivot-plan.md`, which make the same dialects the waist,
would supersede it, and only a landed stage does so. Every custom operation
needs textual syntax, a verifier, negative coverage, and a total conversion
rule; LLVM emission rejects any residual illegal operation. Missing Pliron
facilities are upstreamed as narrowly scoped patches rather than accumulating
an untracked local fork.

The front end's parameter-expression layer (`mojito_dialect::kgen::param`,
Stage 2 *Parameter Expressions*) is the dialects' own uniqued typed attributes:
the check builds, compares, and folds the nodes the ops hold, so nothing
converts one between the check and the emitter.

Every backend stage is tested through four complementary layers:

1. IR unit tests for each lowering, verifier, rewrite, conversion, ABI type,
   and unsupported diagnostic.
2. Canonical Pliron/LLVM snapshots with UTF-8, LF, and one trailing newline.
3. VM/native differential tests comparing stdout bytes, bindings or result,
   error category, and ordered lifecycle events at `O0` and optimized levels.
4. Artifact tests proving `.mir -> VM` and `.mir -> native` consume the same
   serialized program.

Track compile time, peak memory, IR size at each boundary, object size,
execution time, and supported/excluded op counts (the generated
`conformance/pliron-parity.tsv` and `conformance/pliron-capability.tsv`
manifests). Every stage is removable by disabling its optional feature and
backend modules without changing the ops, the VM, or source semantics. The
default response to a correctness failure is to disable the offending
optimization or native path until parity is restored. Upstream or distribution
risk can justify the Cranelift alternate recorded in `docs/roadmap.md`, never
erosion of the contracts of the ops and the VM.

### Source Module Boundaries

Large phases keep orchestration in their root module and delegate reusable
policy or data-model responsibilities to focused children:

- `call.rs` is the phase-neutral function-call contract: it normalizes parser
  marker indexes and matches positional, keyword, default, `*args`, and `var
  **kwargs` collector inputs to parameter slots. The checker adapts its
  structural errors and matched slots to types, and the emitter's
  `filled_defaults` uses it to write each call positionally. Below lowering a
  call passes one operand per slot of its callee's `CallLayout` (the regular
  parameters, the positional collector at its declared index, the keyword
  collector last), as upstream's call is positional after sema: the verifier,
  ownership, the elaborator, the VM, and Pliron read operand *i* as layout slot
  *i* (`CallLayout::slot`, `CallLayout::bind`). The three call ops carry no
  keyword operand: lowering appends a call's keyword operands after its
  positional ones and passes each at the parameter it names
  (`mojito_emit::call_shape::place_operands`, over the callee `resolve_callee`
  finds): it evaluates a call's keyword operands in source order after its
  positional ones and passes them at the parameters they name, as upstream's
  call emission does, converting and loading them in parameter order
  (`Emitter::{convert_arguments, load_arguments}`). A compile-time bracket list binds through its
  `match_parameter_slots`, as Mojo binds one: positional arguments first, each
  to the next parameter that is not infer-only (a pack takes the rest), then
  each keyword by name, an infer-only binder included, though only ahead of
  every positional argument (the first positional argument steps past the
  infer-only list, so `f[Int, o=x]` is an unexpected keyword); a struct type's
  bracket binds the same way, over its whole declared list, as a call's does
  (`struct_bracket`); the checker's `bracket_bindings`,
  `bracket_argument_slots`, and `bound_bracket_origins` all use it.
- `checker.rs` holds the `Checker` state, constructors, and shared prelude
  types, and coordinates checking; the single `Checker` type's methods are split
  by responsibility across `impl Checker` blocks in the `checker/` submodules —
  `statements`, `inference`, `indexing`, `method_calls`, `call_inference`,
  `type_resolution`, `traits`, `origins`, `scopes`, `constraints`, `operators`,
  `iteration`, plus the earlier `annotations`, `builtins`, `calls`,
  `declarations`, `generics`, and `places`; `conformance`,
  `overload_support`, and `traits_support` hold the extracted conformance
  oracle and free helpers, and `method_calls`/`origins` are themselves
  directory modules split by responsibility. See `docs/symbol-map.md` for
  the per-file responsibility map.
- `mojito-emit`'s `closures.rs` owns nested-function lifting, over the analysis
  of a body's closures (`mojito_emit::closure_analysis`: its nested
  declarations, their captures and storages, and the registry a body resolves a
  closure through). The walk of a body declares nothing: the declaration pass
  declares each lifted body, default's or compile-time expression's function,
  and closure storage before any body is emitted
  (`mojito_emit::declare::nested`), as upstream declares a closure's storage
  before it emits its body, so the emitter takes the program's declarations by
  shared reference. A lifted function without storage (a capture-free `def`) is
  a generator over its enclosing declarations' binders: its declaration names
  the declaration it is nested in (`FunctionDeclaration::enclosing`), whose
  binders the verifier's scope admits in its body, and the elaborator
  instantiates it under each instance of that declaration
(`Specializer::{bind_region_call, name_nested_body,
name_nested_callee}`). A bracket binding its own parameters read as a value
  (`var f = inner[1]`) is a `mojito.closure_make` carrying the bracket's arguments,
  which the elaborator resolves to that instance's closure, as upstream's
  bracket names the specialization. One declared inside a kept `comptime for`
  is a generator over the loop's index too
  (`FunctionTypes::region_binders`), instantiated once per unrolled copy
  of the loop (`Specializer::region_reference`). Every statement-declared `def`
  with a non-empty capture list (`CheckedDef::capture_list`) builds its
  closure's storage struct at its declaration (`NestedInfo::storage`,
  `<lifted>$__storage`, one field per capture in capture order), as upstream's
  `constructClosure` emits a closure instance for every one: an owned field for
  a copied or moved capture, the referent's copy for a reference binding, and a
  `ref[o]` field for a reference capture, whose referent is the captured
  sibling's storage for a sibling capture. As upstream's
  `outlineAndPromoteOrigins` promotes each captured origin to a parameter of
  the storage, each reference field refers through an origin parameter of the
  struct's own (`StorageReference::origin`), declared after the enclosing
  binders, and the closure's value applies it to the captured place
  (`CheckedClosureStorage::origin_arguments`, the emitter's
  `ClosureStorage::instance_ty`), as `emitClosureInstance` does; the struct's
  members take it at its own parameters (`ClosureStorage::ty`). The check
  registers that struct with those origin slots and fields, so argument
  exclusivity reads the closure's captured places from its origin arguments as
  from any struct's (`record_carried_places`), and a closure's loans and a
  call's capture accesses are its fields' at its arguments
  (`capture_origins_in_type`, `concrete_callable_captures`); a user's member
  access does not reach those fields. The check declares those fields, with the
  struct's copyability, passabilities, and whether a call writes it, when it
  finalizes the closure's type (`Checker::closure_storage`,
  `CheckedDef::storage`, a `CheckedClosureStorage`), as upstream's
  `liftClosure` declares the struct in the front end; the emitter's
  `nested::closure_storage` lowers that declaration under the name the check
  gave it (`CheckedClosureStorage::name`), pointing a sibling's reference field
  at its lowered storage. The lift of a body's closures names every
  nested declaration (`CheckedDef::symbol`) under the symbol of the body
  declaring it: the lowering unit's root, the module initializer at module scope, a default's
  lifted function for a lambda in it, the function a compile-time expression is
  lifted to for a lambda in that (`CheckedTables::lifted_function`), and the
  closure's own symbol for a body that is its storage's method. A lambda in a
  lifted expression is lowered once, by the lifted function
  (`CheckedTables::lifted_lambda_defs`); its owner's scope does not declare it.
  A `def` adds its own overload symbol to that path, so two of one name in
  different blocks differ by their signatures (`outer$choose$ov$Int`), and a
  storage adds the name alone (`outer$choose$__storage`), as upstream's
  `getNestedSymbolPath` and `liftClosure` name them. A function has one
  capturing closure of a name: the check rejects a second, as the pin does. The
  struct's parameters are its own, declared for the
  enclosing binders the closure names, in its fields, its signature, or its
  body, nested declarations included, which the same lift collects over
  the checked tables, as upstream's `usesFromAbove` runs once the body is
  emitted (`ClosureLift` in `mojito-checked`'s `closure_uses.rs`, one statement at
  a time, before the `CheckedProgram` holds the tables, a nested `def`'s uses as the
  `def` closes; recorded as
  `CheckedClosureStorage::uses`, a
  `CheckedClosureUses` of the binders, in scope order, and whether the body is
  the storage's method, which it is not when it names an enclosing callable
  binder; an enclosing origin the closure names is one of the struct's
  parameters, with the parameters that origin is declared by,
  `DeclaredParams::with_named`); a storage with no uses recorded is a broken
  invariant the emitter reports. `emitClosureInstance` applies the struct to them and `liftClosure`
  declares them, reusing their spellings, which the check does too
  (`CheckedClosureUses::parameters`, followed
  by the origin binder each reference field refers through,
  `CheckedClosureStorage::origin_parameters`). The declaration pass declares
  everything nested in the closure as its statements are taken, and the storage, its
  members, and its method as the closure closes, when it moves all of them to the
  struct's binders (`declare::nested::own_storage_binders`), and once
  the closure is emitted, `Emitter::own_storage_binders`, by the policy both
  share (`mojito_emit::storage_binders::StorageReplacement`), moves every reference
  in those bodies to them, and with them each capture's origin, a provisional
  parameter while the body was open (`storage_binders::provisional_origin`), to
  the storage's own (`StorageReplacement::lifting`), while the declaration names the storage at the
  enclosing binders and passes them to the `__init__` as its compile-time
  arguments. The struct is register-passable (and trivially so) by the meet
  over its captures, a reference capture contributing its referent's, as
  upstream's `ClosureEmitter::emitClosure` decides: the check computes the meet
  once, and both the value's type and the declaration pass read it. That pass
  synthesizes the struct's declaration, its fieldwise `__init__`, which the
  declaration calls with the captures, and, unless it is trivially
  register-passable, its fieldwise `__deinit__`, `__moveinit__`, and (when
  every capture is copyable, upstream's `allCopyable`) `__copyinit__`, with the
  matching `Copyable`, `ImplicitlyCopyable`, and `IsTrivially*` conformances
  (`declare::nested::declare_storage`), as upstream's `liftClosure` does. It
  also declares the storage's `__call__` witness, an always-inline method
  forwarding to the closure's method (`declare::nested::declare_call_witness`,
  upstream's `emitStorageCallWitness`), so the storage conforms to its closure
  trait. The emitter builds the bodies of each
  (`nested::{lower_storage_members, lower_storage_call_witness}`). The lifted
  body is the storage's method `<lifted>$__storage.<name>`
  (`symbol::closure_method_name`), as upstream's `liftClosureIntoMethod` nests
  it in `fn::__storage`: its declaration has a `read` receiver, only its own
  parameters, and no `enclosing` or region binders, and the declarations nested
  in it are named under the closure's own symbol (`outer$add$ov$Int$inner$ov$`),
  as the pin names them. It binds each capture
  to a frame local holding a reference to the field keeping it, made at the
  head of the body once the body is built (`Emitter::lift_into_method`), as
  `liftClosureIntoMethod` rewires a capture's uses to a field reference of
  `self`, and it reads the enclosing binders, now its struct's parameters, as
  frame locals bound from the receiver's instance: `binder_scope` puts a
  closure method's struct parameters ahead of its scope. A call by name, or
  through a sibling capturing it, is a `method_call` on the storage
  (`Emitter::nested_call`): by value when it is register-passable, so a moved
  capture the body writes is written in that call's copy, and as an immutable
  reference to the storage's place otherwise, through which a body owning a
  moved capture writes the caller's storage, as upstream's `read self` takes a
  `!lit.ref`. A call through a `def(...)` bound passes its callee's place the
  same way (`Emitter::bound_callee`), the reference formed where the callee is
  written, ahead of the arguments, from its own place: a local's or a
  parameter's slot, or a field of the object's. A first-class use is the
  storage itself, as upstream's `emitClosure` returns it: the check types the
  value as a struct nested in the closure's declaration
  (`symbol::nested_closure_storage_name`), registered as a checker struct that
  conforms to the closure trait (its `callable_conformance`, which a call binds
  against and which the type prints as, through `mojito_dialect::display`)
  and to `Copyable`/`RegisterPassable` as its captures allow, and the lift of
  the body declaring the closure, as `liftClosure` replaces every reference to
  the nested struct, replaces every such type that body's nodes and its nested
  `def`s' sites record by the lifted storage struct applied to its uses, then to
  the origins the occurrence applies, and points each call through one at the
  witness (`ClosureLift`, over the `checked/rewrite_types.rs` walk). No other
  body names the closure, which `CheckedProgram::new` asserts in a debug build
  (`CheckedProgram::unlifted_names`). The emitter therefore lowers struct-typed
  closure values, reading the declaration's slot as any local
  (`Emitter::named_closure`) and a call's signature from the closure trait the
  check records (`CheckedClosureStorage::contract`). A `F: def(...)` binder is
  therefore instantiated at the struct, and `native::mono` folds the
  requirement call through `f` to the witness. The storage is the closure's
  only value: the `capturing` effect is a parse error, so no type names a
  capturing environment and no use converts the storage to a closure of its
  body. A generic closure's `__call__` witness takes the closure's own
  parameters and forwards them (`emit_call_witness`), so a call through a
  generic binder with explicit parameters (`f[2](40)`) folds to it. Every body
  with storage is its storage's method (`ClosureStorage::method`), one naming
  an enclosing callable binder too, the storage taking the binder as a
  parameter. Every capturing lambda, with a capture list or without one (its
  free names then captured `imm`), builds its storage the same way where it
  stands, once per evaluation, as upstream's `resolveAnonymousClosure` sends
  every non-thin lambda through `emitClosureInstance`
  (`Emitter::closure_storage`, into a hidden slot, `Emitter::lambda_slot`): an
  immediately invoked lambda calls its method on the storage (`nested_call`), a
  lambda used as a value is that storage variable, which a `read` parameter
  borrows and an owning use copies, so the check asks its storage for
  `ImplicitlyCopyable` there (`Emitter::lambda_slot`, `Emitter::lambda_value`);
  no use converts it to a run-time callable, so every `mojito.closure_make`
  captures places by reference and a closure value owns nothing. The storage's
  `__init__` takes a moved capture by forwarding its storage to the `var`
  parameter, as an owned argument binds it, so the capture moves once, into the
  field. The path that passes a storage-less body its captures as leading
  reference parameters (`Emitter::nested_call`) served only the removed
  `@parameter` closure and awaits deletion (R1889). A closure without storage
  has no slot: nothing captures it, and each use names its function.
- `machine/mod.rs` drives execution over byte-addressed memory at the
  native layout; `machine/load.rs` decodes each function once into ops,
  `machine/memory.rs` owns allocations and their init masks, and the
  remaining `machine/` files hold the op clusters (`access`, `lanes`,
  `vector`, `constants`, `host`, `comptime`).
- `comptime.rs` runs elaboration and specialization;
  `comptime/rewrite.rs` owns AST substitution and value materialization, and
  the root's extracted clusters live in
  `comptime/{elab,synth,packs,params,requests,crossing}.rs`.

Child modules expose only the phase-internal operations their coordinator needs.
The public entry points for each compiler phase remain in its root module.

## Stage 1: Module Linking

**Enum declarations.** Parsing a module generates each `enum`'s members from
its cases before linking (`mojito_parser::enums`), so the generated case names,
storage field, case constructors, and `SumType` members link, check, and lower
as written members do; the `StmtKind::Struct` keeps its `enum_cases` for
diagnostics. The storage is the case-indexed `__EnumStorage` intrinsic (a
`VariantType` its operations select by index: the `CheckedOp::Variant` ops
`VariantOp::Make` with an `index=` literal, the `storage[id]` projection
`VariantOp::Project`, and `get_discriminant()`'s `VariantOp::Tag`,
`mojito.variant_tag`), and a case without a payload is a frozen
`kgen.variant` constant inside the enum's frozen struct. See
`docs/notes/enums.md`.

Module:

```rust
crates/mojito-module/src/module.rs
```

Entry points:

```rust
module::link_with_options(entry_path, options) -> Result<Vec<Stmt>, ModuleError>
module::link_source_with_options(source, entry_path, options) -> Result<Vec<Stmt>, ModuleError>
```

`link` and `link_source` are convenience wrappers using default options.

The module linker is deliberately small. It consumes parsed source plus an entry
path and returns one flat `Vec<Stmt>` for the rest of the compiler.

Currently it supports:

- `from module import Name, Other`
- `from module import *`
- dotted module paths such as `from collections.list import List`
- relative imports such as `from .optional import Optional`
- qualified `import module as alias` member access and selective member aliases
- unaliased dotted namespaces, qualified exported types, and lexical block imports
- dots-only relative imports (`from . import name`): the package `__init__`'s
  member `name` when it has one, else the sibling submodule `name`
- source packages identified by `__init__.mojo`, including package re-exports
- ordinary namespace directories, every dotted-prefix binding, and lexical
  shadowing of an imported namespace tree
- source-package precedence over a same-named source module in each search root
- underscore-prefixed wildcard privacy and collision-free module identities
- transitive imports, dependency-first hoisting, deduplication, and cycle
  breaking by canonical path, a loading module's imports resolving on demand

Imported declarations receive module-qualified internal names before they are
hoisted. A module under a search root is named by its path under that root
(`std/io/file.mojo` is `std.io.file`), whichever import first reaches it, so a
declaration's linked name is the same in every program, as a compiled
package needs. Import bindings are rewritten to those names, so two modules can export
the same source name without merging declarations or overload sets. A module
exports top-level `def`, `struct`, `trait`, and `comptime` declarations except
`main`; wildcard imports omit underscore-prefixed names.

Every bundled declaration links under its module-qualified name except a
lang-item row the table keeps bare (`implicit_public_identity`, such as
`List` or `Int`): the library's `range`, `len`, `print`, and the pointer,
float, and origin aliases are `__module$std$…` names like any module's, so
a library module calls one only through an import or the prelude, as the
pin's do. The entry module's declarations keep their source names, except
that one whose name a loaded module links bare (a bare lang-item row),
a compiler builtin identity (`builtin_module_exports`, such as `Movable`), or
a prelude name (such as `String`) takes the entry module's qualified name
(`module::entry_item_name`, module `__main__`), as every Mojo declaration
lives in its module's namespace: the entry's `struct List` shadows the
prelude's in the entry and never meets the library's, nor a spelling the
compiler recognizes the library's by. An
imported module named `__main__` would share that prefix; nothing rejects
it. A name the entry imports explicitly cannot be declared again
(`ModuleError::Redefinition`), as the pin rejects it.

The declarations the compiler itself names are its lang items: one table,
`mojito_ast::lang_items` (`LangItem`, `LangMethod`), with a row per item
recording its declaring module, its declared name and kind, and its linked
identity, as upstream's `getBuiltinType`, `getBuiltinTrait`, and
`getBuiltinFunction` find each one by module path. A compiler reference to
one reads its row: the linked identity for a type, trait, or symbol it
compares or builds, the declared name for a spelling it prints, and
`LangItem::of_linked` for a test that asks which row a linked name is (the
checker's collection and pack types, `List` to `StringDict`, are tested this
way, never by a literal spelling). Whether the link declared a struct row at
all is `Checker::declares_lang_struct`: an unlinked program (a phase test's)
declares none, so the operator rules that resolve through `SIMD`'s dunders
stay the built-in ones there. Whether a declared trait is a trait row or
refines it (`RegisterPassable`, `TrivialRegisterPassable`, and a
generic `for` bound's `Iterable`/`IterableOwned`) is one
`is_or_refines` predicate keyed by the row, `Checker::is_or_refines` in the
check and `Declarations::is_or_refines` below it. A row's kind is a struct, trait, function,
or module `comptime` declaration; the `std.origin` aliases the checker prints
or synthesizes (`MutUntrackedOrigin`) are `comptime` rows, while what an
alias names is read from its declaration. The linker
resolves the rows of every module it loads from source
(`module::resolve_lang_items`): the module must declare each row's name with
its kind, link it as the row's identity, and declare each lang method's
member, or the link fails with `ModuleError::LangItem` naming the row. A row
whose identity is bare is one `implicit_public_identity` keeps unqualified.
The package build, which links every bundled module from source, also fails
on a row whose module it never loads or a lang method whose symbol the
library does not lower, so every row is checked whenever the package is
rebuilt; a module read from the package was checked by that build.

The linker also lowers each `assert cond[, message]` statement
(`StmtKind::Assert`) to the call upstream emits for it, the standard
library's `debug_assert(cond[, message])` at the condition's location, named
by its linked identity (`LangItem::DebugAssert`), before rewriting the
operands like any expression. No
later phase sees the statement, and a `debug_assert` the program declares
does not capture it, as at the pin. A program checked without linking keeps
the statement, and the checker rejects it explicitly.

A type-parameter bound's members are rewritten as annotations, and a lone
value-type bound that a module's namespace resolves to a declaration's
identity (`T: m.Greet`, `v: m.V`) becomes that name bound
(`module.rs::rewrite_type_param`), as `from m import Greet` spells it, so the
check classifies it by what it names, as upstream resolves the member
through the module.
A struct's conformance entries (and their conditions' keys) and a trait's
refinement entries are rewritten as expressions in the declaration's outer
scope, so a module-qualified entry (`struct S(m.Greet)`) becomes the trait's
name the same way.

An absolute import of `std.*` resolves at the bundled library's root alone
(the package's module table, or a development build's library source),
never beside the importer or under a search root, as upstream's toolchain
always reads `std` from the package it ships.

Each lexical import scope separately records names established by explicit
imports. Repeating the same target is idempotent and an explicit import may
shadow an implicit prelude binding, but a different target cannot overwrite an
already explicit local name. Import resolution also compares canonical source
paths and rejects an exact self-import. A module publishes provisional local
exports before following dependencies, so this check does not mistake a real
two-module cycle for self-import and mutually recursive modules can bind each
other's declarations deterministically. A loading module also keeps its
top-level imports as pending import declarations (`Linker::pending`, by the
name each binds: named, aliased, wildcard, and `from . import sub`): a cycle
peer's lookup that misses the provisional exports resolves the one binding the
name, loading its source first, and publishes it (`Linker::resolve_pending`;
a wildcard import of a loading module resolves them all,
`Linker::force_pending`), as upstream resolves a module's import declarations
when a name is looked up, whatever their order. A qualified `import p.ma` of a
loading module keeps the module's key beside its namespace, and each
`p.ma.name` the importer reads that the namespace lacks resolves the same way
before the qualified rewrite (`Linker::resolve_namespace_members`). A lookup that leads back to
itself is `ModuleError::RecursiveReference`, the pin's "attempt to resolve a
recursive reference to declaration". A dots-only `from . import name` looks
`name` up in the package `__init__` first (`Linker::{relative_package,
package_member, publish_relative}`), resolving its pending imports the same
way, and loads the submodule `name` only when the package has no such
member. A packaged link needs no pending table:
a record publishes its final exports before its loads. Linking binds names
only; the check declares every module function before any body, so a
peer calls a loading module's function wherever it is declared.

Package directories resolve through `__init__.mojo`. Imports in that file become
package re-exports. Mojo forbids executable file-scope statements, so package
initialization means declaration and compile-time initialization rather than
Python-style runtime import side effects.

Submodules are not implicitly visible to siblings or to a package namespace.
They become visible only through an explicit import or an initializer re-export.
The source half of nightly lookup is therefore deterministic. Versioned `.mojoc`
and legacy `.mojopkg` artifacts are intentionally deferred to the artifact
loader; once present, the complete per-directory order is source package,
`.mojoc`, source module, then `.mojopkg`.

Linking retains flat name-binding semantics, but recursively stamps every
statement and expression with its source module path. The file path and local
byte range remain diagnostic provenance. After compile-time elaboration and the
checker's final trait-default cloning pass, one exhaustive walk
uniqueness-normalizes each concrete statement/expression `SyntaxId`: an
already-unique input identity is retained, while every repeated clone receives
a new occurrence identity before semantic facts are recorded. The transitional
`SourceSpan` key carries that optional occurrence discriminator for checker
lookups, but provenance comparison and op locations deliberately ignore it.
Thus two elaborated clones may point at the same source text without sharing a
type, binding, overload, effect, or declaration fact. Compile-time rewriting
still re-stamps generated subtrees from their owning declaration for
diagnostics; source stamping is no longer relied on as semantic identity.

## Stage 2: Comptime Elaboration

Module:

```rust
crates/mojito-comptime/src/comptime.rs
```

Entry points:

```rust
comptime::prepare(program: Vec<Stmt>) -> Result<Vec<Stmt>, ComptimeError>
comptime::prepare_importing(own: Vec<Stmt>, installed: Option<Imported<'_>>) -> Result<Vec<Stmt>, ComptimeError>
comptime::elaborate_prepared(prepared: &[Stmt]) -> Result<Vec<Stmt>, ComptimeError>
comptime::elaborate(program: Vec<Stmt>) -> Result<Vec<Stmt>, ComptimeError>
```

`comptime` is implemented as a phase distinction before type checking. The
elaborator rewrites compile-time constructs into ordinary AST so the checker,
the emitter, the ops, and VM do not need to carry special semantics for most of
them. A `comptime if` and a `comptime for` in a generic `def`'s body are the
exceptions, the constructs that cross the waist as themselves. The template
keeps a `comptime if`, the checker types every arm with the binders symbolic
and records each condition's `Bool` parameter value, which the seal installs as
the op's attribute (`CheckedStmtOp::ComptimeIf::values`,
`CheckedMatchCase::condition`, `CheckedStmtOp::ComptimeAssert::value`,
`CheckedOp::IfExpr::comptime`), the emitter lowers it as the
`hlcf.comptime_if` region op (`hlcf.comptime.if`), every value first, then one
region per arm, each value the `i1` attribute upstream's op takes — a `Bool`
constant or a parameter expression over the function's binders (or, once
inlined, the caller's types), not a register — and the elaborator decides it
under the instance's bindings as its walk reaches it
(`Instantiation::process_comptime_if`), splicing the taken arm and erasing the
others before any call in them is bound or any compile-time op in them reached.
Every leaf of a condition is the check's: a leaf the constraint compiler does
not close (`h(n) > 4`, a `Bool` binder, `Self.flag`) is the one parameter
expression a bracket argument spelling it is, compared with `True` — built
structurally, a call it cannot express applying the function the check lifts
for that call, else the application of a function lifted for the whole leaf —
and a leaf that converts through `Bool(x)` is `x != 0` for an integer, else the
application of the function lifted for its conversion, which returns the leaf's
truthiness (`Checker::evaluated_condition`). The value is composed leaf by leaf
in `Checker::check_ct_bool`: `not` is the exclusive-or with `True`, and
`and`/`or` are `POC::Cond` on the left operand (`boolean::short_circuit`),
which keeps their order, so a leaf the constraint compiler closes is the one
builder's reading of it, and an evaluated leaf is the expression its truthiness
test reads. A leaf the one builder does not read is an explicit checker error.
The constraint the check also compiles never crosses the waist: it is the
knowledge the arm assumes. The emitter mints no function for a condition
(`Emitter::comptime_test` reads the op's value into the condition of an
`hlcf.comptime_if` and of a `kgen.param_assert`; a `comptime for` stop test's
value is its sequence's `has_next`); the elaborator evaluates an application on
the VM ([`docs/notes/ctfe-request-path.md`](notes/ctfe-request-path.md)). A
`comptime assert cond[, message]` (`StmtKind::ComptimeAssert`, parsed in a
function body only) crosses the same way, as upstream's `kgen.param.assert`:
the checker types its condition as a `comptime if` condition and never judges
it (`Checker::check_comptime_assert`), it rides the checked handoff as
`CheckedStmtOp::ComptimeAssert`, the emitter
carries it as the straight-line `kgen.param_assert` (`kgen.param_assert`),
imported as a `kgen.param_assert`, and the elaborator decides it with the
instance's `comptime if`s — so an unrolled `comptime for` copy decides it at
its own index — dropping one that holds and failing the instance at one that
does not, if the instance reaches it (`Instantiation::process_assert`, over
`Specializer::decide_assertion`), as `constraint failed: MESSAGE`. A `comptime
if` arm that leaves drops the tail after the op unelaborated, save the tail's
own assertions, which the instance still judges as the pin does (R1587), but
neither one a call graph pass spliced in with its callee (`mojito_spliced`),
nor one standing for a `pop` op's verifier, which the pin runs only over the
operations the instance keeps (R3017: `SIMD.__round__(ndigits)` at a `bool`
instance never judges its dead `self * exp`'s spliced `SIMD.__mul__`). The
message is any compile-time string, as upstream's `emitStringExprAsDataToStr`
makes it the op's string attribute: the checker records the parameter
expression it denotes, a t-string being the `String` it writes
(`Checker::check_assert_message`), the checked op carries it (`denotes`), the
emitter writes it as the op's `message`, and the elaborator evaluates it only
for an instance the assertion fails. For the rest of its block the checker
knows the asserted condition, as it knows a `comptime if` arm's
(`Checker::assume_condition`: the `conforms_to` atoms below, and each conjunct
of the residual proposition the condition states, which proves a callee's
`where` clause). The elaborator decides a condition lazily, as upstream folds a
`ParamOperatorAttr`, with its one evaluator (`Specializer::decide_comptime_test`,
over `Specializer::evaluated`): the bindings alone decide what they can, then an
application nothing has run yet stops the evaluation, is run, and the condition
is evaluated again, as upstream's `narrowCondOp` waits at a condition with no
value, so `and` and `or` stop once their left side decides them; a
proposition leaf — a conformance, a pack query, an `IsTrivially*` — is answered
by the oracle that decides a `where` clause (`Specializer::decides`), and each
`comptime if` is decided in order on its region op, its taken arm spliced where
the op stood before the walk goes on (`Instantiation::process_comptime_if`,
over `Specializer::decide_comptime_if`, as `processComptimeIfOp` elaborates
only that arm), so an `elif` past a taken arm, or an enum payload read guarded
by its tag, never runs. The same in-order walk unrolls each `comptime for` it
reaches (`Instantiation::process_comptime_for`, `native/elaborate/unroll.rs`),
as upstream's one work list does, so a loop header, a nested condition, or a
local `comptime` binding in an untaken arm is never evaluated. A `comptime
match` is that same conditional chain, as upstream emits its cases as one
`hlcf.comptime.if` (`emitComptimeCases`): the elaborator above the check keeps
it with each case body elaborated (`comptime/elab.rs::elaborated_stmt`), the
checker reads each case's pattern into the command list a runtime `match` has
(`Checker::check_comptime_match`, `checker/patterns.rs`) — its tests conjoined
with its guard into one compile-time condition that
`check_comptime_condition` records, its bindings `comptime name = path`
declarations — and records the plan (`MatchPlan::conditions`) once every
condition is checked and before the first body, the concluding case's body
last. The conditions of a `comptime if` are checked before its first arm in the
same way (`Checker::check_conditional`). The checked
handoff carries `CheckedStmtOp::ComptimeMatch` with each case's
`CheckedMatchCase::condition`, and the emitter builds an `hlcf.comptime_if`
from them (`Emitter::open_comptime_cases`, over `CheckedMatchCase::comptime_arms`),
so everything below sees only the existing op. The template keeps every
`comptime for` in a generic body, as upstream
keeps its parameter `for` (`comptime/elab.rs::elaborated_stmt`): the checker
types the body once and records how the loop iterates, the loop op's attributes
(`CheckedStmtOp::ComptimeFor::iteration`). Every iterable — a collection
display, a display binding, a module constant, an application, `range(...)`, a
value pack, a reflected field-name list — is iterated by upstream's iterator
protocol (`Checker::check_comptime_iterator_for`,
`checker/comptime_iteration.rs`): the check spells the iterable as its
`__iter__()` call, which the checked arena hands the emitter in the iterable's place,
and names the function the emitter lifts for it: `ComptimeIteration::initial`,
its application to the binders the iterable reads (`range(3)`'s takes none), is
the loop's initial iterator, upstream's `kgen.param.for` operand. The header's
binder is the iterator, and its `ComptimeSequence` steps it by the applications
of the bundled `std.builtin._stubs` functions `paramfor_has_next` and
`paramfor_next_iter` over that binder, which `native::mono` runs on the VM per
step, as upstream's `processParamForOp` runs them on its interpreter. The loop
variable is no binder and has no slot: it is a local alias of
`paramfor_next_value` over the iterator (the header's `next_value`), which each
body copy runs once and materializes as any application alias is; a function
lifted in the body over the variable takes the iterator binder. The stubs are
linked beside the prelude, by module path rather than by any import, so a
bundled module loaded while the prelude bootstraps steps its loops by them too.
An aggregate loop variable is a compile-time parameter of the element's type,
as upstream's induction variable is: a borrow of the variable (the `ref self`
of `p[0]`, a read argument, a field read, a receiver) materializes it into a
temporary (`Checker::materialized_reference_actual`,
`Checker::materialize_parameter_read`) the ownership analysis destroys, and
`native::mono` turns every read of it, per unrolled copy, into a `Const::Value`
typed by the read's register, a `String` leaf included, as upstream's
`kgen.param.constant` materializes a parameter at each use: each backend writes
the frozen fields into fresh storage, and no initializer runs again. An element
of a nested list display is a frozen `Array` like any other struct. A tuple,
struct, or vector value parameter follows the same rule: its read is the
parameter constant of its declaration (`Checker::value_binder_read`), with no
slot, so each read is the value's typed constant, with nothing built at entry.
A callable binder's read is its parameter constant too, and a pack of
callables, as any value pack, is read as its `ParameterList`. A field chain off
either (`q.a`, `q.i.v`) is upstream's struct extract on the parameter
attribute: the checker records it as a `CheckedOp::ParamConstant`
(`Checker::infer_member` over `struct_value_field`), its root never read, and
`native::mono` answers the `Const::Param` per instance with the field's
constant, typed by the read's register, a `String` field included
(`Specializer::param_constant`). A display over the binders in a loop header is
the receiver of the spelled `__iter__()` call the emitter lifts, which
`native::mono` demands, runs on the VM, and freezes (`Freezer::freeze`,
`machine/comptime.rs`, which freezes a nominal `Tuple` to its elements, other
structs to their fields and pointer memory, an inline `!pop.array` to a
`#pop.array`, and a pointer to one of its elements to pointer memory over the
array), as upstream runs the display on its interpreter per instance. A lifted
function stores each value it borrows — a local `comptime` binding, a
materialized receiver or argument temporary — in the VM's compile-time memory
(`mojito.store_to_mem`, upstream's `mojito.store_to_mem`), which is never
destroyed, so a result that borrows it (a `d.keys()` iterator) freezes its
reference as an `interp.store_to_mem` rather than dangling. A local `comptime`
binding of such a display is a compile-time value with no runtime form,
whatever reads it: the check types the name, records the display's sequence as
the alias op's attribute (`CheckedStmtOp::Comptime`'s `display`, as upstream's
alias holds its value), steps a loop over the name by its `__iter__()`, and
rejects a read outside every compile-time position as the pin does. The binding
denotes one value in the parameter domain, its sequence: the application of the
function the emitter lifts for the display, which the check names by the
binding and applies to every binder in scope
(`Checker::record_display_binding`). The emitter keeps the binding, a reference
to its value's node, for the scope that declares it, as an SSA use names its
definition (`DisplayBinding`, `ComptimeThunks::display`), and lifts the display
under that name where it is declared (`mojito_emit::comptime_thunks`), and
every header over the name carries that one application. A type or a parameter
argument reads the sequence: an element by position is `param_list.get` over it
and the length is `param_list.size`
(`Checker::display_read`), alone or under integer arithmetic, so
`SIMD[DType.int32, L[0]]`, `g[len(L)]()`, a `range` bound, and a local
`comptime` value bound to one (`comptime e = L[1]`, then `g[e]()`) are
parameter expressions the template carries. Two reads are one expression by
structure and none is the element the display spells, as at the pin, which
keeps `L[0]` distinct from `n`. `native::mono` runs the function when a
substitution meets its application at an instance's arguments (`Applications`,
`Specializer::answer_pending`) and folds what stands above it. Every other
compile-time read is the parameter expression the check compiled for it, as
upstream reads sema's `kgen.param.constant`: a `comptime if` condition, a
loop's iterable (the function of its spelled `__iter__()` call), and an `Int`
or `Bool` a bracket argument, another binding, or a crossing reads
(`flag[h(L[0]) > 2]()`, `comptime(len(L))`), which the check records on the
expression when it applies a function (`Checker::record_compiled_expression`)
and the emitter carries as a parameter constant (`Emitter::display_read`); The
emitter lifts no function of its own. Each lifted function begins with the
statements of the local `comptime` bindings its expression reads that denote no
parameter expression — a list display, and a value with no compile-time
construction (`ThunkRequest::prologue`); a tuple display denotes its literal
constructor's application (`Checker::display_application`), as upstream's alias
is its value, so it needs none — and `native::mono` demands an application
wherever it evaluates one — a condition, a loop header, a parameter constant, a
bracket argument's expression (`Specializer::applied`). `materialize[L]()`, and
a value read off the display that is no `Int` or `Bool`, build the display
where they cross to runtime (`Emitter::crossing`, `build_display`). An `Int` or
a `Bool` that a type or a parameter argument, or a local `comptime` value,
computes some way the parameter domain does not express (`g[h(L[0])]()`,
`flag[n > 2]()`, `SIMD[DType.int32, h(n)]`, `comptime e = h(n)`) is an
application too, of a function the check names for the expression
(`Checker::lifted_application`, from `fold_ct_expr` and
`compile_dependent_ct_expr` inside a `lifting_position`, recorded as
the value's use, `ValueUse::constant`, which the seal makes the outermost
`CheckedOp::ParamConstant` over the expression, its `lifted` operand, as
upstream's `kgen.param.constant` of a `#pop.apply`): the function is applied to
the binders the expression reads and those their types name (`binders_read`), or
to every binder in scope when those are not known (`binders_in_scope`). An origin
is one of them, an argument of the type its parameter's value has
(`DeclaredParam::applied`), beside its `mut=` binder, an ordinary `Bool` one (`c:
Span[Scalar[dtype], o]` reads its sibling `m`), and the raw origin it is made of.
The function declares each (`EnclosingBinders::declarations`), so an instance of
its owner binds them, and the function's own instance erases them. An
application of a function by its own name leaves its origins out
(`DeclaredParams::applied_view`, R3821); two occurrences
of one expression over the same bindings share it, as the pin identifies them
by structure, and arithmetic over applications stays arithmetic. What a body
lifts is found a statement at a time
(`mojito_emit::comptime_thunks::ComptimeThunks::{take_statement,
take_expression}`, which walk the checked nodes with `CheckedTables::walk` and
skip a nested declaration's body), over the narrowest scope that declares its
binders. The walk takes no statement that no path reaches: an untaken `comptime
if` arm, the statements after a `return`. The declaration pass declares those
functions by the same rule before any body is emitted
(`ComptimeThunks::declared`). The emitter builds those
functions, and reads the expression as that application wherever it denotes one
(`ComptimeThunks::application`). Every other position reads the constant as its
value too, lowered as any parameter constant is, as the pin reads its
`kgen.param.constant`: only the lifted function computes the expression, and
its consumer's borrow, argument passing, or temporary slot applies to the
constant's result, which the seal stacks them over (`Seal::wrap`,
`Node::lifted_application`). A lift is therefore recorded only where a
compile-time position takes the expression: a speculative build at run time —
whether a builtin call or a SIMD operation folds (`record_folded_builtin_call`,
`record_folded_simd_operation`), whether an operand is an exact literal
(`exact_literal_value`), and the explanation of a rejected compile-time
expression (`ct_expression_rejection`) — runs in a probe, so a build it
discards lifts nothing, and a fold it keeps is built again for its facts. The
checked arena holds a node for such an expression inside an annotation, which
has none otherwise (`type_applications`, `checked.rs`), and the op that spells
the annotation names it (`CheckedOp::TypeValue`, `CheckedParamArg::Attribute`,
`CheckedStmtOp::VarDecl`'s `applications`), apart from its operands. A type
operand of an op is never the annotation as written: as upstream's call op
carries each bracket argument as the parameter attribute its check produced,
the check records at the occurrence what the binder that resolved the bracket
list bound each argument to, keyed by declaration, once
(`NodeFacts::parameter_attributes`, a `BracketBinding`): a declared-parameter
binder answers its attributes keyed by declaration (`DeclaredAttributes` on
`resolve_use_params`'s `BoundParameters`, each at its source position), a
struct application and an explicit specialization each binding the callee's
whole declared list in one pass, each origin and `mut=` argument in its
binder's declared slot and every other in its binder's (`bind_bracket_params`,
which `resolve_explicit_use_params` runs over that list:
`bound_bracket_origins` binds the origin arguments, the argument view's binders
solve to the call's arguments, and the bound origins `BoundParameters::origins`
returns are substituted into the call's or value's signature through
`bind_bracket_origins`, a `_` leaving its origin binder to the call's one
solve, `resolve_call_params`, which binds the declared list's open origin
binders from the places its arguments lend (`bind_callee_origins` over
`CalleeBinders::Declared`), a compile-time argument lending its type inferred
in its compile-time position (`Checker::bracket_origin_places`,
`Checker::compile_time_argument_ty`, which also checks the argument against its
parameter's type with those origins bound), beside its type and value binders
and records each such `_`'s attribute as the origin it bound, and rejects an
origin binder (or the `mut=` binder governing one) that neither its bracket nor
its arguments bind and no parameter names, as upstream fails to infer it, in
upstream's words (`reject_uninferred_origins` over
`uninferred_origin_parameter`, which a construction and a static call through a
bare struct name share); a method call's bracket binds its method's whole
declared list (`MethodSig::declared`) the same way in
`instantiate_method_generics`, which substitutes the bound origins into the
method's parameters and result through `bind_struct_origins`, the one origin
substitution (`replace_struct_origins` over `OriginBindings`), which binds a
pointer's origin and `mut` arguments as any struct's (a parametric
`Origin[mut=m]` binder's `m` at the mutability the bound origin's type holds, an
`ImmOrigin(o)` argument's `False`) and binds the origin binders its bracket
left open in `resolve_call_params`'s one solve, as a free call's; a construction binds its struct's binders against its
initializer's declared parameters with the own binders still open
(`bind_constructor_pointer_params`), never against the solved ones, whose
caller may be a member of the same struct; a `ref
[o]` argument over the callable's own binder is typed over the binder itself,
its `ParamDeclRefAttr`, as upstream's is, so the bracket's substitution
rebinds it and the call's origin solve binds a binder left open to the union of
the `ref` arguments typed over it, the receiver among them when its `ref[o]
self` clause names it (`CallReferences`, below)); the receiver is argument 0 of
every method's one solve (`instantiate_method_generics`), whatever its clause,
so the call deduces the clause's binders (`ref[o] self`, `ref[_, a] self`) from
the reference the receiver lends beside the arguments', and
`Checker::check_receiver_ref` checks the receiver against it
(`receiver_reference_actual`: a temporary receiver's
hidden slot is lent mutably only under a mutable clause, and the rvalue itself
is lent immutably either way, so a read clause's `o` binds an immutable origin
and a mutable clause rejects it, as at the pin); a compiler builtin's binder
(`applied_type`'s collection, pointer, `SIMD`, and storage types,
`pop.external_call`, `reflect`, the `Variant` storage methods, the
one-type-argument trait tests) keys its arguments the same way, by the upstream
parameter list a `BuiltinParam` table spells (`DeclaredAttributes::of_builtin`,
binding as `call.rs`'s `match_parameter_slots` does); and the route holding the
occurrence records it through `Checker::record_declared_attributes`. The
checked call holds that list as upstream's call op holds one attribute per
declared parameter: `CheckedOp::Call`/`Invoke`'s `param_args` are
`CheckedParameter`s in the callee's declaration order, each naming its
declaration (the binder's `DeclaredAttributes` carries the names to
`BracketBinding::declarations`) and holding the arguments bound to it (none for
an omitted or inferred parameter, one per element for a pack), and name no
argument by its source position; only a bracket no declared-parameter binder
binds (a compiler rule's) is a parameter per argument after the declared ones,
naming none. The emitter lowers each argument as a `CallParamArg` named by its
parameter's declaration (`Emitter::unnamed_param_args`; a subscript contract's
by its `param_decls`), so the verifier and `supplied_parameter_arguments` pair
each with the declaration it names. The elaborator reads none of them: it binds
a callee's parameters from the call's instantiated arguments, in declared order
(`bind_instantiated_arguments`), those of a call through a callable contract or
a trait requirement at the witness's parameters, as a conformance maps a
requirement's parameters to its witness's. A type-shaped argument's attribute is what it
bound to — a type, a value it names (`Self.n`, a struct parameter or `comptime`
member; a pack spread `*vs`), or an origin — and a value-shaped one's is the
type or origin it bound to (`List[String]`, `Pointer[Int, origin_of(x)]`,
`size_of[T]`), or the compile-time value binding made of it (a converted
constructor application, a `SIMDLength`'s lane count, a generator, a trait, a
closed raw value list), which `resolve_param_arg` answers beside the value it
bound (`BoundArgument`). The call carries the attribute once, as upstream's op
does: the checker's own readers (`runtime_param_arg_expressions`, which types
the bracket arguments still evaluated at run time, and the method call
contract's `checked_parameter_arguments`, which counts them per declared
parameter of the callee's whole declared list as the checked call lists them, an
origin argument in its binder's slot) read the call's attributes, never a fact at
the argument; a type in value position records its type
(`NodeFacts::type_operand`, `Checker::type_value`); the op holds them, and the
emitter reads them instead of the spelling. A closed one in a plain `def`
(`g[h(3)]()`) is lifted the same way, over no binder. A call of a module `def`
or a static method over compile-time values lifts nothing: it is the
application of that callable to the parameter expressions of its arguments
(`Checker::called_application`, over the `applicable_functions` collected
before any declaration is checked), as the pin's call node is. A call of a
nested `def` that captures nothing is likewise the application of its
generator: the check lists the `def` when it binds it
(`Checker::list_nested_application`) under the symbol the emitter gives it, the
application leading with the binders in scope at the declaration, which
`Specializer::demand_application` binds as `nested_bindings` does. The
application names the declaration of the one overload the arguments select, and
lists the callee's own compile-time arguments, then its runtime ones in
declared order with a declared default where the call omits one, so `d(1)` and
`d(1, 3)` are one node. The callee's compile-time parameters bind as the
run-time call binds them (`resolve_use_params`, over the callee's signature
classified as its own check classifies it): explicitly, by inference from the
arguments, or by default, a type parameter's argument the type's shape, so
`idt(n)` over `def idt[T: ImplicitlyCopyable](x: T) -> T` is `idt[Int](n)`. A
static method of a generic struct is applied first to the instance it is called
on (`G[n].w()`, `Self.w()`), a type that is still a pattern; a builtin one
whose body folds binds its struct's parameters from that instance instead, so
`G[1].plus(n)` over `return n + Self.k` is `n + 1`. The application names no
declaration's binders, so a signature and a struct field type take it, a caller
that binds the parameters spells the same value (`h(2)` for `h(n)`), and
inference solves a parameter through it argument by argument, through the
instance too (`solve_applied_args`, `checker/generics.rs`). A value argument or
default of a struct-typed parameter that is not of that struct converts as a
run-time argument does: its value is the application of the `@implicit`
`__init__` its own type selects (`Checker::implicit_parameter_application`), so
`T[3]` is `T[W(3)]`. An annotated `comptime` binding converts the same way:
`comptime w: L = 4` binds `L(4)`, never the literal. A callee with a positional
collector, or over a type or value pack, is applied the same way, its
collector's arguments flat at the collector's position (`total(n, 1)`); the
elaborator regroups the run into the one list a run-time call passes, a
`VariadicList` built in compile-time memory or the specialized pack's tuple.
`not` and a conditional expression are the parameter domain's own operators
(`fold_ct_expr`), never a function. A raising callee is rejected where it is
called. `native::mono` runs the function on the argument values
(`Specializer::demand_application`, whose leading argument is the owner
instance of a generic struct's static method and whose trailing arguments are
the callee's runtime parameters), closes the instance's values before it
answers nested applications (`Specializer::attempted`), and demands the
applications a struct instance's field types carry
(`discover_instance_structs`). A struct whose own static method is being run is
declared by the body that uses it, once the method has run, so a field type may
apply a static method of its own struct. A display binding is served by syntax
alone (`mojito_ast::visit::display_bindings`, `served_display_bindings`).
Evaluating such a binding again per reader is roadmap R378, where upstream
evaluates a `comptime` alias. A thunk reads a local `comptime` value bound
before it (`comptime k = n + 1`) as the parameter expression it denotes
(`EnclosingBinders::comptime_bindings`). The emitter builds the loop as the
`hlcf.comptime_for` region op — the binder, the slot the body reads it through,
and the sequence,
as upstream's `hlcf.comptime.for` iterates a compile-time sequence — the
ownership analysis and drop elaboration decide it as the loop of the same shape
with its trip count unknown, and the elaborator unrolls it under the instance's
bindings where its in-order walk reaches it
(`Instantiation::process_comptime_for`), on its region op as upstream's
`processComptimeForOp` does: the body's one block is cloned once per iterator,
the exhausted one included, each clone's own registers fresh and its arguments
the previous iteration's results, the binder's reads folded and its types
substituted, the compile-time ops nested in the clone elaborated in order under
its binding first, its `comptime if`s decided and its loops unrolled. Each
clone sits in an unlabeled loop that its `comptime.for.continue` breaks, inside
a loop labeled `param_for_outer` that its `comptime.for.break` breaks, and
`simplifyParamForLoop`'s folds splice the loops a clone leaves trivial
(`simplify_param_for_loop`). An alias of a local display binding (`comptime A =
L`) is another name of it: the check binds the alias to the display's owner and
sequence, so a loop over it is the display's loop. Every other `comptime for` —
over a display with an element that applies a function, and every one outside a
generic `def` or a generic struct's method — is unrolled in the AST as before
(roadmap R363). A display element source validation typed as a scalar is served
whatever its spelling (`twice(n)`, `P(n).get()`, a field read `P(n).twin().v`),
and so is a loop-body `comptime` binding that applies a `def` to the index
(`comptime w = twice(i)`), the application `native::mono` demands per copy. A
served loop may construct a reflected field type (`types[i]()`, `FT()` over
`comptime FT = types[i]`): the check records the construction of that type
expression as the call of its `__init__` through its `Defaultable` witness, the
emitter carries it as a receiverless `kgen.call_param` over that witness, and
the elaborator writes the closed type's default construction in each unrolled
copy. A type pack crosses the waist the same way: every pack-keyed `def` keeps
its body, as upstream's does (`is_specializable_declaration` never names one,
so no type-pack `def` is cloned); the checker types a heterogeneous collector
(`*args: *Ts`) as the bundled `VariadicPack`
(`mojito_dialect::variadic_list::variadic_pack_type`, over its `!lit.ref.pack`
field `RefPackType`), owned for a `var *args: *Ts` (`is_owned=True`), whose
call moves each argument into a slot the pack takes over and whose `__deinit__`
destroys the elements last to first, each `args[i]` the dependent `Ts[i]`
(`ParamListGetAttr`; the nominal pack's `__getitem_param__`), and the pack's
length — `args.__len__()`, `Ts.length`, `len(Ts)`, as the pin reads them at
compile time — a `ParamListSizeAttr` the loop header carries as its bound. A
`VariadicPack`'s `__len__()` is that query wherever it is spelled, as the pin
resolves the register-passable receiver's call in a parameter context to its
static overload (`Checker::collector_pack`); the general rule for any
register-passable struct is not modeled. A type pack is the bundled `TypeList`
the pin's pack is: `Ts.length` and `Ts[i]` are its `length` and
`__getitem_param__` members applied at the pack, which the check folds to that
query and element; the emitter records the elements the checker solved for the
call (a constant `ParamListAttr` among `instantiated_args`); and
`native::mono` binds the pack whole (`bind_pack`: the `RuntimePack` every
spelling of the pack substitutes to, and the element tuple its parameter
expressions fold under), so the loop's trip count and each copy's element type
close at unrolling and the instance is named by its elements. A value pack
(`*values: Int`) is served alike when the body reads it only as its length or
an element at a compile-time index: the checker records each read as a
parameter constant over the pack's `ParamList` binder, and `native::mono` binds
the pack to the tuple of the call's values. A pack spread whole into another
`def` (`show(*args)`, `print(*args)`, `drain(*args^)`) is a call whose spread
argument is the collector itself, read in place or moved, at the position the
call's gap names; the ownership analysis sees the whole collector lent or
moved, and the call passes that pack itself, as upstream's call passes the
`VariadicPack`: the elaborator (`expand_pack_spreads`) checks that the bindings
close the pack, the argument typed its `VariadicPack` or its elements' tuple,
and expands only a spread into an LLVM intrinsic call into its elements (the
bundled `llvm_intrinsic` spreads `args.get_loaded_kgen_pack()`, which
`VariadicPack` declares as upstream does: a `kgen.struct.load_indirect`,
`kgen.struct_load_indirect`, of `get_as_kgen_pack()`, the spliced by-value
`rebind` overload's `kgen.rebind` of the pack's references to the
`!kgen.struct` of `!kgen.pointer`s it lowers to, typed through the
`variadic_ptr_map` and `variadic_ptrremove_map` parameter expressions over
`_kgen_element_types`, itself a `kgen.rebind` of the element list, which the
loaded tuple sees through to the pack (`Checker::param_list_tuple`,
`kgen::param::list::rebound_list`); the elaborator discharges the `rebind`
(`types_agree`), passing each element of the root `kgen.struct_create` as its
`!kgen.pointer` (`mojito_dialect::transforms::rebinds::discharge_rebinds`), and
expands the load into one `kgen.struct_extract`, `mojito.pointer_convert`, and
`lit.ref_load` per element and their `kgen.struct_create`, and `canonicalize`
folds a `kgen.struct_extract` of a literal struct's `kgen.struct_create` (which
`lower-lit` makes of a `lit.ref.pack.create`), or of a copy of a pack's, to the
element's operand, as upstream's `StructExtractOp::fold` does, so the
post-elaboration pipeline promotes a constant operand to the `immarg` the
intrinsic needs; a loaded struct passed straight from a call, which no
collector slot holds, is read element by element out of its register,
`mojito_dialect::transforms::pack_spreads::expand_pack_spreads`); a spread
`inline-parametric` leaves in an inlined body, its collector already bound, is
passed the same way. A method call carries the same position. The checker types
the spread against the callee it selects, a `def`, method, or constructor whose
collector is a type pack (a method's own `*a: *Ts` or its struct's `*b:
*Self.Ts`); a spread into a homogeneous collector is rejected, as at the pin.
It types a construction (`Tuple(*args^)`, `Bag[*Ts](*args^)`) as a call of the
declared `__init__` it selects, the forwarded pack bound whole to its collector
(`bind_forwarded_pack`), so the emitter names the constructor overload and its
collector's ownership is checked as at the pin. Every such call names a
declared callee: `write` resolves to the bundled `Writer` trait's default or a
conformer's own `write` (`stdlib/std/format/__init__.mojo`), and `format` to
`String.format`/`StringSpan.format` over the bundled `_FormatUtils`
(`stdlib/std/string.mojo`), and a string literal's to the declared
`StringLiteral.format`, as upstream's do. A static call carries the spread too,
after leading arguments or alone. A clone that spreads its bound pack into a
served `def` spells the elements itself (`PackRewriter::served_callees`). A
pack query read as a runtime value — `Ts.length`, `len(Ts)`,
`Ts.contains[X]()`, `Ts.all_conforms_to[T]()` of a `def`'s or method's own pack
— is upstream's `kgen.param.constant` with a symbolic attribute: the checker
records the query as `CheckedOp::ParamConstant`, the emitter lowers it as the
constant `Const::Param` (schema 1.20) without lowering the pack operand, the
parametric verifier checks its binders and `ensure-no-parameters` rejects a
survivor, and the elaborator folds it per instance
(`Specializer::close_constant`, past the `comptime if`s before it): a length
by its fold, a membership or conformance through the oracle that decides
a `comptime if`. A reflection query over a parameter crosses the same way
(below). A clone binds every pack before materialization and folds the same
queries in the AST (`fold_pack_uses`). A pack element's default construction
(`Ts[i]()`, `Self.Ts[i]()`) over a symbolic pack is `__init__` through the
element's `Defaultable` witness, as `T()` is through the parameter's and a
reflected field type's `FT()` through its own: the checker records
`CheckedConstruction::Initializer` on the call's callee
(`CheckedCallee::construction`, the initializer the call applies — a
`CheckedInitializer` naming the constructed type, the trait whose `__init__`
requirement the call selects, and that requirement's dispatch symbol,
`Checker::record_default_construction`, or `Copyable`'s `__init__(out self, *,
copy: Self)` for `T(copy=x)`, `CheckedInitializer::copy`) and the emitter
lowers every one as a receiverless `kgen.call_param` over `get_witness` of the
type, trait, and requirement (`Emitter::initializer_witness_call`, schema
1.278), as upstream builds `kgen.call_param` over `#kgen.get_witness<T, @Trait,
"__init__">` with the result as the initializer's `out self`. The elaborator's
`Instantiation::fold_initializers` (`native/elaborate/initializers.rs`, by
`mojito_dialect::construction::initializer_construction`, over
`mojito_dialect::transforms::initializers::construct`) writes every initializer
witness call whose type the bindings decide as that type's own — a nullary one
as its default construction, at a struct (a `SIMD` among them) the call of the
`__init__` its `Defaultable` witness table records (`KgenModule::witness`),
`T(copy=x)` as the value copy or the struct's fieldwise copy, each call passing
the struct's arguments as `instantiated_args`, as upstream's substitution folds
the witness to the member symbol (`inline-parametric` folds a call through a
bound at a `SIMD` receiver to its witness's member alike, through
`KgenModule::witness`) — before unrolling for a parameter or a literal index,
and in each unrolled copy for the loop's index; a binding of the element under
the loop takes the copy's own slot at its element type. `inline-parametric`
runs the same rewrite on an inlined callee's body under the call's binding, so
a construction of a bound binder is the bound type's own there too. A type
parameter has no frame slot, as Mojo gives a type parameter no storage, and
neither has a value binder, a callable one or a pack of them included: the
check records each read of one as its parameter value
(`CheckedOp::ParamConstant` of the binder's declaration reference,
`Checker::value_binder_read`), which the emitter lowers as `Const::Param`,
upstream's `kgen.param.constant`, and the elaborator answers per instance. A
bracket argument over the binders (`f[n + 1]()`), which the check compiles
without inferring its names, rides the call's instantiated arguments as that
expression, with no register (below). A call of a callable binder by name calls
through its parameter constant (`EnclosingBinders::callable`), which the
elaborator closes to the bound function's symbol (a `FuncSymbolAttr`
at the function type, read as `Const::Function`); the constant owns nothing, so no
drop ends it. A pack of callables is a value pack: its list binder binds each
bound function's symbol, typed at the element by `constant_as`, a
body reads an element through the `ParameterList`'s `__getitem__` like any
pack's, and a call through one (`fs[i]()`) is spelled as the invocation of that
subscript (`Checker::infer_pack_element_call`). The static list (the
`pop.global_constant` of the list's `#pop.variadic_to_array` that
`ParameterList.get_span` reads, `pop.global_constant`) lays the functions out
as function values on both backends, and `SymbolTable` counts each as a use of
its function, as upstream's `#kgen.symbol.constant` elements are.

**One check.** `prepare` normalizes declarations without selecting an arm,
unrolling a loop, stubbing a template, or minting a clone (pack qualification,
the synthesized `copy`/`__hash__` methods, the automatic parameterization of
each parameter an argument's struct type leaves unbound — bare, `_`, or `...` —
into an infer-only binder of the declaration, SIMD alias-bound folding). A
`Some[Trait]` parameter, whose `Trait` the checker evaluates, becomes the same
infer-only binder when the check resolves the parameter's type
(`Checker::param_tys`, `annotations::declare_existential`): appended to the
declaration's list after its declared binders, in argument order, so the
checked signature, its `GenericSite` row, and the emitter's `param_decls`
declare it like any other binder. The elaborator keeps every `comptime if` and
`comptime for` of every function body, plain or generic
(`comptime/elab.rs:def_body`), and the one check types every body once with its
declaration's parameters left symbolic (`checker/comptime_validation.rs`): each
condition typed as a compile-time `Bool` (a generic constraint over the
parameters in scope, a concrete conformance, or a `Bool` value; a closed
condition folds to its verdict, `Checker::fold_closed_constraint`, and one over
a runtime local is the pin's "cannot use a dynamic value in 'comptime if'
condition"), each arm and loop body in its own scope, no arm assumed selected —
so a type error in an untaken arm rejects as upstream rejects it, a guard such
as `T == Int` narrows nothing, and an unused template still checks. A `rebind`
is a call of one of the library's two overloads (`std/builtin/rebind.mojo`),
whose `DestType` the call binds whatever the operand's type, exactly as
upstream does; the equality is asserted per instance by the elaborator.
`check-lifetimes` joins the arms of a `comptime if` as it does an `if`'s: a value
one arm alone destroys is abandoned, or uninitialized if used afterwards, even when
every instantiation selects that arm, as upstream
(`assets/ownership_error/comptime_if_arm_conditional_destroy.mojo`). There is
no second checker run: source validation and its tolerance for a body it could
not type (`SymbolicBoundary`) are gone, so a body with no symbolic rule is
rejected (R519).

**A variadic pack is symbolic too.** A body keyed on a pack — a `def`'s or
method's own `*Ts`, or any method of a variadic struct — is validated like any
other, whether or not it holds a `comptime` construct. The element at a
compile-time index (`args[i]`, `self.storage[i]`, `Self.Ts[i]`, a constant
index included) has the dependent type `param_list.get(Ts, i)`
(`ParamListGetAttr` behind a `ParamType`; a `comptime for`
variable is the index's binder). That type is the element's identity: it
substitutes when `Tuple.__getitem_param__[index]` is applied at `i`, renames
when one struct's pack is forwarded as another's (`Tuple[*Self.Ts]`), and
folds to the element once the pack binds to a list
(`SolvedTypes::rebound_type`). Its capabilities are read through a bounded
type-parameter view (`Checker::opaque_element`): the pack's declared bounds plus
every trait a conjunctive `conforms_to(Ts.values, Trait)` or
`Ts.all_conforms_to[Trait]()` of the enclosing declarations guarantees, and
nothing else — a struct-header conditional conformance, a disjunction, and a
`comptime if` guard license nothing, as at the pin. An element of a bound's
raw-list member (`TypeList[Trait=AnyType, T._types]()[0]`, a `ParamListGetAttr` over a
`GetWitnessAttr`) is viewed the same way, its bounds the trait the
member's declared list holds (`_MLIR.KGENParamListType[Copyable]`); at a call,
`Checker::resolve_assoc_ty` answers the substituted member read on the
concrete conformer (`Checker::answer_concrete_members`), so the element
closes. A call selected through the view records the view's bounds as its
`refined_bound` (`Checker::recorded_refined_bound`), as upstream's call on
`Ts[i]` names the element trait's `@Trait::method`: later phases see the
dependent element, which spells no bound. A type selected from a list whose
`Trait` is closed (`TypeList[Trait=AnyType, L]()[i]`, `TypeList.of[...]`,
`#kgen.param_list.get<…> : +AnyType`, an `enum` payload projection) is a
value of that trait, as upstream types the attribute `+Self.Trait`: its node's
meta-type is a `TraitType` (`list::select`, `ParamListGetAttr::get`), kept
through the constant-index and homogeneous folds and through substitution.
The view reads that trait as its bounds, and an explicit type argument so
typed is judged by the trait alone (`Checker::check_trait_typed_argument`),
whatever type it folds to; a value's type is the folded type itself. Every
list of types is typed as upstream types it, `KGENParamList[Trait]`: a type
pack's list binder (`Ts.values`) has meta-type `ParamList(Trait(bound))`,
or of its trait-valued binder for `*Ts: Tr` (the type its declaration and every
use of it hold alike), and a raw-list binder keeps its element trait. A
`param_list.get` takes its trait from its list, which
beats the read's declared `Trait` (`TypeList[Trait=AnyType, Ts.values]()[i]`
over `*Ts: Copyable` binds a `Copyable` binder at the pin), so after
substitution an element takes the substituted list's trait: a pack forwarded
to `Tuple[*Self.Ts]` keeps the forwarding pack's. An open list of plain types
bound where a trait's list is declared is typed by that slot
(`list::list_at`), at substitution (`bound_value`), at a checked
argument, and where a type argument's list is rebuilt; a raw-list argument whose
closed slot trait it does not meet is upstream's "parameter 'p' has
'KGENParamList[A]' type". Storage over an unbound
pack is a list that spreads it (`!kgen.struct`, `VariantType`, or a
`Tuple[...]` application whose one argument is the starred `ParamType`,
`variadic_list::pack_spread`); a spread beside other arguments is rejected. A
`TypeList` proposition over the pack is a `Bool` no instantiation has fixed,
so both arms of `comptime if Self.Ts.contains[T]()` check, and
`__VariantStorage` operations type from `T` without deciding membership. A
variadic struct applied to concrete types inside a validated body
(`Tuple(1, "one")`, `a == b`, `t[0]`) resolves through the same signatures
with the pack bound to the element list. An explicit construction of a user
variadic struct there (`Pair[Int, Bool](1, True)`, `Bag[T, String](x^, "tail")`)
is matched against the template's constructor with the pack bound from its
`[...]` arguments (`infer_construction`), the path a bare construction takes
once its pack is solved: a `*args: *Self.Ts` collector must take exactly the
bound elements, and the fieldwise constructor its one tuple. The public
`Tuple` alone types as the tuple it spells — bare as its display, explicit
against its element list (`infer_validated_variadic_construction`) — because
its identity is the element-by-element nominal spelling, not the template's
bound pack. A call that forwards the pack whole
(`inner(*a)`, `collect(30, *items^, tail=10)`, `self.take(*a)`, `print(*a)`)
binds the callee's own pack to the caller's (`forwarded_pack_argument`,
`bind_forwarded_pack`): the spread lands alone in a collector that is
itself a pack (`call.rs:bind_spreads`' `SpreadBinding::Whole`, `bind_spread`;
a spread beside other collected operands is `SpreadBinding::Concatenated`,
bound per segment by `bind_unpacked_segment`), every bound the callee's pack declares must hold of the
caller's, the two collectors' ownership must agree (`var` needs the `^`, a
read pack cannot be transferred), and a result naming the callee's elements
closes over the caller's pack. Where there is still no symbolic rule — a
method other than `__len__` on the pack, a spread outside a call argument —
the checker raises `TypeError::SymbolicBoundary`, which rejects the body:
there is no per-instantiation check to leave it to (R519). `docs/notes/param-expr-attributes.md` records the design.

**A SIMD lane is symbolic too.** A body keyed on a `DType` parameter, or on a
vector width naming its own parameter (`def total[dt: DType, width: Int](v:
SIMD[dt, width])`, a struct field `SIMD[Self.dt, Self.width]`), is validated
like any other. A `SIMD` application is the declared struct's
`StructType("SIMD", [dtype, length])`, which `domain::vector` reads as
typed slots (`SimdDtypeSlot`, `SimdWidthSlot`): a slot is a known dtype or
width, or the parameter expression the template names (`dtype_from_arg`,
`simd_width` in the checker). A symbolic width is the `SIMDLength` upstream's
slot holds, an `Int` width the struct value of its implicit `SIMDLength(n)`
conversion: its fields are its identity and its spelling what an `Int` binder is
solved from. The one constructor of a vector type (`lit::application::vector`)
folds a closed slot to its constant and two known slots to the canonical type,
so slot equality is type identity in the pin's normal form (`SIMD[dt, n + 1]`
is `SIMD[dt, 1 + n]`; `v.join(v)` is `SIMD[dt, SIMDLength(2 * width)]`; a guard
narrows nothing). A symbolic lane's capabilities are the SIMD surface itself,
not a trait bound: every dtype-gated operator and method is licensed over it
(the constraint is the instantiation's to check, as
upstream defers `constrained[...]`), an integer or float literal splats into it
where a concrete scalar does not (`AstType::splats_to`), and a lane fact the
checker records for lowering (a construction's dimensions,
`MlirOpKind::SimdLength`, `MlirOpKind::DtypeConstant`, a cast adjustment)
carries the slots themselves, known or symbolic; a slice's mask is known where
the width and its arguments are, and otherwise keeps the method's form, which
each instance closes. Applying a `DType`-keyed struct in a validated body
closes its `Scalar[Self.dt]` members under the application's values, to a
concrete lane or to the caller's own symbolic `dt`. A symbolic slot crosses the
waist as a register type and in `pop.simd_splat`, `pop.cast`, and
`pop.bitcast`: the parametric verifier checks its binders and kind,
`ensure-no-parameters` rejects it in an instance, and the elaborator closes it
per instance as it closes a register type. A `!pop.array`'s size slot
(`ArraySizeSlot`, `Known` or an `index`-valued `Expr` such as
`Self.size.__mlir_index__()`) follows the same rule, and so does the `index`
attribute of `pop.array_get` and `pop.array_replace`, a `Const` the elaborator
closes (`Specializer::close_index`) and checks against the instance's size
(`Specializer::check_array_index`, over `mono/gather.rs`), as the pin's pass
manager verifies an instance. A `#pop.array` attribute is
`pop::attrs::ArrayAttr`, a constant carrying its element type, so it
keeps its own meta-type in every table a constant passes through. A
`pop.simd.shuffle` mask is judged by its attribute's type, as the pin's verifier
is: a closed type must be `!pop.array<n, index>`, and an open one
(`StaticTuple[SIMDLength, n]`'s storage) is emitted as the attribute itself,
which each instance closes, lowers to its lanes, and verifies in
`mono/gather.rs`; the elaborator over the dialects runs the same checks through
the seam once an instance's rebinds are discharged
(`Specializer::check_shuffle`, `check_array_index`). `SIMD`'s
`shuffle` and `join` are declared methods that reach `pop.simd.shuffle` through
`_shuffle_list`, its mask such a `StaticTuple` parameter, and its `slice`,
`insert`, `split`, `interleave`, and `deinterleave` are declared methods over
element loops and `llvm.vector.*` intrinsics, so no lane gather keeps a
method's form across the waist. A `DType`- or lane-keyed `def`, overloaded or
not, is an ordinary generic `def` served by its template unless its body keys a
clone, its binders bound from the call's arguments, an argument's lane slots,
or the checker's inferred instantiation (`n` of `a: Box[n]`), a local
`comptime` binding of its binder (`comptime lane = dt`) an alias of the
binder's parameter expression. A struct keyed on a `DType`, a lane width, a
vector value, or a struct-typed value is an ordinary generic struct, a
generator: the executable check types its members with the binder symbolic, its
template is emitted, and `native::mono` mints each instance, folding a read of
a closed vector, struct, or tuple binder to a `Const::Value` and a field of a
struct-typed one (`StructExtractAttr`) to its constant. A `Const::Value` tuple
is the nominal `Tuple` its register's checked type names, over the private pack
storage (the shared materializer, `mojito_dialect::materialize`, which both
backends store); a tuple-typed value parameter (`g[p: Tuple[Int, Int]]`) reads
the same way. A tuple or struct value whose leaves include a `String` is the
same typed constant: each read materializes a fresh value its
consumer owns. A computed struct-typed argument (`Extent.square(4)`) is the
application `Checker::called_application` binds, which `native::mono` evaluates
(`VmBackend::evaluate`), so `Tagged[Extent.square(4)]` is not `Tagged[Extent(4,
4)]`. Every variadic struct is a generator too, `native::mono` binding its pack
per instance. The public `Tuple`, `TString`, and `Variant` are spelled element
by element (`library_names::binds_pack_elementwise`,
`declared_params::declared_pack_arguments`): `t[k]` is the template's
`__getitem_param__[k]`, and `Tuple`'s consuming members move elements out
through pointers and end the storage with `lit.ownership_mark_destroyed`.
`Variant`'s storage operations select upstream's `_get_type_index[T, *Ts]()`
(`ParamListIndexOfAttr`): the checker records it as a `kgen::memory::GepIndex` in
the operation's adjustment, the emitter carries it (`kgen.variant_create`
through `mojito.variant_take`, `Proj::Variant`), and `native::mono` closes it
per instance (`close_variant_index`), failing the instance at a `T` the pack
lacks, as upstream's `Variant._check[T]()` does. Ownership keys a symbolic
alternative as one that may be any (`Key::Variant(None)`,
`GepIndex::may_equal`), and concrete ops hold only known ones. A method
with a lane binder of its own is a generator too, instantiated per call.

**A reflected field is symbolic too.** A body reading `reflect[T]` over a
parameter — a `def`'s type parameter, or `Self` in a generic struct's method —
is validated like any other (`checker/reflection.rs`). A query over a
registered struct, at concrete or symbolic arguments, is answered from the
struct table as the elaborator answers it; a query over a subject that is still
a parameter is the attribute of its query, such as a
`StructFieldIndexByNameAttr`: `field_count()`,
`field_index[name]()`, and `len(field_names())` are compile-time `Int`s,
`is_struct()` a `Bool`, `field_names()[i]` a string literal, and a field type —
`types[i]`, `r.field_at[i].T`, `r.field["x"].T` — the dependent element
`ParamListGetAttr` over a `field_types()` list, viewed through the same bounded
type parameter a pack element is (`opaque_element`, keyed by the element's
spelling). A field type has no declared bound: `T`'s own bound says nothing
about a field, so a trait use of it is rejected until proved, and a `comptime
if conforms_to(X, A & B)` condition proves exactly those traits of exactly that
operand for the arm it guards, its failure (`not conforms_to(...)`) proves them
for every later arm of its chain, as upstream's `buildBranchAssumption` gives
each arm the negation of the earlier conditions, and a `comptime assert` of it
proves them for the rest of its block (`conformance_arm_assumptions`'
`conforms_to` atoms, pushed on the one assumption store by `assume_condition`
and `assume_arm`), which is what the pin licenses for a plain parameter, a pack
element, and a field type alike; a proof on another index, after the use, in
another loop, or in an `or` proves nothing. A value read of a query over a
parameter (`field_count()`, `is_struct()`, `field_index[name]()`,
`len(field_names())`, `field_names()[i]`) in a template-served body crosses the
waist as a `Const::Param` over its `Reflect` node, as upstream's `Reflected[T]`
methods return parameter attributes (`#kgen.struct_field_types`) its elaborator
folds; `native::mono` answers it per instance from the source struct's fields
(`InstanceContext::reflection`, `mono/evaluator.rs`), by the one policy the
checker applies to a closed subject (`kgen::param::type_value::reflection_value`), and a query with
no answer fails the instantiation. A type-name query (`name()`, `base_name()`)
crosses as the application of `StringSpan`'s `_kgen` initializer over its
`!kgen.string` answer, which mono answers from each struct's declaring module
path (`StructDeclaration::module`) and then applies. A field type never
crosses. No reflection is evaluated above the check: the elaborator keeps every
binding that spells `reflect` for the check, and only the check and
`native::mono` answer a query. The check answers a closed subject once the
struct's fields have resolved; a struct's own member over `reflect[Self]`, read
while they resolve, is the `Reflect` node mono folds, as upstream's member is
lazy. A reflected field type in a bracket argument is an `AnyType` value, which
binds only a binder asking nothing more of it.

**Module constants are parameter expressions.** The elaborator above the check
evaluates nothing: every `comptime` declaration, module or local, is kept as
written. A vector annotation converts a scalar initializer by splatting it
(`comptime ONES: SIMD[DType.int32, 4] = 1`): the check folds a module constant
at its annotation (`Checker::splat_at_annotation`), and a local binding is its
slot materialized at the annotation, as a `var`'s is. An `Int` annotation
converts an integer initializer to the `Int` it names, so the module constant's
folded value is that `Int` constant, which every compile-time read folds
with `Int`'s operators, while `ProgramConstants` still holds its number for
symbol spelling. The check builds every module constant with the one
parameter-expression builder — ahead of every declaration
(`Checker::fold_module_constant`), or in its declaration pass when the
initializer reads a declaration — and records a body's read as a
`CheckedOp::ParamConstant` (`Checker::module_constant_value`), as is a read of
a local `comptime` binding of an application, or of a field chain of one
(`comptime s = H(mk(3)).c`, upstream's `load_from_mem` of the evaluated
temporary, which runs no copy or move initializer and no destructor)
(`Checker::local_comptime_application`), which the emitter lowers as
`Const::Param` and `native::mono` folds or demands
(`docs/notes/ctfe-request-path.md` §Today, decision D3). A local binding's
statement op holds its application (`CheckedStmtOp::Comptime::denotes`), as
upstream's alias does, so it has no slot, and a nested `def` reads it without
capturing it. A constant whose initializer the check lifts (a display, a method
call) is the application `$comptime$<name>$module`, evaluated once, and is
declared ahead of the first body after which its initializer types
(`Checker::check_module_block`); no read spells its initializer. A function the
check lifts from a body (a local `comptime` application or display binding) is
`$comptime$<declaration>$c<k>`, numbered within the declaration whose body
holds it, the same in every compilation (the emitter names none of its own), so
the bundled package may hold one. A collection display (`[1, 2]`, `{"a": 1}`)
is such an application, closed or not
(`mojito_checker::checker::lifts_comptime_value`, which a module constant's
typing consults through `Checker::lifts_module_constant`), since the pin
constructs one by running its initializer; so is a `Dict[...]`/`Set[...]`
constructor call, and a local binding of either is kept for the check the same
way, and so is a call of a builtin function the check types itself (`abs(-3)`).
Any other closed constant — a scalar, a string, a `DType`, a vector, a closed
tuple or struct — is a folded attribute (`Checker.module_values`, or the
integer tables symbol spelling reads), its read a constant attribute at the
declared type, and a read of one applies nothing. The toplevel lowers no
`comptime` declaration, and the elaborator spells no module constant into a
body.

A closed compile-time value is a constant attribute of the class upstream has for
its kind. A list, a struct, a variant, or an array is an aggregate
(`mojito_dialect::kgen::param::aggregate`). A type, a trait, or a composition of
traits is a `TypeParamAttr`, the class of a type that names a parameter too, and is
constant once its type names none. A thin function's symbol is a `FuncSymbolAttr`,
part of the identity of a type that holds it, and the class a `kgen.call` holds its
callee in. A generator is a `GeneratorAttr`, whose type is computed from its body and
its parameters (both in `kgen::param::callable`). Memory is a class of `interp`:
`MemRefAttr` points into frozen slots, `PointerAttr` is an address, as the null one
is, `StoreToMemAttr` is a stored reference, and `UninitMemAttr` a removed argument,
`_REMOVED_ARG`.
What hands one over hands the attribute, a `ParamKey`, so the value never travels
without its type.
The type of a function's symbol is that of the function parameter it is bound to, and
the type of `_REMOVED_ARG` is that of the parameter it stands for. The verifier of a
function's symbol refuses a type that is no function's, and those of memory a type
that is no pointer's or reference's.
`ParameterReplacer` replaces the parts of a constant as it does any other
parameter's, by its class's `ParameterAttr::replace_sub_elements`.
An instance is keyed by its arguments at the types its parameters declare once closed
(`native::mono::unify::declared_value`), so a function's symbol, a list, or a struct
that two callers typed apart names one instance.
An `index`, `i1`, or `ui8` constant is an integer
attribute, upstream's `IntegerAttr`: Pliron's at `i1` and `ui8`
(`kgen::param::integer`), and `mojito::integer::IntegerAttr` at `index`, a type
Pliron does not have. Any other constant of lanes, an `Int`, a `Float64`, a
`Bool`, a vector, or the storage of one, is a `kgen::param::simd::SIMDAttr`,
upstream's, which holds as many values as its type has lanes, each of its dtype.
`SIMDAttr::get` picks the class of a constant of lanes from its type.
A reader that asks whether an attribute is a constant asks
`ParamKey::is_constant`, and one that reads lanes asks `as_scalar`, `as_vector`, or `lanes`. A one-lane `bool` constant is a
`Bool`, a `SIMD`, or storage by its type alone. `as_scalar` answers for all three, and
`as_vector` for the last two. What an aggregate
holds (a struct's field, an element of a list, a tuple's storage, an array, or
a variant, a frozen pointer's slot, and a `StoreToMem`'s referent) is a
`ParamKey`, a constant attribute of its own with a type of its own, as each
element of upstream's aggregates is a typed attribute. `value::nested_key` types a
constant by its value alone, and a class's verifier refuses one that holds what is
no constant.

A binder's own declaration reference (`ParamDeclRefAttr`,
`DeclaredParam::deferred`) is its read inside its declaration, the node the
declaration's own `Self` holds at the slot, or a callee binder an application
leaves open, as upstream binds it to its `#kgen.param.decl.ref`;
`DeclaredParam::leaves_open` asks whether an argument is its slot's own
reference. A struct type's slot that inference has not solved yet (an
annotation's unbound `mut=`, a callee's `mut=` binder before its call decides
it) is a different node, `UnknownAttr` (`DeclaredParam::unsolved`),
upstream's `?`: it names no binder, so it is never a
declaration's own read, and two of one meta-type are one node, as two unbound
origins are. Every reader asks `ParamKey::isa::<UnknownAttr>` for it; no
emitted type holds one, and the ops' verifiers' scope rule and call check
reject one as they reject a hole.

A type's value argument (`PayloadTyArg::Val`) holds a `ParamKey`, a closed value
or a residual expression alike, as upstream's type parameter is one typed
attribute.

### Types

A type is a Pliron type of the dialects, held by its handle (`TypeHandle`), as
upstream's is an `mlir::Type`. A process has one form of a type, a parameter
expression, a compile-time value, and an origin, so no phase converts one:

- The context uniques every type and attribute, whichever phase builds it. So
  `==` compares two handles, a clone copies one, and a nested type holds each
  level once.
- `mojito_checked::ast_type::AstType` is the check's view of a handle,
  upstream's `ASTType`: the queries that ask of the type alone, each over the
  dialects' own rule. It holds nothing beside the handle.
- An application of a declared struct is built by `lit::application`, which
  folds a spelling into its one canonical form (a pointer's `mut` and origin, a
  vector's closed slots, a literal's value).
- `Int`, `UInt`, and `Float64` are no types of their own: as upstream's
  `Scalar[DType.int]`, `Scalar[DType.uint]`, and `Scalar[DType.float64]`
  aliases are, each is the width-one `SIMD` struct application of its dtype
  (`named_types::{int, uint, float64}` build them), displayed by its alias name
  (`Dtype::repr_alias`). Below the waist a width-one `int`, `uint`, or `float64`
  value keeps its host scalar form (Pliron's `ScalarTy`); that is a value
  encoding, not a type, and its constant is a `SIMDAttr` as any vector's is: both
  backends serve a lane method or lane subscript on it as on any one-lane
  vector (the VM's `Shape`, `machine/lanes.rs`). Above the waist the three keep
  a scalar operator path behind one predicate (`AstType::has_host_scalar_value`)
  for their `**` and literal materialization; below it, their `pop.cmp` defines
  a `Bool` directly, so `canonicalize` folds away the `Bool` creation that ends
  their inlined `__bool__`, where any other vector's comparison keeps it.
- A rule that must look past sugar compares by structure instead
  (`kgen::param::order::{same_type, same_lowered}`): `same_type` leaves out what
  only shows the reader the source, and `same_lowered` also what `LowerLIT`
  erases.

### Parameter Expressions

A value argument such as the `n + 1` of `Buf[n + 1]` is a typed, immutable,
canonical node: an attribute class that is a
`mojito_dialect::kgen::attr_interfaces::ParameterAttr`, as upstream's are, held
by its uniqued handle `ParamKey` and built only by the canonicalizing
constructors of `kgen::param`. A reference to a parameter (`ParamDeclRefAttr`,
`ParamIndexRefAttr`) and an unknown value (`UnknownAttr`, `HoleAttr`) have
classes of their own, and so do the expressions over a parameter list
(`ParamListAttr`, `ParamListSizeAttr`, `ParamListGetAttr`,
`ParamListTabulateAttr`, `ParamListConcatAttr`, and the three questions of a
pack upstream has no class for). An operator is a `ParamOperatorAttr`,
upstream's `#kgen.param.expr`, over an opcode (`ParamOp`), its operands, and its
type. A compile-time application is its opcode `apply`, whose first operand is
the callee's symbol, typed as the function applied. The equality of two types or
values is a `ParamIdenticalAttr`. A cast to or from an MLIR builtin type, a
splat, a stored compile-time value (`interp::StoreToMemAttr`), and the `pop`
attributes of a string, a dtype, a literal, a negation, a difference, a
reduction, and an array (`pop::attrs`) have a class each, as upstream does. The
arithmetic and the comparisons of two `!pop` literals are four classes, each with
a kind of `pop::enums`, so no `ParamOperatorAttr` has a literal operand: an
operator over a literal of any value applies its struct's dunder, whose body is
one of the four. The difference of two signed integers is the sum
`lhs + rhs * -1`, and any other is a `SIMDSubAttr`. A comparison of two values is a
`Bool`, and the same opcode over two `!kgen.simd` storages is the mask of their
lanes, whose `!=` is `xor(eq(x, y), true)`. One given its type apart from
its operands, such as a cast, holds it as its own type. A type that names a
parameter is a `TypeParamAttr`, a struct value a `lit::attrs::LITStructAttr`, the
read of a struct's field a `StructExtractAttr`, a generator bound to some of its
parameters a `BindParamsAttr`, and a conformance a `TypeConformsToTraitAttr`
(`kgen::param::type_attrs`). Each reflection query is a class too: a field count
is the `ParamListSizeAttr` of a `StructFieldTypesAttr`. A type's member is a
`GetWitnessAttr`, the class a `kgen.call_param`'s callee is too. An origin
(`lit::origin`, `mojito::origin`) and a constant are classes of their kinds. A class answers for its operands, its
replacement, its place in the order, and its display. Two
expressions the front end can prove equal are the same node, so type equality
over value arguments is decided before any value is supplied. A value
parameter's default, a conditional callable default's condition, and a
dependent type (`ParamType`) are the same nodes; there is no second expression
tree.

- The context uniques a node (§Types), so equality never compares two nodes'
  structure.
- The normal form is no stronger than the pinned Mojo's: integer `+`, binary
  `-`, and `*` are a sum of products, a left shift by a constant is a
  multiplication, and unary `-`, `//`, `%`, and `**` are opaque atoms.
- A `//`, `%`, or `**` over a `SIMD` value is the application of its dunder,
  which is not builtin (`operator::applies_dunder`, R3804). Replacement (type
  identity) re-folds every operator and leaves an application as written.
  Evaluation (a default, a dependent index, native monomorphization) runs it.
  The pin draws the same line.
- A reference is owned by its declaration (`ParamId { owner, slot }`), so
  same-spelled parameters of unrelated declarations differ and a `$` clone
  shares its template's. An overloaded module-level `def` is owned by its
  declaration-relative owner (`symbol::declaration_owner`, `tally@decl1`: its
  position among the module's `def`s of that name), fixed before its signature
  is typed, as upstream names a generator's parameters by their declaration, so
  two overloads of one name never share a binder and the signature is typed
  once. The checker then spells the symbol the emitter names it by
  (`tally$ov$…`) from the typed signature, by the key a call to it spells
  (`callable_lowered_name`); the symbol names the declaration, never its
  binders. An overloaded struct method is owned the same way, by
  `Box.pick@decl2`, its index among its struct's methods
  (`Checker::method_binder_owner`, a `$` clone sharing its template's): the
  check spells its symbol (`Box.pick$ov$…`) once from the method's typed
  `MethodSig` (`register_struct_method_signatures`, `method_lowered_name`),
  records it per `GenericSite::Method`, and the checked builder declares the
  method under it. A reader selecting a declaration's own binders among its
  struct's tests `symbol::owns_binder`, which accepts the symbol itself or the
  declaration owner of the overload base it qualifies. A packaged method is
  named by its package build's check and imported with its
  `MethodSig::overload`, never from its body, which a packaged declaration does
  not carry. The lowered symbol spells the method's own binders with their
  bounds (`First.pick$ov$T$Copyable$Int`), a callable bound
  (`F$Callable$def…`), and a `Some[Trait]` parameter's declared binder
  (`Some$u5B$Writer$u5D$$Writer`) exactly as the checker's `ParamType`
  spells a call's selected overload, so the symbol a call names is the one the
  emitter declares. The checker and the elaborator (`comptime/params.rs`,
  `elaborated_binder`, which classifies with no method owner) both number a
  binder by `TypeParam::binder_slot` — its position with the erased
  `Origin`/`OriginSet` parameters and their mutability binders skipped — so one
  binder has one id in both. A trait requirement is owned by `Trait.method`,
  or, overloaded, by its declaration owner (`Picker.pick@decl0`) and named by
  the symbol `method_lowered_name` spells from its typed `MethodSig`
  (`Picker.pick$ov$T$Copyable`), as a struct method is: `OverloadSets` counts
  requirements as it counts struct methods. That symbol names its default's
  member (`DefaultShape::member`); a default's identity is its declaration's
  position among its trait's methods (`DefaultShape::declared_at`), and a
  conformer's wrapper builds its forwarding body when it registers, once its
  trait has named the member. A compile-time-applicable entry's binders are
  owned declaration-relatively (`symbol::applicable_owner`), and an overloaded
  entry is named when its signature classifies, from that signature, and
  recorded for its registration to read. A type binder is the same identity:
  a declaration carries its `id`, a `ParamType` compares by it, and what a use
  binds types to (`SolvedTypes`) is keyed by it; an anonymous
  callable contract owns its binders by position, as upstream's signature holds
  its `#kgen.param.index.ref<depth, index>`: a binder is the slot
  `ParamId::signature_slot(0, index)`, and a type nested in the contract names
  it a depth further out for each signature between. The list opens under an
  owner of its own while it is read, and `ParamList::closed_over` closes it
  over the slots, so two contracts spelled alike are one type wherever they
  are written. A binder's name, default, and passing kind stay part of the
  type, and so does the location of a `where` clause, as at the pin;
  `contract_identity` (`kgen/param/generator.rs`) drops them for a conformance,
  by which contracts differing only in spelling are
  one identity and a trait witness may spell its binder as it likes. A `where`
  operand and a callable default's parameter are `ParamRef`s as well:
  `compile_where_clause` reads an operand through the one builder, so a binder
  of an open scope is its reference and a name that is no parameter (a runtime
  local, an unknown name) is the builder's error at the declaration, as
  upstream's parameter emitter rejects it; a pack receiver is likewise its
  binder, read as the condition is emitted, so no operand is bound later by
  spelling; and a clause is judged under a `ConstraintEnvironment` keyed by
  `ParamId`. A member's clause reaches its struct's parameters only as
  `Self.X`: a bare one is upstream's `UnqualifiedStructParam`, never a late
  bind by spelling. A default's wrapper or a synthesized member (`copy`,
  `__eq__`, `__hash__`, gated by `MethodProvenance::SynthesizedDefault`) is as
  available as the conformance reaching it: its availability is that
  conformance's header condition as the header compiled it
  (`Checker::conformance_availability`), never the condition's syntax re-read
  in the member. A method's clauses compile once, at its signature, and its
  body reads them from `MethodSig::availability`. A function's, method's, or
  trait requirement's clauses compile inside `in_signature_scope` after its
  arguments, as upstream's `Signatures.cpp` emits them, so a clause reads an
  argument (`where x.dtype.is_floating_point()`) through its type. A
  parameterized `comptime` member's clause (a struct's witness or a trait's
  requirement) compiles with the member's own binders open
  (`Checker::member_clauses`), and a conformance check restates the
  requirement's clause over the witness's binders slot by slot
  (`rebind_slots`). A deferred slot (the binder's own declaration reference,
  `DeclaredParam::deferred`) carries the `ParamRef` of the binder whose slot it
  fills, taken from the declaration at each site the checker builds one, so the
  Tuple closedness check (`ClosingBinders`) counts it as bound only by that
  binder. A question about a pack (`ParamListSizeAttr` and the `mojito.param_list_*`
  classes) takes its pack as an operand, as upstream's `#kgen.param_list.size`
  and `TypeList` queries do: the pack binder's
  `DeclRef` in a template, the list a substitution bound it to after one
  (`ParameterEvaluator::rebound_param` substitutes it like any operand). So
  `ClosingBinders` is keyed by binder identity alone, and `inline-parametric`
  keeps a test's `Bool` value over a callee pack it binds; the elaborator
  decides the query over the closed list (`Specializer::decides`).
- `kgen::param::arithmetic` holds the scalar and lane arithmetic of the
  compile-time operators, and `kgen::param::scalar` the operators over it, which
  the check and the elaborator both fold through. The arithmetic of a machine
  integer is over an `IntDomain` and of a truth over a `BoolDomain`
  (`kgen::param::domain`), so one rule serves each width and each encoding.
- Two operands of a commutative operator are ordered by their structure
  (`kgen::param::order`), never by their printed text.

`docs/notes/param-expr-attributes.md` is the design record, with the pin
evidence behind each rule.

The implemented forms are:

- `comptime NAME = expr`: evaluates `expr` immediately, records the result in
  the compile-time environment, and keeps a folded declaration whose value is a
  literal.
- `comptime if`: evaluates each condition as a compile-time `Bool` and keeps
  only the selected branch. The dropped branches were already checked by
  source validation, so elimination hides no type error; a dropped branch's
  compile-time evaluation failure (a `comptime k = 1 // 0` there) is not
  an error, as upstream.
- `comptime for`: evaluates the iterable as either `range(...)` or a
  compile-time tuple/list, substitutes the loop variable with a literal, and
  splices a fresh elaborated copy of the loop body for each element. A
  zero-step range has no elements in both this direct evaluator and the
  VM-backed CTFE path; the shared loop predicate simply never enters.
- CTFE calls: a compile-time expression may call a pure top-level `def`,
  including value-parameterized helpers and helpers whose type parameters are
  used only for compile-time facts. The elaborator clones the needed helper
  call graph, folds compile-time-only operations such as a type comparison (`T
  == U`) and `T.size` out of the cloned bodies, and executes the resulting
  helper through the emitter, the ops, and the register VM in compile-time mode.
- Materialization: module-level `comptime` constants are inlined as runtime
  literals into later code, so a function can use a constant computed at module
  elaboration time.

Generic `def` templates monomorphize in two classes sharing one worklist,
mangling, and clone generator. A **comptime-class** template (a `comptime
if`/`for` body, or a type pack) must specialize at every reference: resolution
failure is an error, and the template is replaced by its clones (a dead
template is dropped unchecked). A `rebind` keys nothing: it is a call of the
library's by-value or `ref` overload, which the first `inline-parametric` run
splices, so the template carries the overload's `kgen.rebind` into the ops as a
value rebind (`kgen.rebind`), of the value or of the `!lit.ref` the `ref`
overload rebinds; a refinement rebind is a value rebind or a place's
`Proj::Rebind` step typed at the target. The elaborator judges each one against
the type it applies to per instance once its `comptime if`s are decided and
erases it, as upstream's `processRebindOp` does
(`mojito_dialect::transforms::rebinds::discharge_rebinds`, by
`Specializer::rebind_types_agree`, `mono/rebind.rs`), failing the instance with
a `MonoErrorKind::Instantiation` error on a mismatch. A value rebind's result
is its operand's register, retyped at the rebind's type when rebinds alone read
it, all at one type (several where `cse` merged their operands' identical
`kgen.struct_create`s); a retyped root a `kgen.struct_create` or
`lit.ref.pack.create` defines passes each element reference as its
`!kgen.pointer`, as `LowerLIT` lowers `lit.ref.pack.create`; a rebind of a
`const` other ops read too, as the folder's one constant per value is, becomes
that constant at the rebind's type, as `kgen.rebind` folds over a constant
attribute (R1256). A field reference at a symbolic index
(`reflect[T].field_ref[i](s)` in a `comptime for`) is a place's `Proj::FieldAt`
step, upstream's index-form `lit.ref.struct.ger`, which the elaborator closes
to the field's `Proj::Field` per instance. A body `lower-memory` lowers before
the elaborator carries each step as `LowerLIT` lowers it (R2880): a
`Proj::Rebind` step is a `kgen.rebind` of the step's `!kgen.pointer`, which
`discharge_rebinds` judges by its pointees (`verify::rebound_types`) and
erases, or makes a `pop.pointer.bitcast` when `LowerLIT` still types the
pointees apart (`View[True, o]` and `View[False, o]`), since the accesses
through it read the storage at the rebind's type; a value rebind's retyped root
a `pop.load` defines likewise loads through its address bitcast to the new
type. A value rebind of two `!lit.ref`s, which the body of upstream's `ref`
overload of `rebind` spells, is judged by their referents, the pointees of the
`!kgen.pointer`s `LowerLIT` lowers both to, and where `LowerLIT` types the
referents apart it becomes the `pop.pointer.bitcast` of the reference's
address, converted back to the result reference. A `Proj::FieldAt` step is a
`kgen.struct.gep` whose `GepIndex` is the step's parameter, which
substitution closes to a known index; a `Variant` step at a parameter
alternative is likewise a `pop.variant.bitcast` at its `GepIndex`.
Every generic `def` is a template, whatever its binders — type parameters,
scalar or aggregate value parameters, type packs, and value packs alike: a
`comptime if`, a `comptime for`, and a `rebind` stay in the template whatever
they read, the elaborator decides them per instance, and every call of a
generic `def` named once reaches its template, inferred or explicit, while an
overloaded generic name is the checker's to select among, each declaration
served by its own template. Nothing above the waist clones a `def` or replays a
recorded instantiation; the checker enforces each parameter's declared trait
bounds at the call, and the template's own check holds whether or not anything
instantiates it, since what a parametric body demands of its own parameters is
a fact about the template.

A method with compile-time parameters of its own is a generator, as in the pin:
its binders are its struct's followed by its own, its template is emitted, and
the elaborator instantiates it per call. The checker records each call's solved
arguments on its op (`CheckedCallee::instantiated_args`, a literal argument at
its own type, as a `def`'s), the emitter carries them on the call
(`instantiated_args`, beside the inferred value parameters passed as named
arguments), and the elaborator binds the method's own binders from them and its
struct's from the receiver. That covers a non-generic struct's method, a
generic struct's instance, a static, a generic constructor (a construction the
elaborator respells to the constructor's instance), a method keyed on its own
`DType` or lane binder (the checker closes the binder in the call's result
type), and a body whose `comptime if` or `comptime for` reads only its own
binders, which the elaborator keeps in the template
(`comptime/elab.rs:def_body`) and decides per call. The elaborator finds what
such a body reaches from its generator. A construction's bracket list is its
type's alone, as upstream reads `T[ps](…)` as `T[ps].__init__(…)`: the
initializer's own parameters, explicit (`T[ps].__init__[ks](…)`) or inferred,
reach the ops only in the construction's recorded instantiation.

A method keyed on a type pack of its own is served the same way: its template
body keeps the pack (`comptime/elab.rs:def_body`), and the call's solved pack
binds it below the emitter. No method mints an AST clone, per call or per
instance: every `comptime for` a method's body holds is kept in its template
(`comptime/elab.rs:elaborated_stmt`), its sequence and the bindings its body
declares evaluated per instance below the emitter (the iterable's `__iter__()`
thunk for a loop, an R7 request for a binding). The elaborator above the check
evaluates nothing, so no method body fails there. A template-served body fails
as the pin's `function instantiation failed`, a `MonoErrorKind::Instantiation`
error reported only where the program reaches an instance, where a parameter
constant its instance reaches cannot be computed (`comptime q = [1, 2][i]` past
the display): an unrolled iteration's failure waits until branch selection has
pruned the arms the instance never takes, and fails the instance only once it
reaches the constant. A member of a vector- or struct-keyed specialization that
its template serves keeps its own binders and mints no clone, as a non-generic
struct's method does. In the checker, `instantiate_method_generics` resolves an
inferred pack's variadic element to the heterogeneous `RuntimePack` so each
overflow argument scores and converts against its own element.

Temporaries borrow for their statement through three anchors. A temporary
receiver of a `ref[self]`-returning method is materialized like a temporary
bound to a `ref` parameter (`argument_reference_actual`, which lends the rvalue
immutably, before and after its slot is materialized, as the pin's
`Span(List(…))` is `mut=False`; a `ref` binding's
`materialized_reference_actual` owns it mutably; both record the slot as
`ValueUse::materialized_temporary` whatever other operation the occurrence
carries; the seal wraps the occurrence's value, under any conversion of it, in
an `ImplicitOp::MaterializeTemporary { owner, mutable }` node, upstream's
temporary held in a slot for as long as its borrower lives, and the emitter's
handle of that node is its operand's holding the slot, `Node::materialized`; a
borrow, a copy, and a compile-time initializer's uncopied load of a value are
such use nodes too, `ImplicitOp::{Borrow, Copy, LoadNoCopy}` over the slot when
there is one, which the handle carries as `Node::uses` for the consumer to
apply, and so is how a call passes an argument, `ImplicitOp::{Retain, Read,
Consume}`, read as `Node::{retains_place, reads_in_place, reads_by_value,
consumes_by_value}`), and `lower_call_receiver` stores it in its storage so the
result handle roots at real frame storage. Every anchor binds the storage
`Emitter::temporary_slot` (`mojito-emit/src/calls.rs`) picks: a memory-only
temporary's one call-result slot, as upstream's borrowers all sit on its
`__call_result_tmp__`, and a register-passable one's own hidden slot (`$mat_r`,
`$arg_loan_r`, `$view_recv_r`, `$conv_view_r`), upstream's `anonymous`
materialization; the anchor's `mojito.loans_establish` goes on that storage.
The slot establishes the temporary's own loans
(`aggregate_borrows_unmaterialized`, the loan funnel without the slot's
self-loan), so storage a materialized view borrows outlives every borrower of
the slot (`it.peek_next().value()`). A value a subscript's accessor returned
lends only what its own type borrows, never the receiver it was read from
(`retains`), and a `var self` call takes a loan-carrying receiver out of its
slot, which then does not destroy it (`anchored_receiver`). A conditional's
result slot, which each arm moves into as upstream emits an arm into its
destination buffer, holds each arm's loans, and the conditional lends their
union. The slot is lent with the capability the borrow that forced the
materialization needs, which `MaterializedTemporary::mutable` records:
materializing changes where the storage lives, never what the loan permits, so
a read receiver's two views coexist exactly as they would over a named local. A
borrow of a field chain over an owned temporary (`V(1).xs` at `__getitem__`'s
`ref self`, `mk().name.codepoints()`, `items(W(mk()).v)`) materializes the
chain's root, never the field, and lends the field's projection inside it
(`Checker::materialize_borrow_place` over `temporary_field_chain`), as
upstream's `!lit.ref` field projection of an rvalue: the emitter's
`reference_result_place` projects the field off `temporary_root_place`, so the
temporary lives as long as the borrower. A subscript view temporary (one whose
callee records a `view_result`) in any argument list or operator operand
anchors in `$arg_loan_r` like a loan-carrying call temporary in a plain call —
no consumer channel retains it, so the anchor never duplicates a loan. An
operator's operands anchor under the operator call's own permission, so `s.rstrip() == "ab"` keeps `s` alive through the
dunder. The builtin `String(view)` conversion lets its arguments anchor like a
plain call, because its result is a fresh owned string carrying no loans, and a
call temporary at a place-retaining argument slot, which has no place to
retain, anchors through the same `Emitter::anchor` decision. A binding's
argument anchors stay live through its store. A call assigned over the place
its argument borrows (`head = f(head[byte=1:4])`) builds its result in a
temporary, unless the result cannot be moved. An argument anchored inside
an expression region (an `or`/`and` operand, a ternary arm, a comparison chain
link, a comprehension body) ends in that region (`Emitter::in_region`), as
upstream's temporary dies in the region that makes it. A tuple unpack gives
every loan-carrying element (`CheckedTupleUnpackElement::carries_loans`) the
unpacked value's loans, as binding the whole value would. A discarded reference
result (an expression statement, `_ = e`) is not a value read: neither
statement asks it for a copy. On the VM, the
`$write_formatted` and `$write_repr_formatted` primitives call the writer's
`write_string` with the caller frame mirrored so a nested frame can read a
pointer into the caller. The empty-subscript store `p[] = v` types the pointer
as a value read and gates on the pointer origin's mutability alone, so a plain
`self` method writes through a `Pointer[T, Origin[mut=True]]` field as upstream
does.

A scalar `range(...)` the checker selects (`Checker::infer_scalar_range`,
once no `Int` overload matches) is spelled in the same check as the
construction of the linked range struct at the inferred dtype
(`_ZeroStartingRange[DType.int32](…)`), a spelled construction
(`NodeFacts::spelled_construction`) on the call typed as any generic construction, which the checked arena
holds in the call's place (the call's node operand is the
construction) as they do an initializer list or a t-string.

`Compiler::compile_linked` elaborates once and checks once (since 2026-10-08):
no check feeds a second elaboration, and the instances a program needs are
found below the waist by the elaborator's worklist from the entry roots.
Nothing is cloned above the check: every generic `def`, struct, and method is a
template the one check infers once, with its parameters symbolic, and the
elaborator instantiates below the emitter.

Methods with their own compile-time parameters (`def isa[T: AnyType](self)`, a
constructor `__init__[T: AnyType, //, F: def() -> T](out self, *, init_with:
F)`) are served by their templates. The checker's method paths record the
call's declaration-order arguments on its node (an infer-only `T` also solves
through a callable-bounded sibling's contract), the emitter carries them on the
call, and the elaborator instantiates the template's generator per call. A call
whose arguments stay symbolic (inside a generic body) is instantiated where the
body's own instance is.

An *ordinary* generic struct (`struct Optional[T: AnyType]`, every parameter a
plain type parameter) keeps its template in the program — checked once with `T`
as `ParamType` (Mojo's generic pre-check). A method with no compile-time
construct in its body is a generator: its template's ops serves every instance,
and the elaborator closes its parameter uses for both backends, so nothing is
cloned, checked, or derived per instance. What the elaborator resolves there is
what the instance's own check used to: the witness of an operator or a bound
call, a `!=` served by a negated `__eq__`, the `Bool` conversion of a
sized-scalar comparison, an arity-keyed variadic constructor, and the struct's
parameters of a static call, which the emitter records on the call as its
spelled receiver type (`Pair[Self.U].count()`).

A `comptime if` or a `comptime for` over the struct's parameters stays in the
template, as a generic `def`'s does: the elaborator's struct walk keeps every
method body's `comptime` constructs as written, reading the struct's type packs
as `Self.`-qualified names (`comptime/elab.rs:def_body`), so the elaborator
decides the branch and unrolls the loop per instance; a `rebind`, a nested
`def`, and a lambda stay too. No method mints a per-instantiation clone,
whatever its body holds or reaches. A type name over the struct's parameters
(`_unqualified_type_name[Self.T]()`) is a reflection query, which the
elaborator answers from the substituted type. A plain trait-bound generic `def`
keeps its template at every closed call, inferred or explicit
(`Elab::template_serves_def`): it mints a clone only where it carries a value
parameter its template does not serve, and a clone at a loan-carrying argument
is spelled over clone origin binders. The emitter records the compile-time
arguments the checker solved on the call, so the elaborator binds a type
parameter no runtime parameter or result spells (`bytes[Int]()`); an associated
type the signature does not spell (`C.Element` as a loop variable's type) is
solved from its struct op's associated types (`StructTypes::associated`) once `C` is bound, and a
parameterized one (`C.IteratorType[origin_of(xs)]`, a split loop iterator's
type) from its parameterized ones (`StructTypes::parameterized`); `inline-parametric` reads the same
rows to close a projection its substitution made concrete. The elaborator finds
the closed instances a template body reaches (`Box[List[Self.T]]`),
transitively, and resolves a call or subscript through a bound at a struct
instance to the member its template's witness table records for the requirement
(`Specializer::witness`), as upstream's specialization folds
`#kgen.get_witness`; a struct recording none is an elaboration error, and no
dispatch name is composed. Copying, moving, destruction, and the by-name
dispatches the backends perform on a runtime struct name (a writer's
`write_string` under `$write_formatted`, and `len`/`abs`/`Bool`/ `Int` and the
prefix operators through their dunders) select the method by the instance
struct the elaborator built.

Under the production compiler, the erased-dispatch machinery
(`__trait_dispatch.*` requirement symbols, which the elaborator resolves
through witness tables, and the `CopyIteratorReference` result adapter) is
therefore reachable only through retained-template residue: function
values/indirect calls, overloaded generic names, generic methods,
comptime-class inferred calls, open instantiations, conflicting unrolled
occurrences, and abstract-body pre-checks. A call through a bound is held to
its requirement by the calls' verifier (`kgen/call/verify.rs`), its iterator
result adapter and callable contract among what it checks.

The important distinction is that the elaborator above the check owns only
declaration normalization and AST spelling, while every compile-time evaluation
goes through the check's parameter expressions and the elaborator and VM below
it: `crates/mojito-comptime` holds no expression evaluator.

### Compile-Time Calls

Nothing is evaluated above the check: the elaborator there holds no evaluator
and no type resolver, as upstream evaluates parameter expressions only in its
elaborator, after sema. A compile-time position that applies a callable — a
local `comptime` binding, a `comptime if` condition, a `comptime for` bound or
sequence, a `comptime(e)` or `materialize[...]()` operand, a module constant's
initializer — is bound by the check as a parameter expression (an `Apply` of
the callee, or of a function the check names for a general expression, which
the emitter lifts, `mojito_emit::comptime_thunks::ComptimeThunks`), and
served by the elaborator, which runs the instance's reference closure as
`kgen.func` ops on the VM (`Specializer::demand_application`,
`Backend::load_fragment`, `VmBackend::evaluate`). A closed value is the check's
too: a crossing (`materialize[X]()`, `comptime(e)`) is the parameter value of
its operand, `conforms_to(T, Tr)` a `Bool` parameter value
(`Checker::conformance_query`, a `Conforms` node mono decides per instance),
`len` of a compile-time `TypeList` value its length query, and a construction
through a struct's type member (`S.Of[Int]()`, `ParameterList.of[4, 5]()`) the
construction of the type the member names
(`Checker::infer_type_member_construction`, a spelled construction). An invoked
lambda in a lifted initializer is the lifted thunk's nested declaration
(`ClosureScope::of_expression`).

The program the elaborator runs is the one the backends run: a body learns it
is interpreted only through upstream's `__is_run_in_comptime_interpreter`,
`kgen.is_run_in_comptime_interpreter`, which the VM answers per run (`True`
while it runs under CTFE fuel) and a native backend writes as `False`. It is a
run-time value, so no pass folds it and no compile-time position reads it
(`reads_compile_time_alone` is false over it). Upstream's op declares no memory
effects, so MLIR reads it as having any (`Effects::ANY`), and neither
`canonicalize` nor `cse` nor `hoist-trivial-invariants` erases, merges, or
moves it.

### Fuel

In this codebase, **fuel** means a compile-time step budget. It is not a
runtime performance mechanism and not user-visible gas. The budget is one fixed
quota per compilation (`mojito_vm::crossing::CTFE_FUEL`, `Specializer.fuel`),
burned by the elaborator for `comptime for` unrolling and for every function it
runs on the VM (`VmBackend::evaluate`). If the budget reaches zero, elaboration
fails with a quota error.

The goal is to prevent compile-time execution from hanging the compiler. A bad
`while True` in a compile-time function or an enormous generated loop should
fail deterministically instead of making compilation unbounded. This is
similar in spirit to Zig's compile-time branch quota, though mojito keeps the
mechanism small and fixed for now.

### Checker Interaction

The checker owns compile-time typing: value-parameter positions such as
SIMD widths, the constant folder for closed `Int` expressions
(`fold_ct_expr`), the constraint compiler, and the parameter expressions every
compile-time read denotes. The elaborator runs before it and folds no
value: every `comptime` declaration reaches the check as written, and
every compile-time fact crosses the check as a parameter expression, as
upstream's sema hands its elaborator parameter expressions alone.

`DeclExtra::Value` retains its declared checked type and optional compile-time
default, a `ParamKey`. `DeclExtra::Origin` is an origin parameter (`o:
Origin[mut=m]`, `o: OriginSet`) declared in place, as upstream's list declares
it, its `OriginMutSlot` naming the sibling `Bool` binder its `mut=` binds, a
fixed value, or a set. Every binder's `ParamId` slot is its declared position,
origin parameters counted. A struct's list in the check (`StructInfo::params`,
the struct's `GenericSite`), a function's or callable type's
(its generator, the function's `GenericSite`), and a method's
(`MethodSig::declared`, its `GenericSite`) hold the origin binders. A function
with any binder, origins included, is typed by a generator over that list, as
upstream's is, and so is a callable type with any binder
(`lower_anonymous_callable_type`); a function value whose open binders are
origins alone (a reference, or a partial binding leaving them `_`) is a runtime
value of the generator over them (`DeclaredParams::first_unbound`), so a
runtime parameter may declare one and each call through it binds them in the
one solve. Elaboration erases those origins, as it erases every origin: an
instance holds the generator's signature as a `FuncType` (`mono::close_type`),
and an indirect call through it keeps no compile-time metadata. Every parameter
list the emitter lowers holds the whole list too: a function's and method's
(`CheckedSignature::parameters`), a struct row, an initializer's struct prefix,
and a synthesized member's. A body's value scope binds every value binder of
the whole list, an origin's `mut=` binder included
(`Checker::declare_value_parameters`), as upstream's body reads it; the rest of
a body's scope (`Checker::classify_params`, and what a nested body is applied
to in `closure_uses`) is the argument
view (`DeclaredParams::argument_view`), which leaves out the origin binders and
their `mut=` binders, because an instance carries its origins as a tail (a
call's recorded application holds the whole list, and a construction's struct
prefix is the constructed instance's own arguments,
`Checker::constructed_prefix`). The elaborator keys an instance on the `mut=`
binders its body (or a body nested in it) reads beside the argument view's
(`Specializer::mutability_arguments`, `nested_bindings`), and
`remove-unused-params` removes an unread one (`candidate_parameters`,
`mojito_dialect::parameter_reads`), so only a body that reads one has an
instance per mutability. Code that aligns a declaration's binders with its
arguments reads that view, `DeclaredParams::argument_view`: the check, the
verifiers, the passes, and the elaborator alike. A
lowered call's `param_decls` (a method call's, an indirect call's, a
subscript's, and the selected contract's `CheckedCallContract::param_decls`) is
the generator of the callee's whole declared list, and an explicit origin
argument is an erased
`CallParamArg` named by its origin binder; the call's `instantiated_args` hold a
value for every parameter of that list, as upstream's call holds an attribute
for each: the check records each origin binder's solved origin and each `mut=`
binder's mutability in place (`Checker::declared_call_arguments`; a raw binder a
sibling's declared `_mlir_origin=` names, as every origin binder's implicit
`$_mlir_origin_o`, takes that sibling's origin,
`DeclaredParams::raw_origin_source`, as upstream infers it from `o`'s type), a
construction's struct origins from the instance it builds (a struct's raw binder
at its sibling's origin there too, and in every placed instance and `Self`,
`DeclaredParams::place_raw_origins`), an implicit conversion's struct prefix from the
instance its constructor builds (its refined `out self` under the own solution,
a view source's place, a `mut=` slot the target leaves open at the mutability
the source lends, `Checker::conversion_constructed`), a converted default's the
application its conversion recorded
(`ArgDefaultPayload::Construct`'s `arguments`), which each call substitutes its
bindings into, a mutability the caller's binders decide as a read of that
binder, an implicit one (its receiver's or a bare `ref` parameter's `x_is_mut`)
included (`boolean::mutability_read`), as upstream's call reads the caller's
implicit `self_is_mut` (the instance type keeps the callee's own deferred
binder), and a call the emitter synthesizes from an instance type takes that
instance's arguments, one per struct parameter, before its constructor's own
(`lifecycle_rules::constructor_call_arguments`). The verifier rejects a call whose
solved arguments bind any other list (`kgen/call/verify.rs`, over `kgen.call`,
`mojito.call_method`, a `def[...]` bound's call, a checker-instantiated
`kgen.call_indirect`, and a subscript's): a call to a generic callee carries one
argument per declared binder, an empty application included, and a call naming
an instance, which declares none, carries none. Each top-level argument is
closed or open only over the caller's own binders: the rule rejects an
`origin_unbound` slot, since the elaborator substitutes none, a `__copyinit__`
or `__moveinit__` call's application included. An unbound origin nested in an
argument's own type (`type_facts::nests_unbound_origin`, `T = Span[False, Int,
_]`) is rejected the same way, one finding per argument with its own message
("leaves a placeholder (kind) nested in its compile-time argument `T`"), since
the substitution closes it no more than a top-level one. A binder the
application leaves undecided is the callee's own declaration reference, which
names no binder of the caller's, so `verify-parameters`
(`transforms/verify_parameters.rs`) reports it, top-level or nested, and so it
does a struct's or associated member's own `mut=` binder anywhere outside its
declaration: every type the check emits decides each of its parameters, as
upstream's does, so inside the declaration that reference is the binder's own
read (`Self.mut`). An unsolved slot (`UnknownAttr`) is reported
anywhere, as a hole is. An argument whose view conversion the solve's type
binders decide (`List[Int]` at `elems: Span[T, _]`) and a compile-time argument
a conversion builds (a list display at `Span[Scalar[dtype], _]`, over
compile-time memory's origin, `StaticOriginAttr`, upstream's
`ComptimeOrigin`, R899) solve the origin binders their parameter's type names
from the converted value's type, as upstream unifies the parameter with the
converted value: `Checker::resolve_call_params` solves again over it, each
argument's expression beside its pattern. A subscript is a call of its accessor:
its contract's application comes from the checked contract, and a tuple
destructuring's element read records the element's index as its accessor's
argument (`Checker::tuple_unpack_plan`). A display spelled as its constructor's
call (a tuple, list, or set display) records its application as that call, a
pack
struct's copy or move restates its pack as its construction binds it, and a
checked method-call contract carries its application
(`CheckedCallContract::instantiated_args`). Each reader indexes a declared slot
directly; a reader keyed by the argument view (a nested body's generator scope)
takes the view's solutions (`DeclaredParams::whole_view`). The shared
model of a closed value carries integers, booleans, strings, tuples/lists, types,
residual parameter expressions, and zero-sized reflection handles. The check and
the elaborator fold through `kgen::param::arithmetic`.

### Exact Numeric Literals

Numeric source literals have dedicated compile-time types and representations.
`IntLiteral` owns a `num_bigint::BigInt`; finite `FloatLiteral` owns a reduced
`num_rational::BigRational` plus a negative-zero bit. Lexer tokens, AST nodes,
checked constants, the ops' constants, and VM CTFE bridges
preserve those values without first passing through an `i64` or `f64`. Literal
arithmetic is therefore exact, subject only to the compiler's explicit
exponent/shift resource quota.

Contextual typing selects the one transition to a runtime scalar. The checker
records the literal's materialization, which the seal makes an
`ImplicitOp::Materialize { target }` node wrapping the literal's, and the
emitter converts the literal at the target's `!kgen.simd` storage
(`mojito.literal_materialize`) and `kgen.struct_create`s the scalar over it, as
`SIMD.__init__(IntLiteral)` writes `#pop.int_literal_convert` at
`Self._mlir_type`; the verifier requires an exact-literal source and a
`!kgen.simd` storage target, rejecting a `SIMD` struct target, and every
backend and folder reads the storage. Integer targets use destination-width
two's-complement wrapping. Floating targets round once from the exact rational
directly to binary32 or binary64, preserving signed zero and producing IEEE
infinity on overflow. Bindings, stores, calls, returns, typed
tuple/list/set/dictionary elements, and `range` arguments all record their
scalar boundaries rather than relying on VM container coercion. A built-in
scalar constructed from a literal (`UInt(7)`, `Int(7)`, `Float64(2.5)`) binds
`SIMD`'s declared `@implicit __init__(value: IntLiteral)` or `__init__(value:
FloatLiteral)`, whose body reads the bracketed attribute
`#pop.int_literal_convert<v> : T` or `#pop<float_literal_convert<v>> : T`
(`IntLiteralConvertAttr`, `FloatLiteralConvertAttr`) over the
literal's auto-parameterized value, so each instance folds the exact value into
its lanes once, as upstream's does. Every other argument, and the nullary
`UInt()`, binds the other declared `__init__` overloads (the `Intable`,
`Floatable`, `SIMDLength`, and default initializers), as any `SIMD`
construction does.

A literal register carries no value below the waist, as upstream's field-less
`IntLiteral[v]` carries none: the native layout is empty, and the VM and Pliron
both hold the register zero-sized. Each reader takes the number from the
register's closed type, which the VM reads through `crossing::literal_value`:
`mojito.literal_materialize`, an operator over literals, a default argument, and
a compile-time result's freeze. A literal register is therefore used only at
its own literal type: the verifier rejects one at any closed non-literal slot
and at an operator beside a non-literal operand, so a pointer offset (`p + 1`,
`p.unsafe_offset(1)`) converts first. A compile-time argument thawed at a
scalar parameter converts at it (`VmBackend::thaw`).

Above the waist a literal's type is the declared struct's application, as
upstream's is: `IntLiteral[v]` and `FloatLiteral[v]` are `StructType` over
a `#pop.int_literal`/`#pop.float_literal` slot or a symbolic expression of that
type, which `domain::literal_slot` reads and `lit::application::application`
folds when closed. Its construction and copy are the declared struct's: the
elaborator declares the field-less `IntLiteral`/`FloatLiteral` under its
template name, as any non-`SIMD` application (`domain::declared_struct`), so
`TypeDeclInfo::struct_instance` reads it at its value, `IntLiteral[v]()` and
`T()` call the declared `__init__(out self)`, and a `kgen.struct_create` of it
is the VM's empty literal struct and Pliron's erased register.
`domain::declared_struct` answers it as the struct it is,
so its conformances are the declared lists through the struct arm of
`Checker::conformance` and the elaborator's `type_conforms`, and the elaborator
dispatches its operators to the declared dunders
(`declared_operator_receiver`). Three struct rules read what upstream's literal
is beyond its struct: a compile-time literal value folds its operators through
the shared folder (`folds_as_struct`, `constraints.rs`), since every literal
dunder is a builtin body over `pop.int_literal_bin`/`float_literal_bin`; a
literal, being `TrivialRegisterPassable`, owns no droppable storage
(`owns_droppable_storage`, `may_alias_owned_storage`, by
`TypeDeclInfo::copy_is_identity`); and a read its use materializes is the
conversion's value, never a borrowed place (`write_place_read`). An `IntLiteral`
reaches a `FloatLiteral` through the declared `@implicit
FloatLiteral.__init__(IntLiteral[_])`, an initializer declaring its result (`->
FloatLiteral[…]`), which the parser reads as an `out self` of that type
following its parameters, so `IntLiteral`'s `FloatLiteral`-taking `+ - *` and
`/` are its declared dunders too (`type_of(FloatLiteral(self) OP rhs)`).

A runtime scalar meets a multi-lane vector of its dtype through the declared
`@implicit SIMD.__init__(Scalar[Self.dtype])`, and a `SIMDLength` meets a
vector through the declared `@implicit SIMD.__init__(SIMDLength)`: the
checker's `implicit_conversion_constructor` selects each by ordinary overload
resolution, so the conversion is that initializer's call, as any `@implicit`
conversion is. A compile-time call that no run-time typing ranks (`comptime MAX
= Self(_max_or_inf[Self.dtype]())`) ranks its tied candidates as the pin does,
by conversion count, then variadics, then own parameters
(`selected_application`), so the exact `Scalar[Self.dtype]` splat ranks above
the dtype cast its argument would convert into. Every `SIMD` the emitter builds
itself — an explicit splat, an `index` conversion, a `SIMD[dt, _](x)`
construction, a literal default — takes that storage shape
(`type_construction::storage_construction`); a `SIMD`'s default construction
calls its declared `Defaultable` `__init__`, and the elaborator turns an
operator over a `SIMD` instance into its dunder's call, as over any struct. The
verifiers of the `pop` lane ops hold every operand to that storage: a `SIMD`
struct register there is a finding, as upstream's `pop` ops verify only
`!pop.simd` operands. An `pop.call_llvm_intrinsic` and a `select` take struct
values, as upstream's `pop.call_llvm_intrinsic` and `pop.select` do, and their
checks read the types LLVM translation sees
(`TypeDeclInfo::translated_intrinsic_type`).

Generic value parameters are also materialization boundaries. Their resolved
declarations cross `CheckedProgram` through stable declaration-owned
`GenericSite`s into the ops declaration metadata, so the VM reifies a value at
its declared type without reclassifying source bounds. This prevents an exact
literal from leaking into an erased runtime slot and keeps hashing, equality,
stores, calls, and returns consistent. The defensive erased-value path compares
finite numeric values in one exact rational domain and hashes that canonical
form, including treating positive and negative zero as numerically equal.

A parameter default is declaration metadata too (`FunctionTypes::defaults`, each
the `ArgDefaultPayload` its op holds): a literal, an
`@implicit` conversion of one (`Construct`), or, for any other default,
`Evaluate`, a zero-parameter function the emitter lowers from the default
expression (`$default$<owner>$<parameter>`). Every default is the call's to
evaluate, as upstream's call binding writes the callee's default attribute into
the call: while the emitter emits a call, `Emitter::filled_defaults` binds it
against its callee's declaration and writes every omitted argument into it: a
literal's constant materialized at the parameter type, a conversion's
constructor run on it, or the compile-time application (`Const::Param`) of the
default function to the call's own `instantiated_args`, the receiver type's
struct arguments, and the enclosing binders in scope, which the elaborator
evaluates once per instance and the call materializes, as upstream's call
writes the default's parameter expression, each passed in the omitted slot
through the read-temporary or forwarding slot a written argument would get, so
drop elaboration destroys a borrowed default after the call. A direct call, a
method call, a static-method call, a construction, a subscript, a nested
`def`'s direct call (its captured places lead) or its closure's
`kgen.call_indirect` (its captures lead the lifted body's parameters), a call
through a trait bound to a trait default's body (the requirement's dispatch
symbol names the member body, whose `self` leads), and a function value's
`kgen.call_indirect` (the function whose defaults the value's type holds,
below) are all filled; a default whose binders the call does not bind is an
invariant error. The default of an argument the callee never uses is filled
too, and the elaborator drops the operand as it drops a written one; the view
of the caller it instantiates, with every call so rewritten
(`transforms::forward_view`), erases the default's `$default$` application and
the read temporary bound to it, its destruction included, so the call evaluates
nothing for the argument, as on the pin; a temporary whose destruction runs
code stays, evaluated at compile time and destroyed after the call, as
upstream's caller destroys it. The callee evaluates no default: the elaborator
enqueues no default function from a declaration, and a slot a call shape still
leaves out is an explicit `Unsupported` error on both backends. A default
reading a binder in scope (`Self.n`, an enclosing `n`, `T`) declares the
binders in scope as its function's parameters, which the call binds; the
callee's instances are keyed without a binder only its default reads, as
upstream's callee names no default. A nested `def`'s default reading an
enclosing value parameter reads it as a parameter, as its body does. The
checker rejects a default naming runtime storage, as the pin does. What each
omitted argument takes, the bindings its default closes over, and whether it
goes positionally or by name are rules the fill shares with the emitter
(`mojito_emit::call_defaults`); the emitter builds each default right before its
call op, as upstream fills it while it emits the call, its values numbered and its
slots declared there as any other operand's are.

A call argument the checker bound to a `mut` or `ref` parameter
(`RetainCallPlace`) is lowered as its place's address, a `mojito.ref_make`, as
upstream emits the `!lit.ref` while lowering the operand
(`Emitter::write_retained`, `mojito-emit/src/arguments.rs`), and so is one bound
to a `read` parameter the check judged by address
(`CheckedCallArgument::by_address`, `CheckedArgumentConvention::by_address`:
the parameter's *declared* type, before the call's substitution, is not proven
register-passable), immutably, by the operand's
`OperandBinding::Read` (`Emitter::write_place_read`): a borrowed place and a memory-only temporary's
call-result slot, a slice literal's construction among them, alike. An implicit
conversion's source is addressed where `Emitter::convert_value` emits the
constructor call (mutably for a view constructor's `ref [origin]` parameter,
`ConversionSource::Borrow`, immutably for a memory-only `read` one,
`ConversionSource::Read`), and a closure storage's reference capture where
`Emitter::closure_storage` emits its `__init__`, as is a `var` capture's value
there when the check judged the `__init__`'s `read` parameter by address
(`CheckedStorageField::by_address`). A copy construction's source (`S(copy=x)`,
`T(copy=x)`) is passed as the check bound it (`Emitter::copy_source`), and
where `name_constructors` folds `S(copy=x)` to a value copy (`copy_source`),
the copy reads the addressed source through a `lit.ref_load`, as the
construction of an initializer's witness call does for a `T(copy=x)` witness
call. A materialized conversion source is addressed in its slot where the
converting constructor reads it by address
(`ConversionMaterialization::by_address`). The read that lowered it becomes the
`mojito.ref_make`, or a fresh one follows it, as mutable as a `read`
parameter's storage or an immutable reference the place is reached through
allows, and, rooted at the function's own bare `ref` parameter, carrying that
parameter's inferred binder (`Emitter::place_handle_ty`). A method call's or
subscript accessor's receiver is addressed the same way where
`Emitter::load_receiver` (`receivers.rs`) loads it: a declared `mut` or `ref` receiver
(`receiver_requires_place`) mutably, a `read` one the check did not prove
register-passable (`RegisterPassableRead`) immutably. So are an in-place
dunder's `mut self` (`Emitter::in_place_dunder`), a `for` loop's `__next__`
iterator, and its borrowed `__iter__` source as the checked
`IterationProtocol::prepare_receiver` says. A `Tuple` element accessor's
receiver (`t[0]`) is a method call's receiver too. A
subscript store's, an augmented store's, and a write-back's getter receiver is
addressed by the getter's own checked contract (`Emitter::receiver`),
and the setter takes a fresh `mojito.ref_make` of the base
(`Emitter::setter_receiver`), as upstream's `SubscriptDLValue` store forms its
own `!lit.ref`, so a getter's reference never reaches a by-value setter; an
augmented setter's `read` stored value is addressed by its `OperandBinding`. A
closure storage's `read self` is passed by address when the storage is
memory-only (`Emitter::nested_call`, the synthesized `__call__` witness), and
the witness forwards each parameter the check judged by address
(`CheckedClosureStorage::parameters_by_address`) as its own slot's address. A
comprehension's insertion (`Emitter::insert_element`) and a `**kwargs`
collector's `_insert` (`keyword_collector`) pass their collection slot's
address as the `mut self` receiver. An index a subscript evaluates once
for its getter and its setter is a `SharedIndex`
(`mojito-emit/src/arguments/held.rs`), with no load of it built: a temporary lies
in one slot whose address each call passes, as upstream passes the one temporary's
`!lit.ref` to both, and a place is read, or lent, again by each call. A destructured tuple place is addressed per element
extraction (`Emitter::destructured_source`, `mojito-emit/src/stmts.rs`), one a
reference reaches (`h.l[0]`, `p[]`) or a field of a temporary (`H().p`) through
the place that reference or temporary designates. So every by-address operand
is a reference when lowering finishes, as upstream's `lit.call` takes a
`!lit.ref` operand and loads nothing, and no pass after it rereads a call to
address one. A `read` operand the check judged by address
(`Emitter::write_retained`) is addressed whatever its own type, a template's
`read x: T` passed an `Int` included: a place read where written keeps its
place, a load the operand's lowering just emitted (`p[]`) names its storage,
and an operand with no storage is materialized in a hidden `$mat_r` slot
(`Emitter::materialize_in_slot`), upstream's anonymous temporary. The fill of
an omitted argument (`filled_defaults`) passes a by-address default as its
call-result slot's `mojito.ref_make` (`Omitted::by_address`, by
`by_address_parameter` on the callee's declared parameter). A borrowed read is
not materialized: a pointer's pointee (`p[]`, `p[i]`) passes a
`mojito.ref_make` of its place projected through the pointer, a `ref` getter's
result the getter's handle whatever the referent, and a `__VariantStorage`
payload (`unsafe_get[T]()`) a `mojito.ref_make` of its `Proj::Variant` place,
as upstream passes the `!lit.ref` each yields. A recorded parameter value
(`dtype`, `Self.Ts`) is an rvalue, as upstream's parameter reference is: its
constant materialized in a `$call_result` slot is read, not taken
(`Node::binds_temporary`, and the checker's `designates_place`), so the call
passes that slot's `mojito.ref_make` and the caller destroys it. An augmented
subscript store whose setter converts the getter's result by a constructor that
reads it by address
(`CheckedCallValueAdjustment::ImplicitConversion::source_by_address`) passes
the getter result slot's `mojito.ref_make` to the constructor and destroys the
slot after the setter (`Emitter::setter_element`), as upstream's caller
destroys the getter's `__call_result_tmp__`. A setter's converted value its
memory-only `read` parameter takes, in an augmented store and a plain one
(`s[0] = k` into `value: W`), is bound to the conversion's call-result slot and
passed as that slot's `mojito.ref_make`, the caller destroying the slot after
the setter, as upstream passes the `!lit.ref` of the conversion's
`__call_result_tmp__` (`Emitter::setter_element`,
`Emitter::setter_value`). A function constant or capture-free closure at a
by-address `read` slot (a `def(...)` bound, which does not refine
`RegisterPassable` at the pin) is materialized in a hidden `$mat_r` slot and
passed by address like any other temporary (`Emitter::materialize_operand`), as
upstream passes the `!lit.ref` of its callable-bound `read` parameter. A
retained place that holds a reference, a `ref` binding's slot, passes the
reference it holds, as upstream passes the `!lit.ref` the binding is
(`Emitter::stored_handle_operand`, `stored_handle`, `StoredHandle`): a
`mojito.ref_make` of its slot through itself, with no read of the referent, and
a subscript store's setter takes the same reference of its base. No field holds
a reference by declaration, as upstream has no `ref` field: a field typed
`!lit.ref` holds a reference value, which a `lit.ref_load` of the field yields
and a `lit.ref_store` stores, as upstream's `lit.ref.load` and `lit.ref.store`
of the field do. A `mojito.ref_make` therefore always borrows the storage its
place designates and never forwards a handle that storage holds. A closure
body's by-reference capture loads the reference its storage's `!lit.ref` value
field holds, a `mojito.ref_make` of the field's slot and a `lit.ref_load` of
that borrow (`Emitter::lift_into_method`, `Emitter::store_handle`). Neither
backend reads or writes through a projected place's stored reference: only a
whole `ref` binding's slot reads and writes its referent (`lower-memory`'s
`holds_reference`, whose loads and stores both backends run). The operand is
the only record of the storage a call names: no call carries a place table
beside its operands, as upstream's `lit.call` carries none. The inliner binds a
parameter passed a reference register with no place to that register
(`HandleSource::Register`). Backends read the operand: the VM binds the
reference, and Pliron passes its pointer as upstream's LLVM lowering passes a
`!lit.ref` (`kgen_to_llvm/lower_kgen_to_llvm/calls.rs`); a reference operand
never reaches a slot its lowered signature takes as a scalar, since
`lower-arg-conventions` loads it first, and one that did would be unsupported.
So do the analyses that place a call's accesses and the inliner: each reads the
place a by-address operand's `mojito.ref_make` addresses (a `!lit.ref` value at
a `!lit.ref` parameter is passed by value and names none). A pass or verifier
rule recognizes a by-address operand as upstream's `LowerArgConventions` does,
as a `ref<P>` argument against the value `P` it passes (`addressed_operand`,
comparing reference depths, so a by-value `!lit.ref<Q>` at a `!lit.ref<Q>`
parameter is a value): `P` is the parameter's type at the call, else the
checked expression's type, else the operand place's value (`place_value_ty`,
the referent of a place holding a reference, whose stored handle the call
loads). A receiver's or bound callee's value is never a reference, so its
reference is the operand's own (`addressed_receiver`: `receiver_ty`,
`member_receiver_ty`, `call_defaults`' `Site::of`). A pass
takes an operand's owner and escape from its `mojito.ref_make`
(`call_defaults`' `element_owners`); The loan check (`loans.rs`), the drop
facts' by-value loads and reference-result owners (`register_loans.rs`),
`RegisterEnds`' consumed operands, the inliner's parameter bindings
(`inline_parametric.rs`, whose `owner_ty` reads a reference receiver's
referent), drop elaboration's liveness (`destructors/`), the move check
(`moves.rs`), the interior check (`interior.rs`), copy elision, and
unused-parameter removal (`remove_unused_params.rs`) read it; a call's result
whose type names an origin (a tracked pointer, a reference, a view such as
`Span`) inherits the provenance of the operands whose types name
its origin (`RegisterLoanStep`'s `origin_operands`,
`type_facts::named_origins`), as upstream keeps an origin's memory live while a
value whose type names it is, and copy elision's `lend` re-roots the operand's
`mojito.ref_make`. The verifier rejects a value at every operand of a
`kgen.call` or resolved `mojito.call_method` that binds a parameter by its
callee's declaration (`signature_operand_parameters`), each operand at its
layout slot, the operands of defaulted and variadic calls included (a spread
pack at the positional collector's slot), wherever `by_address_parameter` takes
the parameter by address, a `mut`/`ref` one and a `read` one whose declared
type is not proven register-passable, as upstream's `lit.call` takes a
`!lit.ref` wherever the signature does; an elaborated instance's declaration
names its substituted types, so a `read` its instance proves register-passable
takes the value `lower-arg-conventions` reads (`loaded_call_operands`). It
compares every bound operand's type against its parameter's, a borrowed one by
its referent, and rejects a call whose operands do not bind its declaration, as
upstream's `lit.call` verifier checks every operand against its callee's
signature; It applies the same rule to a `kgen.call_indirect` and a `def(...)`
bound's `__call__` over `signature_operand_parameters`. At every verify point
it also rejects a value at the receiver of a resolved `mojito.call_method` or
of a checked subscript accessor whose declaration takes it by address (over
`by_address_receiver`): lowering gives such a receiver its storage wherever it
has none, the place its load read, a conditional's result slot or a capturing
lambda's storage slot, a temporary's hidden `$mat_r` slot
(`Emitter::materialize_operand`), a chain link's receiver as any call's, and a
truthiness test's operand, the receiver of its `__bool__` call, the address of its
place, its temporary's storage, or its `and`/`or`'s slot (`Emitter::truthiness_of`,
`short_circuits.rs`). A memory-only `and`/`or` and a memory-only conditional
expression are each the result slot their arms move into
(`Node::owns_result_slot`), which every such reader addresses. A
`kgen.call_indirect`, and a `def(...)` bound's `__call__` call, bind their
operands by a function type, so the verifier rejects a value at every slot
`signature_by_address_operands` takes by address, at every verify point. No
call can pass a keyword operand: the fill places each recorded keyword at its
parameter's slot or reports an invariant error naming it. A
`mojito.call_method` or checked subscript accessor through a trait bound
(`__trait_dispatch.…`) binds the requirement `KgenModule::call_requirement`
finds over its recorded `refined_bound` (a pack element's always records its
element bound), else the receiver type parameter's bounds, the one resolver
`CalleeSignature::resolve` also uses, as upstream's `lit.call` of `@Trait::method` is verified against the
requirement's signature: the verifier rejects a value at the receiver
(`by_address_receiver`, under the requirement's own receiver convention) and at
every operand the requirement's `CalleeSignature` binds to a parameter
`by_address_parameter` takes by address, judged by the operand's own type since
a requirement spells its parameters over `Self`, and operands that do not
bind the requirement's shape. A generic `for` loop's `__iter__` and `__next__`
record the bound they select through
(`IterationProtocol::prepare_refined_bound`,
`CheckedIteratorCall::refined_bound`), so a projection iterator binds. A call
`inline-parametric` splices keeps naming its requirement: one whose receiver
the substitution made a struct, a `SIMD` application included, becomes the call
of the member the struct's witness table records, and one whose receiver became
a pack element, a conditional type, or a function type records the bound it was
selected through as its `refined_bound`, as upstream's call keeps naming
`@Trait::method`. A dispatch call whose receiver still names no bound binds
nothing and is not yet checked (R2330). A `def(...)` bound's call the splice
leaves on an inflated nested lambda binds its callee's signature, the inflated
type's `#__CALL__#` witness, at the receiver's application: the callee's
leading arguments bind the binders in scope where it is declared
(`binder_scopes::nested_application_params`; the elaborator applies the nested
generator over `nested_application_scope`, its copy), and the verifier checks the call against the result
(`mojito_dialect::callable_contract::inflated_bound_contract`).
`signature_operand_parameters` maps each operand to its parameter. A method call's
receiver is one more such operand (`by_address_receiver`): a `mut`/`ref`
receiver, or a `read` one of a memory-only type, is a `mojito.ref_make` of the
receiver's storage, so `p.bump(q)` and `Big.bump(p, q)` pass two addresses; its
arguments map to parameters past the receiver. A subscript is its accessor's
call on the base, as upstream emits `__getitem__`/`__setitem__`: its base is
the receiver and its index operands, and a store's value, bind the accessor's
parameters by its declaration, so `b[k]` over a memory-only `b` and `k` passes
two addresses. The elaborator infers from a by-address operand's referent, the
move check reads the addressed storage at the `mojito.ref_make`, copy elision
reads a `mojito.ref_make` copy operand as it reads the load, and
`lower-arg-conventions` reads through the reference (`loaded_call_operands`)
where an instance's substitution makes the parameter or a `read` receiver
register-passable (`read x: T` at `T = Int`), as upstream's pass loads such an
argument at the call, a call that passes a variadic pack whole (`spread`) among
them, its pack binding the collector (`max(x, *ys)` at `T = Int`, R2988), and
takes a `deinit` receiver the instance makes register-passable (`o^.or_else(d)`
over `var o: Optional[T]` at `T = Int`) out of the storage its
`mojito.ref_make` addresses (retiring a `mojito.ref_make` the call alone read),
as upstream's pass passes a `DeinitMem` operand as an owned value; the move
check and the inliner's receiver binding read a method call's and a subscript's
operands as a call's, and the verifier compares a subscript's by-address
operand by its referent. The VM binds each parameter as the callee's entry
block takes it (`entry_parameter_bindings_of`), as upstream's interpreter binds
a function's own block arguments: before `lower-arg-conventions` that is the
generator's form, which the pass's callee half rebinds to the instance's, so an
instance runs alike before and after the pass. It binds each operand by its
type against that entry (`machine::load::operand_form`), at a `kgen.call` and a
`kgen.call_indirect` alike: a by-address slot binds a reference's address, and
copies a value (a `Pointer` value among them) into the callee's storage,
standing for upstream's `owned_in_mem` temporary; a by-value slot passed a
reference reads its referent as the `pop.load` the caller half makes, which
traps on an uninitialized scalar. A place pointer is a pointer value, distinct
from a reference to the slot holding it, as `!kgen.pointer` is from `!lit.ref`:
both are an address on the VM, so a reference to a pointer slot is the slot's
address and the pointer is the address the slot holds; whether a slot's
reference is read through is its declaration's question (`binds_reference` of a
slot, and `address_parameters_of` for a parameter), never the runtime tag's. A
memory-only `read` temporary (one its call binds to a `read` parameter, that
the checker did not prove register-passable,
`RegisterPassableRead`, judged at its converted type when an implicit
conversion made it) retains its storage as its place: its call-result slot,
argument-anchor slot, or a capturing lambda's storage slot
(`Emitter::load_temporary`), so lowering passes that slot's address. A
conversion that borrows its source has already put its result in such a slot
with its loans, so the call uses it there (`MRValue::View`): a `read`
parameter takes the slot's address and an owning one the value forwarded out of
it, and neither the type's copy nor its move initializer runs. Copy elision's
read lend renames the retained place to the dying source with the load. A
reference result at such a parameter retains its hidden handle slot's place,
`through` that handle (`Emitter::write_retained`), so lowering passes the
reference the call returned, as upstream passes the `!lit.ref` itself. A method
call through a trait bound binds its operands by the requirement the bound
declares (`KgenModule::call_requirement`), its receiver by the call's
recorded `receiver_convention`, as upstream's call of a requirement reads the
requirement's signature, and a memory-only temporary a `read` receiver takes
retains its call-result slot as its place (`Emitter::anchored_receiver`). Where
an instance's receiver is a compiler-modeled type the elaborator answers
itself, the elaborator reads each reference operand through ahead of the call:
the receiver when it is passed as a reference, and each operand the check's
recorded by-address verdict marks, as upstream's `LowerArgConventions` loads a
`ref<P>` argument at a by-value `P` slot, since the builtin takes values
(R2177). That split is upstream's own: its IR generation passes a concrete
register-passable `read` argument by value (`imm`) and a template's `read x: T`
by address (`imm_mem`), which `LowerArgConventions` loads once the instance is
register-passable, so a compile-time run of the unlowered instance reads
through the reference
(`assets/ok/read_argument_convention_at_compile_time.mojo`). An operand over a
type parameter a pointer may instantiate is addressed too: a `mojito.ref_make`
of the whole of a slot holding a pointer designates the slot, the pointer, as
upstream's `!lit.ref` of a pointer local does ( the address the slot holds is
no reference to adopt). A compiler-known lifecycle trait no declaration answers
is read by its upstream declaration (`TraitDeclaration::lifecycle`), so
`x.copy()` through `Copyable`, or a trait refining it, binds `Copyable`'s
`copy(self) -> Self` and passes a memory-only receiver's address. A type
parameter's copy construction (`T(copy=x)`, a receiverless `kgen.call_param`
over `Copyable`'s `__init__` witness) passes its source as its copy
initializer's `read copy: Self` operand, a `mojito.ref_make` of the source's
place when `T` is memory-only, as upstream's call of the `Copyable` initializer
takes a `!lit.ref`; the elaborator and `inline-parametric` read it through
(`transforms::initializers::construct`) where the bound type copies by value,
and pass it as it is to a struct's copy initializer call. A call through a
function value (`kgen.call_indirect`) and a `def(...)` bound's `__call__` bind
their operands by the value's or the bound's function type (its `conventions`,
`ref_params`, and `params`, slot-matched as a declaration's), as upstream's
indirect `lit.call` reads the callee's signature; the callee itself is passed
as a value. `lower-arg-conventions` reads an addressed operand through where an
instance's substitution makes the function type's parameter register-passable
(R2178).

The same pass builds every call's positional collector, as upstream's call
builds the `VariadicPack` or `VariadicList` its callee's `*xs` takes (R1102):
once the omitted arguments are written, a call of a callee declaring one
passes, as its last positional operand, a `read` heterogeneous collector's
`VariadicPack` over references to its overflow operands, an owned one's over
the storage that owns each, each typed by a bound type pack's elements under
the call's bindings (a binder the call records no argument for is read off the
operands), or a homogeneous collector's `VariadicList[T, is_owned]` over
pointers to them, and `spread` names that operand's position
(`Emitter::collector`, `mojito-emit/src/collectors.rs`). The `VariadicPack` is
built as upstream's call builds it (`Emitter::references`): a reference per
element, their `!lit.ref.pack` (`lit.ref.pack.create`, `lit.ref_pack_create`,
which `lower-lit` makes the `kgen.struct_create` of the references, as
`LowerLIT` makes it a `kgen.struct.create` of pointers), and the
`kgen.struct_create` of the pack over it, standing for the inlined
`VariadicPack.__init__`, whose type is the bound pack's
(`variadic_list::variadic_pack_type` over the
pack's list of element types in place of `*Ts`). A collector takes each element
as its call wrote it, with no load of it built (`collectors::Element`), and
addresses it where it lies (`Emitter::collected_reference`), as upstream's
`emitPreemittedArgumentAsDynamicValue` does: a place, a field, a container's
element, or what a `ref` binding refers to gives the `mojito.ref_make` of it, a
variable the check copies included, and a reference no slot holds is passed as it
is. A register-passable `read` parameter is the exception, which upstream's
`emitMBValue` holds as an SSA value and materializes into a temporary
(`Emitter::is_value_parameter`, `arguments.rs`). Any other element is a value the call binds to a slot of its own, which it destroys
after the call, as the pin's caller destroys an rvalue element; a value read
out of a place the call cannot address (a reference result of a subscript or
method call) keeps that place's owners live through the call. Every place an
element lies in is kept live past the call, latest-declared first, as at any
one op. A call that already spreads the caller's pack (`print(*args)`) passes
it as the collector and is filled like any other. The list is built as
upstream's call and inlined constructor build it (`Emitter::construct_list`): a `mojito.ref_make` per
element, their `!pop.array` (`pop.array_create`, the emitter's
`ArrayType`) stored in the caller's `__passed_varargs__` slot, as
upstream's call stores its `pop.array.create`, and a `kgen.call` of
`VariadicList`'s `@implicit` constructor (`LangMethod::VariadicListInit`) on
the slot's `!lit.ref`, which `inline-always` splices as it splices any
`@inline(.always)` callee. The list is over its element references' untracked
origin (`mojito_dialect::variadic_list::element_origin`, mutable for an owned
list), which its register type and the constructor's `origin` argument both
name, as upstream's constructor argument check fixes `Self.origin` to the
array's `_EltPointerType._mlir_lit_ref` elements'; a heterogeneous call's
`VariadicPack` is over its `!lit.ref.pack`'s origin the same way. The array
holds the elements' `!lit.ref`s, and an empty call's is the zero-size
`!pop.array<0, …>`, which the constructor's `pop.array_gep` addresses without
reading. A `read` collector's element is addressed as a pack's is, and the
caller's place kept live past the call by a `lit.ownership_use` per place, last
to first; a `ref` binding an element is reached through is kept the same way. An
owned collector's element, a pack's or a list's, is the address of the storage
that owns it, a `^`'s variable or the temporary its move initializer ran into,
as upstream's `emitMRValue` gives it. An element with no storage, a
register-passable `read` parameter's value among them, is stored in a fresh
caller slot (`$list_element_r`). A borrowed list's slot is a temporary the caller destroys after the call, as a pack's is,
so it is kept live past the call with the borrowed places; one whose value was
read out of storage its owner keeps, and all the storage an owned list takes,
which then owns it, is `lit.ownership_mark_destroyed` once the list is built
(`Emitter::mark_ended`), so neither the caller's normal nor its raise path
destroys it, and the callee's `VariadicList.__deinit__` destroys the element
through its pointer; the marks are lifetime-check inputs `lower-lit` erases, so
a list the elaborator builds (a list display's literal constructor) leaves them
out. A regular slot before the collector that a keyword fills moves to its
position, so the shared matcher binds the collector operand alone
(`call::bind_spread`). A tuple display names its variadic `__init__`, which the
checker records on its op's callee (the display being its constructor's call)
as it records a list, set, or dictionary display's literal constructor
(`List(a, b, __list_literal__=None)`, upstream's `InitializerUValue` lowering),
and those, an array literal's, and a subscript build theirs the same way; a
call through a bound whose requirement has no body builds its collector from
the requirement's call shape (`TraitRequirement::{required, positional_only,
keyword_only, variadic, kw_variadic, variadic_convention}`), and the verifier
rejects a call of a declared collecting callee that passes none . The VM binds
the collector operand whole, as its callee's parameter `Binding` says, and
Pliron passes the pointer to the storage the pack's or the list's
`kgen.struct_create` lowers to; neither collects. On the VM an element pointer
is the element's address in the caller's frame and the span's pointer the
address of the array's first element, which pointer arithmetic (`pop.offset`)
moves along that array. A spread (`show(*args)`, `take(*args^)`) passes the
caller's pack itself: Pliron passes a `read` collector as the caller's storage
in place and an owning one as the moved pack
(`kgen_to_llvm/lower_kgen_to_llvm/calls.rs`). A call spreading the caller's
pack fills its omitted defaults as any call does (`filled_defaults`).

A call that mixes plain arguments and unpacked packs in one collector
(`show("[", *args, "]")`) binds the callee's pack to the checker's
`param_list.concat` of the segments' element lists, as upstream's
`ParamInf::inferForCall` does, and builds the pack as upstream's
`CallEmitter::emitConcatenatedPack` does (`Emitter::concatenated_pack`): a
`!lit.ref.pack` per run of plain operands, each unpacked pack's `_value`, and
their `lit.ref.pack.concat` (`lit.ref_pack_concat`). The segments, each
`_value`'s type, and the type an owned pack forwarded whole is rebuilt at are
rules the emitter shares (`mojito_emit::collector_rules::{Concatenation,
pack_value_type, converted_pack_type}`); its `Emitter::{concatenated_pack,
converted_pack}` build the same ops. The name under a spread is a read of its
binding like any other, so a nested function captures the pack it spreads and
loads it through the reference its capture holds (`Checker::record_unpacked`).
`lower-lit` makes that a `kgen.struct.concat` (`kgen.struct_concat`), and the
elaborator's `expand_pack_spreads` expands it, once the operands are closed,
into `kgen.struct_extract`s and one `kgen.struct_create`, as
`LowerCallingConventions` does. The elaborator over the dialects makes the same
expansion of each instance's `kgen.struct_concat`, `kgen.struct_load_indirect`,
and intrinsic pack spread, after its walk and before its rebinds, by the
decision the two share (`spread_expansion`, `concat_operand_elements`;
`mojito_dialect::transforms::pack_spreads`). Upstream makes all three after
elaboration, in `LowerCallingConventions` and its LLVM lowering (R3325).

Current Mojo reflection enters through the zero-sized `reflect[T]` compile-time
handle. Mojito implements `is_struct`, `field_count`, `field_names`,
`field_types`, and `field_index`. The type-valued aliases `.field[name]` and
`.field_at[index]` return another reflection handle, so selection composes across
nested structs and the terminal handle's `.T` supplies the concrete dependent
type. A reflected type list can likewise be indexed in type position, so a
specialization may use `types[i]` as a concrete dependent type. The removed
`field_type` alias is diagnosed by the check (`checker/reflection.rs`)
rather than leaking into ordinary member or call checking.

## Stage 3: Semantic Checking

Entry point:

```rust
checker::check(program: &[Stmt]) -> Result<(), TypeError>
checker::check_program(ctx: &mut Context, program: &[Stmt]) -> Result<CheckedProgram, TypeError>
checker::check_program_in(ctx: &mut Context, program, installed, context) -> Result<CheckedProgram, TypeError>
checker::check_and_emit(ctx: &mut Context, program, installed, context, into: EmitInto) -> Result<(CheckedProgram, Emitted), TypeError>
```

`ctx` is the compile's one Pliron context, its dialects registered, which the
caller lends to the check and to the emitter it runs. `check` returns no program and makes its own.

`check` is the compatibility validation wrapper, and `check_program` the
whole-handoff entry phase tests and direct clients use, in a default
`CheckContext`. The compiler driver calls `check_and_emit`, or
`check_program_in` for `mojito check`, which emits nothing, with the
compilation's context (the interfaces a package build exports). Either checks
each body once and seals it where its check ends, as upstream's parser resolves
every declaration and then emits one body at a time. Before the first body
`Checker::seal_declarations` seals each `def`, struct, and trait with its bodies
empty: its signature, its parameter defaults, its constraints, its fields, and
its methods' heads. Each body then seals into the declaration that holds it, a
statement at a time (`emitted::Sealing`, over the emitted nodes, each holding its
facts as one `NodeFacts` record, as an op holds its attributes). A statement's
closures are lifted (`closure_uses::ClosureLift`) and the functions it nests are
declared before the next statement is sealed. A compound statement is taken by
its parts (`mojito_checked::steps`), each an expression of its own or a statement
of a suite, and its own node is sealed last. This happens for a function, a
module constant, and a statement of the module initializer where its root
statement ends, and for a method, a trait member, and a default wrapper where
its own check ends. So a body's nodes can be read before the next body is
checked, and `check_and_emit` emits them there (`checker/emission.rs`), as upstream's parser
hands a body to its `IREmitter`. `Checker::open_emission` declares the
signatures and opens the `ProgramEmitter` once every declaration is sealed.
Each `seal_` call then emits what it sealed: a body, a struct's synthesized
members and a trait's bodiless requirements at their root, a module constant at
its statement, and the module initializer after the last root. The check's
verdict comes first: what the emitter refuses is given beside the checked
program, and a check that has found an error in a declaration emits nothing. A node the seal has
read takes no fact from then on, which a debug build asserts
(`Emitter::close`). Syntax of another declaration that a body types again, a
module constant's value or an omitted argument's default, is therefore typed
inside `Checker::query`, which leaves nothing (`Checker::read_comptime_value`,
`Checker::applied_default`). A statement is final sooner, where its own check
ends (`Checker::within_statement`): a
later statement that types its syntax again changes no fact of it, which a debug
build asserts too (`Emitter::end_statement`). A lambda's body ends with the
statement that holds the lambda. An expression is final when its own check ends
(`Checker::checking`), as upstream's `emitExpr` returns a value its consumer does
not write back to. A debug build asserts that too, of every fact
(`checker/emit/checks.rs`). What a consumer makes of a value is held beside the value's node, by
its occurrence (`mojito_checked::emitted::ValueUse`): its conversion, index
normalization, or `rebind`, the slot a borrow holds it in, a borrow, a copy, or a load
with no copy, an explicit destructor's taking it, the interiors its write to the value's
place ends, how a call takes it (kept at its place, read, or consumed, and by value or by
address), the store or write-back through its subscript, a condition's test of it, and
the parameter value it is read as, or the contract a compile-time application applies it
by. What a statement selects for itself, a loop's iteration protocol or an augmented
assignment's in-place dunder, is recorded on the statement.
The seal wraps the node in each (`implicit_ops`), as upstream's
`emitImplicitConversionToType`, `emitBValue`, and `emitCopyOfValue` return a new value
over the one they take, and puts what a write ends after what the value's own evaluation
does. It is erased where the value's record is, and is final when its
consumer's statement ends. A spelled
sugar's type is its construction's (`Checker::type_at`). A closure no lift
can type and an occurrence with no node are reported once the whole program is
checked, so neither hides a later body's error. `Checker::into_program` then only assembles:
`CheckedProgram::new` takes the sealed tables beside the
`DeclarationSites` they were sealed with (annotation types, generic
parameters, declaration effects, declaration symbols), an
`OccurrenceIndex` (the warnings; every other per-occurrence fact is its
node's adjustment), and the `DeclarationTables` (the program-level tables); it
infers, composes, and rewrites nothing. `CheckedProgram` holds no syntax: it is
the checked nodes, the site facts, and the declaration-level tables. A
declaration is its statement node, whose op names what it declares and
which holds the binding it introduces and that binding's type, as
upstream's symbol is its op; a `def`'s function type is its
`FunctionType` site's (`CheckedProgram::function_type`), and its explicit
captures are its op's (`CheckedDef::captures`), as upstream's closure op
holds its captured values.

The checker sets each fact on its occurrence's emitted node (`Checker::record_at`,
`checker/node_facts.rs`), as upstream's emitter sets an attribute on an op it
already made: the `Emitter` (`checker/emit.rs`) allocates a statement's node
and its expression nodes when the check enters the statement
(`Checker::check_stmt`), a spelled construction's when the check records it
(`Checker::make_construction` for one a sugar's consumer makes,
`Checker::record_spelled_construction` for one its own check spells, both through
`Emitter::enter_construction`, which keeps the construction's syntax beside its node for the check's own reads
and never hands it off), and a match test's or `comptime match` condition's
when the check plans it (`checker/patterns.rs`), and an index finds an
occurrence's node. A fact naming another operation names its node, as an
upstream op names its operands' values: a display's use
(`ValueUse::construction`) and another sugar's `spelled_construction` fact name
the construction's node, and a `MatchPlan`'s
anchor, commands (`CheckedCommand`), path reads (`CheckedPathRead`), and
conditions name the nodes the check entered for them.
Each node holds its op from the moment it is allocated, as upstream's emitter
creates an op when it emits it: the op is its syntax's operation with each
operand the node allocated for it (`checker/emit/ops.rs`), and it never
changes. What the check decides later — a declaration's symbol and signature, a
call's parameter grouping, a subscript's key, a type value's type, a match's
plan, a destructuring loop's binder — is a fact on the node, and the op leaves
its field empty; each call, subscript, function type, and annotated `var` also
holds the walk-ordered candidates its lifted applications are chosen from
(`mojito_checked::emitted`). A destructuring statement holds its declared
leaves' bindings in its target's pre-order, and the statement that holds a
`case` condition holds its plan (`CasePlan`), which names the condition by its
value's node. A record written before its statement is entered is pending and
moves onto the node when the statement is. A construction the check spells for
a sugar is numbered from the sugar's identity, every spelled parameter argument
included, positional or by keyword (`derived_construction`), so each check of
the sugar names the one construction its node holds, as upstream emits it once.
Syntax the check types only to evaluate it (a compile-time operator's dunder
call, an origin alias's construction, a `rebind` target, a slice subscript's
spelled literal construction, a match pattern's field projection, a `comptime
match` or-pattern alternative's binding value, a conformed trait's `comptime`
default typed for one conformer's witness, the element `base[i]` a callable
local's call `base[i](args)` types to find its `__call__`, a generic alias's
body evaluated to its attribute, an argument a compile-time application types
to read its conversion source, a type application a compile-time selection
reads an instance off, a member's object resolved as a type operand, and the
silent build behind a type question such as `denotes_type_value` or
`denotation`) is typed inside an evaluation (`Checker::evaluating`, or the
`Checker::open_evaluation`/`close_evaluation` pair a site holding the checker
mutably brackets), as upstream's parameter evaluator emits speculatively, reads
the callee and type off the ops it emitted, folds them into an attribute, and
erases them: the evaluation erases every record it created on syntax no node
holds, and the check reads the callee off the record before then
(`run_time_typing`). A store's synthetic computed value
(`synthetic_store_value`), which names a register rather than an op, is erased
once its setter is selected (`release_synthetic_store_value`). So nothing is
pending when the check ends, which the handoff asserts, and every fact handed
off sits on a node. Where a statement's check ends (`checker/open_body.rs`),
`Checker::seal_with` moves the check's desugars onto their nodes
(`Emitter::hold_desugars`), each `for` statement and comprehension clause
holding its written target's occurrence, and seals the statement's nodes into
the checked tables (`emitted::Sealing`), as upstream's emitter leaves each op
final: the seal composes each node's op
with its facts and its declaration's sites (a call's parameters as its binder
laid them out, a subscript's key, a type value's type, a symbol and signature,
a match's and a `case`'s plan), puts each spelled sugar's construction in its
place, installs the op the check decided an occurrence is in place of its
syntax op (`NodeFacts::operation`, a `DecidedOp`, over the syntax op's
operands: a builtin MLIR op, `CheckedOp::Mlir { op: MlirOpKind, operands,
result }`, recorded by `Checker::record_mlir_op` for an `__mlir_op` call, a
`pop.array` or `kgen.struct` builtin, an LLVM intrinsic call, or a SIMD type's
`dtype` or `length` read, as upstream's `__mlir_op.X(…)` emits op `X` (the
emitter's `Emitter::mlir_op`, `crates/mojito-emit/src/mlir_ops.rs`, builds it
as upstream's `emitMLIROperatorCall` does), or an address builtin,
`CheckedOp::Address { op: AddressOp, operands, result }`, recorded by
`Checker::record_address_op` for `__get_mvalue_as_litref`,
`__get_litref_as_mvalue`, `__get_address_as_owned_value` and its discard, and
`__get_address_as_uninit_lvalue` as an assignment's place, as upstream's parser
emits the address builtins as builtin nodes, or a variant storage op,
`CheckedOp::Variant { op: VariantOp, operands, result }`, recorded by
`Checker::record_variant_op` for a `__VariantStorage` or `__EnumStorage`
construction, its `get_discriminant`, `isa`, `unsafe_get`, and unchecked
`unwrap` calls, and its `storage[T]` projection, a place, as upstream works
`!kgen.variant` storage by ops rather than method calls, or an operator its
right operand's reflected dunder answers, `CheckedOp::Reflected`, over an
`Infix`'s fields, recorded by `Checker::record_reflected_operator` for `1 + m`,
the call `m.__radd__(1)` with its left operand evaluated first, and for a
comparison its mirrored dunder, `0 < v` the call `v.__gt__(0)`
(`InfixOp::right_operand_dunder`, upstream's
`getReflectedComparisonSpecialFunction`), or a compile-time value read at run
time, `CheckedOp::ParamConstant { value, applications, lifted }`,
recorded by `Checker::record_param_read` (and by `infer_string_op` and
`record_element_index`), as upstream's `IREmitter` emits `kgen.param.constant`:
it takes no value operand of its syntax op, only the outermost lifted
applications under it, whose thunks `value` applies, as
`CheckedOp::TypeValue`'s are (`Seal::lifted_under`), its value category is
`Value`, and a literal one's conversion is its use's, as a literal's is;
`Seal::shape_expression`, `DecidedOp::{operands, install}`), re-spells
a call the check typed as another call before that (`Seal::respelled`): an
instance method called through its type (`List[Int].__len__(xs)`,
`NodeFacts::receiver_from_first_argument`) is the method call on its first
argument, and a method-call spelling of a callable field (`holder.callback(1)`,
`NodeFacts::invocation`) is the `Invoke` of the field's read, the seal
allocating the member read no syntax spells (`S.gen[3](s)`'s `s.gen`,
`holder.callback`) after its object (`SynthesizedMember`), sets a chained
comparison's per-link dunders on its `CheckedOp::Compare` (`links`), wraps each
node in a node per implicit operation the check applied to its value
(`CheckedOp::Implicit` over an `ImplicitOp`: an `@implicit` constructor's
conversion, `ImplicitOp::Construct` over one `ImplicitConstruct` holding its
constructor, result type, arguments, error, literal parameter, materialization,
source passing, and result convention; a literal's materialization, the hidden
slot a borrowed temporary is held in, a function's inflation, an index
normalization, a `rebind`, how a call passes the value as an argument
(`ImplicitOp::{Retain, Read, Consume}`, upstream's value categories), and a
truthiness test, innermost first, under a reference result's read
(`ImplicitOp::ReadReference`) when the node is a call returning a reference, at
the operand's location and typed by the operation's result, a slot by its
operand's), so the parent's operand names the outermost, as upstream's emitter
emits each such op on the operand's value, splices the check's desugars into
every body, and numbers the nodes post-order, a compound statement's before its
parts', through the composition helpers
in `checked.rs` (`expression_node`, which also sets an op's `ResultConvention`,
upstream's `ByRefResult` slot, and the callee a call-shaped op applies,
`CheckedCallee` (`node_callee`): its resolved target, selected contract, solved
application, parameterized method's declarations, generic callable value's
contract, argument conventions, environment accesses, raised error's
conversion, and loans (the arguments a view construction borrows, a view
result's interior tags, and the interior a returned reference points into), as
upstream's `kgen.call @callee<…>` carries its callee and parameter application
as the op's own attributes, on a call, an invocation, a method call, an
operator, a subscript, a display, and a function or method named as a value
(`CheckedOp::callee`), `implicit_ops`, `implicit_node`,
`parameter_layout`, and `Signatures`). The emitter lowers an implicit operation
by its op, and a wrapper's node answers its own checked type, as upstream types
each op by its result (`Node::ty`); a consumer that means the operand's type
asks for the operand (`Node::unconverted`, `Node::core`). Its call facts are
its own op's too (`Node::{selected_callee, call_contract, resolved_callable,
result_convention, raises, interior_invalidations, …}`): none for an implicit
operation but an `@implicit` conversion's raised error and result convention,
which its `ImplicitConstruct` records, as upstream's conversion is a call of
its own; the invalidations a value's evaluation makes are its core's
(`Emitter::evaluation_invalidation`), made right after its op. A temporary's slot is no op the emitter
lowers on its own: its consumer stores the value there, so the emitter's handle
of the slot's node is its operand's carrying the slot (`Node::new`,
`Node::materialized`). An occurrence the check emitted no node or op for is an
`InvariantViolation` naming the first one, never a placeholder in the tables; a
spelled-construction record on a sugar the seal does not replace is one too, so
no emitted node reaches the tables as a record. The seal reads no syntax: a
body, a default wrapper's included, is the statements the check took while it
was open, as upstream's module op holds its body ops, and a statement the check
desugared is left out for its desugar's. Nothing walks the program
after its last body's check. An overload candidate — of a free call, a method
call, a construction, a slice literal, or an overloaded function value — is
checked inside `Checker::probe`
(`checker/probe.rs`): every store journals what a write displaces while a probe
is open, and closing it restores those values and truncates the log (and the
emitter's arenas, dropping the nodes the candidate's statements allocated), so
a losing candidate leaves neither a fact nor a logged key nor a node, and only
the selected candidate's re-run writes for good. A probe costs what the
candidate writes, and probes nest. A method and an initializer select through
one driver (`checker/candidates.rs`), which judges only the candidates whose
parameters the arguments fill by count and name, and keeps a sole one's facts
when it takes the call (`Checker::attempt`) rather than running it twice.
Ranking consumes no argument, so a copy that fails is the selected candidate's
error. While a construction or a method call ranks its overloads, an expression is typed once (`checker/argument_memo.rs`), as
upstream emits each argument before ranking, so a nest of constructions checks
in time linear in its depth; a probe forgets the types it typed along with
their facts, so the arguments whose type no parameter decides are typed before
the probes open (`Checker::type_shared_arguments`). A display or an initializer
list has no type until its consumer names one, as upstream's `InitializerUValue`:
each candidate, and each accessor of a pair, constructs it at its own parameter.
Each distinct construction is a node of its own (`Checker::derived_construction`),
and the consumer's use of the display names it (`ValueUse::construction`), so
nothing is written back to the display. An operator, `in`, and a subscript try the
display at their dunder's parameter first, and type it by default only where no
candidate takes it. The
compile-time builder likewise builds a member read's object once for all the
read's readers (`checker/member_object_memo.rs`), so a field chain `a.x.x…x`
builds in time linear in its length. Every fact store the checker writes during
a body journals what it overwrites while a probe is open (`mojito-checked`'s
`fact_store.rs`, a map or a set; the emitter journals the node slots it writes
beside its pending records' `FactMap`), so an overload candidate that is not
chosen leaves no fact behind (`checker/probe.rs`). It leaves none of the
checker's other state either: the functions it lifted and their numbers, the
constructions it spelled, the builtin calls it folded, the binders it viewed
pack elements as, and the raise it would add to the enclosing `try` or to the
compile-time initializer being checked. A check that is asked only for a type or
a parameter value (`type_of(e)`, a literal's natural type, a converted
instance) runs in `Checker::query`, which undoes the facts and keeps the
functions and names, since its answer may hold them; a declaration item
typed again after a demand forgets its lifts through the same marks (`LiftMarks`). Two things
outlive every probe: a temporary's hidden slot, which a solve's origin names,
and the owner-identity cursors.

The checked handoff owns the elaborated AST for diagnostics and an explicit
semantic arena. Every checked expression has a `CheckedNodeId`, its own
operation (`CheckedOp`: the node's `ExprKind` with each child expression
replaced by the child's node, so its operands are its child edges and a type
operand is the attribute the check resolved), its occurrence, resolved runtime
type, value/place/type category, stable owner identity for binding uses, and
extensible effect facts; a call's argument adjustments sit on its checked
arguments (`CheckedCallValueAdjustment`). A statement is a checked node too
(`CheckedStmt`, with a `CheckedStmtId`): its own operation (`CheckedStmtOp`:
its `StmtKind` with each expression operand a node and each body a list of
statement nodes, so `if`, `while`, `for`, `try`, `with`, and the compile-time
forms stay structured as upstream's `hlcf` keeps them), its occurrence, and the
binding it introduces with that binding's type; a declaring statement is the
declaration, with no table beside it. A declaration's op holds what the check
resolved for it, never its signature as written, as upstream's function op
holds its symbol and its resolved function type: a `def`'s and a method's op
hold the symbol it lowers to (a nested `def`'s own name, which its enclosing
lowering qualifies), a method's its registered name (`__copyinit__` for a copy
constructor), and a `CheckedSignature` read from the check's declaration sites
(its compile-time parameters, each declared argument's type, its result type,
and its `DeclarationEffect`); a default wrapper holds one too, and a
struct's op holds each field's checked type (`CheckedField`). A function's root
statements are its op's body; the tables keep the module's and each default
wrapper's. A lambda's op names its `def`'s statement node. The emitter walks the
statement and expression nodes of each body, whose statement ids its frame holds
(`Frame::statements`): a unit's from its declaration's op (a `def`'s body, a method's,
a trait member's `def` node, which its trait's op names
(`CheckedTraitMethod::default`), a wrapper's `CheckedTables::wrapper_roots`),
the top level's from `CheckedTables::roots`, a nested `def`'s or lambda's from
its `CheckedDef`, a `try` region's from the op, and an expression thunk's its
prologue bindings' nodes, beside its returned value's node
(`BodySource::Expression`). No checked statement is found by its source
location. The emitter builds a statement by matching
its `CheckedStmtOp` alone, each expression operand the node the op names; it
reads each declaration's symbol, signature, and field types from its op, looking up no
declaration-site row, and finds nested `def`s and lambdas by walking statement
ids. Source spans index diagnostics and associate a checker-approved
compile-time value argument with the register produced from that same source
occurrence; they are not used to re-resolve a type, overload, effect, or origin
decision.

Call targets, implicit conversions, moves, explicit-destruction decisions, and
reference-handle preservation are stored canonically on checked nodes, as op
attributes (`CheckedCallee`, a `CheckedOp::Transfer`'s verdict) and as
implicit-operation nodes (`CheckedOp::Implicit`). `ExprTree` names its node and
recursively retains its operands' trees in `CheckedOp::operands` order, with the
place each denotes, all read from the tables alone (`ExprTree::of`); it holds no
syntax and no copy of a node attribute. The emitter rebuilds no syntax for a
body expression or statement; a local name is spelled as its checked binding's
slot only where the emitter names a slot. The emitter reads every checked fact off the checked node the tree
names, operand `i` being the `i`th of the op's `CheckedOp::operands`, as
upstream's emitter reads an operation's operands and attributes off it, and the
loans and capture accesses that also need the function being emitted are
`Emitter` methods (`loans.rs`). `Emitter::value`, its adjustments,
`reference_handle`, the place builders, the compile-time argument slots, and the
call-site argument, receiver, anchor, and invalidation emission take a node's id
and read operands off it, and so does every expression family `core` dispatches
to, and so does statement emission: a binding's value, a store's place and
value, an augmented assignment's place and operand, a subscript store's slice
bounds and multi-subscript arguments (the ids the op names), and a parameter
default's binder scan (`EnclosingBinders::read_by`, a
`CheckedTables::walk_expression` over the default's node that reads only
resolved attributes: a bracket argument's `PayloadTyArg`, a type operand's type,
and a lambda's checked function type, never a nested signature's annotation
syntax). A local display binding holds its value's node, which every crossing
builds in place (`Emitter::display_read`). Literals and name reads lower by
matching the node's `CheckedOp`, reading the node's own attributes
(`Emitter::constant`); a name's slot is its binding's (`Emitter::local_slot`),
and the name predicates of the other families match the op too. Calls,
callable-value invocations, method calls, and callable type applications
dispatch the same way (`Emitter::core`): the op decides, the entry points read
the callee, the method, and every adjustment from the node. Member reads,
subscripts, slices, multi-subscripts, and `Variant` projections dispatch the
same way (`Emitter::core`), reading the field name, the subscript arguments'
kinds and keywords, and every adjustment from the node; the place builders, the
subscript stores, and the projection predicates decide by the op too, and each
operand (a slice bound, a subscript argument) is the handle of the id the op
names. List, brace, and tuple displays and comprehensions dispatch the same way
(`Emitter::core`): the constructor and a comprehension's insertion method come
from the node's construction adjustment (a list or set display reaches lowering
as the construction the check spelled for it, so none carries a literal marker)
(an empty `{}` whose literal constructor's `where` clause fails calls the empty
`__init__`, upstream's initializer-list fallback), a comprehension's clauses are
the loops and conditionals their statements are (`Emitter::clauses`), and a
display without a checked construction is an explicit `Unsupported` boundary,
never a collection guessed from its delimiters. Operators, comparison chains,
ternaries, transfers, spreads, and lambdas dispatch the same way
(`Emitter::core`): the operator comes from the op, and each operand is the
handle of the id the op names, so no expression family is chosen from syntax and
an expression without its checked node is one explicit `Unsupported` boundary. A
static call's receiver is a type because its node is a name the check bound to
nothing and typed as no value, never because no local shares its spelling. The
index a `__getitem_param__` takes is the subscript op's own attribute
(`CheckedParamArg::Attribute`), closed or still over the enclosing parameters, as
upstream's accessor call carries it, so the emitter finds no operand to
evaluate for it. Register spans serve diagnostics only. SIMD dtype and width
selection is likewise a checked adjustment rather than emitter-side syntax
evaluation. Span-indexed call/conversion maps remain only as public
compatibility queries and are not part of lowering.

Specialization values include nominal `LITStructAttr` constants (a
`DType` among them, the struct over its `DTypeConstantAttr`),
traits (a trait bound to a trait-valued parameter,
which has no run-time form, and which a type binder bounded by that
parameter, `T: Tr`, is checked against at each use), and `MemRefAttr`
leaves. A live pointer
freezes its allocation recursively; an absent slot remains uninitialized,
the null pointer is a `PointerAttr`, and an empty allocation, a `MemRefAttr` of no
slot, remains separate from it. Dead allocations and cycles reject
explicitly. Each pointer freezes independently, so allocation aliasing is
not preserved (R522). A closed `StoreToMemAttr` is a frozen reference into
compile-time memory, upstream's `#interp.store_to_mem`: the constant it reads,
which thaw stores in fresh compile-time memory. Its run-time form is the
materializer's: compile-time memory holding the referent, never freed
(Pliron's private `mjcomptime_<n>` global).
A compile-time call of a callable returning a reference (a subscript
`l[0]` spelled as its getter's application, `t.__getitem_param__[0]()`)
is that application read by the parameter domain's `load_from_mem`
(`ParamOp::LoadFromMem`); the elaborator freezes the reference the call
returns, into compile-time memory or the heap, as an `interp.store_to_mem`,
over which the op folds to the referent.

A `Const::Value` carries these values across the verified waist. The VM and
Pliron both store the shared materializer's image
(`mojito_dialect::materialize`), allocating the frozen memory a container
owns fresh at each materialization (Pliron puts the memory a view borrows,
its pointer's origin tracked, in one private global), with its initialized slots written at the checked
element type, and a nested string as its static form. CTFE call arguments use
the same VM thaw path before execution. Nominal collections retain their memory
and layout rather than rerunning their constructors. The checker owns the
`ImplicitlyCopyable` crossing rule; an explicit `materialize[...]()` can cross
a non-implicitly-copyable value. Requested binding reads that need a place
record a hidden materialized borrow owner, including reads within compile-time
query thunks. A string read at the nominal `String`, and an aggregate holding
one, is the same one operation: `native::mono` emits the `Const::Value` typed
by the read's register and never calls the value's initializer, so an
`__init__` that transforms its arguments runs once, at compile time, as the
pin's does. A display constant (`comptime L = [M(1), M(2)]`) is the `Array` its
lifted application's CTFE builds and freezes as a struct holding its inline
`#pop.array` of elements: `QueryEvaluationContext` keeps that frozen
value rather than flattening it to its elements, and each read materializes it
with no element initializer run. A reflected field-name list read at an `Array`
is such an array too (`kgen::param::aggregate::in_struct`). A local binding of an application is that application at each read, as a
module constant is: it has no slot, and every read materializes a fresh value.

`CheckedCallee::contract`, the selected contract a call op carries as its own
attribute, is the canonical method-like boundary for ordinary method calls and
method-dispatched nominal subscripts. It records the exact lowered target,
executable result type, and typed raising effect; declared receiver/argument
place requirements independently from origin-solved effective access;
source-to-parameter binding, including defaults; capture origins;
reference-result origin; and source-ordered compile-time parameter arguments
and declarations. A slice literal is a sugar, `CheckedOp::SliceLiteral`, as
upstream's `SliceLiteralNode` is: the check spells it as the construction its
emitter makes, `T(lower, upper, stride, __slice_literal__=None)` of the type
`T` of the parameter the selected accessor binds it to, checks that call at
`T`, and the seal hands the call's node over in the literal's place
(`NodeFacts::spelled_construction`), so a slice operand is an ordinary call
operand of its subscript. Overload selection binds a literal only through a
parameter type's `__slice_literal__` constructor; arbitrary user `@implicit`
construction is rejected before the emitter. Ordinary index
operands remain recursively checked source expressions and retain their
selected executable conversions.

The arena deliberately does not encode constructs as a closed expression opcode
ABI. Non-exhaustive declaration/category/adjustment families and independent child
edges allow future pattern binders, class declarations and dispatch, coroutine
suspension, generators, or continuation resume edges without pretending those are
ordinary calls or exceptions.

The checker consumes the parsed AST and rejects programs that the later compiler
does not want to reason about.

It is responsible for:

- names and local scopes
- builtin scalar types
- struct declarations and field layouts
- function and method signatures, every module function's declared ahead of
  any body (after struct method signatures), so file-scope functions
  resolve in any order; a nested function binds at its statement. Method
  signatures and module functions register in upstream's demand order
  (`checker/demand.rs`): from the moment a struct's shell registers, each
  method name it declares is pending in its `MethodTable` until its
  signatures register, and each module `def` name is pending until its
  signature binds. Each module struct is pending until its shell
  registers, each module trait until its requirements register, and each
  module `comptime` (not a trait constant), generic ones included, until
  its alias registers or its value is found no type — by the compile-time
  builder, or, for a body the builder cannot read (a call, a construction,
  a display), by typing it as an ordinary expression, as upstream's
  `emitExprType` decides
  (`DeclarationTable::{begin_pending, settle, registered}`). A value binds
  when it settles, at the type that typing decides
  (`bind_settled_constant`), as upstream's emission of a declaration is
  its binding, so a reader typed in any later phase sees it; a constant
  whose typing lifts it (`lifts_module_constant`, asked where it settles,
  so one spelling decides alike in the library and in an importer) binds
  there through its lifted application (`predeclare_lifted_constant`). The
  typing runs in a
  compile-time position, at the declaration's annotation when it has one
  (`value_typing`), and a body that neither builds nor types as a value
  reports the typing's rejection where it registers: no module constant
  waits for a later declaration pass. A module alias's registration
  error is likewise reported where it registers, and no alias waits for
  the struct types. A lookup that misses a pending
  name, or reads a pending `def` or method group whose earlier overloads
  answer it, records a `Demand` (`Methods`, `Function`, `Alias`, `Trait`,
  `Shell`), a variable read of a pending module `comptime` included; a registrar's own "already registered?" check and a
  park asking whether a declaration has registered read `registered`,
  which records nothing. A struct's member types (`check_struct_types`),
  each method signature and then its parameter defaults
  (`register_method_signature`), each module function's signature, its
  defaults included (`serve_module_function`), each trait member's, and each
  bodiless requirement's defaults (`register_trait_members`, once the
  functions have registered), each module constant's fold and predeclaration
  (`fold_module_constant`, `predeclare_module_constant`), each alias
  registration (`register_alias_demanded`), each struct shell
  (`check_struct_shell_demanded`) and each shell's deferred defaults
  (`complete_shell_defaults`), each trait constant's binding
  (`bind_module_trait_constants`), and each trait check
  (`check_trait_demanded`) are items typed through
  `Checker::with_demands`, which forgets an attempt that recorded a
  demand, the facts it recorded with it, registers the demanded declarations first (a method group in
  its own struct's scope; a `def`, an alias, a trait, or a struct shell at
  module scope),
  and types the item again, so a struct's `comptime MAX = Self(7)` is
  typed against its registered initializers in the types pass and `trait
  Later(Base)` registers `Base` declared below it. An alias, trait, or
  shell item starts every attempt without the entry an earlier one
  registered (a shell also without its deferred defaults), and a
  constant's predeclaration binds its name once, after the item. Every
  other table these items write is keyed by the declaration, so a retry
  overwrites it. A demand for a declaration whose registration is under
  way that leaves the item untyped is the pin's "attempt to resolve a
  recursive reference to declaration 'W.a'"; a trait refinement cycle
  reports it at once, and so does a signature or a parameter default that
  calls its own `def` or method group, even one an earlier overload would
  answer, since the overloads register together. A demanded registration that fails is the error, as at
  the pin, where a declaration's emission on demand is its only one, and
  a struct's member or fields demanded before its shell registers the
  shell first. A demanded builtin fold that does not fold settles
  unfolded (`BuiltinFolds::deferred`): its call stays a call. The span before
  the shells fills every syntactic declaration set (the pending structs
  and aliases, the applicable callables, the applied constants) before
  its module constants fold, so from those folds on, each `comptime` member a struct declares is a
  demand of its own (`Demand::Member`), as upstream emits a member alone
  when a use first needs it, and so are the struct's typed fields
  (`Demand::Fields`): `StructInfo`'s member tables (`checker/struct_types.rs`)
  record a read that misses a pending member as a demand for that member,
  and its field list any read while the fields are pending, which the
  fieldwise initializer's signature makes (`fieldwise_initializer_sig`), so
  a member constructing `Self(n)` through it registers the fields first.
  `Checker::{serve_struct_member, serve_struct_fields}` register one in the
  struct's scope after its header (its conformance conditions and `where`
  clauses, `check_struct_header_demanded`, registered once), and a struct's
  own types pass registers the members no demand has, in `read_order`,
  then the fields. A member or the fields register without the traits the
  struct conforms to, as upstream emits a member the struct declares; a
  default the struct takes from a trait is pending from the shell on too
  (`inherited_member_names`), and serving it registers the trait first,
  whose declaration holds the default. So a trait's signature reading its
  conformer's member (`Tag[Kind.B]` in `Show`, `Kind(Show)`) registers
  the member on demand, and nothing waits for a conformer or a trait. So
  a member chain across two structs (`A.x` reading
  `B.y` reading `A.w`) resolves member by member, and a cycle is the
  recursive reference to the member (`'A.x'`). A read of the fields while
  they register is not a recursive reference. Each fold of an
  `@always_inline("builtin")` body (`fold_builtin_bodies`) is an item
  too. From the module-constant folds before the shells on, a builtin
  body is a demand as well
  (`Demand::Fold`, keyed by its applicable entry's binder owner, which an
  entry has before its signature registers): `open_builtin_folds`
  makes every builtin body of the module pending, a call that applies a
  pending one (`folded_builtin_call`, `builtin_application_value`)
  records the demand, and `Checker::serve_fold` folds it, as upstream
  folds a builtin when a call
  of it is built, whatever declaration builds the call. A fold demanded
  before the builtin-folds phase first scans its own body for calls of an
  ordinary callable in its struct's scope (`scan_demanded_fold`); that
  phase's `prepare_builtin_folds` rejects builtin receivers, scans the
  bodies no fold scanned, and marks the asserting builtins, and its fold
  loop folds what no call demanded and retries a body waiting on a
  cycle. A fold, its signature and body judgment, and its scan bind the
  body over the callee's registered signature (`registered_slots`), which
  each demands (`Demand::Methods`, `Demand::Function`), as upstream's
  `foldInlineBuiltinFunction` reads the resolved callee's own signature.
  A compile-time call applies and returns a raw parameter list as any
  value, and a body's ``__mlir_op.`kgen.rebind` `` folds to
  `ParamOp::Rebind`, upstream's `#kgen.param.expr<rebind, x>`: `x` where
  its types agree, else a node the elaborator judges per instance as it
  judges a value rebind. A struct `comptime` member bound to a call takes
  the call's result type, not the folded value's, as upstream types an
  alias by its initializer, and so does a function-local one, which emits
  no code: a local binding of a raw parameter list is the folded list at
  its initializer's type (or its annotation's, which must accept it), and
  a later compile-time call or a `TypeList`/`ParameterList` reads it at
  that type.
  Each fold attempt is typed inside a
  probe (`Checker::query_mut`), so the builtin's own body check reads no
  fact the fold typed, as upstream's fold clones the callee's emitted body
  and writes nothing to it; the probe sits inside the item, so a
  declaration a demand registered stays registered. A shell's registration
  error is reported where it registers, in the shells phase as on
  demand. Since a struct's members register only on demand or in its
  types pass, the attribute fallback
  (`__getattr_param__`) never answers a member a struct declares
  (`StructInfo::declared_member_names`)
- overload sets and selected overload targets
- trait declarations and a limited trait-conformance model
- trait receiver conventions and associated compile-time facts
- type parameters and value parameters
- call argument matching
- default, keyword, and variadic arguments where supported
- `var`, `mut`, `ref`, and `deinit` conventions
- compile-time integer constants used as value parameters
- nominal collection, private runtime-pack, Variant, string, and SIMD type rules
- typed and parametric raising effects, inferred handler types, and the `Never`
  bottom type
- borrow checking for call arguments
- rejecting parse-only syntax whose semantics are deferred

The checker is deliberately conservative. If a construct is parsed but not
semantically implemented, this is where it should normally become
`TypeError::Unsupported`.

An implicit assignment introduced inside a branch or loop is allocated in the
enclosing function's stable binding scope, not the transient block scope. The
checker separately carries a set of maybe-uninitialized owner identities across
CFG-shaped source joins: the name remains resolvable after the block, but a read
is rejected unless every reachable predecessor initialized it. Loop joins retain
the zero-iteration path.

Explicit declarations instead keep one runtime slot per stable checked binding,
including same-spelled declarations in sibling scopes produced by compile-time
unrolling: an unrolled `comptime for` copy or a selected `comptime if` arm that
declares a binding is an elaborator-emitted `StmtKind::Scope`, a straight-line
block every phase treats as a lexical scope, and a template derivation counts
each copy of a declaration as a local of its own (`renumber_locals`). The emitter may
suffix the internal slot name, but downstream place lookup is by owner
identity; independently inferred sibling types therefore never merge into one
slot type. A substituted local `ref` alias has no runtime handle payload, yet
its analytical slot retains the checked `RefType` capability used by every
`Place::through` access.

Whether a slot binds a reference is a fact of its own, its `lit.var_decl`'s, as
upstream's `ref` binding is the `!lit.ref` value itself: the binding position
decides it, never the slot's type. Lowering records each `ref` local, borrowed
iteration source, call-result reference slot, and capture reference where it
binds it (`Emitter::bind_reference`), and a loop's or comprehension's yield
slot when the checked iteration plan says `__next__` returns by its `ref`
result convention (`CheckedIterationBinding::yields_reference`); every pass
that makes, splices, renumbers, or retires a slot keeps the set (`retire`,
`inline-parametric`'s splice, the `comptime for` unroll). Slot readers ask the
fact (`binds_reference`; a parameter its convention binds by address,
`address_parameters_of`: a `mut` or `ref` one or a `read` one of a memory-only
type, a parameter declared of reference type excepted, is the caller's storage
itself on the VM, `Binding::Address`); a place's designated type stays a type
question, since a whole slot's place may designate the referent. The ops'
verifiers require a binding to be typed as a reference; a reference-typed slot
that is no binding holds a `!lit.ref` value.

The checker holds the same fact one phase up: `Checker::ref_bindings` is the
set of owners whose declaration is a `ref` binding — a `ref` local
(`declare_reference`, from the `RefDecl` arm and the match subject's
anchor), a `ref` or bare destructuring leaf, and a loop or comprehension
target the iteration plan binds by `BorrowReference`
(`declare_loop_binder`). A name reads through to its referent only when
its owner is recorded (`ref_binding`; `owner_binds_reference` for a
capture, which holds only the owner); a binding typed `RefType` by any
other declaration is a value binding. The binding's published type stays
`RefType`, the reference value it holds, as upstream's is `!lit.ref`.
A module-scope `ref` binding has no interface carrier, so a package refuses
to export one. `declare_loop_binder` also sorts the loop and comprehension
targets a `^` may move out of: one declared `ref`, or one not declared `var`
over a reference `__next__` result, is in `Checker::reference_binders` and
reaches no tracked root; one neither `var` nor `ref` over a yielded value
(`BorrowValue`) is in `Checker::owned_value_binders`, whose name cannot be
assigned but whose storage `transfer_verdict` (`places.rs`) moves out of,
as upstream's bind pattern holds the `__next__` result in the binder's own
memory.

No struct field is a reference by declaration, as upstream has no `ref`
field: the pin rejects `var src: ref[o] T` at parse
(`assets/parse_error/ref_struct_field.mojo`), and Mojito's parser rejects
it with the pin's words. A field whose type is a reference is an ordinary
`!lit.ref` value field: a read of it yields the reference value, a store
stores one, and a fieldwise parameter's convention is its type's
(`fieldwise_conventions`).

The emitter decides by the same declarations. Whether a place holds a reference
that a read goes through and a borrow forwards is `place_holds_reference`: a
whole root holds one when it is a `ref` binding (`binds_reference`), and no
member or element ever does. A handle's type (`place_handle_ty`), a stored
handle's forward (`stored_handle`), an augmented assignment, and register-type
closure's read-through all ask it, never a place's `RefType` type. A
capture reads through only a captured `ref` binding
(`CheckedCapture::binds_reference`). A closure storage's by-reference capture
(`CheckedStorageField::reference`, upstream's `isByReferenceCapture`) is a
`!lit.ref` value field over the storage's origin parameter: its `__init__`
takes the capture as a `ref` parameter and stores the reference with a
`lit.ref_store`, and the body loads it with a `mojito.ref_make` of the field
and a `lit.ref_load`, as upstream's `ClosureEmitter` spells `lit.ref.store` and
`lit.ref.struct.ger` + `lit.ref.load`.

Both backends decide by the same declarations. The VM and Pliron read through
or write through a stored handle only where `place_holds_reference` says a
place holds one (`lower-memory`'s `holds_reference`, in its `lit.ref_load`,
`mojito.ref_make`, and capture lowering), and re-borrow one only from a whole
`ref` binding's slot: a `mojito.ref_make` of a `!lit.ref` field's place is the
slot's address, whose reference a `lit.ref_load` loads; a walk chases a handle
mid-place only at a non-final pointer step, and a whole slot holds an address
only when its declaration says so (a `ref` binding, or a parameter slot typed
as a reference to the value it declares). A call passes an operand as its
`!lit.ref` pointer only when it is an address, upstream's `LowerArgConventions`
fact: a `ref<P>` against the `P` its parameter takes, so a `!lit.ref` value
passed at a `!lit.ref` parameter is passed by value. The VM holds a reference
of either tag as its referent's address, and reads a root slot's address
through only where the slot's declaration makes it an address (a `ref` binding,
or a parameter `address_parameters_of` passes by address).

A call's result is a reference by the same rule: the callee's `ref` result
convention, never its result type. The check records the reference as
`NodeFacts::reference_result` where the call binds its result
(`Checker::record_reference_result`, from `method_reference_result` and the
free-call tails of `infer_callable_ty`/`infer_generic_call`) and types the
expression as the referent; a getter's view and interior facts and a `ref`
binding read that recorded convention. The seal wraps the call in an
`ImplicitOp::ReadReference { reference }` node, its innermost implicit
operation, as upstream's call hands back the `!lit.ref` its expression reads
through. It is a use (`ImplicitOp::is_use`): the emitter's handle of it is its
call's carrying the reference (`Node::read_reference`, read by
`Node::reference_result`), and the consumer decides, as upstream's emitter
requests an lvalue's category, whether to keep the handle (a `ref` binding, a
`mut`/`ref` argument, a receiver, a projection) or load it. A subscript a store
writes is its accessor pair, whose getter's contract keeps the reference the
store goes through, so the seal wraps no read over it.
`reflect[T].field_ref[idx](s)` is `CheckedOp::FieldRef { base, step }`, the
seal's replacement of its call, read through the same way. The iteration plan
(`iteration_binding_plan`) reads `CheckedIteratorCall::reference_result`; the
elaborator reads no destination type, binding a call from its record alone
(`infer_call`). The executable result types (`CheckedCallContract::result_ty`,
a call op's result) stay the reference value, as upstream's `lit.call` returns
`!lit.ref`; no reader takes the convention from them, so a call returning a
reference-typed value is an rvalue of that type.

A statement's node keeps a name's source spelling after the emitter has assigned a
shadowed declaration a suffixed slot, so the emitter resolves
identifier writes through the checked `OwnerId` exactly as it does reads; the
two halves of augmented assignment cannot select different same-spelled
bindings.

Public collection types, including heterogeneous `Tuple[*Ts]`, cross the
checked boundary as `StructType` with their concrete type arguments.
A compile-time parameter list is a `!kgen.param_list<T>`, whose elements all have the
type `T`: the verifier refuses any other, and so do `ParamListAttr` and
`ParamListConcatAttr`. `!kgen.struct` (`kgen::types::StructType`) is the
compiler-private heterogeneous pack carrier and is never the type of a public tuple expression. `VariantType` is
the compiler-private tagged-union storage of the bundled
`__VariantStorage[*Ts]` field behind `std.utils.Variant` (gated on
`bundled_stdlib_declaration`, never the type of a public expression); it
retains alternative order at the checked boundary. Storage construction and the
parameterized `isa[T]`, projection, and `unwrap[T]` operations record the
selected alternative as their `CheckedOp::Variant`'s `VariantOp`; the emitter
therefore receives a numeric tag and never guesses one from source spelling.
The public `Variant` API, its conditional conformances, and its
`__eq__`/`__hash__`/`write_to`/ `write_repr_to` bodies are Mojo in
`stdlib/std/utils/variant.mojo`, specialized per instantiation and per
type-keyed call like any variadic struct. A variant value is its native layout:
the payload union followed by the tag.

Trait refinement is flattened during checking: inherited method and associated
compile-time requirements become part of the refined contract, and a refined
bound satisfies its ancestors. Trait defaults follow upstream's
`StructEmitter`: each default is its trait's member `Trait.method` (the
requirement's binder owner, signature-qualified when overloaded), a method of
its trait over the trait's `Self`: the trait's one compile-time parameter
`_Self` (`TraitDeclaration::self_binder`, owner the trait, slot 0, which
`DeclaredTrait::param_list` declares, as a struct's list declares its binders), enclosing the member as a struct's binders enclose its
methods, so the member's own parameter list does not hold it and its receiver
`self: _Self` binds it. It stays in its trait statement: the elaborator
elaborates its body in place as its trait's method's, and the check checks it
once after the source-order walk, in its trait's scope
(`Checker::enter_trait_scope`, where `Self` is the `_Self` binder) through the
same `Checker::check_member` as a struct's method, so its body calls any module
function wherever declared (as at the pin). Its signature is recorded at its
trait's method sites (`GenericSite::Method`,
`AnnotationSite::MethodParam`/`MethodReturn`, keyed by the trait's name and the
method's position), where `check_trait` records a bodyless requirement's over
the abstract `Self`, as upstream's trait declares each requirement's function
type; its trait's checked op holds each as `CheckedTraitMethod::signature` and
a default's body as `CheckedTraitMethod::default` (a `CheckedTraitDefault`),
and the emitter lowers it through `member_functions` as a method with a
receiver (`LoweringUnit::TraitMember`, `MemberOwner::Trait`), its receiver
typed by the trait's binder and its calls on `self` dispatching through the
bound. The census's method-owner lookup (`parameter_rules::method_struct`) reads a
trait member's enclosing binder from its trait's declaration, and the
elaborator keys each instance of the member on its trait's `_Self`, bound from
the forwarding call's receiver and leading the member's own arguments
(`Specializer::trait_owner_binders`), so `Greet.hello`'s instance for a
conformer `S` is spelled over `[S]` as upstream names it in the
enclosing-parameter suffix, and two conformers never share one. A package
places it in its trait's declaration record. A trait's check records each of
its defaults in its `TraitInfo` as a `trait_defaults::DefaultShape` naming its
requirement row by overload index, which a package exports in the trait's
declaration interface. Each conformer gets one stub per inherited default, as
upstream's struct declares them: the check counts every stub in its overload
prescan (`plan_default_wrappers`), so a spelled method sharing its name is
qualified as an overload. After the struct's spelled signatures, each stub
resolves at the conformer, as `signatureResolveDefaultTraitFnStubs` does, and
drops only when an own member satisfies it as it would satisfy the default's
requirement (`default_is_provided`, by `method_satisfies_requirement_under`, as
`filterOverloadSetForValueType` filters the struct's overload set). An own
member of the default's parameter shape that returns, raises, takes its
receiver, or is available otherwise stays beside the wrapper, whose symbol then
carries `$gen` (`MethodSig::generated`, `SignatureKey::with_generated`) so the
two lower apart; a call of either is ambiguous unless exactly one does not
raise, as at the pin, and a conformance whose same-signature candidate is
constrained by a clause it cannot prove is not met (`verify_conformance`). The
struct's declaration records each dropped stub
(`StructDeclaration::provided_defaults`), so a package's overload sets still
count it. A surviving stub becomes the wrapper the check builds, as
`synthesizeDefaultTraitMethodWrapper` builds one from the trait function's
resolved signature: it registers its signature from the default's, with `Self`
the conformer and its binders owned by the wrapper (`ParamList::owned_by`),
and, after every trait member, checks its body, one method call of the trait's
member on the receiver, which binds the trait's `_Self`, with every argument
and forwarded binder passed on (`populateDefaultedTraitFunction`). The wrapper
is never syntax of its struct: its sites follow the spelled methods' indexes,
and `CheckedProgram::default_wrappers` carries it to the emitter, which lowers
it through the same `member_functions` as a spelled method. Its declaration is
`nodebug` (`CheckedDefaultWrapper::INLINE`), whatever its struct, as
`synthesizeDefaultTraitMethodWrapper` sets it, so `inline-parametric` replaces
a statically resolved call with the wrapper's forwarding call, and only a
dispatched call reaches a wrapper instance, as on the pin. Its parameters'
defaults are its member's, held once by the member's lowered declaration, as
upstream's wrapper takes them from `getTraitFunctionSignature`: the declaration
pass's `adopt_member_defaults` (`mojito-emit/src/declare.rs`) copies them onto
the wrapper's declaration once the package is attached, an evaluated default
applied to the wrapper's instantiation of the member
(`ArgDefaultPayload::Evaluate`'s `arguments`, the wrapper's own declared
parameters, which are the member's under its owner), so the elaborator binds the member's
default function from the wrapper's binders. Defaults are inherited per
overload; an explicit struct method suppresses a default it satisfies, and two
different defaults reaching one conformer are rejected as at the pin. So an
importer checks no library default and reads no library trait's syntax: a
`Writer` conformer's `write` calls the package's `Writer.write`. The member's
body keeps the source's `Self`, which the trait's scope binds to the `_Self`
binder as upstream's name resolution does. No module binding names a member:
the check records its signature on its trait's default
(`DefaultShape::signature`), and a wrapper's forwarding method call selects it
through the trait's record (`Checker::trait_member_signature`, read by
`resolve_receiver_method`), own or imported, statically resolved to the
member's symbol with the trait's `_Self` bound to the receiver's type, as a
struct method's signature is its struct's binders at the receiver's arguments,
while the member's declared signature, over the binder, decides each argument's
convention, as upstream's wrapper names the trait's function. The emitter and
the VM retain static dispatch and need no trait-object representation.

Associated compile-time members may be monomorphic or parameterized.
`TraitComptime` and `StructComptime` retain a name and requirement/value plus an
optional member-local parameter list (type, value, and origin parameters, with
the `//` infer-only boundary), and `Type::Assoc`/`ParamType` carry application
arguments (`PayloadTyArg::Ty`/`Val`/`Origin`, the origin erased from the runtime
ABI like a pointer origin). A type-parameterized member instantiated by a
conforming struct resolves concretely by substituting those arguments into the
member's lowered template. The bundled owned iterator protocol uses the
monomorphic `IteratorOwnedType` member. Current Mojo's borrowed
`IteratorType[iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]]`
and the dependent application `Self.IteratorType[origin_of(self)]` parse, check,
and arity-validate.

A struct's own origin arguments are part of its checked identity:
`StructType` carries one argument per declared parameter in declared order,
each `Origin`/`OriginSet` binder's `PayloadTyArg::Origin` **in place**,
infer-only ones included (bound by keyword, `VariadicList[origin=o, T, owned]`,
or left unbound), as upstream's `!kgen.struct` attributes sit
(`P[origin_of(xs)]` and `P[origin_of(ys)]` are different types, as upstream).
The argument is one typed attribute, the origin cast to the type its parameter
has beside the other arguments (`DeclaredParams::convert_origins`, which
`verify-parameters` asks again of a struct type, a call, and a function's
constant). An `OriginSet` binder's is upstream's `#lit.origin.set`
(`OriginSetAttr`), which holds each origin without its cast, sorted by
mutability and then by value, and whose type is `!lit.origin.set`
(`OriginSetType`). It converts to any other set where two
`Origin` arguments must agree (`AstType::arguments_coerce`), binds an
already-bound binder without conflict (`bind_origin_argument`,
`origins/construct.rs`), and carries for exclusivity
the set the argument's own type holds (`record_held_sets`,
`origins/exclusivity.rs`). Each origin's `mut=` binder holds its slot in place
too (`Span[True, Int, o]`), so `Span[mut=True, …]` and `Span[mut=False, …]` are
two types: the origin's mutability where the checker decides it (a place's
owner's, a cast's or a static origin's `False`, an explicit `mut=` keyword's
value), and the read of the enclosing `mut=` binder that decides it (`Span[m,
Int, o]` in `def f[m: Bool, //, o: Origin[mut=m]](s: Span[Int, o])`, whose
signature scope holds `m`), `Self`'s own binder's read in a struct body, and
the unsolved node (`DeclaredParam::unsolved`, upstream's `?`) where nothing
decides it yet, which is to the `mut=` value what an `UnknownAttr` is to
the origin: an unbound origin's, and one a binder out of scope decides. A call
binds its callee's `mut=` binders over the whole declared list
(`Checker::call_values`, from `declared_call_arguments`) in every type it
substitutes, and leaves a read of one the call leaves unsolved unsolved
(`Checker::defer_mutability_reads`), so no callee binder reaches a caller. An
origin rooted at an argument (`origin_of(self)`, `origin_of(xs)`) has that
argument's mutability in its signature as in its body, as upstream's signature
emits each argument at its
convention's origin: `True` for a `mut` or owned argument, `False` for a read
one, and a `ref` argument's clause binder's `mut=` binder (a bare `ref`'s
implicit `x_is_mut`), which a call binds from the receiver or argument it
lends. A pointer over the receiver's origin (`Pointer[Int, origin_of(self)]`)
takes the same mutability (`Checker::argument_mutability` through
`pointer_origin_arg`, read off the origin's type), so a read `self` method
returns a read-only pointer; a call rebases the pointer's origin onto the
receiver but keeps a fixed `mut`, and rebinds only a bare `ref self`'s
reference binder to the receiver's, a field of a declared `ref[o]` argument's
being `o`'s (`Checker::rebase_self_place_pointer`). Outside the declaring
method, an instance's own governed `mut=` argument, closed or a caller's binder
read, binds its origin binder's `mut` at substitution
(`StructInfo::instance_substitution`), as upstream's instance carries it, so no
caller's receiver stands in for it. A closure storage declares an origin binder
per captured reference after the enclosing binders it is applied to
(`CheckedClosureStorage::origin_parameters`), so its instance's captured
origins sit at their binders as any struct's do. The checker builds an instance
over the struct's generator under `Checker::origin_mutability_slot`
(`Checker::place_struct_origins`). Every phase reads a `mut=` binder's
value from its governing origin binder
(`DeclaredParams::governed_origin_position`): the
first origin binder naming it that is no raw `_mlir_origin` binder, since the
raw binder's `LITOrigin[m]` names `m` too but only holds what its sibling
decides. Because the checker relates bound origins by its own rule (an
`ImmOrigin` cast of storage binding as the storage), its comparisons leave a
`mut=` value both sides' origins bind to those origins
(`Checker::converts_by_origins`, `defer_bound_mutability`),
while a `mut=` value spelled over an unbound origin (`Span[mut=False, Int, _]`)
still decides, so a mutable span converts through the implicit immutable-view
constructor, as upstream's does; an unsolved value agrees with any
(`AstType::coerces`), and no `mut=` value changes a layout
(`TypeDeclInfo::translated_type`, the checker's rebind check). Every reader
pairs a list of binders with an instance's arguments by kind
(`DeclaredParams::aligned`): an argument view, which
declares no origin binder, skips the instance's origins, and a list that
declares them in place reads them where they sit. The whole declared list pairs
with an instance of any shape, an erased one (no origin) or a call's argument
view (no `mut=` slot), so a reader keyed by the argument view takes an
instance's arguments through `DeclaredParams::view`
(`StructInfo::view_arguments`, `StructReads::view_arguments`) rather than
skipping arguments by kind. An elaborated instance keeps each `mut=` slot, as
upstream's `Q[True, o]` and `Q[False, o]` are distinct types: the elaborator
keys it on every binder but the origins (`DeclaredParams::instance_view`),
`close_type` closes the slot (`StructCatalog::closed_mutability`) to the `Bool`
its origin decides or a binder the instance binds (a member's receiver, or a
declaration's own `mut=` binder beside an origin the instance erased), and
erases one no binding decides, or one naming a binder the generator removed, to
`_REMOVED_ARG` (`interp::UninitMemAttr`), as upstream's generator spells a
parameter it does not bind. A parameter typed by a struct with an unbound origin
(`Span[T, _]`) declares that origin's binder pair, so its instance keys the
slot. A closed instance still meets an erased one where a generator removed the
binder: the
elaborator's `bind_value` lets `_REMOVED_ARG` yield to any value, the
verifier's `erased_struct_agrees` admits the edge, and the VM thaws a frozen
value of the closed instance as the erased one its parameter declares.
`verify-parameters` rejects an instance of a struct that holds other than one
argument per declared parameter, each origin and each `mut=` value at its
binder's position (`misplaced_argument`), as upstream's
`LIT::StructType::verifySymbolUses` does, aside from a struct that spells its
pack element by element (R3532). It rejects an application to no argument of
any struct declaring parameters, unless the struct is keyed on one type pack
(`Tuple()`): a member's receiver, like every own-type spelling in its body, is
upstream's `Self`, the struct at every declared parameter
(`DeclaredParams::own_arguments`, which the emitter's `own_type` applies and
the checker's `StructInfo::self_instance`), so no bare spelling stands for
the owner. A call of a member is checked against its declared types at the
owner instance its `Self`-typed operand carries (`kgen/call/verify.rs`), so
`Counter[length]`'s method building a `Counter[length + 1]` passes it to
`__moveinit__`. An `UnknownAttr` marks a slot the use site infers (a
bare or `_` parameter or initialized-local annotation, an alias body);
A `ParamDeclRefAttr` in an instance is the struct's own binder, rigid inside
its methods. `origin::coerces_to` is the instance rule: unbound accepts
anything, everything else demands identity, a field or element projection of the
slot's origin (`origin::is_specialized_within`, upstream's
`isSpecializedOriginWithin`, which `OriginType::covers` asks first), or
containment. An instance's origins erase below the checker exactly like a
pointer origin — the type mangler and the specialization encoder emit one `O`
marker at each origin's position and the
overload key none, the ops' verification compares struct arguments with their
origins set aside, monomorphization treats origin-differing instances as one
(the native instance key erases its arguments' origins, since the instance
symbol spells none — keying on them would mint a second instance under the
first one's symbol), and the checker's instantiation records reset it to
unbound so a place origin (a per-check owner id) never makes an instantiation
look new across passes. An instance's bindings are its key's origin-erased form
(`Bindings::erase_origins`, sharing the key's one erasure
`mojito_dialect::type_facts::erase_origins`), as upstream binds a type parameter
to a type whose origins read `origin={ }`, so no caller's binders or places leak
into the instance whichever caller demands it first. A pointer's erased origin
keeps the closed mutability it carries, since that is upstream's `Pointer`
`mut` parameter: `Pointer[mut=True, …]` and `Pointer[mut=False, …]` key two
instances, and the instance symbol (not the overload key) spells it
(`Pointer$Vtrue$Int`). A folded `Pointer` receiver is an owner instance as an
instance-named struct is (`self_instance`), so a member that keeps the struct's
`mut` leads its key with it. A `!lit.ref` slot an inlined instance binds a pack
element to compares its element with the caller's register's modulo erased
origins. The post-elaboration inliner gives a value an inlined instance returns
the call's own type where the two agree once erased, so a caller's dereference
of `id(Pointer(to=x))` keeps `x`'s origin. The instance's own origin binders
and its body's own places stay symbolic, as upstream keeps an instance's origin
parameters unspecialized (`$0`, `$1`), so concrete ops admit an origin's
`ParamDeclRefAttr`. A method instance's `Self` is likewise its receiver's
type, whose owner origin binders stay symbolic, as upstream spells it
`::Span[$0, $1, $2, $3]`, the same type an explicit `Span[T, origin]` names.

A replacement returns a type that names no parameter as it came
(`kgen::utils::is_parametric`), and answers a type or a parameter it has already
replaced in the same scope from its memo (`parameter_replacer::Replacing`).

An `origin_of(self)` argument on a trait method's *abstract* signature has no
bound `self` place, so it lowers to the symbolic `SelfOriginAttr` — the
origin a view result names as its receiver's slot `*[0,0]` — which
carries the receiver origin through the associated-type application and, like
every non-`Place` origin, erases from the runtime ABI (collapsing to the single
mangling marker). A conforming struct then resolves the origin-parameterized
member concretely, so a requirement returning `Self.IteratorType[origin_of(self)]`
is satisfiable and conformance succeeds. The borrowed `Iterable` proof protocol
uses this origin-parameterized member, and the bundled List/Set iterator
carries its origin in place (with an infer-only `Bool` binding its
`mut=`, which erases), iterates itself through upstream's
`IteratorType[...] = Self` alias, borrows its source through a `Pointer` field, and
yields element references whose mutability the checker resolves from the
source at each loop site. Concrete List/Set/Dict borrowed iteration
keeps its checker-attached interior `element` loan; the mapping iterators
remain snapshot/copy bridges until mapping invalidation lands.

Trait method requirements retain `raises` and an optional concrete error type.
A nonraising implementation may satisfy a raising requirement; a raising
implementation must not widen the requirement's error family. Bounded method
selection substitutes that contract, records it on the checked call expression,
and passes it through the emitter to the call op just like direct dispatch.

Mojo defines one additional directional refinement for methods named
`__next__`: a concrete `ref[o] T` return may satisfy an abstract value return
`T` when the referent is identical and `T: Copyable`. It does not apply in the
reverse direction or to linear referents. Trait registration retains the
concrete reference ABI, while the abstract call contract carries
`CheckedResultAdapter::CopyIteratorReference`. The adapter survives in
parametric ops; once the elaborator names the witness, it tests that
declaration's return ABI and, only for a reference ABI, writes the semantic
read and `__copyinit__` as ops: the `kgen.call` of the witness returns the
reference, and its `lit.ref_load` and a `mojito.value_copy` into the
destination follow the call's error region, as lowering reads a reference
result in a value context (`transforms::method_calls::read_reference_result`).
This ABI test is essential because a value-returning method may legitimately
return a reference-valued element. The ops' verification requires the adapter
on abstract value-result `__next__` calls; concrete ops, which holds no method
call, holds no adapter, so neither backend applies one.

Upstream has no method-call op: a method call is a `kgen.call` of the method's
function with the receiver as operand 0, and the callee's signature gives each
operand its convention. The emitter's `kgen.call` has that operand convention
(`passes_receiver`): a `kgen.call` of a function that declares a receiver,
other than an initializer's `out self`, passes it as operand 0, and the
remaining operands bind the callee's call layout, so operand *i* binds body
slot *i*. Upstream has no subscript op either: `a[i]` and `a[i] = v` are
`kgen.call`s of `__getitem__` and `__setitem__`. So is the emitter's subscript
(`crates/mojito-emit/src/subscripts.rs`): the call of the accessor in its
layout. What is written in the brackets is an operand only where the accessor
takes it as one, which its name decides before anything is emitted, as
upstream's `emitGetterSetterAccess` does: a `__getitem_param__` is called as
the method `a.__getitem_param__[i]()` with no operand, and `p[]` passes its
`__getitem__` or `__setitem__` no index, in the check as in the emitter. Either
accessor then fills its own run-time defaults. The emitter then emits a
method call that resolves to a declared method taking its receiver as the
`kgen.call` of that method's symbol (`crates/mojito-emit/src/methods.rs`, and
`call_resolved_methods` after an `inline-parametric` splice, before the
splice's lifecycle sites are named so a reference result's copy is one of them,
and after `RemoveUnusedParams`' removed-argument rewrite;
`directly_called_method` answers which do, as `transforms::method_calls`' does
over the ops), reading the receiver's facts from the declaration and the
receiver operand's mutability, a reference result's copy adapter becoming a
read and copy after the call's error region. The same rewrite makes a call
through a trait bound (its `__trait_dispatch.*` symbol) whose bound declares
the requirement the `kgen.call_param` of its witness (`kgen.call_param`,
`call_contract::method_witness`): the requirement the bound's trait declares,
named over the receiver's value type, as upstream's `kgen.call_param` over
`#kgen.get_witness<T, @Trait, "name">`. Only a `def(...)` bound's `__call__`, a
dispatch symbol no bound declares, and an unresolved call stay
`mojito.call_method`. The elaborator reads a witness call back in the
method-call form as it substitutes an instance
(`witness_calls_as_method_calls`), and `inline-parametric` folds one the same
way, restoring the witness call when the fold leaves it; it rewrites every call
it resolves into the `kgen.call` of the method's instance, drop lowering writes
each destructor call as a receiver `kgen.call`, and `canonicalize`
devirtualizes a closure's method call into one. Concrete verification rejects a
`mojito.call_method` and a `kgen.call_param`. Every reader that binds a
`kgen.call`'s operands to a declaration asks `passes_receiver`: the verifier,
the by-address operand contract (`call_contract.rs`), `RemoveUnusedParams`'
operand removal (`removed_call_operands`), `inline-parametric`,
`LowerArgConventions`, and the ownership readers of a `deinit` receiver
(`mojito_dialect::consumes`). The VM binds a receiver `kgen.call`'s operands as
any call's, by the callee's parameter `Binding`s, and the native backend lowers
the `kgen.call` it imports as any call
(`kgen_to_llvm/lower_kgen_to_llvm/calls.rs`).

Opaque trait-bounded collection indexing uses the requirement signature for its
index and result types, then executes through concrete dunder dispatch after
erasure. The library's `Indexer` contract is modeled separately: an index that
is `Indexer` (a declaring struct or a bounded type parameter) normalizes. When overload
selection needs an `Int` index and no direct subscript overload accepts the
source index type, the checker records the exact `__mlir_index__() -> Int`
normalization. Lowering evaluates the source expression once, emits that selected
call explicitly, and gives the later index operation its `Int` result; a backend
does not rediscover the conversion from the runtime value. The VM uses `Int` for
that result because it has no distinct MLIR index representation.

Scalar operators, comparisons, conversions, and rounding are typed through
their dunders, not ad-hoc numeric rules. An operator over a type parameter is
the call of the requirement its bounds declare (`Comparable`, `Equatable`, or a
user trait declaring `__add__`); as at the pin, no library trait names the
arithmetic, bitwise, or shift operators, so the compiler knows none.
Conversions (`Int`/`Float64`/`Bool` via `__int__`/`__float__`/`__bool__`) and
`abs`/`round` (`__abs__`/`__round__`) route the same way for concrete structs,
matching the paths opaque parameters already used. Builtin scalars keep
primitive execution (`mojito_dialect::mlir::{binary_lane, unary_lane}`) behind
the protocol, except `+`, `-`, `*`, `&`, `|`, `^`, `<<`, `>>`, prefix `-` and
`~`, and the in-place operators `+=` through `>>=`, which are `SIMD`'s declared
dunders, called as a struct's are and spliced by `inline-parametric`, their
`pop` ops what the backends run. `~` is `__invert__`, upstream's `self ^ -1`,
so no such op reaches a backend from a `SIMD`; a struct operand dispatches
through its dunder, as the `abs`/`round`/`Int` builtins do. The checker checks
a struct operator as its dunder's method call, as upstream's `emitBinOpCall`
and `UnaryOpNode::emitArith` resolve it: `an op b` is `a.__op__(b)`, else, when
the right operand is a typed struct and the operator has a reflected form,
`b.__rop__(a)` (comparisons have none), and `-x`/`~x` is
`x.__neg__()`/`x.__invert__()`. Selection is the method call's
(`infer_operator_method_call`, which answers `None` without recording anything
when no candidate takes the operands, as upstream's speculative
`lookupAndResolve` does), so the operator records the whole selected contract
(`CheckedCallee::contract`): its receiver convention, its raise effect, and its
right operand typed and converted by the selected parameter, so a display or a
leading-dot operand there is built as that parameter's type. The emitter lowers
it through the spelled call's own lowering (`method_call`; a reflected one
through `operator_call`, which lowers the left operand, its argument, before
its receiver, in source order), so every pass that reads calls reads it as one,
a `var`/`deinit self` dunder included. Its result lends what the method's does
(`CheckedOp::operator_call` names its receiver and argument for the loan
rules): an operand a view or pointer result borrows lives as long as the
result, and any other operand's owner dies at the call. A tuple is the bundled
`Tuple` struct, so its comparison is the call of `Tuple`'s dunder under the
dunder's `where conforms_to` clause; neither the checker nor the VM orders
tuples structurally. A comparison over a type parameter bounded by `Equatable`
or `Comparable` names the bound's requirement
(`__trait_dispatch.__lt__$ov$Self`), so it too is a call; the elaborator reads
a struct instance's witness table for it and clears it at a builtin one. Any
other operator over a type parameter names no dunder; the elaborator retargets
it at each instance. A chained comparison has no occurrence per link, so its
own record holds one `CheckedCompareLink` per link (the selected dunder and,
for a struct's, that method call's contract, which the check moves off the
chain's occurrence after each link), and the emitter emits each link as that
dunder's method call whatever its receiver's type, as a lone operator is, with
the contract's receiver convention and result type; through a bound (a
`where`-refined one included) it is the call of the requirement the bound
declares (`Emitter::chain_link`). A `reflected` link is its right operand's
mirrored comparison (`0 < v < 9` links `v.__gt__(0)`), so the emitter swaps the
two operands' roles: the right one is the receiver, bound, addressed, or lent
as one, and the left one the argument, both still evaluated in source order. A
middle operand is evaluated once, unconverted: the conversion each link's check
records at it moves onto that link (`left_adjustments`, `right_adjustments`),
and the emitter applies it to the link's own read
(`Emitter::value_adjustments`), as upstream's call binding converts an argument
per call. A link writes its right operand, then converts and loads both, as any
call does. Right after the first link, the first middle operand becomes an owned
temporary: a place is copied into a hidden `$chain_middle_r<N>` slot, which drop
elaboration destroys after the second link or on the first link's false edge; a
temporary stays in its own slot, and so does what a `^` names, which stays usable
after the chain unless a link consumes it. A later middle place is read where it
lies by both of its links. That temporary is an rvalue, so the check rejects a second link whose
dunder takes `mut self` (`infer_compare_chain`). A link whose dunder takes a
`mut` or `ref` receiver or argument lends that operand's place by its mutable
address, as any call does, and records the link's argument conventions, receiver write, and its own interior
invalidations (`CheckedCompareLink::interior_invalidations`), which the check
moves off the chain's occurrence per link. Every middle a place holds is read
again from it by the next link (`Middle::Lent`, `Middle::Owned`), and the first
middle's copy reads what the link wrote. A `var` parameter takes a copy of a middle
that is a place, and consumes one that is a temporary or a `^`, which the next
link then uses uninitialized, as at the pin (R2334). A `read` receiver of
a register-passable type passes as a value, a computed middle (`m > k + 50 <
1000`) included: the link records it (`CheckedCompareLink::receiver_by_value`),
since a middle, held for both of its links, has no read of its own. Which
operands a link lends, addresses, or consumes is one rule (`Link::taken`); the
emitter builds the chain link by link (`Emitter::compare_chain`,
`crates/mojito-emit/src/comparison_chains.rs`).

Augmented assignment (`place OP= rhs`) on a user-defined value dispatches to
the dedicated in-place dunder rather than the binary operator: the checker
selects `__iadd__`/`__isub__`/… as a full `mut self` `CheckedCallContract`,
which the seal makes the statement's own field
(`CheckedStmtOp::AugAssign::inplace`), as upstream's `emitAugAssign` calls it
on the loaded lvalue, so lowering emits an ordinary receiver-committing
`mojito.call_method` (the mutation writes back through the receiver's slot,
alias, or reference handle) instead of an operator read-modify-write. A module
`def` call place (`text(s) += "d"`) has no selected-call contract; the emitter
reaches its handle through the place's own `ImplicitOp::ReadReference`. There
is no fall-through to `__add__`; a missing in-place dunder is a checker error.
A value of a bare type parameter whose bound requires the dunder dispatches
through the bound the same way, as the call `x.__iadd__(y)` would; a parameter
whose bounds do not require it keeps the operator path. The call's result
register takes the contract's `None` result, since a dispatched target names no
declaration. Native scalar targets keep the primitive operator path. A
user-struct nominal-subscript element dispatches the same way, the statement's
`inplace` applied to the element its place's accessor pair
(`CheckedSubscriptStore`, the subscript op's `CheckedSubscriptLValue::Store`)
loads. Through a mutable-reference getter the dunder is called on the referent
through the getter's handle, as `l[0].__iadd__(x)` is, so nothing is read out
or stored back. Through a value getter it is called on the getter's result in
its call-result slot, which `__setitem__` then takes (an owned value parameter)
or reads in place (a `read` one). Either way the RHS is the dunder's argument,
passed by its convention.

A subscript a value getter loads and a setter stores has no address. It is
upstream's `SubscriptDLValue`, and a field of one its `StoredAttributeRefDLValue`
(`DLValue`, `crates/mojito-emit/src/dlvalues.rs`). The checker records both
accessors wherever a use writes one: the target of a store, a `mut self`
receiver, or a `mut` argument. The seal makes them the subscript op's own
attribute (`CheckedSubscriptLValue::WriteBack`, `CheckedOp::subscript_lvalue`). Of a
subscript that is only read it records that the type declares a setter
(`CheckedSubscriptLValue::Load`), unless the use gives the subscript a destination.

- The value is formed where its expression is written (`Emitter::dlvalue`): its
  receiver and indexes are evaluated once, and no accessor is called.
- Each index is held as it was written (`SharedIndex`), as upstream's `CallOperands`
  hold it: a place, a compile-time value, or a temporary in storage of its own. Each
  accessor's call takes it as an argument of its own (`Emitter::accessor_indexes`),
  which reads a place again, calls that accessor's conversion, and takes a temporary
  out of its slot for an owning parameter.
- An index whose getter parameter names an origin of its own is converted once, where
  the subscript is formed: what a `*args` collector gathers, and a display a view
  borrows. The checker records each (`CheckedFormedIndex`) and selects the setter over
  the converted value, as upstream's `emitOperandsNeedingReEmission` has it do.
- Of any other display only the elements are held, as an `InitializerUValue` holds
  them. Each accessor constructs it at its own parameter, the setter by the
  construction in `CheckedSetterDisplay`.
- Each load calls the getter into a call-result temporary
  (`Emitter::load_dlvalue`). A field's is a copy out of the value around it.
- Each store calls the setter (`Emitter::store_dlvalue`). A store into a field
  loads the value around it again, writes the field there, and stores that value.
  So `s[i].x += f()` calls `f`, the getter, the operator, the getter again, and the
  setter.
- A call loads one with its other arguments and stores it once it has returned,
  the last loaded first (`WriteBacks`, `CallTail::write_backs`), as upstream's
  `afterCallActions.lvalueWritebacks` are. An operation that raises leaves through
  its error region before the store.
- A receiver that is itself one is loaded for each accessor call it serves
  (`SharedReceiver`), and stored after an accessor that may write it.
- A walrus over one keeps the value and yields it (`Emitter::walrus_dlvalue`): a
  `read` setter borrows what the walrus keeps, and an owning one takes a copy.

An assignment forms its target before it evaluates its value, whatever the target
is (`Emitter::store_place`, `Emitter::subscript_store`, `Emitter::assign_dlvalue`), as
upstream's `emitAssign` does. A target a reference reaches (`l[0]`, `f().x`, `p[]`)
holds that reference in a `$call_ref_r` slot with setup loans, so a value that
invalidates it (`l[0] = grown(l)`) is refused.

A pair that is only read is such a value too (`PairRead`,
`crates/mojito-emit/src/pair_reads.rs`).

- Its operands are evaluated where it is written (`Emitter::write_pair_read`), and its
  consumer calls the getter with its own other operands loaded
  (`Emitter::load_pair_read`). So `f(s[i], g())` calls `g` before the getter.
- A consumer that needs the value twice calls the getter twice: a middle of a comparison
  chain, and the left operand of an `and` or `or` whose result is not `Bool`
  (`Emitter::hold_pair_read`).
- A load runs the consumer's ordinary emission over the operands evaluated already
  (`Emitter::getter_operands`), so each construct has one way to take a value.
- A destination calls the getter where the subscript is written, as upstream's `ExprDest`
  has it do: a declaration's value, a `return`, an assignment's value, and an element of
  a display whose type is known (`Checker::mark_destined_reads`). A field of a pair's
  value takes no destination, and is loaded with the rest.
- A type with no `__setitem__` has no such lvalue, and its getter runs where it is
  written.

A `read` or `ref` of a field of a temporary holds the whole temporary, and lends the field
inside it. The temporary's destructor then runs once, after the use.

Two things still differ. A plain store records no getter, where upstream resolves one
and converts an index its collector gathers before the value (R3920). A field of a type
that is not `ImplicitlyCopyable` is used in place, where the pin refuses the copy (R3466).

Printing and `String()` require `Writable`. A custom `write_to` or
`write_repr_to` receives `Some[Writer]`; `Writer` and `Writable` are the
bundled traits (`std/format/__init__.mojo`). `Writer`'s default `write` writes
each heterogeneous Writable argument through its `write_to`; every
writable value, `Error` (the library struct of `std/builtin/error.mojo`)
included, declares its own `write_to` and `write_repr_to`, so no phase
formats a value on the writer's behalf. `String(x)` is upstream's overload resolution over the bundled
initializers (the `*Ts: Writable` pack initializer for anything but a
`StringLiteral` or `StaticString`), and `repr` is upstream's library
function (`std/format/repr.mojo`), which writes the value's
`write_repr_to` into a `String()`; no phase special-cases either. The VM's
buffer writer uses `String` as the `StringSlice` representation. A conformer without a `Writer`-fed `write_to` or
`write_repr_to` inherits `Writable`'s own default bodies, as upstream: each a
trait member forwarded to by the conformer's wrapper, over
`_reflection_write_to`, which writes `Name(` and each field through
`reflect[T].field_ref`, its `comptime assert` checking the field's
conformance where the default is instantiated. So
every `Writable` struct has both members, and neither backend formats a
struct's fields itself: a struct reaching display without its instance is an
invariant violation. A `SIMD` value (`Int`, `Float32`, a vector) writes
itself the same way, through its declared `SIMD.write_to`/`write_repr_to`,
which a call names, so neither backend formats a lane itself.
`String.format` supports automatic/manual fields, repr selection, escaped braces,
and accepts format-spec syntax; the scalar width/alignment mini-language remains
representation-level work rather than a return to deprecated `__str__` hooks.

Hashable values contribute to a caller-provided hasher through `__hash__(self,
mut hasher: Some[Hasher])`, the requirement of the bundled `Hashable` trait
(`std/hash/hash.mojo`; `Hasher` is declared beside it in `hasher.mojo`); a
conformer that omits it receives a synthesized field-by-field default at
elaboration (next to the `copy` synthesis). `hash`, `Dict`'s bucketing, and the
bundled `AHasher`/`Fnv1a` are ordinary stdlib code in `std.hash`, and so is
`SIMD.__hash__` (`std.simd`), which folds `-0.0` to `0.0` before calling
`_update_with_simd`. The compiler contributes only the `Bool`, `DType`, and
`StringLiteral` leaves: such a receiver's `__hash__(hasher)` is an intrinsic
that normalizes the value (a `DType` to its `UInt8` code, a `Bool` to
`Scalar[DType.bool]`; a `StringLiteral` materializes to `String` and hashes as
that struct) and calls the hasher's `_update_with_simd`, a generator over the
leaf's dtype and width that `native::mono` instantiates per leaf type and both
backends select by the lane shape of its value parameter (an erased run calls
the template with the binders read off the value) — and a constructible type
parameter (`H()` under a bound that is `Defaultable` or requires a nullary
`__init__`, as `Hasher` does) is a receiverless `kgen.call_param` over its
binder's `__init__` witness, which `native::mono` writes as the bound type's
default construction. A type bracket argument has no run-time form: as Mojo's
call carries a type parameter as an attribute, it rides the call's instantiated
arguments, and a forwarded binder (`hash[HasherType=Self.H](x)` in a body
generic over `H`) is a `ParamType` there, which substitution closes under
the caller's bindings (`Bindings.types`, keyed by `ParamRef`), as it closes
`DefaultHashBuilder.build_hasher`'s `Self.H()`, so an explicit `Dict[K, V,
DefaultHashBuilder[SumHasher]]` hashes under `SumHasher` on insertion as well
as lookup. A value bracket argument has no run-time form either, whatever it
denotes: as Mojo's `kgen.call` carries every parameter, a
`#kgen.param.decl.ref` or a converted value included, as its callee attribute,
the call carries each in its instantiated arguments, and each `CallParamArg`
slot of a call (`kgen.call`, `mojito.call_method`, `kgen.call_indirect`) names
its declaration and holds no register and no expression
(`Emitter::unnamed_param_args`). That holds for a closed argument (`tup[(1,
Tag(8, "x"))]()`, `s[1 + 2]()`, `f["x"]()`), one over the caller's own value
binders (`successor[n, 1 + n]()`, `below[Self.n, k]()`), one an `@implicit`
constructor converted (`dbl[4](x)` over `w: SIMDLength`), a callable binder it
forwards (`g[f]()`, `g[h[2]]()`), a value pack spread whole (`total[*mask]()`),
and a construction's (`Counter[4](1)`). The verifier rejects a call slot
holding a register before any resolution, a trait-dispatch call's included, and
the monomorphizer binds every binder from the instantiated arguments under the
caller instance's bindings (`bind_instantiated_arguments`), a
forwarded pack's list element by element (`elementwise_list`). A pack element's
construction (`Ts[k]()`) names its element by its witness's type alone, as
`get_witness` names it. A subscript's compile-time index (`t[1]` through
`__getitem_param__`) is no operand of its accessor's call: the call's
instantiated arguments carry the index, as `kgen.call`'s callee attribute does.
A call through a generic callable, whether a `def[...]` binder (`F[3]()`), a
generic lambda or nested `def`, an expression callee (`(hook.value())(x)`), or
a value of a `def[...]` bound (`func(a, b)` binding `width = 4`), carries the
check's complete solution, spelled or inferred, as its instantiated arguments
together with the contract they instantiate (`Emitter::value_target`), as
Mojo's `#kgen.bind_params` does; the verifier rejects one that carries none.
The caller's binders those arguments name stay bound in the instantiated
contract. The checked call carries a closed argument as a parameter attribute
(`CheckedParamArg::Attribute`, over `PayloadTyArg::is_parameter_attribute`), and the
emitter lowers no code for any argument. A construction's instantiated
arguments are the struct's followed by the selected constructor's own, the
layout its declaration restates them in (`Counter[4](1)` calls
`Counter[4].__init__`). A value parameter the call leaves to inference
(`size(Counter[4](1))` binds `n = 4`) has no slot at all: its value rides the
same instantiated arguments. The verifier accepts a value slot only where the
instantiated arguments hold it, a type argument's slot never holds a register,
and an instance keeps no slot. A compile-time value is checked against its
declared type closed under the call's instantiated arguments and the receiver's
(`owner_arguments`, a `SIMD`'s through its slots), and the checker closes
a declared contract the same way: the pin substitutes the whole parameter list
into a parameter's type before converting its argument, so `h: def(SIMD[d, 2])`
takes a `def(SIMD[DType.int32, 2])` at `d = DType.int32`. The checker closes a
method's callable contract, and a type parameter's callable bound, over the
receiver's arguments the same way (`method_decls_at_receiver`), and a type
parameter's callable bound over the call's own value arguments too
(`validate_callable_parameter_bounds`), so `SIMD.reduce`'s `FuncType:
def[width: SIMDLength](Self._T[width], …)` accepts an `int32` reduction.

Examples of syntax that may parse before it is fully implemented include richer
trait features and advanced expression/declaration forms that the VM does not
yet execute.

### Generic Bodies Are Checked Once

A generic body is inferred once, with its parameters symbolic, and nothing
above the waist derives, certifies, or clones an instance of it: the instances
a program needs are built below the waist by `native::mono` from the template's
ops, and every obligation an instance owes (a `rebind` equality, an implicit
copy, `Movable` at a transfer, the availability of a closed method call) is the
elaborator's to judge per instance. The living contract is
[`docs/notes/generator-contract.md`](notes/generator-contract.md).

- **Selection is bound once.** A call inside a generic body is bound while
  the body is checked, and every instance inherits that overload and never
  ranks the set again, as the pinned Mojo binds a call while it checks the
  generic body.

### Overload Resolution

Top-level functions, methods, trait requirements, and constructors may form
overload sets. The checker represents a repeated top-level `def` name as
an `OverloadSet` (`checker/scopes.rs`), a value a scope binds beside a typed
one (`ScopeValue`), as upstream's `OverloadSet` is no type. `Checker::lookup`
answers a typed value's type alone, and `Checker::binds` whether a name is bound
at all. An expression that names a set has no type until its destination gives one
(`Checker::selected_overload`, `infer_toward`). Struct and trait methods use a
per-name list of `MethodSig`s.

Duplicate-equivalent signatures are rejected. Distinct arities are naturally
different signatures, and same-arity signatures are allowed when their parameter
types differ.

At a call site the checker:

1. collects the candidates for the source name
2. filters candidates by call shape, explicit type/value arguments, and argument
   type compatibility
3. ranks surviving candidates lexicographically by conversion count, variadic
   use, a non-empty collector, fewer implicit copies into `var` parameters,
   parameter-signature length, then how a variadic candidate binds the rest of
   the arguments (more bound by value, then fewer `ref` parameters), and the
   generic/concrete tie-break. The copy a place costs a `var` parameter is
   charged to every candidate — a method's and a constructor's as much as a
   free function's — while the collector, by-value and `ref` terms decide
   between variadic candidates alone, since outside a pack the pinned Mojo
   follows different rules for a trivial value handed to a `var` parameter. A
   method is ranked by its own compile-time parameters, not its owner's. A
   string literal a type pack absorbs counts the conversion its
   materialization to `String` costs a regular parameter
4. accepts the unique lowest-score candidate
5. rejects no-match and tied-best cases

This first-pass ranking includes validated, nonraising user-defined `@implicit`
constructors. The checker records the uniquely selected converting constructor
at the source expression and the emitter emits that call before its consumer.
For example, a typed `String` value selects `f(x: String)` over `f(x: Int)`,
and an exact `Int` argument selects `f(x: Int)` over a candidate requiring
widening. A bare integer literal passed to both `f(Int)` and `f(Float64)` is
ambiguous because it can materialize as either. Alpha-equivalent generic
declarations are rejected, while generic overloads with genuinely different
bounds receive distinct lowered symbols that include those bounds. Nested-def
overload sets are rejected until the lifting path can preserve their selected
identities safely.

The important architecture point is that overload selection is static. The VM
does not inspect runtime value tags to choose between same-arity candidates.
The checker records the result on the checked op's callee (`CheckedCallee`: its
resolved `target`, or the full selected `contract`), as upstream's `kgen.call
@callee<…>` carries it; the emitter carries it into the ops, which preserves the
selected callee through execution. A source-span map remains only for
compatibility queries and is not a semantic lowering input.

### Generic Implicit Conversions

Implicit conversion lookup first resolves the contextual target struct. For a
parameterized target such as `Box[Int]`, Mojito substitutes those checked
arguments into converting constructors before testing source compatibility and
constraints. It diagnoses ambiguity after substitution and records the selected
specialized constructor identity for the emitter. The same deterministic
ranking compares exact/coercing candidates, user conversions, variadic use,
the implicit copies a place costs a `var` parameter, signature length, and
generic/concrete specialization; the VM never repeats overload or conversion
selection dynamically.

### Borrow Checking In The Checker

The borrow checker currently lives with call checking because the checked
operation is local to one call expression.

For each argument, the checker classifies the operation:

- ordinary read/shared borrow
- `mut` exclusive borrow
- `ref` borrow, exclusive only where the declaration makes its origin mutable
  (`CallReferences::writes_argument`), as `ref[o] b` over `o: MutOrigin` does
- consuming move via `^`, exclusive unless the value is passed by value

It then applies the mutable-XOR-shared rule by the storage each argument's
origin names (`Checker::check_argument_origin_exclusivity`), its own place and
the origins its type carries judged alike. A `ref` binding names its referent
(`Checker::designated_places`), so `f(r, x)` under `ref r = x` conflicts. The
checker is place-sensitive enough to allow disjoint field borrows such as:

```mojo
f(mut p.a, mut p.b)
```

but reject conflicting uses of the same root/place such as:

```mojo
f(mut p, p)
f(mut p, p^)
```

A subscript whose checked accessor returns a reference at an element of its
object's own origin (`Tuple.__getitem_param__`'s
`ref[origin_of(self)._get_element[idx]]`, upstream's `#lit.origin.element`) is
that element's place, so `f(mut t[0], mut t[1])` is allowed and
`f(mut t[0], mut t[0])` rejected. A pointer's subscript is at the origin the
pointer's type names, so `p[].a` over `var p = Pointer(to=s)` is `s.a`
(`Checker::subscript_reference`). At an origin that is no single place, a union
of places or an untracked origin, the subscript and the fields below it are at
that origin (`Checker::place_origin`). A pointer at the function's own origin
parameter keeps the place `p[…]`. Paths compare as upstream's
`OriginPath::mayOverlap` compares them (`origin::may_overlap`): two
closed indices that differ are distinct elements, and two that differ with a
symbolic one among them may be one element, unless the scope's assumptions
prove one such pair unequal (`Checker::may_alias`). A `comptime` alias folds to
its constant first. Any other subscript stays a dynamic index that overlaps every
element. An element is part of its base value, so
`origin::union` absorbs an element beside its base, a declared origin covers
the fields and elements of it a body returns, stopping at an interior
(`origin_is_declared` over the shared `origin::is_specialized_within`,
upstream's `OriginType::covers`), and loan analysis treats an element access as
one of the whole base, as upstream's `CheckLifetimes` does.

This early borrow check complements, rather than replaces, the ownership
analysis. The checker handles local aliasing at call boundaries;
`check-lifetimes` handles move state across control flow.

### Multi-Element Pointer Origins And View Loans

An origin-bearing pointer to a precise place designates exactly one value and
dereferences only at offset 0. A pointer origin **projected into an
interior-generation domain** (`origin._get_owned_interior["tag"]`, whether a
concrete place tail or a projected origin parameter) is the multi-element form:
offsets are legal (the VM's allocation bounds check is the dynamic backstop),
the projection is part of the type so the discriminator also fixes the runtime
representation (allocation arithmetic), and the origin's loan engages the
ordinary interior-generation staleness machinery. The projection is
`std.origin`'s declared `comptime` member `Origin._get_owned_interior[name]`
(and `Origin._subtree` the subtree form below), read through its declared
`#lit.interior.origin` value (`Checker::origin_projection`), never by its
spelling. `unsafe_origin_cast` rebinds provenance without a runtime operation
(lowering forwards the receiver register; the verifiers compare pointer ABI
modulo origin) and never upgrades a statically immutable capability.

A pointer's provenance is the struct origin argument upstream's `Pointer[mut,
T, origin]` holds plus its `mut` argument, a `ParamKey` beside an
`OriginMutSlot`, with no second vocabulary. An origin is a parameter like any
other, a `ParamKey` over the attribute class of its kind, as upstream's is a typed
attribute: a declared one is the `ParamDeclRefAttr` every parameter's use is, an
unbound one an `UnknownAttr`, and each other kind a class of its own in
`lit/origin_attrs.rs`, or in `mojito/origin.rs` where upstream has none, with a
verifier (`tests/dialect_verifier/lit/origins.mlir`). So a substitution reaches
origins through the one hook that rewrites every parameter
(`ParameterReplacer::try_replace_param`), and a rule for values alone asks
`ParamKey::is_origin` first. An origin argument of a function is the origin in an
`Origin` struct value (`value::origin_value`). An origin holds its own type,
`!lit.origin<m>`, as upstream's typed attribute does: a root's is given where it
is named (a parameter's from its declaration, a place's from its owner), a
projection has its base's, and a cast the one it casts to, so a rule that asks an
origin's mutability reads it (`ParamKey::mutability`, and
`ParamKey::solved_mutability` for one that is solved) and never looks its root's
declaration up. An unbound origin's type is unsolved until a call or an
instance binds it. A reference, a pack of references, and an access set hold an
origin and no type beside it, so a reference is as mutable as its origin. One
held at another mutability than the place's own is a cast of the place
(`origin::mut_cast`, upstream's `OriginMutCastAttr::get`), which is the place
itself where the two agree, and which a union takes on each member. A union is as
mutable as the `and` of its members and casts each to it (`origin::union`,
upstream's `OriginUnionAttr::get`). So one place at two mutabilities is two
origins, and a rule that means the place reads below the cast
(`ParamKey::uncast`, upstream's `stripMutCastAndRebind`), or a union's members
below the casts the union gave them (`origin::union_operands`). An origin argument
of a struct type or a call is such an origin too, a `Pointer`'s cast to its `mut`
argument. A `ref` argument lends its place at a mutability that can be less than the place's
own, a temporary's being immutable, so the lent origin is the cast
(`Checker::argument_reference_actual`). A struct's
origin argument holds the same interior and subtree projections over a binder or
the receiver and the unsafe-any origin (`AnyOriginAttr`), and both project
through one rule (`projected`, `lit/origin.rs`). Upstream's `origin_of(o)` of a binder,
the origin a signature's `origin_of(x)` over a `ref[o] x` argument names and a
call binding a callee's `origin_of(self)` to such a place gives, is
`OriginOfAttr`: it is the storage `o` names wherever origins convert
(`origin::reduced` and `origin::storage_of`, which coercion and a pointer's
construction apply), so a
pointer or concrete struct never spells it, but an abstract associated
application compares its arguments exactly, keeping
`T.IteratorType[origin_of(o)]` apart from `T.IteratorType[o]` as the pin does.
A provenance reader, the checker's included, reads the pointer's `!lit.ref`
record (`AstType::pointer_lit_ref`, or `pointer_or_lit_ref` for a pointer or a
`!lit.ref`, both a `RefType`) and asks its origin and that origin's mutability:
a pointer holds any single origin a use does not leave to infer
(`origin::is_held_by_pointer`), at any mutability, as a reference does;
`origin::binder_projection` is the origin binder a pointer origin is rooted in
with the projection below it, and `without_projection` (`lit/origin.rs`) drops a
binder pattern's projection from an actual origin; `origin::loan_origin` is
the loan-tracked root, with the projection dropped, for the readers that ask
which storage a loan keeps, `single_place` and `ends_in_subtree`
(`lit/origin.rs`) the address rules, and `OriginMutSlot::known` the static
permission. The checker asks each of these of the dialects' own attribute, by the
rule of the same name in `lit/origin.rs`, wherever it types a place, an
argument, a construction, or a bracket. A union origin argument (`origin_of(x, y)`)
is read as the `OriginUnionAttr` value: its loans are each place member's
(`Emitter::construction_loans` for a construction,
`mojito_emit::origin_loans::pointer_origin_loans` for a method's pointer
result), its coercion is `origin::provenance_coerces`'s, which accepts a field
or element projection of the expected storage (`Pointer(to=b.items)` is a
`Pointer[List[Int], origin_of(b)]`), a union binds a struct's origin binder as
a place does, mutable only when every member is, and an argument carrying it
carries every member place. A `!lit.ref` is `RefType`, upstream's one
reference type, which holds a `ParamKey` that is an origin, as `RefPackType` does. A producer
builds that origin too: a
`ref[o]` binding's origin in its body, the receiver's included, is the binder
its clause names and its declared `mut` (`Checker::clause_bound_place`), a lent
receiver's (`self`, `mut self`, or a bare `ref self`) is
`SelfOriginAttr`, upstream's `self_is_origin`, at the convention's `mut`
(`Checker::lent_receiver`), a place's address is the `RefType` under the place's
origin cast to its `mut` (`Checker::infer_place_address`), and a fixed provenance is
its origin (`origin::static_at` for static storage). An artifact spells a
reference's origin as `lit.origin_mutcast <<place>> : lit.origin <m>` where it is a
cast.

The bundled library declares upstream's `struct Pointer`, and the compiler's
pointer type is that struct's application `Pointer[mut, T, origin,
address_space]` in one canonical form (`lit::application::pointer_over`, over an
`ParamKey` and an `OriginMutSlot`): the `mut` argument is a `Bool` or the read
of the `Bool` binder that decides it, `m` in `o: Origin[mut=m]`
(`OriginMutSlot::Expr` holds the read of that binder), as upstream's
`!lit.origin<m>` holds `#kgen.param.decl.ref<"m">`; a place below a `ref[o]`
parameter carries the parameter's `mut=` binder (`Checker::constructed_type`).
A value substitution reaches a pointer's or reference's `mut` as any `mut=`
argument (`ParameterEvaluator::rebound_type`), and the elaborator
closes both at its instance, the argument and the origin's own type alike.
`lit::application::application` casts the origin to the `mut` argument,
`AstType::pointer_lit_ref` reads its arguments back as
the `RefType` it is built from, and `lit::application::pointer_over` builds the
canonical pointer back from one (through `lit::application::application`'s
fold); an application over an unbound origin stays the nominal struct. A rewrite that maps a
pointer's pointee or address space reads its `!lit.ref` record and rebuilds
through `lit::application::pointer_over`, keeping the origin and `mut` as
stored. A pointer is a declared struct for member lookup, associated members,
conformance, and reflection, read through `nominal_struct`, never through a
kind test, and below the waist for layout, default and copy construction, and
the runtime too: `domain::declared_struct` answers it, so the ops, the
elaborator, the VM, and Pliron treat it as the one-field
`TrivialRegisterPassable` struct it is, held as its `!kgen.pointer` field
(`translated_type`; the VM's native layout). Its elaborated instance erases a
`mut` argument its layout does not read (`_REMOVED_ARG`), as any struct's does,
so readers below the waist read the pointee and address space off its arguments
without decoding provenance (`pop::memory::pointer_layout`; `address_parts`
reads it). Above the waist the checker, symbol, and comptime
crates read the staging accessor `AstType::non_pointer_struct`, which
excludes a decoded pointer, since its copies, loans, and origin binding are
still the compiler's rules there (R2501); so do the elaborator's operator
receivers and its provenance substitution. Its parameters (`p.origin`,
`type_of(p).T`), `comptime` members (`_mlir_type`, `_mlir_lit_ref`), and
conformances (`Intable`, `Writable`) are the declaration's, in the checker and
the elaborator alike. The checker's rules still win for the members
`POINTER_RULE_MEMBERS` names (the construction rules `__init__` and
`__merge_with__`). `unsafe_dangling` is the declared static and `unsafe_free`
and `write` are upstream's declared custom-self methods (below); allocation is
`std.memory.memory`'s `_malloc` and `_free`, which call the runtime through
`pop.external_call`.

A method under `@__allow_legacy_custom_self_type` may annotate `self` with any
application of its struct (`self: Pointer[U, _]`). The receiver is then
argument 0 at that type, as upstream types it: `Checker::custom_receiver`
resolves the annotation as a parameter's (`MethodSig::custom_self`), the
comptime pass parameterizes its holes as it does an argument's (`$mut_self`,
`$origin_self`, upstream's `self.origin`), `instantiate_method_generics`
deduces the method's own binders from the receiver with a `"self"` pattern, and
the receiver must match the bound annotation up to origins
(`check_custom_receiver`), the pin's implicit `identical` clauses tying
`Self`'s binders to it. The body binds `self` at that type, and types the
receiver parameter by `CheckedSignature::receiver`. Overloads may differ by
receiver type alone (`SignatureKey`'s `receiver`). On a plain or `Self`
receiver, a free function, or a trait method the decorator changes nothing. The
subscript syntax (`p[]`, `p[i]`, `p[unsafe_offset=i]`), in value, place, and
augmented position, is a call of one of the three declared `__getitem__`s, as
an explicit `p.__getitem__(…)` is: its loans, its liveness, and its write
capability come from the selected getter's `ref[Self.origin,
Self.address_space]` result. No pointer subscript is primitive: the getters'
bodies end in `__get_litref_as_mvalue(r)`, the place the `!lit.ref` `r` refers
to, which `infer_spelled_address_builtin` records as the builtin node
`CheckedOp::Address` (`AddressOp::LitRefAsMvalue`) with a reference result
built from `r`'s type (`litref_reference`), and which the emitter lowers to the
`mojito.pointer_convert` of `r` to that `ref`, read, stored, bound, and
returned as any reference result is. Every initializer, `to=` included, is the
declaration's. Any other member (the memory members `unsafe_write`,
`unsafe_write_move_from`, `unsafe_take_pointee`, and
`unsafe_deinit_pointee[_with]` over the two `!kgen.pointer` builtins, the
address members `__int__`, `unsafe_offset`, and `offset_from`, the comparisons
and `+`/`-` operators `infer_operator_call` reaches as for any struct, the
casts, `as_imm`, `_get_kgen_pointer`, `p.write_to(w)`, or `write_to` and the
`Comparable` requirements through a witness, which the elaborator's
`witness_operator_receiver` keeps from folding into a builtin operator)
resolves to its declared body through `declared_receiver_member`, and a
construction by any other keyword (`_mlir_value=`, `unsafe_from_address=`, the
synthesized `copy=`) is an overload resolution over the declared initializers,
both running the declared body on both backends; neither backend answers a
pointer method by name. A cast's result carries the origin its checked type
names, which `aggregate_origins` and the loan facts read from the call's type,
not an adjustment; the `_mlir_value` field read lowers to
`mojito.pointer_convert` by its object's type, as the store does.

Borrowed views (`Span`, `StringSpan`) are pointer-plus-length structs over
that capability. A construction (a `T.__init__*` call, or a static call
whose callee records `borrowed_arguments`) lends the storage its result type's origins
name (`Emitter::construction_loans`, and the emitter's
`Emitter::call_loans`, over `origin_loans::construction_origin_places`), as
upstream keeps an origin's memory live while a value whose type names it
is; one rule covers `Pointer(to=)`, `Span(list)`, and a user view alike. A
place an argument lends is loaned shared at that argument's place, field
precise (`Pointer(to=self.a)` loans `self.a`) and reborrowed through the
`ref` binding a `_subtree` origin was taken through. Each other member of
a union origin, and an origin no argument lent (`V[origin_of(a, b)](7)`),
takes the loans a value moved into the result carries on it, else a
keep-alive loan (`setup`) that grants no access but still excludes a move
of its owner, which the drop walk could not end under it. An
origin binder (`View[Self.o](x)` in a generic body) names the storage of
the `ref` arguments bound to it. `CheckedCallee::borrowed_arguments` stays
the checker's record of which arguments were lent (mutability,
materialization), not the loan source. A view-typed subscript result's
callee records a `view_result`
(the result inherits the receiver's loans, falling back to the receiver's
own place for a plain owner), and `unsafe_origin_cast`/`unsafe_offset`
results carry their rebound or forwarded origins through the
aggregate-origin walks. A loan names an origin and borrows nothing
exclusively, as upstream's references do: reads, stores, mutating calls,
and a `for ref` loop over the source coexist with a live view, and only
the end of the owner's value (a move, a destruction) conflicts with it. A
view whose type names an owned interior (`Span(xs)`, `iter(xs)`, and `xs[:]`
over `origin_of(xs)._get_owned_interior["element"]`, `StringSpan(s)` and
`s.strip()` over `s["bytes"]`) lends that interior instead, which a
structural mutation of the source stales; an implicit conversion to such a
view and a method returning one lend it by the same type
(`Emitter::interior_place_loans`), a field's interior (`h.xs["element"]`)
included. The interior is another origin than its owner's, so the one does
not convert to the other. A local annotated with an explicit origin argument
(`var v: Span[Int, origin_of(xs)._get_owned_interior["element"]]`) keeps that
demand for every later assignment, not only its initializer.

The **conservative subtree form** (`origin._subtree`, current Mojo's
experimental `Origin._subtree`) is a third origin shape beside precise places
and named interior generations: a terminal `OriginSubtreeAttr` on a place
path (or a terminal `._subtree` in a binder's or the receiver's projected path,
appended to the solved place after the interior tags). It deliberately
forgets which descendant of its base the pointer designates, which drives every
rule downstream. It is single-element, so on a
place it is one place (`single_place`, the one predicate the offset and
arithmetic rules, the emitter's deref lowering, and the VM's index projection
share) and offsets reject; a symbolic `Param` origin is never one place, since
a call may bind it to heap storage. A dereference reads through the runtime
handle, which carries the true projection, so the checked origin never
re-derives one, and for overlap the terminal segment is a wildcard over every
descendant. Its loan is a lazy interior generation whose staleness predicate
(`interior_origin_invalidated_by`) drops both directional requirements the
named-generation rule keeps: a mutation base above, at, or below the subtree
base invalidates it, and no `Interior` segment is required below the mutation
base. First-write self-invalidation costs no new dataflow state: a pointer
store records an invalidation at the pointer's own source place with no
protected handle, that base carries the subtree tail, and because use-checking
runs before the transfer function the writing op still sees the live generation
while every later use observes the invalidation. The `except` handle that
ordinarily protects a reference from its own mutation is carved out for subtree
generations for the same reason. The verifier accepts a domain loan whose path
ends in — but never continues past — the subtree segment, and rejects subtree
segments in transfer destination domains.

## Stage 4: A Body's Slots

Module:

```rust
crates/mojito-emit/src/emitter.rs
```

Main types:

```rust
Frame, OpenBody, Emitter
```

A body's emission stands still between any two of its steps, so nothing it holds is
borrowed from the checked program. `OpenBody` owns what the body has so far: its
generator, the block it builds into, its slots, the loops and the `try` around it, the
writes it still owes, and the steps not taken. An `Emitter` is that state with the
checked tables and the program's declarations, borrowed for one step, as upstream's
`StmtParser` keeps its builder, scope, and raise context and makes an `IREmitter` of
them where it emits. The steps (`BodyStep`, `suites.rs`) are the moves upstream's parser
makes:

- `Statement` builds a statement that holds no suite.
- `Open` creates a compound statement's op and pushes it on the stack of open ones
  (`OpenSuites`). Every region whose number the statement gives is created with it. A
  `try`'s forwarding handlers, known only once its body is built, are appended.
- `Enter` leaves the suite before and moves into the next, after what governs it: a
  condition, a loop's header, or a case's commands.
- `Close` leaves the last suite, builds what only a missing `else` or `finally` shows,
  and pops the statement.
- `End` builds the exit at the body's end.

The check takes each step as it gets there (`checker/open_body.rs`,
`ProgramEmitter::take`), so a statement's ops exist before the next statement is
checked:

- A simple statement is sealed, lifted, declared, and built as its check ends.
- A compound one is opened at its first suite, and each suite is entered once what
  governs it is checked (`CheckedStmtOp::header`). Its node has its place in the tables
  from then on, where each operand not sealed yet is `MISSING` (`Sealing::publish`).
- A `with` and a sequence destructuring are desugared, and their statements are taken
  in their place. A pattern's declarations, a comprehension clause's target, and the
  statements of a lambda are taken with the statement that holds them.
- A nested `def` is opened as a compound statement is, with its body for its one suite.
  Its statements are sealed, lifted, declared, and built where each one's check ends,
  among the `def`'s own closures and declarations, and its storage as it closes (below).
- Nothing is built in a probe or an evaluation, and an error erases what is built
  of the open bodies (`OpenUnit::erase`).

An open `def` is an open statement of the body around it, and holds the functions built
of it so far (`OpenClosure`). A step goes to the innermost open one, unless it is that
one's own close (`OpenSuites::step_of`). Entering the suite begins the closure's body.
The close ends it, makes it the storage's method, and stores the instance in the body
around it, as upstream's `constructClosure` does past the nested body.

The lift and the declarations hold a frame for each open `def` (`BodyLift`,
`OpenDeclaration`). Whether a `def` is a closure with storage is known as it opens, from
its capture list (`CheckedDef::capture_list`). Which enclosing parameters the storage
declares is known only as it closes, since any statement of its body may name one. So:

- A reference to a capture-free `def` nested in an open closure keeps its check-time
  symbol and lists every enclosing parameter.
- The close selects, by position, the arguments for the parameters the storage declares,
  and gives the reference its lifted name, in the closure's nodes and in everything
  declared while it was open (`LiftedReferences`). Upstream replaces the uses of a
  nested function's symbol at the same point (`replaceDecl`).
- A storage's closure trait is spelled in a string, which no replacement reaches. Each
  close spells it again, and the last one, with no `def` open, is final
  (`declare::nested::spell_closure_traits`).

The ops of an open `def` are built from what is known of it then
(`ProgramEmitter::{enter_def, close_def}`):

- The module is told of the `def` as it opens: its signature over the parameters in
  scope there, and no default. Its own body and what it nests call it by that.
- Each close tells the module again of everything declared since the `def` opened
  (`GeneratorModule::redeclare`), names the check-time symbols in the ops it built
  (`LiftedReferences`), and moves the enclosing parameters to the storage's.
- A function takes its signature from its declaration, and a call op holds a copy of its
  callee's. Both are read again at the outermost close (`program::Redeclared`).
- A capture the list does not name joins the `def`'s node when a statement of its body
  first names it, and the node is published again before the step that reads it
  (`Checker::publish_captures`).

`body_steps` lists the steps of a body whose nodes are all sealed, a lambda's or a
package's, and `OpenUnit` takes them one at a time or all at once
(`OpenUnit::{advance, run}`). Each step is one rule
wherever the statement stands. In a dead statement, an untaken arm, or a covered case,
which are checked and not emitted, the steps keep the stack and build nothing
(`Reach::is_built`). A step that refuses its construct closes what is open
(`Emitter::abandon`), and the generator is erased.

A step reads the parts of its statement up to the suite it enters. The conditions of a
`comptime if` or `comptime match` are all read as it opens, as upstream reads them. A
cluster of a `match` reads its value and each group's test from its own cases, later
ones included, and the check records each in the plan as soon as it has emitted it
(`Checker::plan_command`).

A frame is entered with the slots its signature gives it: its parameters, a named
result, a lifted closure's captures, and the error of a function that raises. Every
other slot is made where the statement or the expression needing it is emitted, as
upstream's `IREmitter::emitVarDecl` makes a `lit.var.decl`, so a body's slots are
known only when its last statement is emitted. Making one numbers it, one past the
last, and declares it:

- a variable of the program, by `Emitter::declare_local`. One whose spelling an
  earlier slot of the frame has is tagged with its own number (`x$shadow3`).
- storage the emitter needs, by `Emitter::synthesized_slot` for a slot named by its
  number (`$iter4`, `$comprehension7`), and by `Emitter::typed_slot` for one named by
  the register it holds (`$call_result_tmp_r5`).

`Emitter::type_slot` gives a slot its type, where its declaration states one or at the
store that binds it, and types its `lit.var_decl` with it. The declarations stand
together at the head of the body's entry block, in the order they were made, where
upstream's stand at their statements (R3529).

The order is a fact of the program's run: `check-lifetimes` destroys the values that
die at one point latest slot first, as upstream destroys them. The emitter therefore
makes each slot where upstream's parser makes its declaration. A `for` evaluates its
sequence, then declares the slot holding it (`Emitter::iteration_source`) and that of
its iterator, and its body declares its target. A discard's slot, and that of a
temporary a `ref` keeps, follow what its value evaluated. A comprehension declares its
collection ahead of its clauses.

The emitter builds a statement from its checked node, as upstream's `StmtParser` emits
one while it parses: a straight-line statement (an expression statement,
a declaration, an assignment or another store, a `comptime` binding, a nested
`def`, a `return`, a `raise`, a `break`, a `continue`, or a `comptime assert`) by
`Emitter::statement`, and a compound one by its steps: an `if`, a `while`, a `for`, and
a `guard` in `control_flow.rs`, a `try` in `try_stmt.rs`, a `match` in `patterns.rs`,
and a `comptime if`, `for`, or `match` in `comptime_flow.rs`. A pattern's declarations take their slots as its commands are
built, and one built in two regions, as a path read two `|` alternatives make, has a
slot in each. What a discard `_ = e` does with its value is one answer
(`CheckedTables::discard`, a `Discard`): only a value no place or reference holds takes
a slot.

A control-flow op's condition or iterable is a checked node, whose type,
category, effects, and adjustments are its own attributes. An `ExprTree` is such
a node with its operands' trees and its checked place.

Emitting an expression gives a value in one of upstream's classes (`IRValues.h`), with
no load, copy, or move of it built (`Emitter::emit_expr`, `mojito-emit/src/values.rs`).
A literal or a parameter is a `PValue`. A name or a field of one is an `MLValue`. A call's
result is an `SRValue`, and a reference a call returns is an `MBPValue`. An owned value in
memory, such as a `^` of a local, is an `MRValue`. A field of something no name reaches is
an `MBValue` or an `SBValue`. The implicit operations over the expression are applied to
the value: a copy is remembered on it, and a `rebind` retypes its place. A consumer
loads it as it takes it (`Emitter::emit_load`): copied, forwarded, or lent by address.
Every consumer still loads at once (`Emitter::operand`), so an operand's load lies where
the operand is written, where upstream's lies at the call's setup.

A use names its definition rather than a spelling. Every name the check
resolves to a local carries its binding, a walrus's target included, and the
emitter takes the binding's slot, as upstream looks up the declaration
(`Emitter::local_slot`). Making a variable's slot records it as its binding's, and an
assignment writes the slot of the binding it names, whichever statement declared it: a
`var`, a loop's target, a pattern, a destructuring, or an `except`. A parameter's slot
is bound at its first read, by its spelling. The emitter keeps no name scopes.

Statement control flow is structured, as upstream's parser and `LowerSemanticCF`
build `hlcf` ops. A run-time `if` is an `hlcf.if` (`Emitter::enter_arm`)
whose first condition is its operand and each `elif` a condition region ended by
`hlcf.if_elifcond_yield`; every arm that completes ends in `hlcf.yield`. A
`while` or `for` is an `hlcf.loop` (`Emitter::{enter_while, enter_for}`) labeled
uniquely in its function, as `LowerSemanticCF` numbers loops. A `while`'s body
opens with an `hlcf.if` on the condition, whose else arm holds the loop's `else`
body and then a break naming the loop; a `for`'s opens with the `try` around
`__next__`, whose handler holds them. That block is left empty until the loop's
body is built (`Emitter::enter_block`), since upstream
parses the `else` after the body, and the order numbers their slots. The body ends
in a continue naming the loop. The `else` body is built outside its loop, so its own `break`/`continue`
name the enclosing loop (`lowerLITLoop`): the emitter keeps the loops around a
statement (`LoopTarget`), whether an `hlcf.loop` or a `comptime for`. A
`comptime for` is an `hlcf.comptime_for` (`Emitter::enter_comptime_for`), left with
`hlcf.comptime_for_break` and iterated with `hlcf.comptime_for_continue`. Its
body opens with an `hlcf.comptime_if` on `has_next`, whose else arm leaves the
loop, as `LowerSemanticCF` leaves upstream's body. The elaborator unrolls the
body N+1 times, the exhausted
iterator's copy keeping only the stop arm. A `comptime if` is an
`hlcf.comptime_if` (`Emitter::open_comptime_if`): its conditions, computed first as
upstream's parser does, then one arm region per condition and an else region,
each arm that completes ended by `hlcf.comptime_yield`. An arm a closed
condition rules out (`CheckedTables::comptime_arms_taken`) is a bare
`hlcf.unreachable`, so it declares no slot and the ownership checks never see
its body. A `comptime match` is the same op, an arm per tested case and the
concluding case its else arm. A `match` is
emitted as upstream's `emitCases` emits it, from the `MatchEmission` the check
records beside each case's command list (the decision needs coverage, so the
checker plans it, as upstream's `PatternMatchBuilder` owns the residual
coverage, and the emitter's `patterns.rs` builds the ops). The check reads
every pattern first, which types its paths and declares nothing, plans, and
then checks the cases in the plan's order (`checker/patterns/emission.rs`): a
case's tests, its bindings, its guard, and its body, its commands added to the
plan before its body. An error is so found where upstream finds it. The cases'
runs are cut by `findClusterSize`: a run of neighboring cases whose first
command tests a spelled literal or an enum case on one path is a cluster (an
`== expr` or a concatenated string has no spelling and ends the run), an
`hlcf.if` that reads the leading value once (an `EnumTag` command declares
the discriminant `$tag<id>` so a cluster reads it once), then tests it against
each distinct key in key order, each arm running its members' residuals — the
remaining tests, then the bindings — as a nested list of its own, the else arm
the trailing complement. A list holding one case whose commands all bind is
emitted inline. Any other list is an `hlcf.match`: one
region per run, holding a case's tests as `hlcf.if` ops whose failing arms end
in `hlcf.match.next` (a sequence pattern's `ListLength` test, the call to
`std.builtin._stubs.list_length_matches`, among them), its bindings, its guard,
and its body, ended by `hlcf.match.complete`, then an else region ended by
`hlcf.yield` for the fall-through, or by `hlcf.unreachable` when a case
concludes the list. Inside an enclosing case a nested list's else region
advances that case and `match.complete` follows it. A case earlier ones cover
runs nothing: its region in a match is a bare `match.next`, since a value the
earlier ones miss still reaches it, and elsewhere, as a cluster's arm, a bare
`unreachable`. A command names the chain of path reads its path needs — the
hidden `$elem<id>` declarations of sequence elements, slices, and union payloads
(`parent._unsafe_get_union_payload[case]()`) — and the emission makes each when
the first command it emits needs it, through a per-region `PatternState`,
upstream's `getPathValue` memo: a cluster's members name the shared read
(`Emitter::name_declaration`, which binds it again in `owner_slots`), and a `|`
alternative starts from a copy of the state, so it re-reads what the commands
before it did not. A starred sequence pattern adds no command kind: its from-end
elements and its slice are reads of ordinary subscripts
(`$match<id>[$match<id>.__len__() - k]`, `$match<id>[i:$match<id>.__len__() -
k]`). A `guard` is upstream's `parseGuardStmt` emission: a `case` condition's
anchor in the enclosing scope, then one `hlcf.match` (`Emitter::guard`) whose
case region tests the condition — the pattern's commands, or a boolean's
`hlcf.if { yield } else { match.next }` — and ends `hlcf.match_complete`, and
whose else region holds the `else` block, sealed unreachable since the check
proved it does not fall through. The regions push no name scope, so the bindings
stay in the enclosing one for the rest of the block, as upstream's
`installBindings` puts them; slots are frame-wide, so the case region's
declarations are the slots the continuation reads. A `comptime guard` reaches no
phase past the parser, which nests the rest of its block as its `comptime if`
arm. Slots
are numbered for only a body's live statements
(`CheckedTables::live_statements`): the
statements after a `return`, `break`, `continue`, `raise`, a `comptime assert`
that folds to `False`, an expression statement whose value is `Never` (a call
that never returns, `CheckedTables::never_returns`, after which the emitter ends
the block with an `hlcf.unreachable`), an `if` or `comptime if` with an `else`
whose every arm ends that way, a `while True` with no `break` of its own, or a
`try` whose `finally`, or whose normal path and every handler, end that way are
erased before they lower, as `LowerSemanticCF`'s `eraseOpToEndOfBlock` erases
the ops after a terminator, so they reach no slot, block, or nested function
(`CheckedTables::nested_defs` and `Emitter::step` read the same rule). Every
later pass reads the region ops; only Pliron lowers them to blocks
(`kgen_to_llvm/lower_control_flow.rs`), as upstream's `LowerControlFlow` lowers
`hlcf` on its way to LLVM.

A block takes a terminator, unless its last statement ends it (a `return`, a
`raise`, a `break`, a `continue`, a `comptime assert` that folds to `False`, or
a call whose result is `Never`), as one that already has a terminator takes no
other (`Emitter::{block_ended, end_block}`).

A function lifted for one expression returns the value its
`BodySource::Expression` names. The emitter lowers
a `raise` to a store of the error into the nearest error slot followed by a
`lit.try_raise` inside a `try` body, the `try`'s slot, and by a
`lit.error_return` outside every body, the function's.

A source `return` inside an iterator-driven loop bypasses the loop's common
exit. The return expression is materialized first, then the emitter keeps the
current loop binding and synthetic iterator owners alive into the return's
block, where drop elaboration ends them. The emitter holds a loop's owners from
the binding of its target to the end of its body (`Emitter::loop_cleanups`), so
a `return` in the loop's `else` does not keep them.

The core invariant is:

> Every emitted block has one terminator, and terminators and region ops own
> the control-flow shape.

That invariant makes emission and the later passes structure-driven rather than
syntax-driven.

### Variable Slots

The numbering interns variables into stable `VarId`s.

```rust
pub type VarId = u32;
```

Function parameters are seeded first, so parameter slots are stable:

```text
vars[0..n_params]
```

This becomes the VM call ABI later. A callee frame receives argument values by
writing them into the first `n_params` variable slots.

A free-function named `out` result is deliberately outside that ABI prefix. The
emitter seeds it as an uninitialized callee-local slot, rewrites fallthrough
and bare returns to read that slot, and exposes its declared type as the
function result. The caller therefore invokes a named-result function exactly
like an ordinary returning function and never supplies the `out` argument.

A `var x: T` without an initializer declares its slot
(`Emitter::uninitialized_declaration`, its type the statement's `binding_ty`)
with no def, as upstream allocates the storage without a value. The emitter emits a
`lit.var_decl` of its type and binding, the slot's declaration point: it is no
liveness def or use, but drop elaboration's region locality counts it as a def
site, so a slot declared outside a `try` and first assigned inside it survives
the body's exit, while one declared inside the body is still destroyed in the
body. Ownership analysis starts every non-parameter slot uninitialized (see the
store-drop flow under drop elaboration), so the first assignment initializes
the slot and destroys nothing. The checker's `Uninitialized` marker has no
value: lowering it as an expression is an explicit `Unsupported`.

Trailing `where` clauses compile once into the dialects' `ConstraintKey`, a
`ConstraintPayload` (`kgen/pog.rs`) whose algebra is `kgen/constraint.rs`. A
checked fact, a lowered declaration (`FunctionTypes::availability`,
`StructConformance`), and an op hold that one form.
The `(condition, "message")` form becomes a `WithMessage` wrapper, and
a function type's clause a `Located` one over it, which type equality reads:
evaluation, implication, conformance assumptions, and specialization-closure
checks recurse through the semantic condition, while a failed call reports the
retained message. This keeps diagnostics attached without making message text
part of generic identity or proof semantics. The same wrapper is retained on
struct declarations, conditional conformances, method availability, associated
and trait comptime members, and comptime declarations.
Associated-member constraints are validated at concrete projection; a
conditional-conformance failure feeds its retained reason into lifecycle and
trait diagnostics. A function's clauses attach to its whole declared list's
last type or value binder (`ParamList::declare_generator_clause`), an
origin's `mut=` binder included, as upstream's clause is the generator's; a
call checks a `mut=` binder's clauses against its solved arguments over the
whole list (`Checker::validate_mutability_clauses`), and a method's
availability reads those arguments too (`method_declared_arguments`). The checked constraint
contract is plural: every declaration family stores one compiled constraint
per trailing `where` clause, the first failing clause reports its own message,
and truth-only operations (implication, inherited-requirement merging) fold a
clause list into one conjunction without erasing the stored per-clause
messages. Per-trait conditional-conformance conditions stay single-clause.
A conformance test is one proposition, `ConstraintPayload::Conforms`, as
upstream's `#kgen.type_conforms_to_trait` takes a type or a type list: its
operand says which by its form, a `PayloadOperand::Values` wrapping a
pack's element list (`conforms_to(Ts.values, Trait)`) and any other operand
a type. `kgen::constraint::conforms` and `kgen::param::proposition::conforms` build it
as `TypeConformsToTraitAttr::get` does, a list of known elements becoming the
`and` of one test per element (`True` for none), so a substitution that
binds a pack to its elements splits the test.
A struct header's conditions and a predicate alias's body compile with the
declaration's own binders open (`Checker::in_param_scope`), so an operand
naming a binder is bound to it and a module constant is its value, as
upstream emits them as parameter expressions in the declaration's scope. A
header's conditional-conformance conditions compile once, at its shell, and
`StructInfo` stores them compiled; every conformance query reads the stored
constraint rather than recompiling the syntax in the caller's scope. A
condition naming a trait or alias the module declares later stays pending
until the traits and aliases register, and is reported, if it still fails,
when the struct's types resolve.

Evaluation is three-valued. `Checker::constraint_verdict` lowers a constraint
under an environment to a `Bool` parameter expression and classifies it as
`Proven`, `Disproven`, or `Residual`: a leaf the bindings decide is a constant,
an arithmetic operand (`PayloadOperand::Expr`, the `n + 1` of `where n + 1
== m`) stays its canonical expression, and a leaf whose parameter has no
binding is unknown. A `PayloadOperand::Value` is closed (or a placeholder);
the checker builds a residual operand as `Expr`, and one that replaces to a
type is compared as a type argument. The `Checker` is the evaluator's
`ParameterEvaluationContext` where such an operand reads a member of a type,
as upstream's parser is. The connectives are the parameter's own
(`kgen::param::boolean`), so `not` over a residual is a residual and a
missing binding never becomes an acceptance under negation. As at the pin, an
application needs evidence even with its arguments symbolic: a residual passes
only when the enclosing declaration's own `where` assumes the same canonical
proposition, and is otherwise reported as lacking evidence rather than as
false. A conformance leaf asks `Checker::conformance`, upstream's three-valued
`doesConformTo`: an archetype (a type parameter or an associated projection)
conforms to what its bounds provide and is otherwise unknown, and an unknown
leaf stays its `conforms_to` atom (an archetype's `IsTrivially*` its
`TypeIsTrivialAttr`), so a caller whose own `where` states the same clause discharges it by
canonical identity and any other caller lacks evidence. A `comptime if
conforms_to(S[T], Tr)` over a symbolic struct is likewise the atom, which the
elaborator decides per instance. The enclosing scopes' knowledge is one store,
`Checker::assumptions`: one level per declaration or condition, holding the
conjuncts of its `where` clauses or condition, as upstream's
`getKnownAssumptionsIncludingParents` collects them. A selecting consumer (an
overload, a conditional conformance) reads `eval_generic_constraint`, which is
`is_proven()`; method availability discharges a residual against the store and
reports one it cannot as lacking evidence. Top-level comptime aliases, generic
or not, lower once into the checker's alias registry
(`Checker::comptime_aliases`: a classified `TableParams` plus a symbolic template
shared with parameterized associated members, and the declaration's parameter
expression) and expand per application in type resolution through the same
`resolve_use_params` contract as a struct application; the elaborator neither
substitutes nor applies one. A zero-parameter module alias whose parameter
expression spells a type (`comptime A = Q`, ``comptime KS =
__mlir_type.`!kgen.string` ``) is a type alias, and an expression it heads
(`A.make()`, `F(1.5)`) is checked as the same expression over that parameter
expression, as a body's local alias is (`Checker::infer_type_alias_read`); one
over a module value constant (`comptime V4 = SIMD[D, 4]`) registers after the
constants pass folds it. An alias is a pure type declaration with no runtime
form, skipped at emission like a struct or trait.

A variadic type parameter retains a leading `*` in the checked parameter name.
Generic-call inference recognizes the matching `*args: *Pack` element type and
checks each overflow argument independently against the pack bounds instead of
forcing all arguments to unify to one type. Specialization records the concrete
sequence as the internal checked `RuntimePackType([T0, ...])` call ABI; the VM
lays that collector out as a C struct of its elements, as the native backend does. An ordinary
homogeneous `*args: Tuple[...]` instead remains a nominal `List` whose repeated
element type is the public nominal `Tuple`. This supports heterogeneous calls
and pack length queries without confusing a public tuple with the private
`!kgen.struct` carrier. Specialization infers literal
and directly constructed call-argument types, binds the pack's type tuple into
the compile-time environment, and unrolls `args.__len__()`-driven loops.
The check tests every inferred element against every declared pack bound at
the requesting call site; a failure names the one-based element number,
concrete type, pack, and trait.
A homogeneous collector (`*args: T`) is never specialized by arity: the
elaborator unifies each overflow argument against the element type only, so
one instance per element type takes every call's pack at run time. In the
body it is the bundled `VariadicList[T, is_owned]`
(`stdlib/std/builtin/variadics.mojo`, owned for a `var` collector), as at
the pin; `len`, indexing, and a borrowed loop are its library `__len__`,
`__getitem__`, and `__iter__`/`_VariadicListIter.__next__`. Its one field is
upstream's `Span[Pointer[T, origin], ImmUntrackedOrigin]`, over the array
of element pointers the call builds (`docs/native-abi.md`). An owned list,
held by its parameter or by a consuming iterator over its rest, is destroyed
by `VariadicList.__deinit__`, last to first, through the element pointers;
a `read` list's destroys nothing.
Each unrolled static index substitutes its concrete element type while retaining
the declared common bound for operations that are not specialized to one index.
Pack expansion necessarily runs before checked `OwnerId`s exist, so it owns a
small lexical resolver with private monotonic `ElabBindingId`s and independent
value/type namespaces. A runtime pack is identified by its specialized
`$pack[T0, ...]` parameter declaration and its length is keyed by that binding;
concrete type-pack substitutions are likewise keyed by the specialization's
type binding. The walker mirrors declaration order and the lexical scopes of
branches, loops, handlers, comprehensions, nested definitions, generic
parameters, and individual struct methods. A same-spelled local therefore gets
a different identity, leaving an unsupported ordinary spread for the checker,
while leaving the scope restores the outer pack. Presence in the binding map —
not a nonzero length — identifies an empty pack. A loop follows the
same rule by assigning the loop target a scoped runtime slot instead of
reusing/leaking an outer same-named slot.

A nested declaration is not specialized above the emitter. A nested `def` or
lambda reads its enclosing declarations' value parameters as parameters, not
captures, and names their binders in its types and compile-time control flow;
the elaborator instantiates it under each enclosing instance, and a generic one
once per call from the call's solved arguments (the `kgen.call_indirect`'s
instantiated arguments), beside the inherited ones. A nested declaration inside
a `comptime for` is a generator over the loop's index as well: each unrolled
copy of the region points its closure at the body's instance under the copy's
iteration, and a generic one carries the copy's bindings to its calls.

Pack forwarding first flattens the one known spread into a virtual positional
type sequence and runs the shared call-slot matcher; only positional overflow
becomes the target pack's inferred type list. The spread must follow every fixed
positional argument, while parameters after the variadic collector are supplied
as keywords or defaults. Specialization gives that target instance a regular
private runtime-pack collector slot and moves the complete collector as one
value. This
preserves linear elements without inventing an illegal move through `args[i]`.
Both the top-level and lexical nested specialization passes reject a second
spread, explicit positional overflow after the spread, or a non-pack target;
those are current-Mojo rejections, not deferred concatenation features.

A variadic **struct** template (`struct S[*Ts: Bound]`) is specialized the same
way: compile-time elaboration keeps the template verbatim, resolves every
explicit instantiation (calls, bracket applications, and type annotations) to a
mangled fully concrete struct, resolves pack-applied member annotations such as
`Tuple[*Ts]` to the corresponding concrete nominal specialization, rewrites a
pack-typed method parameter to the `$pack` element list, unrolls current Mojo's
dependent accessor `__getitem_param__[i: Int] -> Ts[i]` into per-element
concrete methods, and drops the template. The earlier `__getitem__` spelling
follows the same path only as an explicit compatibility fallback. Every
specialization reuses the template's spans (correct provenance), so struct
annotation sites are identified by the struct's unique name and each
specialization's subtree — and each unrolled accessor body — is stamped with a
distinct source tag, keeping span-keyed checked facts separate. If an element
is a function value, its exact checked function type cannot be
losslessly respelled as a source `def(...)` annotation: defaults, variadics,
generic declarations, capture origins, and typed errors are richer semantic
facts. Generated Tuple AST therefore carries only an opaque,
parser-unconstructible callable-type id. The compiler seeds the final checker
pass with the corresponding type; the source AST never embeds or reconstructs
that semantic type. The checker resolves a subscript on such a struct at a
compile-time-constant index and records its complete selected accessor
contract. The emitter makes the accessor's call of it, so ordinary value reads,
explicit reference bindings, and chained receiver/place uses need no name or
effect derivation.

A non-pack struct may also define `__getitem_param__[i: Int]`: subscript
checking supplies the source index as a compile-time value parameter and retains
the exact generic-method target, and the index has no run-time form. This is
separate from runtime
`__getitem__(index)` dispatch and does not add an ordinary positional argument.

The implicit prelude exposes `List`, `Set`, `Dict`, `Optional`, `Range`, and
`Tuple` as ordinary bundled structs (upstream requires an explicit import for
the `Set` name — a recorded divergence pending display-lowering identity
plumbing). List, set, and dictionary displays lower to the selected nominal
constructor; comprehension leaves lower to ordinary `append`, `add`, or
`__setitem__` calls. Range syntax is an ordinary overload of the bundled
`range` function. Tuple displays request a concrete specialization of
`Tuple[*Ts]`, whose private `__RuntimeTuple[*Ts]` field is the only source
construct that builds a heterogeneous `kgen.struct_create`. Indexing, sizing,
containment, comparison, reversal, concatenation, and tuple-element consumption
therefore use checked methods just as they do on user structs. List, Set, Dict,
and Range borrowed iteration likewise follows selected nominal methods;
consuming bundled iteration is currently List-specific. Public Tuple has no
runtime `__iter__` contract. The checker owns the implicit-copy decision in one
funnel (`Checker::check_consuming_as`): a *place* reaching a consuming position
— `var`/`deinit` parameters and receivers, operator `var` operands, storage
initialization, assignment, field stores, returns, displays — is an implicit
copy only when its type is `ImplicitlyCopyable`, and the emitter receives an
`ImplicitOp::Copy` of the place only for such places, as upstream's
`emitCopyOfValue` copies an lvalue (a copied consuming receiver is one too); a
`Copyable`-only place must spell `^` or `.copy()`, exactly as upstream, and
there is no last-use move. Conditional lifecycle conformances are folded per
specialization: a `deinit` method may implicitly copy a named tuple only when
every element is `ImplicitlyCopyable`; otherwise the call must transfer the
tuple with `^`. A borrowed `self` method receiver over a reference result reads
its retained place — `mojito.call_method` records `recv_writes` for a
`mut`/mutable-`ref`/consuming receiver — so a live shared loan on that place
does not conflict with the call.

Borrowed-source iteration lowers uniformly, in statements and comprehensions
alike. The checker records a borrowed origin for a named source — a concrete
List/Set/Dict place gains an `element` `Interior` segment, while a named
user-struct iterable records the *whole* source place — and for the reference a
call or a conditional expression yields, whose origin may be the union of
several places. `Emitter::iteration_source` preserves that origin instead of
invoking the source's value copy lifecycle. The emitter
always binds the retained source as a genuine reference (a `mojito.ref_make`
into a `RefType`-typed retained-source slot; a borrowed `__iter__(ref
self)` re-roots at the source, so the handle is read only by the `__iter__`
call and dropped afterward as a no-op) and normalizes the iterator into a
distinct iterator-object slot. Whole-source versus interior borrowing is
expressed only as loan granularity: `mojito.loans_establish` carries either a
whole-place shared loan or an interior `element` generation, re-established on
the long-lived iterator-object slot so the source stays live through the loop
and mutation of it during iteration is rejected. List iteration additionally
observes element replacement and rejects structural invalidation before a later
iterator use; `for ref` binds the yielded reference handles of the ordinary
protocol, with the iterator's source loans re-established on each binding. The
remaining collection-specific checker rules (the interior-`element` attachment
and the mapping snapshots) stay narrow until generic-bound origin derivation
lands with mapping invalidation. The only method-free collection behavior in
the VM is the tuple-shaped path of compiler-private runtime-pack storage, not a
public collection.

The public `Tuple` is an ordinary struct generator. `std/builtin/tuple.mojo`
declares one template, the check types it once with `*Ts` symbolic, and
`native::mono` mints an instance per element list. A tuple's type is the
nominal `Tuple[T0, ...]` applied element by element
(`declared_params::declared_pack_arguments`); a display types its literal
elements as literals, and the instance is named by their materialized types
(`mono/unify.rs:bind_pack`). `t[k]` is `__getitem_param__[k](ref self)`, whose
reference result is the element's place, and a temporary tuple lends it from a
hidden slot. The two transforms are declared with upstream's signatures: a
named `out` result typed by a spread of a list computed from the element packs,
`Tuple[*Self.Ts.reverse()]` and `Tuple[*TypeList._concat[Self.Ts.values,
OtherTs.values]()]`, which the checker carries as
`ParamListTabulateAttr`/`ParamListConcatAttr` and the elaborator closes per instance.
Each consuming member moves its elements out with
`Pointer(to=self[i]).unsafe_take_pointee()` inside a `comptime for` the
template keeps and then ends the storage with `lit.ownership_mark_destroyed`,
since the private storage would otherwise destroy the moved elements again.
`TString` is a generator the same way. The checker writes a `t"…"` occurrence
in one pass, as the pin does, as the call of the bundled entry point
`__make_tstring` (named by its linked module path, never looked up in user
scope) and records it as the literal's spelled construction
(`NodeFacts::spelled_construction`), the fact an initializer list's
construction shares; the checked arena hands the emitter the call in the
literal's place, so no op is a t-string. A leading-dot chain (`.red`,
`.of(7).brighten()`) is a spelled construction the same way: upstream emits it
as the member of the base type's reference, so the checker checks the chain
rooted at the expected type's base, every spine node under an identity derived
from the written one (`with_contextual_root`), and records that resolution as
the chain's spelled construction; no `$contextual` sentinel reaches the arena.
A binding the sugar initializes is initialized in place by the construction, at
the type its declaration holds (`CheckedStmt::binding_ty`), as upstream's
`lit.var.decl` holds the variable's.

### If

An `if`/`elif`/`else` chain lowers to a diamond or chain of diamonds:

```text
current -> branch
          /      \
       then      else/next-elif
          \      /
           join
```

Branches that already returned, broke, or continued are sealed, so the lowerer
does not add spurious join edges.

### While

A `while` lowers to:

```text
preheader -> header -> body -> header
                    \-> exit
```

`break` targets `exit`; `continue` targets `header`.

### For

A `for` lowers to the same control-flow shape as a `while`. A typed-raising
iterator's `__next__` is called exactly once per trip, inside a `try` whose
handler runs the loop's `else` body and breaks, as upstream's `emitForStmt`
calls it through `emitCallInTryBlock` with a `lit.loop.break.else` handler
(R890): the call is an ordinary raising `mojito.call_method`, its error region raising
to that `try`, and the element is stored into the loop's `$yield` slot inside
the `try` body, as upstream stores it into a temporary there:

```text
bind iterator
initialize iterator through selected __iter__ chain
loop:
    try:
        $yield = iterator.__next__()    # raises StopIteration when exhausted
    except:
        else body
        break
    loop variable = $yield
    user body
    continue
```

Every error the call raises is the checked `StopIteration`, its declared
error type, so the handler catches it whole, as upstream's ignores the error
value. The loop's `else` body runs inside the handler before its `break`, as
upstream's `LowerSemanticCF` splices the `lit.loop`'s `else` region in place
of `lit.loop.break.else`.

A nonraising `__next__` has no loop shape: the checker rejects it with
upstream's `__has_next__` diagnostic. A loop over a homogeneous collector is an
ordinary nominal loop over its `VariadicList`, yielding element references; a
transfer of one (`for var v in xs^`) borrows it too, since `VariadicList`
declares no `__iter__(var self)`, so a `var` target copies each element, as the
pin's does. For a concrete borrowed List, Set, or Dict place, the preheader
carries its checked interior origin to the retained-source slot; `for ref` binds
the protocol's yielded reference handles directly — the former List-only
indexed-place desugaring is gone.

Concrete iterator selection retains an exact checked `__next__` operation:
target, raising effect, executable result type, and (when present) the
origin-bearing reference result. The emitter carries that contract
unchanged, and the ops' verification checks it against the selected
declaration. Thus a reference-yielding iterator writes a `RefType` register
and binding; the VM is never relied on to smuggle a reference handle through a
register typed as its referent. Compiler-private iterator carriers alone omit
the nominal operation contract.

Abstract iteration instead retains the value type promised by the trait. Its
`__iter__` call names the `__iter__` requirement the loop's bound declares
(`__trait_dispatch.__iter__$ov$SelfRef` under `Iterable`), and its `__next__`
call the iterator bound's `__next__` requirement
(`__trait_dispatch.__next__$ov$`), each the key the conformer's witness table
records. The `__next__` call raises the `StopIteration` that the
requirement declares, and carries the same explicit copy-reference adapter
as an ordinary bounded `iterator.__next__()` call. The elaborator's witness
read leaves a concrete value return unchanged, or materializes and lifecycle-copies a
concrete reference return before writing the value-typed destination. A
reference into the iterator receiver is read from the identified just-completed
callee frame before that temporary frame storage is discarded.

### Try Regions

`try` is represented structurally rather than fully inlining all exceptional
edges into the surrounding CFG.

The emitter builds the op and its regions from the checked statement
(`Emitter::{enter_try, close_try}`, `try_stmt.rs`), each part entered with
tables of its own (`Emitter::enter_part`), so a statement in a part knows the loops around it
(`LoopTarget`: the label or `comptime for` a `break`/`continue` names). This is
needed for source like:

```mojo
for i in range(10):
    try:
        break
    finally:
        print(i)
```

The `break` targets a loop outside the `try` region. It is an
`hlcf.break` naming that loop, and the dialects'
`lower-semantic-cf` copies the `finally` before it
(`transforms/lower_semantic_cf.rs`, as upstream's `lowerTryFinally` pastes
it). The VM's region cursor resolves the `break`
to that loop: a `try` part is a level of the same cursor, so the `break`
unwinds every level inside the loop, `try` parts included, wherever the
loop sits. Pliron resolves it by
the same rule while lowering region ops, branching to the loop's exit
block, wherever the loop sits.

## Stage 5: Emission

the emitter (`crates/mojito-emit`) builds the program's `kgen.generator` ops.

Main entry points:

```rust
checker::check_and_emit(ctx, program, installed, context, into: EmitInto) -> (CheckedProgram, Emitted)
mojito_emit::declare_signatures(ctx, checked: ProgramDeclarations, package) -> Signatures
mojito_emit::ProgramEmitter::{new, open, declare, emit, body, finish}
emission::emit_declared_program(ctx, checked: &CheckedProgram, signatures: Signatures, locate) -> EmittedProgram
emission::emit_package_unit(ctx: &mut Context, package: &Package, row: usize)
```

The check emits a source program as it checks it (`check_and_emit`, Stage 3):
it declares the signatures first (`declare_signatures`, crate `mojito-emit`),
from the sealed declarations it lends as a `ProgramDeclarations`, and hands over
each statement where its check ends. `emit_declared_program` emits a program checked
without an emitter, for phase tests and the second emission a package build
compares its bodies with. The emitter reads no whole program: a
`ProgramEmitter` owns the module and is handed one body at a time, as a
`CheckedBody`, which answers by node, site, or name and lists nothing. A
statement at a time (`open`, `declare`), it declares what that body holds (its
nested functions, closure storages, lifted functions, and the functions it
inflates), and then it emits the body (`emit`). The order
the bodies come in changes nothing: `finish` places each by its lowering unit,
and a module constant by its statement. A body may read a constant declared
below it, which it reads as the constant's checked expression, so the constant
is declared and emitted at its own statement. A construct the emitter refuses fails the compile by name.
VM-backed CTFE fragments pass through the same path.

The emitted `kgen.generator` ops are the pre-elaboration waist of the compiler. A
checked body still has nested expressions; the ops name each intermediate value.

For example:

```mojo
foo(bar(x + 1))
```

becomes a sequence of ops, each defining an SSA value (shown here with its types
and attributes left out):

```text
r0 = lit.ref_load x
r1 = kgen.param_constant 1
r2 = kgen.call @Int.__add__(r0, r1)
r3 = kgen.call @bar(r2)
r4 = kgen.call @foo(r3)
```

A value the emitter defines is named `r<N>`, `N` its register number
(`mojito_dialect::value::Reg`), and a source variable is a `lit.var_decl` slot
numbered by its `VarId`. Registers hold temporaries. Slots hold source-level
locals, parameters, and synthetic locals such as iterators, until `lower-lit`
makes each a `pop.stack_allocation`.

### Program Shape

An emitted program is one module holding:

- one synthetic `__toplevel__` function
- one `kgen.generator` per top-level `def`
- one `kgen.generator` per struct method
- the nested functions the emitter lifts
- a `kgen.extern_generator`, `lit.struct_decl`, or `lit.trait_decl` for each
  declaration a body reaches elsewhere

Production compilation rejects executable file-scope source statements. The VM
runs the synthetic module-initialization function and then calls zero-argument
`main()` if it exists; the same synthetic function supports explicitly opted-in
legacy statement snippets in phase-level tests.

### Blocks And Terminators

A function body or a region is exactly one block, as upstream's `hlcf` regions
are `SizedRegion<1>`. There is no CFG above a backend, as upstream has none
above LLVM. A block is a list of ops, the last its terminator.

Each op carries its own location, as every MLIR op does, whether or not it
defines a register. The emitter locates an op at the statement or expression it
emits (its current location, which each checked statement and expression sets). A
rewrite gives the ops it builds the location of the op they replace, as an MLIR
rewrite pattern does. An op's location is MLIR's `callsite(callee at caller)`
chain: lowering gives a span alone, and a splice of a plain `@always_inline` or
automatically inlined callee stacks the call onto the outermost frame of each
op it brings (`OpLoc::inlined`, as MLIR's inliner stacks a call site), naming
the callee, so the op keeps its own span inside the callee's frame; a `nodebug`
or `builtin` callee's ops take the call's location, as the pin's line table
places them. `lower-memory` locates a slot's hoisted allocation at the first op
that uses it, and a synthesized member's ops are at its struct's or closure's
declaration. A drop at a terminator has none. An op's location is fused with
one span per result, each with the variable it originates in
(`mojito_dialect::location`), where upstream's op has one location (R3160).

Besides the `hlcf` region terminators (below), the terminators are `hlcf.return`,
`lit.try_yield`, `lit.try_raise`, and `lit.error_return`.

`lit.try_yield` completes a `try` part and never ends a function body; its
values define the `else`'s arguments or the `try`'s results. `lit.try_raise`
leaves every enclosing region for the handler it indexes (`$handlerIndex`) of
the nearest `try` carrying its label whose body holds it, and
`lit.error_return` raises the error its function's error slot holds out of the
function, as upstream's `LowerSemanticCF` lowers a `raise`; both may end any
region. Neither carries an error. A raising function names its error slot
(`mojito.body`'s `error_slot`, a `$error` local the emitter declares typed as
its error), upstream's error argument, the slot `findNearestErrorSlot` returns
outside every `try`, and a raise out of it first stores its error there
(`Emitter::raise_exit`); the slot holds nothing on entry, so drop elaboration
demands it at each `lit.error_return` alone (`ExitDemands::error`), as
upstream's error argument is initialized on error, and destroys at its death an
error a `finally`'s `return` replaced. A raise out of a function is emitted
already converted to the type the function raises: the checker records that
type's `@implicit` initializer at a `raise`'s operand, or as the
`raise_conversion` a call's error region runs, as upstream's eager
`RaiseContext` does.

A raise inside a `try` is converted only once its handler is known, as
upstream's lazy `RaiseContext` does it. The checker collects the types the body
raises (`RaiseSite`), a `raise` statement's being its operand's own materialized
type, as `parseRaiseStmt` stores into an unresolved slot. Then it takes the
`except` clauses in source order (`Checker::check_try`, `checker/try_stmt.rs`).
A typed clause takes the pending raises whose type converts implicitly to its
own (`finalizeErrorSlotsForHandler`), and a catch-all takes the rest at their
common type (`finalizeErrorSlots`, `Checker::unify_try_errors`). Each clause
lists the types it takes, each with its conversion (`CheckedExcept::raises`, a
`CheckedRaise` each), before its suite is checked, so nothing is written on a
raise whose statement has ended. A type no clause takes is rejected. A `try`
without an `except` in a context that can raise passes each error of its body on
with its own type, through one handler for each type
(`CheckedStmtOp::Try::forwards`, upstream's `emitErrorForwardingHandlers`), and
nothing where its body raises nothing. The cleanup `try` of a `with` unifies
them first, as `parseSingleWithStmt` does.

The emitter builds the body before it reads any of that
(`Emitter::open_guarded`, `mojito-emit/src/try_stmt.rs`). Its `RaiseContext`
has one error slot for each type raised, made by the first raise of the type and
declared ahead of the `try` (`Emitter::error_slot_of`, upstream's
`getOrCreateErrorSlot`), and a `RaiseSite` for each raise. Each handler then
takes the raises its clause lists (`Emitter::take_raises`): it goes back to each,
converts the error before the raise's terminator and stores it in the handler's
slot, and sets the terminator's handler index. The handler owns that slot, which
an `except`'s name renames (`Emitter::rename_slot`). A handler names its slot in
`mojito.try_error_slots`, where upstream's raise path names `__try_error__`: a
`$try_error<N>`, a `$try_error<N>_<i>` for a later type, or the name its clause
binds. The one handler of a `try` whose body raises nothing holds
`hlcf.unreachable` and names none. `sroa` and `mem-2-reg` keep a slot whole, and
`renumber_slots` renumbers it. The handler reads the error from the slot,
which dies as a variable: drop elaboration destroys it where it dies, right
after the store when the handler never reads it. Both backends stage a store
into an error slot as the raise's: the VM's test-only lifecycle log records the
raise and its catch there (`load::Trace`), and Pliron lowers the `pop.store`
through the slot's allocation address that `lower-memory` makes of the store as
any other (`kgen_to_llvm/lower_pop_to_llvm/memory.rs`, `store_value`), an
`Error` being the runtime's owned `MjError` and a typed error the value itself.
A store into the function's error slot stages its raise the same way, logging
no catch: the VM keeps the error in the slot until `lit.error_return` moves it
out into the caller's raise edge, and Pliron's `lit.error_return` copies the
slot into the function's outcome under the error tag (`convert_error_return`,
`kgen_to_llvm/lower_kgen_to_llvm.rs`). The emitter labels each `try` with the
function's next `try` number (`Emitter::open_guarded`, upstream's
`tryCounter`) and lowers a raise in its body naming it
(`Emitter::raise_from`), and one in its handler, `else`, or
`finally` naming the enclosing `try`, or none. The ownership walks treat a
`lit.try_raise` as an exit to its `try`'s body frame (`RegionFrame::Try`,
`region_walk.rs`: a forward walk joins its state into the frame's leave set,
the handler's entry; a backward walk's live-out is the handler's live-in), and
a `lit.error_return` as the function's exit, so drop elaboration destroys
before it, or at the entry of the arm holding it, what the handler does not
read, as upstream's `DestructorInsertion` does at each raise exit. A raising
call (direct, indirect, or a method's) carries its error contract as `Raises {
ty, flag, error }`: its error flag is a result of the op, and `error` is the
slot it writes its error into when it raises, the one upstream's
`findNearestErrorSlot` returns and its throwing `lit.call` passes as the
callee's `ByRefError` argument: the enclosing `try`'s error slot of its type,
else the function's (`Emitter::raise_edge`). The emitter follows it, past its call tail
(keep-alives, transferred loans, an explicit destructor's consume of its
receiver), with its error region, an `if` on the flag whose `then` region marks
the slot initialized (`lit.ownership_mark_initialized`, which drop
elaboration's liveness takes as a definition and `lower-lit` erases) and raises
through it, storing nothing (`Emitter::error_region`, upstream's
`addErrorRegions`), so every raise point is a `raise` terminator, the ownership
walks see the slot initialized on the raise path alone, and drop elaboration
destroys at that arm's entry what the raise holds, out of the function too. The
verifier requires an `if` on the flag after each raising call in its block, or
a block terminator carrying the flag out to the error region past an inlined
body, nothing between them reading the op's results; inlining and its folds may
turn the region's raise into a break, the handler of a `try` they elide, or an
`if` selecting a result's value. A call outside every `try` raising a type other
than the function's carries the checker's conversion
(`CheckedCallee::raise_conversion`, recorded by `Checker::require_call_error`
from the context type's `@implicit` initializers): its edge writes a slot of
its own (`$edge_error<N>`), and its region moves the error out of it and calls
that initializer on it before storing it into the function's slot and raising
(`Emitter::raise_edge`), as upstream's `emitRaise` converts the raised value to
its error slot's type. The VM sets the flag and writes the slot when the op
raises, a child frame's `raise` popping into its caller's call; Pliron compares
the callee's outcome tag with the error tag after the call, an `hlcf.if` on
that flag copying the outcome's error into the slot's allocation on the raise
path (`land_error`, `kgen_to_llvm/lower_kgen_to_llvm/calls.rs`), and branches
on the flag; `inline-parametric` binds an inlined callee's error slot to the
call's edge slot, keeping a call with no edge, so the body's raises write it
and break the wrapper loop with the flag, whose results carry it, a raise
naming a `try` of the callee staying.

The emitter emits a `try` with its `finally` region, as upstream's `IREmitter`
builds `lit.try` (`Emitter::enter_try`). The dialects' `lower-semantic-cf`
(`transforms/lower_semantic_cf.rs`), upstream's `lowerTryFinally`, then copies
it, at the head of upstream's `buildCheckLITPipeline`: ahead of the check and
of drop elaboration (`pre_elaboration::{check_lit_pipeline,
lower_lit_pipeline}`, `lower_artifact_module`), or where `mojito opt --pass
lower-semantic-cf` asks. It lowers each `lit.try` after those it holds, so an
inner `finally` stands first, and copies the `finally` before every terminator
of the body, handlers, and `else` whose parent node is a proper ancestor of the
op, then before the handlers' and the `else`'s own `lit.try_yield`; a `try`
without an `else` has upstream's stub, so the copy lands there. Each copy but
the first names its values after fresh registers past the function's last, as
`IRMapping` clones; slots stay shared, copies lying on disjoint paths. A copy
goes before a `return`'s trailing `lit.ownership_use` run, so a loop's element
outlives it (R828). A `finally` ending in its own exit replaces the exit it is
copied before; the replaced `return`'s value is left unbound, and
`check-lifetimes` destroys it at its definition, as upstream's `CheckLifetimes`
does. A trivial `finally` is copied nowhere, and every `finally` region ends as
one `hlcf.unreachable` block, which is all a `kgen.func`'s may hold. The pass
then erases what no path reaches, as upstream's `lowerBlock` does
(`lower_block`): an `hlcf.if` arm its constant condition never takes and an
`hlcf.match` case no earlier one goes on to become one `hlcf.unreachable`, and
so does the code after a region op control never leaves, such as a `while True`
nothing breaks from. A raising
body without an `except` gets the handler upstream's parser synthesizes in a
raising context (`Emitter::reraising_handler`): it moves the error out of the
`try`'s slot into the nearest error slot outside it, the enclosing `try`'s
handler's its type routes to or the function's, converted first when the check
recorded a conversion, and raises it there, so the `finally` is copied before
that raise, and a `finally` ending in its own exit leaves the error in that
slot, where it dies as a variable. So once `lower-semantic-cf` has run every
exit is an ordinary terminator preceded by real ops, and drop elaboration needs
no side channel: each death has an op to follow or a region entry to lead.

The VM binds a by-address parameter to its caller's storage's address
(`Binding::Address`), so a callee's writes land in that storage whether it
returns or raises, and a reference it returns is an address into that
storage. A `try` region runs its calls in the enclosing frame, its
`RegionCursor` unwinding a raise to the `except`.

### Places

A place is a slot and the steps from it. It is emitted as the ops that step to
it, `lit.ref_struct_ger` for a field and `mojito.ref_project` for the rest, and
described to a rule as a `mojito_dialect::place::Place`:

```rust
pub struct Place {
    pub root: VarId,
    pub root_ty: Option<TypeHandle>,
    pub proj: Vec<Proj>,
    pub projection_tys: Vec<TypeHandle>,
    pub ty: Option<TypeHandle>,
    pub through: Option<VarId>,
}
```

Its types are the ops' own handles, a parametric step's index
(`Proj::Variant`, `Proj::FieldAt`) is the attribute the step's op holds, and an
`InteriorOrigin`'s path is made of `lit::origin::PayloadSeg`s, so a pass reads
a place out of its op (`export::chain_place`) with nothing exported. The
emitter types its slots, its values, and its places with the handles the checked
facts hold (`Emitter::node_ty`), a reference's origin and mutability among them
(`lit::origin::RefType`), so a body imports and exports no type.
A callee's signature is its op's. Every function of the program has one before
any body is emitted, as upstream's `DeclResolver` resolves a declaration's
signature before its body, so a call of a function defined further down reads the
same handle as a call of one defined above.

A place is something that can be read, written, moved from, or borrowed:

```text
x
p.field
p.items[i].x
xs[i]
```

This is one of the key architecture choices. Mojo-like ownership and borrowing
need to know the difference between "the value computed by an expression" and
"the storage location this expression names."

Production checked lowering requires `root_ty`, one result type per projection,
and the final stored `ty`; the optional wrapper exists only for the deliberately
unchecked phase-test API. The emitter reads what the check says
of an expression's storage as an `ExprPlace`: the stable `OwnerId` it is rooted
at, whether it is the whole of that binding's storage, and its type.

Dynamic `Index(Reg)` projections conservatively overlap every index. A
`ConstIndex` is emitted only for an exact nonnegative literal selecting an
element of compiler-private heterogeneous `!kgen.struct` storage. This gives
each pack element a distinct ownership path without changing nominal collection
subscript dispatch. A store to such an element is a store to that path: an
`out self` initializer builds the storage one element at a time
(`self.storage[i] = Self.Ts[i]()`), the checker counts the field
initialized once every element is stored, and the VM's uninitialized `self`
holds one placeholder per element for the stores to fill.

When an accessor returns a reference used immediately as another receiver or
place — including the target of a field store or augmented assignment
(`xs[i].field = v`) — lowering evaluates it once into a hidden `RefType`
local. A `lit.ref_store` stores the handle and `mojito.loans_establish` retains its owner
generation; the derived place names that local in `through`. Later chained
loads, projections, stores, and calls therefore preserve provenance without
rerunning the accessor or treating its referent as owner storage; a nominal
subscript never becomes an index step on the collection.

Every value is typed, as every MLIR value is. An expression's result has its
checked type; a synthetic one (a handle, a short-circuit's or an iterator's
temporary) is typed where the emitter builds it.

The elaborator verifies the ops it built:

- `kgen-verifier` (`transforms/kgen_verifier.rs`), upstream's
  `KGENVerifier`, runs in every build on each instance as the elaborator
  places it (`rebuild_module`): the op verifiers, then the length of every
  SIMD vector a value holds, itself or in a field, which must be a power of
  two between 1 and 2^15. Its refusal is a failed function instantiation of
  the instance's template, in upstream's words.
- `ensure-no-parameters` (`transforms/ensure_no_parameters.rs`), upstream's
  `EnsureNoParameters`, runs in debug builds after the first `mem-2-reg`,
  where upstream's debug pipeline runs it. It refuses a parameter an
  attribute, a value's type, or a declaration still names.
- `verify_uses` (`elaborate.rs`), in debug builds, runs the walk over symbol
  uses, and requires each member a struct instance records to be a function
  of the module (`kgen::call::verify_recorded_members`).
- `check-llvm-translation` holds, over the finished program, what upstream
  leaves to LLVM: a type LLVM has none for, an intrinsic's index, and the
  ordering of an atomic read-modify-write or compare-exchange.

A concrete module admits a type with no LLVM type
(`type_facts::has_no_llvm_type`, `!kgen.deferred`, `!kgen.target`), as
upstream's elaborated KGEN holds attributes freely: an elaborator request runs a
body holding one, the VM carrying the attribute as an opaque value, and
translation legality decides what survives.

A struct member's `where` clause is declaration metadata:
`FunctionDeclaration.availability`. What decides it rides with it.
`StructDeclaration.declared` holds the struct's declared conformances,
each with its condition over the struct's binders;
`StructDeclaration.conformances` holds the struct's synthesized answer
for each lifecycle trait and `IsTrivially*` spelling
(`mojito_dialect::conformance::LIFECYCLE_TRAITS`), which depends on its
methods and fields as well; and `Declarations.traits` holds each declared
trait with its parents (a package's, through `trait_declaration`, decoded on
first lookup). The checker states these facts once per declaration
(`Checker::state_struct_conformances`), the package build for every library struct
and an importer's check for its own, and answers no struct for a trait
ahead of use. The elaborator decides `conforms_to(S, X)` when a clause asks
it, under an instance's bindings (`mono/availability.rs`), by the rule the
checker shares (`mojito_dialect::conformance::struct_trait_rule`): a declared
trait from the declared conformances that are `X` or refine it, a lifecycle
trait from its row, an operation trait never, and any other compiler-known
trait always. A compiler-modeled type that is not a struct (a `SIMD`
scalar, a tuple, a pack) conforms to a library-declared trait only as the
upstream struct it stands in for lists it
(`mojito_dialect::conformance::modeled_declares`): all of them `Sized`. It ranks and re-derives nothing. A member its instance disproves is skipped when struct
discovery reaches it and is an error when a call demands it. An instance that
fails to materialize fails the compilation. The text schema carries the three
fields from 1.9, and an older artifact reads as carrying none. Schema 1.10
adds the `sig_carried(type)` signature origin; schema 1.42 adds a struct's
`declared` list and each trait's parents, an older artifact's trait reading
as parentless.

A struct's unparameterized associated types ride the same way:
`StructTypes::associated` holds each member's type over the struct's
own binders (`ConformanceFacts::associated`, text schema 1.12). The elaborator
substitutes a signature's `C.Element` from the member of the struct `C` is
bound to (`StructInstance::associated_type`, `mono/evaluator.rs`), never from a
call's types. A parameterized member rides in
`StructTypes::parameterized`
(`ConformanceFacts::parameterized_associated`, text schema 1.46): its template
plus every parameter it declares, its infer-only `mut=` binders included
(schema 1.240), each keyed as the template names it, a value parameter by its
binder. An application (`ParamType`) carries the same whole list, as
upstream's does: the checker builds it once
(`Checker::member_application_arguments`), each `mut=` argument the mutability
its governed origin argument gives it, and a site that rebinds an application's
origins settles those arguments beside them
(`Checker::settle_member_mutabilities`). The member itself is found once, by
`StructDeclOp::associated_member` (`mojito-dialect/src/lit/structs.rs`),
the lookup `inline-parametric`'s `StructDeclOp::associated_type` uses too,
as upstream's substitution finds the alias in the conformance's witness: it
picks the row, checks the application's arity, binds the application's origin
arguments and the struct's own origins (each origin binder's argument in the
instance) into the template
(`checker::origins::subst::substitute_origin_params`,
which the checker's `substitute_assoc` shares), and returns its type and value
parameters beside their arguments (`AssociatedMember`). Each phase then applies
the struct's parameters and those binders through its own substituter, a `mut=`
binder the application leaves deferred staying its own reference in each struct
slot that reads it: `declared_associated_type` under the instance's `Bindings`
(`struct_instance`, which binds packs, defaults, and erased arguments),
`associated_type` through `ParameterEvaluator`. The elaborator reads the
declaration row off the struct's op (`StructCatalog::op`, `mono/catalog.rs`).
Elaborated ops carry no associated types.

A loop or comprehension whose iterable has an `__iter__` step, borrowed or
owned, splits its source from its iterator, as upstream's iterator is a value
of its own type: it calls `__iter__` as an ordinary method call, as upstream's
`emitForStmt` does, and stores its result into the iterator slot
(`$iterobj<N>`), and an owned `__iter__(var self)` takes the
source slot moved into its receiver, which no drop names again. The slot is
typed with `IterationProtocol::iterator_ty`: the checked `__iter__` result,
instantiated as an explicit `xs.__iter__()` is — the receiver instance's whole
origin tail substituted (`Checker::substitute_at`) and its
`origin_of(self)` bound to the named source
(`Checker::rebase_self_struct_result`) before `__next__` is instantiated on it,
so the yielded reference names a place within the source and the loop's loan is
that place. A generic bound's `C.IteratorType[origin_of(xs)]` (read off the
bound's own `__iter__`) is resolved at the loop site
(`Checker::resolve_iterator_origin`), and stays symbolic in a generic body,
which the elaborator substitutes like any slot type. The ops' verifiers reject
a `lit.ref_load` or `mojito.destroy` slot with no type.

A struct's compile-time value members ride beside them:
`StructTypes::associated_values` holds each member's value as a parameter
expression over the struct's own binders
(`ConformanceFacts::associated_values`, text schema 1.36). A read of a member
through a type that is still a parameter (`T.K`, `Self.T.K`) is a
`GetWitnessAttr` (`#kgen.get_witness`): the type, the trait that declares the
member, its name, and its type, which the elaborator answers once it binds the
type. The trait is part of the member's identity, so `Buf[T.K]` through two traits
that each declare `K` is two types. Of every trait the type's bound composes or
refines, it is the last to declare the member by module path and then name
(`Checker::lookup_trait_value_member`), as upstream's `resolveBody` of a
composition keeps the last. A substitution keeps the trait the read named. The
checker records it as `CheckedOp::ParamConstant`
(`Checker::read_type_member`, `type_member_value`), the emitter carries it as
`Const::Param`, and `native::mono` answers it per instance
(`InstanceContext::type_member`, `mono/evaluator.rs`), evaluating the member
under the bound instance's own bindings. A member whose value is a compile-time
application (`comptime V = P(2)`) is that application, closed over the
instance's bindings, which the elaborator then runs on the VM like any other,
as upstream's substitution reads the witness's attribute. A field read off
such a member (`T.V.a`) is a `StructExtractAttr` over the read, as for a
compile-time binding, so only the field crosses. A read on a closed type
(`A.K`, `B[4].K`, `Self.K`) folds in the checker. A parameterized value
member, upstream's generator, rides in `StructTypes::parameterized_values`
(`ConformanceFacts::parameterized_values`, text schema 1.80): its body over
the struct's binders and its own parameters. A read through a bound
(`T.get[0]`) is a `BindParamsAttr` over the witness, with the arguments the
checker bound against the trait's requirement. The elaborator answers the
witness with the conformer's constant generator, which the binding then folds.
Elaborated ops carry no value members.

A generic `def` call carries the compile-time arguments the checker solved, in
declaration order and in the caller's binder scope (its callee's parameters,
from the call op's `CheckedCallee::instantiated_args`). The elaborator binds
the callee's own parameters from them alone, substituted under the enclosing
instance's bindings (`infer_call`, `bind_instantiated_arguments`,
`mono/infer.rs`); it reads no operand, result, pack, or keyword type, as
upstream's `ElaborateGenerators` evaluates a call's parameter list and never
unifies (R2628). The receiver's struct arguments bind only the struct binders a
method call's record does not restate, and a trait member's `Self` is its
receiver's value type (`bind_trait_self`); a binder has one source, so
`bind_type` and `bind_value` keep the first binding. Elaborated ops carry none.

A rule over ops sits where upstream has it. An op's own verifier compares what
its operands, results, and attributes say: a call against the signature of the
callee it names (`kgen/call/verify.rs`, upstream's `verifyCallOp`, shared by
`kgen.call`, `kgen.call_indirect`, `kgen.call_param`, and
`mojito.call_method`), and an `hlcf.return` against its function's result. What
only a declaration of the module or its package decides is a symbol use's
(`kgen::call::verify_symbol_uses`, upstream's
`FuncSymbolAttr::verifySymbolUses`): whether an argument or a receiver is
passed by address, which requirement a witness names, and what a method call
binds. The same split holds the ops over a place (`mojito/slot/verify.rs`): the
op compares a load, a store, a binding, and an element's, a subscript's, or an
alternative's step with what its reference refers to, and
`mojito.loans_establish` holds its loans' interiors, while the walk over symbol
uses, which knows the function's slots and the declared fields, checks a field
step (upstream's `RefStructGEROp::verifySymbolUses`), the types a place
records, the slot it goes through, that an error slot a body or a `lit.try`
names by its number is one the body keeps, and that a `mojito.ref_make` or a
loan gains no permission. A value op holds what its own types say: the lane a
literal converts to, the element and address space a `mojito.pointer_convert`
keeps, the element a pointer load ends, the storage a `mojito.storage_get`
reads, the captures a `mojito.closure_make` binds of its callee, and the
prototype a `pop.external_call` names. Which copy, move, or destructor a site
runs is its type's declaration's, so the walk over symbol uses compares the
member it names with the one recorded (`mojito/lifecycle/verify.rs`). A member
that ends its receiver takes it in its storage, and a `mojito.drop_reg`
destroys no memory-only value. `check-lifetimes` holds what a value's end
decides: a slot or an owned value ends once, and nothing reads it after. In
debug builds both verifiers run after every pass. A value-returning body whose
end is never reached ends in `hlcf.unreachable`, and a `return` that names no
value returns the function's named result, inside a `try` as elsewhere. Types
compare by `mojito_dialect::type_facts::types_compatible`, where upstream's are
equal (R3085). It compares a struct's value argument as `lower-lit` leaves it,
without the origins of the types it holds, since an instance's key erases them
and a call keeps them. A generator's entry block has the type its `funcTypeGenerator`
signs, but for a receiver's and a collector's, and the emitter's verifier reads
no program a command runs.

`verify-parameters` (`transforms/verify_parameters.rs`) is upstream's
`VerifyParameters`: it checks that each parameter a body, a struct, or a trait
names is declared around it at the type it is used with, that no hole or
unsolved parameter is left, that a struct type holds one argument per
parameter in place, that a function bound to a parameter has the parameter's type,
and that nothing reads a parameter or an argument
`mojito.body` records as removed, then each symbol use. Debug builds run it
where upstream's pipeline does: after `lower-semantic-cf`, after `lower-lit`,
after each `inline-parametric`, and after the last pass. Every build runs it on
an artifact it reads. An origin parameter is looked up as every other is, by the
declaration and slot its use names, and an origin argument of a struct type is held to the `!lit.origin<m>` its
parameter has at the arguments beside it. Upstream's `simplifyParameters` is not
ported (R3530), and the pass does not look at an inflated function's declaration
(R3531).

`dialect::transforms::check_lifetimes::check_and_elaborate` is upstream's `CheckLifetimes` over the `kgen.generator` ops the emitter built. It
owns
the ownership dataflow: per function, the move and initialization scan,
carrying interior origins as upstream's `TrackedAndInteriorLiveness`, walks the
structured body as upstream's `CheckLifetimes` walks `hlcf`, and the loan check
walks it backward for reference liveness and forward for loan generations. The
loan check rejects only what upstream's checking rejects beside a live
reference: the end of the value a whole-place loan keeps alive (a move, a
consuming argument, a destruction — `LoanAccess::End`), a write through a
reference holding no mutable loan, and a mutable reborrow of a shared
reference. Upstream checks argument exclusivity at the call, in the checker.
The interior half of the lifetime scan reads a call's by-address operands, and
a variadic pack's elements, where the call or the pack consumes them, as
upstream's call reads its `!lit.ref` operands once every argument is evaluated.
A store into a variable (its `mojito.loans_establish`) replaces the interior generations it
carried, as upstream tracks the value a variable holds, so a view reassigned
after its container grew is not stale. The body stays structured for drop
elaboration and every pass after it, the elaborator and the post-elaboration
pipeline included; the VM runs it as it stands, and Pliron lowers its region
ops to LLVM blocks as `LowerControlFlow` does. A `try` is one op to
the loan check: it uses every variable its parts read, and no access or loan
inside it is checked (upstream has no persistent-loan check, so the exemption
stays on the pin's side). The compiler rejects findings as
`CompilerError::Verify`. The loan analysis reads each call's retained argument places
against the callee's declaration at the parameter each operand binds, the slot
of its position in the callee's layout, as upstream reads an operand's
convention off the callee's type; a call carries no convention list of its own
(`loan_lattice::positional_access`, over `KgenModule::declaration`): a place retained at a
slot whose argument writes (`CalleeSignature`'s `Input::writes`) — a `mut`, `var`, or
`deinit` parameter, or a `ref` whose declared `!lit.ref` type is statically
mutable — is an exclusive write, while a place lent to any other slot — a read
convention, or a `ref` under an immutable, parametric, or bare contract, which
no body can write through (a borrowing-view constructor, `Named`) — is a shared
read. A construction calls the `__init__` declaration its check selected, as
any call names its callee. An indirect call reads its callee's function type
for the slot's convention, and the `$write_formatted` and
`$write_repr_formatted` pseudo-methods read their argument. A place whose
slot's convention is recorded nowhere (a trait-dispatched or unresolved method,
a keyword slot, an untyped indirect callee) is `LoanAccess::Unclassified`: it
ends no value, and reaching it through a shared reference is no write through
that reference, since the checker bound the reference to the parameter.

A place's storage type is distinct from its expression value type. For a field
declared `ref[origin] T`, the place stores `RefType`, while an ordinary
load produces `T`. The VM chooses reference read/write behavior from this
checked place type; an address carries no tag to rediscover semantics from. The
whole of a slot whose type is a pointer value (a `Pointer`, its `!kgen.pointer`
or `!lit.ref`, or a struct held as its pointer field) is the pointer, not its
pointee, unless the place reads through the slot (`through` naming its root, an
inlined handle parameter) or the slot is a `mut`/`ref` parameter, whose handle
addresses the caller's pointer: the ops share that rule, which the VM's loader keeps (a `!lit.ref`
slot's address is its value, since the slot's declaration does not make it an
address, `address_parameters_of`), as upstream addresses a pointer local only
through a `!lit.ref`. Neither backend keeps a reference-pointer boundary:
a `mojito.ref_make` of a slot holding a pointer is a handle to that slot, and a
load or store through it reads or writes the pointer itself, as
`Pointer(to=result[i]).unsafe_write(p)` stores `p` into the element. A `ref`
binding whose referent is a pointer is read through the binding
(`Emitter::referent`), as any referent is, so its subscript dereferences the
pointer it designates.

### Constants, Calls, And Subscripts

`pop.global_constant` is upstream's
`GlobalConstantOp`: the `!kgen.pointer` to a read-only copy of a
constant laid out once for the program, at the element type of its
register's pointer. It has two producers. The bundled `global_constant`'s
body spells the op over its `value` parameter, which a template holds as
the `Const::Param` it denotes and the elaborator closes; the bundled
`ParameterList.get_span` calls it over the list's `#pop.variadic_to_array`
(`VariadicToArrayAttr`), a `!pop.array` of the elements. And
`stack-reuse` makes one of an allocation that only ever holds a large
array constant. Each backend lays the image out once per program (a
never-freed VM allocation, a private constant global natively), and
writing through it is undefined.
A value pack read at run time reaches `get_span` as the
`ParameterList[values.values]()` construction the checker spells in the
read's place, over the pack's raw list `KGENParamList[T]`, a compile-time-only
type no elaborated register, slot, or signature may hold: a runtime subscript
calls `__getitem__` and a runtime length `__len__`, even at a compile-time
index. A compile-time length is the struct's `size` member, read through
the value (`values.size`), whose body the bundled struct alone spells over
its raw list.

Public collection displays and comprehensions are ordinary calls. A
`kgen.struct_create` (upstream's `kgen.struct.create`) builds a declared struct's
value from one operand per field and runs no constructor: `sroa` emits one for a
whole read of a slot it split. Its type's drop may run code, but the op itself
runs none, so it is free of effects.

A subscript is the call of the accessor the check selected, its receiver operand
0 (`crates/mojito-emit/src/subscripts.rs`), as upstream's is. A `SIMD` subscript
is its declared `__getitem__` or `__setitem__` call, and a value getter's result
is a temporary, never a place. A slice literal is a call of its parameter type's
`__slice_literal__` constructor, whose value is passed like any index. Checked
assignment, including the single-index spelling `value[index] = replacement`,
retains whether the right-hand side binds as the last positional argument or the
keyword-only `value` after a variadic index pack. A mutable receiver place may
be rooted in a `mut`/`ref` parameter, so the setter writes back through the
caller's address the parameter binds.

A projection below a nominal reference-returning accessor is rooted in a hidden
caller handle. Lowering executes the selected accessor once, materializes its
typed `ref` result and loans, then appends ordinary field/private-storage
projections to that handle. It must not recursively turn
`container[index].field` into a raw `Place` rooted at the nominal container;
the extended handle is also the caller place passed to a later `mut` or `ref`
parameter or forwarded from a reference-returning function. Pointer, SIMD, and
private Tuple steps below that field retain typed dynamic/constant projections.
Verification distinguishes a place that forwards the `ref T` handle slot from
one that addresses its `T` referent, validates the `through` slot and every
concrete projected element type, and treats nominal `owner[index]` paths in
`mojito.loans_establish` as analytical origins rather than executable VM navigation.
Register-type closure makes the same root-sensitive distinction: borrowing an
ordinary field whose stored value is `ref T` produces an outer `ref (ref T)`
handle, while a projection through an existing `ref` or origin-bearing Pointer
forwards that capability and can never recover stronger mutability. Assignment
through a runtime alias likewise preserves the local slot's checked `ref` type:
the right-hand side types the referent write, never the handle storage. This
matters for union-origin free-function results, whose one handle may designate
any of several caller places.

Reference-valued List elements add one deliberate handle layer: indexing the
List first produces a handle to the element slot, whose stored value is itself
a reference handle. Lowering peels that outer slot handle before an augmented
write or chained method receiver is formed. The operation therefore reaches the
ultimate referent and never replaces the reference stored in the List element.
Relatedly, a chained subscript's loaded base register may legitimately stay
reference-typed one level above its place — the VM's `lit.ref_load` reads
through the address the slot holds — so the verifier peels exactly one
`RefType` level on both the storage and the loaded register when checking a
subscript receiver, symmetric by design. No consumer needs the register retyped
(analysis and drops read place types, not the loaded base register), so this
one-level tolerance is the sanctioned contract rather than a gap.

A place that reaches a stored handle *below* its root — through a `ref`-typed
field, or a single-pointee pointer field (`p.src[].v`) — is likewise not raw
frame storage, because the handle designates storage the executing frame may
not own. Reads, writes and drops of such a place all route through the
reference walk, which chases stored handles mid-projection and re-roots at the
storage they designate; frame-place navigation owns only handle-free storage,
plus a final dynamic index, which is a heap allocation's element or a nominal
`__setitem__` receiver.

Augmented nominal subscripts cross the checked boundary with call-local
adaptation and invalidation snapshots. For a value result this includes both
complete `CheckedCallContract`s plus the computed-result setter slot. The node is the
getter's call. The setter's, and an in-place dunder's, is checked at an occurrence of
its own, which no node holds (`call_of_its_own`), as upstream's `SubscriptDLValue`
emits two calls, so each contract carries the conversion of its own error
(`CheckedCallContract::raise_conversion`) and each call has its own raise edge. The
emitter evaluates the receiver and raw subscript operands once, evaluates the
RHS, applies getter-specific conversions and calls the getter, performs the
operator, then independently reloads any getter-mutated caller place and
applies the setter conversions before the setter's call. A mutable-reference
getter instead is the complete operation: the emitter calls it before the RHS
and calls the element's in-place dunder through its handle, or, for a native
scalar element, loads and stores through the handle, without selecting or
calling a setter. The value path passes the computed result to the setter by
the setter's convention: taken by an owned or converting value parameter, lent
to a `read` one. The getter's call is the same in either path, so neither
source expressions nor overloads are reconstructed. On a struct with no
`__setitem__`, the element such a getter reaches is itself an assignment place
(`xs[0].v += 7` over a `var` collector's `VariadicList`, `s[1].v = 5` over a
`Span`): the checker's `check_place` marks the subscript's handle a
reference-value use, as it does a call returning a mutable reference.

Checked membership on a nominal struct likewise lowers to the selected
`__contains__` call, with a retained container place and the source value
as its argument, so the borrow is kept. `not in` negates that checked call's Boolean result.

Intrinsic `String` and `repr` formatting retain a nominal argument's
place, when one exists, through its `Writable` call. This is a liveness fact,
not a runtime ownership guess: drop elaboration cannot release the original
pointer-backed owner after loading the value but before formatting finishes.

A load of a slot carries a `UseMode`:

```rust
pub enum UseMode {
    Copy,
    Move,
    BorrowShared,
    BorrowMut,
    Forward,
}
```

This lets later analysis distinguish ordinary reads, ownership transfers, and
borrows without reparsing expressions. `Move` and `Forward` both end the slot
(`UseMode::moves`), and ownership treats them alike. `Move` initializes new
storage, so it runs the type's move initializer. `Forward` hands the slot's
storage to an owned (`var`/`deinit`) parameter of the call that consumes the
register, so no move initializer runs, as Mojo's owned argument convention
binds the caller's storage. The emitter emits `Forward` for a whole-slot `x^`
its consumer binds `OperandBinding::Owned` (`Emitter::load_arguments`): an
argument, a receiver, or an operator operand whose call's selected callee
declares a regular owned parameter for it, read off the call's checked contract
or its `CheckedCallee::conventions` (`Emitter::call_operands`), an element an
owning (`var *xs`) collector gathers, so the pack holds the caller's storage as
upstream's owned `VariadicList` does, a discarded transfer (`_ = x^`, `x^` as a
statement), and a `Variant` payload. The emitter also emits `Forward` for a
conditional expression's merge read (`Emitter::conditional`), of one the
checker did not find a reference: each arm
initializes the result temporary (a `^` arm by a move, a place arm by a copy
the checker marks `ValueUse::copied`), and the consumer takes it as any
other rvalue.

### Partial Moves

A whole variable's move is a `lit.load_consume` of its slot, its `UseMode`
`Move` or `Forward`. A field's move, and a constant-index move from
compiler-private pack storage, is a `lit.load_consume` of the place.

This allows the ownership analysis to understand:

```mojo
var x = p.a^
print(p.b)
```

as valid when `a` and `b` are distinct fields, while rejecting a later read of
`p.a` or a whole-value move of `p` before `p.a` is reinitialized.
The same rule lets generated heterogeneous-pack code move `storage[0]` and
`storage[1]` independently; runtime-indexed places remain conservatively
overlapping.

### Calls

the emitter calls keep the information their backends need for Mojo-style
conventions:

- positional argument registers, a by-address one the reference the call
  passes, which the VM binds as its callee's parameter
- keyword argument registers
- simple caller places aligned with both positional and keyword `mut`/`ref`
  arguments, which the loan analysis, the inliner, and Pliron read (the VM
  reads only a `deinit` receiver's, which its call consumes)
- an optional callable-value place for a nominal `mut`/`ref __call__` receiver
- source-ordered compile-time parameter arguments, retaining an optional name
  separately from the optional value register (type arguments have no register)
- the resolved lowered callee name when the checker selected an overload
- the checker-selected concrete error type when the call may raise

A non-capturing function value is its `{invoke, env}` pair with a null
environment. Calls through a function-typed local or a general callable
expression lower to `kgen.call_indirect`, whose callee register is resolved to a
function symbol by the VM before it pushes the ordinary explicit frame. It
retains positional and keyword argument places and, for nominal callable
values, the callee place plus the exact checker-selected `__call__` symbol. A
`def(...)`-typed parameter retains the same signature as an abstract dispatch
symbol; its value is a function or closure, never a struct, since the checker
rejects a nominal callable where a `def(...)` value is expected, as the pin
does. A call through a `def(...)` bound (`F: def(Int) -> Int`, `f(x)`) is not a
`kgen.call_indirect`: upstream reads the bound as a trait whose one requirement is
`__call__`, so the emitter lowers the call as that requirement's `mojito.call_method`
on a read receiver, its `resolved` the bound's dispatch symbol
(`mangling::requirement_target`, `bound_call_contract`), and the ops'
verifiers reject a `kgen.call_indirect` through such a bound. A generic bound's
requirement is generic (`F: def[n: Int](Int) -> Int`, `f[2](40)`): the call
carries the bound's compile-time parameter declarations and the arguments it
applies, as a generic method's call does, and the verifier binds the signature
its solved arguments instantiate, else the symbolic one under the bound's
binders. Where the bound closes, the call folds as a witness lookup does, by
one rule in `inline-parametric` and in the specializer: on a struct, closure
storage included, to the member its `def(...)` conformance records
(`KgenModule::callable_witness` when the bound spells its signature over the
callee's binders), on a function's inflated type to its callee's direct call
(`transforms::witness_folds::fold_witnesses`, the bound's compile-time
arguments binding the callee's by position). A function value
conforms to no bound, so no such call reaches one: a run-time function value or
a struct declaring no `def(...)` conformance at a bound is the pin's conversion
error (`Checker::callable_bound_argument`). A module function's compile-time
reference at a `def(...)` bound binds it to that inflated type, as upstream
binds `F` in `apply(dbl)` to `inflated$<signature>` with `#__CALL__#=dbl`: the
checker inflates the argument where it solves the bound
(`Checker::callable_bound_argument`), synthesizing one field-less struct per
signature whose `__CALL__` value parameter names the callee
(`Checker::register_inflated_function`, held in the declaration table's
synthesized tier, `DeclarationTable::synthesize`), and records the inflation,
which the seal makes an `ImplicitOp::Inflate` node wrapping the reference's,
which the emitter lowers as an empty `kgen.struct_create`, and which the declaration
pass declares the struct from (`inflated_function_declarations`,
`mojito-emit/src/declare.rs`). A capture-free nested `def` or lambda inflates
too, its `__CALL__` the nested generator applied to the enclosing binders
(`Checker::nested_callable_symbol`), and a bracket over a generic one
(`inner[5]`) applied next to the arguments the bracket bound; the elaborator
names the requirement call's callee as that generator under the instance the
arguments spell (`Specializer::apply_nested_generator`). The ownership analyses
bind its arguments to the bound's signature
(`register_ends::Callee::Contract`). A generic `def[...]` bound's call is the
generic requirement call (R2005). Every call of a struct value is its
`__call__` `mojito.call_method` from the check on, as upstream's `CallNode` resolves
it, so the ops' verifiers reject a struct-typed `kgen.call_indirect` callee and the
elaborator rewrites none; the folded requirement call names the `__call__`
instance, and that call is what demands the member (R1009, R2102). The member
is the one the struct's witness table records for its `def(...)` conformance
(`StructDeclOp::callable_witness`), as for a declared trait's requirement:
the checker records that table beside the struct's trait conformances, the
emitter records one for each closure storage's `__call__` witness, and neither
the elaborator nor a verifier composes a `{struct}.__call__` name. A
conformance is found by its function-type trait, of which a struct declares at
most one, since the call's dispatch symbol spells the bound's signature and a
generic struct's conformance spells its own parameters. Consequently same-arity
`__call__` overloads do not fall back to runtime value tags or
source-name/arity selection. The checker has already matched the arguments
against the callable signature, so indirect execution shares the same
function/reference ABI without adding dynamic overload ranking.

For a generic indirect call, `kgen.call_indirect` also carries the checked
anonymous callable's parameter list. The VM first binds source-ordered
positional and named bracket arguments to that contract, then evaluates omitted
scalar and symbolic callable defaults in declaration order. Only after the
contract has produced concrete value slots are they renamed positionally to the
alpha-equivalent implementation binders. Contract defaults therefore govern
partial and named calls even when the runtime function value declares different
defaults. Origin/OriginSet arguments remain semantic-only and never enter this
runtime vector. When checking has concretely instantiated a generic callable,
the emitter also gives the call its complete declaration-order `PayloadTyArg`
list (including defaults) and the resulting monomorphic contract. This pair is
semantic-only: the verifier reconstructs type/value substitution from it rather
than searching earlier `Const` ops. A dependent indexed type must thereby
resolve to one concrete operand/result type before executable argument
verification. A call which remains inside an unspecialized generic body may
retain a symbolic dependent type only when every referenced compile-time name
is owned by an explicit enclosing value binder. The ops' verifiers also check
the retained declaration list against the callee register type, validates every
value register, and rejects malformed raising and statically decidable
reference-result metadata.

`FuncType` holds its signature (`FuncSignature` reads its parts). A
generic function's type is a `GeneratorType` whose body is a `FuncType`,
as upstream's `FuncTypeGeneratorType` is a view of a `GeneratorType` whose body
is a `FuncType`: `AstType::generic_func` gives that view, and
`AstType::callable` reads either form's signature. The check reads a signature
off the handle alone (`AstType::callable`), and a call off its callee's
(`overload_support::CalleeType`). A generator that *yields* a
function type is another type, `__generator_type[n: Int] def() thin -> Int`
beside `def[n: Int]() thin -> Int`. Its body is a generator of no parameters
over the function, as upstream types every function by a generator.
`kgen::param::generator::body_of` adds that generator where a type becomes a
generator's body, a replaced type parameter included, and `yielded` beside it
takes it off. The type of a function with no parameters is a bare `FuncType`
anywhere else (R3743). The signature retains both the `raises` effect and its
optional error type.

The type of a function read as a value also names the function whose declared
defaults a call through it takes for the arguments it leaves out
(its pog's `PogDefault::Declared`), where upstream's function type holds the
default attributes themselves. So a variable keeps the defaults of the function
it was declared from whatever is assigned to it later, and one annotated
`def(...) thin` has none. The check puts it on where a name is read as a value
(`Checker::with_named_defaults`) and only when the defaults are read at run
time. It is part of the type's identity, so two functions merge in an `if`
expression, a display, or an `==` of types only when they declare equal
defaults: `Checker::shared_defaults` gives functions of one signature and equal
defaults one representative, as upstream's structurally equal attributes are
one. No conversion reads it (`AstType::coerces`), but an argument of a nominal
type keeps it (`AstType::arguments_coerce`). `filled_defaults` and the emitter
bind a call through a value against that function
(`mojito_emit::call_defaults::value_bindings`). `verify-parameters` checks it as
any other use of a parameter.

An instance holds no argument list. The elaborator drops each argument's name,
passing kind, and default from a function type as it closes an instance's types
(`type_facts::without_argument_names`), so function types that differ there
alone share one instance, as they do past upstream's `LowerLIT`, which rebuilds
each from its values, conventions, and effects. Before that they are distinct,
and no conversion of a nominal type's argument drops one
(`AstType::arguments_coerce`).

The type of a function taking `*args` holds the collector's element type and
its convention (`call_contract::variadic_convention`), as upstream's
holds a convention per argument: a `var *xs` function and a `*xs` one do not
assign to one another, and every rule about the arguments a call gathers
reads the convention off the callee's type, never by the callee's name. The
keyword-only marker a declaration's collector always sets is dropped from the
type when no parameter follows it (`FuncSignature::keyword_only_start`), since
upstream's type marks keyword-only arguments and there is none to mark.

A source function type also retains a `var **kwargs: T` parameter as the
checked `kw_variadic` collector rather than flattening it into the ordinary
parameter vector, so indirect calls preserve structural keyword binding.
`SignatureKey` likewise stores a distinct keyword-variadic type key; ordinary,
positional-variadic, and keyword-variadic slots with the same element type
therefore cannot collide in lowered callable identity. A free function's
signature walks its parameters in declaration order on both the definition and
the call-resolution side, and the names of the parameters after a `*args`
collector — keyword-only by position — join the key, so `f(a: Int, *rest: Int)`
and `f(*rest: Int, a: Int)` are two declarations with two symbols. Direct
overload resolution carries the selected candidate's effect alongside its
lowered symbol, and an indirect call reads the effect from its callable type.
Generic substitution includes error types, with a nonraising callable inferring
`Never`. `Never` is the bottom type, and `raises Never` is treated as
nonraising. A protected `try` records the errors its body can raise and gives
the `except` binding that type. Effect checking therefore happens after
candidate selection instead of conservatively attaching one effect to every
declaration sharing a source name, and before lowering. The same path is used
for trait requirements and bounded method calls. `kgen.call`,
`kgen.call_indirect`, and `mojito.call_method` (a subscript among them, as its
accessor's call) retain the selected optional error type for the ops'
verification; the VM does not rediscover an effect from a source declaration.

A generic function's type closed over its own binders
(`kgen::utils::has_free_binders` is false) is not symbolic: it is a concrete
type argument (`OptionalReg[G]`, a `Pointer[G]` element, an op's type operand),
as upstream's generator type is, and concrete ops may carry it there. No value
of it has a runtime form, so the checker rejects a runtime binding of one with
the pin's "cannot use parametric function as a runtime closure", as it does one
deduced into a type parameter or a pack element (`generics::unify`'s `Param`
arm, which a callable-bounded binder is exempt from, and `infer_use_params`'
pack arm). A `comptime` alias of a function type with its own binders lowers
through `Checker::lower_anonymous_callable_type`, as a callable bound does.

When a generic function's type appears where a concrete `FuncType` is expected,
the checker solves its type parameters from the expected parameter and result
types and validates the resulting monomorphic signature. When both sides are
generic, it alpha-normalizes their binder names, preserves arity and bounds, and
compares the resulting callable shapes directionally. Binder defaults and the
infer-only marker govern calls through the contract but are not part of current
Mojo's generic-callable conformance identity.

There are two source forms that otherwise look similar in a declaration's
compile-time parameter list:

- `F: def(T) -> T` declares a type parameter with a checked anonymous callable
  constraint. Its `DeclExtra::Type { callable_bound, ... }` retains the complete
  dependent function type, generic or not, so a call through `F` inside the
  template is checked against that signature. A monomorphic contract requires
  one monomorphic function type or a struct with nominal `def(...)` conformance;
  a contract with its own `def[...]` binders accepts an alpha-equivalent generic
  function. A shape-compatible `__call__` and an unresolved overload set do not
  satisfy either form. A nonraising/read-only implementation may satisfy a
  raising/mutable contract because it demands no more capability, while binder
  bounds, ownership-changing conventions, and reference origins remain exact.
- `callback: def(...) thin` declares a callable **value** parameter (the pin's
  removed `capturing` effect is a parse error). `Origin` binders are
  semantic-only, and `//` separates infer-only binders from explicitly supplied
  ones. The bracket argument is evaluated to a callable register, then reified
  under the parameter name as a hidden typed local; it is not counted among the
  function's ordinary source-call ABI parameters. Calls through that local use
  `kgen.call_indirect` like any other callable value. The callable type may have its
  own nested `def[...]` binder scope; ordinary runtime parameters cannot use
  that parametric type directly and must use one of these compile-time forms.

An omitted callable-value argument is represented by `CallableDefaultPayload`,
not by a constant. `Symbol` retains the checker-selected function
specialization, `Parameter` aliases an earlier reified callable, and `If`
selects recursively between those plans using a dependent compile-time
condition. The VM evaluates the plan in declaration order after preceding scalar
and callable parameters have been reified. The generic identity carries only a
symbolic occupied-slot marker, so neither a static function nor a captured
environment is serialized as a compile-time closure payload.

An explicit `function[origin_of(place)]` expression is the current-Mojo
spelling for materializing an origin-generic function as a value without
erasing its loan contract. The checker binds the function's semantic-only
Origin parameters to the caller's checked origins and produces a concrete
`FuncType`; its parameter reference signatures and reference-result
signature are then ordinary indirect- call facts. The runtime value still needs
only the resolved symbol because the origin substitution has already
constrained legal calls and escapes. A non-overloaded stateless nested function
combines the same substitution with its resolved lifted symbol, so top-level
and lexical function values share indirect lowering. Origin arguments are split
from ordinary compile-time arguments before candidate checking. They therefore
participate in direct overload selection, compose with inferred generic
arguments on direct calls, and compose with explicit ordinary generic arguments
on function values. Specialization binds the complete source parameter layout:
a variadic type/value pack consumes only the positional segment available
before required suffix parameters, while a named Origin may follow the pack and
remains on the rewritten call. Origins, OriginSets, and callable-value
parameters stay symbolic on generated specializations instead of shifting the
evaluated type/value arguments; a checked type's origin argument spells as its
binder where the clone has one in scope and as upstream's `_` placeholder
otherwise. An overloaded function value is selected by an expected `def(...)`
type or, with none, by its brackets: the checker specializes every candidate,
retains the unique compatible lowered symbol, and rejects a set that neither
selects one of. Mojito can also
combine a captured nested environment with an explicit-Origin contract; the
pinned nightly rejects materializing that form, so it is classified as an
acceptance divergence.

An overloaded function's name is no typed value until its destination's
`def(...)` type selects one candidate; the selected lowered symbol and its
raising effect are retained in checked data. A generic call solves its arguments
in order, so a set is selected at a parameter's type once the arguments before
it have solved that type (`Checker::solving_argument_ty`). A struct is callable only when its declaration
nominally lists a `def(...)` conformance and its `__call__` method matches that
contract. Function-type generic parameters, `mut`/`ref` conventions, reference
origins/results, and raising effects are retained while checking that contract.
This applies both to parameters declared inside `def[...]` and to a dependent
outer `F: def(...)` bound. Indirect VM calls dispatch such values to the
checked method—including a signature-qualified same-arity overload—and carry
the receiver place when `__call__` needs writable/reference access. Typed-the
ops' verification checks an abstract target against the callable type, then
checks a concrete nominal target against its declaration and argument types
whenever the receiver is statically known.

The environment is semantic callable-type data.
`lit::signature::PayloadEnvironment` distinguishes an unqualified contract, an
explicitly `thin` function, a closure's storage, and a capturing closure, whose
capture set is a canonical concrete list of `PayloadCapture { origin, write }`
entries; no source spelling names one since the pin removed the `capturing`
effect. The latter records read versus write access, flattens origin unions,
removes duplicates, and lets a write subsume a
read of the same origin. An `OriginSet` is deliberately not a reference-origin
union: it describes storage retained and accessed by a callable environment,
not storage a returned reference may designate. Substitution and nominal
callable conformance preserve the environment contract, and origin escape
checking recursively visits concrete environment dependencies.

Escape enforcement is a checker origin rule at *both* frame boundaries. The
return boundary checks a returned value's aggregate origins and a `ref[o]`
contract's actual origin; the store boundary applies the same predicate at
place writes whose destination root outlives the frame (a parameter or
`self` owner from the per-body escape context, including variadic collector
parameters): a store fires only when the stored value carries loans — or the
destination is `ref`-typed storage, whose rebound handle becomes the loan —
and some origin is rooted at frame-local storage. Parameter-rooted loans
store outward freely, so origin-parameter-bound flows such as
`self.field = make_iter(self.data)` stay accepted. Ownership analysis remains
the lazy within-frame layer (interior origins are invalidation generations,
not exclusive loans; eager whole-loan exclusivity is not promised). Mapping
key yields are declaration-level immutable via the `ref` signature's
immutable-origin cast (`ImmOrigin(...)`), which
`Checker::lower_ref_clause` unwraps and pins to `OriginMutSlot::Known(false)` so
the loop site's parametric-mutability upgrade never applies; the upgrade
direction is rejected.

Nested functions are lifted with explicit closure environments. Capture lists
appear directly as `{...}` after effects; the removed `unified {...}` spelling
is rejected with a contextual parse error. `imm`, `mut`,
and `ref` captures become references to the captured place with their
checked permissions, `var` clones the value when the declaration executes,
and move
capture transfers the value at that same point: a capture-list `def` stores
each in its closure's storage struct, which every call passes.

The stored reference handle is not itself a persistent loan spanning declaration
to invocation. The enclosing code may access or update its owner between those
events, and an `imm` capture observes that current value. Loan conflicts apply
when the closure is used under its checked capture convention; owned copy/move
captures instead operate on their field of the closure's storage.

The checker resolves every explicit, defaulted, and intermediate forwarding
capture to a stable `OwnerId`, exact storage type, and capture convention. This
includes explicit captures unused by the body: copy/move still happens when the
declaration executes. Checked call, identifier, type-application, and
declaration occurrence identities then select a nested registry keyed by
`OwnerId`; same-name declarations in disjoint blocks cannot alias. Lifted
capture parameters and declarations use the retained storage type rather than
an opaque environment placeholder.

Each checked capture also carries the origins retained by its stored value and,
for `imm`/`ref`/`mut`, the read or write access to its source place. Finalizing
a nested declaration folds those facts into its concrete callable environment.
At every direct, indirect, method, constructor, or nominal subscript call, the
checker collects the concrete environment accesses of both the callee and
non-escaping callable arguments into `CheckedCallee::capture_accesses`, the
call op's own attribute. The checked body keeps that op; the emitter maps stable
owners to local places and stores the result on the call as its capture
accesses. Verification checks the typed call, and persistent-loan analysis
treats each entry as an access only for the call's duration. This is why a
mutable closure invocation conflicts with a live alias of its captured owner
even across a downward-funarg boundary, while ordinary owner mutation between
closure declaration and invocation remains valid.

Capture discovery builds a lexical tree and lifts descendants recursively at
arbitrary depth. Each lifted symbol encodes its complete lexical path; the
nearest declaration wins under shadowing, and each intermediate environment
forwards only captures permitted by its own explicit/default policy. Capturing a
sibling captures the already materialized sibling slot, its storage struct, not a
rebuilt or flattened copy of its transitive environment, so declaration-time
snapshots and moved state remain stable. A sibling `def` with no capture list, or
an empty one, is a function, as upstream's `promoteClosure` makes it: a body
names it without capturing it, and a capture list that names it is rejected
(`Checker::names_stateless_closure`). One with a default convention (`{imm}`) is
a closure with a storage even where it captures nothing. `lit.ownership_use` retains exact existing callable/reference
slots and never fabricates a slot for a transitive capture; it extends a live
range for the lifetime check and is erased by `lower-lit` after drop
elaboration. Lifted
specializations retain their exact regular/default/variadic/keyword/marker/effect
ABI; reference returns and a named `out` result remain part of that checked ABI.
The checker rejects undeclared captures and every path that would let an
environment outlive its defining function.

Compile-time specialization distinguishes evaluated parameters from retained
runtime/semantic parameters. Scalar values, ordinary types, and packs may drive
`comptime if` or `comptime for` and are baked into the generated body. Origin,
OriginSet, and explicit callable-value parameters remain on its signature, and
their source arguments remain on the rewritten call. A scalar-controlled branch
can therefore select code that later invokes a captured callback without asking
the compile-time universe to own that callback. A function's symbol is a
compile-time value, a `FuncSymbolAttr` (upstream's `#kgen.func.symbol`):
the checker resolves a struct's or a `def`'s callable-value argument to it, or
to an enclosing callable binder's reference, so `S[seven]` and `g[seven]` are
instances of their own, the emitter carries the symbol as a parameter attribute
rather than a register, a body reads `f` or `Self.f` as the parameter constant
the elaborator folds to `Const::Function`, and the elaborator binds a callable
binder, a callable pack's list, and a callable default to it. A closure naming
either binder is its storage's method, the storage taking the binder as a
parameter. A capture-free nested `def` or lambda is the symbol of its generator
applied to the binders in scope where it is declared
(`Checker::nested_callable_symbol`, recorded when the `def` is bound), as
upstream's symbol of `outer::inner` applied to `outer`'s parameters. The check
names the body by a check-time symbol keyed by its declaration
(`mojito_symbol::symbol::nested_check_name`), and the lift of the body
declaring it (`ClosureLift`), which names every body nested there,
renames each such reference to the lifted symbol applied to the binders its
lowered generator closes over, as `liftClosure` replaces every use of the
nested op's symbol: the enclosing binders for an ordinary body, the storage's
parameters inside a closure's storage method, and the lifted function's
parameters inside a compile-time expression lifted to one, the arguments a
bracket bound to the body's own binders kept after them. A lambda so bound
still declares its hidden `def` in its scope, the attribute reaching its node
(`CheckedParamArg::Attribute`). The elaborator closes the arguments under the
caller's instance and names the nested body's instance from them
(`Specializer::function_value_instance`), the one a `mojito.closure_make` of
the body in that instance names, and a callable binder bound to such a symbol
reads as it directly, since a closed application among its arguments is no
folded constant. The enclosing binders are every one in scope, a pack's list
binder and a callable binder included: both enclosing binding paths
(`bound_enclosing_arguments` for a symbol, `enclosing_bindings` for a
compile-time application) bind an enclosing type pack whole
(`unify::bind_pack`), as a callee's own pack binds, so a pack read in the
nested body folds. At a `def[...] thin` value binder the argument is the same
symbol with its own binders left open, a module or static generic function, a
nested generic `def`, or a capture-free generic lambda, so no register carries
it: the elaborator names a nested generator's symbol at a generic function's
register as that generator under the instance its symbol applies it to
(`Specializer::name_nested_callee`), and each call through the binder binds
the rest. A function named where a compile-time value is read (`comptime h =
sq`, `comptime f: OptionalReg[F] = sq`) is the same constant, typed by the
function's signature (`Checker::function_symbol_value`,
`checker/constraints.rs`): the check types the signature of a module `def` a
constant, a struct member, or a method signature reads when the read misses it,
on demand (`Checker::serve_module_function`, for each constant's fold
`fold_module_constant`), the counterparts of upstream's on-demand declaration
resolution, and a call through such a constant is the call of the function it
folds to (`folded_function_callee`, `infer_call`); a bracket over a function
(`comptime g = twice[4]`) folds to its specialization's symbol, and a call
through a module one is the call of that instance at the bound arguments, each
slot the bracket left open (`first[_, 6]`) holding the origin the call infers
(`folded_call_arguments`), as upstream folds a call of a `#kgen.func.symbol`
constant. VM compile-time execution freezes a function value back to its symbol
(`Freezer`, `machine/comptime.rs`, reading the code address its `invoke`
holds), a closed constant may hold one as a leaf (`argument::is_closed_leaf`),
and the elaborator and the native reachable set treat each such leaf as a
function value the instance reaches (`ParamKey::func_symbols`).
No constant is a closure: this residualization is not arbitrary
callable CTFE, and it does not make closures escaping. A closure's storage does
not convert to a run-time `def(...)` value or bind a compile-time callable value
(matching current Mojo), while a closure-trait binder `F: def(...)` takes it as
a run-time argument.

Runtime `for`, tuple-unpack, and `except` targets likewise retain checked owner
identity and storage type across emission. Unpack uses
each target expression's occurrence/owner facts; loop and handler declarations
seed exact owner slots. A handler may therefore shadow an outer same-name value,
host a nested closure over its `Error`, and restore the differently typed outer
binding afterward without name-based slot reuse. Future pattern and coroutine
binders can extend this declaration/binder boundary instead of forging source
locations.

That lets a `mut`/`ref self` method bind directly to caller storage, including
when the call executes synchronously inside a structured region. For overloaded
method calls, the call also carries the resolved function name, such as
`Counter.bump$ov$Int`, so the VM does not have to reconstruct type-directed
dispatch dynamically.

### Overloaded Names

Overloaded definitions lower to stable signature-based names. The source name is
kept for non-overloaded declarations, but an overload set uses names of the form:

```text
function$ov$ParamType$OtherParamType
Struct.method$ov$ParamType
Struct.__init__$ov$ParamType
```

For example:

```mojo
def choose(x: Int) -> Int: ...
def choose(x: String) -> String: ...
```

lowers to functions named roughly:

```text
choose$ov$Int
choose$ov$String
```

This is intentionally a lowered compiler name, not source syntax. It gives The
emitter and the VM a stable identity for each candidate, including same-arity
overloads. It also keeps arity overloads and type overloads on one mechanism
instead of special-casing `name#arity`.

Signature identity and this name scheme are owned by one canonical module,
`crates/mojito-symbol/src/symbol.rs`: a signature is typed data
(`SignatureKey`, built from either the declared annotation expression or the
checker-resolved type — both spell a type from its annotation, e.g. `Point`,
`Pair$Int`) and only the module formats the final symbol. The checker, the
emitter, and the elaborator all route through it, so the recorded callee always
names the emitted function; `tests/symbol_test.rs` pins the spellings and scans
the facade's `src/` and every `crates/*/src/` for stray hand-built `$ov$`
strings.

The signature stores a keyword-variadic collector separately from positional
types and emits a `$kwv$Type` component when present. Thus
`def route(value: Int)` and `def route(var **options: Int)` have distinct ABI
identities even though their sole declared element type is `Int`; definition-
and resolution-side symbol construction use the same field.

Across phase boundaries, Mojito names source syntax and checked semantics
explicitly. An annotation expression is parser-owned syntax; an `AstType`,
`binding_ty`, and a declaration's `FunctionTypes` are checker-resolved facts. An
annotation is one whole expression, as upstream's AST keeps it, and the AST has
no second representation of a type. The checker types an annotation as
upstream's `emitExprType` does, with the one compile-time builder:
`Checker::emit_expr_type` is `annotation_type` (`denoted_type` over `build_ct`)
in the type context, where the `None` value is the none type, so the parser
rejects no annotation for its shape. That holds for every annotation: an index
into a type sequence or an applied member
(`Self.IteratorType[origin_of(self)]`, `values.Ts[i]`) is the builder's member
subscript over `Checker::indexed_projection_type`, a pack spread (`*Ts`) is the
pack it names, and a reflected handle's `.T` is the builder's reflection read,
so `emit_expr_type` neither views nor resolves. The checker's origin, binder,
struct-field, trait, alias, and builtin-fold readers read the annotation
expression itself (`Expr::bracket_application`, `Expr::self_member`,
`ParamArg::spread_operand`), as upstream's do. So do the constraint,
compile-time-validation, and initializer-list readers. The checker has no
second representation of an annotation, and where a reader asks whether a chain
is rooted at a type, it resolves the root name (`Checker::may_denote_type`), as
upstream does, never its letter case. Every annotation slot (`var` and
`comptime` annotations, struct and trait `comptime` members, struct fields,
union payloads, a parameter's type, a result, a `raises` type, a receiver's
annotation, a callable conformance, and a type parameter's value type and
callable bound) stores the annotation expression itself, as upstream keeps it,
and the checker converts it when it reads it (`Checker::emit_expr_type`,
`Checker::trait_value` for a struct or trait `comptime` member's `&`
composition). The builder's leaves take the expression's parts, never a view:
`applied_type` a name and its bracket, `member_type` a member read's base
expression, `indexed_projection_type` a subscripted member, and
`self_pack_type` the enclosing struct's own parameter. A synthesized slot is
built as the expression source would spell, and an elaborator rewrite of an
annotation edits the expression (`visit::walk_annotation_names_mut`). A `def`
function type and a `__generator_type` are their own expression nodes
(`ExprKind::FunctionType`, `ExprKind::GeneratorType`), whose parameter types
and results are annotation expressions, and every bracket operand is an
expression. No view is stored anywhere: the checker's own tables keep the
annotation expression (`ApplicableFunction::result`,
`StructInfo::associated_spellings`) and view it where they read it.
`AnnotationSite` keys declaration annotations at the checked boundary, after
which the emitter, the ops, and the VM carry only the resolved type. In particular,
variable initialization and function-entry coercion no longer reinterpret
source annotations in the backend. Missing checked facts are compiler invariant
diagnostics carried by the lowering/backend result—not permission for
compatibility APIs to guess from unchecked input.

### Try

`lit.try` holds regions, each one block. A region's ops use the values and the
slots of the function around it.

The structure is upstream's `lit.try`:

- body runs first
- `handlers` are `lit.try`'s variadic `exceptRegions`, of which the
  verifier requires at least one (`TryOp::verify`); a raise naming the
  `try`'s label enters the one its `handler` index names, and the
  verifier rejects an index out of range (`TryRaiseOp::verify`); each
  handler names its own error slot and arguments; a `try` nothing raises
  to and without an `except` holds one `hlcf.unreachable`, the stub
  region upstream's `parseTryStmt` gives a `try`/`finally`
- `else` runs only when the body completes normally
- `finally` is `lit.try`'s `finally` region, which the dialects'
  `lower-semantic-cf` copies before each exit of the other parts; a body
  `lower-lit` lowered holds none
- `return`, `break`, `continue`, and a raise naming an enclosing `try`
  leave the region as non-normal flows
- its values are `lit.try`'s, which only `mem-2-reg` gives it: the body takes
  none (`TryOp::getEntryTargets`); every raise entering a handler carries that
  handler's arguments as `lit.try_raise`'s operands; the body's `lit.try_yield`
  carries the `else`'s arguments; and the handlers' and `else`'s
  `lit.try_yield`s carry the op's results

### Structured Region Ops

`lit.try` is one of six region ops. The other five are upstream's `hlcf` ops
(`docs/structured-control-flow-plan.md`):

- `hlcf.if`: a `then` region, elifs, each a condition region and an arm, and an
  `else`.
- `hlcf.loop`: a body whose arguments the op's operands define on entry.
- `hlcf.comptime_if` (`hlcf.comptime.if`): a list of conditions, an arm for each,
  and an `else`.
- `hlcf.comptime_for` (`hlcf.comptime.for`): a body whose arguments its operands
  define on entry, and an `else` that is one `hlcf.unreachable` and takes no
  arguments.
- `hlcf.match`: case regions, each of which tests its pattern and runs its body,
  and an `else`.

An `if` and a `match` enter their first region with no values, as upstream's
`getEntryTargets` do. The terminators entering a later region define its
arguments:

- `hlcf.if_elifcond_yield`'s values are its arm's arguments and the next
  region's, the next elif's condition or the `else`, as
  `IfElifCondYieldOp::getBranchTargets` passes its carried values to both.
- `hlcf.match_next`'s are the next case's, or the `else`'s after the last. It
  leaves the case `MatchOp::getCaseRegionIndexContaining` names: a nested match's
  cases capture their own, and its `else` region does not.
- `hlcf.continue`'s are the loop body's next arguments, and
  `hlcf.comptime_for_continue`'s that body's.

`hlcf.yield`, `hlcf.break`, `hlcf.comptime_for_break`, and
`hlcf.match_complete` carry the results of the op they end. A `break` or
`continue` names a loop by its label, the nearest enclosing loop carrying it, a
`match` case between them being no loop. A `hlcf.comptime_for_break` or
`_continue` names the nearest enclosing `comptime for`, as `isParentNode`
(`isa<ComptimeForOp>`) does. `hlcf.return` may end any region. The verifier
checks the values along each edge against what they define, as
`ControlFlowVerifier`'s `verifyTypesAlongEdge` does.

`mojito_dialect::export::ordered_regions` lists an op's regions in source order,
and the walks go through them in it.
`crates/mojito-dialect/src/attr_type_replacer.rs` and `attr_type_walker.rs` are
MLIR's `AttrTypeReplacer` and `AttrTypeWalker`: the elaborator substitutes an
instance's bindings through the first, and the verifiers read every type and
parameter site through the second.
`kgen::parameter_replacer` is upstream's `ParameterReplacer`, the walk of the
parts of one type or parameter over Pliron handles, and
`kgen::parameter_evaluator` its `ParameterEvaluator`, which gives each bound
parameter its value there. A generator's binding (`kgen::param::generator`)
and a tabulated list's read (`kgen::param::list`) replace through them, and so
do a call's binding (`instantiation::Instantiation`) and the move of a closure
storage's binders (`mojito_emit::storage_binders`). Every parameter is replaced
at once, an origin among them, so an argument that names the caller's own
parameters is never replaced again. A generator type binds the parameters it
declares wherever its own type names them, so whether one is open
(`kgen::utils::is_parametric`, the check's `AstType::is_symbolic`) is a walk
that hides them, as upstream's `isParameterizedType` is (R3726). A binding moves
its arguments into the generator's scope before it replaces with them, and the
result out of it, as upstream's `IndexDepthAdjuster` does by one and by minus
one, so a slot of a signature around the generator keeps the signature it names
(`kgen::parameter_evaluator::{within_one_signature, outside_one_signature}`,
and `types.rs`'s own). An evaluator asks its
`kgen::parameter_evaluation_context` (upstream's `ParameterEvaluationContext`)
of each part it rebuilt: an inlined call's is the `KgenModule`, which closes an
associated type its bindings made concrete. Only the taken arm of a conditional
parameter is replaced, there and in `kgen::param`.

The emitter builds `and`/`or`, conditional expressions, comparison chains, and
comprehensions as `hlcf.if` and `hlcf.loop`, each region one block (a
conditional expression whose condition the checker found a parameter value,
`CheckedOp::IfExpr::comptime`, is an `hlcf.comptime_if` with results, as
upstream's `IfElseOpNode` emits `hlcf.comptime.if`; one over two places that
outlive it, `Checker::selected_reference`, yields the selected place's address
from its `hlcf.if`, `Emitter::conditional_reference`), and every later pass reads
those region ops: the VM runs them as they stand, and Pliron's
`kgen_to_llvm/lower_control_flow.rs` is the only lowering to blocks, as
upstream's `LowerControlFlow` lowers `hlcf` on its way to LLVM. In
`check-lifetimes` the move scan walks its regions (`check_lifetimes/moves.rs`,
upstream's `UninitializedValueScan`): an `if` joins its arms, a `match` case
starts from its predecessors' `match.next` states, a loop iterates its body
until its continue set stops changing, its break set being the live-out, and a
`break`/`continue` joins its state into the loop it names, after the `finally`
copies the emitter put before it. The interior-origin check is part of that
scan, and the loan check reads the same regions
(`check_lifetimes/region_walk.rs`). Every analysis after the ownership check,
the elaborator, and the VM read the same structured body; `emit_unit`, which
`ProgramEmitter` calls for a program's body and `emit_package_unit` for a
package's, is the one lowering entry point.

### Spans

An op's location is fused with one span per result, each with the variable it
originates in (`mojito_dialect::location`), so an ownership diagnostic points at
the source of the temporary it names. Upstream's op has one location (R3160).

A value's span and type go with it at every stage, as MLIR erases a value's
location and type with the op defining it.

A body's op carries its signature, as upstream's `funcTypeGenerator` does: its
parameter types and conventions, its result (a `ref` one's `!lit.ref`, under the
`refresult` effect `returns_reference` holds), and its raising effect. A pass, the elaborator, and the VM's loader ask
`kgen::module::KgenModule::callee` for a `Callee`, read from the op the module
or the package it links declares the function with. A receiver and a collector,
whose types the signature does not spell per body, are typed by the body's
entry-block arguments, which the generator's verifier compares with what it
signs. A body no declaration declares is the module initializer's: it takes no
parameters, returns `None`, and never raises, and its verifier refuses any
other undeclared body. `inline-parametric` substitutes
an instance's declaration beside its body, as upstream instantiates the
generator, and the elaborator reads an instance's signature from the
declaration it records for it (`Specializer::instance_signature`). A
parameter's slot keeps its declared type through a whole assignment (`bind`),
and a refined `out self` (`out self: W[2]`) types the receiver by its declared
type (`CheckedSignature::receiver`).

## Stage 6: Ownership Analysis

Module:

```rust
crates/mojito-dialect/src/transforms/check_lifetimes.rs
```

Production entry points:

```rust
check_and_elaborate(ctx: &mut Context, module: ModuleOp, declarations: &Declarations) -> Result<Result<(), OwnershipError>>
```

`check_ownership(&[Stmt])` is a compatibility wrapper for unchecked callers; it
rechecks, emits, and drops the module it checked (`check_emitted`). Production compilation
takes the module the check emitted, `kgen.generator` ops keeping their slots, and on each function in turn runs the
move/init and persistent-loan analysis and then drop elaboration
(`pre_elaboration::check_lit_pipeline`, upstream's `buildCheckLITPipeline`, in
`Compiler::compile_importing`), so a program that compiles, and one `own`
accepts, has its destructors inserted. A package body, checked when the library
was built, gets drop elaboration alone (`elaborate_drops`) when it is finished.

The core state is:

```text
Owned
Moved
MaybeMoved
```

Analysis is forward over each generator's structured regions.

Rules:

- defining a variable makes it `Owned`
- moving a variable makes it `Moved`
- using a `Moved` variable is a use-after-move error
- merging `Owned` and `Moved` at a join produces `MaybeMoved`
- using a `MaybeMoved` variable is a conditional-move error
- moving a field marks that field moved; the value's other parts stay usable,
  and the whole value is needed again only after the field is written back,
  which the backward walk checks (`destructors::faults`)
- a whole redefinition of the variable, or the function's exit, while a field
  is moved out is an error (the value cannot be destroyed as a whole)
- a `deinit` parameter's direct fields are independent values: each may be
  moved out and is destroyed at its own last use
- reassigning a moved variable or moved field reinitializes it

This is why control-flow lowering happens before ownership analysis. A move
inside an `if` or loop only has the right meaning once joins and back-edges are
explicit.

A compile-time region follows the same rules. A `comptime if` is decided as an
`if` whose condition is opaque, and a `comptime for` as a loop whose trip
count is unknown: an arm assumes nothing from its condition, the join
intersects the arms, and a value consumed in a loop body without a refill is
consumed on the back edge. Substitution keeps the taken arm with the drops the
analysis placed and never recomputes a last use
([`docs/notes/comptime-region-ownership.md`](notes/comptime-region-ownership.md)).
A `comptime if` in a generic `def` reaches the analysis as that region: the
`hlcf.comptime_if` op joins its arms like an `if`, and the elaborator keeps the
taken arm with the destroys the analysis placed at its entry. A `comptime
for` the template serves reaches it as a loop: the `hlcf.comptime_for` op's body
is iterated to a fixpoint, a compile-time `break` and `continue` are the
loop's exits, and the elaborator's copies carry the destroys the analysis
placed in the body.

### The check of lifetimes and loans on the dialects

The lifetime scan, moves and interior origins in one walk, the check of
loans of places, and drop elaboration run on the dialects,
`dialect::transforms::check_lifetimes` (`crates/mojito-dialect`), upstream's
`LowerLIT/CheckLifetimes.cpp`. It reads the `kgen.generator` module
the emitter built:

- `check_lifetimes/region_walk.rs` is the forward walk (`walk_forward`,
  `ForwardScan`, `ForwardObserver`) over `hlcf.if`, `hlcf.loop`, `hlcf.match`,
  `hlcf.comptime_if`, `hlcf.comptime_for`, and `lit.try`, and the backward walk
  (`walk_backward`, `BackwardScan`, `BackwardRecorder`),
  `DestructorInsertion`'s shape over the same regions. A frame is keyed by the
  region op a terminator's `parent_node` names, and a `lit.try_raise`'s by its
  `matching_try`. The backward walk also hands a scan what drop elaboration's
  liveness reads (`BackwardScan::{terminate, enter, loop_entry, op_defines,
  op_uses, region_args}`: a terminator's own reads, a `lit.try` part's entry, a
  loop body's entry, a region op's defines and uses, a region's arguments) and
  a recorder each block's live-in and live-out (`BackwardRecorder::block`,
  `BlockLiveness`); a `lit.try`'s stub `else`, which stands for none, is not
  walked.
- `check_lifetimes/facts.rs` reads each op once into the places it reads,
  writes, moves, and defines, its place a key path read straight off its
  `lit.ref.struct.ger` and `mojito.ref_project` steps, and each span off the
  value the check reports at. Its slot table (`Slots`) and place reader
  (`Body`, with the address readers `place`, `made`, and `addressed`) serve the
  interior and loan readers too.
- `check_lifetimes/interior.rs` reads a body's interior origins
  (`InteriorFacts`): the generations its `mojito.loans_establish` interior
  paths install, keyed by the marker's register, and each op's reference
  reads and transfers, only for a body installing one.
- `check_lifetimes/moves.rs` is the scan and its checks, and the module-scope
  refill check of `__toplevel__`, at the span of the value it readss. Its
  state, `LifetimeState { moves, interior }`, is upstream's
  `TrackedAndInteriorLiveness`: an op's moves, its redefinition, then its
  interior reads are checked in walk order.
- `check_lifetimes/loans.rs` is the loan check: `LoanFacts` reads each op's
  loan accesses, the generation a `mojito.loans_establish` installs, and the
  slots it uses and defines; `ReferenceLiveness` walks backward and `LoanScan`
  forward, both applying only the ops outside every `lit.try`. A marker is
  keyed by its result's register, so the two copies' states agree. Its fold
  adaptor answers a package callee, which the parametric import holds no
  function op for, by the program's declaration
  (`FoldAdaptor::with_declared_callees`), so an operand passing a `!lit.ref` by
  value is no address.
- `check_lifetimes/register_ends.rs` (`RegisterEnds`) and
  `check_lifetimes/values.rs` (`DropValues`) are what drop elaboration reads
  (`LifetimeCheck::owned_values`): the owned values in register order, the
  operands each op and terminator take ownership of, bound through
  `CalleeSignature::{bind_arguments, takes}`, and the layout of the slots and
  owned values over `mojito_dialect::value_set`. A temporary trace matched the
  emitter's copies line for line over std and the ownership corpus (W3.10a).
- `check_lifetimes/destructors.rs` and `check_lifetimes/destructors/splice.rs`
  are drop elaboration's destructor insertion, upstream's `DestructorInsertion`
  (`LifetimeCheck::insert_destructors`): `DropLiveness` is the backward scan
  over the bits of `DropValues`, reading each op's accesses
  (`register_loans/accesses.rs`'s `OpAccesses`, read once beside the op's
  register-loan step) and `DropFacts`; `Splice` and `BlockReplay` find where
  each value dies, as edits, and `apply` inserts a `mojito.destroy` of a slot
  or of an owned part (its steps built by the import's own
  `import::place_reference`), or a `mojito.drop_reg` of an owned value, none
  naming a destructor. A death after an op goes after the op itself and takes
  its location; one before it goes before its first place step; a death at a
  region's or the function's entry is unlocated, the latter after the entry
  block's `lit.var_decl`s. The same walk is where upstream reports a field moved
  out of a value that a path then needs whole. `LifetimeCheck::check_function`
  runs it for that alone (`destructors::faults`) on a body that moves a part out
  or stores into a part of a part,
  before anything is inserted, with slots laid out along the moved parts too:
  a part moved while it is live below (`FaultKind::LaterUse`), or a value dying
  without one (`FaultKind::Hole`, `ValueSet::hole`). The deaths of such a value
  (`FaultKind::Death`) are listed among them in the walk's order
  (`check_lifetimes/scan_order.rs`), since upstream reports a value once, at the
  first fault it meets. A call that never returns
  keeps the values whole at it (`moves::whole_at_traps`), as upstream's
  `liveValueIdsAfterNoReturnCall` does.
- `check_lifetimes/destructors/stores.rs` is the deaths upstream's
  `DestructorInsertion` places beside the walk, and `insert_destructors` runs
  them before it: the old value of each write the walk does not follow, a
  `mojito.destroy` after a copy of the write's own steps (`Kill::Stored`),
  before the write or before the in-place initializer filling its value
  (`Stores::in_place_initializer`). It reads a replay of moves (`moves.rs`'s
  `observe_move_states` over `MoveFacts` read as `Reading::Replay`) from
  parameters initialized, other slots not, and an `out self` with every field
  uninitialized, and decides by `mojito_dialect::destructor_rules`. The same
  replay tells the walk what reaches the exits (`moves::reached`,
  `destructors::Reached`): the ops an `out self` reaches partly built and the
  values whole at each call that never returns. The module
  initializer gets its store drops alone. A temporary oracle matched the
  emitter's deleted copy byte for byte over std and the ownership corpus with
  every 10th `assets/ok` fixture and every fixture holding a store or receiver
  drop (W3.11). `check_and_elaborate` runs it in production, with copy elision,
  the destructor calls, and the copies and moves after it; the
  `check-lifetimes` goldens run the same pass after the check
  (`tests/dialect_passes/README.md`).
- `check_lifetimes/copy_destroys.rs` is copy elision, upstream's
  `optimizeCopyDestroys` (`LifetimeCheck::optimize_copy_destroys`), over the
  body `insert_destructors` left. It reads a block's ops that stand for ops,
  skipping place steps, `lit.var_decl`s, and the terminator, into a view of
  units, each with every fact the rewrite asks (its operands, the slots it
  reads, defines, and moves, whether it raises, the receiver it consumes, the
  places it retains), all read before the first edit. It then runs the rewrite
  over the view, function for function, and makes the edits last: a copy
  becomes a `lit.load_consume` of its source, a `lit.ref_load` through a fresh
  `mojito.ref_make` reads the place, a forwarded or lent access re-roots at the
  source, whose span a lend makes the load's origin, and a lent slot's whole
  `mojito.destroy`s become the source's. Its rules are
  `destructor_rules::{copy_elidable, is_copy_initializer,
  is_call_result_slot}`. Upstream decides elision at each op inside
  `emitDestructors`, before that op's deaths go in; this runs after the whole
  insertion instead (R3381). The module initializer gets none.
- `check_lifetimes/destructor_calls.rs` is the destructor calls, upstream's
  `DestructorInserter::emitDestructorCall`
  (`LifetimeCheck::emit_destructor_calls`), over the body copy elision left.
  Three walks in op order: each death of a concrete pack aggregate naming no
  destructor becomes its elements' deaths and its slot's end
  (`mojito_dialect::pack_deaths`), and each op a region holds without a
  location, a death at a region's entry, takes its enclosing op's
  (`location::locate_unlocated`); each `mojito.drop_reg` of a memory-only value
  becomes a fresh `$drop_r<N>` slot's definition by the value and that slot's
  `mojito.destroy`, at the death's location; then every death and storage
  destroy names its type's destructor, and each death naming one becomes that
  destructor's `kgen.call` taking its `deinit self`
  (`lifecycle_calls::lower_drop` for a register, `lower_destroy_death` for a
  slot or a part): a register-passable value moved out (`lit.load_consume`), or
  a mutable `mojito.ref_make` of a memory-only one's storage, typed by
  `mojito_dialect::place::consumed_place_handle`. Each value made is named after
  a register numbered from the body's count before copy elision erased any,
  which the caller passes in, with the span of the latest register originating
  in the dying slot. Upstream emits each call inside `emitDestructors`, at its
  death; this runs after the whole insertion (R3382), and passes a
  register-passable value to its destructor by value where upstream stores it to
  a `__dtor_tmp__` var and passes a reference (R3383). The module initializer
  gets the naming and the calls alone.
- `check_lifetimes/constructor_calls.rs` is constructor naming and the lowering
  of copies and moves to their constructors' calls
  (`LifetimeCheck::lower_copies_and_moves`), over the body the destructor calls
  left. Every slot use copying or moving (a `lit.ref_load` or
  `lit.load_consume` carrying its `lit.ref_load`) names its slot type's
  `__copyinit__` or `__moveinit__`, every `mojito.value_copy` and
  `mojito.value_move` its result type's, and a variant's payload and a method
  call's copied result as a splice names them, or none. Then each site naming a
  constructor that takes the one value it copies or moves is decided against
  the body as naming left it, a block's ops standing for ops read in order with
  the reads through a reference and the loads of a place kept until an op that
  may write (`effects::op_effects`, which the slot ops answer by their core
  rows), and lowered last: a slot's copy is a `mojito.ref_make` of the slot and
  the call, its move a forwarding `lit.load_consume` and the call, a value's
  copy passes its register, the reference it was read through, an untracked
  reference to the `!kgen.pointer` it was read from, or a reference to the
  place it was loaded from (fresh steps, a `mojito.ref_make`, or the handle a
  `ref` binding holds), a destructor-less end of that place's slot between
  moving after the call. A spread collector's read stays a use. Upstream emits
  each copy as its `__copyinit__` call where it lowers the copy to `lit`, and
  its copy elision retargets that call to the `__moveinit__`; this keeps copies
  and moves as uses until drop elaboration's end instead (R3384). The module
  initializer gets the lowering alone.

The rules, which the emitter's deleted copies shared, are in `mojito-dialect`
beside the passes: the move lattice (`Own`, `Key`, `Node`, `place_path`,
`place_display`) is `mojito_dialect::move_lattice`, and the loan lattice
(`LoanAccess`, `positional_access`, `receiver_access`, `LoanPlace`, `Loan`,
`Lends`, `LoanGenerationState`, `reborrow_conflict`, `access_conflict`, `loan_conflict`)
is `mojito_dialect::loan_lattice`, and the interior lattice (`InteriorState`,
`InteriorGeneration`, `interior_origin_invalidated_by`,
`first_use_per_reference`) is `mojito_dialect::interior_lattice`, which orders
two paths by `kgen::param::order::compare_paths` and spells one by
`lit::origin::path_display`.

`check_and_elaborate` runs over the emitted module, per function in order: the
lifetime scan, then the check of loans, which reads each callee's declaration
in the module's symbol table (`KgenModule::declaration`), then the destructor
insertion, copy elision, the destructor calls, and the lowering of copies and
moves, as upstream's `CheckLifetimes::processFunction` runs
`UninitializedValueScan` and then `DestructorInsertion` on one function
(R3499). The first violation ends the pass. `elaborate_drops` runs the second
half alone, on a package body checked before.

The insertion is where an abandoned value is found, as upstream's
`emitDestructorCall` finds it (R3593). Once each death is placed, and before
copy elision, the pass asks of each `mojito.destroy`, `mojito.drop_reg`, and
`mojito.pointer_destroy` whether the dying type has a destructor
(`check_lifetimes/abandoned.rs`, `TypeDeclInfo::destructor_for_type`). The
context of the death proves the type's bounds (`lit::assumptions`): the
function's `where` clauses, and the condition of each `comptime if` arm around
it. A death that opens the error region of a call, when the region raises, adds
upstream's note "value was not consumed when an error is thrown". A `for` loop's
step ends the loop from there instead, which its `lit.try` says
(`TryOp::is_loop_step`). The pass asks the deaths in the order upstream's walk
meets them (`check_lifetimes/scan_order.rs`), and reports one. That walk goes
backward, so the later of two is met first, but the arms of an `if` with no
`elif`, and of a `comptime if`, are scanned first to last. A death of a part names the whole
variable. A death in a region that is only `hlcf.unreachable` is not placed.
The old value a store replaces through a `ref` binding, a pointer, or a
reference result is in storage upstream tracks no value of, so its report names
nothing ("value abandoned"), where a parameter's own names the parameter.
At the pin a `comptime assert` narrows the type of a value made after it. No
type narrows here, so the asserts ahead of the op that made the value are read
instead (R3845). A replaced value has the type of the reference at the store, so
there the asserts ahead of the store are read. A library body that abandons a
value fails the package's build.

### Persistent local loans

Local `ref name = place` bindings are checked references, not copied referent
values. The emitter emits one grouped `mojito.loans_establish` for each fresh
binding generation; every `PlaceLoan` retains the executable owner `Place`,
permission, optional canonical `InteriorOrigin`, and whether it is a shared
alias (a `Pointer(to=place)` loan: two shared loans of overlapping storage
coexist, while owner accesses and exclusive loans treat each as an ordinary
borrow), and whether it is a setup loan. A setup loan keeps its owners live for
drop elaboration and carries its interior generation, but excludes no access
and no other loan; the move analysis reads its owners at each read through the
slot (`check_lifetimes/moves.rs`), so a move of an owner before that read makes
it a use of the moved value. A by-value call operand's reference result holds
setup loans in its hidden `$call_ref_r` slot until the call's setup reads it,
since Mojo judges argument exclusivity at the call itself. A `ref` binding's
own slot (a `ref` binding, a destructuring `ref` leaf, and the hidden `match`
subject, element, and sequence references) holds setup loans for its whole
life, since upstream's `ref` binding names an origin rather than borrowing its
owner: the owner may be read, written, or referenced again beside it, and only
an interior invalidation stales it. The lowering facts a borrower built from
the binding copies (`aggregate_loans`, `aliases`) keep the exclusive form, so a
view of a `ref` binding borrows the owner as a view of the owner does.
Statically resolvable aliases use the frozen place, while cross-call aliases
use explicit reference operations. `Place::through` records which reference
authorized an access. The VM erases both loan and interior-generation metadata
after checking.

Upstream has no persistent-loan check: a live reference keeps its origin
alive inside `CheckLifetimes`, which reports a later use through it as a use
of the uninitialized owner, so this check's conflict words differ from the
pin's (R3373), and its markers stand in for the origins upstream reads
(R3374).

Reference variables participate in backward CFG liveness. A loan is active from
its binding through its last use, including joins and loop back-edges. While a
loan that is not a setup loan is active, direct or differently-authorized
overlapping mutation, replacement, move, drop, or mutating call is rejected. Establishing an interior-generation
loan (a `for ref` loop's element loan) beside a whole-place loan of the same
storage, or the reverse, conflicts when either side is mutable; two interior
loans stay generation-tracked rather than exclusive. Projection overlap is
field-sensitive and index-conservative. Drop elaboration combines that
liveness with the
forward reaching `mojito.loans_establish` generation: every possible owner of a live
union/reference value remains alive, but rebinding a reference-bearing aggregate
retires only its old generation instead of permanently retaining every owner
ever stored in that variable slot.

Reference handles can temporarily leave a variable slot while one expression is
evaluated. Drop elaboration therefore propagates owner provenance through the
SSA registers of that expression (`mojito.ref_make` through `lit.ref_load` and the consuming
call/operator). The owner dies after the final consuming op, while a
`lit.ref_store` is an explicit handoff to a newly established variable
generation. This preserves ASAP destruction without dropping storage between
creation and use of a transient handle.

Cross-call aliases lower to explicit `mojito.ref_make`, `lit.ref_load`, and `lit.ref_store`
operations. Runtime handles contain a monotonic frame identity, variable slot,
and captured field/index projection. Returning a reference forwards the
caller's handle, so a union return preserves whichever argument was selected
dynamically. An ordinary value context requires a `Copyable` referent and
follows `lit.ref_load` with typed `mojito.value_copy`, invoking the referent's copy
lifecycle instead of aliasing pointer-backed storage. An explicit `ref` binding
retains the handle, omits that copy, and therefore remains legal for a linear
referent. The checker uses the same explicit `mojito.value_copy` boundary for a
projected place in a consuming context such as a new binding, assignment, or
return. This fact is recorded while conditional `Copyable` constraints are in
scope; plain `lit.ref_load` remains handle-preserving for borrowed method
receivers, formatting, and iteration. The checker marks only actual arguments
selected for `mut`/`ref` parameters as caller-place dependencies; the emitter
retains those places through the call while an ordinary copied place argument
remains eligible for ASAP destruction after its value is evaluated.

A bare `ref` parameter or receiver has parametric mutability. Its checked body
may read and return/reborrow it, and the call substitutes the actual caller
capability into a reference result, but the body cannot assume write access.
Writing requires an explicit `ref[origin]` whose `Origin` is mutable (or the
ordinary `mut` convention). Call solving rejects any attempt to pass an
immutable reference to that mutable contract, so capability cannot be
escalated. That parametric mutability is upstream's implicit raw pair
``x_is_mut: __mlir_type.`!kgen.scalar<bool>` `` and ``x_is_origin:
__mlir_type[`!lit.origin<`, x_is_mut, `>`]``, and Mojito declares it as
upstream's `addImplicitTypeParams` does: `auto_parameterize`
(`mojito-comptime`) gives every `ref` argument whose clause names no origin
(`ref x`, `ref[_] x`, `ref[AddressSpace.generic] x`, `ref self`) the infer-only
binders `$x_is_mut` and `$x_is_origin` (`ast::ref_binder_names`) at those
types, after the declaration's own infer-only binders in argument order, and
rewrites its clause to name `$x_is_origin`, so the check sees a declared
`ref[o]` and a diagnostic names the binder as the pin does (`x_is_mut`,
`ast::ref_binder_display`). The raw `x_is_mut` decides an origin's mutability
as the `Bool` its storage creates, `Bool(mlir_value=x_is_mut)`
(`boolean::mutability_read`), which `boolean::read_binder` reads back as the
binder and the pin prints as `x_is_mut` (`Origin[mut=x_is_mut]`). A call records
the binder's argument at its declared type, the storage of the mutability it
solved (`Checker::origin_mutability_slot`, `call_mutability_slot`), a
substitution converts a `Bool` bound to it and a storage read in a `Bool` slot
(`conversion::bool_at` in `bound_value`), and the elaborator keys an instance
by the storage (`mono::unify::declared_argument`, `bound_argument`). Only the
implicit binder is read as storage (`ast::is_ref_mutability_binder`):
`OriginMutSlot::Expr` names a binder without its type, so a raw binder declared
in source as an origin's mutability is rejected (`docs/non-goals.md`). A
function type's `def(ref x: T)` declares no such pair: `x` is typed over an
implicit origin of the signature, at a mutability each call decides
(`ImplicitOrigins::with_bare_references`). The overload rank
leaves the pair out: a fixed-arity candidate's `ref` argument ranks through
`ArgumentBinding`'s `ref` term instead (`REF_RANK`), below a copy and above the
signature length. A positional collector's `VariadicList` or `VariadicPack` is
over an origin its function declares: auto-parameterization adds
`$args.origin: Origin[mut=m]`, infer-only (`ast::collector_origin_name`), where
upstream's `addImplicitTypeParams` adds `args.origin`, so `args[i]` names it. A
ref-return clause names it as `args.origin` or `type_of(args).origin`
(`Checker::lower_ref_clause`, `pack_collector`). `Checker::bind_pack_origin`
binds the callee's to the collected arguments' places, or to a forwarded pack's
own origin, before substituting actuals, and the emitted call takes the origin
of the collector it passes (`variadic_list::bind_collector_origin`). A closure's storage struct declares each origin its fields,
its signature, or its body names. A reference reached through a `ref` parameter
(`self.n`, `self.entries[i]`, `pick(x)`, `self._unsafe_unchecked_value()`)
carries its clause binder's `mut=` binder, not `immutable` (`reference_actual`,
and a call result of unsolved or parametric mutability whose contributing arguments all carry
one binder). A `ref[o]` over the callee's own `o: Origin[mut=m]`, the implicit
pair included, binds in the call's one solve instead: `reference_solve_pair`
reads the argument as the `!lit.ref` it lends (`solving_reference_actual`: a
temporary lends its materialized slot immutably, whatever the clause), so `o`
binds to its place and `m` to its capability, which the recorded arguments
carry, and the body's handle carries `o`'s `mut=` binder `m` as its
`OriginMutSlot::Expr` (`register_reference_binder`). A write through it is
refused as through any function-own binder (`require_writable_reference`), and
`automatic-inline`'s splice binds it to the call's mutability (R1339). Both are
spelled the same way: the `mojito.ref_make` that the emitter
(`place_handle_ty`) forms for an operand rooted at the function's own `ref`
parameter carries the mutability its handle has: the mutability of the
argument's declared `!lit.ref<T, o>` type, as upstream types a `ref` argument. The check
lowers each `ref` clause to that type (`Checker::reference_types`, recorded as
`DeclarationEffect::ref_arguments`, the receiver's first): its origin is the
binder or origin the clause names (a bare `ref`'s implicit `x_is_origin`, a
struct binder as `MethodSig::owner_origin_binder` reads it), and its mutability the
clause's, that binder's `mut=` binder where it has one. The declaration holds
it as the argument's type (`FunctionTypes::parameters`, a receiver's as
`FunctionTypes::receiver`), every reader of the value type taking the reference's referent
(`call_contract::value_types`). A `mut` argument, and a `read` one of a type
not proven register-passable, a receiver included, is typed
`!lit.ref<T, *[0,k]>` over an implicit origin of the signature
(`ImplicitOriginRefAttr`), as upstream's `makeImplicitRefTypeForArg` types it,
and so is a memory-only `var` or `deinit` one, over a mutable origin.
`Checker::implicit_origins` numbers them in the signature's order, a collector
counted and a `ref` argument not. So whether a `mut` or `read` argument passes
by address is read off its declared type (`call_bindings::by_address`), and the
declarations' verifier refuses a `mut` or memory-only argument typed by its
value. A caller still passes a consumed one's value until
`lower-arg-conventions` (R3334).

A function type is typed as a declaration is, one `!kgen.func` in the check and
in a `kgen.func`: its values hold each `!lit.ref`, its results upstream's
`refresult`, and its origins the `numImplicitOriginDecls`. The
expression's (`function_signature_type`), a `def`'s, and a method value's
(`method_contract`) all come from `Checker::reference_types`. A reader of the
values goes through `CalleeType::parameters` or
`call_contract::{value_types, reference_contracts}`. Two function types compare
their value types, then their `ref` arguments' and results' `!lit.ref`s with
each implicit origin named by the argument typed over it, since how many
precede it differs with what else each takes by address
(`ast_type::conversions::same_contracts`). A `ref` argument or result
typed by its value does not import, and the declarations' verifier refuses an
implicit origin past the count its signature states.

A method's signature in the check holds the same types: `MethodSig::arguments`
and `result` are the declared types, `receiver_ref` its receiver's `!lit.ref`,
and nothing restates a `ref` clause beside them. `Checker::with_reference_types`
types it when it is built, and again for an inherited default at its conformer
(`redeclared_at`), where which arguments pass by address may differ. A package's
method residue holds no contract: an importer's signature takes these types
from the method's lowered declaration (`MethodResidue::sig`). A rewrite of the
values' types (`MethodSig::with_types`) keeps each reference's origin, which
`with_references` rewrites.

A call puts its operands' origins in those types, as upstream's
`substituteImplicitOriginsIntoValues` does. `CallReferences`
(`origins/references.rs`) holds the `!lit.ref` of each `ref` argument and of the
`ref` result, with every origin the callee declares named as an implicit one: an
origin parameter the call deduces is one more implicit origin of each `ref`
argument typed over it, and one a bracket bound is an implicit origin already
holding its operand. So nothing in a type the solve reads
shares a number with one of the caller's own parameters. It says which argument
each implicit origin is the own one of (`CalleeArgument`), since the types leave
a register-passable one's unnamed. `Checker::solve_call_origins`
(`origins/solve.rs`) takes each operand's origin, as mutable as its type, substitutes them
into every argument's type (`substitute_implicit`, `lit/origin.rs`), and requires each
operand to convert to the result, the mutability judged before the origin.
`Checker::call_reference_result` substitutes them into the result's type, a union
as mutable as the `and` of its members' operands. All of it is over the dialects'
own `!lit.ref` types and origin attributes, as are a place's and an argument's
reference (`Checker::{place_origin, argument_reference_actual}`) and what a
construction binds (`ConstructorOriginBindings`), what a value was built from
(`Checker::aggregate_origins`), what a loop, a clause, or a capture names, and
the checked facts themselves (`RefType`, `PayloadCapture`). A function value's
call solves the same way over its `!kgen.func`.

A clause naming
another argument that is no `ref` itself (`mut a: T, ref [a] b: U`) names that
argument's implicit origin, which no operand is lent at, so an operand converts
to it only from an untracked or any origin, and the body returns such a
reference at the origin its clause names (`CallReferences::body_result`, which a
body's return check, `ReturnRefContract`, compares the returned place with). A `ref`
result over an argument the call consumes is a use of an uninitialized value.

A `ref` clause is lowered once, to the origin it names, as upstream's
`processRefOriginSpecifier` does (`Checker::reference_types` and
`Checker::lower_ref_clause`, `origins/clause.rs`). Each argument is declared in
the clause's scope (`ClauseScope`) once it is typed, at the origin its type is
over, so a clause names only the arguments before it, and the result's any of
them. An interior tag or element index holds the parameter it names, which a
call, a function value's bracket, and a receiver's struct arguments bind by
substitution (`origins::bind_origin_operands`).

A `ref` result is typed the same way, as upstream's `typeCheckResult` types it:
`!lit.ref<T, o>` over the origin its clause names
(`DeclarationEffect::ref_result`, `FunctionTypes::result`), a field of an
argument that argument's origin projected, and a union as mutable as the `and`
of its members (`origin::union_mutability`, upstream's `OriginUnionAttr::get`).
Upstream's `refresult` effect, `returns_reference`, stays beside the type, since
a function may also return a `!lit.ref` by value, and the declarations' verifier
refuses one set over any other result type. A reader of the value returned goes
through `CalleeResults`.

`inline-parametric` and `always-inline` bind it to the argument's mutability
where the body is spliced (`argument_mutabilities`), as the check's solve binds
`o`'s `mut=` binder to the lent capability, under an immutable receiver too: a
place reached through a reference lends that reference's, and one in a read
parameter's slot lends immutably (`slot_capability`).

### Loans across a call

A loan is read off a type, as at the pin. What a callee's body stores is not
part of its signature and tells its caller nothing: checking a body writes no
fact that its caller's check reads, so each body is checked once, in any order.

- **A store into an argument.** `bag.push(p)` over a `Bag[Pointer[List[Int],
  ImmOrigin(origin_of(xs))]]` lends `xs` to `bag` because the type of `bag`
  names `xs`, whatever `push` does. A destination whose type names no origin
  (`List[Int]`, or `List[T]` inside a generic body) holds no loan after the
  call, so `result.append(value^)` leaves `result` free of the moved `value`
  (`assets/ok/moved_parameter_into_local_list.mojo`).
- **A store that outlives its source.** The types refuse it. A field or a `mut`
  argument that could hold a loan of a local has a type that names that local's
  origin, and no type outside the frame can.
- **A call through a function value.** The value's type gives the stored
  argument and the destination one origin
  (`assets/ok/function_value_store_borrows_by_type.mojo`).
- **A generic body.** It names no loan of a parameter type. An instance's types
  name the places, so a template serves a loan-carrying argument with no clone.
- **A `for` loop.** The iterator the loop makes lends the interiors its type
  names (`Emitter::get_iter`, `origin_loans::view_type_interior_loans`), so
  growing `xs` inside `for x in Span(xs)` makes the iterator stale. The error is
  at the iterable, as at the pin (`Emitter::next_element`). A
  reference the loop binds holds the iterator's interiors at its own mutability
  (`Emitter::bind_iteration`).
- **What a type names and Mojito does not lend.** An origin of a call's result
  that no argument lent (`docs/roadmap.md` R2461), and an interior named by the
  type of an element read out of a list (R93).

A closure value flowing into storage also loans its reference captures' owners
(`imm` immutably, `mut`/`ref` mutably), since the stored environment keeps their
frame slots, while direct nested calls keep the loan-free declaration-to-call
capture model. A method-call spelling of a callable field
(`holder.callback(1)`) is the `Invoke` of the field's read, which the seal
allocates (`Seal::respelled`), and the emitter calls through the field's place
(`Emitter::invocation`). `def(...)`-typed fields and elements are rejected at
declaration, as in Mojo, so no program reaches it from a field today.

### Nominal String and the literal bridges

The self-hosted `String` (stdlib/std/string.mojo) is an ordinary struct — a
UTF-8 byte buffer over `Pointer[Byte, MutUntrackedOrigin]` with its byte length and capacity —
and its literal constructors are ordinary Mojo bodies. The one intrinsic is
upstream's pair of `StringLiteral` byte primitives, `byte_length()` and
`ptr() -> Pointer[Byte, ImmStaticOrigin]` (`pop.string.size` /
`pop.string.address`): the VM addresses a never-freed allocation interned
per literal text, the native backend the interned `mjstr_<n>` constant or a
runtime descriptor's bytes. `String(literal)` allocates and `memcpy`s from
`ptr()`; `StringSpan(literal)` (upstream's `StaticString` initializer) views
`ptr()` through `unsafe_mut_cast[True]()` and `unsafe_origin_cast`. Writing
goes the other way through upstream's `Writer.write_string(mut self, string:
StringSlice)`: `String.write_to` hands the writer `StringSpan(self)` and
`StringSpan.write_to` hands itself. The native print path reads the view's
bytes; a user writer's `write(...)` gets
each formatted argument as a view over a buffer freed after the call.
Everything else (comparison, concatenation, membership, hashing, decoding,
slicing, and the result APIs, which live on the view with `String`
forwarding through `StringSpan(self)`) is pure library code.

The `StringLiteral`-vs-`String` split is realized at the type level. A string
literal `"ab"` is upstream's `StringLiteral["ab"]`, the application of the
struct `std/builtin/string_literal.mojo` declares, held as that struct's
`StructType` as `SIMD`'s is (`lit::application::application` folds a closed slot
to its text, and `domain::literal_slot` reads it), and the elaborator keeps it
under its template name. Like upstream's, it holds nothing at run time: the
native layout is zero-sized, so the VM holds it as no bytes, and every reader (a
builtin's argument, an operator operand, a compile-time crossing, Pliron's
constant lowering in `kgen_to_llvm/constants.rs`) takes the text from the
register's closed type. The ops' verifiers hold a literal to its own type, so
two texts are two types. Its copy, operators, and register passability are the
declared struct's, and `domain::declared_struct` answers its application as any
struct's, so
a builtin body's `return {}` at `StringLiteral[#pop.string_concat<…>]` folds as
that type's `__init__()` and closes to the concatenated text. The elaborator
still keeps a literal's type under its template name, so a literal receiver
carries its per-text instance in its slots, as a `SIMD`'s does (R2065);
`TypeDeclInfo::field_types` (R1971) still leaves it out. `StringLiteral[v]()`
and its copy run the declared `__init__` and copy. There is no value-less
string literal type: a literal's members are the struct's, never a compiler
rule, a compile-time string's meta is the literal type of its text, and a bare
run-time `s: StringLiteral` argument auto-parameterizes as `StringLiteral[_]`
like any parametric struct, a `[text: String]` value parameter is a `String`,
and a reflected name a `StaticString`. A source `String` annotation is not a
builtin type keyword: it parses as an ordinary name, the prelude rewrite
qualifies it, and ordinary struct lookup resolves the nominal struct — no
dedicated checker path. A literal converts wherever the nominal String is
expected through the ordinary implicit-conversion engine (the `@implicit`
literal constructor), including operator operands (mixed literal/nominal
comparisons and concatenation normalize onto the struct's dunders),
tuple-display and fieldwise-construction elements, and specialized-pack
constructor arguments. The builtin string producer `input()` returns the
nominal String itself, as upstream's function does: it types the call's register
as the struct, so drop elaboration destroys the buffer it owns, and its library
body builds the struct from the bytes it `read`s. `Error(msg)`/`raise` and the
Writer `write_string` contract accept either spelling; the VM's report of an
uncaught error reads its nominal message back (`VmBackend::string_text`).
Overload symbols spell the two types distinctly (`String` and `StringLiteral`),
so `def f(x: StringLiteral)` beside `def f(x: String)` is a legal overload set
and a literal argument selects the exact `StringLiteral` member (exact matches
rank above conversions), as upstream. In unlinked seam programs (no prelude) a
bare `String` annotation or construction fails explicitly as an unknown name.

Keyword subscripts are the general feature the String's explicit index forms
ride on: a named bracket argument over a lowercase (value) base parses as a
subscript with `SubscriptArg::Keyword`, selected against keyword-only
`__getitem__` parameters through ordinary structural call binding and passed at
the parameter it names; a named bracket over a capitalized type name stays
compile-time parameter application. Keyword-only parameter names are part of
callable identity — `same_method_shape` compares them at declaration and
`SignatureKey` appends a `$kw$...` suffix (only when keyword-only names exist)
in both symbol producers, the checker's call-target mangling and the emitter's
declaration-side mangling. So is which explicit compile-time parameter is a
pack: a `$ctv<i>` suffix per pack, compared by `same_method_shape`, separates
`shuffle[*mask: SIMDLength](self, other: Self)` from `shuffle[mask:
IndexList[…]](self, other: Self)`.

### Collection-owned interior origins

An origin path may contain `Interior("tag")`, distinct from an unknown runtime
index. It names storage owned behind a container, such as
`values["element"]`, `mapping["value"]`, or a Variant payload. Each
`mojito.loans_establish` marker is a fresh generation and may retain several possible
origins for a union-valued return. Multiple overlapping interior references may
coexist, ordinary owner reads remain legal, and a direct List element write
updates the storage those references designate.

The checker, rather than the emitter, records every operation that may redefine
an interior, as the node's write effects (`EffectFacts::invalidations`, as an
MLIR op reports what it writes through its memory effects). What an
expression's own evaluation ends is a fact of its node, and what its consumer's
write to its place ends (a store's, a `mut` argument's, an in-place operator's)
is the consumer's (`ValueUse::written`). The checker records the interior
region a reference points into on the callee that returns it
(`CheckedCallee::interior_reference`) or on a variant projection
(`VariantOp::Project::interior`). A `ref` declaration takes the interior its own
type's origin names, which a field of an element (`ref f = xs[0].name`) reaches
only through the element. Lowering preserves those facts as a
`mojito.interiors_invalidate`: right after the op of the call that makes the
access, where upstream's `CheckLifetimes` invalidates once a call's operands are
used and before its results are defined, and before a store or read that is no
call. A call accesses the place each argument is, and every origin an argument's
type names. The latter come from the exclusivity check's effective accesses
(`Checker::record_carried_invalidations`), so what the callee declares it does
not access or mutate invalidates nothing. The facts serve
the ownership analysis and drop elaboration only; `lower-lit` erases them after
drop elaboration (§Pre-Elaboration Pipeline). Whole-owner replacement
(including writes through references, reference-valued aggregate fields, and
origin-bearing pointers), replacement of an interior that owns deeper
interiors, structural List mutation, mutable/ref calls, Dict replacement, and
Variant tag replacement invalidate matching old generations; a Dict lookup,
like a List element read, does not, as the pin keeps an earlier value reference
valid across a second lookup. `except` preserves the generation used to mutate
through an interior reference while still invalidating any nested interiors
below it. Ordinary mutation leaves the exact base generation valid;
`include_base_generation` would instead invalidate that exact named region too,
and no checked fact sets it today.

A separate forward may-analysis carries generation sets through CFG joins and
loop back-edges. An invalidation on any incoming path makes a later use of that
generation an error; the diagnostic identifies the canonical origin and points
both to the stale use and the invalidating operation. Prefix matching is
field-sensitive, so mutating `pair.left` cannot invalidate
`pair.right["element"]`. Structured `try` regions carry distinct normal,
raising, and return/escape channels: handlers join only the raises naming their
`try`, and only normal fallthrough reaches the op after the region. This
generation analysis is deliberately separate from ordinary shared/exclusive
loans: interior invalidation governs storage identity, while ordinary loans
continue to govern direct place access.

Origin-parametric aggregate fields store those same handles rather than reading
and copying their referents. A normal field access reads through the handle;
assignment writes through it. The emitter transfers the originating loan to the
aggregate binding. Reaching-generation-aware drop liveness keeps the current
owner alive through aggregate handle use, releases the old owner when the
aggregate is rebound, and retains the replacement generation independently. A
stored `MutUnsafeAnyOrigin` reference is rejected because it would hide an
untracked mutable capability behind an otherwise safe value.

`Pointer(to=value)` rides the same machinery. It is the declared `__init__(out
self, *, ref[Self.origin, Self.address_space] to: Self.T)`, so the checker
infers the origin, its `mut`, and the address space through the ordinary `ref`
argument, as for any struct: a place lends its own origin, a pointer
dereference the pointer's capability, and an rvalue the hidden slot it
materializes into. The checked pointer type retains that provenance through the
emitter while the VM value stays an origin-free address; the body's
`__get_mvalue_as_litref(to)` is the `mojito.ref_make`
(`AddressOp::MvalueAsLitRef`). The binding's `mojito.loans_establish` loans the
bound place exactly (`aggregate_borrows`), and a pointer constructed as a call
argument keeps that place live through the call by register-loan provenance
(`check_lifetimes/register_loans.rs`). A pointer's loans are its origin, which
only keeps owners alive; every dereference reads and writes through the runtime
address, as upstream's `Pointer.__getitem__` dereferences its address, never
its origin. Aggregates that store place-origin pointers carry the owner loan
exactly like reference-valued aggregates. Because an origin-bearing pointer
designates one checked value rather than an allocation, the checker rejects
non-zero offsets, pointer arithmetic and comparison, `free()`, writes through
immutable or unresolved symbolic provenance (a store below a subscript by the
getter's `ref[Self.origin]` result alone, `require_writable_reference`, which
rejects an `Origin[mut=m]` binder in the generic body, the enclosing struct's
or the function's own, as upstream does; a dereference's `!lit.ref` by
`pointer_write_capability`: a pointer field's `Origin[mut=m]` binder resolves
through the holder's construction-time origins — for a call result, the origins
its callee's view-return contract (`ViewReturnOrigin`, resolved into
`call_result_origins` at the call; a free call's associated result (`->
C.IteratorType[origin_of(items)]`) binds its member arguments from the same
contract before the member resolves, so the member's own `mut=` follows the
bound origin) bound with the callee's own capability — and the dereference
place carries that capability rather than the holder binding's), and returns
that would escape the origin (`returned pointer escapes storage outside its
declared origin`). A method may, however, return the *dereference* of an
origin-bearing pointer field whose origin is a struct/callable parameter (`def
get(self) -> ref[o] Int: return self.p[0]`): the returned `ref[o]` stays within
that parameter, so the returned reference is the address of the field's single
pointee at offset 0, on the VM as natively — an immutable origin reads, a
mutable origin writes through the caller's storage. A returned dereference of a
pointer with a tracked place origin names that origin, as upstream's
`Pointer.__getitem__(self) -> ref[Self.origin]` does
(`returned_pointer_dereference_origin`, `origin_of(self)` read at the
receiver's place), and a field of a reference-returning call's result is a
place within the call's recorded result origin (`origin_place` reads its
`NodeFacts::reference_result`). A `Pointer(...)` construction or a call whose
pointer result has a tracked origin (a declared cast) is the holder of a
dereference place through an `ImplicitOp::MaterializeTemporary` slot, which
carries the call's loans. A read of the bound pointer variable itself — a copy
into another local, an annotated binding, or a call argument — is a plain
`lit.ref_load` value read of the stored handle, which both backends interpret
as the pointee's address.

### Loops

Loops matter because a move in one iteration can affect the next iteration.

For example:

```mojo
var x = Box(1)
for i in range(3):
    var y = x^
```

The back-edge makes the moved state flow to the next iteration. The analysis can
therefore reject the second iteration's attempted move.

Borrowed iteration, and consuming iteration for a type with `__iter__(var
self)`, first call the checker-selected nominal `__iter__` once, as upstream's
`emitForStmt` does; the checker rejects an `__iter__` whose result is not itself
an iterator, as the pin does, so the loop names at most one. Every borrowed
source is retained in its own slot — statement loops and comprehension clauses
share the rule — and `__iter__` writes the normalized iterator into a distinct
iterator-object slot, so the source stays live in its own slot through the loop
rather than being overwritten during normalization. Whether the loop keeps that
source alive is the checked `IterationProtocol::source_retained` fact: the
normalized iterator may refer to its source only when its declaration binds an
`Origin`/`OriginSet` parameter, holds a reference or pointer field, or its
`__next__` returns a reference. When it cannot, nothing extends the source's
lifetime and ASAP destruction runs its `__deinit__` right after the `__iter__`
call, as upstream does. Otherwise a borrowed **temporary** — the only owner of
its storage — is held in a slot (`Emitter::iteration_source`) and kept live by a
`lit.ownership_use` liveness anchor at the loop exit, then destroyed exactly
once after the loop. A borrowed **named** source is instead
`mojito.ref_make`-bound (a genuine reference, no copy) and its dependency is
recorded as a loan — a whole-place shared loan, or an interior `element`
generation for a concrete collection place — re-established on the long-lived
iterator-object slot: the loan keeps the source live through the loop (no
`lit.ownership_use` needed) and rejects conflicting mutation of the source
during iteration; the reference slot is read only by the `__iter__` call and
dropped afterward as a no-op. Owned iteration's `__iter__(var self)` consumes
the source into the iterator. The checker selects it for a `^` transfer of a
type declaring it (a transfer of any other type iterates through its borrowed
`__iter__`, as the pin's does), and for a temporary (no place expression) of a
struct declaring it whenever its owned protocol applies, as the pin's `__iter__`
call on an rvalue selects the consuming overload, else for a temporary whose
borrowed `__iter__` does not apply (`loop_site_protocol`). A temporary borrowed
instead lends immutably. Bundled borrowed paths cover List, Set, Dict, and
Range; the bundled owned path is currently List-specific. For a current
typed-raising iterator, the loop calls `__next__(mut self)` as a raising
`mojito.call_method` on the iterator slot, which writes the mutated iterator
back, inside a `try` whose handler leaves the loop once it raises
`StopIteration`; a generic `Iterable` bound takes the same path through the
`Iterator.__next__` requirement, and a named source of a parameter type is
borrowed in place as a nominal one is, not copied into the loop. Bundled
Range/list/set/dict iterators and concrete user iterators use that nominal path,
and no loop takes any other: the checker's protocol always names an `__iter__`
and a `__next__`, and a checker without the linked library rejects iterating a
collection.

Borrowed concrete List, Set, and Dict place iteration retains an `element`
interior-origin loan for the live iterator. For List, nonstructural replacement
remains visible, while a structural mutation invalidates that generation and a
subsequent iterator use is rejected. Concrete List `for ref` similarly creates
write-through indexed element references. A user-defined reference-yielding
iterator can now satisfy an abstract value `__next__` contract for a `Copyable`
element and execute through the checked copy adapter. Generic code still cannot
derive a borrowed source loan, yielded-reference origin, or abstract `for ref`
binding from the associated iterator contract until the bundled protocol and
loop source/binding modes are migrated.

Consuming `for var item in collection^` moves the source once into the iterator
slot. Each `Next` transfers one element, so the current loop binding and the
residual iterator state have disjoint ownership. Normal exhaustion leaves no
residual elements; return, raise, and `break` paths run the ordinary edge
cleanup, and the exit edge drops the iterator slot. Protocol-driven owned
iteration carries current Mojo's element bounds: the yielded element must be
`Movable & Deinitable`, enforced both by the bundled `__iter__(var self)`
where clauses (an unavailable declaration rejects with the bound named) and
by a checker gate over user-declared owned iterators, so the implicitly
dropped iterator always has its residual-destroying `__deinit__` available.

Variadic packs are not library iterators, and linear whole-pack forwarding
remains supported under guaranteed exhaustion. For that channel the checker
still rejects every abandoning path when the element type is not
`Deinitable`: the syntactic body walk (break/return/raise), an observation
frame that flags any raising call whose `try` handler sits outside the loop
(callable bodies push barrier frames so nested `def`s never mark an enclosing
loop; the frame records the `handled_raise_depth` at loop entry, so a `try`
inside the body contains its error), and — in comprehensions — filter clauses
over a linear binder, since a skipped element would be abandoned. Each
diagnostic names the element's `@explicit_destroy` obligation.

### Partial Move Tree

The analysis tracks places at field granularity. This is stricter and more useful
than only tracking whole variables.

It can distinguish:

```mojo
var a = p.left^
print(p.right)   # ok
print(p.left)    # error
```

Dynamic indexed moves are more conservative because arbitrary indices can alias.
Compiler-private heterogeneous Tuple storage is the narrow exception: a
compile-time element index lowers to `Proj::ConstIndex`, so the move tree can
distinguish element 0 from element 1. This lets `Tuple(*args^)` and
`consume_elements` relocate linear pack elements exactly once while public
runtime-varying indexed transfers remain rejected.

`try` regions are walked with three channels per region (normal fall-off,
raises out of the function, `return`/escape exits), the interior-origin
analysis's shape: the `except` arm starts from the join of the states at every
raise naming its `try`, a raising call's in its error region, after the call's
effects and its tail, a named destructor's `lit.ownership_mark_destroyed` among
them, since the receiver is consumed at the call, and `else` from the body's
completion. The states after the `try` are the join of the handler's and
`else`/body's completions, so a value consumed before a raising call is
uninitialized in the handler and after the `try`, while one consumed after the
body's last raise point is initialized in the handler. Definite and
path-dependent transfers report upstream's `use of uninitialized value 'x'`.

## Stage 7: Liveness And ASAP Destruction

Same module:

```rust
crates/mojito-dialect/src/transforms/check_lifetimes.rs
```

Entry point:

```rust
check_and_elaborate(ctx: &mut Context, module: ModuleOp, declarations: &Declarations) -> Result<Result<(), OwnershipError>>
elaborate_drops(ctx: &mut Context, module: ModuleOp, declarations: &Declarations) -> Result<()>
```

ASAP destruction is a rewrite of the emitted `kgen.generator` ops, the second
half of `check-lifetimes` over a program's module, and `elaborate_drops` alone
over a package body as its finish begins. A slot's or a
place's destruction is a `mojito.destroy`, and a value's a `mojito.drop_reg`. The analysis computes where owned variables stop being live
and conservatively splices explicit:

```text
mojito.destroy (slot) [mojito_destructor: "S.__deinit__"]
```

after each variable's last use. Its destructor naming
(`check_lifetimes/destructor_calls.rs`) sets each `mojito.destroy`'s destructor
to the `__deinit__` the dropped value's struct records in its member table
(`TypeDeclInfo::struct_member`), as upstream's destructor insertion leaves a call
naming the `__del__` at each death, so a symbol walk, the elaborator, and
`eliminate-dead-symbols` follow the destructor as they follow a call's callee,
and neither backend looks it up from the type. Every struct whose destruction
may run code has one: a struct declaring no `__deinit__` over droppable fields
gets a synthesized `S.__deinit__(deinit self)` with an empty body, marked
`nodebug` and `synthesized` (`emit_unit` for `LoweringUnit::Destructor`), as
upstream synthesizes a `__del__` for every struct that declares none; drop
liveness, which lays out a `deinit` parameter per field, then destroys each
field at entry by its own named `mojito.destroy`, so a drop of the struct names
the destructor and reaches its fields' through its body, and the
pre-elaboration inliner inlines it at the drop. A drop of a type whose
destruction runs no code, or of a symbolic type, names none; the elaborator
names the instance's (`Instantiation::lower_lifecycle`, over
`Specializer::lifecycle_member`), and the verifier reports a drop that names
another symbol than its struct's `__deinit__`, or none where the struct has
one. Neither backend traces a synthesized destructor's drop or consume. Every
named drop is then the call upstream leaves
(`LifetimeCheck::emit_destructor_calls`, and again by the elaborator once
`lower_lifecycle` has named an instance's): drop elaboration decides each drop
where it places it, since a value live at a point is initialized there, the
move scan rejecting every use of one only some paths initialize, so the drop
destroys unconditionally, as upstream's `DestructorInsertion` destroys. A
`mojito.destroy` becomes a forwarding `lit.ref_load` of the slot, which ends it
and hands its storage to the callee as Mojo's owned-argument convention does,
and a `mojito.call_method` of the destructor on it as the `deinit self`
receiver, the shape an explicit `x^.finish()` lowers to, which both backends
run as any such call. A `mojito.destroy` is the call too, on the place's
storage, as upstream calls `__del__` on a field's address: a `lit.ref_load` of
the place and the `mojito.call_method` with the place as its receiver's place,
whose `deinit` receiver consumes the place, as upstream's call consumes a
`deinit` operand (`memConsume`), the shape `x.f^.finish()` lowers to. This
covers a synthesized or written destructor's field ends, a `deinit self`'s
remaining fields, a store's overwritten field, through a `mut self` too, and a
whole value a store through a reference replaces. A destructor available only
under a `where` clause is called too, as upstream's destructor insertion calls
`__del__` whatever its clause: the elaborator checks the clause where it
instantiates the callee, and the call reads the dying value's arguments at the
destructor's kept parameters for `remove-unused-params`, as the drop did
(`transforms::unused_parameters`). So after drop elaboration no drop names its
destructor; the verifier refuses a named `mojito.drop_reg`,
`mojito.value_copy`, `mojito.value_move`, or `mojito.pointer_destroy` in a
lowered body (`verify_called_member`), and `lower-lit` calls a named drop a
body read from text still holds before its memory lowering. A drop still naming
no destructor once the elaborator has named an instance's is the drop of a
value whose type has no `__deinit__` of its own, and the elaborator writes it
as its parts' destructor calls (`mojito_dialect::storage_parts::destruction`,
over the `DropParts` the elaborator answers from its laid-out instances), as
upstream's synthesized `__del__` and `_DefaultVariantStorage.__deinit__` are: a
struct's fields, tuple or pack storage's elements, and `Variant` storage's
active payload, under a `kgen.variant_is` test of each alternative whose
destroy runs code, through the payload's own address. A struct instance whose
`IsTriviallyDeinitable` row holds calls nothing, as upstream calls no
destructor whose `__unsafe_is_trivially_deinitable` witness holds, and a
destroy no part of which names a destructor is erased. The elaborator writes
each destroy the consume lowering leaves in place (`DestroyLowering::Stays`)
this way (`mojito_dialect::transforms::storage_parts::destroy_storage`), so
concrete ops hold no `drop.*` op: the concrete verifier refuses one, and
neither backend runs a drop by type. A `mojito.drop_reg` is the death of an
owned register (upstream's direct `ValueToDestroy`): it names its destructor as
a `mojito.destroy` does, and a named one becomes the `kgen.call` of the
destructor with the register itself as its `deinit` receiver. Drop elaboration
places it: `DropValues` numbers the owned registers after the variables, one
bit each, as upstream's `ValueSet::addValue` numbers an owned SSA value, and
orders a register among the values dying with it by discovery, after the
variables declared after its definition and before those declared before it. A
register's definition seeds its own root into its provenance
(`RegisterUses::defined`), so every reader, a shallow alias's included, keeps
it live, and an operand that takes it (`RegisterUses::ended`) or the terminator
carrying it out of its region (`DropFacts::term_ended`) ends it, a use and no
death. A raising op's results exist on its normal path alone: its raise-edge
`if` defines them (`DropFacts::op_defined`, `BackwardScan::op_defines`), so
neither arm destroys one and an unread one dies after the `if`; a region op's
owned results die after it when nothing reads them, a loop's operands are its
uses (`BackwardScan::op_uses`), and a region destroys on arrival an owned
argument its entry defines and it never reads (`BackwardScan::region_args`).
Copy elision then applies both halves of upstream's `optimizeCopyDestroys`: a
copy or constant whose one use is the `mojito.drop_reg` right after it goes
with that drop, and a `lit.ref_load` copy whose source slot's `mojito.destroy`
follows it becomes the slot's move; a `{var x}` capture's copy is made inside
its storage's `__init__`, as upstream makes it inside the closure's creation,
so the frame only lends `x`. `canonicalize` erases a `mojito.drop_reg` whose
register an instantiation made trivially destructible, before a fold can
forward the register past it. Since no drop is tested, every producer emits
only decided drops: a store's overwrite drop only where the move scan's replay
says the replaced value is initialized on every path
(`check_lifetimes/destructors/stores.rs`), so module scope, which has no drop
walk, rejects a refill of a field only some paths moved out
(`module_scope_maybe_moved_refill`; upstream rejects every file-scope
statement). A temporary an expression region's argument makes dies in that
region: `Emitter::in_region` ends its anchors' `lit.ownership_use`s inside the
region (`mojito-emit/src/operators.rs`), so an `or`'s operand temporary is not
kept live past the join where only one arm defined it. A storage destroy, a
variant store (one `destructors` entry per alternative, the `__deinit__` the
replaced payload runs under that tag, as upstream's `Variant.__del__` names
each under its tag test), and an owned closure capture (released at the
closure's death) name theirs from their types, respelled by the same
`lower_lifecycle`. A storage destroy's is named from the emitter on, and again
by drop elaboration (`check_lifetimes/destructor_calls.rs`) and by a pass that
retypes one. A storage destroy, `mojito.pointer_destroy`, and a
`mojito.pointer_take` are upstream's `lit.load.consume` of
`__get_address_as_owned_value`, which `LowerLIT` makes a plain load:
`lower-lit` lowers each to a `mojito.pointer_convert` of the address to an
untracked `!lit.ref` and a `lit.ref_load`, and a destroy to the `kgen.call` of
the destructor it names, on the value read for a register-passable element and
through the reference for a memory-only one (`lower_lit_ops`, deciding by
`mojito_dialect::consumes::destroy_lowering`, as the elaborator's
`Instantiation::lower_destroy_site` does), and again over the destroys its
memory lowering writes for a parametric slot's drop. A destroy of an element
that runs no code reads nothing. One it cannot call, of an element whose type
only an instance decides or of storage whose destroy names nothing, becomes the
call of `Deinitable.__deinit__`'s witness on the reference
(`mojito_dialect::consumes::destroy_witness`), a `kgen.call_param` with a
`deinit` receiver, as upstream's destructor insertion calls the bound's witness;
the verifier refuses `mojito.pointer_take` and `mojito.pointer_destroy` in a
lowered body. The elaborator lowers each such witness call in an instance, and
`inline-parametric` each one a splice closes, to the call of its element's
destructor (`transforms::lifecycle_calls::lower_destroy`), as upstream's
elaborator folds the `kgen.call_param` into the `kgen.call` of the witness's
member. The pre-elaboration inliner binds a `deinit` receiver passed by such a
reference as the parameter's handle, and `canonicalize` keeps a call's
by-address operand the `!lit.ref` it was converted to, since the backends key
the operand's passing on its type. Both backends run the variant store's and
capture's destructors as the `kgen.call`s the elaborator writes for them. A
`Tuple`'s private storage is upstream's trivially destructible `!kgen.struct`:
its drop runs no code (`TypeDeclInfo::drop_runs_no_code`), since the declared
`Tuple.__deinit__` destroys each element through `unsafe_deinit_pointee`. A
heterogeneous owning collector (and an elaborated `RuntimePack`) has no
destructor of its own either, but owns its elements: a `mojito.destroy` of one
becomes one `mojito.destroy` per element whose drop runs code, then, for a
whole slot and in drop elaboration alone, a `lit.ownership_mark_destroyed` of
it, which `lower-lit` erases (`check_lifetimes/destructor_calls.rs`, reading
`mojito_dialect::pack_deaths`), as upstream's `VariadicPack.__deinit__` unrolls
a `comptime for` of `unsafe_deinit_pointee`, the collector's last to first. Drop
elaboration refines a concrete pack's before it names destructors, so each
element's drop names its destructor as a field's does; a pack whose elements
are still symbolic keeps its drop. A consumed residue's fields still find their
destructor from the type (`lifecycle_rules::close_over_fields`, and the drop
glue of `kgen_to_llvm/lower_kgen_to_llvm/drops.rs`); a named drop's fields are
its destructor's to name.

Copies and moves name their constructor the same way, from the emitter on:
`name_constructors` (`mojito-emit/src/calls.rs`) sets each copying or moving
`lit.ref_load`, each `mojito.value_copy`, each owned `mojito.closure_make`
capture, each `kgen.variant_create` payload store, and each
`mojito.call_method` result adapter's `constructor` to the `__copyinit__` or
`__moveinit__` the value's struct records (`Emitter::struct_member`), as
upstream's copy/move insertion leaves a call naming the constructor at each
site. A call naming a struct over one `copy=` keyword (`S(copy=x)` over a
synthesized copy, which the check resolves to no written constructor) becomes
the struct's copy: the call of the struct's recorded `__copyinit__` with its
arguments as `instantiated_args`, or a `mojito.value_copy` where its copy is
trivial, which leaves the binding no longer in place. The emitter names each,
and each later producer of a copy or move reruns it: drop elaboration after
copy elision, `inline-parametric` after a splice substitutes a callee's types
(which names the drops it substitutes the same way, `spliced_lifecycles`), and
the elaborator per instance (`Instantiation::lower_lifecycle`, over
`Specializer::lifecycle_member`). The verifier holds a copy or move to the same
rule as a drop. A borrow, a forward, and a copy or move of a type whose struct
records no such member (a trivial or built-in type, or a struct whose every
field copies or moves without running code) name none and stay a value copy. A
struct declaring none over fields whose copy or move may run code gets a
synthesized `S.__copyinit__(out self, *, copy: Self)` and `S.__moveinit__(out
self, deinit existing: Self)` (`emit_unit` for `LoweringUnit::{CopyConstructor,
MoveConstructor}`, listed by `CheckedProgram::{synthesizes_copy_constructor,
synthesizes_move_constructor}` where the struct's `IsTriviallyCopyable` or
`IsTriviallyMovable` conformance is possible but not unconditional; the checker
folds a field's conjunct no binder decides, so a generic struct over `Int` and
pointer fields gets none), marked `nodebug` and `synthesized`, whose
declaration restates the struct's parameters as a written copy or move
constructor's does, and whose body stores each field of the source into
`self`'s through a `mojito.value_copy` naming the field's constructor or a
`lit.load_consume`, as upstream synthesizes a fieldwise `__copyinit__` and
`__moveinit__` for every struct that declares none; a copy or move of the
struct names it and reaches its fields' constructors through its body. A
`!lit.ref` field, such as a closure storage's by-reference capture, holds a
reference value, so its copy and move are the reference value's `lit.ref_load`
or `lit.load_consume` and `lit.ref_store`, as upstream copies a `!lit.ref`
trivially. Captures, variant payloads (moved in), reference-read results, and
`T(copy=x)` still find their constructor from the type
(`lifecycle_rules::relocated_types`, which closes over the fields only of a
struct recording no such member).

An `@fieldwise_init` struct declaring no `__init__` gets a synthesized
`S.__init__` (`declare::fieldwise_declaration` and `fieldwise_frame` for
`LoweringUnit::FieldwiseConstructor`), as upstream's
`StructEmitter::synthesizeFieldwiseInit` declares one: `nodebug` and
`synthesized`, its declaration restating the struct's parameters as a written
constructor's does, one parameter per field named after it, and an `out self`
it stores each argument into. The check decides each parameter's convention
once (`Checker::fieldwise_conventions`, recorded as
`ConformanceFacts::fieldwise_conventions` and carried on each
`CheckedField::fieldwise_convention` into the unit): a read for a
register-passable-trivial field (upstream's `ImmReg`) and `var` for any other
(`OwnedMem`), whose body moves the argument in. The fieldwise tail of
`Checker::infer_construction` names `S.__init__` as the construction's
`overload_target` and binds the arguments as that `__init__`'s call
(`record_constructor_call` over `ConstructorBinding::fieldwise`), so a copied
place is copied in the caller and moved in, a transfer or temporary is moved in
once, as the pin runs them (`assets/ok/fieldwise_init_owned_arguments.mojo`).
The emitter lowers the construction as any call, keeping its keyword operands,
and `filled_defaults` places them by the parameter names of the `S.__init__`
declaration, as upstream binds keywords against the selected `__init__`'s
signature. The constructor inlines like any `nodebug` one, so `sroa` and
`mem-2-reg` see its field stores and an unread struct parameter leaves the
caller's instance key (`assets/ok/fieldwise_constructor_instances.mojo`).

A named copy or move is then the call upstream's copy/move insertion leaves
(`check_lifetimes/constructor_calls.rs`, `spliced_lifecycles` after a splice,
and the elaborator's `lower_copy` and `lower_move` per instance; a generator
constructor's call carries the copied type's arguments,
`constructor_call_arguments` in `mojito_dialect::lifecycle_rules`, and an
instance's none): a slot's copy becomes a `mojito.ref_make` of the slot and a
`kgen.call` of the named `__copyinit__` passing it as the constructor's borrowed
argument, the shape `S(copy=x)` lowers to; a slot's move becomes a forwarding
`lit.ref_load` of the slot, which ends it and hands its storage to the callee
as Mojo's owned-argument convention does, and a `kgen.call` of the named
`__moveinit__` passing it as the `deinit` argument; a `mojito.value_move`,
which only a body `lower-lit` lowered before the elaborator holds (the slot's
`pop.load` and the move of the loaded register, for a move of a symbolic type
or one naming its constructor), becomes the call alone over its register, which
the `deinit` argument owns, and the elaborator reads a `mojito.value_move` an
instance names no `__moveinit__` for as its register, a move by bits, so
concrete ops hold none. A copy or move that runs no code in any instance is the
value itself, as upstream's copy and move insertion leaves a trivially copyable
or movable value (`mojito_dialect::lifecycle_rules::forwards_trivially`, judged
at the end of `lower-lit`, after it calls each copy or move its memory lowering
made naming a constructor, and after an `inline-parametric` splice): a copy
whose type's copy runs no code (`IsTriviallyCopyable` holding at its
arguments), and a move of a type no instance of which names a `__moveinit__` (a
type with no symbolic part, a struct whose member table records none, and
compiler-private tuple, pack, `Variant`, or `!pop.array` storage). The
elaborator forwards an instance's trivially copyable copy too. What stays a
`mojito.value_copy`, `mojito.value_move`, or `mojito.drop_reg` naming no member
is a site of a type only an instance decides, where upstream calls the bound's
witness; a `mojito.value_copy` becomes the call alone over its register, or,
where its block read the register through a reference with nothing written
since, over that reference, or, where its block loaded the register from a
place with nothing written since, over a `mojito.ref_make` of that place, as
upstream's `copy: Self` takes the source's `!lit.ref`; a `ref` binding, read
through to its referent, passes the handle itself, loaded again. Ending a
reference binding, or any slot that runs no destructor, writes nothing: drop
elaboration may end the slot a loaded place lies in or goes through at the
load, its last use, and the call then ends it after itself instead, since the
call's reference now reaches the value through it. A copy of a register loaded
before an op that may write passes the value, so lowering reads a copy's source
where the copy runs: a chained comparison's first middle is loaded again from
its place after the first link's call, as upstream copies it through its
`!lit.ref` there. The constructor's declaration decides whether the one
parameter after `out self` passes positionally or by keyword (`__init__(out
self, *, copy: Self)`), and the call passes the value type's arguments for the
struct parameters the declaration restates as its instantiated arguments, as a
construction does (a constructor restating a pack takes none, since a type
argument spreading a pack, `Tuple[*Ts.reverse()]`, is a list of types, and its
owner's type binds them); a constructor taking anything else, or raising, or a
value type applying fewer arguments than it restates, keeps the use. It runs
where the destructor calls are written: at the end of drop elaboration, after
`name_constructors` (`check_lifetimes/constructor_calls.rs`, over the slot
forms a drop-elaborated body keeps); in `inline-parametric` after a splice
names the copies it substitutes; and in the elaborator once `lower_lifecycle`
has named an instance's (the template's declaration, found through the
instance's key, answers the parameter), so a site whose type was symbolic in
the template is lowered per instance. Both backends run the call as any
constructor call: the VM constructs through `__moveinit__` as it did through
`__init__` and `__copyinit__` (`lifecycle_constructor`), and Pliron's compiled
signature counts a `deinit` parameter as consuming, so the forwarded temporary
transfers instead of being released after the call. Two uses stay uses: one
naming no constructor, which the backends copy or move by type; and the read of
a variadic collector a call spreads, which the call passes whole (a spread into
an LLVM intrinsic call excepted, whose elements `expand_pack_spreads` reads,
finding the collector's read in an earlier block once a pass has split the
call's). The parameter-use analysis reads a call of the constructed type's
recorded `__copyinit__` or `__moveinit__` as it read the copy or move: the
constructed value's arguments at the struct parameters the constructor kept,
and `inline-parametric` records in the caller's removal snapshot each
constructor a lowered call names that no spliced callee listed, as the
call-graph pass will. A read out of storage and a store copy nothing in either
backend: Pliron's `pop.load` copies an aggregate's bytes, sharing its storage's
buffers, and `pop.store` stores what it is handed
(`kgen_to_llvm/lower_pop_to_llvm/memory.rs`, over `llvm_lowering_utils.rs`'s
`load_value` and `store_value`), as the VM does. The op stays a slot use rather
than a call, for the tombstone and `String` bridges the backends attach to it.

Three timing rules complete the last-use model, each pinned against the
current Mojo:

- A call result no expression consumes (an expression statement; the unbound
  result of a non-consuming `__enter__`) is an owned temporary: a result
  returned through memory sits in its call-result slot (below), which is dead
  at its definition, so its `mojito.destroy` follows the call immediately —
  before the next statement. A non-raising call writes its result in place, as
  Mojo's `out` slot does: the binding right after it is `DefVar { in_place:
  true }` (`produced_in_place`), drop elaboration moves the call's own deaths
  after that binding (`InPlaceDeaths`), and the dead slot drops first. A
  discarded result therefore dies before the call's argument temporaries and
  the owners whose last use is the call; an unused `var x = call(...)`
  declaration is bound the same way. A raising call's result (taken from its
  error-or-value return), a prefix dunder's, an assignment, and `_ = e` are
  separate stores, so the call's temporaries die first. A named-struct copy
  construction (`Name(copy=v)`, `Name[Args](copy=v)`, or the
  `mojito.value_copy` a register-passable struct's runs as) of a whole owned
  source `v` loaded directly, not through a handle, whose `mojito.destroy`
  comes right after it (or after its binding) becomes `v`'s move
  (`check_lifetimes/copy_destroys.rs`; its dialect copy is
  `check_lifetimes/copy_destroys.rs`, `LifetimeCheck::optimize_copy_destroys`,
  run after `insert_destructors`), as Mojo's lifetime checker turns a copy
  followed by the source's destruction into a move. The checker binds a
  temporary `copy=` source as a read temporary, so it gets a slot and dies
  there too. A copy construction an owned parameter or owned (`var`/`deinit`)
  receiver takes (`take(M(copy=y))`, `M(copy=y).consume()`) is bound in place
  to its call-result slot (`CALL_RESULT_SLOT`), which the call takes through
  `UseVar Forward` at its setup, as is every other result returned through
  memory such a parameter takes; when `y` dies there and nothing from `y`'s
  death to the call can raise or names `y` (`forwarding_use`), the load,
  construction, binding, and `mojito.destroy` go and the call forwards `y`
  itself, so no move initializer runs, as at Mojo. A raising argument evaluated
  after the construction keeps `y`'s move into the slot, as at the pin. A copy
  construction a read parameter, read receiver, or read operator operand takes
  (`show(M(copy=a))`, `M(copy=a).show()`) is bound in place to its call-result
  slot, which the call reads; when `a` dies there, nothing from the binding to
  the call can raise, and only the binding and one whole load name the slot
  (`lending_use`), the load, construction, binding, and `a`'s `mojito.destroy`
  go and the slot's load reads `a` itself (`lend`). Every death of the slot,
  its `mojito.destroy`, is then renamed to `a` function-wide, so `a` dies when
  the call returns, or on its raise before the handler, as Mojo binds the
  borrowed temporary to the dead source's storage. A raising argument evaluated
  after the construction keeps the move, as at the pin. A type parameter's
  `T(copy=x)` (still a witness call at that point), a field source, `.copy()`,
  and a source that dies only on a successor edge stay copies, and so does
  every copy of a struct whose `IsTriviallyCopyable` row holds at its arguments
  (`TypeDeclInfo::copy_runs_no_code`) and whose destruction runs code: upstream
  copies such a value bit for bit, with no copy initialization for its lifetime
  check to fold, so the source still dies after its copy (`a < b < c` over a
  struct with only a destructor of its own destroys `b` and its copy). An
  implicit copy of a dying whole slot (a `lit.ref_load` copy, or a struct's
  `mojito.value_copy` of a fresh load, whatever constructor it already names)
  gets the same treatment: one an owned parameter, an owned receiver, or an
  owned operator operand takes unbound at its setup, with nothing between the
  copy and that call that can raise or names the source (`taken_at_setup`),
  becomes the source's `UseVar Forward`, so the callee takes the source's
  storage with no initializer, as upstream's `optimizeCopyDestroys` hands a
  dying source to an owned `lit.call` argument; one bound to storage (a
  binding, an owning collector's element, a chain's `$chain_middle_r`) becomes
  its move. Which operands a call takes by storage is
  `RegisterEnds::forwarded`, the slot-bound subset of `RegisterEnds::consumed`.
  A consuming receiver's implicit copy of a named receiver is the slot's
  copying read, as an owned argument's is, and a chain's first middle copies
  from a fresh load of its slot, so both copies sit right before their source's
  death. A scan's "cannot raise" is an op having no raise edge holding no
  region. A `_ = e` statement is the same discard: the emitter binds its value to a
  fresh per-statement `$discard_s` slot, typed by that value alone and dead at
  its definition, so `_` never names a function-wide local. A `_ = e` of a
  reference result binds no slot, as upstream binds no variable for it: its
  discard evaluates it and keeps the reference alone.
- A result its callee returns through memory gets its storage once, at the
  call, as upstream's call emission passes the callee's synthesized
  `ByRefResult` argument its destination's buffer or a synthesized
  `__call_result_tmp__`. The checker decides the convention from the callee's
  signature, as it records the call (`Checker::settle_passing`), and without
  what the caller's `where` clauses prove: a declared result type that
  is memory-only — not a compiler-known trivially register-passable type and
  not proven `RegisterPassable`, so a generic `-> T` qualifies at every
  instance — is `IndirectResult` on the call, dispatched operator, by-value
  subscript, or display, as is a raising callee's non-`None` result of any
  type, since upstream's throwing signature makes its ABI result the error
  flag; and `ImplicitConstruct::indirect_result` on an implicit conversion
  whose type is memory-only or whose constructor raises, whose constructor's
  memory-only `read` source is `ConversionSource::Read`, read where it lies or
  in its own slot; a `@__nonmaterializable(T)` source the conversion first
  materializes to `T` (`ImplicitConstruct::materialization`) is that `T`'s
  constructor call, its memory-only result read from a call-result slot when
  the converting constructor reads it; a conditional expression not proven
  register-passable is one too (`Node::indirect_result`). A consumer with a
  destination (a declaration, a `return`, an aggregate element) lowers through
  `Emitter::value` and takes the value into it. Every other consumer lowers
  through `Emitter::materialize` (`mojito-emit/src/calls.rs`), which returns
  upstream's `CValue`: such a result is bound right after its producer to one
  hidden slot (`$call_result_tmp_r<N>`, `CALL_RESULT_SLOT`), in place when the
  call cannot raise, and a conditional expression's value is the result slot
  its arms move into. Each consumer then uses the slot by its convention: a
  read argument, receiver, or operand reads it once (`read_c`, a whole
  `lit.ref_load`), an owned one takes it (`take_c`, a `UseVar Forward` its call
  setup moves to the call), a `ref self` receiver binds its place, a field read
  projects it (`Emitter::member_value`), a field transfer (`mk().s^`) moves out of its
  projection (`unstored_place`), leaving a hole the slot's destruction reports
  as upstream's `(expression temporary)`, a condition reads it for its
  `x.__bool__()` test (`Emitter::bool_call`, which passes an
  operand the check did not prove register-passable, an `ImplicitOp::Read {
  by_address: true }` on the operand an `ImplicitOp::Truthy` node wraps, as the
  address of its place or storage, the `!lit.ref` upstream's `x.__bool__()`
  takes, and reads a register-passable named place `Checker::record_truthiness`
  marked `BorrowReadArgument` where it lies; the check types the test as that
  method call and carries its contract on the `Truthy` node,
  `checked::CheckedTruthinessCall`, so a raising `__bool__` raises from a
  condition, a `not`, or an `and`/`or` operand as upstream's does), and a
  discarded statement leaves it dead at its definition (`eval`). The call is
  the slot's last use, so its `mojito.destroy` follows the call, before the enclosing
  expression continues. A call operand's convention is its call's, as
  upstream's call emission reads each argument's off the callee's signature: a
  method call's contract carries each argument's effective convention
  (`CheckedCallContract::arguments`, a collector's for each element it gathers)
  and its receiver's, and a call that records no contract — a free function's,
  a construction's, a builtin's, a `not`'s — records
  `CheckedCallee::conventions` (`record_call_conventions`,
  `record_operand_convention` in `checker/places.rs`). Lowering binds each
  operand by it before lowering it (`Emitter::call_operands`,
  `OperandBinding`), and `Emitter::operand` reads a temporary
  (`Node::binds_temporary`, a recorded parameter value included) its call binds
  to a `read` parameter and takes any other. A receiver returned in registers
  that a `ref self` binds is materialized in a `$mat_r` slot, as upstream's
  `getLValueForResult` gives an rvalue storage. An implicitly copied
  memory-only `deinit self` receiver owning droppable storage is copied into a
  slot of its own whose `mojito.ref_make` the call takes and consumes
  (`Emitter::convert_receiver`), as upstream's `DeinitMem` operand is the copy's
  temporary; a register-passable copy is the owned value the call takes. A
  loan-carrying memory-only temporary is bound to its call-result slot with its
  loans on that slot: by its argument anchor where the call lets arguments
  anchor, and otherwise by `Emitter::loaned_call_result`, so a construction's
  argument, a condition, a subscript base, or a discarded view destroys it
  through that slot. A register-passable one keeps its `$arg_loan_r` anchor or
  `$mat_r` slot.
- A named place bound to a read parameter (`BorrowReadArgument`) is read where
  it lies, and a memory-only one is passed by address, as upstream passes a
  memory-only `read` argument: `write_place_read` (`mojito-emit/src/arguments.rs`)
  passes it as the place's immutable `mojito.ref_make` when the check judged
  the parameter by address, so the ownership analysis classifies a shared read
  of that place and the VM binds the parameter to the caller's storage. The
  checker marks a read argument whose type is proven register-passable
  `RegisterPassableRead` (`Checker::settle_use`), which is
  passed by value and retains no place, as upstream passes a register-passable
  `read`: a result's loans come from the origin its type names. A
  register-passable `read` receiver is passed by value the same way, even when
  the call's reference or view result borrows it.
- A list, dict, or set display, a tuple display, and a comprehension are
  their construction's result, as upstream emits a collection literal as a
  constructor call into its destination or a temporary, so
  `Node::is_fresh_temporary` answers yes for them: `count([M(1)])` reads
  the list's call-result slot, which dies after the call, `take([M(1)])`
  takes it, and `_ = [M(1)]` discards it. An `in` test's container is its
  `__contains__` receiver, lowered by `anchored_receiver`, so
  `"b" in strs()` destroys the list after the test. A `Bool(x)`
  conversion is `Bool.__init__[T: Boolable]`'s call, so it reads its
  argument as that read parameter, as `Int(x)` and `Float64(x)` do
  through their declared `SIMD` initializers: `Bool(make())` destroys
  `make()`'s result after the conversion, from a slot, not a register,
  and `Bool(x)` over a named `x` copies nothing.
- A construction is its `__init__`'s call, so its arguments bind the same
  way: `record_constructor_call` (`checker/declarations.rs`) runs every
  `infer_construction` path through `record_argument_borrows`, so
  `P(S(1), S(2))` destroys each `S` when `__init__` returns and `P(s, s)`
  reads `s` in place. A raising `__init__` records the construction's call
  effect, so it is a raising call: its result is taken after its argument
  temporaries die, and outside `try` or a `raises` function it is
  rejected. Its arguments alias-check as an initializer call too:
  `record_constructor_call` runs the free-call chain
  (`check_free_call_aliasing`) with the constructed type as the callee, so
  `P(s, s)` over `mut a: S, b: S` is rejected, and an argument a `*args`
  collector gathers (`Tuple(Span(xs), Span(xs))`) is judged by its own type
  (`signature_collected_arguments`).
- A struct operator is its dunder's method call, so its operands bind as a
  receiver and an argument do. An operand a comparison's requirement, a
  `not`'s `__bool__`, or a chain link's dunder binds to a `read`
  parameter or receiver is read in its
  call-result slot when it is a temporary, so it dies when the dunder
  returns. A chained comparison's middles are never read so: the chain
  holds them for both of their links (`Middle`, `comparison_chains.rs`). A place operand a chain
  link's dunder or a bound's requirement reads — a named struct, or an
  element an accessor returns by reference (`xs[0]`, `t[0]`) — is marked
  `BorrowReadArgument` (`borrow_operator_operand`, which a link applies to
  its receiver, the method call having marked its argument), and it is
  read where it lies, as a read call argument is: no copy, so nothing to destroy. An
  operator's result is a fresh temporary as a call's is
  (`Node::is_fresh_temporary`), for this binding and for a field read off it.
- A subscript is its getter's call, so its value category comes from the
  selected getter, not the bracket syntax: over a by-value `__getitem__`
  (`-> T`, a selected contract whose `reference_result` is `None`) `b[i]` is
  an owned temporary, as upstream. The checker's `Checker::designates_place`
  (`checker/places.rs`) answers place-ness from that fact for every
  consumer that asks whether a value is a place — the read-temporary and
  borrowable-argument filters, the copy demands, the chain middle, the
  `.copy()` receiver, and `^`, which is a no-op on it — and
  `Node::is_fresh_temporary` reads the same contract, so a read argument,
  an operator operand, a method receiver (`anchored_receiver`), a field
  read, a chain middle (`write_middle`), and a discarded statement
  (`eval`) use it as a call result. A `ref` getter, a
  pointer subscript, and a storage read stay places.
- A field read off an expression temporary (`print(B(1).x)`, `var n =
  B(9).name`, `(a + b).v`, `show(R(5).x)`, `W(R(1)).r.x`) projects its storage
  (`Emitter::member_value`), as `p.x` does off a named local: its call-result slot, or
  for a value held in a register a hidden `$mat_r` slot
  (`temporary_root_place`), as upstream materializes every expression
  temporary. The load is a place read like any other, so the temporary lives as
  the op consuming the field takes it — past a call that lends the field, and
  not into one whose register-passable `read` parameter loads it at call setup
  — and a consuming context's `ImplicitOp::Copy` copies an owning field out
  before the slot dies. A field of a reference result or of a materialized
  temporary, which `member_value` leaves alone, projects that reference's place
  (`reference_result_place`, from `Emitter::member_value`), so its copy passes
  the field's place as upstream's copy of a `!lit.ref` field does. Only a base
  no storage holds keeps the register `mojito.field_get`.
- A scalar place's load borrows its owner for the one op consuming the loaded
  register (the register-loan dataflow's single-hop retention). A scalar read
  through a reference — a `lit.ref_load`, or a `lit.ref_load` through a reference
  binding — borrows the same way, both the part it reads and every owner the
  reference lends (a reference subscript's seeded receiver, a `ref` binding's
  loan roots), as upstream's `lit.ref.load` of a register-passable value yields
  bits of its own: `show(mk(1)[0])` destroys the temporary at call setup
  (`RegisterLoanStep::owns_bits`). A value whose type names an origin
  (`Pointer[Int, origin_of(x)]`, a struct parameterized on one) keeps
  inheriting its provenance instead, so the origin's storage outlives a callee
  dereferencing it. A register-passable value read through a reference of the
  empty origin (a converted `!kgen.pointer`: `pop.load`'s read, or the slot a
  `pop.array` operand temporary is held in) is a register load whose bits carry
  no loan at all, so the read is the storage's last use there
  (`RegisterLoanStep::loads_bits`): an op operand temporary ends right after
  its load, before the next operand runs, as at the pin. A read through a
  `!lit.ref` naming storage (an element access's or a `ref` method's result, a
  `ref` binding) is no such load: the copy out of it takes the reference, as
  upstream's `__copyinit__` does, so the storage outlives the copy. How long
  the borrow lasts depends on how that op receives the register, as the
  callee's declared contract says (`register_loans.rs`): its declaration's, or
  for a call through a trait bound in a generic body, the requirement the bound
  trait or a parent declares, found by the call's `__trait_dispatch.*` symbol
  (`KgenModule::call_requirement`), as upstream binds such a call to the
  trait's declared requirement. The bound is the one the call records it was
  selected through (`refined_bound`) when that differs from the receiver
  type's: a type parameter a `where` clause or `comptime if` refines, an
  associated projection, or a conditional type whose condition is still open
  (`x: Int if n > 0 else Float64`), whose bound is every trait both arms
  conform to (`Checker::refined_bound`); under an assumption that decides its
  condition, a conditional type is the arm itself, a rebind of the use
  (`Checker::refined_use`). Upstream carries that refinement in the receiver's
  type (`downcast(T, Traits)`); Mojito carries it on the call across the waist.
  A memory-only parameter takes the argument's address: a generic `T`, a
  variadic collector, or a callee with no declaration (`t.n` fed to `repr`).
  Its owner then lives through the call, so the owner's `mojito.destroy` follows the
  call, and owners dying together there drop in descending `VarId`, after the
  call's in-place result binding and its slot, if any. A trivially
  register-passable `read` or `var` parameter
  (`TypeDeclInfo::copy_is_identity`: a scalar, or a user struct declaring
  `TrivialRegisterPassable`), a `read self` receiver of such a type, or a
  built-in operator's operand is loaded at call setup instead, in parameter
  order, so an owner whose last use it is drops just before the consumer, in
  that load order (`RegisterUses::loaded`). The owner a register or a loan
  carries is the part its source place reaches (`DropValues::access`,
  upstream's `getValueRefsForAccess`), a `ValueRef` of the root's bits, so a
  read of `p.b` keeps `p.b` alone live, and a `deinit self` receiver's fields
  take the same split one by one; a subscript setter's plain indices load like
  a getter's. An aggregate load retains its owner through every consumer as
  before, unless the aggregate is trivially register-passable: such a value
  owns no storage, so its load borrows its owner for the one hop, as a scalar's
  does (`aliases_owned_storage`). A moving end of a slot (a `move`/`forward`
  use, a consume, a whole-root move capture) removes that root from every
  register's provenance: the slot's storage backs no register any more, so
  `two(h^, h.v)` drops no `h` after the `forward` has ended it.
- The emitter builds a call's run-time arguments in three phases
  (`mojito-emit/src/arguments.rs`), as upstream's `UncheckedCallEmission.cpp`
  does.
  - **Write** (`Emitter::write_arguments`). Every written operand is emitted in
    source order, with no conversion, copy, or load of it built. A call in it
    runs here, and a temporary returned through memory is in its slot, since a
    later argument may raise. A call's reference result leaves its handle in a
    hidden `$call_ref_r` slot with setup loans, whatever its callee's kind
    (`reference_result_place`). An accessor pair a `mut` parameter takes evaluates
    its receiver and indexes (`dlvalue`).
  - **Convert** (`Emitter::convert_arguments`, upstream's `emitArgValues`). In the
    callee's parameter order (`FilledCall::placed`): an `@implicit` conversion, a
    copy, a literal's materialization, and a default the call leaves out. What a
    `*args` collects is converted ahead of every other argument, as upstream's
    parameter inference does (`emitOperandsNeedingReEmission`).
  - **Load** (`Emitter::load_arguments`, upstream's
    `emitPreemittedArgumentAsDynamicValue`). In parameter order: a load, an
    address, an accessor pair's getter. What a `^` gives the call is moved
    last, since it ends at the call.
  So `rr(a(1), n(2))`, whose first parameter converts, runs `a`, `n`, then the
  conversion, and a later argument that raises leaves nothing converted.
  `two(c.t, bump(c))` reads `c.t` after `bump` writes it, `two(tup[0], bt(tup))`
  reads the element `bt` wrote, `two(a.t, take(a^))` is a use of the moved `a`, and
  `two(lst[0], bl(lst))` uses an invalidated interior reference.
  `two(x^, look(x))` and `owe(k.v, k^)` read the value before it moves, and a
  raise in a later operand finds every earlier owned operand still in its slot,
  where the `try` cleanup destroys it. The source of a register borrow, a
  register-passable place loaded for a call and not of a type whose copy is the
  identity, is used once more right after the call op
  (`Emitter::register_borrows`), as upstream's `emitRegisterBorrowUses` does, so
  `total(x, x^)` over such an `x` is a use of the moved `x`.
- A receiver is written, converted, and loaded in the same three phases, ahead of
  the arguments in each (`Emitter::{write_receiver, convert_receiver,
  load_receiver}`, `mojito-emit/src/receivers.rs`), and an operator's two operands are
  a call's. So `b.add(bump(b))` over a `read self` gives `add` what `bump` wrote, and a
  `ref` a later operand invalidates is refused (R3697). What a consumed receiver gives
  away is moved after every argument is read. A subscript's receiver and indexes are
  an accessor call's, and a pair's are formed once for both its calls. A static
  call's receiver is a type,
  never a root, so a static call ends its chain as a free call does
  (`place_chain`). A chain reading through a value the check materialized (`w[0]`
  over a local `comptime w: W = {n, n * 2}`) has no named root, and its place is
  never probed, since the probe would build the value once more.
- A list, set, dictionary, or array display at a bound position, which is a call
  argument, an index, or an element of a bound display, is typed by its consumer's
  parameter, so it is built as that argument's conversion
  (`Emitter::write_display`): its elements are written in the first phase, as the
  arguments of the construction the check spelled it as
  (`CheckedCallee::display`), and the construction is finished in the second
  (`Emitter::finish_call`). A construction written as a call is built where
  written. So `ha([a.t, 1], bump(a))` reads `a.t` after `bump` writes it and
  `ha([lst[0], 1], set0(lst))` uses an invalidated interior reference. A dictionary
  display, spelled `T([k…], [v…], __dict_literal__=None)`, runs every key and then
  every value. A tuple display, a comprehension, and a display used as a receiver
  or an operator's operand keep their natural types and are built where written.
- A walrus operand is stored where it is written, ahead of the operands
  after it, as upstream's `BinOpNode::emitWalrus` stores it. One of a
  register-passable type yields the value stored
  (`CheckedOp::Named`'s `yields_value`), read there too; any other yields
  its destination, whose read or copy waits for the call, as a plain
  name's does (`Emitter::walrus_place`).
- An element read out of pack storage (a `mojito.storage_get` of a retained
  place; a literal struct's `kgen.struct_extract` reads a value and retains
  nothing) is the same shallow read: an aggregate element retains the pack
  through every consumer of the register, a scalar one through the single
  consuming op.
- A consuming parameter (`var`, `deinit`, receiver or not) is a drop root of
  the callee: it is destroyed — for `deinit`, consumed — at its last use in
  the body, and one the body never uses dies at the function's entry, before
  the first statement runs.

- Lowering emits no drops of its own, as upstream's destructor insertion owns
  every destroy. A loop's iterator slot is defined by its `__iter__` call and
  dies on every exit edge, `break` included, where it is dropped once. A
  `mojito.destroy` or `lit.ownership_mark_destroyed` already in the input is
  the slot's teardown: it is live up to it and dead after it, so the pass
  splices no second drop and running it over elaborated ops changes nothing.

The VM does not need to discover last uses dynamically. It just executes
`mojito.destroy` where the compiler placed it.

### What Gets Dropped

Drop roots are selected independently of type: every owned local and consuming
parameter receives drop glue. This conservative policy releases heap-backed
runtime storage at its last use even when no user `__deinit__` call is observable,
and it naturally covers destructor-less structs containing aggregate storage.
Ownership is limited to:

- locals
- consuming `var` and `deinit` parameters, receivers included
- owned registers (`RegisterEnds`) no operand takes: a call result only a
  `read` parameter borrows, a copy only `repr` reads, each destroyed by a
  `mojito.drop_reg` at its death, as upstream destroys an owned SSA value

Borrowed parameters are not dropped by the callee. They are owned by the caller,
as is a `self` outside the leading parameter range of a generated method CFG.

### Drop Order

When several variables die at the same point, they are dropped in reverse
declaration order; an owned register dying with them drops after the
variables declared after its definition and before those declared before
it, as upstream destroys in descending discovery order. Struct destruction runs:

1. the struct's `__deinit__(deinit self)`, if present — its body owns the
   receiver as independently dying direct fields: each field is destroyed at
   its own last use inside the body (an unused one at the destructor's entry,
   before its first statement; a nested projection keeps its whole direct field
   alive; a transferred field is its new owner's), and the receiver's
   `lit.ownership_mark_destroyed` before each exit ends the receiver and
   destroys nothing
2. otherwise the fields, in declaration order

A `Tuple` destroys its elements left-to-right through its declared
`__deinit__`, a `comptime for` of `unsafe_deinit_pointee`, as upstream's; its
`storage` field is trivially destructible, so the field's `mojito.destroy` in a
`deinit self` body destroys nothing. An owning `var *args` collector, an owned
`VariadicPack`, drops them last to first through its declared `__deinit__`, as
upstream's does, in the VM and natively. Public collections, including `Tuple`,
are nominal structs and follow the ordinary declaration order for fields; their
library destructors own any element-specific teardown. A `deinit` parameter's
fields die in the one drop walk, as upstream's `DestructorInsertion` destroys
them: the walk lays the parameter out per field (see below), and every `return`
and every raise out of the function demands its whole-object bit alone,
upstream's `mark_destroyed` of a `DeinitMem` argument, so a field's last use
drills to that field and the field dies there by a `mojito.destroy` (a
whole-value destruction of one field that tombstones it), an unused one at the
function's entry, and one a sibling `if`/`comptime if` arm keeps at the entry
of the arm that leaves it out (`destroyValuesAtEntryIfNeeded`), a raising
call's error region among them. A raise keeps live only what its handler reads,
so a field the handler reads dies right after the body's last raising call, as
on the pin. A field a loan roots dies after the loan's last use, the loan
carrying that field alone. The splice then ends the receiver with a
`lit.ownership_mark_destroyed` before each exit, which destroys nothing and
which `lower-lit` erases, upstream's exit `mark_destroyed` consuming only the
whole-object bit, unless every path there has already ended it, as a whole
transfer (`self^.finish()`) does — the forward `DropFacts` walk records that
must-set (`DropFacts::ended`), upstream's `unusedMarkDestroyName`. A field read
only inside a loop dies after the loop, as on the pin; in the recorded
`deinit_body_field_loop_read` shape the pinned Mojo destroys it at entry
instead and reads the destroyed value (an upstream bug left unmatched, an
`output-diff` row).

Drop liveness is field-sensitive over the values it tracks, as upstream's
`DestructorInsertion` is over its `ValueSet`: `mojito_dialect::value_set`
(`ValueSet`, keyed by `check_lifetimes/values.rs`) gives every variable one
bit, except a root whose owned parts the body stores a droppable value into (a
local, a `var` parameter, a `mut` or `ref` parameter), and a `deinit`
parameter. That root is laid out along the stored paths, a `deinit` parameter's
along each of its fields (the declared ones over the struct's own parameters,
for its `Self`; a public `Tuple`'s elements live in compiler-private storage,
so it stays one bit): at each struct or tuple level a stored path enters, every
field in declaration order gets its own range, and the level's whole-object bit
comes last. One more bit is upstream's sentinel slot, set where a path reaches
an exit, so a live set without it — a loop's first continue set, an arm ending
in `unreachable` — is unreached, and the join takes the other side over it. A
block ending in `unreachable` right after a call whose result is `Never`
(`ends_in_never_call`) is the exception: it sets the sentinel, so what it reads
stays live into it, and it destroys nothing, neither on arrival nor after a
last use, as the trap abandons what is alive there. A `lit.ref_store` into a
laid-out part is a definition of that part alone, so the value it replaces dies
at its own last use, as a whole variable's does before its redefining
`lit.ref_store`; a use drills into a level only while the level's whole-object
bit is live (`computeAccessPathForMaxUnconsumedField`), so the last use of any
part of a value that dies whole destroys it whole; the join is upstream's
`unifyConsumedSets`; and a death under a live level is a `mojito.destroy` of
each dying part in declaration order (`destroyValueIfNeeded`). A split
`mut`/`ref` parameter is demanded whole at every `return` and every raise out
of the function (`checkTerminatorOp`), so a part the body overwrites before
reading dies at the function's entry. So is a `mut`/`ref` parameter or receiver
the body rewrites whole through its own handle (`DropValues::is_rewritten`): a
`mojito.ref_make` of the parameter's whole referent whose register feeds
`lit.ref_store`s alone is an address, not a use, and each such `lit.ref_store`
defines the parameter, as upstream's `DestructorInsertion` tracks argument
memory, so the old value dies at its last use before the write (at the entry
when nothing reads it, after a raising call on its normal path) as a
`mojito.destroy` of the referent. The receiver of an initializer and an owning
pack stay one bit each: their fields are refined by the passes after the walk.

The layout reads no op: its reader records the stored parts (`StoredParts`) and
which roots split (`RootRules`, with `droppable_root` and
`mojito_dialect::slots::out_self_slot_of`), and `ValueSet::new` lays them out;
`reach` is `getValueRefsForAccess` over owned steps, and a `ValueDeath` names a
part by its typed steps, which the emitter's `Death` turns into a `mojito.destroy`.
The dialects' `check_lifetimes/values.rs` (`DropValues`) reads the same layout
off a `kgen.generator`'s ops, keyed by values, beside the dialects'
`RegisterEnds` (`check_lifetimes/register_ends.rs`), which the dialects'
destructor insertion (`check_lifetimes/destructors.rs`) reads.

A store into a field of a root the walk does not lay out still destroys the
value it replaces at the store, through a pass ahead of the walk
(`check_lifetimes/destructors/stores.rs`, inside `insert_destructors`), which
splices a `mojito.destroy` immediately before each `lit.ref_store` into a
static field or constant-index element of droppable type whose subtree is
initialized there and which the walk does not define: an initializer's `out
self` field, and `__toplevel__`'s, which has no walk. A whole place written
*through a reference* has no redefining `lit.ref_store` and no laid-out part —
its old value is another slot's — so the same pass drops it at the write, as
upstream's indirect `checkDef` does: a `Store` through a place pointer (`q[] =
v`) or a whole-variable `ref` binding, and a `lit.ref_store` through a
parameter's own handle that the walk does not follow (one whose handle is also
read). A `lit.ref_store` names only its handle register, so the place comes
from the `mojito.ref_make` that defined it. The drop goes before the op that
fills the stored value in place, after that initializer's operands
(`in_place_initializer`): a non-raising call or a variable read in the same
block that reads none of the destination's storage, whose operands borrow none
of it, and with nothing between it and the write reading it. Otherwise a
temporary holds the value, and the drop goes right before the write. Such a
write qualifies only where the whole subtree is intact: dropping a partially
moved value whole would free a hole, and no backend guards a drop at run time
(reassigning a partially moved value is a checker error in any case). It
replays the move checker's place-tree flow (`observe_move_states`) from a
different entry: parameters initialized, every other slot uninitialized, and an
initializer's `out self` receiver with each declared field uninitialized, so a
constructor's first store into a field destroys nothing and a second destroys
the first. `lit.ownership_mark_initialized`, the image of upstream's
`lit.ownership.mark_initialized`, defines its place in that flow without
writing it: a constructor that then fills the storage through pointers
(`Tuple.__init__`, `Pointer(to=self[i]).unsafe_write({})`) writes through
handles that name no whole variable, so nothing is destroyed, as upstream
assumes the storage uninitialized. `lower-lit` erases it, as upstream's
`LowerLIT` erases its counterpart, and both backends refuse one that survives:
native storage exists from the slot's alloca, as the VM's does from its frame's
one stack allocation. `lit.ownership_mark_destroyed`, the image of
`lit.ownership.mark_destroyed`, is its counterpart: it moves its place in that
flow without reading it, after a consuming member took each element out through
a pointer (`Tuple.consume_elements`), so no destructor runs on the storage.
`lower-lit` erases it too, as upstream's `LowerLIT` erases its counterpart, and
both backends refuse one that survives: drop elaboration has already left no
drop of the ended place. A field wholly moved out is reinitialized without a
drop, and one moved on only some paths is too, since no decided drop can
destroy it (module scope, which has no drop walk, rejects that refill:
`module_scope_maybe_moved_refill`). The `mojito.destroy` touches the same root
at the same position as its `lit.ref_store`, so liveness, loans, and the
variable pass are unchanged by it. On the VM it follows a reference root (a
`mut` receiver or parameter) into the caller's storage, and equally a handle
the place reaches below its root (the value `p.src[].v = …` replaces lives
wherever `p.src` points); natively every part drops at its address, with no
run-time flag (R1312).

An initializer's `out self` receiver is a drop root too, which every `return`
reads as the value it returns (`ExitDemands::at_exit`). It is laid out along
each of its fields, as upstream's `ValueSet` lays it out, so each field has its
own live range and a field nothing reads dies at its own store. It dies whole,
running its `__deinit__`, only where every field dies with its whole-object bit
(`ValueSet::deaths`). Upstream demands that bit alone at an error return from a
partly built `self` (`selfPartiallyInitializedAttrName`), so its live fields
die there and `self` does not. Here `ExitDemands::keep_unbuilt` keeps the bit
live before every op the receiver reaches partly built, so a path that never
leaves, or that assigns `self` whole, does not run the destructor over unset
fields either, which the pin does. `check_lifetimes` (`moves.rs`) rejects a
return with a field unset, and an assignment of `self` with a field moved out
of it (`LifetimeState::taken`). The inliner copies these drops with the body, so an inlined initializer's fresh
receiver slot ends the same way.

Types whose `Deinitable` conformance is explicitly unavailable, such as
`Deinitable where False`, are excluded from this automatic path. A declared
conditional `Movable` conformance is likewise effective: `is_movable` evaluates
the struct's own `Movable where ...` predicate, so a false condition rejects
`^` transfers, `var` parameters and receivers, and move/copy captures at the
checker's consuming positions (`check_consuming_as` distinguishes an ownership
`Move` from `Deinit` consumption, so destructors and named destructors still
consume a non-Movable value). Whether a value owes explicit destruction is one
verdict on its type, `TypeDeclInfo::destructor_for_type`, upstream's
`getDestructorForType` (`LowerLIT/CheckLifetimes.cpp`): an archetype of the
body (its own type parameter, an opaque pack element) is linear unless its
refined bound proves `Deinitable`, with the message of the first trait of the
bound's ancestor-closed composition in symbol-path order
(`getMessageIfTraitIsLinear` over `sortAndDeduplicateTraitSymbols`); a struct
instance is linear unless its `Deinitable` condition holds under the scope's
assumptions, with the struct's message. `check-lifetimes` alone asks, of each
death it places or finds (Stage 6), and reports every abandoned value. The
checker reports none.
The optional `@explicit_destroy("message")` decorator does not control
linearity; it supplies the required user-facing diagnostic when an obligation
is violated and is inert on an implicitly deletable type. Every initialized
linear value must reach exactly one named `deinit self` method on every exit, a
raise included. A death placed where a call's error leaves the body carries
upstream's note "value was not consumed when an error is thrown". A write through
a reference (`ref r = x; r = v`, `same(x) = v`, `p[] = v`) destroys the value it
replaces, so one over a linear value is refused at the store. The ops keep the
resulting declaration metadata. No intact linear value reaches automatic
`mojito.destroy`; the VM therefore does not guess concrete
deletability from an open generic struct name. If any aggregate field has
already moved, drop glue skips the whole-value `__deinit__` for every struct
and recursively destroys only its initialized residual fields.

A named explicit destructor is lowered as a call alone. `mojito.call_method`
carries its callee's receiver convention, as upstream's call carries each
operand's, which the verifier checks against the callee's declaration; a
`deinit` one (upstream's `DeinitMem`) makes the call consume the storage its
receiver operand addresses (`mojito_dialect::consumes`): a memory-only receiver
is a mutable `mojito.ref_make` of that storage (`Emitter::load_receiver`,
and drop elaboration's destructor call for a dying part), and a
register-passable one, which the check marks `ImplicitOp::Consume { by_address:
false }`, is the owned value moved out of it (`lit.load_consume`), consuming no
place at the call; the call names no place beside it. This is as upstream's call
consumes its `DeinitMem` operand (`memConsume`, read by `checkConsume` in both
`UninitializedValueScan` and `DestructorInsertion`); no marker follows the
call. The move scan, drop elaboration, the interior and loan transfers, and the
slot-end verifier read the end off the call: a whole slot ends there as a
`lit.ownership_mark_destroyed` would end it, and a part as a part move does, so
no ordinary `mojito.destroy` is spliced after the call (which would re-run the
whole-value `__deinit__` the named destructor replaced). The callee owns its
`deinit` receiver from the call on: its body's elaborated drops destroy its
fields, each at its own last use, and its `lit.ownership_mark_destroyed` ends
the receiver. Both backends pass the reference as the aggregate receiver's
address, and the receiver's bytes are uninitialized after the call. Consumption
is unconditional: a raising named destructor leaves the source uninitialized on
both edges (upstream's rule), and the checker rejects an `except` arm that
re-consumes it.

The analysis follows exceptional exits as upstream's lifetime pass follows its
raise edges. Every potentially raising operation the checker recorded — a
raising call, operator, conversion, or `__iter__`, and a `raise` statement — is
a raise point; in the ops each is a `raise` terminator, a raising call's in its
error region. An operation consumes the owned operands evaluated under it (its
in-flight linear temporaries and its `^` transfers) once they all ran, and only
then raises, so a raising callee has consumed its operands while a later
operand's raise abandons them. At a raise point every value still owned must
already be consumed: with no enclosing `try`, all of them; inside one, those
declared in the region, while the rest flow to its target. An `except` arm, the
one the emitter synthesizes for a `try`/`finally` without one included, starts
from the join of the states the raises naming its `try` reach it with; an arm
no raise point reaches is unreachable and unchecked, and the raise the
synthesized arm ends in, after its copy of the `finally`, continues to the
enclosing target.

### Explicit-Destruction Partial Moves

A linear value with a field moved out follows the rules of any other value. The
whole is needed again only once the field is written back, so its named
destructor cannot be called before that, and a path that leaves the value in
part has a fault: a hole where the rest would be destroyed, or an abandoned value
where the rest has no destructor. A projected linear field can use its own named
destructor. A `deinit`-receiver call on a part consumes that part's storage alone
and preserves its siblings'.

### Region Drops

Drop elaboration (`check_lifetimes/destructors.rs`) reads the structured body,
as upstream's `DestructorInsertion` reads `hlcf`, and so do the passes after it
up to `lower-lit`: field drops, copy elision, destructor and constructor naming
with the destructor calls, and the copy/move lowering, and the pre-elaboration
pipeline after them, the elaborator, and the post-elaboration pipeline; the VM
runs the body as it stands, and Pliron lowers its region ops to LLVM blocks.
Two walks of `check_lifetimes/region_walk.rs` give its facts: one forward walk
(`DropFacts`, in `register_loans.rs`) records the loan generations reaching
each op and block and the roots each op consumes through its operand registers
(`RegisterUses`), its rules `mojito_dialect::register_loan_lattice`'s, and one
backward walk (`walk_backward` over `DropLiveness`) gives variable liveness,
reporting each block's live-in, live-out, and raise channel, each region op's
live-in, and each `try`'s channels to a `BackwardRecorder`. A splice pass then
places each drop, nested regions first:

- after the op that is the value's last use, as in a block;
- at the entry of an `if` or `comptime if` arm that leaves out a value a
  sibling arm keeps (`destroyValuesAtEntryIfNeeded`). An `if` with elifs is
  unified per step, as `checkIfOp` does, each arm against the next condition
  region (or the else arm), so a condition region can open with drops; a
  `comptime if` is unified arm by arm against the arms after it, and what a
  step drops on the way on runs before each later arm's own drops;
- before a block's terminator, when the values it yields were the last use of
  an owner their register provenance retains.

A loop, a `comptime for`, and a `match` unify nothing (`checkLoopOp`,
`checkMatchOp`): their exits read their frame's sets. No block is added, so no
edge is split. The block-level liveness counts each op's register-loan uses as
the per-op replay does, so a register loaded in one region and consumed in
another (a read temporary loaded before a later conditional argument's branch)
keeps its owner live until the consuming call. Loan generations are joined
where paths meet and added to the liveness per point (`loan_extras`), never
folded into the walk's sets.

### Try Region Drops

The backward walk enters a `try` as `checkTryOp` walks it: the handler and
`else` from the `try`'s live-out, then the body from the `else`'s live-in, or
the live-out, under a frame whose leave set is the handler's live-in less its
error binding. Each part's live-in is taken as the `try` sees it, its
loan-generation owners added at the part's entry. The emitter copied each
`finally` before the exits that cross it (*Stage 5*), so every exit is an
ordinary terminator preceded by real ops:

- A raise naming the `try` — a `raise` statement's, or the one ending a
  raising call's error region, an operator's or subscript's whose dunder
  raises included — keeps live what the handler reads. A raise out of the
  function keeps nothing. A nested `try` a walk does not enter
  (`scan::raises_to_handler`) keeps live what the innermost enclosing
  handler reads. The error region's `if` destroys at its `then` arm's
  entry what the normal path keeps and the raise does not read, so a
  handler never observes a vacated slot, a value whose last use is the
  raising call dies after it on both paths, and an outer variable rebound
  in the body runs the overwritten value's destructor after the
  constructing call's error region, skipped exactly when that call raises.
- A `return` keeps nothing live; a `break`, `continue`, or `match` exit
  keeps live its frame's set. What the target does not read dies before the
  exit, in the part, after the `finally` copied there reads it.

The handler's unread error binding dies at the handler's entry, where the
caught error arrives. A `try` is no death point in its block: its parts end
what it uses. Per-op drops own every death, a return's and a raise's too.
`check-lifetimes`'s scan rejects a `mojito.destroy` of a slot some path
reaching it does not hold, ended there or never initialized
(`check_lifetimes/moves.rs`, upstream's `UninitializedValueScan`, which the
ops' verifiers's slot-end rule repeats over an artifact), so no pass may emit
one, and every slot's state at its end is static: a backend destroys it with no
drop flag. The rule is field sensitive, as upstream's `ValueSet`: a
`lit.load_consume`, `mojito.destroy`, `deinit` receiver call, or `move` capture
of a field or tuple element ends that part until a write to it, and a
`mojito.destroy`, or `deinit` receiver call that would
destroy an ended part is rejected. A `lit.ownership_mark_destroyed` destroys
nothing, so it ends a slot whatever parts are ended — the end of a `deinit`
body whose fields died singly. The same walk keeps the owned registers some
path has ended, as upstream's `ValueSet` holds an owned SSA value beside memory
values. `check_lifetimes::register_ends::RegisterEnds` built once per function,
answers which registers are owned and which operands end them. An owned
register is a fresh owned result or a region argument, of a type whose drop
runs code, that is not a borrowed pack: a `pop.array_create` or
`kgen.struct_create` with an element read shallowly (a `lit.ref_load`),
upstream's non-owned `VariadicPack` of references, which takes no element. It
ends at an operand that takes ownership of it (`RegisterEnds::consumed`): a
store, an argument an owned parameter or collector binds, a receiver its
`mojito.call_method` records as taken `var` or `deinit` with no retained place,
an owned pack's element, a storage's initial value, the storage or variant a
payload is taken out of, a variant's new payload, which it takes by move, a
keyword collector's argument (`var **kwargs` takes the operand at its slot, the
dictionary the call built or the one it forwards), a terminator carrying it out
of its region, or a `mojito.drop_reg`. A register a call passes as a
compile-time argument is a parameter value, upstream's attribute, and no owned
register; nor is a compile-time-only value (a parameter list, a trait, a type)
or a thin function value. Whether a type's drop runs code reads the struct's
`IsTriviallyDeinitable` row first, which an instance keeps after inlining its
destructor everywhere eliminated the member. A call binds its arguments through
the one `mojito_dialect::call_contract::CalleeSignature` resolver the register-loan
analysis reads too: a direct call's declaration (a struct name's `__init__`), a
method, operator, or subscript call's declaration or, through a bound, the
requirement it selects, and a call through a value's function type or its
resolved `__call__`. The scan rejects a second end on some path, and a read of
an owned register some path has ended, as `CheckLifetimes` rejects a use after
consumption. It takes an op's operands in their order
(`RegisterEnds::positions`), so a call may read a value and then take it, but
not take it and then read it. A temporary lowering stores in a hidden slot (a
destructured tuple's `$mat_r`, an immediately invoked closure's `$sc`, a call
result's `$call_result_tmp_r`) is read back from the slot (`lit.ref_load`),
never from the register the store consumed.

Iterator-driven loops also place an explicit drop at their common exhaustion or
`break` exit. A `return` cannot reach that block, so the emitter lists each
loop's current binding and iterator owners (`Emitter::loop_cleanups`) and keeps
each alive into the return's block (`lit.ownership_use`) after the return value
is evaluated; drop elaboration then ends them there, after any `finally` copied
before the return, which goes before the `lit.ownership_use` run (R828 moves
their death to the last `__next__`).

### Pre-Elaboration Pipeline

Upstream runs a pass pipeline on parametric IR after destructor insertion and
before the elaborator. Mojito's is
`mojito_dialect::transforms::pre_elaboration::PIPELINE`, an ordered list
over a program's `kgen.generator` ops: a pass nested on each generator, a
module pass (`eliminate-dead-symbols`) that may remove functions, as
upstream's module passes do, and the call-graph passes
(`remove-unused-params`, `inline-parametric`), which rewrite each
generator after its callees, reading them as the callees' own run of the
same pass left them, as MLIR's inliner walks the call graph. `docs/pre-elaboration-optimization-plan.md`
stages the passes that fill it. The list follows upstream's rounds as the
pinned compiler's `--mlir-timing` report shows them. Each of four rounds runs
`RemoveUnusedParams` and `EliminateDeadSymbols`, the second after an
`InlineParametric`; the first then runs `SROA`, `Mem2Reg`, and a
`Canonicalizer` on each generator, the second `SROA`, `Mem2Reg`, `SCCP`,
and a `Canonicalizer`, the third an `InlineParametric`, `SROA`, `Mem2Reg`,
and a `Canonicalizer`, and the fourth only `CSEPass`. So `PIPELINE` is
`remove-unused-params`, `eliminate-dead-symbols`, `sroa`, `mem-2-reg`,
`canonicalize`; `inline-parametric`, `remove-unused-params`,
`eliminate-dead-symbols`, `sroa`, `mem-2-reg`, `sccp`, `canonicalize`;
`remove-unused-params`, `eliminate-dead-symbols`, `inline-parametric`,
`sroa`, `mem-2-reg`, `canonicalize`; and `remove-unused-params`,
`eliminate-dead-symbols`, `cse` (R869, R787, R928, R926). `pass_names`
yields a pass that runs more than once once, and all of a pass's runs count
into one `--timings` span.

Upstream's parser passes a `read` argument of a register-passable type by
its `imm` convention, one SSA value from the generator on. `lower-lit`
already stores each by-value entry register into an allocation of its own
at the entry, which `mem-2-reg` promotes or `sroa` splits (a field read
then upstream's `kgen.struct.extract` of the value), so every read of the
argument is that one value, and no pass of its own is needed. So
`var s = x` then `s < x` compares one register with itself, which
`canonicalize` folds.

Before the pipeline, at both seams and whether or not the pipeline is on,
`lower-lit` (`dialect::transforms::lower_lit`, R837, R2874) lowers each body as
upstream's `LowerLIT` does, in its two phases: the op phase (`lowerLITOps`,
`dialect::transforms::lower_lit_ops`), then the type phase (`lowerLITTypes`,
`dialect::transforms::lower_lit_types`); each phase's unit tests pin its
printed module (`expected/` beside each). `dialect::transforms::lower_lit` runs
the two in order, numbering the type phase's registers after the op phase's: it
lowers a body's slots and places, each place's steps a chain of GEPs, offsets,
variant bitcasts, and rebinds from its slot's address as the emitter's
`place_address` computes it, and its references, reference bindings, and error
slots to their addresses (R3269). The op phase erases the lifetime-only
markers, as upstream's `LowerLIT` erases the LIT ownership ops after
`CheckLifetimes`: every `lit.ownership_use` (upstream's `lit.ownership.use`),
every `mojito.loans_establish`, and every `interiors.invalidate` (state
upstream keeps inside `CheckLifetimes`, with no op) goes, with its marker
register's type and span. Mojito's lifetime check is the ownership analysis
plus drop elaboration, which both read the markers, so they end right after
drop elaboration: the dialects' `lower-lit` runs over every program body,
`__toplevel__` included (`lower_lit_module`), and over each package body as its
finish begins (`lower_lit_pipeline`). Below it concrete verification and both
backends refuse any of the three. It erases `lit.ownership_mark_destroyed` too:
the exit `mark_destroyed` of a `deinit` parameter or pack whose parts drop
elaboration destroyed, which told the slot-end verifier and the passes before
it where the slot ended, and which concrete verification and both backends
refuse as well. No loan op defines a binding: a `ref` binding whose reads
lowering substitutes by its place (`ref r = x.a[i]`) still stores that place's
`mojito.ref_make` handle in its slot, as upstream's `lit.ref` is a value, and
the native backend addresses a place through the binding from the stored handle
with only the projections beyond the `mojito.ref_make` place. Its type phase
(`lowerLITTypes`) then lowers memory: each slot becomes a
`pop.stack_allocation`, `lit.var_decl` (`lit.var.decl`) placing it, each place
a GEP chain, each access a `pop.load` or `pop.store`, and each parameter an
entry register. Each value a slot holds begins at a
`pop.stack_alloc.lifetime.start` before the store defining it and dies at a
`pop.stack_alloc.lifetime.end` where drop elaboration ends the slot, as
`LowerLIT` lowers `CheckLifetimes`' `lit.var.lifetime.*`; the markers read and
write nothing, but carry the `ALLOCATES` and `FREES` effects so no pass drops
one, and each pass that erases, splits, or reuses an allocation (`mem-2-reg`,
`sroa`, `stack-reuse`) erases, splits, or reads its markers with it. So every
pass after `lower-lit`, the elaborator, and both backends read lowered memory.
The corpus spells no body the lowering cannot lower whole; one would keep its
slots, which the passes after it leave alone and the concrete pipelines lower
per instance.

`lower-lit` also writes each `mojito.scalar_truth` to `Bool`, the truthiness
test the emitter emits for a numeric scalar, a numeric literal, or a `Bool`, as
the `@always_inline("builtin")` `__bool__` body upstream inlines where it emits
the call (`truth_lowering`, `mojito_dialect::scalar_truth`): `SIMD.__bool__`'s
`pop.cmp ne` of the operand's `_mlir_value` against `Self(0)`'s, a `binary ne`,
and the `kgen.struct_create` of the `Bool` from that mask; a literal's test,
which upstream folds at compile time, as its `const`; and a `Bool`'s as a
`mojito.value_copy` of itself. A `Scalar[dtype]` whose `dtype` is symbolic
compares against `Self(0)` as `SIMD.__init__(IntLiteral)` writes it,
`#pop.int_literal_convert<0>` at the symbolic storage (a
`mojito.literal_materialize`), which each instance folds. Only a literal of a
symbolic value, whose `IntLiteral.__bool__` is a `#pop<int_literal_cmp>`
expression no op has a form for, stays in the template, and the elaborator
lowers it on each instance, beside its consuming pointer loads. Concrete
verification refuses `mojito.scalar_truth`, and neither backend runs one.

- **`eliminate-dead-symbols` runs in each round**
  (`transforms::eliminate_dead_symbols`,
  `crates/mojito-dialect/src/transforms/eliminate_dead_symbols.rs`, R778),
  upstream's `EliminateDeadSymbols`, which follows `RemoveUnusedParams` in each
  round. It removes the program's own functions and structs that no root
  reaches, each with its declaration (R834). Upstream's roots are the `export`
  symbols; Mojito's are `main`, `__toplevel__`, and the functions the
  compilation exports by name, `Compiler::with_exports`: a native caller that
  compiles a root by name (the scalar sweep's `compute`) exports it, which
  makes it a root of the elaboration too (`kgen::module::elaboration_roots`).
  `mojito opt` exports nothing. A live function makes live every symbol its
  body or declaration names, its overload family, and the functions nested in
  it; a live struct makes live every symbol its declaration names and all its
  methods, so the elaborator's lifecycle, display, hash, and trait-dispatch
  edges, which reach a method from its struct's type, stay live. The uses come
  from `SymbolTable`, MLIR's `SymbolTable::getSymbolUses`: every field that
  refers to a function or struct (a callee, a selected method or operator, a
  subscript or iterator target, a closure's function, a function constant, a
  compile-time application, a default's evaluator or conversion, a struct type
  or frozen struct value) encodes its spelling as a symbol reference
  (`mojito_symbol::symbol_ref`, MLIR's `SymbolRefAttr`). Every such field
  holds it as a typed `SymbolRef`, never a bare string, and
  `replace_symbol_uses` rewrites the references an op holds in place, as MLIR's
  `replaceAllSymbolUses` does. The walk over a module of `kgen.generator`s is
  the dialects' pass's (`transforms::generator_liveness`, R3259, R3388), over
  its ops. The walk visits the handles an op's attributes hold and looks up
  only those references (a type is walked once per table); a local, field, keyword,
  literal, or parameter binder that spells a symbol is no use (R835). The
  pass's `--timings` counters are `dead_functions`, `dead_instructions`, and
  `dead_structs`. `emit-mir` and `emit-dialect` therefore omit every dead
  program function and struct.
- **`canonicalize` runs next** (`transforms::canonicalize`,
  `crates/mojito-dialect/src/transforms/canonicalize.rs`, R779), upstream's
  `Canonicalizer` (MLIR's `canonicalize`), which upstream runs after
  `EliminateDeadSymbols`, `SROA`, and `Mem2Reg`. It first replaces each op its
  fold (over `mojito_dialect::fold::rules`'s rules) folds over operands defined
  once by a folded `const` (`ParamKey::is_folded`) by that `const`, repeating until
  nothing folds (R842), as MLIR's greedy driver applies a `fold` that returns an
  attribute; a result may have several definitions, but every operand has one,
  so each read sees its constant. A built-in comparison of one int-like
  register (`Int`, `UInt`, `Bool`, or an integral or `bool` vector) with itself
  folds whatever it holds, `lt`, `gt`, and `ne` to `False` and `le`, `ge`, and
  `eq` to `True`, splat across a mask, as upstream's `foldSIMDCmp` folds
  `cmp(x, x)`; a float comparison stays, for NaN (R1076,
  `tests/dialect_passes/canonicalize/self_comparison.mlir`). The replacement is
  `sccp`'s own (`crates/mojito-dialect/src/transforms/fold_utils.rs`, as MLIR's
  `OperationFolder` serves `SCCP` and the greedy driver alike), so upstream's
  first round folds constant operators with no `SCCP` in it, and Mojito's first
  `canonicalize` folds what straight-line constants decide. Before each pattern
  round, and again after erasure, `fold::materialize_constants` moves every
  `const` to its insertion region's entry, one per value (value, result type,
  and a parameter expression's identity), and erases the rest, their reads
  renamed, as the greedy driver's `insertKnownConstant` and the folder's
  `getOrCreateConstant` leave every constant at the entry of the isolated
  region, uniqued (R1256): the insertion region is the innermost `comptime if`
  arm or `comptime for` region holding it, as a fold interface's
  `shouldMaterializeInto` claims each such region, or else the body (R3000: the
  pin keeps `s += 7` in a `comptime if` arm beside the same statement outside
  it with two constants `7`, where a runtime `if` arm shares the one outside).
  Only a `const` whose register has one definition and holds a
  `TypeDeclInfo::copy_is_identity` value takes part; any other stays where it
  is (`tests/dialect_passes/canonicalize/constants_uniqued_at_entry.mlir`). On
  a structured body it then applies upstream's `hlcf` canonicalization patterns
  (`HLCFOpsCanonicalizers.cpp`, in
  `crates/mojito-dialect/src/hlcf/canonicalizers.rs`, R879), innermost regions
  first and alternating with the folding until no pattern applies, as the
  greedy driver's worklist does: `RemoveStaticCondition` splices the arm an
  `if` on a constant takes (an elif whose condition region is trivial, holding
  only an `if.elifcond.yield` that carries no values, is decided or promoted to
  the `if`'s condition, and a non-trivial one fails the pattern, as upstream's
  `matchTrivialConstantElifCond` and `promoteElifArmToIf` fail on carried
  values; so no region it splices takes arguments, and a dropped elif's
  arguments are erased with it,
  `tests/dialect_passes/canonicalize/static_condition_elif_carrying_values_kept.mlir`),
  `ConditionPropagation` reads the condition inside an arm of an `if` without
  elifs as a constant, which the next round materializes at the entry,
  `HoistUnconditionalReturn` hoists one `return`, `break`, or `continue` every
  arm ends in after a new `if` the arms yield to, `HoistConditionalReturn`
  moves the rest of the block into the one arm that yields when the others
  `return` or `break` (climbing out through enclosing `if`s without elifs, as
  `findParentTermOp` does), `HoistYieldResults` replaces a result all
  bare-yield arms yield alike, or a `Bool` true/false pair by the condition,
  and erases an `if` left unread with its elif condition regions, as upstream
  does (the pin skips a call in such a condition), `RemoveUnusedResults` drops
  unread results, an `if.elifcond.yield` operand that neither its elif's arm
  nor the region after it (the next elif's condition, or the else) reads goes,
  with the argument it defines in each, as upstream's canonicalizer drops an
  unused `hlcf.if.elifcond` operand, so the `uninitmem` constant `mem-2-reg`
  carries into an elif no arm reads dies with it
  (`tests/dialect_passes/canonicalize/elif_unused_operands.mlir`),
  `EmptyIfToSelect` turns an `if` without elifs whose arms hold only their
  `yield` into one `pop.select` per result and removes it, `IfToSelect` does so
  for an `if` of one result whose arms each hold at most one pure op (`isPure`:
  speculatable, not `kgen.variant.get`) yielding it, hoisting those ops before
  the `pop.select` (R2078), `IfYieldSelect` turns a result of an elif-free `if`
  whose arms both yield a value defined once outside the `if` into a
  `pop.select` after the `if`, which keeps its effects without that result (the
  three patterns select only a result `TypeDeclInfo::copy_is_identity` accepts,
  the type `pop.select` carries, and read the condition's `!kgen.scalar<bool>`
  storage through a `field.get _mlir_value` of a `Bool`, or
  `pop.cast_from_builtin` of an `i1`, as `_select_register_value` spells it; an
  `if` with elifs keeps its branch, as at the pin,
  `tests/dialect_passes/canonicalize/empty_if_to_select*.mlir`,
  `if_to_select*.mir`, `if_yield_select*.mir`; none folds a raising op's error
  region, whose `if` hands its error on, `error_region_kept.mir`),
  `RemoveDeadLoop` removes a loop whose body only breaks, its results replaced
  by the values the break carries and its arguments by its operands,
  `RemoveUnusedLoopResults` drops an unread loop result with its operand of
  every break that leaves the loop, `RemoveUnusedLoopArgs` drops an unread loop
  argument with its operand and its value in every continue that resumes the
  loop, their `try` counterparts drop an unread `try` result with its operand
  of every handler's and the `else`'s (or, without one, the body's)
  `lit.try_yield`, and an unread handler or `else` argument with its value of
  every `lit.try_raise` naming the handler or of the body's `lit.try_yield`, as
  the pin's cleaned `try` carries no value its caller leaves unread (R2992),
  and `ComptimeIfOp::canonicalize` erases a trivial `comptime if`
  (`checkTrivialBlocks`) and decides one on a constant `Bool`, hoisting its
  live arm's ops up to a `comptime for` and keeping the op as a parameter scope
  with an `unreachable` dead arm when they do not all hoist. A bare live arm
  ending in a yield replaces the op by its values, and one ending in an exit
  (`return`, `break`, `continue`, a raise, or `unreachable`) replaces the op
  and the rest of its block, also when the parametric splice already purged the
  dead arm. Each pattern has its own `--timings` counter
  (`removed_static_conditions`, `propagated_conditions`,
  `hoisted_unconditional_exits`, `hoisted_conditional_returns`,
  `hoisted_yield_results`, `removed_unused_results`, `empty_ifs_to_selects`,
  `ifs_to_selects`, `if_yield_selects`, `removed_dead_loops`,
  `removed_unused_loop_results`, `removed_unused_loop_args`,
  `removed_unused_try_results`, `removed_unused_try_args`,
  `folded_comptime_ifs`). Every body is structured, so these patterns are the
  production path, as Mojo has no `cf` dialect. It then folds each
  `mojito.value_copy`, and each `mojito.value_move` naming no constructor
  (R2057), that is the identity to its operand (R780, the op's fold returning
  an operand, as MLIR's does): when source and destination are typed alike by a
  type `TypeDeclInfo::copy_is_identity` accepts, the copy is removed and every
  reader names the source, chains resolved to their root. That is a value held
  whole in one register on both backends (`TypeDeclInfo::copy_is_identity`: a
  scalar, pointer, `None`, or one SIMD lane), or a register-passable trivial
  one, which upstream's parser loads into an SSA value its copies are: a
  compiler-known type upstream declares `TrivialRegisterPassable`
  (`AstType::trivially_register_passable_leaf`: vector SIMD, `StringLiteral`),
  or a struct declaring it unconditionally with no `__copyinit__` or `__del__`
  and only such fields; a tuple is not one, as upstream's is not. Upstream's
  `kgen.struct` folds join it: a `mojito.field_get` of a `kgen.struct_create`
  result is its operand at the field's declaration position
  (`StructExtractOp::fold`), and a `kgen.struct_create` whose operands are the
  fields of one value of its type, read in order by extracts, is that value
  (`foldTrivialStructCopy`): for a value `copy_is_identity` accepts, however
  often it and the extracts are read, as upstream's SSA fold replaces each
  re-creation, and for any other only when the extracts, each read only there,
  are its only readers, since a reader may consume it. Upstream's `pop` folds
  returning an operand join them too: an integer `binary add` with a zero
  operand, or `binary sub` of zero, is the other operand (`0 + x` is `x`), a
  `pop.cast` to its operand's own type is the operand, and a `pop.simd_splat`
  splatting one value already of the result's type is that value (R2057). Over
  constants, a `kgen.struct_create` or `pop.array_create` all of whose operands
  are constants is the struct or `#pop.array` constant (`StructCreateOp::fold`,
  `ArrayCreateOp::fold`), a `mojito.field_get` of a struct constant is its
  field's constant (`StructExtractOp::fold`), and a `pop.array_get` of an array
  constant at a closed index is its element's (`ArrayGetOp::fold`), each only
  of a value whose copy and destruction run no code
  (`mojito_dialect::fold::rules`); such an aggregate constant is a folded one
  (`ParamKey::is_folded`), so `sccp` tracks it too, and a materialized comptime
  table reaches its slot as one constant
  (`tests/dialect_passes/canonicalize/aggregate_constants.mlir`). A `pop.select`
  of two equal cases, or on a constant condition, is the case it picks, as
  `arith.select` folds, and a constant `Bool`'s `_mlir_value` is its one `bool`
  lane, so an inlined `pick(True, a, b)` over a selecting `if` still folds to
  `a`. The shape of an inlined `SIMD` comparison dunder folds the same way:
  `pop.simd.reduce` of one lane is that lane, `pop.cmp ne m, False` (or `eq m,
  True`) over `bool` lanes is `m`, as `arith.cmpi` folds over `i1`, a constant
  `bool` lane is a `const`, and a host scalar's comparison that only the
  `kgen.struct_create` of a `Bool` reads is retyped `Bool` and replaces the
  creation, so an inlined `__bool__` of an `Int` is one `pop` op again
  (`tests/dialect_passes/canonicalize/simd_comparison_mask.mlir`).
  `HoistYieldResults` skips a result nothing reads, which `RemoveUnusedResults`
  removes, so the two never trade one rewrite forever
  (`hoist_yield_unread_result.mir`). Only a result with one definition whose
  source has at most one is forwarded, so the source's definition dominates
  every reader. A register-passable trivial source may gain readers, since a
  register is a value no reader writes (R930: an owned parameter's callee copies
  it, see the CSE paragraph); any other forwarded source (an extracted field)
  only when the fold is its sole reader, since a reader may consume it. The
  forwarding repeats until nothing forwards, as the greedy driver folds to a
  fixpoint, so a struct copy whose fields were copies folds once they are
  forwarded; when anything forwarded, the constant folding and `hlcf` patterns
  run again, so a comparison of two copies of one value folds in the same run. A
  `lit.ref_load` result is the place's value at the read: a backend may alias it
  to the place only for a type whose copy is not the identity, while nothing
  writes the place before the register's last reader. Next it folds each known
  callee (R1098), KGEN's `CallParamOp::canonicalize` and, for a closure of no
  captures, `CallIndirectOp::canonicalize`: a `kgen.call_indirect` whose callee
  register is defined once by `const function(f)` (an inlined callable binder's
  read) or by a capture-free `mojito.closure_make` of `f` becomes a `kgen.call`
  of `f`, when `f` declares no compile-time parameters or collectors and its
  signature is the callee's function type
  (`tests/dialect_passes/canonicalize/indirect_known_callee.mlir`). So round 2's
  fold hands round 3's `inline-parametric` a direct call, and an inlined
  `apply[double]` inlines a `nodebug` `double` too. A closure of reference
  captures folds the same way, as `CallIndirectOp::canonicalize` prepends a
  `create_closure`'s captures: each captured place is a `mojito.ref_make` before
  the call, passed as a leading operand with a `capture_accesses` entry its
  parameter's declared type decides (`CalleeSignature`'s `Input::writes`), as a direct
  call of a storage-less nested body passes it. Its `mojito.drop_reg`, when its
  last reader, goes with it, since a closure of references destroys nothing. A
  method is never the target: a capture-list `def` or a lambda with storage is
  that storage struct as a value, never a `mojito.closure_make` (the verifier
  refuses one of a receiver-taking target), so a call through it is already the
  storage's `__call__` method call, which an inlined callable binder hands on as
  it is, while a function an inlined callee's run-time `def(...) thin` parameter
  binds is the `const function` this fold reaches
  (`tests/dialect_passes/inline-parametric/lowered_function_value_arguments.mlir`). A closure stored in a slot reaches the fold once `mem-2-reg` promotes the
  slot through the call. Then, until nothing changes, it erases each op whose
  results nothing reads and that `effects::would_be_trivially_dead` finds free
  of effects but reading (MLIR's `wouldOpBeTriviallyDead`): constants, literal
  materialization, layout and name queries, borrows, field and reference reads,
  plain place reads, variant tests and payload reads, SIMD value operations, a
  built-in operator or `pop` op over register-passable storage (`effects` over
  the register types; upstream's `index` and `pop` ops, R3003), and a value
  `rebind`, before any instance judges it (`kgen.rebind`). A possible trap is
  no memory effect, so a dead division or remainder goes too, as at the pin
  (R3004). A lifetime marker's effect falls on each allocation it names, as
  upstream's `getEffects` adds one per operand, so a marker naming none (one
  `sroa` leaves of a zero-field allocation, or `mem-2-reg` of a promoted one)
  has none and goes too. As in MLIR, anything not declared free of effects
  stays: a copy that is not the identity (it may run `__copyinit__`, which only
  an instance decides), a move, any other operator (a dunder call per
  instance), a call, every drop, consume, and ownership mark (none of which
  defines a result), and every loan or interior marker. A register's read count
  is every register its op names but its own results, so an operand no
  enumeration classifies keeps its definition. An erased result loses its type
  and span; registers are not renumbered. Erasure can empty an arm, so the
  `hlcf` patterns and erasure repeat until neither changes anything. Upstream's
  `LoadOp::canonicalize` joins the forwarding: a `pop.load` whose previous op
  is a `pop.store` through the same pointer register is the value stored, when
  the load's result and the value each have one definition and one type,
  whatever the type owns, since the load reads back the bytes the store wrote
  (R2995, `tests/dialect_passes/canonicalize/store_load_forward.mlir`). An
  erased op can leave a load right after a store, so the whole sequence above
  repeats while erasure exposes such a pair, as the greedy driver's worklist
  revisits an op whose neighbor it erased. Before any of it, a
  `kgen.param_assert` whose condition is the constant `True` goes, as
  upstream's `ParamAssertOp::canonicalize` erases a `kgen.param.assert` that
  holds, so no checked assertion an inlined body leaves splits a store from its
  load; a false one stays for the elaborator (`true_assert_erased.mir`).
  Upstream's `StoreOp::canonicalize` erases a `pop.store` of a value whose type
  is recursively empty (a zero-size array, or a struct of such fields) or of an
  uninitialized constant (R2996). The function's error slot counts as read once
  per raise out of the function , as it is upstream's error argument, so its
  allocation outlives the erasure of every store into it. Its `--timings`
  counters are `folded_constants`, `forwarded_copies`, `folded_callees`, and
  `erased_instructions`. The lowering through the dialects runs the last
  `canonicalize` of each concrete pipeline over its `kgen.func` ops instead
  (`mojito_dialect::transforms::canonicalize`, R3228 and R3229), with the same
  patterns in the same order. A `lit.ref_to_pointer` that reads a conversion
  `forward` folds to a value of another type becomes the
  `mojito.converted_pointer` of the same address it then is
  (`retype_reference_readers`), as upstream's `LowerLIT` lowers
  `lit.ref.to_pointer` to its operand, so the chain forwards as the emitter's
  one `mojito.pointer_convert` does. A fold to a value of another type stays
  only where a control-flow edge carries the result and the edge's rule tells
  the two types apart (`hlcf::interfaces::alike_along_edge`: identity once
  origins are erased, as upstream compares the types `LowerLIT` leaves). The
  one such fold the corpus reaches is the emitter's carried rule: a reference
  made mutable that a region exit carries.
- **`inline-parametric` opens the second round and runs again in the third**
  (`transforms::inline_parametric`,
  `crates/mojito-dialect/src/transforms/inline_parametric.rs`, R784),
  upstream's `InlineParametric`. It follows the callees whose declaration's
  `InlineLevel` is `NoDebug`, `Builtin`, or `Always`
  (`is_inlined_before_elaboration`), and replaces a call to one with the
  callee's finished body, drops already inserted. It inlines a `nodebug` or
  `builtin` callee at any size, as the pin inlines it, and a plain
  `@always_inline` callee only while its body's `inline_cost` is below
  `INLINE_SIZE_BOUND` (32): upstream's `getNumOperations` over the body its
  nested pipeline cleaned, less the three operations every body holds there,
  calibrated on probe bodies. Each operation costs one, an allocation, a GEP, a
  load, and a store included, and each constant once by its value; a pointer
  conversion or bitcast is free, and so is the `kgen.struct_create` or
  `mojito.field_get` of a `@__transparent_wrapper` struct (an `Int` from its
  storage), which upstream's `LowerLIT` replaces by its one field
  (`SingletonTypeHelper`, `Declarations::transparent_wrapper`); any other
  struct of one field stays a `!kgen.struct` there, so its creation and field
  read cost one each (R3001: `raise E(x)` over a `@fieldwise_init` register-
  passable `E` of one `Int` costs 8, and 7 when `E` carries the decorator, as
  at the pin); a `kgen.source_loc` and the field reads of its `(line, column,
  file)` tuple are free, as upstream's op gives the three as results and the
  pin's count leaves it out beyond each `Int` field's `pop.cast_from_builtin`
  (R2991: an undecorated `g` of n `s += x` over `var s = 1` returning
  `call_location().line()` inlines up to n = 43, and `loc.line() +
  loc.column()` up to 41, as at the pin); an `if` costs one plus one per `elif`
  and one per arm's terminator (a yield, `break`, or raise to a handler), a
  `comptime if` one plus one per arm's terminator, a runtime loop one and each
  reached `continue` one (the private `structured_back_edges` counts them), a
  `comptime for` one and its body, terminator and reached `continue`s included,
  five times (`COMPTIME_FOR_ITERATIONS`), as the pin weighs a body elaboration
  has not unrolled, each `comptime` region's constants priced in a scope of
  their own (R3000: an empty `comptime for` costs 21 and each `s += x` in it
  five, whatever the sequence; `comptime if k == 1: s += x` costs four), a
  `try` four beside its parts, a raising call four beyond its call and the `if`
  on its flag with its two terminators and one more when the body reads its
  result (`RAISING_CALL_COST`: the `ByRefError` upstream's throwing call passes
  and the error flag it gives, and the success path's read of its result),
  storing a call's memory-only result into an error slot nothing, as the call
  writes it in place through its `ByRefResult`, but for an error a raise edge
  converts, which upstream builds and then stores; each raise out of the
  function one, its `hlcf.return %true`, the function's error slot nothing, as
  it is upstream's error argument, a raising body returning a value one more
  for its `ByRefResult` store, and the `true` and `false` flags its exits
  return what `HoistConditionalReturn` and `IfYieldSelect` leave of them (none
  for one raise ending an arm of an `if` in the body, one for more, both for a
  raise anywhere else), and a raising body with no such raise two (R2996: `if x
  < 0: raise mk()` over a `@no_inline` `mk() -> Error` inlines up to m = 24, as
  at the pin; a `while` loop with a `break` or a `continue` in an `if` up to 19
  and 17); an allocation whose address escapes the body costs each
  `pop.stack_alloc.lifetime.start` over it one (`LIFETIME_START_COST`), which
  `lower-memory` places before each definition (`lit.ref_store`) of the slot it
  lowers, so a reassignment costs one and an update in place through an inlined
  `mut self` method none (R2998: `var y = x`, `s += h(y)`, `y = s`, `s += h(y)`
  over a `@no_inline` `h(ref x: Int)` prices 11, as at the pin, and `y += 1` in
  place of `y = s` adds only its operations), and each
  `pop.stack_alloc.lifetime.end` over it one (`LIFETIME_END_COST`), which
  `lower-memory` places after each whole destruction of the slot and each move
  out of it, as drop elaboration places them: one death ends whatever value
  reaches it, as `CheckLifetimes` ends the variable, so overwriting `y` in both
  arms of an `if` ends the old value once before the `if`, and reading it in
  one arm only ends it in each (R3006: `var y = x`, `s += h(y)`, `if x > 0: y =
  s` `else: y = x`, `s += h(y)` prices 18, and `if x > 0: s += h(y)` after `var
  y = x` 12, as at the pin); a marker op costs one however many allocations it
  names, each operand a call passes to a `var` parameter or receiver
  (`owned_operands`, by the callee's contract) four beyond its value
  (`OWNED_TEMPORARY_COST`), the temporary upstream's caller passes it in
  `owned_in_mem` with its store and lifetime markers, three when the operand is
  a call's memory-only result, which that call writes in place, and, in an
  elaborated body (`Admission::Automatic`), nothing for a register-passable
  one, as `LowerArgConventions` passes it as the value and `Mem2Reg` promotes
  the temporary (R3007: over a `@no_inline` `take(var a: Int)`, `s += take(x)`
  prices 6, `take2(x, x)` 10, and `P(x).eat()` over a `var self` method 6, as
  at the pin), and nothing for one `owned_in_memory` keeps in memory, whose
  explicit temporary (allocation, store, and lifetime markers) the body prices
  as its own ops, a call's `VariadicPack` three plus two for a nonempty
  `!lit.ref.pack` (`VARIADIC_PACK_COST`, `PACK_ELEMENTS_COST`), and its
  `VariadicList` constructor eight (`VARIADIC_LIST_COST`), an empty list's
  array slot and the store into it nothing, as upstream passes a null constant
  (R2994: `s += g(x)` over a `*xs: Int` `g` and m `s += x` inlines up to m = 7,
  and over a `*xs: *Ts` `g` up to 20, as at the pin; R2993: `try: s += h(x)`
  over a raising `@no_inline` `h` and m `s += x` inlines up to m = 16, and `s
  += h(x)` in a body raising `h`'s own error type up to m = 20, as at the pin;
  R2057: a plain `fsum[k]` of n `s += x` over `var s = 0` inlines up to n = 32
  and over `var s = 1` up to 30, and a `leaf` of n `sink(W(x + i))` up to 8,
  each as at the pin). Before elaboration, a body is priced right after its own
  splices, as the pin's `InlineParametric` measures it before the round's
  cleanup. Each splice pushes a `FreshSplice` onto the caller's fresh splices,
  which `mem-2-reg` clears and which an artifact does not carry, so a package
  callee read at its own first run brings its own. A record names registers the
  body's count does not count: nothing counts a body's registers while one
  lives. The dialects' `inline-parametric` keeps the same record,
  `FreshSplice<Value>`, pass-local over the values of the generators it
  rewrites (`InlineParametricRun::fresh`,
  `transforms::inline_cost::fresh_splice`), and its price reads it as the
  emitter's does; the record's assembly, weights, and binder rule are shared
  (`mojito_dialect::inline_cost::{fresh_splice, fresh_surcharge,
  SymbolicReads}`). A record carries what the splice costs uncleaned beyond its
  ops here, and the caller's addresses the spliced code touched (loaded or
  stored through) or dropped, and the caller's allocations of a
  register-passable initializer result it built, whether the spliced code leaves
  an operation, whether that result stays a `!kgen.struct` (not a
  `@__transparent_wrapper`), and the constants the code holds. `inline_cost`
  then charges each splice a weight (`fresh_surcharge`, R3019), first rule
  matching: a `None`-returning callee's splice one; one with a surcharge one;
  one otherwise leaving an operation nothing (a concrete `Bool`'s `~b`, `a &
  b`); one building an opaque register-passable result one (`V(x)`); and a pure
  forward (`W(x)`, `Bool(mlir_value=..)`, `b.__bool__()`) one, or nothing beside
  a splice with a surcharge or a constant. Each copy of a constant the splices
  left beyond the first costs one, as each uncleaned splice holds its own
  (`sinkb(~mkb(x))` 3 and twice 7 at the pin). Before elaboration, at either
  round and cleaned or not, a body returning a value costs one less (`return x`
  -1 at the pin, `pass` 0; `sinkf(W(x).v)` then `sinkf(x * x)` 10, one below its
  `None`-returning twin), and a `comptime assert` whose condition still names a
  parameter one, the `kgen.param.assert` elaboration alone resolves
  (`splice::open_condition`: a generic `M[k]` asserting `k < 3` and `k < 4` is
  kept from one `sinkf` fewer than asserting `k < 3` alone, `k < 5` too from
  two fewer). The R2057 `f[k]` twins hold one such assert and return a value,
  so the two cancel there. Beside the weight comes each splice's surcharge: its
  callee's own fresh splices' surcharges, but not their weights (R3015:
  `W(W(a).v).v` over a `builtin` callee costs what one `W` does at the pin),
  except one per splice of a `None`-returning callee into a callee itself
  returning `None`, which the pin counts as a further top-level splice (R3018:
  a `nodebug` `ncas(a)` calling a `nodebug` `cas[1](a)` that holds one
  `comptime assert` costs 3, one more than `cas[1](a)`); what rebinding a
  generic callee's parameters costs (`splice::binder_rebinds`), read per
  parameter: one per binder that a value the body reads, or a compile-time
  value an operation carries (a `comptime assert`'s condition, a constant, a
  fast-math flag, reached by the emitter's attribute walk), names; one per
  entry parameter so typed that an operation reads (not a terminator); and one
  when it returns such a value it computed rather than a parameter it passes
  through, a rule read off program-defined twins whose upstream operation is
  not yet known (R3017, over `[dt: DType]`: `return a` costs one more than its
  `Float64` twin, `pop.neg` of `a` three, `pop.mul` of `a` and `b` four,
  `pop.cmp` of `a` and `b` to a `Scalar[DType.bool]` three, and each over `[dt,
  w: SIMDLength]` one more, which is what `SIMD`'s own members cost; R3018:
  `sinkf(x.fma(x, x))` 12, whose `pop.fma` carries the `flag` binder); and one
  per value the callee computes and stores through a parameter's address.
  `builtin` callees and initializers pay their rebinding too, but an
  initializer's store through its `out self` only reads the value it builds
  (R3015: a generic `GW[dt]`'s `builtin` initializer costs one more than its
  `Float64` twin, `builtin` `gid[dt]` one more than its concrete twin). A `not`
  costs two, the `pop.simd.xor` with `true` a spliced `Bool.__invert__` holds
  (R3017: `sinkb(not b)` and `sinkb(~b)` cost the same at the pin). A `comptime
  assert` the splice closed, folded or not, costs one, as the pin's simplifier
  folds it and only the canonicalizer erases it, but for one standing for a
  `pop` verifier (R3018: `sinkf(min(x, x))` 10, whose assert closes to an
  unfolded `DType.__eq__` application); a variable whose address only a splice
  took and dropped, promotable as it stands, costs nothing, nor do its loads
  and stores (`splice::untouched_slots`). Neither does a register-passable
  initializer result a splice built, nor its field addresses, loads, and
  stores, unless the body passes an address of it on
  (`splice::register_results`): upstream builds such an initializer's `out
  self` as the value it returns, so `sinkf(W(x).v)` over a
  `@__transparent_wrapper` `W` costs one at the pin, the splice's own count,
  where the slot Mojito keeps would cost six (R3015; the slot itself is R3020).
  Calibrated on the M/H harness, a concrete `H` beneath a generic `M[k]` whose
  instance names which run admitted `H` (R3009: `var s = x; s += x` over
  `Float64` costs 22, `sinkf(x * x)` 9, `var s = x; nop(s)` 0, `return g5(x)`
  over a generic `nodebug` `a * a` 11, each as at the pin). The splice
  (`transforms/inlining_utils.rs`, upstream's `inlineGeneratorCall`) binds each
  entry register of the callee as `parameter_bindings_of` passes its parameter:
  a by-value one to the operand, a by-address one to the address the operand
  holds, an owned operand at a by-address parameter to a fresh caller
  allocation it is stored into, and an initializer's `out self` to the caller's
  allocation for the result, which the call's register loads past the body. A
  resolved `mojito.call_method` and a checked subscript read or store are
  spliced as the direct `kgen.call` each is, the receiver operand 0
  (`splice::direct_call`); a `kgen.call_indirect` stays, `canonicalize` having
  made a call through a known closure direct first. The body sits in a loop
  labeled `INLINED_CF_SCOPE`, whose returns, and raises when the call has an
  error edge, break it; the callee's error allocation becomes the call's
  raise-edge storage, and a raising callee called with no edge stays. When the
  call's error region (the `if` on its flag) directly follows it, no other op
  reads the flag, and the region leaves by its own raise alone, naming no `try`
  of the body, each raise of the body takes a copy of the region in place
  (`inlining_utils.rs`'s `ErrorRegion`), branching to the handler of the
  caller's `try` or raising out of the caller from inside the scope, so the
  scope carries no flag and keeps one exit (R2992). A scope with a single exit
  is folded into its caller at once (`simplify_cf::fold_inlined_scopes`),
  before and after elaboration, as upstream's inliners apply `foldTrivialLoop`
  to each scope `inlineRegion` reports single-exit, so the round's
  `canonicalize` folds a value the callee builds and the caller takes apart.
  The callee's compile-time parameters, its own and its struct's, are bound
  first (`instantiated`), as upstream substitutes the call's parameter
  application through MLIR's `AttrTypeReplacer`: an argument over the caller's
  binders stays symbolic for the elaborator, a value argument that is a
  binder's own reference, the binder in scope in the caller (a member of the
  callee's struct: its own and its struct's binders, `caller_scope`), binds it
  to itself, so a `SIMD` member's first run splices its sibling members on
  `Self`, its own `Self(mlir_value=..)` initializer, and calls on `Self._Mask`
  (`SIMD[ DType.bool, Self.length]`), as the pin's does (R3017), a read of a
  value binder (`Self.k` included) becomes its argument as a constant, a
  callable value binder binds to the function symbol the call's instantiated
  arguments carry, and a construction of a bound type binder is the bound
  type's own (`initializers::construct`, whose `T(copy=x)` of an addressed
  source loads it with `pop.load`). What only computed a spliced call's
  compile-time argument registers goes with the call, as those arguments are
  attributes at the pin. After a splice each resolved method call is made
  direct (`call_resolved_methods`), and then each copy, move, drop, and storage
  destroy the binding makes concrete, a reference result's copy among them,
  names its constructor or destructor and is lowered to its call (the dialects'
  `name_spliced_lifecycles`). A callee `remove-unused-params` reduced is
  spliced as the generator without its removed arguments. A call stays a call
  when its callee keeps its slots, when its compile-time binding keeps it (a
  value only the elaborator folds, a type still naming a bound pack, or a
  callable bound to a closure), when it passes a reference where the callee
  takes the parameter by value, and when the callee raises a type the caller's
  storage does not hold. Every inlined register takes the call's span; every
  inlined op keeps its own location inside the call's frame when the callee is
  plain `@always_inline`, and takes the call's location, which is what
  `nodebug` asks for, when it is `nodebug` or `builtin` (`inline_locations`); a
  `kgen.source_loc`'s own call-site chain follows the same rule
  (`extend_source_locations`). A callee on a cycle of followed calls is never
  inlined: at the program seam the cycles are the strongly connected components
  of the program's followed calls, and at the package seam
  `HeldBodies::on_cycle` decides one from each body's edges after its drop
  elaboration and `lower-lit`, memoized by row. Nor is a callee whose followed
  calls reach such a cycle (`Cycles::Reached`), as the pin keeps a `nodebug`
  callee that calls one (R924): `bottom_up_order`'s reaching set marks each
  component that is cyclic or calls into a marked one as it pops, and at the
  package seam `HeldBodies::reaches_cycle` walks the pass's own followed calls.
  `remove-unused-params` still refuses only a callee on a cycle.
- **`sroa` runs before each round's `mem-2-reg`** (`transforms::sroa`,
  `crates/mojito-dialect/src/transforms/sroa.rs`, R928, R2868), upstream's
  `SROA.cpp`. A struct allocation (`ReplaceStructs`) splits into one allocation
  per field when every user is a `kgen.struct.gep`, a `pop.load`, or a
  `pop.store` of the struct's type through it; each GEP becomes its field's
  allocation, a store one extraction and one store per field, and a load one
  load per field its users extract, with a `kgen.struct_create` of every
  field's load for any other user. A struct of a generic body splits as its
  declaration lays its fields out at its arguments
  (`TypeDeclInfo::struct_gep_fields`), and a struct of one field into that
  field, as upstream's splits it, or as `LowerLIT` has already replaced a
  `@__transparent_wrapper` struct by it (`SingletonTypeHelper.h`). A struct
  whose field list its arguments leave open (`Tuple[*Ts]`), a runtime pack, and
  a struct a field of which would name a parameter `remove-unused-params`
  removed stay whole. A `!pop.array` allocation of at most 256 elements
  (`ReplaceArray`) splits when its users are loads, stores, and constant
  in-bounds `pop.array.gep`s with safe users. Any other allocation folds each
  bitcast round trip through it (`ReplaceStack`'s `foldRoundTrips`), so
  `mem-2-reg` can promote it: a chain of reference casts and bitcasts back to
  the allocation's own pointer type, origins aside, is the allocation whatever
  then uses it, as `LowerLIT` makes each reference cast its operand, and a load
  or store through a `Pointer` the chain reaches accesses its one
  `!kgen.pointer` field (R2057). The pass repeats until nothing splits, at most
  ten rounds (upstream's `loopLimit`), so a nested struct splits a level a
  round. Which parts a type splits into is `shape`, which the dialects' copy
  reads too: the lowering through the dialects runs both of the concrete
  pipelines' `sroa`s over its `kgen.func` ops instead
  (`mojito_dialect::transforms::sroa`, R3232), which walks the use lists in
  preorder and names what it makes in source order.
- **`mem-2-reg` runs before each round's `canonicalize`**
  (`transforms::mem_2_reg`, `crates/mojito-dialect/src/transforms/mem_2_reg.rs`, R787, R2868), upstream's
  `Mem2Reg.cpp`. An allocation is promoted when every user is a
  `pop.load` through it or a `pop.store` through it of a value other than
  its address, each of the allocation's type as `LowerLIT` makes it
  (`kgen::param::order::same_lowered`), and each stored value defined once. The
  walk (`Promoter`) is upstream's `processRegion` over `hlcf`: one scoped
  walk, each region a scope, in which the allocation holds nothing, a
  store binds its current value, and each use of a load reads that value
  instead (`replaceAllUsesWith`), or an `uninitmem` constant
  (`Constant::uninit_mem`, upstream's `currValueOrUndef`) where it holds
  nothing, which the VM reads as uninitialized storage and the native
  backend as `llvm.undef`. A store inside a region op makes the allocation
  variant across each op between the store and the allocation's own
  region (`userCrossesFunctionCFG`'s `enclosingNodes`), and the walk
  carries the value through the op's region arguments, init operands, and
  results, each region terminator appending the current values its target
  needs (`insertVariants`). Its `--timings` counters are
  `promoted_allocations` and `erased_allocation_instructions`.
  The lowering through the dialects runs the last `mem-2-reg` of both
  concrete pipelines over its `kgen.func` ops instead
  (`mojito_dialect::transforms::mem_2_reg`, R3231), which finds the edges
  to carry a value along from upstream's `CFGAnalysis`
  (`hlcf::cfg::CfgAnalysis`) and adds the operands and arguments through
  the interfaces' `insert_variants` and `insert_argument_to_region`. A
  `lit.try`'s stub `else`, which stands for none, always takes the carried
  values and passes them on.
- **`sccp` runs between the two `canonicalize` runs** (`transforms::sccp`,
  `crates/mojito-dialect/src/transforms/sccp.rs`, R781), upstream's `SCCP`
  (MLIR's sparse conditional constant propagation). Each register takes a
  lattice value, unknown, one constant, or overdefined, over the regions the
  walk makes executable, the body's own first. An `if` makes only the arm a
  constant condition takes executable, or the first elif's condition region
  when it is false, none while the condition is unknown, and both otherwise, as
  `IfOp::getEntryTargets` does, and each executable `if.elifcond.yield` enters
  its arm or the next region the same way, as
  `IfElifCondYieldOp::getBranchTargets` does, the arguments of each region it
  enters meeting the values it carries; the `if`'s results meet the values its
  executable arms yield. A `match` makes its first case executable, and each
  executable `match.next` the next case (the else region after the last), its
  values meeting that region's arguments
  (`tests/dialect_passes/sccp/elif_argument_constant.mlir`,
  `match_next_argument_*.mir`). A loop's arguments meet its operands and the
  values its executable `continue`s carry, as `processControlFlowTerminator`
  does, and its results the values its executable `break`s carry, as `SCCP`'s
  `resolveBreak` does; a loop's body, a `comptime if`, and a `try` are
  executable, the other ops' results overdefined. A scalar `const` (`Int`,
  `Float64`, `Bool`, `IntLiteral`, `FloatLiteral`, or a `UInt` or SIMD
  constant, `ParamKey::is_folded`) is its constant attribute; a parameter read
  (`Const::Param`) and an aggregate `Const::Value` are overdefined, the first
  the elaborator's to fold per instance. An op is the constant its op's fold
  (over `mojito_dialect::fold::rules`'s rules, MLIR's `fold` returning an
  attribute) gives over its operands' constants, unknown while an operand is,
  and overdefined otherwise. The fold covers built-in operators with no
  checker-selected dunder and no `raises`, `not`, `-`, and `~`, a literal
  materialized to `Int`, `UInt`, `Float64`, or a one-lane SIMD type, a
  `pop.simd_splat` at any known width with one element (upstream's
  `pop.simd.splat`) or one element per lane, each a constant lane scalar of the
  vector's dtype, a scalar's truth test (`mojito.scalar_truth`,
  `mojito.scalar_truth`, which `lower-lit`, or the elaborator for a literal of a
  symbolic value, writes as its `__bool__` body, so only a template body or a
  pass test still holds one), and an identity copy, over values whose constant
  kind is the one their register's type names. A conversion folds by
  `scalar::converted_lane`, and folds nothing for a
  float converted to `Int` or `UInt` that is out of range or not finite, which
  the pin's interpreter refuses and only run time saturates. A materialization
  folds to the value `conversion::materialized` gives. The literal lane rule
  (`CtLane::of_int_literal`, `CtLane::of_float_literal`,
  `kgen/param/lane.rs`) is the VM's own; a `UInt` or SIMD result is a
  `Const::Value`, upstream's `kgen.param.constant`
  over a typed attribute. The operator fold is `kgen::param::arithmetic`, the
  one compile-time folder, for an operator over two numeric literals (the
  literal parameter expression it stands for). A lane op, a `pop.cast`, or a
  `pop.simd_splat` over constant lanes folds by its operator's evaluator:
  `mlir::{binary_lane, unary_lane, cast_lane, splat_lane}`, which the VM's
  `Op::Binary`, `Op::Unary`, `Op::Cast`, and `Op::Splat` run too, as upstream's
  folder is its interpreter's semantics. It folds nothing where the evaluator
  computes no lane (a zero integer divisor, `**`, an operator the lanes do not
  take, a `pop.simd_splat` element of another dtype), so the run-time op stays
  and traps there. `kgen::param::arithmetic` computes a machine scalar's or a
  SIMD lane's operator dunder by the same evaluator, adding what the dunder adds
  around its `pop` op: an integer `//` or `%` by zero is the zero lane
  `SIMD.__floordiv__` selects, a shift outside the lane is refused, and a float
  `%` does not fold. The rewrite replaces each op that folds over the final
  lattice by a `const` of the same register, which keeps its type and span,
  through the replacement `canonicalize` shares
  (`crates/mojito-dialect/src/transforms/fold_utils.rs`), and materializes the
  constants it created once per value at their region's entry, as `SCCP`'s
  `OperationFolder` uniques what it creates but leaves the constants it found
  where they are; the first `canonicalize` has already folded what
  straight-line constants decide, so `sccp` adds the folds that need its
  executable-block reasoning or a lattice meet. The pass never rewrites a
  terminator, which the `canonicalize` after it does. Its `--timings` counter
  is `folded_constants`. Upstream's pass walks regions its own way, so each
  folds values the other keeps (R1262). The lowering through the dialects runs
  the last `sccp` of the optimizing concrete pipeline over its `kgen.func` ops
  instead (`mojito_dialect::transforms::sccp`, R3230), with the same walk and
  rewrite.
- **`remove-unused-params` runs in each round**
  (`transforms::remove_unused_params`,
  `crates/mojito-dialect/src/transforms/remove_unused_params.rs`, R782),
  upstream's `RemoveUnusedParams`. It records on each body, in its
  `mojito.body`, the function's own compile-time parameters (`ParamId::owner`
  is its lowered name) that nothing in its body or signature reads,
  `ReducedBody::unread_parameters`'s answer. A read is a binder identity
  anywhere in the body's ops, slot and register types, signature,
  runtime defaults, `where` clauses, and the other parameters' types and
  constraints, found by a walk of the handles as `SymbolTable` finds symbols (MLIR's
  walk of every attribute and type); a struct type, though, reads only the
  arguments its lowered layout reads (R977), as upstream's walk runs after
  `LowerLIT` made each struct the structural type of its fields
  (`StructReads::layout`): a field type reads what it spells, a struct field
  only what that struct's layout reads, and a pointer field nothing of its
  pointee, so `fb[n](b: Box[n])` over `Box[n]{v: Int}` removes `n` while
  `Arr[n]{data: SIMD[int64, n]}` and `Holder[T]{x: T}` keep theirs. A struct
  type is read whole where upstream's IR keeps it nominal: a declared callee's
  compile-time arguments and receiver, a constant, a compile-time condition or
  sequence, a call of an undeclared callee that may run a member of a struct it
  names (a constructor, R1020), and the parts of a dropped, copied, or moved
  value's type its lifecycle member reads (`StructReads::member_reads`).
  Upstream's destructor and copy/move insertion leaves a call of that member,
  which passes the struct's kept parameters as values, so a struct declaring
  the member reads the arguments at the parameters it kept, whole, when its
  removals are at hand (`StructReads::with_members` over the callees' removals,
  R999) and every argument otherwise, and one that does not reads what its
  fields' members read, as upstream synthesizes it. Each declared member a
  drop, copy, or move runs (`callee_reads::LifecycleRuns`) is a call-graph
  edge, so it is finished before the body running it, and joins the
  `callee_removed_params` snapshot, empty removals included
  (`StructReads::consulted`). A call of a struct's member (a resolved method
  call, a subscript call, a resolved operator, a prefix `-`/`~`, which the
  check resolves to its dunder and the emitter lowers to that method call, and
  an iteration step) passes the member's parameters as values on the pin, so it
  reads the receiver's arguments at the struct parameters the member kept,
  whole, and its own recorded parameter arguments, while its operands and
  result read their layout (R998); this needs the member's removals at hand (a
  unit body off a cycle, followed callee first), a receiver spelling every
  parameter of the member's struct, and the member's kept own parameters
  recorded on the call, and falls back to reading every type the op names. The
  callee joins the caller's `callee_removed_params` snapshot, empty removals
  included, which the verifier reads the call through
  (`UnreadParameters::member_callees`). The dialects take the same census of a
  `kgen.generator`'s ops (`mojito_dialect::transforms::unused_parameters`,
  R3345): each value's type and each attribute's part as the op holds it, through this
  walk (`ParameterReads`). It reads the body as the pass does (R3346): without the
  generator's own removed arguments, under its reduced declaration, without
  each call's forwards to a callee's removed argument or parameter and what
  only computed one, each rewritten op read as rewritten, through member calls,
  lifecycle members, and nested and lifted bodies by their removals, and with
  the self-recursion assumption narrowed until it holds, giving
  `ForwardedParameters`. The pass itself runs over a module of generators
  (`mojito_dialect::transforms::remove_unused_params`, R3259): callees first,
  it builds the census's closures as the emitter's driver does, records the
  answers on each generator's `mojito.body`, adds the `_REMOVED_ARG` clone, and
  rewrites each direct call of the generator to call it, erasing what only
  computed a dropped operand. Both it and the dialects' `inline-parametric`
  read a package callee across the package seam
  (`mojito_dialect::transforms::callees::PackageSeam`, R3261) as the emitter's
  seam staged it at the running pass, under the emitter's rules for a package
  callee and the same `PackageBodies` cycle memo: `remove-unused-params`
  rewrites each program call of a package callee whose own run removed an
  argument to call the package's clone, and `inline-parametric` imports a
  callee it reads into the module on first reach, with the emitter's register
  count and fresh-splice records, and erases it when the run ends. The package
  bodies themselves are still finished by the emitter's seam until the pipeline
  runs on generators (W2.5). A value argument, a dependent type, and a
  projection read their binders whole as well; the slot of a callable value
  parameter or a pack, the only binders whose read takes one
  (`AstType::binder_read_takes_slot`, matched by name, as the elaborator fills
  it), addressed by anything but a drop or declaration of a scalar or of a
  callable parameter, whose value is a compile-time one (every other value
  binder's read is its `param(param_decl_ref …)` constant, read by its
  identity); a name of a body lifted from the function (`$comptime$f$…`,
  `$default$f$…`), which reads the binders it declares that its own run kept
  (R982); and a name of a body nested in it (`f$…`), which reads the parameters
  that body's own run kept (R908). A nested body is a generator over its
  enclosing scope, as upstream lifts a closure to one: its candidates are its
  enclosing declarations' parameters and the binders of the `comptime for`
  regions each is declared in (`region_binders`, R974), which it records as
  `removed_params` when it never reads them, and the elaborator keys its
  instances on the rest (`Specializer::nested_bindings`, which the unroller's
  region copies name their instances and generic generators by too). An
  application of a lifted body (a `comptime for` bound's `$comptime$f$k`,
  applied to every binder in scope) passes no read at a binder that body
  removed, as upstream rewrote the application without it, and
  `verify-parameters` counts none there, by the body's `callee_removed_params`
  snapshot. A method is a generator over its struct's parameters as well, as
  upstream's method generator lists them before its own (`method_struct`,
  R909): they join its candidates. The struct spelled with no arguments (a
  receiver, `out self`, or `Self` result) reads them as the struct spelled at
  its own parameters does (R978): where a struct type reads its layout, the
  ones its layout reads, as upstream walks `self`'s lowered structural type,
  and where it reads nominally, all of them; the lifecycle member a copy, move,
  or drop of `Self` runs reads what it reads of `S[own parameters]`
  (`Walker::member_reads`), and `Self.n`, lowered as the binder's parameter
  constant, reads `n`. So `get(self)`, `take(var self)`, and `bump(mut self)`
  over `Box[n]{v: Int}` remove `n`. A method that removed one is keyed and
  named off the struct template with its kept struct arguments leading its own
  (`S.st$mono`, `Specializer::enqueue`), so it names no owner instance, and its
  receiver's `Self` substitutes each removed argument as `_REMOVED_ARG`
  (`Box$mono$V$REMOVED$ARG`), which binds nothing (`bind_ty_args` records it in
  `Bindings::removed`) and so agrees with every receiver's instance. A
  destructor, copy, or move constructor is such a generator too: each concrete
  struct declaration's member table (`StructDeclaration::members`) names the
  instance its drops, copies, and moves run, which the elaborator records as it
  demands it (`Specializer::record_struct_member`), so `DBox[1]` and `DBox[2]`
  share one `DBox.__deinit__$mono`, as upstream's struct nests its member
  generators. The table names each other special method and trait requirement
  the struct's type reaches, too (`KgenModule::reached_from_type`), each a
  full instance: the generator a call names without its unused arguments is no
  entry (`Specializer::enqueue`), keyed by the template's method spelling,
  overload qualifier included, and the backends select among a member's entries
  with `symbol::MemberCandidates`, the overload rules of
  `resolve_callable_symbol`, so `WBox[1]` and `WBox[2]` share one
  `WBox.write_to$mono`. It also names every other instance of a member the
  struct's type reaches, as upstream's conformance witness tables do: a special
  method or a requirement of a trait the struct declares
  (`KgenModule::reached_from_type`, `Specializer::table_key`,
  R1006). Those stay live through the calls that name them. A `SIMD` instance
  type has such a concrete declaration too
  (`SIMD$mono$VDType$int32$VSIMDLength$4$`), as upstream's `SIMD[dt, n]` is a
  struct instance whose witness tables name its members: the elaborator
  declares it when a member is first demanded from the type
  (`Specializer::declare_table_instance`, display today), and files the `SIMD`
  member instances it demanded before under its name
  (`Specializer::table_owner`). A string literal of known text has one too
  (`StringLiteral$mono$V$22hi$22`), field-less, declared for every literal type
  a discovered body holds (`Specializer::declare_table_instance`), so
  each text's member instances fill its own table as upstream's
  `StringLiteral[value]` instance holds them. `mangling::member_table_name` is
  the one mapping from a type to the declaration whose table a backend reads, a
  struct's own name or that `SIMD` or literal instance's, and
  `SymbolTable::type_uses` reads it too, so a register of a `SIMD` type, and a
  live struct's field of one (`SymbolTable::struct_uses`), keeps its instance's
  declaration live as a struct type keeps its own. A VM dispatch runs a
  selected instance of the receiver's own struct as named, one spelled off its
  template too, since such a generator names no owner instance (R1110: `a + g`
  runs `Grid.__radd__$REMOVED$ARG$mono`, not the table's `__add__`). One with
  no selected instance of the receiver's own struct (an operator, a protocol
  method, a trait requirement, another dunder) runs the instance the table
  records under the selected method spelling, else the one callable resolution
  picks among the member's entries, and never composes `{struct}.{method}`
  (R1027). A construction names the constructor the check selected from
  lowering on, as upstream's call names the selected `__init__` generator
  (`overload_support::selected_method_symbol`, R1020): `Box[n](5)` calls
  `Box.__init__` with the struct's arguments as that constructor's, since its
  declaration restates the struct's parameters, so a constructor that removed
  `n` leaves a construction that passes none; an `@implicit` conversion passes
  them the same way (`ImplicitConstruct::instantiated_args`), at the instance
  the selected constructor builds, and `T(copy=x)` over an explicit copy
  constructor calls `T.__copyinit__` with the struct's arguments the same way,
  since a copy or move constructor's declaration restates the struct's
  parameters too, each an `__init__` overload upstream (R1050). The elaborator
  respells each to the instance it reaches, and also every call it makes itself
  that names a struct, `make[String]()`'s `T()` included, so no backend
  resolves an overload by arity for it; a fieldwise construction calls the
  struct's synthesized `S.__init__` the same way. A list or set display calls
  its literal constructor and a comprehension calls the empty `__init__` the
  check selected (`Checker::empty_constructor`), as upstream's
  `emitComprehension` does, so every construction names its `__init__`, and the
  ops' verifiers reject a call naming a declared struct, and a converted
  default whose constructor target names one, as an unresolved construction, so
  no pass resolves one by arity. A constructor that removed one of its struct's
  parameters is owner-less like any other method, and the VM sizes the call's
  `out self` storage by the instance's own slot layout, so `Box[1](1)` and
  `Box[2](2)` share one `Box.__init__$mono`. No member table records a
  constructor: a keyword collector's empty one is the instance the call
  building the collector names (R1070), and a slice bound's `Optional` ones are
  those its read names. A static call's spelled receiver `S[n]` is a forward of
  `n` to the struct parameter the callee removed; in a body that removed `n` it
  is the erased `S[_REMOVED_ARG]`, which binds nothing and names the erased
  instance (`Specializer::bind_static_receiver`). A body lifted from a
  compile-time expression (`$comptime$f$…`, `$default$f$…`) is a generator over
  every binder it declares, whoever owns it (R911): its candidates are its
  declaration's `param_list`, and the elaborator keys its instances, and the
  evaluations cached by instance name, on the binders it kept
  (`Specializer::demand_application`), still
  binding a removed one, as a call's instance does. The pass follows nested and
  lifted bodies, a closure or function value and a lifted body a body or its
  signature names (`parameter_reads::LiftedBodies`) count as call-graph edges,
  so either runs before the function naming it, and its removals join that
  function's `callee_removed_params`, a lifted body's even when empty; one
  whose run is not at hand reads every parameter. A runtime default is no read,
  since every call omitting it evaluates it at the call (`filled_defaults`), as
  upstream's callee names no default (R1005). A nested function's candidates
  are its own parameters beside its enclosing declarations' (R973), and the
  binders of the `comptime for` regions it and each of them is declared in
  (R974). `__toplevel__` has no candidates. A callable value parameter is one
  like any other (R910): a call site with no compile-time value for it binds
  nothing. Each run records the unread set afresh, and a parameter only grows
  removable as the cleanup passes erase reads, so the last round's run, after
  every cleanup pass, decides it. The elaborator leaves a removed parameter's
  argument out of the instance key wherever it walks the template's own
  `param_decls` (`Specializer::own_arguments`), so instances that differ only
  in it are one, and names an instance whose template removed any parameter by
  `instance_symbol` even when no argument is left (`f$mono`). A caller still
  binds a removed parameter's spelled argument when it has a value, but
  evaluates nothing for it, as upstream's call passes `_REMOVED_ARG`: the
  callee's default for it is never applied (`unify::apply_defaults`' `removed`
  list, which `infer_call` and `infer_receiver_call` pass), and an argument
  that is an application nothing has answered is erased
  (`Specializer::erase_valueless_call_arguments`), so `_constraint: NoneType =
  _constrain[dtype]()` runs no constraint at an instance that never reads it. A
  kept parameter's argument that still applies a lowered function once closed
  and folded keys the instance by that application, unevaluated, as upstream's
  parameter attribute holds `#kgen.apply` (`symbolic::closed_argument`, R1736):
  a struct type argument, a default, a call's bracket argument, and a
  checker-recorded solution all bind it so (a value pack's element list still
  holds values), and `instance_symbol` spells it `$A…`, apart from any value.
  The binding (`Bindings::values`) and the key (`InstanceKey::arguments`), both
  parameter attributes, hold that application itself, and any other value as its
  constant (`kgen::param::value::elaborated_constant`).
  `bind_value` compares two residuals
  structurally; where one site keeps a checked expression's application and
  another has evaluated it, the residual binds, unless the application's known
  answer differs, so the key does not depend on which site binds first. It is
  evaluated only where a read the instance keeps materializes the binder:
  `Specializer::applied` closes a read over it to the application and demands
  it, a struct's field layout demands it through `discover_instance_structs`'
  resumption, and an application nested in a struct type's value argument is
  never demanded for the type (`symbolic::keyed_applications`). The check that
  an elaborated type is concrete treats such an argument as concrete
  (`kgen::utils::is_elaborated_parametric`). Upstream instead rewrites the
  generator's signature and its callers; Mojito keeps both, and an instance
  clears the field. The verifier takes a removed binder out of the body's scope
  but inside a struct argument, which an instance erases (R996), and reports a
  removed parameter the body reads. Before the parameters, the pass removes the
  runtime arguments the body never uses (R997), upstream's
  `identifyUnusedArguments`: it records in `mojito.body` each parameter slot
  that no op or handler binding names but to drop a value whose drop runs no
  code (`transforms::unused_arguments::identify_unused_arguments`,
  `TypeDeclInfo::drop_runs_no_code`, upstream's `IsTriviallyDeinitable`), or,
  in a lowered body, whose entry register nothing reads but its dead spill, and
  reads the body and declaration with them gone
  (`transforms::unused_parameters::ReducedBody`), so a parameter only an unused
  argument's type named is unread too: `fa[n](a: Arr[n])` and `fav[n](var a:
  Arr[n])` remove `a` and then `n`. Only a free function, a nested one, and a
  method (R1011, R1032) that is no `table_member` (a lifecycle member, which a
  backend reaches from a value's type with every argument), none declared in a
  compile-time region nor tying an origin or a returned reference to a
  parameter, has candidates (`argument_candidates`), and never a `deinit` or a
  callable parameter. A protocol's member is a call like any other (R1109):
  `len`, `in`, `for`, `==`, and the builtins the elaborator rewrites into
  dunder calls name its reduced generator. A slot maps to its parameter by the
  body-slot layout (`FunctionDeclaration::slot_parameter`): a removed method
  slot past the receiver is the declaration's position one lower, and the
  resolved `mojito.call_method` arm drops its argument as the `kgen.call` arms
  do. An operator on a struct operand is a call of its dunder by then, so it
  drops the operand too (R1033), and so does a subscript, the call of its
  accessor. `inline-parametric` reads an inlined callee's reduced generator,
  the callee's own forwards to its callees' removed arguments erased before its
  arguments go. A borrowed collector is a candidate too (R1014): the reduced
  declaration collects nothing, its call drops every overflow operand of that
  kind, and the call's record still binds the element type its parameters spell
  but keys no arity, while an owned `var *args` or `**kwargs` is used by its
  drop, which runs code. A nested body's captures are its leading arguments,
  candidates like any other (R1014). A call of a nested body by name is a
  direct call of it (R1037), which names the body's clone and drops the removed
  operands as any direct call does; only a body a closure or function value
  names (a function value passed on, a copied or moved capture of a body used
  other than by name, a sibling-captured closure) keeps a full instance beside
  the reduced one (`Specializer::nested_value_instance`), and the enclosing
  function reads every binder through such a body, whose entry joins the
  snapshot with no removals. A method's unused receiver is a candidate too
  (R1012): the reduced declaration has no receiver, and the
  `mojito.call_method` arm becomes a `kgen.call` of the reduced instance with
  no receiver (`Specializer::removes_receiver`), as upstream's
  `k3(q::Holder)_REMOVED_ARG()`. As upstream does, a run that removed a
  function's arguments adds the function's clone without them to the program
  (`mojito_dialect::transforms::remove_unused_params`), named by
  `symbol::removed_argument_symbol` (`f$REMOVED$ARG`), and rewrites every
  direct call of the function in the program, its self-calls and the module
  initializer's included, to call the clone and pass no operand for the removed
  arguments (`remove_unused_params::rewrite_call`, R1263). A call drops those
  operands and the ops that only computed one, a resolved operator becomes the
  dunder's method call, a subscript store the setter's, and a subscript read
  sheds its accessor's removed operands; a method call, operator, or subscript
  whose callee removed its receiver becomes a `kgen.call` of the clone spelling
  the receiver's type (`Holder.tag$REMOVED$ARG`). The clone
  (`declaration_without_arguments`) declares no positional-only or keyword-only
  marker that no kept parameter stands behind, as a function type spells none,
  and takes the run's record of its removed parameters, and the rewritten
  callers' `callee_removed_params` snapshots move to it; it removes nothing
  more until a later round over it clones it again
  (`f$REMOVED$ARG$REMOVED$ARG`), as upstream's does. A clone of a nested body
  is still nested in its generator's owner:
  `symbol::removed_argument_generator` sees through the suffix for
  `owns_binder`, `lifted_owner`, the parameter-use walk, and the elaborator's
  enclosing checks, and `eliminate-dead-symbols` keeps every live function's
  enclosing one. The function stays the full generator, whose every argument a
  function value, a closure, an export, an entry, or a call no rewrite fits
  keeps (a store whose operands do not fill the setter's slots; a resolved
  `mojito.operator_call` passing a value where its dunder takes the operand by
  address, which only dialect text spells, since the emitter makes every
  resolved operator a call), until `eliminate-dead-symbols` finds nothing names
  it. A later round rewrites a direct call a pass made since (a function value
  a fold turned into a call), and the generator's record then keeps the
  arguments its clone removed. The package seam clones too, as upstream's pass
  treats a generator the module materialized from a package like its own (the
  pin's program calls a package's `ignores_REMOVED_ARG`): the first run of the
  pass over a package body that removes one of its arguments makes the body's
  clone (`remove_unused_params.rs`), declares it as an op of the package's
  module (`kgen::module::declare_package_function`), registers its name with
  the package (`PackageDeclarations::register_clone`), rewrites the body's self-calls,
  and keeps the clone's body as that run left it (`FinishedPipeline::clone`),
  which `PackageBodies` finishes through the passes after it on first use of
  its name (`run_pipeline`'s `from`), recording the clone's removals at the run
  that made it. Before each run of the pass, at both seams, every body's direct
  calls of a package callee whose own run at that index removed an argument are
  rewritten to name the callee's clone (`remove_unused_params.rs`), the
  program's `__toplevel__` included; a callee on a cycle through another body
  keeps its calls, as upstream's `with_cycle_2`'s do, while a self-recursive
  one's calls are rewritten, as its `hanoi`'s are
  (`HeldBodies::on_cycle_through_another`). `inline-parametric` splices a call
  of a clone that removed a method's receiver, binding the method's struct
  parameters to the receiver type the call spells. A call no rewrite fits still
  names the generator: for it the elaborator instantiates the reduced generator
  (`InstanceKey::reduced`, `fa$REMOVED$ARG$mono`), or the program's or the
  package's clone when it exists (`Specializer::enqueue`), dropping the call's
  argument for each removed slot by the call's own binding against the full
  declaration (`Specializer::drop_removed_arguments`; an omitted argument's
  default is never evaluated). The full generator's `removed_params` the
  elaborator ignores (`Specializer::removed_params`) for a function value, an
  export, an entry, or any other demand. The parametric program keeps the full
  generator's signature and every compile-time argument (R912). The verifier
  reports a removed argument the body uses and reads the body through the same
  view. The pass walks the call graph (R907), as upstream's walks its call
  graph callees first and rewrites each call of a generator it pruned before
  reaching the caller: a caller reads its body as that rewrite leaves it
  (`ReducedBody::without_removed_forwards`), each call, resolved method call,
  or subscript call (R971) to a finished callee with removed parameters
  dropping their arguments (the argument's register and expression, the
  `instantiated_args` entry when those align with the callee's declarations, and
  a static call's receiver arguments; the index of a `__getitem_param__[i]` is
  only such a parameter argument, as at the pin) and then the ops that only computed one (an unread
  copy of a slot whose type has no destructor or that a callable parameter
  binds, a built-in operator, a division included, anything trivially dead), as
  the pin's parameter argument is an attribute with no operation behind it
  (R969, R3004). So `mid[n]` that only calls `leaf[n]()`, or `div_fwd[n]` that
  only calls `leaf[10 // n]()`, where `leaf` ignores `n`, removes `n` too. A
  removed parameter keeps its argument only where the call omits a kept
  parameter whose default reads it, judged per call by
  `supplied_parameter_arguments`, so `dmid[x]` calling `dleaf[x, 2]()`, where
  `dleaf[a, b = a]` reads only `b`, removes `x` (R970). The callee's removed
  parameters come only from `Callees::unit_removals`: a body of the same unit
  (the program's own at the program seam, never a package's) off any cycle, so
  a forward around a recursive call stays a read, as the pin keeps the
  parameter. Since the calls are not rewritten (R912), the body records the
  removals it relied on, a callee's or a nested body's, in its `mojito.body`,
  the verifier reads the body through the same view built from that snapshot,
  and `inline-parametric` merges an inlined callee's snapshot into its
  caller's. A forward to a callee's removed runtime argument is no use either
  (R1013): before it records `removed_args`, the pass reads the body with each
  direct call, resolved method call, resolved operator, and subscript read of a
  finished callee that removed arguments passing no operand for them
  (`transforms::forward_view`, binding by `removed_argument_operands`, the
  matcher the elaborator's `Specializer::drop_removed_arguments` uses) and the
  ops that only computed one erased. An operator is read as the call of its
  dunder the elaborator rewrites it to (the receiver its left operand, a
  reflected operator's swapped in already), and a subscript as its accessor's
  call shed of the operands and contract arguments the removed slots bound, by
  the helpers `remove_unused_params::rewrite_call` uses (R1110); a
  self-recursive call through either is one too (`SelfCall::of`). The erased
  ops are a whole-place or field load, a borrow, a copy of a slot whose type
  has no destructor, or a move of a parameter whose drop runs no code. A copy
  of any other value is a call of its own and stays, as the pin keeps `fcopy`.
  A removed receiver becomes a register no op defines, of the receiver's type,
  so the call still reads the struct arguments its member kept. The pass
  follows every callee with an argument (`has_parameters`), and records the
  callees it relied on in its `mojito.body`, which the verifier reads through
  and the elaborator builds every instance by. `inline-parametric` inlines a
  callee's generator without its removed arguments, as upstream inlines the
  rewritten call, passing no operand for them, and erases what only computed
  one. At the package seam a body whose finish reaches itself again lies on a
  cycle (`HeldBodies::finishing_body`): a call a pass's rewrite added (a folded
  witness, a spliced callee's own rewrite) is in no body `HeldBodies::on_cycle`
  walks, and where MLIR's inliner refreshes its components for such a call, the
  lazy package seam answers the reentry as a cycle. An instance takes a struct
  type whose argument names a removed parameter with that argument erased, as
  upstream's generator spells it `_REMOVED_ARG` (R976): `Bindings::removed`
  holds the template's removed binders, which stay bound for the forwards that
  still evaluate them, and `close_type`'s struct arm replaces each argument
  naming one by an `UninitMemAttr`, erasing whole a value argument or a
  type argument that names it outside a struct type, while a struct type
  argument erases its own (`List[Box[n]]` is `List[Box[_REMOVED_ARG]]`). So one
  instance `fb$mono` takes `Box$mono$V$REMOVED$ARG` for every `Box[n]`. The
  erased instance binds no erased parameter (`unify::bind_ty_args` records it in
  `Bindings::removed` instead, and `apply_defaults` skips it) and is declared
  with its substituted fields (`Specializer::discover_instance_structs`), so it
  lays out as every instance agreeing on the kept arguments, upstream's
  structural layout type; one only a struct argument or a pointee names needs
  no layout and is declared only if it has one. A field or a member body that
  reads an erased parameter fails the instance explicitly
  (`Specializer::erased_layout`, `substitute::removed_parameter_read`). A
  pointer field whose pointee names a removed parameter or erases an argument
  points to `None` instead (`mono::closing::close_field`), as `LowerLIT`
  lowers every pointer field's pointee, so `PtrBox[_REMOVED_ARG]` and
  `List[Box[_REMOVED_ARG]]` lay out their addresses alone. Its destructor is
  the drops' to demand: the elaborator names, at each `mojito.destroy`, the
  `__deinit__` instance `enqueue` makes for the dropped type
  (`Instantiation::lower_lifecycle`, over `Specializer::lifecycle_member`),
  which the struct's concrete member table records, names the destructor a
  storage destroy, a variant store, and an owned capture run the same way, and
  demands by type only what no op names (`close_over_fields`), and names each
  copy's and move's constructor instance the same way, by type only what no
  copy or move names (`relocated_types`); and, as for every struct, a
  constructor the calls' (R993), a `__call__` the calls' (R1009), and a copy or
  move constructor the copies' and moves'
  (`Specializer::{enqueue_lifecycle_demands, demand_lifecycle_members}`, R994);
  a copy or move of an erased instance or of one over an erased type
  (`Holder[Box[_REMOVED_ARG]]`) demands its constructor only when that member
  removed every erased parameter, as the generator copying or moving it read
  the member's kept parameters alone (R999). The verifier takes it as the type
  of any instance of the same template whose other arguments agree
  (`mojito_dialect::type_facts`), and the VM destroys, copies, and moves a value
  in a slot or register of an erased type by the static `kgen.call` of that
  type's member the program names, as upstream's lifecycle calls are static; a
  value carries no instance name of its own.
- **Two seams, once per body.** `CompiledProgram::elaborable_module` takes the
  program's module as `check-lifetimes` left it, lowers it with the dialects'
  `lower-lit` (`lower_lit_module`), and runs the pipeline over the same module
  (`dialect::transforms::pre_elaboration::run_pipeline`, the `pre_elaboration`
  `--timings` span), as upstream runs it right after `LowerLIT`, then hands it
  to the elaborator (`elaborate_module`), nothing exported or imported between;
  each pass looks a struct, a trait, a conformance's witness, or a function up
  in its module (`dialect::kgen::module::KgenModule`)
  and finds the linked package's as `lit.struct_decl`, `lit.trait_decl`, and
  `kgen.extern_generator` ops too, in a module of
  the package's own that the context has held since it loaded the package
  (`load_package`). A `_REMOVED_ARG` clone of a package's function is no
  record of the package, so it is declared in that module where a body calling
  it enters the context (`PackageBodies::declare_called_clones`) or where the
  pass makes it (`PackageGenerators::declare_clone`); looking up one the
  context was not told of is an error naming it, since a miss would read as a
  function that consumes nothing. An imported package's
  bodies are ops too, held by `dialect::package::PackageBodies` from their
  emission on: a unit's generators are emitted into the package's context when
  one of its functions is first reached, each is lowered as the one generator
  of a module of its own, and `pre_elaboration::finish_package_body` (the
  package's `BodyFinish`) runs the same list over it when a caller first reads
  it; with the pipeline off, `lower_package_body` leaves it as `lower-lit` did.
  A program clones each finished generator it reaches into its own module
  (`GeneratorModule::materialize`, `PackageBodies::clone_into`), as upstream
  materializes a package's generator on its first use, and a body's finish
  clones the callees it splices within the package's context. A package cycle
  walk reads each body's edges after its drop elaboration and `lower-lit` too
  (`package_successors`), as upstream's call graph is read on the module
  `LowerLIT` left. The package has one context of its own, behind a lock, since
  it is shared by every compilation of the process while a program's context is
  one compilation's (upstream materializes into the program's own, R3522).
  Every emission and finish runs under the lock, and none asks for it again: a
  finish is given `HeldBodies`, the view of the package the lock holder has,
  and never `PackageBodies`. A question that may finish another body takes
  `&mut Context`, so a pass asks it before it walks, or between two bodies
  (`PackageCallees::prepare`), and a nested finish restores the package's
  declarations as the outer one had them loaded. A body's sites are placed
  against the files on disk (`locations::package_locate`). Its call-graph
  passes run in package-caller mode (`SeamCaller::PackageBody`):
  `remove-unused-params` reads its package callees' staged removals in its
  census and hands over the `_REMOVED_ARG` clone the first argument-removing
  run made, its declaration registered with the package
  (`RemoveUnusedParamsRun::seed`), and `inline-parametric` records the package
  callees' removed parameters after a splice. Each stage is a clone of the
  generator, an `inline-parametric` stage with its splices' records over the
  clone's values, found by register (`InlineParametricRun::fresh_registers`,
  taken before the run erases any), and the count of its registers
  (`StagedBody`). The pipeline runs once per generator, never per instance. At
  the program seam a call-graph pass runs over the program's generators in the
  bottom-up order of the strongly connected components of the calls it follows
  (`ProgramGraph`), each callee rewritten before its callers; a callee the
  program does not define comes from the imported package across a
  `PackageSeam`, finished on first use, its cycle memo keyed by
  `mojito_dialect::transforms::pre_elaboration::package_successors`. A finish
  is given the package's bodies, so a package body's callees come from the same
  package; a package body never calls a program body, so no cycle crosses the
  seam. Upstream's pass manager runs each pass over every generator before it
  runs the next, so a caller's pass reads its callee as the callee's own run of
  that pass left it. A package body is finished whole before any caller reads
  it, so its finish (a `dialect::package::FinishedPipeline`) records, by
  `PIPELINE` index, the body after each call-graph pass that reads bodies whole
  (`inline-parametric`), dropping one no later pass changed, and its removals
  after each other one (`remove-unused-params`). `PackageCallees` reads a
  package callee, and its removals, at the running pass's index
  (`PackageBodies::generators_at`, `HeldBodies::generators_at` inside a
  finish), so a program body's first `inline-parametric` splices a package
  callee holding its own first run's splices uncleaned, as it splices a program
  callee (R3011). The elaborator and CTFE read the finished body
  (`PackageBodies::{clone_into, header}`). Finishing a package body runs every
  call-graph pass, so a package callee's cycle check (`HeldBodies::on_cycle`,
  memoized by row) follows the calls any `PIPELINE` call-graph pass follows in
  each body after its drop elaboration and `lower-lit`: a cycle mixing two
  passes' edges would otherwise re-enter a body still being finished.
- **Where it does not run.** A package build serializes the checked program and
  reads its ops before drops, so it never reaches the program seam; its bodies
  get the body and call-graph passes at import. The package seam runs no
  program pass: a package body is finished only when the elaborator first
  reaches it, so no finished body is dead. A serialized artifact is already
  past the seam and is not run again. `__toplevel__` is skipped, as ASAP drops
  skip it, so its slots keep the values `bindings()` reports.
- **Verification.** In debug builds the module is verified after every
  pass (`run_pipeline`, `finish_package_body`), each finding naming the
  pass, into `invariant_errors` or the package body's verdict
  (`PackageBodies::findings`), which the elaborator refuses when it
  materializes the body; a refusal of a package body's lowering or pass is
  a finding too, and leaves the body unfinished. A program seam's
  finding or refusal is `CompilerError::Verify`. The emitted module is held to
  `verify-parameters` in debug builds before it is checked
  (`compiler::debug_verified_parameters`).
- **Pass tests.** `mojito_dialect::transforms::pass_named` looks a pass up
  by name, as MLIR's pass registry does, and `mojito opt`, the `mlir-opt`
  analog, runs the named passes over a module in dialect text
  (`dialect::print::parse_module`), verifying after each, and prints it
  (`print::named_text`); no pass runs unasked. Given an artifact
  (`dialect::artifact`: the module `emit-mir` prints), it runs the passes
  on the artifact's module in place and prints an artifact;
  `--emit-dialect` takes the version off. `--pass elaborate-generators` is
  the elaborator, from upstream's roots: the entry roots, or every generator
  of no parameters when there is none. A pass over `kgen.func`s alone is
  refused on a module still holding generators. A module that links `std`
  resolves through the bundled package, and `--link` declares the package's
  symbols in it (`link::link_package`). `tests/dialect_pass_test.rs` pins each case
  under `tests/dialect_passes/<pass>/`, a module in dialect text, by the
  whole module the pass leaves, and each case under `tests/dialect_verifier/`
  by the verifier's report. The passes of upstream's
  `buildLowerLITPipeline` are registered with the others:
  `lower-semantic-cf`, `check-lifetimes` (`check_and_elaborate`), and
  `lower-lit`, the last two over the declarations the module and the package
  it links hold as ops (`kgen::module::KgenModule`), as the production seams
  run them. The module
  they begin from is what `mojito import-mojo` prints
  (`Compiler::import_source`), after upstream's `kgen-translate
  -import-mojo`: plain dialect text linking `std`, its ownership not
  checked. It is no artifact, since its drops are not elaborated and `exec`
  elaborates none.
- **The switch.** `MOJITO_PRE_ELABORATION=0` turns the pipeline off, and
  `Compiler::with_pre_elaboration(bool)` sets it whatever the environment
  says. The bundled package is imported once per setting
  (`bundled_std_package(pre_elaboration)`), since a finished body is cached
  with the hook that finished it; both share one cache file, which holds
  pre-drop bodies.
- **The differential.** The `pre_elaboration::*` corpus group
  (`tests/corpus_test.rs`) runs every executable fixture (`assets/ok`,
  `assets/extensions/ok`, `assets/runtime_error`) with the pipeline on and
  off, in process or, for an `input()` fixture, through the binary with
  piped stdin. It requires the same output, the same error text, and no
  verifier finding in either run; a finding in a package body the program
  reaches fails its elaboration. The `quick` profile excludes the corpus binary, so the group
  runs in the overnight gate.

### Post-Elaboration Pipeline

Upstream's first optimization pipeline after `ElaborateGenerators`
(`buildFirstOptPipeline`, `lib/Compiler/Pipeline/Pipeline.cpp`) runs
`LowerArgConventions` and `Mem2Reg` on every function, then `AutomaticInline`
with a nested function pipeline, then `SROA`, `Mem2Reg`, `Canonicalizer`, and,
at `-O1` and above, `SROA`, `Mem2Reg`, `SCCP`, `Canonicalizer`, and `CSEPass`.
Mojito's is `mojito_dialect::transforms::finish::ConcretePipeline::Optimizing`
(`crates/mojito-dialect/src/transforms/finish.rs`, R840): `lower-memory`, which
has run before the elaborator, then `lower-arg-conventions`, its callee half
(`lowerFuncOp`, over `entry_rebinding`) before its caller half, `mem-2-reg`,
`automatic-inline`, `sroa`, `mem-2-reg`, `canonicalize`, `sroa`, `mem-2-reg`,
`sccp`, `canonicalize`, then `cse`. Upstream's `RaiseForLoops` and
`LoopUnrolling` between the last two runs are not ported. The passes after
`lower-memory` (`ConcretePipeline::final_body_passes`) run by name over the
elaborator's `kgen.func` ops, after the elaborator's symbol passes
(`eliminate-duplicate-functions`, then `eliminate-dead-symbols`), in
`mojito_dialect::transforms::finish::finish_concrete`. Every pass reads the
structured instance the elaborator emits; the VM runs it as it stands, and
Pliron lowers it at its entry.

After the pipeline, `finish_concrete` runs `dead-argument-elimination` and then
`eliminate-dead-symbols` over the concrete program, as upstream's optimizing
pipeline ends with `DeadArgumentElimination` and `EliminateDeadSymbols`
(R2306); upstream's `ArgPromotion`, its later function pipelines, and its
closure and loop lowering between them are not ported.
`dead-argument-elimination` (`transforms::dead_argument_elimination`,
`crates/mojito-dialect/src/transforms/dead_argument_elimination.rs`) removes
the dead arguments of each function no root names and that nothing but its
direct calls names (a `kgen.call`, counted against `SymbolTable` uses in bodies
and declarations, the module initializer's calls counting as other uses). The
function keeps its name, and every call passes no operand for them. One survey
of the call graph decides them all, as upstream's `surveyFunction` does:

- an op that is not pure (`Effects::speculatable`), or a terminator, uses
  what it reads, the store of a by-value argument's spill included
- a pure op uses nothing itself, and what reads its results decides
- a direct call uses an operand when its callee's argument is live, so an
  argument that functions on a cycle only pass to each other is dead

The pure ops computed from a dead argument go with it. A caller keeps what
computed an operand it no longer passes, which LLVM removes. The `byref_result`
parameter stays, since a call passes it apart from its arguments, and a
method's receiver is an argument like any other. So `take[E]` over `@no_inline
def take[T: G](e: T) -> Int: return e.tag()` at a field-less memory-only `E`
takes no pointer once `E.tag` inlines, where `remove-unused-params` over the
template still saw `e` read. `finish_concrete` runs the same survey over the
elaborator's `kgen.func` ops
(`mojito_dialect::transforms::dead_argument_elimination`, R3292), reading the
effects each dialect op declares (`mojito_dialect::effects::op_effects`), which
answer as the emitter's `core::effects` does. The pin runs neither pass at
`-O0`; Mojito's switch for the pre-elaboration pipeline turns both off.

After the pipeline and the last `eliminate-dead-symbols`, `finish_concrete`
refuses what upstream's LLVM translation refuses in the folded program
(`check-llvm-translation`, `mojito_dialect::transforms::translation_check`,
R1519): an `llvm_intrinsic` call whose `immarg` index no `const` defines, or
whose index LLVM's verifier rejects. It also refuses a surviving function whose
signature, call whose result, or other value has no LLVM type, with
`LowerKGENToLLVM`'s "failed to convert func signature" and "failed to convert
call result type"; a function only an elaborator request reaches is gone by
then. The index reaches the call as an element of the intrinsic's loaded pack,
so it folds only because `canonicalize` forwards the element reference the
loaded pack's `kgen.struct_extract` reads out of the reference pack's
`kgen.struct_create`, `sroa` splits the `VariadicPack`, `mem-2-reg` promotes
its reference pack (a slot whose stored value differs from its type only in
that pack's erased origin) and then the element's slot, and `sccp` folds
`Int64(n)`, or `is.fpclass`'s class test `a | b` over two typed `comptime`
bindings, each read as its declared type's constant
(`exprs::parameter_value`). With the pipeline off, nothing folds, and the
check is skipped.

An intrinsic's signature is checked on the result type LLVM translation sees,
`TypeDeclInfo::translated_type` (R1547): a struct `register_field` answers is
its field, as `LowerKGENToLLVM` unwraps it, and a `!kgen.struct<…>` (which the check resolves to tuple storage) is LLVM's literal
struct, never unwrapped. The elaborator asks it of an instance's template,
since the instance struct is declared only once its body is discovered; the VM
and Pliron ask the program's declarations. `kgen.struct.extract` lowers to
`kgen.struct_extract`. Each backend's own type translation also applies it, as
`LowerKGENToLLVM`'s type converter does: the VM holds such a struct as its
field (below), and Pliron's `lower_ty` (`lower/types.rs`) classifies every type
through it, so a held struct is its field in registers and signatures.

`automatic-inline` (`transforms::automatic_inline`,
`crates/mojito-dialect/src/transforms/automatic_inline.rs`, R1271) is
upstream's `AutomaticInline` (`lib/Transforms/AutomaticInline.cpp`), a
call-graph pass over the concrete functions. The seam walks the call graph's
strongly connected components bottom-up (every function followed), so each
callee arrives already rewritten. Each function takes the bodies of its
admitted callees, then runs `AUTOMATIC_INLINE_PIPELINE` whether it inlined
anything or not, as upstream's `completeFunctionProcessing` does:
`simplify-cf`, `sroa`, `mem-2-reg`, `canonicalize`, `cse`,
`hoist-trivial-invariants`, `canonicalize`, `simplify-cf`, `sroa`, `mem-2-reg`,
`stack-reuse`, `cse`, then `canonicalize`, which is upstream's nested pipeline.
`simplify-cf`, `hoist-trivial-invariants`, and `stack-reuse` have copies over
`kgen.func` ops (`mojito_dialect::transforms::{simplify_cf,
hoist_trivial_invariants, stack_reuse}`, R3233 and R3234) that leave each pass
golden as these do; the lowering through the dialects runs them once the
inliner moves to the ops. The inliner's price has a copy over a `kgen.func`
(`mojito_dialect::transforms::inline_cost`, R3235), and both copies ask
`inline_cost` what a type, a constant, or a count costs, so a callee costs the
same on either. `automatic-inline` itself has a copy over `kgen.func` ops
(`mojito_dialect::transforms::automatic_inline`, R3303): both copies walk one
bottom-up order (`mojito_dialect::call_order::bottom_up`), and the dialects'
splice (`transforms::inlining_utils`, upstream's `inlineRegion`) clones the
callee's whole body, nested regions included, binding its entry by the rules the
emitter's splice reads (`splice`). Each return, at any depth, breaks the scope
(`handleReturn`), a value-less one in a callee returning a value is
`hlcf.unreachable`, and the scope folds when one break ends it, the emitter's
`fold_inlined_scopes` rule. A raise follows the emitter's rule, since Mojito's
`lit.error_return` carries no flag (R3081): the callee's error slot is the
call's edge storage, each raise takes the call's error region in place when
that region follows the call and leaves by its own raise alone (a copy with
fresh values after the first), and the scope carries the flag otherwise. An op
the region places without a location takes its nearest located enclosing op's.
A raising callee called with no edge keeps its call in both copies. Over the
137 real programs of the R3305 corpus oracle, the two copies leave every
program's text alike. After elaboration the emitter's splice takes a direct
`kgen.call` alone, as upstream's call graph holds no other edge, and adds
nothing upstream's `inlineRegion` does not: what a splice leaves unread waits
for the nested pipeline's `canonicalize`, so `sroa` and `mem-2-reg` see it, as
upstream's do. Nor does it walk a spliced body again: the callee's own calls
were decided when it was processed, as upstream's `inlineNode` walks only the
call sites it gathered before splicing. Only the splices before elaboration
erase the caller's unread ops at once. Each body counts only the registers it
names before the splices and before each nested pass, so the two copies number
what they make alike. A function's error slot counts among them whether or not
an op still defines it (`rewriter::named_register_bound` on the dialects),
since it stands for upstream's `byref_error` argument, a value of the function.
- **Erasing what the walk left dead.** Once the walk ends, both copies erase
  each function upstream's `isFunctionDead` finds, with its declaration and its
  member-table entries: no entry root or export, a `kgen.call` named it when
  the walk began, nothing but a direct `kgen.call` names it
  (`collectNonCallReferencedSymbols`; a body's drop, copy, or move names the
  lifecycle member it runs with no call), and no call reaches it from a
  function that stays (`isAllInlined`, or no root reaches it). The erase is
  `transforms::eliminate_dead_symbols::erase_dead_functions`, which
  `AutomaticInlinePass` runs at the end of its own `run`, keeping the exports
  its registration passes it. The uses are the ones `eliminate-dead-symbols`
  and `dead-argument-elimination` read on either copy, so its later run removes
  every function erased here, and the objects do not change; the passes between
  no longer carry the inlined callees (counter `dead_inlined_functions`).
- **Hoisting invariants.** `hoist-trivial-invariants`
  (`crates/mojito-dialect/src/transforms/hoist_trivial_invariants.rs`) is
  upstream's `HoistTrivialInvariants`: walking outside in, each op directly in
  a `loop` body, an `if` arm or `elif` condition, or a `try` body, handler, or
  `else` that is pure and region-free, and whose operands are all defined
  outside the region's holder, moves to just after the definition of its most
  dominated operand, to the start of the region whose argument that operand is,
  or to the function's entry. Pure is `cse`'s free-of-effects rule less what
  may trap (a division or remainder, an LLVM intrinsic, a bounds-checked
  element or lane access, a conversion to an integer), as MLIR's `isPure` asks
  for a speculatable op; as in `cse`, the result and each operand must have one
  definition and the result be a register-passable trivial value or a
  reference.
- **Reusing allocations.** `stack-reuse`
  (`crates/mojito-dialect/src/transforms/stack_reuse.rs`) is upstream's
  `StackReuse.cpp` over `pop.stack_allocation`s: an allocation whose projection
  does not escape (every user a load, a store of a value other than its
  address, or a view: a `kgen.struct.gep`, `pop.array.gep`, `pop.offset`, or
  `pop.pointer.bitcast`) carries a potential value through the body in order,
  starting uninitialized. A store through its own address makes it the stored
  register, or, when that register is a load through another allocation's own
  address, that allocation's value then; a store through a view, and entering
  or leaving a region op the allocation is variant across, gives a fresh opaque
  value. An allocation every load of which finds a more dominating allocation
  holding its value is elided: each load reads the reused allocation through a
  copy of its view chain, cloned before the load, and its views and stores go.
  `optimizeReadOnlyMemory` follows: a `#pop.array` constant of at least
  `PROMOTE_TO_GLOBAL_THRESHOLD` (1024) bytes, its elements scalars or structs
  of them (`promotable`), stored through the own address of a tracked
  allocation nothing else stores through, makes the allocation a
  `pop.global_constant` of it, and the store goes, so the allocation's loads
  and views read one program-wide read-only copy, as upstream's
  `GlobalConstantOp` replaces the allocation. The global takes the allocation's
  register in its place rather than following the constant, as the constant is
  closed; a store through a view refuses the promotion, where upstream counts
  only stores through the allocation itself, since it would write the read-only
  global. The VM lays the image out once as a constant allocation and Pliron as
  a private LLVM constant
  (`tests/dialect_passes/stack-reuse/lowered_read_only_array_*.mlir`).
- **Which callees.** A callee in the caller's own component has no body
  to read (`Cycles::CallerComponent`, upstream's `canInlineCallee`), so a
  recursive callee inlines once into a caller outside its cycle and keeps
  its own self-call. Upstream's `shouldInlineCallee` is
  `Admission::Automatic`: an always-inline callee (`nodebug`, `builtin`,
  or plain `@always_inline`) at any size, an undecorated one whose
  `inline_cost` is below `AUTOMATIC_INLINE_SIZE_BOUND` (47: upstream's
  threshold of 50 operations at `-O3`, its default, less the three
  `inline_cost` leaves out, as `INLINE_SIZE_BOUND` is 35 less three), and
  never a `@no_inline` one.
- **The splice.** It is `inline-parametric`'s (`inlining_utils.rs`), over a
  callee whose binders the elaborator closed, so a shape it keeps a call for
  stays a call here too. Unlike `inline-parametric`, it does not rescan a
  spliced body: upstream inlines only the caller's own call sites, and a
  recursive callee's call inside its own body would inline without end. Inlined
  code keeps its own location inside the call's frame, `callsite(op at call)`,
  as upstream's `AutomaticInline` keeps the callee's locations.
- **References.** A callee returning a reference returns it in the
  caller's reference type. Its body spells the reference's mutability as a
  parameter of its own (a `ref self` receiver's), which the splice binds
  to the call's (`BoundMutabilities`) through the body's types (a
  pointer origin's mutability, such as `origin_of(self)`'s, included) and
  the reference results its calls and subscripts record; a body spelling it
  `immutable` keeps a call reading it as `mut`
  (`grants_call_permission`); a reference reached through a bare `ref`
  parameter carries that parameter's inferred binder, so a `ref self`
  accessor inlines at a mutable caller (R1339).
- **Backends.** An inlined reference reached through a handle a slot
  stores (a `to=` pointer field) outlives that slot: the VM's reference is
  the referent's address, as the native one is. An inlined
  zero-sized parameter is a zero-sized local, which Pliron gives a null
  placeholder slot as it gives a zero-sized parameter.

`simplify-cf` (`transforms::simplify_cf`,
`crates/mojito-dialect/src/transforms/simplify_cf.rs`) is upstream's
`SimplifyCF` (`lib/Transforms/SimplifyCF.cpp`), whole. A preorder walk counts
the `break`s and `continue`s that resolve to each loop (`RegionFrame::names`)
and finds each `try` with a handler whose body holds no `raise` (a raising call
raises in its error region; a raise in a nested `try`'s body is that `try`'s,
one in its other parts the enclosing one's). Then, in reverse preorder, a loop
whose body ends in its one `break` is replaced by its body, its arguments by
its operands and its results by the break's values, and a loop nothing jumps to
is replaced by its body, whose terminator ends the enclosing block
(`tryRemovingLoop`): every `inlined_cf_scope` loop an inlined body leaves goes,
so `cse` sees the inlined values in one scope. Each `try` no raise names is
then replaced by its body and, when the body completes, its `else`
(`removeTrivialTry`), a `try` whose `finally` the emitter copied out among
them. Last, after an `if` whose `then` arm cannot fall through, the condition
reads `false` in the rest of its block, and `true` after one with no elifs
whose `else` arm cannot (`propagateImpliedCondition`). Its `--timings` counters
are `erased_loops`, `erased_tries`, and `implied_conditions`. Upstream's first
optimization pipeline after elaboration runs `LowerArgConventions` and then
`Mem2Reg` on every function: a register-passable `read` or owned argument is
stored into a callee-side temporary, which `SROA` splits and `Mem2Reg`
promotes, while a `mut` one is not, nor a memory-only struct, nor an owned
argument whose store size exceeds `mem-to-reg-size-limit` (256 bytes), both of
which `lowerPointerType` leaves behind their address, nor an initializer's `out
self`, a `byref_result` upstream makes the function's result. Mojito keeps such
an owned argument in memory by `owned_in_memory` (R1351, R3035): a memory-only
type, or a register-passable one whose native layout on the target is over
`MEM_TO_REG_SIZE_LIMIT` bytes, but never a collector's pack, which upstream's
register-passable `VariadicPack` passes as its value. `parameter_bindings_of`
binds that parameter to its address, so `lower-lit` gives it no entry spill and
the body loads its fields through the pointer argument; a generic body's
parameter of a memory-only type parameter is bound so too, and
`lower-arg-conventions`' callee half rebinds an instance that closes it
register-passable (`entry_rebinding`), as upstream's `lowerFuncOp` does. The
pass's caller half (`spilled_call_operands`) stores each such operand — one an
owned regular parameter, receiver, or `var **kwargs` collector binds — into a
temporary of its own and passes that temporary's reference, upstream's
`owned_in_mem` operand; before elaboration a call still passes the value, which
`inline-parametric` stores into a fresh allocation when it splices the call
(`EntryBinding::Stored`). The verifier's operand types accept that reference at
the `var` parameter, and Pliron passes it as a pointer, as it passes a `mut`
one, a keyword collector through a function value included. `inline_cost`
prices the temporary as the ops it is, the store of a call's in-place result
into it nothing, as upstream's call writes that result into the `owned_in_mem`
temporary itself. `lower-arg-conventions` (`transforms::lower_arg_conventions`,
`crates/mojito-dialect/src/transforms/mem_2_reg.rs`, R787, R1268) is that
callee half: each `read` or owned parameter of a register-passable type
(`TypeDeclInfo::register_passable`) that `mem-2-reg` would promote, or `sroa`
split, were it stored at the entry, gets a fresh local every mention of it
names, stored from one read of the parameter at the entry (a `lit.ref_load` copy of
a type whose copy is the value itself, else a whole-root `lit.ref_load`, which
runs no copy constructor), so the call ABI's slot is read once and the local is
split or promoted; which parameters qualify is the region promotion's own
judgment (`variance`) and `sroa`'s census (`splittable_parameters`), the
parameter counted as stored at the entry. So a `read q: Q` of a
`TrivialRegisterPassable` struct read as `q.a` and `q.b` becomes two
`mojito.field_get`s of the argument's value, where a memory-only `Pt` keeps its
field loads through the slot, as at the pin. `mem-2-reg` then promotes the
instance's locals too, whose types the instance closed. It folds what only an
instance knows: the elaborator answers a parameter read (`Const::Param`) with
an ordinary scalar `const`, so the operators over it fold and an `if` it
decides keeps its taken arm, and a copy whose type substitution made trivial is
forwarded. A dispatched `x.copy()` whose instance makes the receiver a built-in
arrives as such a copy: the elaborator writes it as the receiver's copy
(`mojito_dialect::transforms::method_calls::builtin_copy`, by
`copies_builtin_receiver`), as `Copyable.copy`'s body `Self(copy=self)` is at
that `Self`. A receiver read through a `ref` binding (`for value in values:
value.copy()`) folds the same way: the instance keeps the substituted generic
register type, which types a whole-root load of a reference root by its
referent, as lowering and both backends read it. An instance's register and
slot types are the generic the emitter's types with its bindings substituted,
never re-derived from one another, as upstream's elaborator substitutes a
generator body's types.

- **Dead symbols.** Upstream runs `EliminateDeadSymbols` straight out of the
  elaborator and again after the function pipeline (`Pipeline.cpp`). So does
  Mojito: `finish_concrete` runs `eliminate-dead-symbols`
  (`mojito_dialect::transforms::eliminate_dead_symbols`) over the elaborator's
  `kgen.func` ops on each side of the pipeline, rooted at the entry roots, the
  requested entries' instances, and the compilation's exports
  (`Compiler::with_exports`). Every concrete call names its callee, so a
  method, constructor, or overload nothing names goes, an inlined method of a
  live struct included (R1939); a live struct keeps only the lifecycle members
  its member table names that a live body's drops, copies, and moves run, the
  one member lookup by type the backends make. The pre-elaboration run keeps
  every method of a live struct and every member of a live overload family
  instead, since the elaborator resolves a generic body's calls by family and
  by type. The instances the elaborator made only to run a compile-time
  application on the VM, such as the `paramfor_*` stubs, `range` iterator
  methods, and `$comptime$` thunks, leave the concrete program. Compile-time
  evaluation runs fragments built apart (`Specializer::record_fragment`), so
  the pruning changes no evaluation. The elaboration counts keep only the
  instances that remain. Upstream runs both symbol passes out of the elaborator
  at `-O0` too, and `EliminateDeadSymbols` again after its mandatory lowering,
  so the pre-elaboration switch keeps them: with it off, `finish_concrete` runs
  the elaborator's symbol passes before `MANDATORY_PIPELINE`'s passes after
  `lower-memory`, and `eliminate-dead-symbols` alone after them (R2799). The
  dialects' `eliminate-dead-symbols` (R3226) walks each type, constant, and
  declaration op by its own handles with the same `SymbolTable`.

- **Duplicate functions.** Before that first dead-symbol run, upstream's
  `EliminateDuplicateFunctions` keeps one of each set of identical functions,
  and so does `mojito_dialect::transforms::eliminate_duplicate_functions`
  (R990), the first of the elaborator's symbol passes `finish_concrete` runs.
  Functions are identical when their bodies are by Pliron's `region_eq`, MLIR's
  `isRegionEquivalentTo`, locations included, with each reference to the
  function itself spelled alike, as MLIR's region equivalence compares values
  by where they are defined (R3313), and their ops carry the same location and
  attributes but their symbol. The first of each set stays and every other's
  references are pointed at it with `replace_symbol_uses`, MLIR's
  `replaceAllSymbolUses` over the references an op holds itself; that can make
  callers identical, so the pass repeats until no set merges. A function stays
  under its own name when anything else reaches it: an entry root, an export,
  or a use `SymbolTable` finds that the rewrite does not reach, such as an
  implicit callee or a symbol a type names, found by counting one against the
  other. A struct's member table entry is no such use: as upstream's
  `replaceAllSymbolUses` redirects a witness table, the pass points an entry
  naming a merged member at its survivor (R1006), so `Sparrow.fly` and
  `Sparrow.eat`, both `pass`, merge. A call carries a compile-time argument as
  an attribute, as upstream's does, so an instance holds no register for it,
  and callers apart only by an argument their callee does not take merge with
  their callees. A generic callee is the same: a generic function has no
  run-time value, and upstream's `kgen.call` names it, or the
  `#kgen.param.decl.ref` of the binder holding it, as an attribute, so once the
  call through its register folds to the callee's direct call the elaborator
  erases the register's definition
  (`Instantiation::erase_unread_generic_callees`), with the whole-slot reads
  and the local slot a body without the pre-elaboration pipeline spills the
  callee through, once only stores, declarations, and drops mention it; a
  generic function's register or slot still read fails the concrete check.

- **CSE.** `cse` (`transforms::cse`,
  `crates/mojito-dialect/src/transforms/cse.rs`, R845) is MLIR's `CSE`: it
  walks each region's dominator tree, which for a region's one block is that
  block, with a scoped table, and an op free of effects that a dominating one
  matches (mnemonic, attributes, operands, result type) is erased, its result's
  reads renamed. Free of effects is not `would_be_trivially_dead`: a constant,
  a literal materialization, a size or type-name query, a parameter list's
  address, a field or variant-tag read of a value register, a SIMD
  construction, cast, or shuffle, or a built-in operator (no operator method,
  no `raises`, every operand a built-in scalar or SIMD type), as MLIR's
  arithmetic and comparisons are (R1270). Each of those operators is trivially
  dead too (R3003, R3004), a division included, since a trap is no memory
  effect, and a duplicate of a division is dominated by the identical
  operation, which traps first. A read of storage or through a reference (a
  load of a slot, `mojito.ref_make`, a load through a reference, a field read
  through a reference) has only a read effect, and as MLIR's `CSE` does for an
  op whose only effect is a read (R929), `cse` erases it only when an identical
  read earlier in the same block matches it with no op between that may write:
  the walk counts writes, every op counting but those free of effects, reads,
  declarations, and copies and drops of a register-passable trivial value that
  run no code (which upstream does not emit), a region op counting through what
  its regions hold, as MLIR's recursive memory effects do, a `try` always; a
  read that misses shadows the entry it matched for the rest of its scope. Only
  a result of a register-passable trivial type
  (`TypeDeclInfo::copy_is_identity`: a scalar, pointer, SIMD vector of any
  width, `StringLiteral`, or a struct declaring `TrivialRegisterPassable`), or
  a reference handle, is merged, as upstream's parser holds only such a value
  in an SSA value (R930). A register is a value no reader writes, so a merged
  one's consuming readers copy it: the Pliron callee of an owned parameter of
  such a type copies the aggregate the caller's pointer addresses into a slot
  of its own, as upstream passes the value by value, rather than writing
  through to the caller's register, and the VM's `mojito.store_to_mem` copies its
  operand rather than taking it. A value of any other type may own what a
  consuming reader takes, so it is never merged. Each merged result and operand
  has one definition the walk has passed on the dominating path, since the
  emitter does not verify that a definition dominates its reads. The Pliron
  backend lowers the region tree in order, each op's regions before the block
  after it, so a definition `cse` reuses is lowered before its reads. The
  pre-elaboration pipeline's fourth round runs it on each generator too (R926),
  as upstream's does, over the structured body: a region sees what is available
  at its op and its own arguments, and what it defines does not leave it, so
  sibling regions (an `if`'s arms, a `match`'s cases) never share an op, as
  MLIR's region scoping has it. A generator's `SIMD[dtype, width]` result
  merges whatever its parameters, since every instance is register-passable
  trivial; a register of a parameter type (`T`) is never merged, since an
  instance may own memory. The concrete program's `cse` runs over the
  elaborator's `kgen.func` ops (`mojito_dialect::transforms::cse`, R3227), by
  the same rules over the effects each op declares
  (`mojito_dialect::effects::op_effects`).
- **The seam.** `mojito_dialect::transforms::finish::ConcretePipeline` is the pipeline the concrete
  program runs through, `Optimizing` or `Mandatory`, and names its body
  passes; `compiler::finish_elaborated` and `kgen_to_llvm::finish_staged`
  hand their names to `finish_concrete`, which runs each over every
  concrete function but `__toplevel__`, on the driver thread after the
  elaborator returns (timing counters are thread-local, and the
  elaborator runs on its own deep-stack thread). It runs under the
  `post_elaboration` `--timings` span. `native::mono` and
  `native::elaborate` do not run it: the driver runs the pipeline, which
  the elaborator knows nothing of.
- **Source locations.** Upstream's `kgen.source_loc` (`kgen.source_loc`)
  carries its own call-site chain, innermost first: lowering starts it at the
  op's span, and each splice of `inline-parametric` or `automatic-inline`
  relocates it as MLIR's inliner relocates an op, an `@always_inline` or
  automatic callee's sites gaining the call as their next frame, a `nodebug` or
  `builtin` callee's taking the call's location alone. The elaborator's op
  carries the point of each site beside it: the elaborator places each
  generator as it imports it (`lowering_detail::Placement`), and
  `lowering_detail::{place_for_interpreter, place_for_lowering}` place what
  elaboration made before the passes run, the lowering's also unnaming the
  values. The op counts the frames inlining added to it
  (`mojito_inlined_frames`): each splice adds one, whatever its level, and the
  import, which the emitter's form gives no count, takes the chain's length
  past its first site, a lower bound, since a `nodebug` splice put one site in
  place of the chain. `canonicalize` folds the op once that count exceeds
  `inline_count`, as upstream's inliner counts `inlineCount` down past zero
  before its fold, to the site `inline_count` frames out, saturating at the
  outermost; so `source_location()`'s own body keeps its op until a `nodebug`
  splice puts its call's site in place. The VM reads one left as its reported
  site (`SourceLocations::Reported`, `machine/dialect.rs`) and
  `lower-kgen-to-llvm` converts one
  (`mojito_dialect::kgen::constant::resolve_source_loc`). The placement takes
  its points from the driver because only the driver holds source text
  (`locations::SourceTexts`): a span is a byte range, and the entry compiled
  from memory exists nowhere else. The VM evaluates an op a compile-time
  application meets to the pin's `<unknown location in parameter context>:0:0`
  (`SourceLocations::Placeholder`).
- **Final passes.** The pipeline's body passes come in two parts: the program's
  generators run `lower-lit` before the elaborator reads them, so the
  elaborator builds its instances lowered, and `final_body_passes`, every pass
  after `lower-lit`, `lower-arg-conventions` first, runs over the `kgen.func`
  ops. The elaborator's symbol passes open that second part
  (`mojito_dialect::transforms::finish::finish_concrete`, which
  `kgen_to_llvm::finish_staged` runs for the lowering and
  `compiler::finish_elaborated` for `run`, `exec`, and
  `CompiledProgram::module_at`).
- **Recount.** Each body pass returns whether it changed the body, `false`
  being MLIR's `markAllAnalysesPreserved`. Once the program is finished, the
  driver recounts the `ElaborationCounts` (`ElaborationCounts::recount`, from
  each generator's `GeneratorCount::instance_names`), so
  `concrete_instructions` measures what the backends receive. Every count walks
  regions: a region op counts as one op beside its regions' own.
- **Callers.** `compiler::finish_elaborated` (`Compiler::execute_on`,
  `CompiledProgram::module_at`, and `artifact::run_artifact`) and
  `kgen_to_llvm::finish_staged` (`mojito_pliron::compile_staged`).
  The compile-time applications the elaborator runs on the VM read the
  elaborator's unfolded fragments.
- **The switch.** `MOJITO_PRE_ELABORATION=0` and
  `Compiler::with_pre_elaboration(false)` turn this pipeline off along with the
  pre-elaboration one, so the `pre_elaboration::*` differential covers both.
  What the switch never turns off is the symbol passes around the pipeline
  (§Dead symbols) and `MANDATORY_PIPELINE`, which `finish_concrete` runs over
  the concrete program in their place (`ConcretePipeline::Mandatory`):
  `lower-arg-conventions` (`transforms::lower_arg_conventions`), then
  `mem-2-reg` over the temporaries it leaves, as the pin runs `Mem2Reg` between
  `LowerArgConventions` and `AutomaticInline` at every level (R2988), then the
  `always-inline` pass (`transforms::automatic_inline`,
  `crates/mojito-dialect/src/transforms/automatic_inline.rs`). Upstream's
  `LowerArgConventions` is lowering, not an optimization: a template's
  by-address `read` operand an instance proves register-passable is loaded at
  the call at every optimization level
  (`assets/ok/read_argument_convention_at_compile_time.mojo` prints the same
  with the switch off). And upstream's `@always_inline` holds at every
  optimization level, so every always-inline callee, of any flavor or size, is
  inlined, callees first: the pass is `automatic-inline` at upstream's `-O0`
  (`Admission::Automatic` at threshold 0, `automatic_inline_threshold`), with
  no nested pipeline, as upstream's builder adds none below level 1. It follows
  the calls of always-inline callees alone, which give upstream's splices for
  every program the pin accepts, since the pin rejects a cycle of always-inline
  calls. Its callees are instances, so a concrete method of a parametric struct
  binds no owner (`Admission::after_elaboration`), and its splice adds nothing
  upstream's `inlineRegion` does not, as `automatic-inline`'s does not. Each
  inlined scope with a single exit is folded into its caller
  (`simplify_cf::fold_inlined_scopes`), as upstream's `AutomaticInline` folds
  each `inlineRegion` reports single-exit (`foldTrivialLoop`, in the deferred
  debug-info sweep at `-O0`). The guaranteed `sroa`, `mem-2-reg`, and
  `canonicalize` follow, as the pin runs them at every level, so an inlined
  `llvm_intrinsic`'s immediate operand is its constant (R2167). An
  always-inline body's `call_location()` so reports its caller either way, and
  a builtin constructor of a zero-size result never reaches a backend as a call
  (R2158). A `read` argument an instance of a generic caller still passes by
  address (`mojito.ref_make`) to a parameter of a value type binds the place,
  not the address (`passes_address`: the call's `ref<P>` operand at a `P`
  parameter, `addressed_operand`). A parameter bound to a handle
  (`Binding::Handle`) takes it from such a by-address register, never from a
  place's or register's `RefType` type, and a bound place is a caller's
  reference, for the inferred `mut` binder and for a store in place, when its
  root is a `ref` binding (`binds_reference`).

### Op Effects

Upstream's elaborator, interpreter, and LLVM lowering see only the KGEN, POP, and
HLCF ops `LowerLIT` leaves, plus `lit.try`. Mojito's see those and the `mojito`
ops with no upstream counterpart. `mojito_dialect::inventory::DIALECT_OPS` lists
every op, and [`vm-instruction-set.md`](vm-instruction-set.md) those the VM runs.

Each op declares its own effects, as an MLIR op does through
`MemoryEffectOpInterface`: it implements `MemoryEffectsInterface`
(`crates/mojito-dialect/src/effects.rs`), whose `effects` answers pure or any of
`READS`, `WRITES`, `MAY_TRAP`, `CALLS`, `ALLOCATES`, and `FREES`, over its operands and
attributes where they differ (`mojito_dialect::effects::Effects`). An op that
does not implement it may do anything (`op_effects`), as MLIR reads an op with
no interface.

No op builds a pack as storage of its own in a concrete module. An owned
heterogeneous collector is upstream's owned `VariadicPack`, and every literal
struct of values (a `Tuple`'s storage, a source location's) is a
`kgen.struct_create`, its element read a `kgen.struct_extract`. No drop does
either: the elaborator writes every drop as its parts' destructor calls
(`transforms::storage_parts::destroy_storage`).

Pliron's lowering refuses an op no pass converted by its own name
(`kgen_to_llvm/legality.rs`), and the VM loads every op it does not run as
`Op::Unsupported`, which traps only when control reaches it.

An op that carries a declared function's signature checks that signature: a
`kgen.generator`, a `kgen.extern_generator`, a `kgen.func`'s source declaration,
and a trait's `lit.fn` (`kgen::declared_signature`). A method's first input is
its receiver, `self`; positional-only arguments, a positional collector,
keyword-only arguments, and a keyword collector stand in that order; an error
and an in-memory result are the last inputs; and a parameter's input type, pog,
and declaration are of one kind. A reader of a declaration can then rely on
those.

The ops' own verifiers hold their operands. Upstream's `pop` lane ops take lanes
of one scalar or SIMD storage type, or `Bool`, never a pointer, a string, or a
struct. With the program's declarations, `kgen::call::verify_symbol_uses` refuses:

- a copy naming no constructor of a value or payload whose copy runs code. A copy
  is a bit copy unless it names its `__copyinit__`, as upstream's
  `IsTriviallyCopyable` answers (`TypeDeclInfo::copy_runs_no_code`), so neither
  backend copies a value by its type.
- a `kgen.call` whose callee is no program function, as upstream's names a
  `kgen.func`. The runtime services a library body needs (`std.os.abort`'s report
  and trap, `_write_float`'s digits) are `pop.external_call`s, and `len`,
  `range`, `abs`, `min`, `max`, and `input` are library functions with no checker
  builtin beside them.
- a `mojito.call_method` with no resolved method, or one naming no program
  function, so neither backend answers a method by name.

A copy of `Variant` storage whose copy runs code is the elaborator's tag switch
(`transforms::storage_parts::copy_storage`, over the `CopyParts` the elaborator
answers): as upstream's `_DefaultVariantStorage.__init__(copy=)`, a
`kgen.variant_is` test per alternative whose arm is the `mojito.variant_copy`
naming that alternative's `__copyinit__`. It writes the payload's copy in place in
fresh storage, upstream's `unsafe_write(copy=)` through `pop.variant.bitcast`, so
no move follows it.

The passes that ask what an op does to memory read its effects:
`cse::free_of_effects` and `hoist-trivial-invariants`' speculatability. So
`kgen.struct_create`, as upstream's `kgen.struct.create`, is pure: `cse` merges
two identical constructions, and `hoist-trivial-invariants` moves an invariant one
out of a loop.

## Stage 8: Register VM

Module:

```rust
crates/mojito-vm/src/machine/mod.rs
```

The register VM executes the elaborator's concrete `kgen.func` ops and
nothing else: production hands it the finished module
(`Backend::run_module`), in which every call names an instance, and the
elaborator hands it each compile-time application's fragment
(`Backend::load_fragment`, then `Backend::evaluate`). A parametric op or
constant it meets is a compiler invariant error, never a runtime branch.
It runs a concrete function as upstream's elaborator runs one on its
interpreter, over an emulated byte address space at the native data
layout [`native-abi.md`](native-abi.md) fixes
([`vm-memory-plan.md`](vm-memory-plan.md) is the design record):

- an address is `allocation_id << 32 | byte_offset`; id 0 is null and ids
  are never reused, so a stale address names a dead allocation
  (`machine/memory.rs`)
- an allocation holds its bytes, a per-byte init mask, its kind (a
  frame's `Stack`, `Heap`, read-only `Constant`, `Comptime`, or
  unreadable `Code`), and a liveness flag
- a register holds the bytes of its type's layout in its frame's register
  block, with an init mask (`machine/registers.rs`); an op reads it through its
  static type, and nothing dispatches on a runtime tag
- a variable is a slot of its frame's stack allocation, at an offset fixed
  when the function loads, as a native frame holds its
  `pop.stack_allocation`s
- a value has its native form: a struct its C layout, `String` an
  `MjString`, a `Variant` its payload union and `u32` tag, a closure its
  `{invoke, env}` pair, a `Bool` one byte, a `bool` vector one bit per lane
- a type with no native layout (`!kgen.target`, `!kgen.deferred`, a type
  or trait value) is held in the frame's attribute table, as upstream's
  interpreter holds an attribute; holding one is legal only under
  compile-time evaluation
- calls push an explicit frame, so neither nesting nor recursion grows the
  host stack

A function loads once (`machine/load.rs`, its ops decoded by
`machine/dialect.rs`, upstream's `FunctionIRBytecode`): each register's offset in the block, each call's
callee index, and each field read's and place projection's byte offset are
fixed then, from the `LayoutCx` Pliron lays the same types out with. The
VM sees no place: `lower-memory` made each one a GEP chain by its
`place_address` rule, so the VM and the native backend address one place
alike. Constants, interned literal text, function values, and
compile-time arguments are written by the one materializer
(`mojito_dialect::materialize`), whose byte images and relocations
Pliron shares; a result leaves the VM frozen from its typed bytes
(`Freezer`, `machine/comptime.rs`), a constant at its static type.

Every diagnostic is a check on bytes. A checked load of a scalar or an
address over a byte holding no value traps (`runtime::UNINIT_READ`); a
move-out clears its slot's init bits. An op over undefined bytes leaves
its result undefined, as LLVM's poison does, so a vector load carries
poison until a lane of it is read. Use after free, double free, a dangling
stack address, and an out-of-bounds access trap by the allocation the
address names. An op no corpus program or library body spells is
`RuntimeError::Unsupported("vm: <op>")` when control reaches it.

The frame is:

```text
function index and region cursor
register block (bytes + init mask)
variable slot addresses into the frame's stack allocation
an initializer's `out self` storage
its closures' environment records
attribute table
return continuation (destination, raise edge, consumed storage)
```

### Function Calls

A call names its callee's index, fixed at load, and passes its operands
positionally: concrete ops have already matched, converted, and defaulted them.
The VM pushes a frame, allocates its stack storage, copies each by-value
operand's bytes into its parameter slot or binds a by-address operand's
address, runs the callee, and writes its result to the call's destination.

For a homogeneous `var **kwargs: T` collector, the checker leaves explicit
parameter binding unchanged and type-checks unmatched keyword values as `T`.
The same logic participates in generic inference and in free, instance, static,
and bounded-trait method selection. As upstream's call emission does, the call
builds the collector: `filled_defaults` emits the implicitly linked,
self-hosted `StringDict[T]`'s empty constructor into a forwarding slot, one
`_insert` per unmatched keyword in call-site order (keyed by the keyword's
`StringLiteral`), and passes the slot at the collector's position, the call's
last operand, as a `callee(**kwargs^)` forward passes its dictionary. Every
other keyword operand moves to its parameter's slot (`place_positionally`), so
the call is positional. A forward binds the collector alone: a keyword no named
parameter claims beside it is rejected, as at the pin
(`mojito_ast::call::bind_keyword_forward`). The VM and Pliron bind that operand
to the collector's slot whole, an owned argument, and the verifier rejects a
call of a keyword-collecting callee that passes none at its slot. A call
through a function value or a `def(...)` bound is filled by its function type,
its `*args` collector included (`call_operands_into`), and the emitter builds
the same ops (`mojito_emit::collector_rules::{keyword_collector_type,
collected_keywords}`). `mut`, `ref`, and memory-only `read` parameters bind the
address their operand is, as upstream's callee binds the `!lit.ref` its
`lit.call` passes; a reference operand at a by-value parameter passes its
referent's bytes, as `lower-arg-conventions` loads it natively. Bare `ref`
remains parametrically mutable and may not write in an unspecialized body.

Overloaded calls arrive at the VM resolved to an instance; the VM answers
no call by name. A constructor is an ordinary call whose `out self` is the
caller's destination storage, which the callee initializes in place.

### Method Calls

Method calls are normal function calls with a receiver convention:

- `self` is parameter slot 0, the call's first operand
- a by-address receiver (`mut`, `ref`, or memory-only `read self`) binds the
  address its operand is, as does a borrow of a slot holding a reference,
  so a `mut self` mutation writes the caller's storage directly; an owned or
  `deinit` receiver binds its value, and the call consumes a `deinit`
  receiver's place; a `def(...)` bound's callee is such a `read self`
  receiver, so a closure storage whose body writes a `var` capture writes
  the caller's storage
- ordinary `mut` and `ref` method parameters bind their operands' addresses

A subscript is such a call of the instance the elaborator selected, since
the emitter names it as its accessor's call; the VM never chooses a dunder
by name or arity.

### Moves And Drops At Runtime

Static ownership analysis rejects invalid moves before execution, and the
verifier's slot-end rule makes every slot's state static, so the VM tracks no
move state. `lower-memory` makes a move a plain `pop.load` of the source's
storage, as at the pin, or a call of the `__moveinit__` the elaborator names;
the source keeps its init bits. The VM's per-byte init mask records only
whether storage has been written since its `pop.stack_allocation` or
`mjrt_alloc`: a checked scalar load of a byte never written traps as a read of
uninitialized memory. Drop elaboration has already spelled every destructor
call, and concrete ops hold no `mojito.destroy` or
`lit.ownership_mark_destroyed`, so a destructor reaches the VM as an ordinary
call of the instance the drop names.

### Exceptions And Non-Normal Flow

A raise writes its error, at its static type's layout, to the error slot
of the raising call's caller and sets the call's raise flag, as
`lit.error_return` hands the error back along the call's raise edge, so a
typed error's fields survive. An error no function catches ends the run
as `RuntimeError::Raised`, its message read from the error's bytes, as
`mjrt_unhandled_error` prints it.

Each frame steps its body with a region cursor (`machine/regions.rs`), the VM's `transferControlFlowTo`: the frame's position is a path from its block
list through each `if`, `loop`, `match`, and `try` it is inside, over the
blocks and region ops the loader laid out (`LoadedBlock`, `RegionOp`). Entering an op
pushes a level for the region it runs first and binds that region's
arguments, and each region terminator (`yield`, `if.elifcond.yield`,
`break`, `continue`, `match.next`, `match.complete`) moves the position,
binding the values it carries all at once. A `break` or `continue` resolves
by `RegionFrame::names`, the rule Pliron shares.
A call in any region is a pushed frame, so neither nesting nor recursion grows
the host stack. Reaching `hlcf.unreachable` is a runtime error.

A `try`, as upstream's `TryOp::interpret`, enters its body as one more
cursor level. `lit.try.yield` ends a part: the body moves to the `else`
region when there is one, and otherwise, like the end of `except` or
`else`, leaves the `try`, binding the values it carries to the `else`'s
arguments or the `try`'s results. A raise naming a `try`
(`lit.try.raise`) unwinds the cursor to that `try`'s body, enters the
`except` region its handler index names, binds the values it carries to
that handler's arguments, and binds the error to the handler's variable; the label names a `try` of the same
function, so the frame stack is untouched. A `return`, `break`, or
`continue` crosses `try` levels as it crosses any other, and each
`finally` it crosses already ran before it, copied there by the emitter.
A raise out of the function takes its call's raise edge in the caller,
untouched by every `try`.

The rule is:

- a body raise naming the `try` goes to its `except`
- `else` runs only after normal body completion
- every other outcome leaves the `try` as it is

## Runtime Values And Builtins

Module:

```rust
crates/mojito-vm/src/runtime.rs
```

`runtime.rs` holds the VM's vocabulary, not its values: `RuntimeError`
and the trap messages, and the host text its libc emulation writes. A value is
bytes at its native layout (Stage 8). The lane arithmetic, casts,
reductions, and intrinsic folds both engines compute live in
`mojito_dialect::mlir` and `mojito_dialect::llvm_intrinsic`, shared with
Pliron's constant folding and the elaborator's, so no backend keeps its
own copy of a scalar rule.

`size_of[T]()` and `align_of[T]()` are upstream's library bodies in
`std.sys.info`, not VM helpers. Their KGEN attributes
`#kgen.param.expr<get_sizeof|get_alignof, #kgen.type<T>, target>` are parameter
expressions (`target::layout_query`) no fold touches. Only the elaborator
answers one, from the shared `native::layout::LayoutCx` under the target
operand once it is the
compilation's (`layout_query_answer`), each declared struct the type reaches
laid out from its declaration, a generic instance's fields at its arguments
(`InstanceLayouts`). This keeps target layout below the checked-waist without
duplicating layout policy in either backend. The elaborator answers one
wherever it stands in an expression (`InstanceContext::layout`,
`mono/evaluator.rs`): `comptime if
size_of[Int]() == 8` and `flag[size_of[Int]() == 8]()` fold alike.

The compilation target is answered the same way. Upstream's
`_current_target()` returns `#kgen.param.expr<current_target>`, which the
check keeps symbolic (`target::current_target`), so
one checked program serves any `--target`, `--target-cpu`, or
`--target-features`. The elaborator answers it with the `!kgen.target`
attribute `NativeTarget::kgen_target` builds from its native target, and
`target_has_feature` and `target_get_field` over it fold in the parameter
domain (`ParamOp::TargetHasFeature`, `ParamOp::TargetGetField`). The
attribute has no LLVM type: a function returning one runs only as an
elaborator request, as for `!kgen.deferred`.

`external_call["callee", ReturnType, num_fixed_args=n](args...)` is the one
host boundary below the stdlib: a builtin over the closed libc callee table
`mojito_dialect::ffi::CALLEES`. The checker (`checker/ffi_calls.rs`) accepts
only an allowlisted callee (any other name is a contextual error), checks each
argument and the declared return type against the C prototype, and types the
call as never raising. It records the call as the decided op
`MlirOpKind::ExternalCall { symbol }`, upstream's `pop.external_call` that the
library `pop.external_call` body emits, over the call's arguments; the emitter
lowers those as a call's arguments (a temporary view anchors its loans across
the op) and emits a `pop.external_call`, whose result type is the declared
return type. Every backend reads the callee from the op's `symbol`; concrete
verification checks the operand and result types against the table's prototype.
The VM (`machine/host.rs`) executes each callee on Rust's standard library with
libc's observable contract — return value, an `errno` slot behind
`__errno_location`, bytes written through pointer arguments at their native
layout (`readdir` produces glibc `dirent` images, `__xstat` fills the caller's
`_CStat`) — over a descriptor table where fd 1 appends to the captured stdout
and `setenv`/`unsetenv` write a per-VM overlay; the native backend declares the
C function on demand and calls it. No compiler-private `_mojito_*` crossing
exists for I/O. `print(sep=, end=, flush=, file=)` is the same builtin with
keywords: the VM joins the cells and writes them to the captured stdout or, for
`file=`, through its descriptor table; the native backend routes every piece of
such a call through libc `write` on the descriptor that `file`'s
`BorrowedFileDescriptor` views instead of `mjrt_write_stdout`.

The `with` statement is a checker desugar (`checker/with_stmt.rs`, spliced by
`checker/desugar.rs`), not a lowering construct: the manager's declared
`__enter__`/`__exit__` methods select one of a few ordinary statement shapes
(`VarDecl`, `Try`, `If`, `Raise`, `Expr`), the checker checks that desugar in a
block scope, and the seal of the body splices the desugar into the
checked tree in the statement's place. The emitter, the ownership
analysis, and the backends therefore never see a `With` node. Each synthesized
node's identity is derived from the statement's (`SyntaxId::derived`), so every
rebuild of one statement's desugar names the same occurrences. The one
compiler-private spelling it emits is `_mojito_keep_alive(name)`, a statement
the emitter lowers to the existing `lit.ownership_use` liveness anchor (resolved
through the argument's checked binding, so a later block rebinding the same
`as` name anchors its own slot): it keeps the manager — or a consuming
`__enter__`'s result standing in for it — alive to the end of the block without
a copy or a move, while an `as` binding is an ordinary local destroyed at its
last use, as the pinned Mojo does. The unbound result of a non-consuming
`__enter__` is not anchored: it is a discarded temporary destroyed before the
body runs.

A manager with an `__exit__` that takes an error gets upstream's
`parseSingleWithStmt` shape in a raising context. An inner `try` sets a flag and
moves the body's error into a slot of the type that `__exit__` names. The one
`finally` of an outer `try` then calls the overload the flag selects, and
raises the error again when the overload returns false. Each call is the
manager's last use on its path, so either may take it by `var self` or
`deinit self`. The slot is marked initialized from its declaration, so that
both paths into the `finally` agree on it, and the mark of its end takes that
back where no error was stored. These are the ownership markers the bundled
library spells, which the checker admits over a desugar's hidden names too
(`is_hidden_binding`).

A sequence destructuring assignment (`[t0, t1] = value`) is the second
statement the checker desugars, through the same splice (`checker/desugar.rs`,
which also owns the `Synth` node factory): upstream's list-pattern store is a
straight line of ordinary calls and stores, so it is not the tuple extraction
plan the emitter lowers. The desugar anchors the value once (`ref $seq<id> =
place` made immutable, or `var $seq<id> = value`), calls the raising
`std.builtin._stubs.check_list_length` before any store, then reads each
element through `$seq<id>.__getitem__(i)` and stores it into its leaf, the
leaf's own subexpressions evaluating after the read; a nested target
destructures a hidden `$elem<id>` the read was bound to, and its own desugar is
spliced in turn. A star makes the length check a minimum; a suffix after it
starts at a hidden `var $suffix<id> = $seq<id>.__len__() - k`, read once, the
star's target takes the slice subscript `$seq<id>[i:$suffix<id>]`
(`$seq<id>[i:]` when the star is last), `*_` included, and the suffix's
elements are read at `$suffix<id>` and `$suffix<id> + k`.

A destructuring `for` target (`for a, b in pairs`, `for [f, *rest] in rows`,
`for p.x, p.y in pairs`) is the third desugar, upstream's `Bind` pattern: the
loop binds each element to a hidden immutable `$for<id>` through the ordinary
iteration protocol, so a yielded reference is never copied, and the target's
store (`target = $for<id>`, `place = $for<id>`) is checked as the first
statement of the body, its bare names declaring immutable leaves. The desugar is
recorded by the target and names its binder; the splice rewrites the target to
that one leaf and prepends the store to the body, whose own sequence desugar is
then spliced in turn. A comprehension clause binds the same hidden binder and
holds the same statements (`CheckedComprehensionClause::For::target`), spliced
alike, which the emitter builds at the start of the clause's loop. The splice is
a `MutVisitor` that reaches every block before the walk descends into it, lambda
bodies included. The leaves of a destructuring statement take slots, in source
order and after its value, so a leaf that shadows a parameter
has a slot of its own. A comprehension's collection takes its slot where the
comprehension is evaluated, ahead of those of its clauses' loops. The emitter builds the
nest from the checked clauses where the expression is evaluated
(`Emitter::comprehension`), between the construction of the empty collection and
its move out of its slot: each `for` clause by the `for` statement's own
`Emitter::{open_for, close_for}` with the rest of the clauses as its body, as upstream's
`emitComprehensionsAnd` calls `emitForStmt`, each filter an `hlcf.if`, and the
innermost step the element's insertion.

A call through a trait bound that leaves out a requirement's default runs the
requirement's default, as in current Mojo, even though an instance clone
reaches the witness nominally: the requirement's declaration carries the
default attribute, as upstream's requirement function type does, and the call
materializes it. The check types each bodiless requirement's defaults at its
trait, before any body (`Checker::check_requirement_defaults`), against its parameter types in
its trait's scope, `Self` the trait's `_Self` as a trait member reads it, and
its own binders in scope, numbered as its signature numbers them, so a conversion (`None` into `Optional[Int]`) is
recorded at the trait. A trait method declaring a parameter default is a
lowering unit (`LoweringUnit::TraitMember`) whether or not it has a body, and
the emitter lowers a bodiless one's defaults (`emit_defaults`) into
`FunctionTypes::defaults`: a literal or a conversion of one as its constant,
any other default as the lifted `$default$Trait.method$param` function over the
binders it reads, the trait's `_Self` and the requirement's own.
`filled_defaults` then fills a call of a trait-dispatch symbol, a method call
or a subscript, from the trait member's declaration when the requirement has a
body, else from the requirement the bound declares (`DefaultedCallee`), binding
the requirement's own binders to the compile-time arguments the call solved
(the `CheckedCallee::instantiated_args` the check records at a call through a
bound, else the recorded expression over the caller's binders, else the
constant its register holds, else the binder's default) and the `_Self` of the
trait declaring the member or requirement to the receiver
(`requirement_self_bindings`). Every checked signature holds a default as an
attribute (`SignatureDefault`), a literal constant or an evaluated default, as
the lowered declaration does. A default may solve the binders its parameter's
type names, as upstream's call binds them from the default's typed attribute
when it leaves the argument out (`s: StringSpan[O] = StaticString("d")`): the
check solves them in the one solve a call passing the default would bind them
in (`Checker::solved_default_parameter`), and the signature carries the solved
type (`CallableOriginSignature::default_solves`, `MethodSig::default_solves`),
which a call omitting the argument adds to its own solve as an argument of that
type. A signature's registration checks its defaults, as upstream's
`emitDefault` types them with the signature, so a caller's body reads its
callee's whichever body is checked first: `def_signature` a function's, and
`Checker::check_member_defaults` a method's, a trait member's, and a
requirement's, with the declaration's own parameters in scope but no argument
and no fact of its `where` clause. What the check records of a default waits
for the default's node, which its statement's root enters. A nested `def`'s
defaults are checked with its statement, in the body that declares it. The
checked declaration records the solved type at
`AnnotationSite::{FunctionParamDefault, MethodParamDefault}`
(`CheckedSignature::default_param`), the type `emit_defaults` evaluates the
default at.

The VM is a consumer of the elaborator's concrete `kgen.func` ops at the
native layout, not a second checker.

## Unsupported Constructs

Unsupported constructs should be explicit.

Preferred behavior:

- parser accepts Mojo-like syntax when possible
- checker rejects unsupported semantics early when it can
- the emitter refuses by name what it does not lower (`EmitError`)
- VM reports a clean `RuntimeError::Unsupported`
- tests assert unsupported behavior instead of allowing panics

This is important because mojito parses more syntax than it fully implements.
A clean unsupported error is part of the architecture.

## Fixture And Test Relationship

The architecture is reflected in test layout:

- parser tests check AST shape
- checker tests check type and semantic acceptance/rejection
- emission tests check what the emitter builds, which slots a body declares
  included
- ownership tests check move analysis
- drops tests check ASAP destruction
- VM tests check execution
- `assets/` fixtures exercise whole-pipeline behavior

Accepted `.mojo` programs belong in:

```text
assets/ok/
```

Ownership-specific fixtures belong in:

```text
assets/ownership_ok/
assets/ownership_error/
```

The asset harness turns examples into executable documentation. A feature is more
real when it has a fixture.

## Architectural Boundaries

### Checker vs Lifetime Check

The checker should answer questions that are local to declarations,
expressions, types, and calls.

`check-lifetimes` should answer questions that require control flow:

- has this value been moved on all paths?
- has it been maybe-moved on one path?
- where is the last use?
- where should destruction occur?
- which branch edge needs a cleanup block?

### Emitter vs Ops

The emitter owns the number of each slot, every statement, expression flattening, places, and
which op does what. A feature that needs a loop's or an `if`'s shape, or the
order of subexpression evaluation, belongs there or later.

### Ops vs VM

The ops should preserve enough semantic facts that the VM does not need to infer
language rules from source syntax.

The VM may still hold runtime metadata such as struct field layouts and function
signatures, read from the checked declarations.

### Runtime vs Backend

The runtime module owns value operations. The VM owns execution order, frame
management, calls, jumps, drops, and exception flow.

This separation makes it possible to add another backend later without
reimplementing every scalar/list/string/SIMD rule from scratch.

### The Artifact Boundary

An artifact is written in format 2 (`docs/artifact-format.md`): the
program's own module, its package linked into it, verified, carrying `mojito.artifact_version`, and printed
once in a fresh context with its given names kept
(`dialect::artifact::write_artifact`). `dialect::artifact::read_artifact`
reads it back (parse, version, op, symbol, and parameter verifiers, then the
declarations its ops carry). Format 1, the text of an earlier IR, is
retired (`docs/non-goals.md`).

`artifact::run_artifact` composes the
artifact reader
with the elaborator, `compiler::finish_elaborated`, and `Backend::run_module`
(the CLI `exec` subcommand's engine): the artifact is a drop-elaborated
program, which may be generic. A module's generators are elaborated where
they were read (`native::elaborate::elaborate_module`) and become the
elaborator's `kgen.func` ops from its entry roots, finished with the
optimizing pipeline, as a compiled source program is. It is not drop-elaborated or
ownership-analyzed again. The composition lives in
`src/artifact.rs`, beside rather than inside `Compiler`: the artifact path
deliberately bypasses the source pipeline.

The serialized program is already drop-elaborated: re-running drop
elaboration is unsound because it is not idempotent, and the pre-drop
ownership analysis has no meaning after it, so verification at load is the
consumer's gate.

`mojito emit-mir [FILE]` exposes the producer boundary for files or standard
input. It prints only the post-drop artifact, in format 2, accepted by `mojito
exec`, so the two commands compose directly in a pipe. Every shared runnable
conformance case executes both from the compiled program and after textual
serialization/loading; output and observable bindings must agree.

This is a Mojito format, not a generic interchange standard. A compact binary
encoding may later share the same schema.

## Current And Future Pressure Points

The main pressure points are:

- CTFE function-body execution uses restricted VM execution, while nested
  generic requests return to the same structural specialization worklist
- compile-time declaration generation is deliberately structural: reflection
  selects parsed declarations through `comptime` control flow rather than a
  string-to-AST macro channel
- ABI-sensitive reflection such as byte offsets belongs to the future native
  backends; VM reflection exposes semantic field indexes and checked projections
- every op is typed and verified; checked capture and
  binder facts reach the emitter without source-name/span reconstruction. The remaining
  compatibility boundaries are name-based callee fallbacks kept only for the
  unchecked phase-test path and nominal callable-conformance facts in
  `Declarations`
- source modules and packages are flattened after lexical namespace resolution;
  compiled `.mojoc` artifacts remain future distribution tooling
- trait support is intentionally incomplete; in particular, associated
  compile-time types are monomorphic, so origin-parameterized iterator families
  must reach the ops first
- abstract trait-dispatch subscripts are verified from their complete
  checker-retained argument/result requirement and retargeted to a concrete
  method only at execution
- exception modeling is structured, not a fully general unwind-edge IR
- nested-function and capture support should match Mojo's non-escaping patterns
  without growing into a general escaping-closure system
- more library types can migrate from runtime/compiler support into self-hosted
  modules as the language subset gets stronger
- diagnostics should continue moving from "correct" to "pleasant"

## Mental Model

Read the compiler from the middle outward:

1. The dialects' ops are the contract.
2. The emitter numbers a body's slots, then builds its statements.
3. Module linking assembles imported declarations into one program.
4. Comptime elaboration erases compile-time control and materializes constants
   before runtime checking.
5. The checker prevents unsupported or ill-typed programs from reaching the
   emitter.
6. Analysis proves ownership and inserts destruction.
7. The VM executes what the ops say.

That is the core architecture of mojito after parsing.
