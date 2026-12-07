# std.memory.maybe_uninit — inline possibly-uninitialized storage.

# Inline possibly-uninitialized storage for one T, upstream's body: an
# `!pop.array<1, T>` field that the empty initializer marks initialized
# without writing, and every method runs through `unsafe_ptr()`, the field's
# address bitcast to `Pointer[T]`. Every method is unsafe: the caller tracks
# whether the memory is initialized. An MLIR array is bit-copied and never
# destroys its element, so moving, copying, or destroying a MaybeUninit only
# touches its raw bits; each conformance holds only for a trivially
# movable/copyable/deinitable payload (a non-trivially-deinitable payload
# makes the wrapper linear: unsafe_deinit() or unsafe_forget() it). The VM
# traps where upstream leaves undefined behavior (reading uninitialized
# storage).

from std.memory import unsafe_memset_zero
from std.traits import (
    IsTriviallyCopyable,
    IsTriviallyDeinitable,
    IsTriviallyMovable,
)


struct MaybeUninit[T: AnyType](
    Defaultable,
    Deinitable where (
        IsTriviallyDeinitable[T],
        "T must be trivially deinitable, since MaybeUninit never runs T's __deinit__",
    ),
    ImplicitlyCopyable where (
        IsTriviallyCopyable[T] and IsTriviallyMovable[T],
        "T must be trivially copyable and movable, since copying MaybeUninit only copies the underlying bits",
    ),
    Movable where (
        IsTriviallyMovable[T],
        "T must be trivially movable, since moving MaybeUninit only moves the underlying bits",
    ),
    RegisterPassable where (
        conforms_to(T, RegisterPassable) and IsTriviallyMovable[T]
    ),
):
    comptime __unsafe_is_trivially_deinitable = True
    comptime __unsafe_is_trivially_movable = IsTriviallyMovable[Self.T]
    comptime __unsafe_is_trivially_copyable = IsTriviallyCopyable[Self.T]

    comptime _mlir_type = __mlir_type[`!pop.array<1, `, Self.T, `>`]

    var _array: Self._mlir_type

    @inline(.always)
    def __init__(out self):
        __mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(self))

    @inline(.always)
    def __init__(
        out self, var value: Self.T, /
    ) where conforms_to(Self.T, Movable):
        self = Self()
        self.unsafe_write(value^)

    @staticmethod
    @inline(.always)
    def zeroed(out result: Self):
        result = Self()
        unsafe_memset_zero(Pointer(to=result), 1)

    # Safe counterpart of unsafe_write for trivially-deinitable payloads:
    # a trivial deinitializer is a no-op, so overwriting a live value cannot
    # leak a resource.
    @inline(.always)
    def write(
        mut self,
        var value: Self.T,
        /,
    ) where conforms_to(Self.T, Movable) and IsTriviallyDeinitable[Self.T]:
        self.unsafe_ptr().unsafe_write(value^)

    @inline(.always)
    def unsafe_write(
        mut self, var value: Self.T, /
    ) where conforms_to(Self.T, Movable):
        self.unsafe_ptr().unsafe_write(value^)

    @inline(.always)
    def unsafe_write(mut self, *, var init_with: Some[def() -> Self.T]):
        self.unsafe_ptr().unsafe_write(init_with=init_with)

    @inline(.always)
    def unsafe_assume_init(
        deinit self,
    ) -> Self.T where conforms_to(Self.T, Movable):
        return self.unsafe_ptr().unsafe_take_pointee()

    @inline(.always)
    def unsafe_assume_init(ref self) -> ref[self] Self.T:
        return self.unsafe_ptr()[]

    @inline(.always)
    def unsafe_deinit(deinit self) where conforms_to(Self.T, Deinitable):
        self.unsafe_ptr().unsafe_deinit_pointee()

    @inline(.always)
    def unsafe_forget(deinit self):
        pass

    @inline(.always)
    def unsafe_ptr(
        ref self,
    ) -> Pointer[Self.T, origin_of(self)]:
        return (
            Pointer(to=self._array)
            .unsafe_origin_cast[origin_of(self)]()
            .unsafe_bitcast[Self.T]()
        )
