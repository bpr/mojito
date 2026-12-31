# Parameter expressions as typed canonical attributes

A value argument such as the `n + 1` of `Buf[n + 1]` is a **parameter
expression**. Every phase holds one as a typed, immutable, canonical node, an
attribute class of the interface `ParameterAttr`
(`mojito_dialect::kgen::attr_interfaces`) behind the handle
`kgen::param::ParamKey`, so two expressions it can prove equal are the same node, and
`Buf[n + 1]` is the type `Buf[1 + n]` before any value is supplied. This note
records the representation, the pin evidence behind each rule, and how the
payload re-homed into the dialects.

**The Rust form this note was written about is gone** (R3586, 2026-12-29). The
rules and the pin evidence below still hold, and the attribute's constructors
keep them. The sections spell the types as they were when each was written:

| In this note | Now, in `mojito-dialect` |
|---|---|
| `ParamExpr` | `kgen::param::ParamKey` |
| `ParamKind` | The classes of `kgen::param::{attrs, type_attrs}`, `lit::attrs`, `lit::origin`, `mojito::param`, and `mojito::origin`, and a constant's own class |
| `TypeShape`, `StructValue`, `Field`, `BindParams`, `Conforms`, `Trivial` | `TypeParamAttr`, `LITStructAttr`, `StructExtractAttr`, `BindParamsAttr`, `TypeConformsToTraitAttr`, `TypeIsTrivialAttr` (R3789) |
| `Reflect`, `ReflectQuery` | A class per query (R3789), such as `StructFieldNamesAttr`; `kgen::param::type_value::ReflectionQuery` names one |
| `ParamKind::Op`, `ParamKind::Apply` | `ParamOperatorAttr`, an application its opcode `apply` (R3787), and a class of `pop::attrs`, `kgen::param::attrs`, or `interp` for each operation upstream has one for (R3788, R3802) |
| `ParamContext`'s constructors | The module of `kgen::param` for each kind: `operator`, `boolean`, `comparison`, `list`, `generator`, `struct_value`, `proposition`, `target`, `type_value`, `memory`, `value` |
| `param_expr::fold` | `kgen::param::scalar`, over the arithmetic of `kgen::param::arithmetic` |
| `ParamBindings`, `ParamContext::{replace, evaluate}` | `kgen::parameter_evaluator::ParameterEvaluator` |
| `MetaTy` | The attribute's own type, a `TypeHandle` |
| `CtValue` | A class for each kind: a type or a trait (`kgen::param::type_attrs::TypeParamAttr`), a function or a generator (`kgen::param::callable`), memory (`interp`), an `i1` or `ui8` (Pliron's `IntegerAttr`), an `index` (`mojito::integer::IntegerAttr`), any other constant of lanes (`kgen::param::simd::SIMDAttr`), a literal, a string, a dtype, `None`, a target, or a deferred attribute (`pop::literal`, `mojito::string`, `kgen::param::constants`), and an aggregate (`kgen::param::aggregate`, `kgen::param::attrs::ParamListAttr`, `pop::attrs::ArrayAttr`, `lit::attrs::LITStructAttr`) |
| `Ty`, `TyKind`, `TyArg` | `TypeHandle` over a dialect's type, `PayloadTyArg` |
| `SimdDtype`, `SimdWidth` | `SimdDtypeSlot`, `SimdWidthSlot` |
| `GenericConstraint`, `ParamConstraint`, `ConstraintVerdict` | `ConstraintKey`, with `kgen::constraint::Verdict` |

Code anchors: `crates/mojito-dialect/src/kgen/param.rs` and its modules
(`ParamOp` in `param_op.rs`, `ParamId` and `ParamRef` in `binder.rs`,
`ParamError` in `error.rs`, the order of operands in `order.rs`),
`kgen/parameter_replacer.rs`, and `kgen/parameter_evaluator.rs`.

## What a node is

A `ParamExpr` is an `Arc` handle to `{ fingerprint, meta, kind }`. Every node
has a checked meta-type and is built by a canonicalizing constructor on a
`ParamContext`; there is no unchecked construction path.

| Kind | Meta-type | Contract |
|---|---|---|
| `Constant(CtValue)` | from the value | Closed: no free parameter in the value, its type, or below it. All thirty `CtValue` forms project here. |
| `DeclRef(ParamRef)` | the declaration's | A declared parameter of an enclosing declaration. Identity is `ParamId { owner, slot }`; the spelling is diagnostic metadata. |
| `IndexRef { depth, index }` | the slot's | Slot `index` of the signature binder `depth` levels out. |
| `Op { op, operands }` | checked per opcode | A primitive in canonical form. |
| `Identical(a, b)` | `Bool` | Whole-value identity, distinct from numeric `==`. |
| `Conforms`, `Trivial` | `Bool` | Contextual queries over a Type-meta-type subject. |
| `TypeShape(Ty)` | `Type` | A type with free typed references; a closed type folds to a Type constant. |
| `Select { elements, index }` | `Type` | Finite type selection, the payload of `DependentType::Parameter`. |
| `PackQuery` | `Bool` / `Int` | A query over a pack operand, as upstream's `pop.variadic.size` and `TypeList` queries take one: the pack binder's `DeclRef`, or the list a substitution bound it to. Only the elaborator decides one. |
| `Hole { kind, token }` | explicit | Reserved unknown/unbound. No source construct produces one; it is a boundary error at MIR. |

`MetaTy` is `Value(Ty)`, `Type`, `ReflectedType`, the compile-time aggregates
(`Tuple`, `List`, `Dict`, `Set`), and the reserved `ParamList`. `Type` is not a
runtime `Ty`, so it has no place in that lattice.

`CtValue` stays the concrete transport. `CtValue::Param(String)` is gone:

- A residual is never a `CtValue`. A type's value argument holds a
  `ParamExpr` (`TyArg::Val`), a closed one as its constant node, so a type
  argument has one representation of each constant.
- A slot whose value arrives later (a callable-value parameter the VM
  reifies, an origin's undecided `mut=`, a struct's own unbound argument)
  is no `CtValue`: it is the binder's own declaration reference
  (`ParamKind::DeclRef`, `TyArg::deferred`), as upstream's undecided
  parameter is its `#kgen.param.decl.ref`. Since schema 1.247 it is
  written as any residual is.
- `CtValue::Marker(CtMarker)` is an elaborator-private classification of a
  name (a runtime local, a declared struct name, an origin parameter of the
  struct being walked). It stands for no parameter and no value.

`CtExpr` is gone too: a value parameter's default, a conditional callable
default's condition, and a dependent index are `ParamExpr`s.

## Interning, equality, hashing

`ParamContext::shared()` is a handle to the one context of the process
(R609). Every handle builds in the same table (`mojito_types::uniquer`), so an
expression is one node whichever phase builds it, a decoder included. Upstream's
`mojo` also makes one `MLIRContext`, for the packages it loads and the program
it compiles. The bundled package's types are decoded once per process and shared
by every program it compiles, so its context cannot be one compilation's.
Entries are weak: a node goes when its last handle does.

Equality compares the addresses of two nodes' canonical nodes and never their
structure. Hashing is the cached structural fingerprint, never an address.
Operand order (`Ord`) is kind, then payload, then type, read from the
nodes' structure (`param_expr::order`) as upstream's `ParameterAttr::compare`
reads sub-elements: a shorter list first, two types by their Pliron types'
names, two `DType`s by code. It is never printed text, a pointer, an
allocation order, a randomized hash, or a source location. Where it differs
from the pin's is R3709.

A `Ty` is uniqued alike, by the hash of its variant (`TyKind`), and everything
the variant reaches derives `Hash`.

Equality leaves out a folded construction's `Spelling` and a `ParamRef`'s name.
Two such spellings are two nodes of one class (`is_one_node`), each holding the
class's canonical node, so they are equal and each shows its own
(`a_context_keeps_each_spelling_of_a_struct_value`,
`a_binder_reference_keeps_the_name_it_was_built_with`). Upstream's
`#kgen.sugar` holds its canonical attribute, and `isEqualCanon` compares those.

`TyArg` equality is derived: a value argument is its node, so a constant
compares by its declared type and its value.

## The normal form, and why it is this small

The normal form must be **no stronger than the pinned Mojo's**: Mojito may
reject what the pin accepts, never the reverse. These were probed against
`Mojo 1.1.0.dev2026082605 (dd957314)` on 2026-09-20, each as a generic
`def f[...](var x: Buf[A]) -> Buf[B]: return x^`:

| `A` → `B` | Pin | | `A` → `B` | Pin |
|---|---|---|---|---|
| `n + 1` → `1 + n` | accepts | | `-n + n` → `0` | **rejects** |
| `(n + 1) * 4` → `n * 4 + 4` | accepts | | `0 - n` → `-n` | **rejects** |
| `n + n` → `2 * n` | accepts | | `-n` → `-1 * n` | **rejects** |
| `n - 1 + 1` → `n` | accepts | | `-(-n)` → `n` | **rejects** |
| `n * 1 + 0` → `n` | accepts | | `-(n + 1)` → `-n - 1` | **rejects** |
| `n - n` → `0`, `0 * n` → `0` | accepts | | `n - m` → `-m + n` | **rejects** |
| `2 * n - n` → `n` | accepts | | `n // 1` → `n` | **rejects** |
| `(n + 1) * (n + 1)` → `n * n + 2 * n + 1` | accepts | | `(n * 2) // 2` → `n` | **rejects** |
| `n * m` → `m * n`, `n + m - m` → `n` | accepts | | `n * n` → `n ** 2` | **rejects** |
| `n * n * n` → `n * (n * n)` | accepts | | `n + 1` → `n + 2` | **rejects** |
| `n << 1` → `2 * n` | accepts | | | |

So typed integer `+`, binary `-`, and `*` form a sum of products with
collected coefficients (`Polynomial` in `param_expr.rs`), and a left shift by
a constant is a multiplication. **Everything else is an opaque atom of that
polynomial**: unary `-` on a symbol, `//`, `%`, `**`, `>>`, and the bitwise
operators. In particular unary negation is *not* multiplication by `-1`, and a
power is never expanded — the planning pass expected both, and the pin refutes
both. `assets/ok/param_expr_normal_form.mojo` pins the accepted column;
`assets/type_error/param_expr_{unequal,opaque_negation,power_unequal}.mojo`
pin rejections.

Rules the constructors keep:

1. Machine `Int`/`UInt` coefficients wrap at 64 bits; literal coefficients are
   exact. A literal constant beside a machine operand takes the machine type.
2. A zero coefficient drops its monomial, unless the monomial holds a partial
   atom (`//`, `%`, `**`, a shift), whose possible evaluation error a
   cancellation must not erase.
3. Expansion is budgeted at `MAX_MONOMIALS` (4,096). Past it the constructor
   returns `ParamError::Budget`; no half-normalized node exists.
4. `and`/`or` flatten, fold constants, drop duplicates, and sort (where the
   pin's are a selection, R2070). `not x` is `x ^ True`, so double negation
   cancels. `!=` is `not ==`; `>`/`>=` swap.
5. A `Bool`'s `&`, `|`, and `^` are its builtin dunders over its
   `!kgen.scalar<bool>` storage (`pop.simd.and`/`or`/`xor`), and one
   canonical form (`BoolDomain`) serves the `Bool` and its storage, which
   `struct.extract` and `struct.create` map node by node
   (`build_bool_image`). `&`/`|` flatten, sort, drop repeats and the
   identity constant, and fold the dominating one; `^` folds its constants
   into one parity bit, so `~b`, `not b`, and `b ^ True` are one node. The
   pin's `Mojo 1.3.0.dev2026110105` probes (2026-11-09) bound the rules:
   it folds `b & ~b` to `False` but keeps `b | ~b`, keeps `b ^ b` (no
   repeated operand cancels), applies no De Morgan or distribution, and
   keeps `b & c` apart from `b and c`. `assets/ok/bool_storage_parameter_fold.mojo`
   and `assets/type_error/bool_param_*.mojo` pin both columns.
6. Numeric `==` of identical total operands is `True`; an integer `==` whose
   difference is a nonzero constant is `False`. Anything else is residual.
7. Machine floats are never reassociated; outside the integers an operator
   folds constants and is otherwise opaque with its operand order kept.
8. A closed operator whose fold fails (a division by zero) stays a node, so an
   untaken branch retains it unevaluated and `require_constant` reports it.

Different nodes mean **not established equal**, never *proved unequal*.

## Replacement is not evaluation

`ParamContext::replace` is what type identity sees; `evaluate` is what a
required value uses. They differ, because the pin does:

| Program | Pin |
|---|---|
| `def grow[n: Int](var x: Array[Int, n + 1])`, called `grow[3](Array[Int, 4])` | accepts — the polynomial re-folds |
| `def halve[n: Int](var x: Buf[n // 2])`, called `halve[8](Buf[4](7))` | **rejects**: `Buf[Int(4)]` is not `Buf[(Int(8) // Int(2))]` |
| `var b: Buf[8 // 2] = Buf[4](1)` | accepts — a literal expression folds when written |
| `where n // -2 == -4`, applied at `n = 7` | **rejects**: lacking evidence |
| `struct Holder[n: Int, m: Int = n // -2]`, `Holder[7]` | accepts, `m` is `-4` |
| `def f[n: Int](x: Tagged[-n])`, called `f[2](Tagged[-2]())` | accepts — a negation folds |
| `def g[n: Int](w: B[n / 2])`, called `g[7](B[3]())`; `where n / 2 > 1` at `n = 5` | accepts — `pop.div` folds |

So replacement rebuilds the polynomial through the canonicalizing constructors
and leaves a call as it is. A `//`, `%`, or `**` over a `SIMD` value is one,
the application of a dunder that is not `@always_inline("builtin")`
(`operator::applies_dunder`), and stays one even over constant operands, as
written too: `Buf[Int(3) ** 2]` is not `Buf[9]`. Every other atom is a
builtin `pop` op (`-`, `/`, `&`, `|`, `^`, `<<`, `>>`), which the pin
simplifies, so it folds over constant operands (`ParamContext::rebuild`). A type argument and a `where` operand replace. A default, a
dependent index, the MIR verifier's dependent instantiation, and native
monomorphization evaluate (`replace`, then `fold`).
`assets/type_error/param_expr_{unfolded_atom,where_unfolded_atom}.mojo` and
`assets/ok/param_expr_fold_routes.mojo` pin the three behaviors.

A conditional parameter (`a if c else b`, and an `and` or `or`, which are one)
is narrowed by all of them: its condition is replaced first, and once that is
constant only the arm it takes is replaced, as upstream's
`ParameterEvaluator::narrowCondOp` does. The other arm may have no value
(`n < 2 and conforms_to(Ts[n], Copyable)` for an `n` past the pack), and may
hold a call that never returns (`assets/ok/parameter_cond_taken_arm.mojo`).

Replacement is simultaneous and capture-avoiding. A nested generic callable's
own binders mask same-spelled name bindings and sit one signature level
further in; a replacement value's free signature indices shift past the
binders it crossed. `ParamBindings` binds by `ParamId`, by signature frame, and
— the source-lookup adapter for callers holding a declaration's own name map —
by name, with an identity entry always winning.

## Binder identity

A checker-produced reference is owned by its declaration: a struct's
parameters by the template's name, a `def`'s by its name, a method's by
`Struct.method` (`binder_owner`/`Checker::method_binder_owner` in
`checker/annotations.rs`). An overloaded `def` or struct method is owned by
its declaration-relative owner (`pick@decl1`, `Box.get@decl2`), so two
overloads never share a binder; the check spells the symbol it lowers to
from its typed signature afterwards and records it. The elaborator's binders take the same ids: it numbers a
binder by `TypeParam::binder_slot`, which skips the erased origin
parameters as the checker's classification does. A `$` clone demangles to its template, so it shares
its template's parameters rather than minting fresh ones, and repeated
discovery rounds agree. Same-spelled parameters of unrelated declarations are
different parameters.

That exposed the sites that used to work because two spellings coincided:
fieldwise construction now binds the struct's value parameters into its field
types, and a non-parameterized associated alias binds the full instance
environment (`substitute_at`), which is what closes `S[Int, 3].Alias`.

A generic callable contract's own binders are `$contract` slots, numbered by
position (`ParamId::signature_slot`), so two contracts spelled alike are one
type by construction. `def[w: Int](…)` and `def[n: Int](…)` are two types, as
at the pin, and one conformance identity (`contract_identity`).

The checker opens a declaration's value parameters as a scope level beside its
type parameters (`push_param_scope`; `tparams.pop()` closes both), which is
what lets a free `def`'s bare `n` resolve in `Buf[n + 1]`.

A type binder has the same identity. `ParamDecl::{Type, Value}` carry their
`id`, minted once where the checker classifies a declaration's parameters
(`classify_params_in_scope`), and `Ty::Param { binder: ParamRef, .. }`
compares by it while printing its spelling. Every type substitution is a
`TySubst` (`HashMap<ParamId, Ty>`) built by zipping a declaration's own
`ParamDecl`s to its arguments, so no builder needs an owner argument; the
source lookups (`tparams`, `lookup_tparam`) and `where`-clause operands stay
name-keyed, since a clause names its binder. Checker-made parameters no
declaration owns carry a synthetic owner (`synthetic_binder`: `Some[Trait]`,
the intrinsic signatures, a probe; `pack_element_view_binder` for a bounded
pack-element view; `member_binder` for a parameterized associated member's own
`[params]`, numbered by source position and re-derived at each application).

Two sites only worked while spellings coincided. The elaborator's source
rewrite substituted an enclosing binder into a callable contract whose own
binder had the same spelling (`apply[T, F: def[T](T) -> T]`), so the clone's
contract lost its binder and a call through `f` could not infer it
(`rewrite_type` and `substitute_source_type_binding` now shadow a contract's
own `type_params`); and trait conformance compared method shapes with their
binders' spellings, rejecting a witness spelled `push[X: Hasher]` for a
requirement spelled `push[H: Hasher]` (`method_satisfies_requirement` now
compares both shapes through `contract_identity`, whose
binders are `CONTRACT_BINDER_OWNER` slots).
`assets/ok/trait_method_binder_spelling.mojo`,
`assets/ok/same_spelled_type_params.mojo`, and the `comptime_test`
`callable_contract_binder_shadows_the_enclosing_binder` pin the three; the
pinned Mojo accepts all three.

The MIR text writer emits a binder's `owner`/`slot` on every `param`,
`type_param`, and `value_param` record (schema 1.2); a 1.0/1.1 binder reads
as one identity per spelling (`$mir-1.1:<name>`). The elaborator's
declaration metadata names a binder by its declaration (the template, or
`Struct.method` for a method's own binder) and its slot among all the
declaration's parameters; its environment is still keyed by name. Native
monomorphization still binds a value binder by spelling (`docs/roadmap.md`).

## One folder

`param_expr::fold::fold_infix` is the only implementation of compile-time
scalar operators. The checker's `eval_ct` and `build_ct`'s `Infix` arm, the
elaborator's `eval_infix` (which no longer evaluates each operand three times,
and no longer manufactures identifier ASTs in `eval_infix_values`), native
monomorphization's `eval_ct`, and the canonicalizing constructors all call it.
Name resolution, lazy `and`/`or`, membership, CTFE, reflection, and
diagnostics stay with their owners.

Pin-confirmed corrections it carries (`assets/ok/param_expr_arithmetic.mojo`,
`param_expr_overflow.mojo`):

- Machine `Int` `//` and `%` floor toward the divisor's sign. The elaborator
  and native monomorphization used Euclidean division, so `Int(7) // Int(-3)`
  was `-2` and is now `-3`.
- Machine `Int` and `UInt` `+`, `-`, `*` wrap at 64 bits instead of reporting
  an overflow; `Int.min // -1` is `Int.min`.
- A literal beside a machine operand converts to the machine type and wraps
  (`Int(9223372036854775807) + 1` is `Int.min`). True division still promotes
  to an exact float.

Observed and deliberately **not** adopted: at the pin a compile-time `//` or
`%` by zero yields `0`. Mojito keeps the structured error — a rejection the
subset rule allows.

## Three-valued constraints

`Checker::constraint_verdict` returns `ConstraintVerdict::{Proven, Disproven,
Residual(proposition)}`. `GenericConstraint` remains the source-facing adapter;
`constraint_proposition` lowers it under an environment, and the connectives
are the context's, so there is one `and`/`or`/`not`. A leaf the bindings
decide is a constant, a leaf over a residual value is its canonical
expression, and a leaf whose parameter has no binding is an unknown
proposition. `ConstraintOperand::Expr` carries an arithmetic operand
(`n + 1`).

The pin requires evidence at **every** application, symbolic ones included
(`invalid call to 'below': lacking evidence to prove correctness`). So a
residual is neither accepted nor reported as false:

- `eval_generic_constraint`, the Bool every selecting consumer uses, is
  `verdict.is_proven()`. `not` over a residual is a residual, so a missing
  binding no longer turns into an acceptance under negation.
- `validate_constraint_in_environment` accepts a residual only when the
  enclosing declaration's own `where` assumes the same canonical proposition
  (`declared_propositions`, `assumptions_prove`). Canonical operand
  order makes `where k == n + 1` evidence for `n + 1 == k`. There is no solver.

`assets/ok/param_expr_where_assumption.mojo`,
`assets/type_error/param_expr_where_{false,residual}.mojo`, and the checker
test `param_expr_residual_is_not_false` pin this.

## Boundaries

- `TyArg::Val` may hold a residual under a checked declaration binder.
- `Ty::Simd` holds typed slots (`SimdDtype`, `SimdWidth`): a symbolic lane
  dtype or width is a parameter expression a generator's MIR keeps (see
  *SIMD slots* and *Register types*).
- MIR keeps scoped references and pure expressions that instance binding
  supports. `verify-parameters` checks every binder a body names and the kind
  of every expression (*Register types*); `validate_dependent_bindings_in`
  rejects a hole and an out-of-range or mistyped signature slot in a
  callable contract. `types_compatible` refuses two distinct residuals over
  the same parameters (`residual_arguments_conflict`) instead of treating a
  shared parameter as a wildcard.
- The VM materializes no residual or deferred value. A parameter constant
  (`Const::Param`, a pack query read as a runtime value) is the one
  expression a body runs: the elaborator folds it per instance, so concrete
  MIR never holds one.
- Native monomorphization closes a residual under the mono environment or
  reports the contextual unsupported boundary; lowering sees concrete types.
  Layout is asked only of a concrete type (`LayoutError::Symbolic`), and the
  elaborator answers every layout query (`kgen.get_sizeof`,
  `kgen.get_alignof`) under the compilation's native target, so concrete
  MIR carries the constant.
- `symbol::mangle` returns `Result<String, NonConstantSpecialization>` and
  validates the whole key before writing it. `specialized_method_values`
  returns `None` for a residual value and skips only a deferred callable slot.
  The erased-origin owner marker is `SpecializationKeyPart::ErasedOrigin`, not
  a value. Every concrete encoding is unchanged
  (`param_expr_closed_specialization_keys`).
- The driver's `closed_generic_argument` separates *replayable* (a deferred
  callable slot, an origin) from *closed*; a residual value names no instance.

## MIR text schema 1.1

MIR text is gone (R3286 deleted its reader, R3508 its writer). At schema 1.1
the writer printed 1.1 and the reader accepted 1.0 and 1.1. Concrete `ct_*`
spellings are unchanged.

```text
ct_expr(<param-expr>)          a residual value argument
ct_deferred(name)              before 1.247, a deferred slot (a `binder`
                               record from 1.5); read as its reference
dependent_parameter(<param-expr>)

param_constant(<ct-value>)
param_decl_ref  { owner: "sym", slot: N, name: n, type: <meta> }
param_index_ref { depth: N, index: N, type: <meta> }
param_expr      { op: add, type: <meta>, operands: [ ... ] }
param_identical { left, right }
param_conforms  { subject, trait }
param_trivial   { lifecycle, subject }
param_type_shape(<type>)
param_select    { elements: [ ... ], index }
param_list_get  { list, index }
param_reflect   { subject, query }
param_pack_query { pack, query }  (`pack` a `binder` record from 1.6)
param_apply     { function, type, args, evaluated }  (from 1.14)
operand_expr(<param-expr>)     an arithmetic constraint operand
param(<param-expr>)            a parameter constant (from 1.20)
```

`<meta>` is `meta_value(<type>)`, `meta_type`, `meta_reflected`,
`meta_tuple([...])`, `meta_list([...])`, `meta_set([...])`,
`meta_dict([meta_entry { key, value }])`, or `meta_param_list(<meta>)`.

Parsing re-enters the constructors, so a parsed expression is canonical
whatever order the text spelled it in, and a `param_expr`'s recorded type must
be the type it builds to. A 1.0 artifact's `ct_param(name)` translates through
the value parameters the artifact declares: exactly one declared type gives a
typed reference, none gives an unbound reference in value position and an error in
expression position, and several are an error — a 1.0 reference carries
nothing that chooses. 1.0 forms in a 1.1 artifact are errors.

## Re-homing into a parametric dialect

Payloads and canonicalization are independent of storage, so the move is a
re-homing, not a redesign. R3046 landed its attribute half in
`crates/mojito-dialect` (`docs/notes/hlcf-dialect.md`
§Parameter attribute):

| Here | Parametric dialect |
|---|---|
| `ParamKind` payloads | A `#[pliron_attr]` class that implements `ParameterAttr`, held by a `ParamKey` (Pliron 0.20.0's `Uniqued<AttrObj>`), children keys. Identity is finer than `ParamExpr` equality: spellings and binder names are kept. |
| `uniquer::Unique::new` | `Uniqued::new(ctx, payload)` on import, which saves the node as it is. |
| raw construction | `ParamContext::decode`, the exporter's raw builder, as upstream's generated parser has one beside the canonicalizing builder; an exported operator must be a fixed point of `kgen::param::operator::rebuild`. |
| `Ty` inside a payload | A `TypeHandle`: the type's upstream-named Pliron type (`crates/mojito-dialect/src/types.rs`), a callable's `kgen.func` or `kgen.generator` among them. |
| `MetaTy` | `TypedAttrInterface::get_type`: `kgen.type`, `kgen.param_list`, or a value domain's own type (R3074), from `MetaTy::value`'s one canonical spelling. |
| `DependentType::Parameter` | The equivalent of `!kgen.param<expr>`, folded away when it becomes a type constant. |
| `ParamConstraint` | A constraint attribute plus separate location/message metadata: `ConstraintKey`, whose algebra is `kgen::constraint` (R3776). |
| ordering | `kgen::param::order`, the one walk of `param_expr::order` over keys and type handles. A fold asks its `same` whether two keys are one parameter, since a key is finer. |
| folding | Every operator folds on the attribute (`kgen::param::operator`, R3542, R3706, R3707), and every other node in the constructor of its kind (`kgen::param::{generator, list, proposition, struct_value, target, type_value}`, R3545, R3706, R3708). The check compiles an expression to the attribute (R3777) and applies a callable to attributes (R3778). Its facts hold the attribute too (R3585). |
| replacement | `kgen::parameter_replacer`, the walk, and `kgen::parameter_evaluator`, the bindings (R3545). The passes replace through both (R3717). |
| queries | `kgen::parameter_evaluation_context`, which the evaluator asks once a parameter's parts are replaced (R3718). The elaborator answers from the declaration ops (R3558), and the `Checker` from its declaration tables (R3776). |
| `CtValue`, `CtLane`, transfer facts | `CtValue` is no longer the compiler/VM boundary: a compile-time result returns as an attribute (R3562, W6.25). R3586 (W7.21) deleted `CtValue`. |

A `UniquedKey` is an untagged index, so raw keys from two contexts are never
compared; cross-context clone re-interns. No upstream Pliron addition is a
prerequisite. The KGEN definitions consulted are `KGENAttrs.td`,
`KGENAttrInterfaces.td`, `KGENEnums.td`, `KGENTypes.td`,
`ParameterEvaluator.h`, `ParameterReplacer.h`, and `UnifiedFolding.h`.

`param_list.get` is landed (`ParamKind::ListGet`, built by
`ParamContext::list_get`); see *Pack elements* below. `param_list.tabulate`
and `param_list.concat` are landed too (`ParamKind::ListTabulate`,
`ParamKind::ListConcat`): `TypeList.reverse()` is upstream's tabulation of
the list's length whose element `i` is `list[length - 1 - i]`, its index the
one slot of the tabulation's own binder (`IndexRef { depth: 0, index: 0 }`),
and a `param_list.get` over either folds through it. The length of a list is
its count, a pack's length query, or the sum of a concatenation's, so no
`param_list.size` node exists. Hooks left for adjacent work:
`param_list.reduce`, and the per-element queries (`all`, `any`, `contains`)
over a computed list; the residual
discharge API for the by-value `rebind` gap; the four-outcome unifier
(`solve_value_args` binds a direct reference and leaves any other residual as
an equation) for variadic-constructor inference.

Generators are landed too (R808). A parameterized `comptime` declaration
read unapplied is `CtValue::Generator` (`#kgen.gen`: its parameters over a
body naming them by binder identity), typed `TyKind::Generator`
(`!kgen.generator`, spelled `__generator_type[idx: Int] Int`). Applying a
generator is `ParamKind::BindParams` (`#kgen.bind_params`), built by
`ParamContext::bind_params`: binding every slot of a constant generator is
its body replaced at the arguments; binding some is the generator over the
rest, `None` standing for upstream's unbound `?`; binding a type member
read unapplied (`T.get`) is the member's application (`T.get[4]`), so `g[4]`
over `comptime g = T.get` and `T.get[4]` are one node; and a generator
still a parameter (`G[3]`) stays a node, which replacement rebuilds through
the constructor, so substituting `G` folds it. A generator binds a
generator-typed parameter when `types::generator_converts` holds:
parameter lists alike position by position, names aside, and a result
that coerces. There is no open generator node: every source spelling in
scope reaches a `BindParams` over a closed generator or a member read.

A call of an `@always_inline("builtin")` `__init__` is a struct value (R1525):
`ParamKind::StructValue`, built by `ParamContext::struct_value` from the
fields the body stores, which `fold_builtin_bodies` folds once at the
declaration (`FoldedBody::Fields`) and `called_application` replaces at the
call's arguments. The pin identifies a folded construction by its fields
(`L(n, 0)` over `self.v = v + w` is `L(n)`) but shows it, and infers through
it, by the call (`Tagged[L(1, 2)]` does not solve `n` of `Tagged[L(n)]`), so
the node keeps the call's `Apply` as a `Spelling` that equality, hashing,
and order ignore: `Display` prints it, `solve_applied_args` matches it, and
the elaborator answers the node by running it. A field read through the
node is the stored field. The context keeps each spelling a node of its own
(`is_one_node`), at any depth of an expression or a type.

A builtin method with `self` whose body builds a struct value (R1526), an
operator's dunder among them, folds to that value respelled as the method's
own `Apply` (`respelled_struct_value`), which `Display` shows in operator
form for a dunder (`(L(n) + L(1))`), as the pin shows the call.

## Pack elements

A variadic pack that is still a parameter is a binder of meta-type
`ParamList(Type)`, the first constructor of `MetaTy::ParamList`. Its element
at a compile-time index is `param_list.get(pack, index)`, wrapped in
`DependentType::Parameter` like a finite `Select`. Construction canonicalizes:
a constant type list is a `Select` (one normal form for a bound pack and a
checked type sequence), which folds to the element at a constant index; a
list that is still a parameter keeps the residual node, a constant index
included, because the pin types `self.storage[0]` over an unbound pack as
`Ts.values[0]`, never as a concrete type. A `comptime for` variable is the
index's binder, owned by its loop. A pack bound to types one of which is
still open is one value argument, the tabulation of its count over a
`Select` among them (`ParamContext::type_list`, `TyArg::type_list`), never a
tuple of types. A value pack bound to values one of which is still a
parameter is the list node listing them (`ParamKind::ListLiteral`,
`ParamContext::value_list`), upstream's `#kgen.param_list<[…]>` attribute,
never a tuple holding a residual; a constant index reads its element. The node is a register type a generator may
carry (*Register types*); no body carries one into MIR before the type-pack
stage of `docs/roadmap.md` (R2).

Three decisions shaped the checker side.

- **Identity and capabilities are separate.** The dependent type is what
  substitutes, renames, and compares. A bounded `Ty::Param` *view*
  (`Checker::opaque_element`) is what conformance, method lookup, operators,
  builtins, and the lifecycle predicates read, so the existing `Ty::Param`
  rules apply unchanged. A result computed over a view gets its element back
  (`restore_pack_elements`). The alternative, teaching every `Ty::Param` site
  the dependent form, touches well over a hundred matches.
- **A spread is one starred `Ty::Param`.** `Tuple[*Self.Ts]`,
  `__RuntimeTuple[*Self.Ts]`, and `__VariantStorage[*Self.Ts]` hold the pack's
  own `Ty::Param` as their only element (`types::pack_spread`), which is how a
  struct's `Self` already spelled its pack argument. A new `Ty` variant would
  have touched every type visitor in six crates. The pin rejects a spread
  beside other arguments, so the one-element rule loses nothing.
- **No verdict is per body and typed.** Where the symbolic path has no rule,
  the checker raises `TypeError::SymbolicBoundary` and that body alone is
  left to the executable check. Matching error text against shell names, and
  abandoning the whole run, is kept only for `DType`- and vector-keyed shells.

What the pin licenses, probed in `conformance/probes/pack_*.mojo`: the pack's
declared bound and a conjunctive method `where` (either spelling) license a
trait use of an element; a struct-header conditional conformance, a
disjunction, and a `comptime if` guard do not.

## SIMD slots

`Ty::Simd { dtype: SimdDtype, width: SimdWidth }`: each slot is `Known` (a
`Dtype`, an `i64`; `Known(-1)` is still the `SIMD[dt, _]` inference
wildcard) or `Expr(ParamExpr)`, the parameter expression a template names —
a `[dt: DType]` binder bare or as `Self.dt`, `width`, `2 * n`, `Self.width`.
`types::simd_ty_from_slots` is the only constructor of a symbolic vector
type: it folds a closed expression to `Known` and two known slots through
`canonical_simd_ty`, so `Expr` never holds a closed expression and slot
equality is type identity. `rewrite_ty` rewrites each slot and rebuilds
through it, which is how `Scalar[Self.dt]` closes to `Float64` at
`Vec[DType.float64]` and to the caller's `dt` at `Vec[dt]`.

Three decisions shaped this, against the pack precedent above.

- **Typed slots, not a view.** A pack element has a trait bound to view it
  through; a symbolic lane's capabilities are the SIMD surface itself. Every
  checker site that gates on the dtype (`&` on an integer lane, `/` on a
  float one, `select` on a mask, the reductions, `__fma__`) asks
  `SimdDtype::licenses`, which a known dtype answers and a symbolic one
  grants: the constraint is the instantiation's to check, as upstream defers
  `constrained[...]`. A dedicated `Ty` variant or a `Ty::Dependent` encoding
  would have hidden in the `_ =>` arms of those sites.
- **Literals splat, scalars do not.** `types::splats_to` admits an integer
  or float literal into a symbolic lane and refuses `Int`, `Float64`, a
  sized scalar, and `Bool`, which is what the pin rejects
  (`assets/type_error/simd_symbolic_scalar_operand_rejected.mojo`).
- **A lane fact carries its slots.** A SIMD construction's dimensions,
  `SimdLength`, `DtypeConstant`, a cast, and a `to_bits` adjustment record
  the `SimdDtype`/`SimdWidth` slots themselves, known or symbolic (2026-10-03,
  R3): MIR's `MakeSimd`, `SimdCast`, and `SimdBitcast` carry them (schema
  1.18), a symbolic `v.length` or `v.dtype` lowers to the evaluation of its
  parameter expression, derivation substitutes them through the vector type
  they are the slots of (`templates::derive_adjustment`), and the elaborator
  closes them per instance as it closes a register type. A shuffle, slice,
  or join adjustment, a float-query adjustment, and a hash leaf clone are
  still recorded only for known slots, since their mask or leaf is the
  width's or the dtype's; a `def` body holding one keeps its clone. A
  symbolic slot is a register type a generator may carry (*Register types*):
  the parametric verifier checks its binders and kind, `ensure-no-parameters`
  rejects it in an instance, and layout refuses it. A slot holding an evaluated application
  (`SIMD[DType.float32, M]` over an applied module constant) is concrete to
  every consumer that reads the lane count (`SimdWidth::known`) and symbolic
  to type identity.

What the pin licenses, probed 2026-09-22 (Mojo 1.2.0.dev2026092105) and
pinned by `assets/ok/simd_symbolic_surface.mojo` and the eight
`assets/type_error/{dtype_keyed_*,simd_width_keyed_*,dtype_struct_applied_*,simd_symbolic_*}.mojo`:
the whole SIMD surface on an unconstrained `Scalar[dt]`; `Scalar[dt]` is
`SIMD[dt, 1]` and is neither `Float64` nor narrowed inside a `dt ==
DType.float64` arm; the pin does not infer `width` from a `SIMD[dt, width]`
argument in a `def`.

## Reflection queries

A query on the reflection of a type that is still a parameter is
`ParamKind::Reflect { subject, query }`: the subject a `TypeShape` (or the
`DeclRef` a bare parameter is), the query one of `ReflectQuery::{IsStruct,
FieldCount, FieldNames, FieldTypes, FieldIndex(name), FieldNamed(name)}`,
each carrying the meta-type of its answer (`Bool`, `Int`, a list of string
literals, a type list, a type). A field type under an index is
`ListGet { list: Reflect { FieldTypes }, index }` — the pack element's own
node over a different list — and resolves through `DependentType::resolve`
like `Ts[i]`. The checker never builds a node over a registered struct: at
concrete or symbolic arguments it answers from the struct table, so
`reflect[Self]` in a generic struct's method folds to the struct's own
fields and `reflect[Pair]` under a symbolic loop index selects (`Select`)
as a bound pack does. The node crosses MIR text like a pack element
(`param_reflect`); no body carries one into MIR before its stage.

Three decisions shaped this, against the pack precedent.

- **A node, not a second evaluator.** The elaborator's `comptime/eval.rs`
  keeps answering every query per instance; the checker's
  `eval_reflection` answers the same questions once, from the same struct
  table, and defers to a node only where no answer exists yet. Instances
  are re-elaborated from source, so nothing derives from the node: a
  reflection body's certificate is incomplete by rule.
- **The view is keyed by spelling.** `opaque_element` served a pack element
  by its pack's name; it now serves any `ListGet` or `Reflect` element by
  the element's own spelled expression, with a pack's declared bounds when
  it has a pack and none otherwise. One view mechanism, one restore.
- **A proof is positional and exact.** The pin licenses
  `comptime if conforms_to(X, A & B):` for its arm and its operand alone,
  for a plain parameter, a pack element, and a field type alike; a proof
  on `types[0]` says nothing of `types[i]`, a proof after the use or in
  another loop nothing at all. A preceding `comptime assert conforms_to(X,
  A & B)` proves the same for the rest of its block, and nothing before it
  or outside the block. `Checker::assume_condition` opens one level of
  the one assumption store (`Checker::assumptions`) for an arm or for the
  rest of an assertion's block: `conformance_arm_assumptions`' `conforms_to`
  atoms, over the binder's shape or the element's canonical expression, so
  the plain-parameter path (`has_assumed_conformance`, by binder identity)
  and the view path read the same atoms, and beside them each conjunct of the residual proposition the condition
  states, which proves a callee's `where` clause as the enclosing
  declaration's own `where` does.

What the pin licenses, probed 2026-09-23 (Mojo 1.2.0.dev2026092105) and
pinned by `assets/ok/reflection_symbolic_fields.mojo`, the five
`assets/type_error/{untaken_comptime_if_reflection_def,untaken_comptime_for_reflection_body,untaken_comptime_if_reflection_method,reflected_field_type_needs_proof,reflected_field_proof_is_positional}.mojo`,
and `conformance/probes/reflection_*.mojo`: a body reading `reflect[T]` is
checked before instantiation; a field type is opaque and inherits nothing
from `T`'s bound; a `conforms_to` arm proves exactly its traits; `types[i]
== Int` narrows nothing; a `var` of an opaque type needs `Deinitable`
proved, which Mojito's destruction verdict requires as upstream's does
(`assets/ownership_error/abandoned_reflected_field_binding.mojo`).

## Register types

A register, slot, signature, place, or instruction type of a generator's MIR
names a parameter expression through the forms above, and through nothing
else (specified 2026-10-03 for `docs/parametric-mir-plan.md` §P3; the
rule is `verify-parameters`',
`crates/mojito-dialect/src/transforms/verify_parameters.rs`):

| Slot | Payload | Kind of the expression |
|---|---|---|
| A type binder | `Ty::Param { binder: ParamRef }` | `Type`, or `ParamList(Type)` for a variadic binder's spread |
| A dependent type | `Ty::Dependent(DependentType::Parameter(expr))`: a finite `Select`, a pack element `ListGet`, a reflected field `Reflect` | `Type` |
| A vector lane | `Ty::Simd { dtype: SimdDtype::Expr(expr), .. }` | `Value(DType)` |
| A vector width | `Ty::Simd { width: SimdWidth::Expr(expr), .. }` | `Value(SIMDLength)`: the length the slot holds (MIR 1.126; an `Int` before) |
| A struct's value argument | `TyArg::Val(expr)`, a residual, at slot *i* | `Value(T)` for the struct's declared value parameter *i* of type `T` |
| An associated projection | `Ty::Assoc { base, .. }` | the base is one of the above |
| A compile-time application | `ParamKind::Apply { function, args, evaluated }`, in any of the slots | a `Value` kind: the callee's declared result |

**Scope.** Every `DeclRef`, `PackQuery` pack, and `Ty::Param` binder a
body names is declared by the function's own declaration
(`MirFunctionDeclaration.param_decls`), by the struct a method's lowered
name is prefixed with (`MirStructDeclaration.param_decls`, since a method's
declaration carries only its own binders), by a generic callable signature
enclosing the occurrence (`GeneratorTy::params`), or it is a *contract
binder*: one whose owner starts with `$` — a `$contract` slot (`$contract^1`
for the contract a signature further out), a `$synthetic:Some[Trait]` witness
request — bound by the construct that spells it. A reference's recorded kind is the binder's declared kind. A
hole is a finding; a signature index is checked by the callable-contract
rules as before.

**Identity.** Two types are one when their slots hold one canonical node.
The pin keeps an application symbolic through the check:
`SIMD[.float32, size_of[Pair]()]` is a distinct type from
`SIMD[.float32, 16]` (probed 2026-10-03,
`conformance/probes/ctfe_layout_in_signature.mojo`), and `f(Int(7))`
likewise (`ctfe_const_in_signature.mojo`). `ParamKind::Apply` is therefore
never folded and equal by structure: `function` is the callable symbol,
`args` its compile-time arguments in order, and `evaluated` the value the
compile-time route established for it, which concrete uses read
(`SimdWidth::known`, `require_constant`) while type identity stays the
application — an evaluated node and an unevaluated one are two nodes,
built in two passes that never meet. A layout query is KGEN's `Apply { function:
"kgen.get_sizeof" | "kgen.get_alignof", args: [type, target] }` of kind
`index` (`ParamContext::layout_query`), which `std.sys.info`'s `size_of` and
`align_of` bodies spell. A call
of an `@always_inline("builtin")` callable is the exception, as at the pin
(`foldInlineBuiltinFunction`): the check folds its body once, at the
declaration, over binders of its own (`builtin_body_binder`), and a call
is that body with its arguments replaced, so `twice(n)` over `return n + n`
is `2 * n`, never an `Apply` (`Checker::fold_builtin_bodies`, R1395).

**An applied module constant** (decision D3,
`docs/notes/ctfe-request-path.md`): source validation builds the
application for `comptime B = f(A)` and the arithmetic over it
(`Checker::applied_constant_expr`), the catalog carries the nodes to the
executable check (`TemplateCatalog::applied_constants`), which keeps each
constant's identity as the application with the elaborator's folded value
on the node (`Checker::evaluated_application`), and the AST elaborator keeps
the constant's name in every type argument while folding it everywhere
else (`CtMarker::Applied`). So `SIMD[DType.float32, C]` matches itself on
both sides of a call and rejects `SIMD[DType.float32, 8]`
(`assets/ok/comptime_applied_constant_in_signature.mojo`,
`assets/type_error/comptime_applied_constant_mismatch.mojo`). What stays
with the AST route is in `docs/roadmap.md` (R138, R139, R140).

**Below the waist.** `ensure-no-parameters` rejects every form in the table
and every unanswered layout query: the elaborator answers
`kgen.get_sizeof`/`kgen.get_alignof` from the substituted type under the
compilation's native target (`native::mono::layout_query_answer`), and `LayoutCx::layout_of` refuses a
symbolic type (`LayoutError::Symbolic`) before any per-form rule. A `def`
with a value parameter beside its type parameters keeps its clone until the
elaborator binds the value from the call (`Elab::template_serves_def`); every
other plain `def` is template-served.

**What the later stages add.** The `comptime if` stage lowers the thunk an
`Apply` names and evaluates it on the worklist; the pack stage lowers a
`ListGet` register type and expands it; the `DType` stage lowers symbolic
vector slots and asks layout of the substituted lane.

## Measurements

Release build, `rustc 1.96.1`, Intel i7-10875H, `hyperfine --warmup 1 --runs
5`, baseline `74a3d40` against this change, 2026-09-20:

| Program | Baseline | This change | Peak RSS |
|---|---|---|---|
| `benchmarks/compile/hello.mojo` | 2.032 s ± 0.037 | 1.947 s ± 0.023 | 283.9 MB → 273.2 MB |
| `benchmarks/compile/generic.mojo` | 2.246 s ± 0.059 | 2.136 s ± 0.010 | |
| `benchmarks/compile/tuple.mojo` | 2.065 s ± 0.028 | 2.010 s ± 0.028 | |

`generic.mojo` interns 21 nodes over 744 replacements in one context.
