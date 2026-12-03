# std.memory.alloc — the current layout-based allocation model.
#
# `alloc(Layout[T](count=n))` returns an `Allocation[T]` that owns its heap
# storage through a `ThinAllocation[T]` and retains the `Layout[T]` used to
# allocate it; `dealloc(allocation^)` releases it. Both owners are linear
# (`not Deinitable`): implicit drop is a checker error, so every
# allocation is explicitly deallocated or explicitly leaked. `unsafe_alloc`
# is the raw-pointer migration spelling of the deprecated layout-less
# `alloc[T](count)`.
#
# The heap primitive is the compiler's static allocation surface, reachable
# only from bundled standard-library sources; user code allocates through
# this module. Alignment 0 means the element's natural alignment; the VM
# validates an explicit alignment when the storage is reserved.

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
    var _ptr: Pointer[Self.T, MutUntrackedOrigin]

    def __init__(out self, *, unsafe_owned_ptr: Pointer[Self.T, MutUntrackedOrigin]):
        self._ptr = unsafe_owned_ptr

    def unsafe_ptr(self) -> Pointer[Self.T, MutUntrackedOrigin]:
        return self._ptr

    def unsafe_leak(deinit self) -> Pointer[Self.T, MutUntrackedOrigin]:
        return self._ptr

    def unsafe_with_layout(var self, layout: Layout[Self.T]) -> Allocation[Self.T]:
        return Allocation[Self.T](_alloc=self^, _layout=layout)


@explicit_destroy("an Allocation owns heap storage; release it with dealloc(allocation^) or leak it explicitly")
struct Allocation[T: AnyType](Movable, Sized, not Deinitable):
    var _alloc: ThinAllocation[Self.T]
    var _layout: Layout[Self.T]

    def __init__(out self, *, var _alloc: ThinAllocation[Self.T], _layout: Layout[Self.T]):
        self._alloc = _alloc^
        self._layout = _layout

    # The tracked accessor: the interior-generation origin keeps the owning
    # Allocation alive while the pointer is used and stales the pointer when
    # the Allocation is consumed (dealloc/into_thin/unsafe_leak), so
    # use-after-free rejects statically. `ThinAllocation.unsafe_ptr` remains
    # the raw untracked escape hatch.
    def unsafe_ptr(ref self) -> Pointer[
        Self.T, origin_of(self)._get_owned_interior["element"]
    ]:
        return Pointer[Self.T, origin_of(self)._get_owned_interior["element"]](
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
    var thin = ThinAllocation[T](unsafe_owned_ptr=_RawAlloc[T](layout._count, layout._alignment).ptr)
    return thin^.unsafe_with_layout(layout)


def dealloc[T: AnyType](var allocation: Allocation[T], /):
    var ptr = allocation^.unsafe_leak()
    ptr.unsafe_free()


@inline(.always)
def unsafe_alloc[T: AnyType](count: Int, *, alignment: Int = 0) -> Pointer[T, MutUntrackedOrigin]:
    return _RawAlloc[T](count, alignment).ptr


# The single crossing to the compiler's heap primitive, the compiler-private
# static `Pointer[T, MutUntrackedOrigin].alloc[_aligned]`. A constructor
# rather than a free helper because an expression-position `Pointer[...]`
# with a bare generic parameter parses as runtime indexing; `Self.T` in a
# struct body does not.
struct _RawAlloc[T: AnyType](Movable):
    var ptr: Pointer[Self.T, MutUntrackedOrigin]

    def __init__(out self, count: Int, alignment: Int):
        if alignment == 0:
            self.ptr = Pointer[Self.T, MutUntrackedOrigin].alloc(count)
        else:
            self.ptr = Pointer[Self.T, MutUntrackedOrigin].alloc_aligned(count, alignment)
