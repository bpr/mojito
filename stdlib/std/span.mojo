# A borrowed contiguous view over a List's or an Array's element storage:
# current Mojo's `Span`. The view holds a multi-element origin-bearing
# pointer plus a length. Constructing it from a List or an Array lends the
# source's place to the view (a shared loan solved through the
# `ref [origin]` binding), so the source
# stays alive while any copy of the view does and structural mutation of
# the source conflicts. Element access and the strict contiguous sub-slice
# use current Mojo's strict bounds: violations abort.

from std.builtin.rebind import rebind
from std.collections.array import Array
from std.collections.list import List

from std.builtin.builtin_slice import ContiguousSlice
from std.builtin.int import Indexer, index
from std.iter import Iterable, Iterator, StopIteration
from std.collections.optional import Optional
from std.string import String, StringSpan
from std.builtin.len import len
from std.os import abort
from std.range import range
from std.traits import IsTriviallyDeinitable

# The audited head's strict-slice abort messages with the index and valid
# range interpolated, mirroring `std.string.check_slice_bounds`. This module
# loads before `std.string` (which imports `Span`), so it can reference the
# `String` type but cannot call `std.string`'s defs; the helper is local.
struct _BoundsMessage(Movable, Writer):
    var text: String

    def __init__(out self):
        self.text = String("")

    def write_string(mut self, string: StringSpan):
        self.text.write_string(string)


# Upstream's element bounds check (`std.string.check_bounds`), local for
# the same load-order reason.
@inline(.always)
def _check_span_bounds(idx: Int, size: Int):
    if idx < 0 or idx >= size:
        _span_bounds_abort(idx, size)


# The failure path stays out of line so each inlined check is one compare
# and one call.
@inline(.never)
def _span_bounds_abort(idx: Int, size: Int):
    var message = _BoundsMessage()
    message.write(
        "index ", idx, " is out of bounds, valid range is 0 to ", size - 1
    )
    abort(message.text)


def _check_span_slice_bounds(start: Int, end: Int, length: Int):
    if start < 0 or start > length:
        var message = _BoundsMessage()
        message.write(
            "slice start index ", start, " is out of bounds, valid range is 0 to ", length
        )
        abort(message.text)
    if end < 0 or end > length:
        var message = _BoundsMessage()
        message.write(
            "slice end index ", end, " is out of bounds, valid range is 0 to ", length
        )
        abort(message.text)
    if start > end:
        var message = _BoundsMessage()
        message.write(
            "slice start index ", start, " is greater than slice end index ", end
        )
        abort(message.text)


comptime MutSpan[T: AnyType, origin: MutOrigin] = Span[T, origin]
"""A span providing mutable access to its elements.

Parameters:
    T: The type of the elements in the span.
    origin: The origin of the span.
"""


comptime ImmSpan[T: AnyType, origin: ImmOrigin] = Span[T, origin]
"""A span providing read-only access to its elements.

Parameters:
    T: The type of the elements in the span.
    origin: The origin of the span.
"""


struct Span[mut: Bool, //, T: AnyType, origin: Origin[mut=mut]](
    Boolable,
    Equatable where conforms_to(T, Equatable),
    ImplicitlyCopyable,
    Iterable where conforms_to(T, Copyable),
    Movable,
    Sized,
    TrivialRegisterPassable,
    Writable where conforms_to(T, Writable),
):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _SpanIter[Self.T, Self.origin]

    var _data: Pointer[Self.T, Self.origin]
    var _size: Int

    # Current Mojo's pointer-backed construction (`Span(unsafe_ptr=p,
    # length=n)`): the pointer carries the span's own origin. A tracked
    # pointer (`xs.unsafe_ptr()`) binds — and loans — that origin, an explicit
    # application (`Span[Int, origin_of(xs)](...)`) is checked against the
    # pointer's provenance, so a pointer at an owner's interior
    # (`xs["element"]`) does not bind the owner's origin, and an untracked or
    # unsafe-any pointer binds the slot untracked: the caller vouches that
    # `length` elements stay live behind it for the origin's lifetime.
    @always_inline("builtin")
    def __init__(out self, *, unsafe_ptr: Pointer[Self.T, Self.origin], length: Int) __accesses(
        none Self.origin
    ):
        self._data = unsafe_ptr
        self._size = length

    # The span carries the list's interior origin, so a mutation of the list
    # invalidates it. `list_origin` takes its mutability from the target span,
    # so a conversion to an immutable span infers it from a mutable list.
    @inline(.always)
    @stable(since="1.3")
    @implicit
    def __init__[
        list_origin: Origin[mut=Self.mut], //
    ](
        ref[list_origin] list: List[Self.T],
        /,
        out self: Span[Self.T, List[Self.T]._InteriorOrigin[list_origin]],
    ):
        self = {unsafe_ptr = list.unsafe_ptr(), length = len(list)}

    @inline(.always)
    @stable(since="1.3")
    @implicit
    def __init__(out self, ref [Self.origin] array: Array[Self.T, _], /):
        self._data = array.unsafe_ptr()
        self._size = array.length

    # Upstream's implicit immutable view of any span, spelled over its own
    # origin binder (upstream: `other: Span, out self: ImmSpan[other.T,
    # other.origin]`).
    @always_inline("builtin")
    @implicit
    def __init__[
        other_mut: Bool, //, other_origin: Origin[mut=other_mut]
    ](
        other: Span[Self.T, other_origin],
        out self: Span[Self.T, ImmOrigin(other_origin)],
    ):
        self = rebind[Span[Self.T, ImmOrigin(other_origin)]](other)

    @always_inline("builtin")
    @stable(since="1.3")
    def __len__(self) -> Int __accesses(none Self.origin):
        return self._size

    # Destroys every element in index order, leaving the memory
    # uninitialized.
    @inline(.always)
    @__allow_legacy_custom_self_type
    def unsafe_deinit_elements[U: Deinitable](self: MutSpan[U, _]):
        comptime if IsTriviallyDeinitable[Self.T]:
            pass
        else:
            for i in range(len(self)):
                self._data.unsafe_offset(i).unsafe_deinit_pointee()

    def __bool__(self) -> Bool __accesses(none Self.origin):
        return self._size > 0

    # The `Self` overloads are `Equatable`'s witnesses; the overloads over a
    # span of any origin compare spans whose origins differ.
    @__unsafe_nested_origins_read_only
    @inline(.always)
    def __eq__(self, rhs_same: Self) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        return self.__eq__(rhs=rhs_same)

    @__unsafe_nested_origins_read_only
    @inline(.always)
    def __ne__(self, rhs_same: Self) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        return self.__ne__(rhs=rhs_same)

    # Element-wise equality over spans of any origin, reading neither span's
    # nested origins.
    @__unsafe_nested_origins_read_only
    def __eq__(self, rhs: Span[Self.T, _]) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        if len(self) != len(rhs):
            return False
        var i = 0
        while i < self._size:
            if self._data[i] != rhs._data[i]:
                return False
            i += 1
        return True

    @__unsafe_nested_origins_read_only
    @inline(.always)
    def __ne__(self, rhs: Span[Self.T, _]) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        return not self == rhs

    def __contains__(self, value: Self.T) -> Bool where conforms_to(
        Self.T, Equatable
    ):
        var i = 0
        while i < self._size:
            if self._data[i] == value:
                return True
            i += 1
        return False

    @inline(.never)
    def write_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Writable
    ):
        writer.write("[")
        var i = 0
        while i < self._size:
            if i > 0:
                writer.write(", ")
            writer.write(self._data[i])
            i += 1
        writer.write("]")

    comptime _OriginCastType[target_origin: Origin[mut=Self.mut]] = Span[
        Self.T, target_origin
    ]

    # Changes the origin of a span, keeping its element type, mutability, and
    # length. Casting the origin is unsafe: the caller vouches that the
    # elements stay live for `target_origin`'s lifetime.
    @always_inline("builtin")
    def unsafe_origin_cast[
        target_origin: Origin[mut=Self.mut]
    ](self) -> Self._OriginCastType[target_origin] __accesses(none Self.origin):
        return {
            unsafe_ptr = self._data.unsafe_origin_cast[target_origin](),
            length = self._size,
        }

    # The span's data pointer, carrying the span's own origin (a libc
    # buffer argument).
    @always_inline("builtin")
    def unsafe_ptr(self) -> Pointer[Self.T, Self.origin] __accesses(
        none Self.origin
    ):
        return self._data

    # Borrowed iteration yields element references like List's (write-through
    # on a mutable source); the iterator borrows the span itself, whose loans
    # keep the underlying List alive. The clause is that of upstream's consuming
    # `__iter__`, which a temporary span selects there (R3694).
    @inline(.always)
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)] __accesses(
        none Self.origin
    ):
        return _SpanIter(0, self)

    # An element is the span's own origin, as upstream's getters return
    # `ref[Self.origin]`.
    @inline(.always)
    def __getitem__(ref self, index: Int) -> ref[Self.origin] Self.T __accesses(
        none Self.origin
    ):
        _check_span_bounds(index, self._size)
        return self._data[index]

    @inline(.always)
    def __getitem__(ref self, idx: Some[Indexer]) -> ref[Self.origin] Self.T __accesses(
        none Self.origin
    ):
        var i = index(idx)
        _check_span_bounds(i, self._size)
        return self._data[i]

    # Strict contiguous slice (current Mojo bounds): negative, out-of-range,
    # or reversed bounds abort instead of normalizing, and the result is a
    # sub-view of the same storage, not a copy. Spans have no strided
    # slicing.
    @inline(.always)
    @stable(since="1.3")
    def __getitem__(self, slice: ContiguousSlice) -> Self __accesses(
        none Self.origin
    ):
        var start = slice.start.or_else(0)
        var end = slice.end.or_else(self._size)
        _check_span_slice_bounds(start, end, self._size)
        var result = self
        result._data = result._data.unsafe_offset(start)
        result._size = end - start
        return result^


# The borrowed Span iterator: borrows its source span (whose loans keep the
# underlying List alive) and yields element references at the span's
# interior-generation granularity, so structural mutation of the source
# during iteration invalidates the yielded references. It iterates itself
# (upstream's `IteratorType = Self`), so a stored iterator drives a loop.
struct _SpanIter[
    mut: Bool, //, T: AnyType, origin: Origin[mut=mut]
](Copyable, Iterator where conforms_to(T, Copyable), Sized):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self

    var src: Span[Self.T, Self.origin]
    var index: Int

    @inline(.always)
    def __init__(out self, index: Int, src: Span[Self.T, Self.origin]) __accesses(
        none Self.origin
    ):
        self.index = index
        self.src = src

    @inline(.always)
    def __len__(self) -> Int __accesses(none Self.origin):
        return len(self.src) - self.index

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]] __accesses(none Self.origin):
        var n = self.__len__()
        return (n, {n})

    @inline(.always)
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @inline(.always)
    def __next__(mut self) raises StopIteration -> ref[
        Self.origin
    ] Self.T where conforms_to(Self.T, Copyable) __accesses(none Self.origin):
        if self.index >= len(self.src):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[r]
