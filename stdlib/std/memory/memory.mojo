# Upstream's `std/memory/memory.mojo`, as far as the bundle carries it:
# `forget_deinit`, which ends an owned value without running its
# deinitializer (or its fields'), and the heap primitives `_malloc` and
# `_free`. Upstream's `_malloc` returns `Optional[Pointer]` over
# `pop.aligned_alloc`, and `_free` calls `pop.aligned_free`; here both are
# `external_call`s of the runtime's `mjrt_alloc` and `mjrt_free`, and
# `_malloc` returns the pointer itself, since `mjrt_alloc` never returns
# null and the bundle's `Optional` allocates through `_malloc`. The
# `Optional` overload of `_free` and the GPU branches are omitted.

from std.ffi import external_call
from std.memory.pointer import MutPointer
from std.sys import align_of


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
