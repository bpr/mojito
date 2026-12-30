# Mojito VM Instruction Set

This document describes the ops Mojito's register VM runs, in the style of an
assembly-language manual.

The VM has no instruction set of its own. It runs the elaborator's finished
`kgen.func` ops, the same module the LLVM backend lowers, as upstream's
interpreter runs the ops of a module. Each op is named by its dialect
(`hlcf`, `kgen`, `lit`, `pop`, `index`, and `mojito` for the ops with no
upstream counterpart) and verified by its own verifier before the VM sees it.
`mojito emit-dialect FILE` prints a program's module before elaboration, and
`mojito exec` runs one ([`artifact-format.md`](artifact-format.md)).

The authority is the code: `mojito_dialect::inventory::DIALECT_OPS` lists every
op, `crates/mojito-vm/src/machine/dialect.rs` decodes an op, and
`machine::load::Op` is what it is decoded into. An op named in neither table
below loads as `Op::Unsupported` and traps when control reaches it
(`RuntimeError::Unsupported("vm: <op>")`).

## Machine Model

A function is loaded once, before it first runs. Loading fixes each value's
offset in the frame's register block, each stack allocation's storage in the
frame, how each call binds each operand, and each address computation's byte
offset.

- A **register** holds one SSA value: the bytes of its type's native layout
  (`docs/native-abi.md`), with a mask of the bytes that hold a value. A value
  is the register its name `r<N>` gives it, or the next one past every named
  one.
- **Memory** is the frame's stack allocations, the heap's allocations, and the
  read-only constants, addressed by 64-bit addresses. A local variable is a
  `pop.stack_allocation`, read and written by `pop.load` and `pop.store`.

An op reads a register through its static type. The VM keeps no runtime tag, so
a value is never inspected to choose a behavior.

A function's body is one block, as is each region of a region op. Every block
holds zero or more ops, then one terminator.

A use of a byte that holds no value traps where it is undefined behavior
natively: a division by an undefined divisor, an access through an undefined
address, an undefined operand of a heap or host call. Any other computation over
one gives a result that holds none, as LLVM's poison does. An op that only moves
a value carries its mask.

## Constants

| Op | What it does |
|---|---|
| `kgen.param_constant` | The value's bytes at its type's layout; a constant of a zero-sized type does nothing, and `#interp.uninitmem` gives a register holding no value |
| `mojito.literal_materialize` | The exact numeric literal at its checked runtime type: integers wrap to the destination's width, and floats round once from the exact value |
| `pop.global_constant` | The address of a read-only allocation holding the value's image, written the first time the op runs |
| `mojito.store_to_mem` | The register's bytes in fresh compile-time memory, and its address |
| `kgen.is_run_in_comptime_interpreter` | Whether a compile-time evaluation runs the frame |
| `kgen.source_loc` | The outermost site of a `kgen.source_loc` that did not fold, or the pin's placeholder in a compile-time fragment |

## Scalars And Lanes

Each lane is computed by the evaluator the folder also calls
(`mojito_dialect::mlir`, `mojito_dialect::llvm_intrinsic`).

| Op | What it does |
|---|---|
| `pop.add`, `pop.sub`, `pop.mul`, `pop.div`, `pop.rem`, `pop.neg`, and the other `pop` arithmetic | Lane arithmetic; integers wrap, and an integer division truncates toward zero and traps on a zero divisor |
| `pop.cmp` | A lane comparison, into a `bool` vector |
| `index.*` | The same operators on an `index` |
| `mojito.not` | The negation of a condition |
| `pop.cast`, `pop.bitcast` | Each lane converted, or the operand's bits retyped |
| `pop.cast_to_builtin`, `pop.cast_from_builtin` | An `index` or `i1` as its `!kgen.scalar` storage, or back |
| `pop.select` | One operand, by a condition |
| `pop.simd_splat`, `pop.simd_shuffle`, `pop.simd_select`, `pop.simd_extractelement`, `pop.simd_insertelement` | Upstream's `pop.simd.*`; an extracted or inserted lane past the vector traps |
| `pop.simd_reduce_and`, `pop.simd_reduce_or` | The `and` or `or` of a vector's lanes |
| `pop.call_llvm_intrinsic` | The LLVM intrinsic it names, where `llvm_intrinsic::evaluate` has it |

A source operator is not one of these. The emitter makes every operator a call
of its dunder (`a + b` calls `a.__add__(b)`), and the ops above are what the
library's `SIMD` and `Bool` bodies apply to their storage.

## Aggregates

| Op | What it does |
|---|---|
| `kgen.struct_create`, `pop.array_create`, `pop.array_repeat` | A value built of its parts, each at its offset; padding holds no value |
| `kgen.struct_extract`, `pop.array_get`, `mojito.field_get` | A part of a value; `mojito.field_get` through a reference loads the field |
| `pop.array_replace` | The array with one element replaced |
| `kgen.variant_create`, `mojito.variant_copy` | A `Variant` holding one alternative, its payload moved or copied in: bit for bit, or by the call of the constructor the op names |
| `kgen.variant_is`, `mojito.variant_tag` | Whether an alternative is held, and which |
| `kgen.variant_get` | The payload of an alternative, which must be the one held |
| `mojito.variant_take` | The payload, whatever the tag |
| `mojito.value_copy` | The operand bit for bit; one naming a constructor is a call by now |

`List`, `Dict`, `Set`, and `Tuple` are library structs, so no op builds one.

## Memory

| Op | What it does |
|---|---|
| `pop.stack_allocation` | The address of the op's own storage in the frame, holding no value from here on; one op reuses its storage each time it runs |
| `pop.stack_alloc_lifetime_start`, `pop.stack_alloc_lifetime_end` | Nothing: they bound the storage's lifetime for LLVM |
| `pop.load`, `pop.store` | A read or write of a value's bytes through an address; an atomic ordering makes it an atomic access |
| `kgen.struct_gep`, `pop.array_gep`, `pop.offset`, `pop.variant_bitcast`, `pop.variant_discr_gep` | An address past another: a field's, an element's, a payload's, or a discriminant's |
| `pop.pointer_bitcast`, `lit.ref_to_pointer`, `mojito.pointer_convert` | The same address, retyped |
| `pop.atomic_rmw`, `pop.atomic_cmpxchg`, `pop.fence` | An atomic access; one thread runs, so an ordering has no observable effect, and compile-time evaluation refuses it |

## Calls

| Op | What it does |
|---|---|
| `kgen.call` | A call of the function its callee names |
| `kgen.call_indirect` | A call through a callable `{invoke, env}`: the function `invoke` names, bound each address `env` holds, then each operand |
| `mojito.closure_make` | The callable of a lifted function |
| `pop.external_call` | A C call: the heap's `mjrt_alloc` and `mjrt_free`, a runtime entry point, or a libc function on the VM's allowlist |

Operand *i* binds the callee's parameter *i*. A method's receiver is operand 0
(`mojito_dialect::call_bindings::passes_receiver`). A parameter passed by address
takes the argument's address, and any other its value; which one is the callee's
declaration's question (`mojito_dialect::call_bindings::parameter_bindings_of`), never
a runtime tag's. A value bound to a by-address parameter is copied into storage
of the callee's frame. An initializer's `out self` is storage of its own frame,
whose value is the call's result.

A raising call has two results, a flag and its value, and names the error slot it
writes. The callee's `lit.error_return` writes the error there and sets the flag.
An `hlcf.if` on the flag follows the call and raises through the slot.

Each destructor and each copy or move constructor that runs code is a
`kgen.call` like any other, written by `check-lifetimes` or the elaborator.

## Regions

The VM steps region ops with a cursor in each frame, so no region recurses on
the host's stack.

| Op | What it does |
|---|---|
| `hlcf.if` | Its `then` region, an elif's, or its `else`, by their conditions |
| `hlcf.loop` | Its body until an `hlcf.break` names it |
| `hlcf.match` | The first case that completes, or its `else` |
| `lit.try` | Its body; its handler when a raise names it; its `else` when the body completes |

| Terminator | What it does |
|---|---|
| `hlcf.return` | Returns from the function, whatever region it ends |
| `hlcf.yield` | Ends a region with its op's results |
| `hlcf.if_elifcond_yield` | Ends an elif's condition region with the condition |
| `hlcf.break`, `hlcf.continue` | Leaves, or starts again, the loop of its label |
| `hlcf.match_next`, `hlcf.match_complete` | Tries the next case, or ends the match |
| `lit.try_yield` | Ends a `lit.try`'s part normally |
| `lit.try_raise` | Enters the handler of the `lit.try` of its label, the error already in that op's slot |
| `lit.error_return` | Raises the error in the function's error slot out of the function |
| `hlcf.unreachable` | Traps when reached |

A `finally` has no region by now: `lower-semantic-cf` copied it before each exit
it guards.

## What The VM Refuses

These ops belong to earlier stages. Each has been erased or rewritten before a
module reaches the VM, and one that survives traps as unsupported.

| Ops | Who takes them out |
|---|---|
| `lit.var_decl`, `lit.ref_load`, `lit.ref_store`, `lit.load_consume`, `lit.ref_struct_ger`, `mojito.ref_make` | `lower-lit`, into `pop` memory ops |
| `mojito.loans_establish`, `lit.ownership_use`, `lit.ownership_mark_initialized`, `lit.ownership_mark_destroyed` | `check-lifetimes` reads them, and `lower-lit` erases them |
| `mojito.destroy`, `mojito.drop_reg`, `mojito.value_move` | The destructor's or constructor's call replaces each |
| `mojito.call_method`, `kgen.call_param` | The elaborator, into the `kgen.call` of the member |
| `hlcf.comptime_if`, `hlcf.comptime_for`, and their terminators | The elaborator decides and unrolls them |
| `kgen.param_assert`, `kgen.rebind`, `kgen.struct_concat`, `kgen.struct_load_indirect` | The elaborator, once an instance closes them |

## Worked Example

For this source:

```mojo
def add_one(x: Int) -> Int:
    return x + 1
```

the module holds, with each `Int` type written out as `Int` and its
`!kgen.scalar<int>` storage as `scalar`:

```text
kgen.generator @add_one {
  ^entry(r0: Int):
    r1 = kgen.param_constant 1 : scalar
    r2 = mojito.field_get r0 "_mlir_value" : scalar
    r3 = pop.add r2, r1 : scalar
    r4 = kgen.struct_create r3 : Int
    hlcf.return r4
}
```

`Int.__add__` was inlined. The elaborator makes the generator the
`kgen.func @add_one` the VM runs, and `main` calls it by a `kgen.call`.
