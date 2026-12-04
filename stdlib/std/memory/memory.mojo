# Upstream's `std/memory/memory.mojo`, as far as the bundle carries it:
# `forget_deinit`, which ends an owned value without running its
# deinitializer (or its fields'), the raw fills `unsafe_memset` and
# `unsafe_memset_zero`, and the heap primitives `_malloc` and
# `_free`. Upstream's `_memset_impl` stores `simd_width_of[Byte]()` lanes
# at a time through `vectorize` and `unsafe_store`, which the bundle does
# not carry; here it stores one byte at a time, and the `count=` overload
# over a `Scalar` pointer is omitted. Upstream's `_malloc` returns `Optional[Pointer]` over
# `pop.aligned_alloc`, and `_free` calls `pop.aligned_free`; here both are
# `external_call`s of the runtime's `mjrt_alloc` and `mjrt_free`, and
# `_malloc` returns the pointer itself, since `mjrt_alloc` never returns
# null and the bundle's `Optional` allocates through `_malloc`. The
# `Optional` overload of `_free` and the GPU branches are omitted.

from std.ffi import external_call
from std.memory.pointer import MutPointer
from std.range import range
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
