# Upstream's `std/memory/memory.mojo`, as far as the bundle carries it:
# `forget_deinit`, which ends an owned value without running its
# deinitializer (or its fields'), the raw fills `unsafe_memset` and
# `unsafe_memset_zero`, the heap primitives `_malloc` and `_free`, and the
# uninitialized-memory ops `unsafe_uninit_move_n`, `unsafe_uninit_copy_n`,
# and `unsafe_destroy_n`. Upstream's `_memset_impl` stores
# `simd_width_of[Byte]()` lanes at a time through `vectorize` and
# `unsafe_store`, which the bundle does not carry; here it stores one byte
# at a time, and the `count=` overload over a `Scalar` pointer is omitted.
# Upstream's `_malloc` returns `Optional[Pointer]` over `pop.aligned_alloc`,
# and `_free` calls `pop.aligned_free`; here both are `external_call`s of
# the runtime's `mjrt_alloc` and `mjrt_free`, and `_malloc` returns the
# pointer itself, since `mjrt_alloc` never returns null and the bundle's
# `Optional` allocates through `_malloc`. The `Optional` overload of
# `_free` and the GPU branches are omitted.

from std.builtin.reversed import reversed
from std.ffi import external_call
from std.memory.pointer import ImmPointer, MutPointer
from std.range import range
from std.traits import IsTriviallyDeinitable
from std.sys import align_of, size_of


def forget_deinit[T: AnyType](var value: T):
    """Takes ownership and skips running `__deinit__` deinitializers.

    This skips the destructor for the root `value` and all of its fields,
    recursively. Take care to use `^` when passing an `ImplicitlyCopyable`
    value, to avoid forgetting a copy instead of the original.

    Parameters:
        T: The type of the value to discard without running a deinitializer.

    Args:
        value: The value to discard without running a deinitializer.
    """
    __mlir_op.`lit.ownership.mark_destroyed`(__get_mvalue_as_litref(value))


# ===-----------------------------------------------------------------------===#
# memset
# ===-----------------------------------------------------------------------===#


@inline(.nodebug)
def _memset_impl(ptr: MutPointer[Byte, ...], value: Byte, count: Int):
    for offset in range(count):
        ptr.unsafe_offset(offset)[] = value


@inline(.always)
def unsafe_memset(ptr: MutPointer[...], value: Byte, count: Int):
    """Fills memory with the given value.

    Args:
        ptr: Pointer to the beginning of the memory block to fill.
        value: The value to fill with.
        count: Number of elements to fill (in elements, not bytes).
    """
    _memset_impl(ptr.unsafe_bitcast[Byte](), value, count * size_of[ptr.T]())


# ===-----------------------------------------------------------------------===#
# memset_zero
# ===-----------------------------------------------------------------------===#


@inline(.always)
def unsafe_memset_zero(ptr: MutPointer[...], count: Int):
    """Fills memory with zeros.

    Args:
        ptr: Pointer to the beginning of the memory block to fill.
        count: Number of elements to fill (in elements, not bytes).
    """
    unsafe_memset(ptr, 0, count)


# ===-----------------------------------------------------------------------===#
# malloc
# ===-----------------------------------------------------------------------===#


@inline(.always)
def _malloc[
    type: AnyType,
    /,
](size: Int, /, *, alignment: Int = align_of[type]()) -> Pointer[
    type, MutUntrackedOrigin
]:
    return external_call["mjrt_alloc", Pointer[type, MutUntrackedOrigin]](
        size, alignment
    )


# ===-----------------------------------------------------------------------===#
# aligned_free
# ===-----------------------------------------------------------------------===#


@inline(.always)
def _free(ptr: MutPointer[...]):
    external_call["mjrt_free", NoneType](ptr)


# ===-----------------------------------------------------------------------===#
# Uninitialized Memory Ops
# ===-----------------------------------------------------------------------===#


@inline(.always)
def unsafe_uninit_move_n[
    T: Movable,
    //,
    *,
    overlapping: Bool,
](*, dest: MutPointer[T, _], src: MutPointer[T, _], count: Int,):
    """Moves `count` values from `src` into the uninitialized memory at
    `dest`, leaving `src` uninitialized.

    Parameters:
        T: The element type.
        overlapping: Whether the two ranges may overlap.

    Args:
        dest: The uninitialized destination.
        src: The initialized source.
        count: The number of elements.
    """
    # Upstream's trivially-movable branch is `unsafe_memmove` or
    # `unsafe_memcpy`, which wait on `llvm.memcpy` over a pointer operand
    # (R2035); every element type moves one value at a time here.
    if overlapping and Int(dest) > Int(src):
        for i in reversed(range(count)):
            dest.unsafe_offset(i).unsafe_write_move_from(src.unsafe_offset(i))
    else:
        for i in range(count):
            dest.unsafe_offset(i).unsafe_write_move_from(src.unsafe_offset(i))


@inline(.always)
def unsafe_uninit_copy_n[
    T: Copyable,
    //,
    *,
    overlapping: Bool,
](*, dest: MutPointer[T, _], src: ImmPointer[T, _], count: Int,):
    """Copies `count` values from `src` into the uninitialized memory at
    `dest`.

    Parameters:
        T: The element type.
        overlapping: Whether the two ranges may overlap.

    Args:
        dest: The uninitialized destination.
        src: The initialized source.
        count: The number of elements.
    """
    # Upstream's trivially-copyable branch is `unsafe_memmove` or
    # `unsafe_memcpy` (R2035), as in `unsafe_uninit_move_n`.
    if overlapping and Int(dest) > Int(src):
        for i in reversed(range(count)):
            dest.unsafe_offset(i).unsafe_write(copy=src.unsafe_offset(i)[])
    else:
        for i in range(count):
            dest.unsafe_offset(i).unsafe_write(copy=src.unsafe_offset(i)[])


@inline(.always)
def unsafe_destroy_n[T: Deinitable](pointer: MutPointer[T, _], count: Int):
    """Runs the destructor of `count` values at `pointer`, leaving the
    memory uninitialized.

    Parameters:
        T: The element type.

    Args:
        pointer: The initialized values.
        count: The number of elements.
    """
    comptime if IsTriviallyDeinitable[T]:
        # Trivial destructors don't need to be called!
        pass
    else:
        for i in range(count):
            pointer.unsafe_offset(i).unsafe_deinit_pointee()
