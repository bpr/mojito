from std.collections.list import List, _ListIterOwned
from std.reflection.type_info import _unqualified_type_name
from std.hash import Hasher, HasherBuilder, DefaultHashBuilder, DefaultHasher, hash
from std.iter import Iterable, IterableOwned, Iterator, StopIteration
from std.collections.optional import Optional
from std.builtin.len import len
from std.format.repr import repr

@fieldwise_init
struct _SetIter[
    mut: Bool, //,
    T: Hashable & Equatable & Movable,
    origin: Origin[mut=mut],
](Copyable, Iterator where conforms_to(T, Copyable)):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self

    var src: Pointer[List[Self.T], Self.origin]
    var index: Int

    # Optimization hint / compatibility API; exhaustion is StopIteration.
    def __len__(self) -> Int:
        return len(self.src[]) - self.index

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var n = self.__len__()
        return (n, {n})

    # The iterator iterates itself (upstream's `IteratorType = Self`): a
    # stored iterator drives a loop directly.
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    # Element yields are read-only regardless of the set's mutability:
    # writing through an element reference would corrupt the hash and
    # uniqueness invariants.
    def __next__(mut self) raises StopIteration -> ref[
        ImmOrigin(Self.origin._get_owned_interior["element"])
    ] Self.T where conforms_to(Self.T, Copyable):
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]

@explicit_destroy(
    "Use `deinit_with()` to explicitly destroy a `Set` with a"
    " non-`Deinitable` element type"
)
struct Set[
    T: Hashable & Equatable & Movable,
    S: HasherBuilder = DefaultHashBuilder[DefaultHasher],
](
    Boolable,
    Comparable where conforms_to(T, Copyable) and conforms_to(T, Equatable),
    Copyable where conforms_to(T, Copyable) and conforms_to(S, Copyable),
    Defaultable where conforms_to(S, Defaultable),
    Deinitable where conforms_to(T, Deinitable) and conforms_to(S, Deinitable),
    Equatable where conforms_to(T, Copyable) and conforms_to(T, Equatable),
    Hashable where conforms_to(T, Copyable) and conforms_to(T, Hashable),
    Iterable where conforms_to(T, Copyable),
    IterableOwned where conforms_to(T, Deinitable) and conforms_to(
        S, Deinitable
    ),
    Movable where conforms_to(S, Movable),
    Sized,
    Writable where conforms_to(T, Copyable) and conforms_to(T, Writable),
):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _SetIter[Self.T, iterable_origin]
    comptime IteratorOwnedType: Iterator where conforms_to(
        Self.T, Deinitable
    ) = _ListIterOwned[Self.T]

    # The hasher state the set's elements hash under.
    var _hash_builder: Self.S
    # A dense list deliberately preserves display and iteration insertion order.
    var items: List[Self.T]

    def __init__(out self) where conforms_to(Self.S, Defaultable):
        self._hash_builder = Self.S()
        self.items = List[Self.T]()

    # An empty set hashing its elements with hashers built from `state`,
    # for a builder with runtime state (a seed) or one not `Defaultable`.
    def __init__(out self, *, var state: Self.S) where conforms_to(
        Self.S, Movable
    ):
        self._hash_builder = state^
        self.items = List[Self.T]()

    def __init__(
        out self, *ts: Self.T, __set_literal__: NoneType = None
    ) where conforms_to(Self.T, Copyable) and conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.S, Defaultable):
        # TODO: Reserve space in this set. Also, take the elements as 'owned'
        # and transfer them into the set to eliminate copyability.
        self._hash_builder = Self.S()
        self.items = List[Self.T]()
        for t in ts:
            self.add(t.copy())

    def __init__(
        out self, elements: List[Self.T]
    ) where conforms_to(Self.T, Copyable) and conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.S, Defaultable):
        self = Self()
        for e in elements:
            self.add(e.copy())

    def __init__(out self, *, copy: Self) where conforms_to(
        Self.T, Copyable
    ) and conforms_to(Self.S, Copyable):
        self._hash_builder = copy._hash_builder.copy()
        self.items = copy.items.copy()

    def copy(self) -> Self where conforms_to(Self.T, Copyable) and conforms_to(
        Self.S, Copyable
    ):
        return Set[Self.T, Self.S](copy: self)

    def __init__(out self, *, deinit move: Self) where conforms_to(
        Self.S, Movable
    ):
        self._hash_builder = move._hash_builder^
        self.items = move.items^

    def __contains__(self, value: Self.T) -> Bool:
        return value in self.items

    def contains(self, value: Self.T) -> Bool:
        return value in self

    def add(mut self, var value: Self.T) where conforms_to(
        Self.T, Deinitable
    ):
        if not (value in self):
            self.items.append(value^)

    # Displacement-returning insertion: replacing an equal element returns the
    # previously stored one, a fresh element returns an empty Optional.
    def insert(mut self, var value: Self.T) -> Optional[Self.T] where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable):
        var i = self._find(value)
        if i >= 0:
            var displaced = Optional[Self.T](self.items._get_copy(i))
            self.items[i] = value^
            return displaced^
        self.items.append(value^)
        return Optional[Self.T]()

    # Remove `value`, raising when it is absent (`discard` is the silent
    # spelling).
    def remove(mut self, value: Self.T) raises where conforms_to(
        Self.T, Deinitable
    ):
        var i = self._find(value)
        if i < 0:
            raise Error("missing element")
        _ = self.items.pop(i)

    def discard(mut self, value: Self.T) where conforms_to(Self.T, Deinitable):
        var i = self._find(value)
        if i >= 0:
            _ = self.items.pop(i)

    # Remove and return the last-inserted element, raising when empty.
    def pop(mut self) raises -> Self.T:
        if len(self.items) == 0:
            raise Error("Pop on empty set")
        return self.items.pop(len(self.items) - 1)

    def clear(mut self) where conforms_to(Self.T, Deinitable):
        self.items.clear()

    # Drain every element front-to-back through the caller-supplied consuming
    # handler, leaving the set empty and reusable.
    def clear_with[F: def(var Self.T)](mut self, destroy_func: F, /):
        while len(self.items) > 0:
            destroy_func(self.items.pop(0))

    # Consuming teardown: `clear_with` under a consumed receiver.
    def deinit_with[F: def(var Self.T)](
        deinit self, deinit_func: F, /
    ) where conforms_to(Self.S, Deinitable):
        while len(self.items) > 0:
            deinit_func(self.items.pop(0))
        self.items^._unsafe_assume_destroyed_and_deallocate()

    # Consume the set for its element list.
    def _take_items(
        deinit self,
    ) -> List[Self.T] where conforms_to(Self.S, Deinitable):
        return self.items^

    # In-place union with `other`.
    def update(mut self, other: Self) where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable):
        var i = 0
        while i < len(other.items):
            self.add(other.items._get_copy(i))
            i += 1

    def intersection_update(mut self, other: Self) where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(
        Self.S, Copyable & Deinitable
    ):
        var result = self.intersection(other)
        self.items = result^._take_items()

    def difference_update(mut self, other: Self) where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable):
        for element in other:
            self.discard(element)

    def symmetric_difference_update(mut self, other: Self) where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable):
        for element in other:
            if element in self:
                self.discard(element)
            else:
                self.add(element.copy())

    def union(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        var result = self.copy()
        result.update(other)
        return result^

    def intersection(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        var result = Set[Self.T, Self.S](state=self._hash_builder.copy())
        var i = 0
        while i < len(self.items):
            if other.contains(self.items._get_copy(i)):
                result.add(self.items._get_copy(i))
            i += 1
        return result^

    def difference(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        var result = Set[Self.T, Self.S](state=self._hash_builder.copy())
        var i = 0
        while i < len(self.items):
            if not other.contains(self.items._get_copy(i)):
                result.add(self.items._get_copy(i))
            i += 1
        return result^

    def symmetric_difference(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        var result = self.difference(other)
        var i = 0
        while i < len(other.items):
            if not self.contains(other.items._get_copy(i)):
                result.add(other.items._get_copy(i))
            i += 1
        return result^

    def __and__(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        return self.intersection(other)

    def __or__(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        return self.union(other)

    def __sub__(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        return self.difference(other)

    def __xor__(self, other: Self) -> Self where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable) and conforms_to(Self.S, Copyable):
        return self.symmetric_difference(other)

    def __isub__(mut self, other: Self) where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.T, Copyable):
        self.difference_update(other)

    # The comparisons, hashing, and printing are available for copyable
    # elements, upstream's conditions on the corresponding conformances.
    def issubset(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        if len(self.items) > len(other.items):
            return False
        for element in self:
            if element not in other:
                return False
        return True

    def issuperset(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return other.issubset(self)

    def isdisjoint(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        for element in self:
            if element in other:
                return False
        return True

    def __eq__(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return len(self.items) == len(other.items) and self.issubset(other)

    def __ne__(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return not (self == other)

    def __le__(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return self.issubset(other)

    def __ge__(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return self.issuperset(other)

    def __lt__(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return len(self.items) < len(other.items) and self.issubset(other)

    def __gt__(self, other: Self) -> Bool where conforms_to(Self.T, Copyable):
        return len(self.items) > len(other.items) and self.issuperset(other)

    # Order-independent, as upstream: XOR of each element's `hash` (the
    # default hasher, deliberately not `Self.S`'s), then one UInt64 leaf.
    def __hash__(self, mut hasher: Some[Hasher]) where conforms_to(Self.T, Copyable):
        var hash_value: UInt64 = 0
        for e in self:
            hash_value ^= hash(e)
        hasher.update(hash_value)

    def __bool__(self) -> Bool:
        return len(self.items) > 0

    def __len__(self) -> Int:
        return len(self.items)

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.T, Copyable
    ):
        # Construct the borrowed iterator directly: an explicit
        # `self.items.__iter__()` call is ambiguous between the borrowed and
        # owned List overloads. The items list is the set's private backing
        # storage, so the view borrows the whole set, as upstream's
        # `Pointer(to=self)` does.
        return _SetIter[Self.T](
            Pointer(to=self.items).unsafe_origin_cast[origin_of(self)](), 0
        )

    def __iter__(
        var self,
    ) -> Self.IteratorOwnedType where conforms_to(
        Self.T, Deinitable
    ) and conforms_to(Self.S, Deinitable):
        # Consuming iteration drains the backing list in insertion order.
        return {self^._take_items(), 0}

    @inline(.never)
    def write_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Copyable
    ) and conforms_to(Self.T, Writable):
        if len(self) == 0:
            writer.write("{}")
            return
        writer.write("{")
        var i = 0
        while i < len(self.items):
            if i > 0:
                writer.write(", ")
            writer.write(self.items[i])
            i += 1
        writer.write("}")

    # Upstream's text shape: `Set[SIMD[DType.int, 1],
    # Hasher=DefaultHashBuilder[std.hash._ahash.AHasher[[0, 0, 0, 0] :
    # SIMD[DType.uint64, 4]]]]({Int(3)})`.
    @inline(.never)
    def write_repr_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Copyable
    ) and conforms_to(Self.T, Writable):
        writer.write(
            "Set[",
            _unqualified_type_name[Self.T](),
            ", Hasher=",
            _unqualified_type_name[Self.S](),
            "]({",
        )
        var i = 0
        while i < len(self.items):
            if i > 0:
                writer.write(", ")
            writer.write(repr(self.items[i]))
            i += 1
        writer.write("})")

    # Library-private membership index (Set owns its equality scan rather
    # than leaning on List.index's raising contract).
    def _find(self, value: Self.T) -> Int:
        var i = 0
        while i < len(self.items):
            ref candidate = self.items[i]
            if candidate == value:
                return i
            i += 1
        return -1
