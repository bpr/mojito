# Upstream's `std/collections/array.mojo`: a fixed-size `Array` whose
# elements live inline in `_array: !pop.array<length, T>`. `unsafe_ptr`
# views that storage as a `Pointer` to its first element and element reads
# go through `pop.array.gep`, both under the array's own origin. The owned
# iterator `_ArrayIterOwned` holds the array and the index of the next
# element it moves out.

from std.builtin.int import Indexer, index
from std.hash import Hasher
from std.memory.memory import (
    forget_deinit,
    unsafe_destroy_n,
    unsafe_uninit_copy_n,
    unsafe_uninit_move_n,
)
from std.range import range
from std.iter import Iterable, IterableOwned, Iterator, StopIteration
from std.collections.optional import Optional
from std.reflection.type_info import _unqualified_type_name
from std.span import Span
from std.sys import size_of
from std.traits import IsTriviallyCopyable, IsTriviallyDeinitable, IsTriviallyMovable
from std.string import check_bounds
from std.builtin.len import len
from std.format.repr import repr

@fieldwise_init
struct _ArrayIter[
    mut: Bool, //,
    T: AnyType,
    length: Int,
    origin: Origin[mut=mut],
](Copyable, Iterator where conforms_to(T, Copyable)):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self

    var src: Pointer[Array[Self.T, Self.length], Self.origin]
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
        Self.origin
    ] Self.T where conforms_to(Self.T, Copyable):
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]

struct _ArrayIterOwned[T: Movable & Deinitable, length: Int](
    IterableOwned, Iterator, Movable
):
    comptime Element = Self.T
    comptime IteratorOwnedType = Self

    var _array: Array[Self.T, Self.length]
    var _index: Int

    def __init__(out self, var array: Array[Self.T, Self.length]):
        self._array = array^
        self._index = 0

    # After partial iteration some slots are uninitialized, so only the
    # unconsumed elements move.
    def __init__(out self, *, deinit move: Self):
        self._index = move._index
        self._array = Array[Self.T, Self.length](uninitialized=True)
        unsafe_uninit_move_n[overlapping=False](
            dest=self._array.unsafe_ptr().unsafe_offset(move._index),
            src=move._array.unsafe_ptr().unsafe_offset(move._index),
            count=Self.length - move._index,
        )

    @inline(.always)
    def __deinit__(deinit self):
        var idx = self._index
        var array = self._array^
        unsafe_destroy_n(
            array.unsafe_ptr().unsafe_offset(idx), Self.length - idx
        )
        # The consumed elements are already gone, so `Array.__deinit__`
        # must not run.
        forget_deinit(array^)

    @inline(.always)
    def __iter__(var self) -> Self.IteratorOwnedType:
        return self^

    def __next__(mut self) raises StopIteration -> Self.Element:
        if self._index >= Self.length:
            raise StopIteration()
        self._index += 1
        return (
            self._array.unsafe_ptr()
            .unsafe_offset(self._index - 1)
            .unsafe_take_pointee()
        )

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var remaining = Self.length - self._index
        return (remaining, {remaining})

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

    comptime __unsafe_is_trivially_deinitable: Bool = IsTriviallyDeinitable[Self.T]
    comptime __unsafe_is_trivially_copyable: Bool = IsTriviallyCopyable[Self.T]
    comptime __unsafe_is_trivially_movable: Bool = IsTriviallyMovable[Self.T]

    comptime type = __mlir_type[
        `!pop.array<`, Self.length.__mlir_index__(), `, `, Self.T, `>`
    ]
    var _array: Self.type

    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _ArrayIter[Self.T, Self.length, iterable_origin]
    comptime IteratorOwnedType: Iterator where conforms_to(
        Self.T, Movable & Deinitable
    ) = _ArrayIterOwned[Self.T, Self.length]

    @inline(.always)
    def __init__(out self, *, uninitialized: Bool):
        __mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(self))

    @inline(.always)
    def __init__(out self) where conforms_to(Self.T, Defaultable):
        self = Self(uninitialized=True)
        var ptr = self.unsafe_ptr()
        for i in range(Self.length):
            ptr.unsafe_offset(i).unsafe_write(
                init_with=lambda () -> Self.T: Self.T()
            )

    @inline(.always)
    def __init__(out self, *, fill: Self.T) where conforms_to(Self.T, Copyable):
        self = Self(fill_with=lambda (_i: Int) -> Self.T: fill.copy())

    @inline(.always)
    def __init__(out self, *, fill_with_unrolled: Some[def[Int]() -> Self.T]):
        """Constructs an array by calling `fill_with_unrolled[i]()` for each
        index `i`.

        Args:
            fill_with_unrolled: A function parameterized on each index in
                `[0, length)`, whose result is written to that position.
        """
        self = {uninitialized = True}
        var ptr = self.unsafe_ptr()

        comptime for i in range(Self.length):
            ptr.unsafe_offset(i).unsafe_write(
                init_with=lambda () {ref} -> Self.T: fill_with_unrolled[i]()
            )

    # Upstream's body unrolls batches of stores, which the bundle does not
    # carry; this writes one element per iteration.
    @inline(.always)
    def __init__(out self, *, fill_with: Some[def(Int) -> Self.T]):
        """Constructs an array by calling `fill_with(i)` for each index `i`.

        Args:
            fill_with: A function called with each index in `[0, length)`,
                whose result is written to that position.
        """
        self = {uninitialized = True}
        var ptr = self.unsafe_ptr()
        for i in range(Self.length):
            ptr.unsafe_offset(i).unsafe_write(
                init_with=lambda () {ref} -> Self.T: fill_with(i)
            )

    def __init__[
        *, __literal_size__: Int
    ](
        out self: Array[Self.T, __literal_size__],
        var *elems: Self.T,
        __list_literal__: NoneType,
    ) where conforms_to(Self.T, Movable):
        self = {uninitialized = True}
        var ptr = self.unsafe_ptr()

        # Move each element into the array storage.
        comptime for i in range(__literal_size__):
            # Safety: We own the elements in the variadic list.
            ptr.unsafe_offset(i).unsafe_write_move_from(
                Pointer(to=elems[i]).unsafe_bitcast[Self.T]()
            )

        # Do not destroy the elements when their backing storage goes away.
        elems^._annihilate()

    @staticmethod
    def _byte_size_favors_field_copy() -> Bool:
        comptime TRIVIAL_FAST_PATH_MAX_BYTES = 1024
        return size_of[Self.T]() * Self.length <= TRIVIAL_FAST_PATH_MAX_BYTES

    def __init__(out self, *, copy: Self) where conforms_to(Self.T, Copyable):
        comptime if IsTriviallyCopyable[
            Self.T
        ] and Self._byte_size_favors_field_copy():
            self._array = copy._array
        else:
            self = Self(uninitialized=True)
            unsafe_uninit_copy_n[overlapping=False](
                dest=self.unsafe_ptr(), src=copy.unsafe_ptr(), count=Self.length
            )

    def copy(self) -> Self where conforms_to(Self.T, Copyable):
        return Array(copy: self)

    def __init__(
        out self, *, deinit move: Self
    ) where conforms_to(Self.T, Movable):
        comptime if IsTriviallyMovable[
            Self.T
        ] and Self._byte_size_favors_field_copy():
            self._array = move._array
        else:
            self = Self(uninitialized=True)
            unsafe_uninit_move_n[overlapping=False](
                dest=self.unsafe_ptr(),
                src=move.unsafe_ptr(),
                count=Self.length,
            )

    def __deinit__(deinit self) where conforms_to(Self.T, Deinitable):
        Span(self).unsafe_deinit_elements()

    # Consuming teardown for any element; see `List.deinit_with`.
    def deinit_with(deinit self, deinit_func: Some[def(var Self.T)], /):
        for idx in range(Self.length):
            # TODO(MOCO-4111): `deinit_func` cannot convert to
            # `Pointer.unsafe_deinit_pointee_with` since `Pointer` is
            # bound on `T: AnyType` but `Array` has `T: Movable`.
            deinit_func(
                __get_address_as_owned_value(
                    self.unsafe_ptr().unsafe_offset(idx)._get_kgen_pointer()
                )
            )

    @inline(.always)
    def __getitem__(ref self, idx: Int, /) -> ref[self] Self.T:
        check_bounds(idx, Self.length)
        return self._unchecked_get(idx)

    @inline(.always)
    def __getitem__(ref self, idx: Some[Indexer]) -> ref[self] Self.T:
        check_bounds(index(idx), Self.length)
        return self._unchecked_get(idx)

    @inline(.always)
    def _unchecked_get(ref self, idx: Some[Indexer]) -> ref[self] Self.T:
        var ptr = __mlir_op.`pop.array.gep`(
            Pointer(to=self._array)._get_kgen_pointer(),
            index(idx)._mlir_value,
        )
        return Pointer[_, origin_of(self)](_mlir_value=ptr)[]

    @inline(.always)
    def __len__(self) -> Int:
        return Self.length

    def __eq__(self, other: Self) -> Bool where conforms_to(Self.T, Equatable):
        for i in range(Self.length):
            if self.unsafe_get(i) != other.unsafe_get(i):
                return False
        return True

    def __ne__(self, other: Self) -> Bool where conforms_to(Self.T, Equatable):
        for i in range(Self.length):
            if self.unsafe_get(i) != other.unsafe_get(i):
                return True
        return False

    # Lexicographic ordering: elements compare pairwise and the first
    # differing pair decides the result.
    @inline(.always)
    def _compare(
        self, other: Self
    ) -> Int where conforms_to(Self.T, Comparable):
        for i in range(Self.length):
            if self.unsafe_get(i) < other.unsafe_get(i):
                return -1
            if other.unsafe_get(i) < self.unsafe_get(i):
                return 1
        return 0

    @inline(.always)
    def __lt__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return self._compare(other) < 0

    @inline(.always)
    def __le__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return self._compare(other) <= 0

    @inline(.always)
    def __gt__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return self._compare(other) > 0

    @inline(.always)
    def __ge__(self, other: Self) -> Bool where conforms_to(Self.T, Comparable):
        return self._compare(other) >= 0

    # Each element feeds the caller's hasher through its own `__hash__`, no
    # length prefix, read where it lies, as upstream's body does.
    def __hash__[H: Hasher](self, mut hasher: H) where conforms_to(Self.T, Hashable):
        for i in range(Self.length):
            self.unsafe_get(i).__hash__(hasher)

    @inline(.always)
    def unsafe_get(ref self, idx: Some[Indexer]) -> ref[self] Self.T:
        return self._unchecked_get(idx)

    @inline(.always)
    def unsafe_ptr[
        origin: Origin, address_space: AddressSpace, //
    ](ref[origin, address_space] self) -> Pointer[
        Self.T, origin, address_space=address_space
    ]:
        return (
            Pointer(to=self._array)
            .unsafe_bitcast[Self.T]()
            .unsafe_origin_cast[origin]()
        )

    @inline(.always)
    def __contains__(self, value: Self.T) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        for i in range(Self.length):
            if self[i] == value:
                return True
        return False

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.T, Copyable
    ):
        return _ArrayIter(Pointer(to=self), 0)

    def __iter__(var self) -> Self.IteratorOwnedType where conforms_to(
        Self.T, Movable & Deinitable
    ):
        return Self.IteratorOwnedType(self^)

    def write_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Writable
    ):
        writer.write("[")
        for i in range(Self.length):
            if i > 0:
                writer.write(", ")
            writer.write(self.unsafe_get(i))
        writer.write("]")

    # Upstream's text: `Array[SIMD[DType.int, 1], 2]([Int(1), Int(2)])`.
    def write_repr_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Writable
    ):
        writer.write("Array[", _unqualified_type_name[Self.T](), ", ", Self.length, "]([")
        for i in range(Self.length):
            if i > 0:
                writer.write(", ")
            writer.write(repr(self.unsafe_get(i)))
        writer.write("])")
