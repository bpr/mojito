# A self-hosted fixed-size Array.  Every slot in `[0, length)` is initialized
# for the whole life of the value; the private `_size` field only diverges from
# `Self.length` when owned iteration moves the storage out, so `__deinit__`
# loops to `_size`, not the comptime length.  `Pointer`'s declared
# `unsafe_write`s and `unsafe_deinit_pointee()` are the public raw-pointer
# vocabulary over storage this Array owns.

from std.memory.alloc import unsafe_alloc

from std.builtin.int import Indexer, index
from std.hash import Hasher
from std.range import range
from std.iter import Iterable, IterableOwned, Iterator, StopIteration
from std.collections.optional import Optional
from std.reflection.type_info import _unqualified_type_name
from std.traits import IsTriviallyDeinitable
from std.string import check_bounds
from std.builtin.len import len
from std.format.repr import repr

@fieldwise_init
struct _ArrayIter[
    iterable_mut: Bool, //,
    T: AnyType,
    length: Int,
    iterable_origin: Origin[mut=iterable_mut],
](Copyable, Iterator where conforms_to(T, Copyable)):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self

    var src: Pointer[Array[Self.T, Self.length], Self.iterable_origin]
    var index: Int

    def __len__(self) -> Int:
        return len(self.src[]) - self.index

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var n = self.__len__()
        return (n, {n})

    # The iterator iterates itself (upstream's `IteratorType = Self`): a
    # stored iterator drives a loop directly.
    @inline(.always)
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    def __next__(mut self) raises StopIteration -> ref[
        Self.iterable_origin._get_owned_interior["element"]
    ] Self.T where conforms_to(Self.T, Copyable):
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]

struct _ArrayOwnedIter[T: AnyType](
    Deinitable where conforms_to(T, Deinitable),
    Iterator where conforms_to(T, Movable),
    Movable,
):
    comptime Element = Self.T

    var data: Pointer[Self.T, MutUntrackedOrigin]
    var size: Int
    var index: Int

    def __init__(out self, data: Pointer[Self.T, MutUntrackedOrigin], size: Int):
        self.data = data
        self.size = size
        self.index = 0

    def __len__(self) -> Int:
        return self.size - self.index

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var n = self.__len__()
        return (n, {n})

    def __next__(mut self) raises StopIteration -> Self.T where conforms_to(
        Self.T, Movable
    ):
        if self.index >= self.size:
            raise StopIteration()
        var result = self.data.unsafe_offset(self.index).unsafe_take_pointee()
        self.index += 1
        return result^

    def __deinit__(deinit self) where conforms_to(Self.T, Deinitable):
        # As upstream's `unsafe_destroy_n`, a trivial element needs no
        # destructor call.
        comptime if not IsTriviallyDeinitable[Self.T]:
            var i = self.index
            while i < self.size:
                self.data.unsafe_offset(i).unsafe_deinit_pointee()
                i += 1
        self.data.unsafe_free()

@explicit_destroy(
    "Use `deinit_with()` to explicitly destroy an `Array` of"
    " non-`Deinitable` elements"
)
struct Array[T: AnyType, length: Int](
    Comparable where conforms_to(T, Comparable),
    Copyable where conforms_to(T, Copyable),
    Defaultable where conforms_to(T, Defaultable),
    Deinitable where conforms_to(T, Deinitable),
    Equatable where conforms_to(T, Equatable),
    Hashable where conforms_to(T, Hashable),
    Iterable where conforms_to(T, Copyable),
    IterableOwned where conforms_to(T, Movable) and conforms_to(T, Deinitable),
    Movable where conforms_to(T, Movable),
    Sized,
    Writable where conforms_to(T, Writable),
):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _ArrayIter[Self.T, Self.length, iterable_origin]
    comptime IteratorOwnedType = _ArrayOwnedIter[Self.T]

    var data: Pointer[Self.T, MutUntrackedOrigin]
    var _size: Int

    def __init__[
        *, __literal_size__: Int
    ](
        out self: Array[Self.T, __literal_size__],
        var *elems: Self.T,
        __list_literal__: NoneType,
    ) where conforms_to(Self.T, Movable):
        self._size = __literal_size__
        self.data = unsafe_alloc[Self.T](__literal_size__)
        var ptr = self.unsafe_ptr()

        # Move each element into the array storage.
        comptime for i in range(__literal_size__):
            # Safety: We own the elements in the variadic list.
            ptr.unsafe_offset(i).unsafe_write_move_from(
                Pointer(to=elems[i]).unsafe_bitcast[Self.T]()
            )

        # Do not destroy the elements when their backing storage goes away.
        elems^._annihilate()

    # Upstream marks its inline storage initialized; this one leaves its
    # allocation unwritten.
    @inline(.always)
    def __init__(out self, *, uninitialized: Bool):
        self._size = Self.length
        self.data = unsafe_alloc[Self.T](Self.length)

    @inline(.always)
    def __init__(out self) where conforms_to(Self.T, Defaultable):
        self._size = Self.length
        self.data = unsafe_alloc[Self.T](Self.length)
        var i = 0
        while i < Self.length:
            self.data.unsafe_offset(i).unsafe_write(
                init_with=lambda () -> Self.T: Self.T()
            )
            i += 1

    @inline(.always)
    def __init__(out self, *, fill: Self.T) where conforms_to(Self.T, Copyable):
        self._size = Self.length
        self.data = unsafe_alloc[Self.T](Self.length)
        var i = 0
        while i < Self.length:
            self.data.unsafe_offset(i).unsafe_write(copy=fill)
            i += 1

    def __init__(out self, *, copy: Self) where conforms_to(Self.T, Copyable):
        self._size = copy._size
        self.data = unsafe_alloc[Self.T](Self.length)
        var i = 0
        while i < copy._size:
            self.data.unsafe_offset(i).unsafe_write(copy=copy.data[i])
            i += 1

    def copy(self) -> Self where conforms_to(Self.T, Copyable):
        return Array(copy: self)

    def __init__(out self, *, deinit move: Self):
        self._size = move._size
        self.data = move.data^

    def __deinit__(deinit self) where conforms_to(Self.T, Deinitable):
        # As upstream's `unsafe_destroy_n`, a trivial element needs no
        # destructor call.
        comptime if not IsTriviallyDeinitable[Self.T]:
            var i = 0
            while i < self._size:
                self.data.unsafe_offset(i).unsafe_deinit_pointee()
                i += 1
        self.data.unsafe_free()

    # Consuming teardown for any element; see `List.deinit_with`.
    def deinit_with[F: def(var Self.T)](deinit self, deinit_func: F, /):
        var i = 0
        while i < self._size:
            # TODO(MOCO-4111): `deinit_func` cannot convert to
            # `Pointer.unsafe_deinit_pointee_with` since `Pointer` is
            # bound on `T: AnyType` but `Array` has `T: Movable`.
            deinit_func(
                __get_address_as_owned_value(
                    self.data.unsafe_offset(i)._get_kgen_pointer()
                )
            )
            i += 1
        self.data.unsafe_free()
        self._size = 0

    @inline(.always)
    def __len__(self) -> Int:
        return Self.length

    # Upstream's raw element pointer (as `List.unsafe_ptr`): the interior
    # of the array's own origin.
    @inline(.always)
    def unsafe_ptr(ref self) -> Pointer[
        Self.T, origin_of(self)._get_owned_interior["element"]
    ]:
        return Pointer[Self.T, origin_of(self)._get_owned_interior["element"]](
            _mlir_value=self.data._mlir_value
        )

    @inline(.always)
    def __getitem__(
        ref self, index: Int
    ) -> ref[origin_of(self)._get_owned_interior["element"]] Self.T:
        check_bounds(index, Self.length)
        return self.data[index]

    @inline(.always)
    def __getitem__(
        ref self, idx: Some[Indexer]
    ) -> ref[origin_of(self)._get_owned_interior["element"]] Self.T:
        var i = index(idx)
        check_bounds(i, Self.length)
        return self.data[i]

    @inline(.always)
    def unsafe_get(
        ref self, idx: Int
    ) -> ref[origin_of(self)._get_owned_interior["element"]] Self.T:
        return self.data[idx]

    def __eq__(self, other: Self) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        var i = 0
        while i < Self.length:
            if self.data[i] != other.data[i]:
                return False
            i += 1
        return True

    def __ne__(self, other: Self) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        return not self == other

    # Each element feeds the caller's hasher through its own `__hash__`, no
    # length prefix, read where it lies, as upstream's body does.
    def __hash__[H: Hasher](self, mut hasher: H) where conforms_to(Self.T, Hashable):
        for i in range(Self.length):
            self.unsafe_get(i).__hash__(hasher)

    # Lexicographic ordering (upstream 2026-08): elements compare pairwise
    # and the first differing pair decides the result.
    @inline(.always)
    def __lt__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        var i = 0
        while i < Self.length:
            if self.data[i] < other.data[i]:
                return True
            if other.data[i] < self.data[i]:
                return False
            i += 1
        return False

    @inline(.always)
    def __le__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return not (other < self)

    @inline(.always)
    def __gt__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return other < self

    @inline(.always)
    def __ge__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return not (self < other)

    @inline(.always)
    def __contains__(self, value: Self.T) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        var i = 0
        while i < Self.length:
            if self.data[i] == value:
                return True
            i += 1
        return False

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.T, Copyable
    ):
        return _ArrayIter(Pointer(to=self), 0)

    def __iter__(var self) -> _ArrayOwnedIter[Self.T] where conforms_to(
        Self.T, Movable
    ) and conforms_to(Self.T, Deinitable):
        var result = _ArrayOwnedIter[Self.T](self.data, self._size)
        self.data = unsafe_alloc[Self.T](0)
        self._size = 0
        return result^

    def write_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Writable
    ):
        writer.write("[")
        var i = 0
        while i < Self.length:
            if i > 0:
                writer.write(", ")
            writer.write(self.data[i])
            i += 1
        writer.write("]")

    # Upstream's text: `Array[SIMD[DType.int, 1], 2]([Int(1), Int(2)])`.
    def write_repr_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Writable
    ):
        writer.write("Array[", _unqualified_type_name[Self.T](), ", ", Self.length, "]([")
        var i = 0
        while i < Self.length:
            if i > 0:
                writer.write(", ")
            writer.write(repr(self.data[i]))
            i += 1
        writer.write("])")
