# R3291: a build-time generator for the dialects (`pliron-build`)

Roadmap entry R3291 (`docs/pliron-future.md` §Defining the dialects,
`docs/notes/dialect-lowering.md` §Definition generator, `docs/shrinking-mojito.md`
Horizon 2.1). Planned on `1284751e6` (2026-12-30), revised on `ef7f1c757`
(2026-12-31) after macro expansion was measured. It runs after `waist-w7d`,
`waist-w9a`, and `waist-w9b` land and the overnight gate has passed on them.
`waist-w5`, `waist-w9c`, `waist-w10a`, and `waist-w10b` wait on a Pliron
release with bytecode.

**Status: Fallback A landed on 2027-01-01. P1 to P6 wait for the Pliron release
with bytecode (R3291), as Alternative C has it.**

What Fallback A came to, against its estimates:

- All 234 `#[*_interface_impl]` uses are gone (208 were counted).
- About 200 lines net were saved, not 1,500–2,000. The verifiers share almost no
  text (299 different refusals of 349), so no helper was written for them.
- Macro expansion of a clean check fell from 1.12 s to 0.68 s, and its CPU time
  from 8.8 s to 7.9 s. Only `syn`, `quote`, `proc-macro2`, `pliron-derive`, and
  `linkme-impl` are built optimized: the whole `build-override` won no more per
  edit, and cost 6.5 s of a first build against 3.7 s.
- P0's `hlcf.toml` was not written. It prices the generator, so it goes with P1.

**Goals:**

1. **Fewer proc macros in `crates/mojito-dialect`.** This is a goal in itself
   (the owner, 2026-12-31), whatever it saves in lines or build time. At the
   end no dialect entity uses a Pliron derive or attribute.
2. **Definitions as data, with plain Rust behind them:** one place states an
   op's operands, constraints, and effects, as upstream's ODS does, and a
   diagnostic points at Rust that can be read.
3. **Fewer hand-written lines:** about 3,000 net, counting the generator and its
   definition files, or about 5,500 once Pliron owns the generator. The owner
   accepts that this is less than first planned.

Build time is a side benefit, not a goal: at most 0.34 s of a check.

**Style, in order of preference:** code with no macro, then `macro_rules!`, then
a proc macro. The simpler design wins. `dyn` is avoided: the only trait objects
are the ones Pliron's interface casts require.

IR text, verifier messages, and the artifact and package formats do not change.

## What was measured (2026-12-31, provisional)

`cargo check -p mojito-dialect` at `ef7f1c757`, in a worktree of its own, with
the loops running beside it. CPU seconds are steadier than wall time under
that load, and P0 repeats the runs on an idle machine.

| | Clean check | After a one-line edit |
|---|---:|---:|
| CPU time, as built today | 9.6 s | 2.6 s |
| CPU time, proc macros built at `opt-level = 2` | 9.1 s | 2.3 s |
| All macro expansion, today | 1.1–1.2 s | 1.2 s |
| All macro expansion, proc macros optimized | 0.8 s | 0.85 s |

Where the 1.15 s of expansion goes, from rustc's self-profile of a clean check:

| Part | Today | Optimized |
|---|---:|---:|
| Pliron's derives and attributes: **all a generator can remove** | 0.34 s | 0.15 s |
| `linkme`'s `distributed_slice` (2,426 uses), which generated code still needs | 0.22 s | 0.12 s |
| `serde` derives | 0.03 s | 0.01 s |
| Everything else: `macro_rules!`, built-in derives, name resolution | 0.56 s | 0.53 s |

- Removing every Pliron derive saves at most 0.34 s: 4% of a clean check's CPU
  time and 13% of an incremental one's.
- Building proc macros optimized takes a few lines of `Cargo.toml` and gets
  about 0.3 s of that. A generator on top of it saves at most 0.15 s more, 7%
  of an incremental check.
- Type checking and borrow checking dominate a clean check (5.2 s and 4.3 s in
  one run of 13.5 s). They read the expanded code, so generating the same code
  another way does not shorten them.
- `syn` and `pliron-derive` are still built, since `pliron` depends on them.
- Not measured: `rust-analyzer`, and what optimizing the proc macros adds to a
  first build.

**This is a track, not one session.** It has eight entries, `AGENTS.md`'s limit
for a track, in a proposed track `ods`:

| Entry | Holds | Depends on |
|---|---|---|
| **P0** (groundwork) | Final timings and census, optimized proc macros, an interface-registration `macro_rules!`, a hand-written trial definition file, P1 to P6 filed | `waist-w9b` |
| **P1** (schema and core emitter) | `crates/pliron-build`: TOML schema, plain-Rust emitter for `Op`/`Type`/`Attribute`, `Printable`/`Parsable`, `CloneIntoContext`/`StableHash`, and interface registration, with no `pliron::derive` in the output | P0 |
| **P2** (builders, accessors, effects, constraints) | Declarative builders, typed operand/result/attr accessors and `dict_key!`, `MemoryEffectsInterface`/`SideEffects`, and declarative type-constraint `Verify` codegen | P1 |
| **P3** (pilot: `hlcf`, `lit` ops and origins) | `crates/mojito-dialect/build.rs` and `ods/{hlcf,lit}.toml`; migrate `hlcf/ops.rs`, `lit/ops.rs`, `lit/var.rs`, `lit/origin_attrs.rs` with no `.mlir` text change; check the line count against P0's | P2 |
| **P4** (migrate `pop`) | `ods/pop.toml`; migrate `pop/{memory,simd,atomic,array,call,scalar,attrs,types}.rs` and the `UnaryOperation`/`BinaryOperation` wiring | P3 |
| **P5a** (`kgen` ops and types) | `ods/kgen_{ops,types}.toml`; migrate `kgen/{ops,types,aggregate,call,variant}.rs` | P4 |
| **P5b** (`kgen` attributes) | `ods/kgen_attrs.toml`; migrate `kgen/param/{attrs,type_attrs}.rs`, `kgen/constant.rs`, and the constant attribute classes of `waist-w7d` | P5a |
| **P6** (`mojito`, the rest of `lit`, ratchet) | `ods/mojito.toml`, the remaining `lit` types and attrs, `index.rs`, the derive ratchet test, final measurements, and the upstream proposal's branch | P5b |

Sources consulted:

- `docs/notes/dialect-lowering.md` §Definition generator (R3198, 2026-12-17)
- `docs/pliron-future.md` §Defining the dialects and §Recommendation for dialect definitions
- `docs/roadmap.md` R3291 (1169–1186)
- [pliron-org/pliron](https://github.com/pliron-org/pliron): `pliron-derive/src/{lib,derive_op,derive_attr,derive_type,derive_decontext,interfaces,derive_format}.rs`
- [modular/modular](https://github.com/modular/modular): `Mojo/include/Mojo/{HLCF,LIT,KGEN,POP}Dialect/*.td`

---

## What the premise (and R3291) gets wrong or leaves out

1. **Both line estimates were too high.** `docs/shrinking-mojito.md` first said
   20k–35k lines, then this plan said 6,000–9,500 net. The second figure
   does not seem to count the definition files. From the table in item 3:

   | | Lines |
   |---|---:|
   | Hand-written lines the generator can replace, at most | ~8,600–8,900 |
   | `crates/pliron-build`, at its budget | −2,500 |
   | `ods/*.toml` for about 300 entities, at 9–13 lines each (an estimate) | −3,300 |
   | **Net while the generator lives in Mojito** | **~2,800–3,100** |
   | **Net once Pliron owns it** | **~5,300–5,600** |

   R3198's own count (2026-12-17) points the same way: 1,144 removable lines
   over 90 ops, before definition files. P0 replaces the TOML estimate with a
   count. The surface it applies to, measured across all 298 files of
   `crates/mojito-dialect/src/` (135,707 lines on 2026-12-30):

   | Category in `crates/mojito-dialect/src/` | Files | Raw lines | Code lines | Generator-eligible? |
   |---|---:|---:|---:|---|
   | Root shared rules, lattices, display, rewriter | 74 | 36,852 | ~29.5k | No |
   | `transforms/` (lifetimes, inlining, lower-lit, SROA, etc.) | 67 | 35,920 | ~28.5k | No |
   | **Entity-defining files (`#[pliron_{op,type,attr}]`)** | **51** | **26,646** | **20,950** | **Partial (below)** |
   | `kgen/param/` folding, evaluation, replacement | 33 | 13,548 | ~10.8k | No |
   | Other dialect logic (folders, helpers) | 23 | 10,863 | ~8.7k | No |
   | Unit tests in `mojito-dialect` | 45 | 10,245 | ~9.1k | No |
   | Bytecode codecs (`*bytecode.rs`, already macro tables) | 5 | 1,633 | 1,289 | No (leave as-is) |
   | **Total** | **298** | **135,707** | **~108.8k** | |

   P0 corrects `docs/shrinking-mojito.md`.

2. **Removing every Pliron derive from generated entities is feasible without
   reimplementing `derive_format.rs`'s 80 KB compiler.** Auditing every single
   `format = ...` string and `pliron::derive::*` import across all 298 files of
   `crates/mojito-dialect/src/` on 2026-12-30 revealed:
   - **Ops:** Out of ~152 ops (114 col-0 + ~38 macro), **151 use Pliron's plain
     default op format**, and **only 1 (`hlcf.return`)** uses a custom format
     string (`operands(CharSpace(\`,\`))`).
   - **Types & Attributes:** All 16 custom type formats and 83 custom attribute
     formats use **only three primitives**:
     1. literal tokens (`` `<` ``, `` `, ` ``, `` `> : ` ``, `` `<(` ``, `` `)>` ``, `` ` : ` ``);
     2. field references (`$field` / `$0`);
     3. delimited vector lists (`vec($field, CharSpace(`,`))`, 45 uses).
   - That entire format subset takes **~150–200 lines** of plain-Rust codegen in
     `pliron-build` (no `#[format_op]` / `#[format_attribute]` / `#[format_type]`
     needed anywhere on generated entities!).
   - **`CloneIntoContext`, `CloneAttributeIntoContext`, `CloneTypeIntoContext`,
     and `StableHash`** (`pliron-derive/src/derive_decontext.rs`, **224 derive
     blocks** in `mojito-dialect`) are pure field-by-field delegation plus
     `::pliron::type_to_trait!` — ~50–80 lines of plain-Rust codegen in
     `pliron-build`.
   - **`op_interface_impl`, `attr_interface_impl`, `type_interface_impl`**
     (`pliron-derive/src/interfaces.rs`, **216 invocations** in `mojito-dialect`)
     expand solely into `::pliron::type_to_trait!`, `::pliron::boxed_type_to_trait!`,
     and a `const _: ()` `linkme`/`inventory` verifier slice — all public Pliron
     0.20 APIs. Generated interfaces emit this directly, and hand-written
     interface impls in `mojito-dialect` can use a ~40-line `macro_rules!`
     helper instead of proc macros.
   - `linkme`'s `distributed_slice` is a proc macro too, and the most expensive
     one here. Registration goes through it whoever writes the code, so "no
     proc macros" in this plan means no *Pliron* derive or attribute.
   - **All Pliron 0.20 runtime registration APIs are public**
     (`pliron::op::{Op, OpId, OpObj, UncheckedOpToken, OP_INTERFACE_VERIFIERS_MAP}`,
     `pliron::attribute::{Attribute, AttrId, ATTR_INTERFACE_VERIFIERS_MAP}`,
     `pliron::r#type::{Type, TypeId, TYPE_INTERFACE_VERIFIERS_MAP}`,
     `pliron::storage_uniquer::TypeValueHash`, `pliron::ident!`,
     `pliron::context_registration!`). Zero Pliron fork and zero git pin are
     needed (`AGENTS.md` dependency rule is satisfied cleanly).

3. **R3291's "150 hand-written ops" trigger is outdated because it ignores
   attributes and types.** On 2026-12-30 (post-W7c, before W7d),
   `mojito-dialect` has **110 col-0 ops + 32 types + 104 attributes = 246
   hand-written entities** (plus ~38 macro-defined ops), and `waist-w7d` will
   push that past **265+**. At `ef7f1c757`, with R3795 still to land, it has 114
   ops, 117 attributes, and 29 types written out, 260 in all. Measured mechanical surface across the 51 files:

   | Repeated construct | Count | Raw lines | Handled by `pliron-build`? |
   |---|---:|---:|---|
   | `#[pliron_op(...)]` headers | 114 | 933 | Yes (eliminates proc macro) |
   | `#[pliron_attr(...)]` + `#[pliron_type(...)]` headers | 136 | 446 | Yes (eliminates proc macro) |
   | `#[derive(...CloneIntoContext, StableHash...)]` blocks | 224 | 432 | Yes (plain Rust impls; eliminates proc macros) |
   | `pliron::dict_key!` declarations | 89 | 485 | Yes (from op `attributes`) |
   | `SideEffects` + `MemoryEffectsInterface` impls | 101 | 517 | Yes (from op `effects`) |
   | Inherent `impl *Op` (builders & simple accessors) | 109 | 3,619 | ~60–70% (~2,200–2,500 lines) |
   | Inherent `impl *Attr` / `impl *Type` | 52 | 1,249 | ~30–40% (~400–500 lines) |
   | `impl Verify for *Op` | 99 | 2,727 | ~35–45% (~1,000–1,200 lines) |
   | `impl Verify for *Attr` (37 simple ≤12L, 26 complex) | 63 | 856 | ~60% (~500 lines) |
   | `UnaryOperation` / `BinaryOperation` / `TypeQuery` + `origin_attribute!` | 43+ | ~1,450 | ~65% (~900 lines) |
   | `*_interface_impl` proc macros | 216 | ~450 | 100% eliminated (plain Rust / `macro_rules!`) |

4. **Remaining proc-macro inventory in `mojito-dialect` after P6:**
   - **Required target (enforced by test in P6):** **Zero** occurrences of
     `pliron_op`, `pliron_attr`, `pliron_type`, `format_op`, `format_attribute`,
     `format_type`, `op_interface_impl`, `attr_interface_impl`,
     `type_interface_impl`, `CloneAttributeIntoContext`, or
     `CloneTypeIntoContext` anywhere in `crates/mojito-dialect/src/` or its
     generated `OUT_DIR` files.
   - **What legitimately remains (tiny, bounded set):**
     - The **7 interface *declarations*** (`5 #[op_interface]`, `1 #[attr_interface]`,
       `1 #[type_interface]`) — only 7 total across the entire crate.
     - Non-entity payload helper structs/enums using `#[format]` (99 uses across
       23 files) and `#[derive(CloneIntoContext, StableHash)]` (standard
       `#[derive(Debug, Clone, PartialEq, Eq, Hash)]` stays, as those are
       built-in `core` derives, not external proc macros). An entry filed at P6
       takes those payload structs to generated or plain Rust as well.

---

## Decisions

1. **No Pliron derive in `pliron-build` output.** Generated Rust files
   **must never emit any `pliron::derive` attribute or derive** (only built-in
   `core` derives `Clone, Copy, Debug, PartialEq, Eq, Hash` are permitted). A
   unit test in `crates/pliron-build` asserts that generated output contains no
   `pliron::derive`, `#[pliron_`, `#[format`, `#[op_interface_impl`,
   `#[attr_interface_impl`, `#[type_interface_impl`, `CloneIntoContext`, or
   `StableHash` derive attribute.

2. **Workspace placement & DAG.** Create `crates/pliron-build` as a standalone
   workspace crate with **zero Mojito dependencies** and **zero proc-macro
   dependencies of its own**: only the `toml` crate, read through `toml::Table`
   by hand. `serde`'s derive is a proc macro and brings in `syn`, so the schema
   does not use it. `crates/mojito-dialect` takes `pliron-build` as a
   `[build-dependencies]` edge only; it never links into the compiler binary.
   - The owner approved the crate and its `[build-dependencies]` edge on
     2026-12-31, and accepted the smaller savings the measurement showed because
     the generator removes proc macros.
   - Keep `crates/pliron-build` 100% Mojito-agnostic so it can be proposed
     upstream to Pliron verbatim in P6. Mojito-specific trait
     hooks (`MemoryEffectsInterface`/`SideEffects`, `ParameterAttr`,
     `UnaryOperation`/`BinaryOperation`) are wired via a hook that
     `crates/mojito-dialect/build.rs` passes in, a plain `fn` or a generic
     parameter, never a `Box<dyn …>`.

3. **Schema format: TOML (`.toml`) in `crates/mojito-dialect/ods/`.**
   - One file per dialect (or split by ops/types/attrs for `kgen`): `hlcf.toml`,
     `lit.toml`, `pop.toml`, `kgen.toml`, `mojito.toml`.
   - Zero custom parser to maintain; `DialectSchema` stays decoupled from TOML
     so upstream Pliron can add other front ends later.

4. **Output location: `OUT_DIR` (never checked into `src/`).**
   - `crates/mojito-dialect/build.rs` emits deterministic, cleanly formatted
     plain Rust into `OUT_DIR/<dialect>_gen.rs`, included via
     `include!(concat!(env!("OUT_DIR"), "/..."))`, with `cargo:rerun-if-changed`
     for each `.toml` file.
   - Reviewability in `git diff` is covered by `expect-test` snapshots in
     `crates/pliron-build/tests/` and a `pliron-build --dump <file.toml>`
     inspection helper, without inflating checked-in Rust LOC.

5. **Coexistence and zero IR-text churn.**
   - Generated entities register through the exact same `OpId`/`AttrId`/`TypeId`
     and `context_registration!` tables as `#[pliron_*]`, so hand-written and
     generated entities coexist during P3–P6.
   - `ARTIFACT_VERSION` and package format numbers **must not change** in any
     slice: every entity keeps its exact mnemonic, field order, text format, and
     verifier error semantics.

6. **Where hand-written code stays.**
   - Complex custom verifiers (`verifier = "custom"` or `"declarative_and_custom"`
     calling `self.verify_custom(ctx)`), custom builders (`builder = "custom"`),
     folders (`Canonicalize`), `kgen/param/*` folding/evaluation math, and all
     five `*bytecode.rs` macro tables (1,633 lines total) stay hand-written.

7. **Minimal, data-driven constraint vocabulary** (only the 6 shapes measured in
   `mojito-dialect`):
   - `Any`
   - `TypeIs("Path::To::Type")`
   - `TypePred("path::to::pred_fn")`
   - `SameTypeAs("other_operand_or_result")`
   - `ElementTypeOf("container_operand_or_result")`
   - `AttrKind("Path::To::Attr")` / `OptionalAttr("Path::To::Attr")`

---

## Schema Sketch

```toml
# crates/mojito-dialect/ods/pop.toml (illustrative)
dialect = "pop"
use_paths = [
    "crate::effects::{Effects, MemoryEffectsInterface, side_effects}",
    "crate::kgen::types::{PointerType, StringType}",
    "crate::kgen::param::ParamKey",
]

[[ops]]
rust_name = "StackAllocationOp"
mnemonic = "stack_allocation"
doc = "`pop.stack_allocation`: fresh stack storage for `count` values."
format = "default"               # plain Printable/Parsable delegating to generic op format
regions = 0
operands = []
results = [{ name = "addr", constraint = "TypePred(crate::pop::memory::is_address_type)" }]
attributes = [
    { name = "count", key = "count", kind = "pliron::builtin::attributes::IntegerAttr", required = true },
    { name = "marked_lifetimes", key = "markedLifetimes", kind = "pliron::builtin::attributes::UnitAttr", required = false },
]
interfaces = ["NRegionsInterface<0>", "NOpdsInterface<0>", "NResultsInterface<1>", "OneResultInterface"]
effects = "Effects::ALLOCATES"   # plain MemoryEffectsInterface + SideEffects + registration
builder = "custom"
verifier = "declarative_and_custom"

[[attrs]]
rust_name = "StringSizeAttr"
mnemonic = "string_size"
doc = "`#pop.string_size`: byte length of a `!kgen.string`."
format = "`<` $string `>`"       # plain Printable/Parsable emitted directly (zero proc macros)
decontext = true                 # emits plain CloneIntoContext, CloneAttributeIntoContext, StableHash
fields = [
    { name = "string", ty = "ParamKey", param_type_pred = "isa_string_type", expected = "a string's" },
]
verifier = "declarative"
```

---

## Cheaper Fallback and Other Alternatives

Because the build-time measurement showed Pliron derives cost at most 0.34 s
(0.15 s optimized) and net LOC savings from a full generator are ~2,800–3,100
lines while `crates/pliron-build` lives in-workspace, it is worth separating
what you can bank in **one or two sessions with zero `build.rs` and zero
Pliron-upgrade risk** from the full 8-entry `pliron-build` track.

### Fallback A: P0 + Declarative Interface & Effects Macros (1–2 sessions)

Instead of filing P1–P6 immediately after P0, land only the low-risk,
`macro_rules!`-only subset:

1. **Optimize proc macros in `Cargo.toml`** (`[profile.dev.build-override]
   opt-level = 2`, or targeted to `pliron-derive`, `syn`, `linkme-impl`):
   immediately recovers ~0.3 s per incremental check without changing code.
2. **Batched `macro_rules!` interface registration** (`register_op_interfaces!`,
   `register_attr_interfaces!`, `register_type_interfaces!`, ~45 lines total)
   and replace all **208 `#[*_interface_impl]`** proc macros (`134` op, `58`
   attr, `16` type as of 2027-01-01):
   - Verified directly against `pliron-derive/src/interfaces.rs:195–285`:
     - **Ops:** `::pliron::type_to_trait!((Op, Trait), ...)` + one
       `OP_INTERFACE_VERIFIERS` `linkme`/`inventory` slice (no
       `boxed_type_to_trait!`, no marker trait).
     - **Attrs:** `::pliron::type_to_trait!(...)` +
       `::pliron::boxed_type_to_trait!(Attr, Trait)` per pair + one
       `ATTR_INTERFACE_VERIFIERS` slice.
     - **Types:** `::pliron::type_to_trait!(...)` + one
       `TYPE_INTERFACE_VERIFIERS` slice +
       `impl ::pliron::r#type::TypeImplsInterface<dyn Trait> for Ty {}` per pair.
   - Because `INTERFACE_VERIFIER` is already a slice (`&[(TypeId, ...)]`),
     batching all pairs in a module into one macro call eliminates **all 208
     `#[*_interface_impl]` proc macros** *and* collapses ~208 separate
     `linkme::distributed_slice` statics down to ~35 — directly attacking the
     second-largest item in rustc's self-profile (`linkme`, 0.22 s).
   - **Check in unit tests:** verify `$intr:path` handles const-generic
     interfaces (`NRegionsInterface<0>`), and that `op_cast`, `attr_cast`,
     `type_cast`, boxed attr downcasts, and `verify_interfaces` behave
     identically to `#[*_interface_impl]`.
3. **Shared `declare_effects!` `macro_rules!` in `crates/mojito-dialect/src/effects.rs`**
   (~25 lines):
   - Right now `mojito-dialect` has 45 `MemoryEffectsInterface` impls (43
     returning a constant `Effects::*` expression, 2 dynamic) and 46
     `SideEffects` impls (nearly all `side_effects(self.effects(ctx))`), plus
     duplicate `simd_effects!` (`pop/simd.rs`) and `atomic_effects!`
     (`pop/atomic.rs`).
   - One `declare_effects! { SplatOp => Effects::PURE, ... }` macro using
     `register_op_interfaces!` internally (zero proc macros) plus a 5-line
     `derive_side_effects!` for the 2 dynamic ops deletes ~430–480 lines and
     retires both local macros.
4. **(Optional, zero-macro)** Small plain-Rust verifier & attribute-accessor
   helpers (`verify_required_attr::<A>`, `verify_same_type`,
   `op_attr::<A>(&KEY)`) in `crates/mojito-dialect/src/` to trim ~1,000–1,500
   lines of repeated match arms without any macro at all.

**Does doing Fallback A first interfere negatively with running P1–P6 later? No.**

- `register_*_interfaces!` is **100% reused by P0–P6**: even after P6 finishes,
  >110 hand-written interface impls (`FoldInterface`, `ControlFlowNode`,
  `ControlFlowTerminator`, `FunctionLikeInterface`, `RaiseEdgeInterface`,
  `DataLayoutInterface`, `ParameterAttr`) stay outside generated files and need
  these exact macros.
- `declare_effects!` has **zero friction** with P1–P6: turning 91 scattered
  `impl` blocks into compact 1-line `Op => Effects::*` tables makes transcribing
  `effects` into `ods/*.toml` *easier* later — or you can leave
  `declare_effects!` in `effects.rs` permanently so `crates/pliron-build` never
  needs a Mojito-specific effects hook at all.
- Plain-Rust verifier/accessor helpers remain useful for every custom verifier
  (`verifier = "custom"` / `"declarative_and_custom"`) that survives P6, and
  have zero coupling to `pliron-derive` internals.
- Optimized proc-macro profiles remain beneficial for `linkme-impl`,
  `serde_derive`, `thiserror-impl`, and `pliron` itself even after P6.

### Other Alternatives

| Approach | Sessions | Pliron proc macros removed | Est. net LOC saved | Pliron-upgrade drift risk | Notes & trade-offs |
|---|---:|---:|---:|---|---|
| **Full `pliron-build` (P0–P6, this plan)** | 8 | ~780+ (all entity derives & attrs) | ~2.8k–3.1k (~5.5k upstream) | Medium (centralized in `emit.rs`; watch bytecode release) | Real ODS data files (`ods/*.toml`), upstreamable to Pliron, readable plain Rust in `OUT_DIR`. |
| **Fallback A** (P0 + `register_*_interfaces!` + `declare_effects!` + plain verifier helpers) | 1–2 | **208** `*_interface_impl` (+ ~170 `linkme` slices) | ~1.5k–2.0k | Very low (only `interfaces.rs` registration slice) | Zero `build.rs`, zero new crate, 100% forward-compatible with running P1–P6 later. Leaves `#[pliron_*]`, `#[format]`, and `Clone*IntoContext`/`StableHash`. |
| **Alternative B: Pure `macro_rules!` Dialect DSL** (`define_op!`, `define_attr!`, `define_type!`, `impl_decontext!`) | 2–4 | **~780–900** (same as `pliron-build`, incl. 610 `Clone*`/`StableHash` derives!) | **~4.5k–6.0k** | Medium (same as `pliron-build`, centralized in ~500 lines) | Matches the plan's *"macro_rules! before proc macro"* rule; zero `build.rs`, zero `OUT_DIR`, zero `toml` dep, larger net LOC win. Trades away external data-as-TOML schemas and upstream ODS reuse; format specs use structured tokens (`angled($lhs, $rhs)`) instead of raw strings. Forward-compatible with a later TOML migration. |
| **Alternative C: Fallback A now, defer P1–P6 until after Pliron's bytecode release** | 1–2 now + 7 later | 208 now; ~780+ after bytecode | ~1.5k–2.0k now; +~2k–5k later | **Lowest** for full generator (avoids rewriting `emit.rs` across bytecode) | Best if Pliron bytecode is likely to change `pliron-derive` output; frees the pre-bytecode window for the much larger LOC wins in `docs/shrinking-mojito.md` (35k–50k lines in fixture tests, 20k–35k lines in `mojito-checker`). |
| **Alternative D: Upstream `pliron-derive` improvements** (e.g., batched dialect macro per `pliron#282`) | Upstream-gated | 0 (still proc macros) | ~1k–2k | None | Against Goal 1 (keeps proc macros) and blocked on upstream releases. |

---

## Slices

Every slice ends with a clean `cargo build`, `cargo clippy --all-targets`,
`cargo nextest run --test backend_isolation_test`, and the checks in
"Verification".

### P0 — Groundwork and Final Numbers

Run after `waist-w9b` has landed and the overnight gate has passed. Nothing here
needs the generator.

- **Repeat the measurement on an idle machine**, three alternating runs each,
  clean and after a one-line edit, for `cargo check -p mojito-dialect`. The
  scripts are in `target/probes/ods/` (`ab.sh`, `inc.sh`, `prof.py`). Time a
  first build with and without optimized proc macros as well.
- **Build proc macros optimized** (`[profile.dev.build-override]
  opt-level = 2`, or the same on `pliron-derive`, `syn`, and `linkme-impl`
  alone) if the first build does not grow by more than the edits win back.
- **A `macro_rules!` helper** (`register_op_interfaces!`,
  `register_attr_interfaces!`, `register_type_interfaces!`, about 45 lines,
  supporting batched pairs in one `linkme` slice) for hand-written interface
  impls, with a unit test covering ops (including const-generic traits like
  `NRegionsInterface<0>`), attrs (including `boxed_type_to_trait!`), and types
  (including `TypeImplsInterface`).
- **Count again** at that point: entities, removable lines by the categories of
  item 3, and Pliron derive uses.
- **Write `hlcf.toml` by hand**, all 16 ops, with no generator behind it. Its
  length per op replaces the 9–13 line estimate.
- **Correct the documents:** `docs/notes/dialect-lowering.md` §Definition
  generator and `docs/shrinking-mojito.md` (Horizon 2.1 and Priority 1).

**Decision gate at the end of P0:** either proceed to P1–P6 (full
`pliron-build`), or stop at **Fallback A** (replace all 208 `*_interface_impl`
uses with the P0 helpers + add `declare_effects!` in `effects.rs`) and defer
P1–P6 (or Alternative B) until after Pliron's bytecode release. Nothing landed
in Fallback A conflicts with running P1–P6 later.

**Stop when** the numbers are recorded, the proc-macro profile and the helper
have landed, and either P1–P6 are filed in track `ods` or Fallback A is chosen.

### P1 — `crates/pliron-build`: Schema Crate & Core Emitter

Build the standalone generator crate without modifying `mojito-dialect` yet.

- New workspace member `crates/pliron-build/` (zero Mojito deps; zero `syn`/
  `quote`/`proc-macro2` deps — plain string/writer codegen):
  - `src/schema.rs`: `DialectSchema`, `OpDef`, `TypeDef`, `AttrDef`,
    `OperandDef`, `ResultDef`, `AttrFieldDef`, `TypeConstraint`, `FormatSpec`,
    `VerifierMode`, `BuilderMode`, plus upfront schema validation (duplicate
    names/mnemonics, dangling `SameTypeAs`/`ElementTypeOf` targets, bad
    identifiers, unknown format field references).
  - `src/format.rs` (~150–200 lines): Plain-Rust `Printable` + `Parsable`
    emitter covering 100% of Mojito's dialect format surface:
    - Ops: default generic op format (matching `#[pliron_op(format)]`), plus
      `operands(CharSpace(`,`))` for `hlcf.return`.
    - Types & Attrs: literal tokens (`` `...` ``), named/positional field
      references (`$field`, `$0`), `vec($field, CharSpace(`,`))`, and empty
      (unit) format.
    - `format = "custom"` emits no `Printable`/`Parsable` so manual impls stay.
  - `src/emit.rs`: Deterministic plain-Rust emitter (zero `pliron::derive` in
    generated output):
    - **Ops:** `#[derive(Clone, Copy, PartialEq, Eq, Hash)] #[repr(transparent)] pub struct FooOp { op: ... }`,
      `impl ::pliron::op::Op`, `::pliron::context_registration!`, plain
      `Printable`/`Parsable`, and plain batched interface registration (emitting
      `type_to_trait!` and one `OP_INTERFACE_VERIFIERS` `linkme`/`inventory`
      verifier slice per dialect for all declared builtin/dialect interfaces).
    - **Attrs & Types:** struct definition with `#[derive(Hash, PartialEq, Eq, Debug, Clone)]`,
      `impl Attribute` / `impl Type`, `::pliron::context_registration!`, plain
      `Printable`/`Parsable`, optional `get(ctx, ...)` uniquer helper, plain
      batched interface registration (`boxed_type_to_trait!` for attrs,
      `TypeImplsInterface` for types), and plain `CloneIntoContext`,
      `CloneAttributeIntoContext` / `CloneTypeIntoContext`, and `StableHash`
      impls (field-by-field delegation + `type_to_trait!`).
    - **Dialect inventory constant:** `pub const REGISTERED_OPS: &[&str]`,
      `REGISTERED_TYPES`, `REGISTERED_ATTRS` per dialect.
  - `src/lib.rs`: `generate_dialect(toml_path, out_path)` + `generate_dir`
    emitting `cargo:rerun-if-changed=...`.
- Tests (`crates/pliron-build/tests/`):
  - **Hard no-proc-macro test:** asserts generated Rust never mentions
    `pliron::derive`, `#[pliron_`, `#[format`, `#[op_interface_impl`,
    `#[attr_interface_impl`, `#[type_interface_impl`, or `CloneIntoContext`/
    `StableHash` inside `#[derive(...)]`.
  - `expect-test` golden snapshots for a sample op, type, and attribute.
  - End-to-end compile-and-run test registering a generated mini-dialect in a
    real `pliron::context::Context`, verifying round-trip `Printable`/`Parsable`,
    `clone_operation_into_context`, `operation_hash` (`StableHash`), and
    interface downcasts (`op_cast`, `attr_cast`, `type_cast`).

**Stop when** `cargo nextest run -p pliron-build` passes (including the
zero-proc-macro assertion and real-`Context` round-trip/cloning/hashing tests),
`mojito-dialect` is untouched, and `backend_isolation_test` passes.

### P2 — Builders, Typed Accessors, `dict_key!`, Effects & Declarative Verifiers

Add the four codegen features that delete hand-written Rust in `mojito-dialect`.

- **`dict_key!` generation & deduplication:** Emit one
  `pliron::dict_key!(ATTR_KEY_<UPPER>, "<key>")` per dialect-owned attribute
  key, or reference an external key path for cross-dialect keys (`ATTR_KEY_LABEL`,
  `ATTR_KEY_VALUE`).
- **Typed op accessors:** Operand getters, result getters, and typed required /
  optional attribute getters & setters.
- **Uniform op builders (`builder = "default"`):** Emit
  `pub fn new(ctx: &mut Context, ...) -> Self` over a configurable helper path
  (`crate::hlcf::ops::new_op`), setting declared attributes. `builder = "custom"`
  leaves hand-written builders untouched.
- **Declarative `Verify` generation:**
  - Ops: operand/result counts, `TypeIs`, `TypePred`, `SameTypeAs`,
    `ElementTypeOf`, required/optional `AttrKind`.
  - Attrs: `TypeHandle` and `ParamKey` field predicates matching Mojito's exact
    diagnostic wording so `tests/dialect_verifier/**/*.error` goldens stay
    byte-identical.
  - Modes: `"succ"`, `"declarative"`, `"declarative_and_custom"` (runs generated
    checks, then calls `self.verify_custom(ctx)`), and `"custom"`.
- **Pluggable trait hooks (Mojito-agnostic `pliron-build`):**
  - A plain `fn` or generic hook in `mojito-dialect/build.rs` generating plain-Rust
    `MemoryEffectsInterface` + `SideEffects` (with plain interface registration,
    no `#[op_interface_impl]`) and plain-Rust `TypedAttrInterface` /
    `ParameterAttr` / `UnaryOperation` / `BinaryOperation` scaffolding.

**Stop when** `crates/pliron-build` snapshot and runtime tests cover builders,
accessors, `dict_key!`, effects, and all 6 constraint kinds (clean & refused),
with zero `pliron::derive` in generated code, and `crates/pliron-build` stays
≤2,500 code lines.

### P3 — Pilot Migration: `hlcf` Ops + `lit` Ops & Origin Attributes

Wire `crates/mojito-dialect/build.rs` into the build and prove zero IR-text diff
and zero proc macros on two representative dialects.

- Add `crates/mojito-dialect/build.rs` running `pliron_build::generate_dir` on
  `crates/mojito-dialect/ods/`.
- Create `ods/hlcf.toml` (all 16 ops in `hlcf/ops.rs`, including `hlcf.return`'s
  `operands(CharSpace(\`,\`))` format):
  - Delete all `#[pliron_op]` and `#[op_interface_impl]` proc macros from
    `hlcf/ops.rs`; keep custom CFG/region checks in `verify_custom`.
- Create `ods/lit.toml` (first pass: `lit/ops.rs`, `lit/var.rs`,
  `lit/origin_attrs.rs` — 9 ops + 10 origin attrs):
  - Replace `origin_attribute!` macro, all `#[pliron_op]`/`#[pliron_attr]`,
    `#[derive(CloneIntoContext, CloneAttributeIntoContext, StableHash)]`, and
    `#[*_interface_impl]` in those files.
- Compare the lines `hlcf` and `lit` really saved with P0's projection. If they
  fall short by more than a quarter, stop and report before P4.
- Update `crates/mojito-dialect/src/inventory.rs` to read the generated
  `REGISTERED_OPS` / `REGISTERED_TYPES` / `REGISTERED_ATTRS` constants alongside
  not-yet-migrated files (eliminating fragile source scraping).

**Stop when:**
- `rg 'pliron::derive' crates/mojito-dialect/src/hlcf/ops.rs crates/mojito-dialect/src/lit/{ops,var,origin_attrs}.rs`
  returns zero matches.
- `tests/dialect_verifier`, `tests/dialect_passes`, and `tests/emission` pass
  with **zero changes to any `.mlir`, `.expected`, or `.error` file**.
- `hello_world.mojo` and a 50-fixture `assets/ok` sample produce byte-identical
  `emit-mir` text and identical `run` output before and after.

### P4 — Migrate `pop` Dialect (Ops, Types & Parameter Attributes)

Migrate `crates/mojito-dialect/src/pop/` (29 col-0 ops + ~32 macro ops, 3 types,
22 attrs across `memory.rs`, `simd.rs`, `atomic.rs`, `array.rs`, `call.rs`,
`scalar.rs`, `attrs.rs`, `types.rs`).

- Create `ods/pop.toml`:
  - Migrate all ops, types, and `pop/attrs.rs` parameter attributes (generating
    struct defs, plain `Printable`/`Parsable`, plain decontext/`StableHash`,
    declarative `Verify`, and `UnaryOperation`/`BinaryOperation` plumbing while
    keeping custom `fold`/`print` methods hand-written).
  - Retire `simd_effects!` and `atomic_effects!`; replace any remaining
    hand-written `#[op_interface_impl]` (e.g. `Canonicalize`) in `pop/` with
    P0's `register_op_interface!` `macro_rules!`.
- Keep `pop` folder logic and `pop/bytecode.rs` hand-written.

**Stop when** `rg 'pliron::derive' crates/mojito-dialect/src/pop/` returns zero
matches (except any non-entity payload helper enums using `#[format]` if left
for P6), zero `.mlir`/`.error` goldens change, and `scripts/smoke --suites`
passes.

### P5a and P5b — Migrate `kgen`: Ops and Types, Then Attributes

Migrate `crates/mojito-dialect/src/kgen/` (21 ops, 15 types, 28+ attrs plus all
W7d constant attribute classes) in two entries. P5a takes the ops and types,
P5b the parameter and constant attributes.

- Create `ods/kgen_ops.toml`, `ods/kgen_types.toml`, `ods/kgen_attrs.toml`:
  - Migrate all `kgen` ops, types, `kgen/param/{attrs,type_attrs}.rs`, and W7d
    constant attribute classes.
  - Replace all `#[op_interface_impl]`, `#[attr_interface_impl]`, and
    `#[type_interface_impl]` in `kgen/` with generated registrations or P0's
    `macro_rules!` helpers.
  - Keep custom verifiers (`GeneratorOp`, `FuncOp`, `CallOp`, `StructGepOp`),
    all `kgen/param/*` math/folding/evaluation logic, and `kgen/bytecode.rs`
    hand-written.

**Stop when** (P5a for the op and type files, P5b for all of `kgen/`) `kgen/` has zero `pliron_op`/`pliron_attr`/`pliron_type`/
`*_interface_impl`/`Clone*IntoContext` proc macros on dialect entities, all
verifier/pass suites pass with zero golden diffs, and native parity
(`--features backend-pliron`) matches on the parity sample.

### P6 — Migrate `mojito` + Remaining `lit` Entities, Enforce Ratchet & Prep Upstream PR

Finish the last dialects, add the derive ratchet, measure the result, and close
R3291.

- Create `ods/mojito.toml` (26 ops, 25+ attrs) and finish remaining `lit`
  types/attrs (`lit/{types,structs,traits,attrs}.rs`) + `index.rs` (6 ops).
- Replace every remaining `#[op_interface_impl]`, `#[attr_interface_impl]`, and
  `#[type_interface_impl]` across `crates/mojito-dialect/src/` with P0's
  `macro_rules!` helpers.
- Delete superseded macros (`origin_attribute!`, `simd_effects!`,
  `atomic_effects!`, `index_op!`, `lane_op!`/`scalar_op!`/`reduce_op!` where
  subsumed).
- **Add a proc-macro ratchet test** (in `crates/mojito-dialect` or `tests/`):
  - Asserts **zero** occurrences in `crates/mojito-dialect/src/` of:
    `pliron_op`, `pliron_attr`, `pliron_type`, `format_op`, `format_attribute`,
    `format_type`, `op_interface_impl`, `attr_interface_impl`,
    `type_interface_impl`, `CloneAttributeIntoContext`, `CloneTypeIntoContext`.
  - Records and ratchets the exact remaining count of `#[op_interface]` /
    `#[attr_interface]` / `#[type_interface]` (7) and payload-struct `#[format]`
    / `#[derive(CloneIntoContext, StableHash)]` (the entry filed at P6
    takes those 99 on).
- **Measure & record results** against P0's baseline:
  - Pliron derive uses removed.
  - Net LOC delta (`mojito-dialect` removed, `ods/*.toml` added,
    `crates/pliron-build` size).
  - Clean and incremental `cargo check -p mojito-dialect` timings (3-run median).
- **Prepare upstream Pliron proposal:**
  - Verify `crates/pliron-build` has zero Mojito references and zero proc-macro
    dependencies.
  - Copy onto a `pliron-build` branch off Pliron's `master`, verify Pliron's
    `pre-ci.sh` passes, and file a
    follow-up roadmap entry ("Replace local `crates/pliron-build` with
    crates.io `pliron-build` once released", `Waits on`).
- **Documents & roadmap:**
  - Update `docs/notes/dialect-lowering.md` §Definition generator,
    `docs/pliron-future.md` §Defining the dialects, `docs/architecture.md`,
    `docs/symbol-map.md`, `docs/shrinking-mojito.md`, and `CHANGELOG.md`.
  - Delete R3291 from `docs/roadmap.md` and run `scripts/roadmap.py lint`.

**Stop when** the proc-macro ratchet test passes, every dialect in
`crates/mojito-dialect` uses `ods/*.toml`, R3291 is deleted, `scripts/roadmap.py lint`
passes, and before/after measurements are recorded.

---

## Risks and Mitigations

| Risk | Mitigation |
|---|---|
| Format printer/parser subtle whitespace or error-message mismatch vs. `pliron-derive` | P1 tests every emitted format pattern against Pliron's own `derive_format` output on real sample strings (`< $a, $b >`, `< $a > : $ty`, `vec($0, CharSpace(\`,\`))`, `operands(CharSpace(\`,\`))`), and P3–P6 gate on **zero** `.mlir`/`.expected`/`.error` diffs across all 1,464+ dialect cases. |
| `pliron-build` grows larger than the lines it saves | Keep `src/format.rs` strictly to the 3 measured directives (~150–200 lines) and `src/emit.rs` to the 6 measured constraint kinds. Hard budget: `crates/pliron-build` ≤2,500 code lines at P2; P3 checks the lines really saved against P0's projection. |
| `OUT_DIR` generated code degrades `rust-analyzer` go-to-definition | `rust-analyzer` expands `include!(concat!(env!("OUT_DIR"), ...))` cleanly once `build.rs` runs (and avoids proc-macro server crashes/lag); verify in P3 before scaling to P4–P6. |
| `linkme`/`inventory` expansion changes in a future Pliron 0.21+ release | All generated registration goes through one helper in `pliron-build` (and one `macro_rules!` in `mojito-dialect`), so any future Pliron upgrade updates a single ~20-line function rather than 250+ call sites. |
| Error message text changes break `tests/dialect_verifier/**/*.error` | Declarative `Verify` codegen calls Mojito's existing diagnostic helpers verbatim; P3–P6 forbid editing `.error` goldens. |
| `mojito-dialect/src/inventory.rs` breaks when `#[pliron_op]` moves out of `src/` | `pliron-build` emits `pub const REGISTERED_OPS: &[&str]` per dialect; `inventory.rs` reads it directly (cleaner than scraping source files). |
| Generated code repeats what `pliron-derive` emits, so each Pliron release can change it under us. The first is likely the bytecode release, if that adds something to the derives | P1's test compares a generated entity with the same one written with Pliron's derives: text, hash, clone, and interface casts. Run it first on every Pliron bump. If the bytecode release is close when P1 would start, wait for it. |

---

## Verification

Per slice (P1–P6):

- `cargo build` and `cargo build --features backend-pliron` (with `LLVM_SYS_231_PREFIX="$(scripts/llvm-prefix)"`)
- `cargo clippy --all-targets`
- `cargo nextest run -p pliron-build` (includes the zero-proc-macro output assertion)
- `cargo nextest run --test backend_isolation_test` (confirms `pliron-build` never pulls LLVM into the default build)
- `cargo nextest run -p mojito-dialect`
- `cargo nextest run --test dialect_pass_test --test dialect_test --test dialect_lowering_test`
  (`dialect_pass_test` runs the `tests/dialect_verifier/` cases too)
- `scripts/smoke --suites` on P3–P6
- `MOJITO_PARITY_ONLY=hello_world,generic,stdlib_heavy cargo nextest run --features backend-pliron --test heavy the_parity_manifest_runs_through_the_dialects` on P4–P6
- `scripts/roadmap.py lint` on P0 and P6

---

## Entries to File and Amend (at P0)

- **Amend R3291** to be P0 in track `ods`: its trigger of 150 ops ignores
  attributes and types. File P1 to P6 with it.
- **Amend `docs/shrinking-mojito.md`**: Horizon 2.1 and Priority 1 say 6k–11k
  net lines and give proc-macro removal equal weight. The figures are about
  3,000 net, 5,500 once upstream, and 0.15–0.35 s of a check.
- **File at P6:** an entry for the 99 non-entity payload structs and enums that
  still use `#[format]` and `#[derive(CloneIntoContext, StableHash)]`. It takes
  them to generated or plain Rust, which leaves only Pliron's interface
  declarations and `linkme`'s registration, both of which Pliron requires.
- **File at P6** (`Waits on`): replace local `crates/pliron-build` with
  released `pliron-build` from crates.io once upstream publishes it.
