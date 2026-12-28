# The Shared Native Target, Layout, and Runtime ABI

This is the normative contract every native backend (Pliron today, Cranelift or
any later backend) compiles against. Its code owners are
`crates/mojito-native-core` below the dialects — `target.rs` (checked build
configuration), `rt_abi.rs` (the runtime contract table), and `layout.rs` (how
sizes and alignments compose) — `crates/mojito-dialect` — `layout.rs` (the
layout each type answers for, as upstream's types implement
`DataLayoutInterface`) and `materialize.rs` (constant byte images) — and
`crates/mojito-native`'s `mangle.rs` (symbol mangling) above them, with one
runtime implementation, the independently versioned `crates/mojito-runtime`
C-ABI library. Backends consume these; they never re-derive layout from Rust's
unspecified `repr(Rust)`, from LLVM defaults, or from the VM.

Three artifacts stay in lockstep: this document, the `rt_abi` contract table,
and the `mojito-runtime` implementation. The agreement is mechanical, not
aspirational — see [Mechanical checks](#mechanical-checks).

The register VM implements this layout: it runs concrete ops over an emulated
byte address space, each value at the size, alignment, and form this document
gives it (`crates/mojito-vm/src/machine/`), its constants written by the same
materializer, and `mjrt_*` and the libc allowlist emulated over that address
space against `rt_abi`'s signatures. It does not link `mojito-runtime`, and
`mojito-runtime` must never depend on the `mojito` crate.

## ABI versioning

- `ABI_VERSION` (currently **9**) is a monotonic `u32` declared identically in
  `mojito_runtime::ABI_VERSION` and `native::rt_abi::MJRT_ABI_VERSION`. Bump
  it on any change to an exported symbol's signature or semantics, an
  exported `#[repr(C)]` type's layout, a trap category's meaning, or any rule
  in this document that generated code depends on. Version 2 introduced the
  headered allocator (zero-size requests allocate, `mjrt_dealloc` validates
  against the header), the size-less `mjrt_free`, and
  `mjrt_unhandled_error`. Version 3 made raising functions return tagged
  `{tag, ok, err}` outcomes through an outcome out-pointer (a generated-code
  rule — see [Errors and exceptional control
  flow](#errors-and-exceptional-control-flow)) and added the
  lifecycle-event reporter `mjrt_trace`. Version 4 added the `input()`
  line reader `mjrt_read_line` and its stdin-failure trap category (6).
  Version 5 made zero-size `mjrt_alloc` requests return the aligned dangling
  sentinel (no allocation) with sentinel-address frees as no-ops — the
  stdlib's `unsafe_alloc[T](0)` neutralization idiom abandons nothing.
  Version 6 added runtime layout/lifetime tracking alongside allocation
  headers and added `mjrt_pointer_status`,
  dynamic-message `mjrt_abort`, and trap categories 7–14 for abort, pointer
  lifetime, and `MaybeUninit` failures. Version 7 added `mjrt_repr_string`
  and trap category 14 for a Variant tag mismatch. Version 8 added the
  inline `MjString` form (`MJ_STRING_FLAG_IS_INLINE`), which
  `mjrt_read_line` writes for a line of up to 23 bytes. Version 9 put an
  owned `MjString`'s 8-byte reference count (`MJ_STRING_REF_COUNT_SIZE`)
  at the start of its allocation, before `data`, which `mjrt_read_line`
  writes as 1 for a longer line.
- Every linked runtime exports the inspectable `u32` data symbol
  `mjrt_abi_version` and the function `mjrt_version() -> u32`; the
  synthesized executable wrapper references `mjrt_version`, so every produced
  binary carries the version symbol (visible to `llvm-nm` and friends).
- Mismatch handling: the runtime is linked statically, so a version mismatch
  is structurally impossible in produced executables today. When Stage 3
  introduces runtime startup, the wrapper's version call becomes a startup
  check that traps with a diagnostic on disagreement; dynamic linking, if
  ever offered, requires that check first.

## Checked build configuration

All native build knobs are checked types in `native::target`; backends never
receive raw strings:

Native development, testing, and release gates cover the supported Linux target
only. Adding another host or target is not a promotion requirement and requires
its own explicit support decision and testing infrastructure.

- **Target triple** — `Triple`, currently exactly
  `x86_64-unknown-linux-gnu`. Each triple carries its canonical name and its
  pinned LLVM data-layout string:

  ```text
  e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128
  ```

  Both are stamped as `target datalayout`/`target triple` on every emitted
  LLVM module, and every `clang` invocation passes `--target=<triple>`.
  The string is pinned against the installed LLVM 23.1 toolchain by test.
- **Target CPU** — `TargetCpu`: a CPU name from the pin's x86-64 table
  (`native/target/x86_cpus.rs`, generated from the pin's
  `--print-supported-cpus` and `--print-effective-target` by
  `scripts/gen-x86-cpu-table`), plus the user's `--target-features` edits.
  - A name outside the table is rejected (`unknown target CPU 'NAME'`).
  - The default is the host CPU, as at the pin (`TargetCpu::host`): the
    host's CPU *name* with that name's table features, not the features
    the host reports. Feature edits without a CPU start from it.
  - The name comes from `native/target/x86_host.rs`, a port of the x86 arm
    of LLVM 23.1's `sys::getHostCPUName` (`host_cpu_name`), cross-checked
    against the installed LLVM's `LLVMGetHostCPUName` in the pliron lane.
  - A host name outside the table (`generic`, for an unknown vendor,
    family, or model) falls back to the `x86-64` baseline
    (`+cmov,+cx8,+fxsr,+mmx,+sse,+sse2,+x87`). What the pin does on such a
    host is unverified.
  - `NativeTarget::new` keeps the baseline for callers whose CPU must not
    follow the host; the Pliron test helpers pin it, as LLVM's tests pin
    `-mcpu`.
  - The effective feature list is the pin's merge rule. An item is
    `+name`, `-name`, or a bare `name` (enabled); empty items are skipped.
    Each edited name keeps its last sign at its first position. The `+`
    edits come first, then the CPU's table features the user did not name,
    then the `-` edits. No implication is applied (`-sse2` keeps `+sse`).
  - A name LLVM does not know is kept, with the pin's warning
    (`'+NAME' is not a recognized feature for this target (ignoring
    feature)`).
  - `TargetCpu::has_feature` is literal `+name` membership of that list.
  - The elaborator holds the same target as the backend, so `run` on the
    VM answers a target query for the requested CPU, as `mojo run` does.
  - The target queries read it as the `#kgen.target` attribute
    `NativeTarget::kgen_target` builds: `triple` is `Triple::name`,
    `arch` the CPU name, `features` the effective list joined with `,`,
    `data_layout` `Triple::data_layout`, `index_bit_width` the pointer
    width in bits, and `simd_bit_width` 512 under `avx512f`, else 256
    under `avx2`, else 128. `target_get_field` derives `triple_arch` and
    `os` from the triple's first and third components (`unknown` when
    absent), and `target_has_feature` is `TargetCpu::has_feature`'s rule.
  - Every function a native module defines carries `"target-cpu"` and
    `"target-features"` string attributes with these values; declarations
    carry none. All functions of one module share the pair, so vector
    arguments agree across the module. The runtime C ABI passes no
    vectors, so the CPU is not part of `MJRT_ABI_VERSION`.
- **Optimization profile** — `OptLevel`: `O0` (backend baseline cleanup
  only) or `Release` (LLVM `default<O1>` over the emitted bitcode).
- **Output kind** — `EmitKind`: `plir | ll | bc | obj | exe`; binary kinds
  require an output path (`BuildConfig::validate`).
- **CLI** — `--target TRIPLE` or the pin's `--target-triple TRIPLE`
  (default: the build host; error when the host is unsupported),
  `--target-cpu CPU` (default: the host CPU), `--target-features LIST` (edits
  over the CPU's table), `--native-opt 0|release` (alias: `1`), `--emit KIND`,
  `-o PATH`, `--native-debug none|lines` (default `lines`: DWARF line
  tables, the pin's `-g1`, locating every instruction from its op, with
  inlined frames, on objects and executables; source labels are embedded exactly as given, never
  absolute build paths), and `--print-toolchain` (report the resolved
  clang/`opt` paths and versions, target data layout, target CPU and
  effective features, and runtime archive
  with its provenance, sha256, and embedded ABI version, as stable
  `key\tvalue` lines). Runtime-archive discovery follows a fixed ordered
  contract: `--runtime-lib PATH`, then `MOJITO_RUNTIME_LIB`, then the
  installation-relative bundle path (`<exe>/../lib/libmojito_runtime.a`),
  then the development target-tree walk; explicit steps that name a
  missing file are hard errors, never fallthroughs, and the selected
  archive's provenance, sha256, and embedded ABI version are validated
  before linking. `scripts/package-pliron` assembles the versioned
  release bundle (`bin/mojito`, `lib/libmojito_runtime.a` +
  `lib/runtime-link.tsv`, docs, smoke fixture, `manifest.tsv`,
  `checksums.sha256`, deterministic tar). `--emit obj` writes a sidecar `<obj>.link.tsv`
  manifest (schema, target, ABI version, object and runtime sha256,
  ordered libraries, clang major); `mojito link OBJ -o EXE
  --backend pliron` validates every manifest field against the resolved
  toolchain before issuing the same deterministic link line, so nobody
  reconstructs the clang command by hand. Objects contain the synthesized
  C `main` wrapper, and the `compile` verb's `--emit ll`/`--emit bc`
  artifacts include it too, so hand-linking them against the runtime
  archive resolves `main` exactly as `--emit exe` does.

JIT execution additionally requires `target == host`.

## Scalar semantics

| Checked type | Native type | Rules |
| --- | --- | --- |
| `Int` | `i64` (signless) | Signed operator selection (`sdiv`/`srem`/`ashr`, signed predicates). **Overflow is defined two's-complement wrapping** for `+ - *`, unary `-`, and `**`; shifts mask the amount `& 63`. `//`/`%` trap on a zero divisor (exit category 1) and define the single overflowing case `MIN // -1 == MIN`, `MIN % -1 == 0` (native lowering sanitizes the divisor because LLVM `sdiv`/`srem` are poison there). `**` is `SIMD.__pow__`'s compiled body (`_powi`'s square-and-multiply over wrapping multiplication, the exponent cast to `Int32`), which the VM runs too; a negative exponent gives `0`, `1`, or `-1` and never traps. |
| `UInt` | `i64` (signless) | Unsigned operator selection (`udiv`/`urem`/`lshr`, unsigned predicates); **wrapping mod 2^64** for `+ - *` and `**`; same trap rules. |
| `Bool` | `i1` in SSA | At ABI boundaries (returns read through the JIT, future by-value fields) the storage unit is one byte and producers zero-extend; consumers may rely only on the low bit. Layout is size 1, align 1. |
| `Float64` | `double` | IEEE 754 binary64, no fast-math flags. `!=` is the **UNE** predicate and every other comparison is ordered — so `NaN != x` is True (`Bool(NaN)` is True via `fcmp une 0.0`) and other NaN comparisons are False. Signed zero follows IEEE (`0.0 == -0.0`; displays keep the sign). `//` and `%` are `floor`-based expansions (`fdiv` + `llvm.floor`, `x - y*floor(x/y)`) with **no zero trap** — infinities and NaN flow through. `**` is `SIMD.__pow__`'s compiled body (`_powf_scalar`'s `exp(log)`), which the VM runs too, so the two agree bit for bit. |
| `Float16` / `Float32` | `half` / `float` | IEEE 754 binary16 / binary32, layout 2/2 and 4/4. Arithmetic matches the VM, which computes at f64 and rounds the result to the lane once (`Dtype::round_lane`): scalar `+ - * /` widen with `fpext`, operate at `double`, and `fptrunc` back. `Float16` vector arithmetic and reductions, its rounding dunders, and its `pop.fma` widen the same way, because LLVM lowers `half` arithmetic through `float` (double-rounding a product or quotient) and has no half-precision libm entries. Comparisons and negation run at the lane type. Display and `hash` read the exact f64 view (`mjrt_fmt_f64`), so no runtime entry sees a narrow float. The `half` conversions may lower to the `__extendhfdf2`/`__truncdfhf2` builtins, which the linked runtime library provides. A JIT entry returning `Float16` is refused, since stable Rust has no `f16` return type. |
| `DType` | `i8` | The bundled library struct, held as its one `!kgen.dtype` field: upstream's one-byte dtype code (`Dtype::code`: `bool` 1, `int` 3, `uint8`…`int64` 134–141, `float16` 79, `float32` 81, `float64` 82). Its `==`/`!=`, `is_*` queries (the code's masks: 64 float, 128 sized integer, 1 signed), `write_to`, and `__hash__` (the code as a `UInt8` lane) are its declared bodies over `pop.dtype.to_ui8`. Layout is size 1, align 1. No runtime entry sees it. Upstream's `!kgen.dtype` (`TyKind::KgenDtype`) is the same `i8`, and `pop.dtype.to_ui8` / `pop.dtype.from_ui8` are the identity on it: no native check rejects a code no dtype has. The builtin `ui8` (`TyKind::Ui8`) is a `UInt8`'s `i8`. |

Sized integer lanes (`UInt64`, `Int32`, … as width-1 `SIMD`) add `//` and
`%` with upstream's integer-`SIMD` rule: floor semantics for signed dtypes,
a zero divisor selects a zero lane instead of trapping, and the single
overflowing signed case (`MIN // -1`) wraps to `MIN` / `0` (the lowering
substitutes a divisor of `1` where LLVM division is poison). Their `*`
wraps at the dtype width on both backends.

Conversions: `Int(f)`/`UInt(f)` are the saturating `llvm.fptosi.sat.i64.f64`/
`llvm.fptoui.sat.i64.f64` intrinsics (NaN → 0) matching the VM's `as`-cast
semantics; integer→float are `sitofp`/`uitofp`; `Bool(x)` is `x != 0` under
the type's own `!=`; `Int(b)`/`Float64(b)` zero-extend/convert the i1.

The VM implements the same wrapping definitions through the lane rules
it shares with the native backend's constant folding
(`mojito_types::mlir::binary_lane`), so integer overflow is no VM/native
divergence.

## Layout

Owned by `native::layout::LayoutCx`, keyed off checker `Ty` plus the
program's `Declarations` struct index (an op's struct identity is the
specialized name; an erased instance, `Box$mono$V$REMOVED$ARG`, is declared
with the same fields as every instance agreeing on its kept arguments, so it
lays out identically and its values cross the call boundary unchanged).
Rules:

- Fields lay out in **declaration order** with C-style padding: each field at
  the next offset aligned for it; aggregate alignment is the maximum field
  alignment (at least 1); total size pads to that alignment. No reordering.
- A zero-sized type has size 0, alignment 1, and forces no padding.
- A register-passable struct or tuple of size 0 (a field-less
  `TrivialRegisterPassable` struct, a function's inflated type, a tuple of
  such) has no runtime representation, as upstream's `LowerKGENToLLVM`
  lowers an empty register-passable `!kgen.struct` to a type holding no
  bits. A memory-only struct of size 0 keeps its (empty) storage, since
  upstream passes a memory-only value by `!lit.ref` whatever its size.
- Scalars: `Int`/`UInt`/`Float64` are 8/8, `Bool` and `DType` are 1/1, `None` is a ZST.
- A generator value (`__generator_type[...]`, upstream's `!kgen.generator`)
  is a ZST: its trivial register value holds nothing at run time.
- `Pointer`/`Ref` are one target pointer (8/8); origins and ownership facts
  erase after validation. A pointer or reference in address space N is
  LLVM's `ptr addrspace(N)`, laid out by the data layout's `pN` entry
  (x86-64: spaces 270 and 271 are 4/4, every other space 8/8). Allocas,
  runtime buffers, runtime entry points, and the C ABI table are space 0;
  a `ref`/`mut` parameter and a `ref` result are generic `ptr` slots, so a
  non-generic operand there is rejected until the ops record its
  space (R2432). A reference adds runtime metadata only when its
  checked type requires it — no checked type does today. Dangling ZST-style
  pointers are aligned sentinels, never null.
- `Tuple`/`RuntimePack`/nominal structs are ordinary aggregates of their
  element/field types. A struct `Declarations::translated_type` unwraps
  (one field, declaring `RegisterPassable` or `TrivialRegisterPassable`
  unconditionally, lifecycle members or not) lays out as its field, which
  is the same size, alignment, and offset 0.
- A `!pop.array<n, T>` is `n` elements of `T` at its stride, aligned like one
  element. Its size is closed before layout: a parameter size is an
  elaboration-time value, and layout rejects one left symbolic.
- A homogeneous run-time collector is the bundled `VariadicList[T, is_owned]`,
  an ordinary struct whose one field is upstream's `Span[Pointer[T, origin],
  ImmUntrackedOrigin]`: `{ data: ptr to [len x ptr], size: Int }` (16/8). It
  declares `RegisterPassable`, so it is held as that `Span`, the same layout,
  and passed as an aggregate parameter. The call builds it in the ops: each
  element is the caller's own place for a `read` collector, or a caller slot
  the element is moved into, and `data` points at the caller's
  `__passed_varargs__` slot, the `!pop.array` of their addresses (zero-size
  when `len == 0`), which `VariadicList`'s `@implicit` constructor wraps. An
  owned list's callee owns the elements: a consuming iterator narrows its copy
  of the span past each element it moves out, and the list's `__deinit__`
  destroys the elements the span still covers, last to first, through their
  addresses.
- A `read` heterogeneous collector is the bundled `VariadicPack`, an ordinary
  struct whose one field is upstream's `!lit.ref.pack`: one target pointer per
  element, in order (`8 × n`/8), held as that field. The call builds it in the
  ops over the caller's own places, or caller slots it binds an rvalue element
  to and destroys after the call.
- `Variant[T1..Tn]` is a `u32` tag at offset 0 (the alternative's index in
  the type — the ordering is part of the type) with every payload overlaid at
  the first offset aligned to the widest alternative; size pads to
  `max(4, payload align)`. An `enum`'s `__EnumStorage[T1..Tn]` is the
  same layout over its case payload types, its tag the case index; upstream
  sizes that tag `u8`/`u16`/`u32` by case count (`docs/notes/enums.md`).
- `SIMD[dtype, width]` with `width > 1` is a contiguous scalar aggregate of
  `width` lanes (sized one byte per `bool` lane, as the pin's `size_of`
  is), aligned like one lane. Width-one SIMD aliases retain their scalar
  ABI. This storage form is the only ABI-visible representation: the
  Pliron backend computes on multi-lane values as LLVM fixed vectors in
  SSA, so its vector loads and stores declare the lane alignment. A `bool`
  vector loads and stores as the `<N x i1>` it computes as, which LLVM
  packs one bit per lane, lane 0 the low bit, into the leading
  `ceil(N / 8)` bytes, as the pin's does; the rest of its storage is
  padding no access reads.
- A **retained callable** (`TyKind::Func`) is the two-word value
  `{ invoke: ptr, env: ptr }` (16/8). `invoke` is a backend-interned thunk
  (`mjthunk_<n>`, outside the `mj_` mangle image); `env` points at the
  frame-local environment record of the creating `mojito.closure_make`, or is null
  for a bare function value or empty-capture closure. Generic callable
  values (a `TyKind::Generator` over a `TyKind::Func`) have no representation: monomorphization turns
  each call through one into a direct call to its instance, passing a
  by-reference environment's places as the lifted body's leading reference
  arguments. A by-value environment has nowhere to live and rejects.
- A numeric literal (`IntLiteral[v]`, `FloatLiteral[v]`) is zero-sized,
  as upstream's field-less literal structs are: it occupies no storage and
  no argument slot, and each reader converts the number its closed type
  carries.
- Types with no defined native representation (type packs still
  parametric) reject with a contextual diagnostic — backends never
  guess.

### Strings and the constant pool

- A **string literal** (`StringLiteral[value]`) is zero-sized, as upstream's
  field-less struct is: its text is the type's `value` parameter, and each
  reader interns it where it uses it. Interned string bytes live in private
  constant globals named `mjstr_<n>` (an underscore — pliron identifiers
  admit no `.`), numbered in deterministic first-use order and deduplicated
  by content within a module. Each global holds the bytes and then a NUL
  that no length counts, so a C string view over a literal needs no copy.
- A **`!kgen.string`** (`TyKind::KgenString`) is the borrowed descriptor
  `MjStrDesc { data: *const u8, len: u64 }` (16/8): `len` bytes of UTF-8,
  not NUL-terminated, never owned by the consumer. A constant is its
  interned bytes', `pop.string.address`
  reads its `data`, and `pop.string.size` its `len`. A closed parameter
  list of them is a private constant global `mjconst_<n>` of descriptors
  over the interned bytes.
- The **nominal `String`** is its declared stdlib fields laid out by the
  ordinary aggregate rules — upstream's `{ _ptr_or_data: *mut u8,
  _len_or_data: i64, _capacity_or_data: i64 }` (24/8), the runtime's
  `MjString { data, size, cap }`, in one of three forms told apart by
  `cap`:
  - **inline**: `cap` has `MJ_STRING_FLAG_IS_INLINE` (bit 63, upstream's
    `FLAG_IS_INLINE`) set; the first `MJ_STRING_INLINE_CAPACITY` (23) bytes
    of the three fields are the UTF-8 data, and bits 56–60 of `cap` its
    length (`MJ_STRING_INLINE_LENGTH_START`). Neither `data` nor `size` is
    a pointer or a length; a reader tests the flag first. The String frees
    nothing, and its capacity reads as 23;
  - **owned**: `cap` has `MJ_STRING_FLAG_IS_REF_COUNTED` (bit 62,
    upstream's `FLAG_IS_REF_COUNTED`) set and its other bits are the
    capacity in 8-byte units; `data` holds `size` initialized bytes of
    that capacity, `MJ_STRING_REF_COUNT_SIZE` (8, upstream's
    `REF_COUNT_SIZE`) bytes into an `mjrt_alloc` allocation whose first
    word is the buffer's reference count. A copy shares the buffer and
    bumps the count, a mutation of a shared buffer copies it out first, and
    the String that drops the count to 0 frees the allocation;
  - **static**: both flags are clear (`cap` is 0, or bit 61 alone, below);
    `data` points at `size`
    bytes the String neither frees nor writes, such as an interned literal,
    and the capacity reads as `size`. A mutation inlines a short string and
    copies a longer one into an owned buffer first.
  - In any form, bit 61 of `cap` (upstream's `FLAG_HAS_NUL_TERMINATOR`)
    records that a NUL follows the data, so a C string view writes none. The library sets it for `String(literal)`,
    since every interned constant ends in a NUL no length counts, and
    clears it on every append and resize; a bridge reads only bits 62 and
    63 and never sets it.
- A literal's `byte_length()` and `ptr()` read the descriptor: the interned
  constant's address and length for a compile-time literal, or a runtime
  descriptor's `data`/`len`. Every String and `StringSpan` constructor,
  including the literal ones, compiles from its stdlib body:
  `String(literal)` is the static form over `ptr()` and allocates nothing,
  and `StringSpan(literal)` is the ordinary 16/8 aggregate
  `{ _data: *const u8, _size: i64 }` whose `_data` is `ptr()`. A view owns
  no heap, so no release runs; `mjrt_pointer_status` classifies the
  constant pool address as live. `String.__deinit__` compiles from its
  library body, dropping its reference to an owned buffer only and freeing the
  allocation at a count of 0 (`dealloc` lowers to `mjrt_free`). A String
  the backend builds itself — a compile-time String
  constant, a literal default or argument, a raised literal message — is
  static over the interned bytes; a copy of runtime text is inline at 23
  bytes or fewer and otherwise owned over a buffer of its length rounded up
  to 8 bytes, after a count of 1. A bridge that reads a String's text (a raised message, the
  unhandled-error report, `abort`, a prompt) selects the inline bytes or
  `data` by the flag, branch-free.

### Errors and exceptional control flow

- The built-in error value is `MjError { message: MjString }` (24/8): the
  message is a nominal `String` in any form above, owned by whoever holds
  the `MjError`, whose release runs the library's `String.__deinit__` on
  the message.
- A `raises` function compiles as `void f(outcome*, params...)`: one
  prepended **outcome out-pointer** (caller-allocated, replacing the plain
  sret slot when the return type is an aggregate — a function never receives
  both). A function whose error type is `Never` — a `raises E` body
  elaborated at `E = Never` — cannot raise and has the nonraising ABI
  (`Signature::can_raise`). The outcome is laid out by the ordinary aggregate
  rules: `{ tag: u32, ok: T, err: MjError }`
  (`native::layout::outcome_layout`) with
  `tag` 0 (`MJ_TAG_OK`) or 1 (`MJ_TAG_ERR`); exactly one payload is
  initialized, selected by the tag. Success, error, return, and
  `try`/`finally` cleanup paths lower as **explicit CFG edges** — platform
  unwinding is not used and would require its own semantic/ABI/portability
  specification first.
- **MjError ownership per edge**: the raise site materializes an owned
  `MjError` (a literal message copies into a fresh allocation; an owned
  runtime string or `String` buffer is stolen; a re-raise moves). A handler
  that binds the error owns it through the bound variable, whose ordinary
  drop runs `String.__deinit__` on the message — the built-in error has no
  user destructor. A handler without a binder drops the message the same
  way after the cleanup-edge drops. Propagation byte-copies the `MjError` from the callee
  outcome into the caller's own outcome error slot (ownership transfers). An
  error reaching the executable wrapper passes its message to
  `mjrt_unhandled_error(data, len)` — `unhandled error: <message>` on
  stderr, trap category 5 (exit 69); the CLI re-renders that stderr text as
  its diagnostic for byte parity with the VM's `RuntimeError::Raised`
  display.
- **The propagation path destroys what it holds**: each raise point is a
  `raise`, a raising call's in its error region, and drop elaboration has
  destroyed at its arm's entry what the raise holds, into a handler or out of
  the function alike, as upstream's error arm does. A raising call branches on
  its callee's outcome tag; both paths join after the op, its error flag the
  join's argument, and the error region's `if` branches on it. The propagate
  block then only byte-copies the error out and tags the outcome. No native
  drop carries a run-time flag over its whole slot, and no frame exit sweeps
  one: the ops' verifiers hold every drop to a slot each path reaching it
  holds, so drop elaboration's drops are static, as upstream's destructor
  insertion leaves them.

### Retained callables

- The `invoke` thunk of a `{ invoke, env }` callable value has the contract's
  physical signature with the environment pointer prepended **after** the
  out-pointer: `[outcome*|sret*], env*, params...` — parameter kinds classify
  exactly as a compiled callee's (scalars by value, aggregates and `mut`/`ref`
  places by pointer, by-value zero-sized parameters skipped). A raising contract's
  tagged outcome flows through the thunk untouched: the thunk forwards its
  out-pointer to the target and the **caller** branches on the tag.
- A reference-returning contract (`ref_return`) returns the referent's
  address as a compiled reference-returning callee does: a `ptr` result, or,
  raising, a `Scalar(Ptr)` ok payload in the tagged outcome. The thunk
  forwards it unchanged, and the caller checks that contract and target
  agree on the result form before binding a value.
- One thunk is interned per (compiled target, capture count). The thunk
  rebuilds the target's leading capture arguments from the environment
  record and calls the target directly, each slot passing its stored place
  address. A storage-less body's capture parameters are reference
  parameters; a capture-list `def`'s body instead takes its closure's
  storage struct as its one leading `read` parameter, which a struct
  parameter receives by address, so the closure's one slot holds the
  storage's address.
- The **environment record** is frame-local storage of the creating
  `mojito.closure_make` (one entry allocation per site, slots re-stored on each
  execution): one pointer slot per capture, holding the captured place's
  address. A closure owns nothing, so dropping one does no work. No runtime
  symbol participates: the value, record, and thunks are entirely
  compiler-side.

## Calling convention

- The C calling convention (`ccc`) everywhere; specialized functions map 1:1 to
  deterministically mangled native symbols.
- Scalars pass and return by value (`Bool` as i1 in SSA, byte-sized at ABI
  boundaries as above).
- A struct `Declarations::translated_type` unwraps (one field, declaring
  `RegisterPassable` or `TrivialRegisterPassable` unconditionally) passes
  and returns as its field type would, as upstream's `LowerKGENToLLVM`
  lowers a one-element register-passable struct to its element: `struct L
  { var v: Int }` is an `i64` by value. A conditional row (`Optional[Int]`,
  `Tuple[Int, Int]`) never unwraps. Such a struct's lifecycle members take
  it as its field too: a `__deinit__`'s `deinit self` and a copy or move
  constructor's source are the field's value, and nothing is written back
  for a consumed receiver. A `@__transparent_wrapper` struct is one of
  them, so the decorator changes no native layout: where the pin's
  wrapper would differ, passing under the C ABI as its field rather than
  as a C struct, no call passes a struct (`pop.external_call`'s callees take
  primitives and pointers, and `@export` is unsupported, R936). The rules
  below apply to every other struct.
- Aggregates pass **by reference** and return through an sret-style out
  pointer — deterministic and target-independent by construction; the ABI
  deliberately does not adopt SysV register classification for aggregates.
  (The runtime C ABI itself passes only primitives and pointers, so this rule
  binds generated-code-to-generated-code calls from Stage 3 on.)
- An owned (`var`) aggregate parameter of a register-passable trivial type
  (`Declarations::copy_is_identity`: a SIMD vector, `StringLiteral`, or a
  struct declaring `TrivialRegisterPassable`) still passes by reference, but
  its callee copies the addressed value into a slot of its own at entry,
  as upstream passes such a value by value: the caller's storage is a
  register's value, which other readers may share. Every other owned
  aggregate parameter binds the caller's storage.
- A zero-sized value passed by value (a literal, `None`, an empty
  register-passable struct or tuple) is no physical parameter, as upstream
  drops a by-value argument whose LLVM type holds no bits: `take[T](e: T)`
  at a field-less `TrivialRegisterPassable` `R`, and `apply(dbl)`'s
  instance over `dbl`'s inflated type, take no argument. That covers a
  `read` or `deinit self` receiver (`R.tag()`, `D.__deinit__()`, whose
  drop still runs) and an owned argument. A zero-sized result is `void`. A
  by-address slot keeps its pointer even when the pointee is empty: a
  `mut`/`ref` argument (`mut r: R` is a `ptr`), and any memory-only
  argument (`take[E]` at a field-less memory-only `E` takes a `ptr`).
- An initializer's `out self` (`__init__`, `__copyinit__`,
  `__moveinit__`) is its result, as upstream's `out` argument is: an
  initializer of a register-passable struct that does not raise returns
  the value (a held one-`Int` struct's `__copyinit__` is `i64 (i64)`, as
  at the pin), and any other takes the caller's result storage as a
  trailing pointer parameter after its arguments, which the caller
  allocates (`FunctionDeclaration::byref_result`). A zero-sized
  register-passable result passes nothing (`R.__init__()` returns
  `void`), and the constructed value erases.
- The synthesized executable wrapper is the plain C `main() -> i32`: it calls
  `mjrt_version`, then the mangled `__toplevel__` (when present), then the
  mangled `main`, then returns 0.

## Symbols and mangling

Owned by `native::mangle`. The emitter names are already globally unique and
deterministic (`src/symbol.rs`); mangling is a purely mechanical injective
escape: prefix `mj_`, then per byte — `[A-Za-z0-9]` passes through, `_` becomes
`_u`, any other byte becomes `_hh` (two lowercase hex digits).

Reserved namespaces, all outside the `mj_` image: the wrapper `main`, the
runtime family `mjrt_*` (the `mojito-runtime` exports), and the
constant-pool families `mjstr_*` (interned text), `mjconst_*` (a
materialized constant's image), and `mjcomptime_*` (compile-time memory: a
frozen reference's, or what a view such as a `StaticString` borrows), all
private linkage — never exported from produced objects.

The only other foreign symbols generated code references are the libc
callees of `mojito_types::ffi::CALLEES` behind the `pop.external_call` builtin
(`open`, `read`, `write`, `close`, `fcntl`, `lseek`, `unlink`, `mkdir`,
`rmdir`, `opendir`, `readdir`, `closedir`, `getcwd`, `getenv`, `setenv`,
`unsetenv`, `strerror`, `__errno_location`, `memcpy`, `strlen`, `__xstat`,
`__lxstat`), declared on demand as undefined imports with the table's C
prototype — `int` parameters and results are `i32`, the
`size_t`/`ssize_t`/`off_t` family `i64`, pointers opaque `ptr`, and `open`
and `fcntl` are variadic (`i32 (ptr, i32, ...)` and `i32 (i32, i32, ...)`,
the trailing `mode` or argument passed as a promoted `i32`). Integer operands resize from
the checked scalar width to the C width and results back to the destination
register's width; a `CStringSpan` operand passes its single pointer field.
None of this is part of the runtime contract table, so it does not move the
ABI version; the `errno`, buffer, and return conventions the VM reproduces
are libc's own. Structs a callee fills (`_CStat`) rely on the declaration-
order layout rule above matching glibc's x86-64 `struct stat`.

## Output

`print` is the bundled library function, compiled like any other code: it
writes each argument's display text, `sep` between arguments, and `end`
into a `_FlushingWriteBuffer` (4096 bytes, `std.format._utils`) and flushes
it through the `write_bytes` of the `RawFileDescriptor` that its `file`, a
`BorrowedFileDescriptor` (`stdout` by default), views: an
`external_call["write"]` to libc `write(fd, data, len)` that aborts on a
short write. The VM runs the same instances, so print parity is structural:
there is one implementation of the join and of every value's display text,
not a matched pair. A `SIMD` value's text comes from its declared
`write_to`/`write_repr_to`; `mjrt_fmt_f64`, which `_write_float`'s staged
leaf calls through `pop.external_call`, still produces the VM's float text (Rust's `{:?}` shortest round
trip — `3.0`, `1e300`, `NaN`, `inf`). A program's own `write(1, ...)`
through `pop.external_call` and `print`'s flushes are both unbuffered syscalls in
program order, so they interleave as on the VM, which appends both to its
captured stdout in the same order. `print(file=)` changes only the
descriptor; `flush` is a no-op.

`mjrt_write_stdout(data, len)` writes exactly the given bytes (interrupt
retries included) and traps (category 4) on failure. Generated code no
longer calls it: `input` is the bundled library function, which prints its
prompt and reads standard input a byte at a time through libc `read`,
raising `EOF` when the input ends before any byte, as upstream's does.
`mjrt_read_line` is likewise uncalled; both rows wait for R18's bump to
retire them.

## The runtime library

`crates/mojito-runtime` — a small, independently versioned Rust library,
`crate-type = ["rlib", "staticlib"]`, no dependency on the `mojito` crate or on
a native toolchain (third-party crates under a compatible license — MIT or
Apache-2.0 — are allowed), linked into every
produced executable (discovery: `MOJITO_RUNTIME_LIB`, then the compiler
executable's directory and ancestors). Its complete export surface is the
`rt_abi` contract table; per symbol the table records the C signature,
ownership and nullability of every pointer, allocation responsibility, and
failure behavior. Summary (authoritative rows in `native::rt_abi`):

| Symbol | Contract |
| --- | --- |
| `mjrt_abi_version` (`u32` data), `mjrt_version() -> u32` | The inspectable ABI version. |
| `mjrt_alloc(size, align) -> *mut u8` | Caller owns; never null. Nonzero allocations have a hidden layout header plus a runtime lifetime record. Zero size returns an aligned dangling sentinel. Traps (category 3) on exhaustion or invalid alignment. |
| `mjrt_free(ptr)` | Consumes any live nonzero `mjrt_alloc` allocation; null and zero-size sentinels are no-ops; a repeated free traps (category 10). |
| `mjrt_pointer_status(ptr) -> u32` | Borrows pointer identity; returns 0 for live/ordinary, 1 for a dangling sentinel, and 2 for an address within a freed allocation. Generated code calls it with the pointer a `pop.offset` offsets, before each use of the computed address that may access it (never at the offset), and maps those states to categories 8 and 9; a zero-size pointee's dereference touches no memory and is not guarded, so the sentinel a zero-size `mjrt_alloc` returns reads as its element. |
| `mjrt_dealloc(ptr, size, align)` | Consumes a live nonzero `mjrt_alloc` allocation, validating `size`/`align` against its header (mismatch traps, category 3); null and zero-size sentinels are no-ops; a repeated deallocation traps (category 10). |
| `mjrt_write_stdout(data, len)` | Borrows; full write with interrupt retry; traps (category 4) on failure. Generated code no longer calls it; `print` and `input`'s prompt write through libc `write`. |
| `mjrt_fmt_i64/u64(value, out) -> u64` | Borrows `out` (≥ 20 bytes); returns bytes written; no NUL. **Unused by generated code** since integer display moved to the stdlib's Mojo bodies; the rows stay until the next `MJRT_ABI_VERSION` bump retires them. |
| `mjrt_fmt_f64(value, out) -> u64` | Borrows `out` (≥ 32 bytes); VM display text. `_write_float` calls it through `pop.external_call`. |
| `mjrt_repr_string(data, len, out) -> u64` | Borrows `data` and `out` (≥ `2 * len + 2` bytes); returns the VM's single-quoted, escaped string repr; no NUL. **Unused by generated code** since `repr` of a String moved to the compiled `String.write_repr_to`; the row stays until the next `MJRT_ABI_VERSION` bump retires it. |
| `mjrt_trap(category) -> !` | Reports on stderr, exits `64 + category` (clamped to 127); runs no destructors. |
| `mjrt_unhandled_error(data, len) -> !` | Borrows the raised UTF-8 message; reports `unhandled error: <message>` on stderr and exits `64 + 5`; runs no destructors. |
| `mjrt_abort(data, len) -> !` | Borrows the abort's UTF-8 message; reports `abort: <message>` on stderr and exits `64 + 7`; runs no destructors. `std.os.abort(message)` calls it through `pop.external_call`. |
| `mjrt_trace(kind, data, len)` | Borrows the UTF-8 payload; reports one ordered lifecycle event (`mjtrace <kind> <payload>`) on stderr. Emitted only by trace-instrumented builds, never by default emission; write errors are ignored so tracing cannot perturb behavior. Kinds: 1 drop, 2 consume, 3 cleanup, 4 raise, 5 catch. **Kind 2 has no emitter** since `lower-lit` erases `consume.var`; it stays until the next `MJRT_ABI_VERSION` bump retires it. |
| `mjrt_read_line(out)` | Borrows `out` (≥ 24 bytes) and writes an `MjString` of the line (trailing `\n` then `\r` stripped), as the library builds a String of its length: up to 23 bytes inline (`MJ_STRING_FLAG_IS_INLINE`, the length in `cap`'s top byte, the rest zero), a longer line owned, `data` 8 bytes into a fresh caller-owned `mjrt_alloc` allocation that holds a reference count of 1 and then the length rounded up to 8 bytes, `cap` its 8-byte units flagged `MJ_STRING_FLAG_IS_REF_COUNTED`, and `size` the length. EOF yields the empty inline string (nothing to free, never blocks noninteractive runs); a read error traps (category 6). Generated code no longer calls it. |

Trap categories (shared with the backend's `TrapCategory` codes and exit
codes `64 + category`): 1 div/mod by zero (exit 65), 2 `**` exponent range
(exit 66; no emitter since `**` became `SIMD.__pow__`'s body, retired with
R18), 3 allocation failure (exit 67), 4 stdout failure (exit 68),
5 unhandled error (exit 69), 6 stdin failure (exit 70), 7 abort (exit 71),
8 dangling-pointer dereference (exit 72), 9 use after pointer deallocation
(exit 73), 10 double free (exit 74), 11 uninitialized memory read (exit 75),
and 14 Variant tag mismatch (exit 78); 12 and 13, once the take and
destroy of `MaybeUninit`'s retired compiler-private storage, are unused
(R2623). Native code emits no category 11 trap: `MaybeUninit[T]` lays out
as `T`'s bytes with no presence flag, as upstream's `!pop.array<1, T>`,
so an uninitialized read, take, or destroy is undefined there as at the
pin, and only the VM diagnoses it. Categories 1–2, 8–11, and 14 reuse the VM's runtime-error category;
dynamic categories 5 and 7 preserve their executable stderr message.

## Mechanical checks

- **Default lane** (`scripts/check`, no LLVM): `tests/native_abi_test.rs`
  coerces every `mojito-runtime` export to the exact `extern "C"` fn-pointer
  type its table row implies, checks every `#[repr(C)]` type's
  `size_of`/`align_of`/`offset_of!` against the table layout, and pins the
  version and trap/tag constants across the two crates; `native::layout` and
  `mojito-runtime` unit tests pin the layout arithmetic and runtime behavior.
- **Pliron lane** (`scripts/check-pliron`): `tests/pliron_backend_test.rs`
  `native_abi_cross_checks` builds LLVM target data from the pinned
  data-layout string alone and asserts `LLVMABISizeOfType`/
  `LLVMABIAlignmentOfType`/`LLVMOffsetOfElement` agreement with the layout
  engine for every exported runtime type and a representative checked-type
  matrix; snapshot-pins the table's LLVM declaration rendering
  (`pliron::runtime_declarations`); pins the data-layout string against the
  installed clang; and inspects produced executables with `llvm-nm` for the
  version symbol and the absence of unspecified `mjrt_*` exports. All checks
  are target-only — no generated foreign code executes.
