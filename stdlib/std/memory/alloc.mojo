# std.memory.alloc — the current layout-based allocation model.
#
# `alloc(Layout[T](count=n))` returns an `Allocation[T]` that owns its heap
# storage through a `ThinAllocation[T]` and retains the `Layout[T]` used to
# allocate it; `dealloc(allocation^)` releases it. Both owners are linear
# (`not Deinitable`): implicit drop is a checker error, so every
# allocation is explicitly deallocated or explicitly leaked. `unsafe_alloc`
# is the layout-less raw-pointer allocation, released with
# `Pointer.unsafe_free()`, never `dealloc()`. Upstream's `unsafe_alloc`
# aborts on a null result; `_malloc` here never returns one.
#
# `Allocation.unsafe_ptr` and `ThinAllocation.unsafe_ptr` carry the owner's
# `["element"]` interior origin, as upstream's do. Upstream's reach it through
# `_get_ref_with_unsafe_interior_origin`; here they rebuild the pointer from
# the owning pointer's `_mlir_value`.
#
# Both allocate through `std.memory.memory._malloc`, as upstream's do. A
# `Layout`'s alignment 0 means the element's natural alignment; the
# runtime validates an explicit alignment when the storage is reserved.

from std.memory.memory import _free, _malloc
from std.sys import align_of, size_of

struct Layout[T: AnyType](ImplicitlyCopyable, Movable):
    var _count: Int
    var _alignment: Int

    @inline(.always)
    def __init__(out self, *, count: Int):
        self._count = count
        self._alignment = 0

    @inline(.always)
    def __init__(out self, *, count: Int, alignment: Int):
        self._count = count
        self._alignment = alignment

    @inline(.always)
    def count(self) -> Int:
        return self._count


@explicit_destroy("a ThinAllocation owns heap storage; free it through dealloc/unsafe_free or leak it explicitly")
struct ThinAllocation[T: AnyType](Movable, not Deinitable):
    comptime _InteriorOrigin[origin: Origin] = origin._get_owned_interior[
        "element"
    ]

    var _ptr: Pointer[Self.T, MutUntrackedOrigin]

    def __init__(out self, *, unsafe_owned_ptr: Pointer[Self.T, MutUntrackedOrigin]):
        self._ptr = unsafe_owned_ptr

    def unsafe_ptr[
        origin: Origin, //
    ](ref[origin] self) -> Pointer[Self.T, Self._InteriorOrigin[origin]]:
        return Pointer[Self.T, Self._InteriorOrigin[origin]](_mlir_value=self._ptr._mlir_value)

    def unsafe_leak(deinit self) -> Pointer[Self.T, MutUntrackedOrigin]:
        return self._ptr

    def unsafe_with_layout(var self, layout: Layout[Self.T]) -> Allocation[Self.T]:
        return Allocation[Self.T](_alloc=self^, _layout=layout)


@explicit_destroy("an Allocation owns heap storage; release it with dealloc(allocation^) or leak it explicitly")
struct Allocation[T: AnyType](Movable, Sized, not Deinitable):
    comptime _InteriorOrigin[origin: Origin] = origin._get_owned_interior[
        "element"
    ]

    var _alloc: ThinAllocation[Self.T]
    var _layout: Layout[Self.T]

    def __init__(out self, *, var _alloc: ThinAllocation[Self.T], _layout: Layout[Self.T]):
        self._alloc = _alloc^
        self._layout = _layout

    # The tracked accessor: the interior-generation origin keeps the owning
    # Allocation alive while the pointer is used and stales the pointer when
    # the Allocation is consumed (dealloc/into_thin/unsafe_leak), so
    # use-after-free rejects statically.
    def unsafe_ptr(
        ref self,
    ) -> Pointer[Self.T, Self._InteriorOrigin[origin_of(self)]]:
        return Pointer[Self.T, Self._InteriorOrigin[origin_of(self)]](
            _mlir_value=self._alloc._ptr._mlir_value
        )

    def layout(self) -> Layout[Self.T]:
        return self._layout

    # The element count the storage was allocated for.
    def __len__(self) -> Int:
        return self._layout._count

    def into_thin(deinit self) -> ThinAllocation[Self.T]:
        return self._alloc^

    def unsafe_leak(deinit self) -> Pointer[Self.T, MutUntrackedOrigin]:
        return self._alloc^.unsafe_leak()


def alloc[T: AnyType](layout: Layout[T], /) -> Allocation[T]:
    var alignment = layout._alignment
    if alignment == 0:
        alignment = align_of[T]()
    var thin = ThinAllocation[T](
        unsafe_owned_ptr=unsafe_alloc[T](layout._count, alignment=alignment)
    )
    return thin^.unsafe_with_layout(layout)


def dealloc[T: AnyType](var allocation: Allocation[T], /):
    _free(allocation^.unsafe_leak())


@inline(.always)
def unsafe_alloc[
    T: AnyType, /
](count: Int, *, alignment: Int = align_of[T]()) -> Pointer[
    T, MutUntrackedOrigin
]:
    comptime size_of_t = size_of[T]()
    return _malloc[T](size_of_t * count, alignment=alignment)
