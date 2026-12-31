# A hash-backed, insertion-ordered dictionary.
#
# Dense entries preserve insertion order; a nested-list index maps each hash
# bucket (the low bits of the entry's cached hash, built by the dictionary's
# `S: HasherBuilder`; the bucket count is
# always a power of two) to entry positions, doubling when the load factor
# reaches one. The
# iterators borrow the whole dictionary through a pointer to its entries list
# and yield references at `element` interior granularity;
# `keys`/`values`/`items` return self-iterable, non-indexable borrowing
# views without `len`, matching upstream's view surface (value/entry yields
# are read-only — a conservative subset of upstream's mut-following value
# references).

from std.collections.list import List
from std.reflection.type_info import _unqualified_type_name
from std.hash import Hasher, HasherBuilder, DefaultHashBuilder, DefaultHasher
from std.iter import Iterable, Iterator, StopIteration
from std.collections.optional import Optional
from std.builtin.len import len
from std.range import range
from std.format.repr import repr

struct DictEntry[
    K: Hashable & Equatable & Movable,
    V: Movable,
](
    Copyable where conforms_to(K, Copyable) and conforms_to(V, Copyable),
    Deinitable where conforms_to(K, Deinitable) and conforms_to(V, Deinitable),
    Movable,
):
    # `key`'s hash under the owning dictionary's hasher state, stored so
    # lookups never rehash.
    var _hash: UInt64
    var key: Self.K
    var value: Self.V

    def __init__[
        S: HasherBuilder
    ](out self, var key: Self.K, var value: Self.V, state: S):
        self._hash = state.hash(key)
        self.key = key^
        self.value = value^

    def __init__(out self, var key: Self.K, var value: Self.V, *, unsafe_hash: UInt64):
        self._hash = unsafe_hash
        self.key = key^
        self.value = value^

    # Consume the entry for its value; the key is destroyed with the shell.
    def reap_value(deinit self) -> Self.V where conforms_to(Self.K, Deinitable):
        return self.value^

    # Consume the entry through a handler that takes both parts.
    def reap_with[F: def(var Self.K, var Self.V)](deinit self, reap_func: F, /):
        reap_func(self.key^, self.value^)

# The `items` borrowing view: yields whole-entry references at `element`
# interior granularity, read-only.
@fieldwise_init
struct _DictEntryIter[
    mut: Bool, //,
    K: Hashable & Equatable & Movable,
    V: Movable,
    S: HasherBuilder,
    origin: Origin[mut=mut],
](Copyable, Iterator where conforms_to(K, Copyable) and conforms_to(V, Copyable)):
    comptime Element = DictEntry[Self.K, Self.V]
    comptime IteratorType[
        view_mut: Bool, //, view_origin: Origin[mut=view_mut]
    ] = Self

    var src: Pointer[List[DictEntry[Self.K, Self.V]], Self.origin]
    var index: Int

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var n = len(self.src[]) - self.index
        return (n, {n})

    @inline(.always)
    def __next__(mut self) raises StopIteration -> ref[
        ImmOrigin(Self.origin._get_owned_interior["element"])
    ] DictEntry[Self.K, Self.V] where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable):
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]

# The `keys` borrowing view wraps the entry iterator, as upstream: key
# iteration delegates entry stepping to the wrapped `_DictEntryIter`.
@fieldwise_init
struct _DictKeyIter[
    mut: Bool, //,
    K: Hashable & Equatable & Movable,
    V: Movable,
    S: HasherBuilder,
    origin: Origin[mut=mut],
](Copyable, Iterator where conforms_to(K, Copyable) and conforms_to(V, Copyable)):
    comptime Element = Self.K
    comptime IteratorType[
        view_mut: Bool, //, view_origin: Origin[mut=view_mut]
    ] = Self
    comptime dict_entry_iter = _DictEntryIter[Self.K, Self.V, Self.S, Self.origin]

    var iter: Self.dict_entry_iter

    # The view iterates itself; a stored view restarts from its own cursor.
    @inline(.always)
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        return self.iter.bounds()

    # Key yields are read-only regardless of the mapping's mutability:
    # writing through a key reference would corrupt the hash invariant
    # (the wrapped entry iterator's yields are already immutable).
    @inline(.always)
    def __next__(mut self) raises StopIteration -> ref[
        self.iter.__next__().key
    ] Self.K where conforms_to(Self.K, Copyable) and conforms_to(Self.V, Copyable):
        return self.iter.__next__().key

# The `values` borrowing view wraps the entry iterator, as upstream. Yields
# are read-only (a conservative subset of upstream's mut-following value
# references).
@fieldwise_init
struct _DictValueIter[
    mut: Bool, //,
    K: Hashable & Equatable & Movable,
    V: Movable,
    S: HasherBuilder,
    origin: Origin[mut=mut],
](Copyable, Iterator where conforms_to(K, Copyable) and conforms_to(V, Copyable)):
    comptime Element = Self.V
    comptime IteratorType[
        view_mut: Bool, //, view_origin: Origin[mut=view_mut]
    ] = Self

    var iter: _DictEntryIter[Self.K, Self.V, Self.S, Self.origin]

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        return self.iter.bounds()

    # Value yields follow the entry iterator's capability (read-only here, a
    # conservative subset of upstream's mut-following value references).
    def __next__(mut self) raises StopIteration -> ref[
        self.iter.__next__().value
    ] Self.V where conforms_to(Self.K, Copyable) and conforms_to(Self.V, Copyable):
        return self.iter.__next__().value

# The `take_items` draining iterator: borrows the dictionary mutably and
# moves entries out one at a time, so `len` observably decreases as the
# drain progresses and the dictionary is empty and reusable once it is
# exhausted.
@fieldwise_init
struct _TakeDictEntryIter[
    K: Hashable & Equatable & Movable,
    V: Movable,
    S: HasherBuilder,
    origin: Origin[mut=True],
](Copyable, Iterator):
    comptime Element = DictEntry[Self.K, Self.V]
    comptime IteratorType[
        view_mut: Bool, //, view_origin: Origin[mut=view_mut]
    ] = Self

    var src: Pointer[Dict[Self.K, Self.V, Self.S], Self.origin]

    @inline(.always)
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @inline(.always)
    def __next__(mut self) raises StopIteration -> DictEntry[Self.K, Self.V]:
        if len(self.src[].entries) == 0:
            raise StopIteration()
        var entry = self.src[].entries.pop(0)
        self.src[]._reindex()
        return entry^

@explicit_destroy(
    "Use `deinit_with()` to explicitly destroy a `Dict` with"
    " non-`Deinitable` keys or values"
)
struct Dict[
    K: Hashable & Equatable & Movable,
    V: Movable,
    S: HasherBuilder = DefaultHashBuilder[DefaultHasher],
](
    Boolable,
    Copyable where conforms_to(K, Copyable) and conforms_to(
        V, Copyable
    ) and conforms_to(S, Copyable),
    Defaultable where conforms_to(S, Defaultable),
    Deinitable where conforms_to(K, Deinitable) and conforms_to(
        V, Deinitable
    ) and conforms_to(S, Deinitable),
    Equatable where conforms_to(K, Copyable) and conforms_to(V, Equatable),
    Hashable where conforms_to(K, Copyable) and conforms_to(V, Hashable),
    Iterable where conforms_to(K, Copyable) and conforms_to(V, Copyable),
    Movable where conforms_to(S, Movable),
    Sized,
    Writable where conforms_to(K, Copyable) and conforms_to(K, Writable) and conforms_to(
        V, Writable
    ),
):
    comptime Element = Self.K
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _DictKeyIter[Self.K, Self.V, Self.S, iterable_origin]
    comptime ValuesIterType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _DictValueIter[Self.K, Self.V, Self.S, iterable_origin]
    comptime ItemsIterType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _DictEntryIter[Self.K, Self.V, Self.S, iterable_origin]
    comptime TakeIterType[
        take_origin: Origin[mut=True]
    ] = _TakeDictEntryIter[Self.K, Self.V, Self.S, take_origin]
    # Builds a fresh hasher for each key the dictionary hashes.
    var _hash_builder: Self.S
    var entries: List[DictEntry[Self.K, Self.V]]
    var index: List[List[Int]]
    var nbuckets: Int

    @inline(.always)
    def __init__(out self) where conforms_to(Self.S, Defaultable):
        self._hash_builder = Self.S()
        self.entries = List[DictEntry[Self.K, Self.V]]()
        self.index = List[List[Int]]()
        self.nbuckets = 8
        var i = 0
        while i < self.nbuckets:
            self.index.append(List[Int]())
            i += 1

    # An empty dictionary hashing its keys with hashers built from `state`,
    # for a builder with runtime state (a seed) or one not `Defaultable`.
    def __init__(out self, *, var state: Self.S) where conforms_to(
        Self.S, Movable
    ):
        self._hash_builder = state^
        self.entries = List[DictEntry[Self.K, Self.V]]()
        self.index = List[List[Int]]()
        self.nbuckets = 8
        var i = 0
        while i < self.nbuckets:
            self.index.append(List[Int]())
            i += 1

    # Capacity is a bucket-count hint: the index starts wide enough that the
    # first `capacity` insertions never rehash.
    @inline(.always)
    def __init__(out self, *, capacity: Int) where conforms_to(
        Self.S, Defaultable
    ):
        self._hash_builder = Self.S()
        self.entries = List[DictEntry[Self.K, Self.V]]()
        self.index = List[List[Int]]()
        self.nbuckets = 8
        while self.nbuckets < capacity:
            self.nbuckets *= 2
        var i = 0
        while i < self.nbuckets:
            self.index.append(List[Int]())
            i += 1

    @inline(.always)
    def __init__(
        out self,
        var keys: List[Self.K],
        var values: List[Self.V],
        __dict_literal__: NoneType,
    ) where conforms_to(Self.K, Deinitable) and conforms_to(
        Self.V, Deinitable
    ) and conforms_to(Self.K, Copyable) and conforms_to(
        Self.V, Copyable
    ) and conforms_to(Self.S, Defaultable):
        self._hash_builder = Self.S()
        self.entries = List[DictEntry[Self.K, Self.V]]()
        self.index = List[List[Int]]()
        self.nbuckets = 8
        var b = 0
        while b < self.nbuckets:
            self.index.append(List[Int]())
            b += 1
        var i = 0
        while i < len(keys):
            # The pair stands in for upstream's `zip(keys, values)` element.
            var entry = (keys[i].copy(), values[i].copy())
            self[entry[0].copy()] = entry[1].copy()
            i += 1

    def __init__(out self, *, copy: Self) where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable) and conforms_to(Self.S, Copyable):
        self._hash_builder = copy._hash_builder.copy()
        self.entries = List[DictEntry[Self.K, Self.V]](copy: copy.entries)
        self.index = List[List[Int]](copy: copy.index)
        self.nbuckets = copy.nbuckets

    def copy(self) -> Self where conforms_to(Self.K, Copyable) and conforms_to(
        Self.V, Copyable
    ) and conforms_to(Self.S, Copyable):
        return Dict[Self.K, Self.V, Self.S](copy: self)

    # Upstream's `fromkeys` is generic over `Iterable`/`IterableOwned` key
    # sources; Mojito subsets it to the `List` key source, so upstream-valid
    # calls like `Dict.fromkeys(keys, 0)` check against the same behavior.
    @staticmethod
    def fromkeys(
        keys: List[Self.K], value: Self.V, out result: Self
    ) where conforms_to(Self.K, Deinitable) and conforms_to(
        Self.V, Deinitable
    ) and conforms_to(Self.K, Copyable) and conforms_to(
        Self.V, Copyable
    ) and conforms_to(Self.S, Defaultable):
        result = Self()
        var i = 0
        while i < len(keys):
            result[keys._get_copy(i)] = value.copy()
            i += 1

    def __init__(out self, *, deinit move: Self) where conforms_to(
        Self.S, Movable
    ):
        self._hash_builder = move._hash_builder^
        self.entries = move.entries^
        self.index = move.index^
        self.nbuckets = move.nbuckets

    def find_index(self, key: Self.K) -> Int:
        return self._find_index(self._hash_builder.hash(key), key)

    @inline(.always)
    def __contains__(self, key: Self.K) -> Bool:
        return self.find_index(key) >= 0

    def __getitem__(
        ref self, key: Self.K
    ) raises -> ref[origin_of(self)._get_owned_interior["value"]] Self.V:
        var i = self.find_index(key)
        if i >= 0:
            return self.entries[i].value
        raise Error("missing key")

    @__unsafe_nested_origins_read_only
    @inline(.always)
    def __setitem__(mut self, var key: Self.K, var value: Self.V) where conforms_to(
        Self.K, Deinitable
    ) and conforms_to(Self.V, Deinitable):
        var key_hash = self._hash_builder.hash(key)
        var i = self._find_index(key_hash, key)
        if i >= 0:
            self.entries[i] = DictEntry[Self.K, Self.V](
                key^, value^, unsafe_hash=key_hash
            )
        else:
            self._append_new(
                DictEntry[Self.K, Self.V](key^, value^, unsafe_hash=key_hash)
            )

    # Displacement-returning insertion: replacing an existing key moves the
    # previous entry (key and value) out and returns it; a fresh key returns
    # an empty Optional. Nothing is destroyed in place, so no `Deinitable`
    # bound is required.
    @__unsafe_nested_origins_read_only
    def insert(mut self, var key: Self.K, var value: Self.V) -> Optional[
        DictEntry[Self.K, Self.V]
    ]:
        var key_hash = self._hash_builder.hash(key)
        var i = self._find_index(key_hash, key)
        if i >= 0:
            var data = self.entries._storage._alloc._ptr
            var displaced = Optional[DictEntry[Self.K, Self.V]](
                data.unsafe_offset(i).unsafe_take_pointee()
            )
            data.unsafe_offset(i).unsafe_write(
                DictEntry[Self.K, Self.V](
                    key^, value^, unsafe_hash=key_hash
                )
            )
            return displaced^
        self._append_new(
            DictEntry[Self.K, Self.V](key^, value^, unsafe_hash=key_hash)
        )
        return Optional[DictEntry[Self.K, Self.V]]()

    # Drain every entry through a lazily draining borrowed iterator: each
    # step moves the next entry out (`len` shrinks as the drain progresses)
    # and the dictionary is empty and reusable once it is exhausted.
    def take_items(mut self) -> Self.TakeIterType[origin_of(self)] where conforms_to(
        Self.K, Deinitable
    ) and conforms_to(Self.V, Deinitable):
        return _TakeDictEntryIter[Self.K, Self.V, Self.S](Pointer(to=self))

    # Remove the entry for `key` and return its value; the discarded key
    # needs `Deinitable`. Missing keys raise (`pop(key, default)` instead
    # returns the default).
    def pop(mut self, key: Self.K) raises -> Self.V where conforms_to(
        Self.K, Deinitable
    ):
        var i = self.find_index(key)
        if i < 0:
            raise Error("missing key")
        var entry = self.entries.pop(i)
        self._reindex()
        return entry^.reap_value()

    def pop(mut self, key: Self.K, var default: Self.V) -> Self.V where conforms_to(
        Self.K, Deinitable
    ) and conforms_to(Self.V, Deinitable):
        var i = self.find_index(key)
        if i < 0:
            return default^
        var entry = self.entries.pop(i)
        self._reindex()
        return entry^.reap_value()

    # Remove and return the last-inserted entry (LIFO), raising when empty.
    def popitem(mut self) raises -> DictEntry[Self.K, Self.V]:
        if len(self.entries) == 0:
            raise Error("empty dictionary")
        var entry = self.entries.pop(len(self.entries) - 1)
        self._reindex()
        return entry^

    # The hasher state the dictionary builds each key's hasher from.
    def hasher(self) -> ref[self._hash_builder] Self.S:
        return self._hash_builder

    # Keep the entries `predicate` accepts, in their order, destroying the
    # rest in place. The predicate may update the values it keeps.
    def keep_if(
        mut self, predicate: Some[def(Self.K, mut Self.V) -> Bool], /
    ) where conforms_to(Self.K, Deinitable) and conforms_to(Self.V, Deinitable):
        var kept = 0
        var data = self.entries._storage._alloc._ptr
        for i in range(len(self.entries)):
            var slot = data.unsafe_offset(i)
            if predicate(slot[].key, slot[].value):
                if kept != i:
                    data.unsafe_offset(kept).unsafe_write(
                        slot.unsafe_take_pointee()
                    )
                kept += 1
            else:
                slot.unsafe_deinit_pointee()
        self.entries._len = kept
        self._reindex()

    # Return a reference to the value for `key`, inserting `default` first
    # when the key is absent.
    @__unsafe_nested_origins_read_only
    @inline(.always)
    def get_or_insert(
        mut self, var key: Self.K, var default: Self.V
    ) -> ref[
        origin_of(self)._get_owned_interior["value"]
    ] Self.V where conforms_to(Self.K, Deinitable) and conforms_to(
        Self.V, Deinitable
    ):
        var key_hash = self._hash_builder.hash(key)
        var i = self._find_index(key_hash, key)
        if i < 0:
            i = len(self.entries)
            self._append_new(
                DictEntry[Self.K, Self.V](key^, default^, unsafe_hash=key_hash)
            )
        return self.entries[i].value

    @deprecated(use=get_or_insert)
    @__unsafe_nested_origins_read_only
    @inline(.always)
    def setdefault(
        mut self, var key: Self.K, var default: Self.V
    ) -> ref[
        origin_of(self)._get_owned_interior["value"]
    ] Self.V where conforms_to(Self.K, Deinitable) and conforms_to(
        Self.V, Deinitable
    ):
        return self.get_or_insert(key^, default^)

    # Copy every entry of `other` into self, overwriting existing keys.
    def update(mut self, other: Self, /) where conforms_to(
        Self.K, Deinitable
    ) and conforms_to(Self.V, Deinitable) and conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable):
        var i = 0
        while i < len(other.entries):
            self[other.entries[i].key.copy()] = other.entries[i].value.copy()
            i += 1

    # Destroy every entry in place, leaving the dictionary empty.
    def clear(mut self) where conforms_to(Self.K, Deinitable) and conforms_to(
        Self.V, Deinitable
    ):
        self.entries.clear()
        self._reset_index()

    # Drain every entry front-to-back through the caller-supplied consuming
    # handler, leaving the dictionary empty and reusable.
    def clear_with[F: def(var Self.K, var Self.V)](
        mut self, destroy_func: F, /
    ):
        while len(self.entries) > 0:
            var entry = self.entries.pop(0)
            entry^.reap_with(destroy_func)
        self._reset_index()

    # Consuming teardown: `clear_with` under a consumed receiver.
    def deinit_with[F: def(var Self.K, var Self.V)](
        deinit self, deinit_func: F, /
    ) where conforms_to(Self.S, Deinitable):
        while len(self.entries) > 0:
            var entry = self.entries.pop(0)
            entry^.reap_with(deinit_func)
        self.entries^._unsafe_assume_destroyed_and_deallocate()

    @inline(.always)
    def get(self, key: Self.K) -> Optional[Self.V] where conforms_to(Self.V, Copyable):
        var i = self.find_index(key)
        if i >= 0:
            return Optional[Self.V](self.entries[i].value.copy())
        return Optional[Self.V]()

    @inline(.always)
    def get(self, key: Self.K, default: Self.V) -> Self.V where conforms_to(
        Self.V, Copyable
    ):
        var i = self.find_index(key)
        if i >= 0:
            return self.entries[i].value.copy()
        return default.copy()

    def __len__(self) -> Int:
        return len(self.entries)

    # Borrowing views: each returns a self-iterable, non-indexable iterator
    # that borrows the entries list, so source mutation while a view lives
    # is rejected and no elements are copied at call time. Each view is
    # available for copyable keys and values (its yields are copied at the
    # loop binding); upstream launders the key bound with `downcast`, which
    # Mojito does not ship, so the guard sits on the accessor instead.
    def keys(ref self) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable):
        return _DictKeyIter(self.items())

    def values(ref self) -> Self.ValuesIterType[origin_of(self)] where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable):
        return _DictValueIter(self.items())

    # The entries list is the dictionary's private backing storage: the view
    # borrows the whole dictionary, as upstream's `Pointer(to=self)` does.
    def items(ref self) -> Self.ItemsIterType[origin_of(self)] where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable):
        return _DictEntryIter[Self.K, Self.V, Self.S](
            Pointer(to=self.entries).unsafe_origin_cast[origin_of(self)](), 0
        )

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable):
        return _DictKeyIter(self.items())

    def __bool__(self) -> Bool:
        return len(self.entries) > 0

    # Equal when the same keys map to equal values; insertion order is not
    # part of equality.
    def __eq__(self, other: Self) -> Bool where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Equatable):
        if len(self.entries) != len(other.entries):
            return False
        var i = 0
        while i < len(self.entries):
            ref mine = self.entries[i]
            var j = other.find_index(mine.key)
            if j < 0:
                return False
            ref theirs = other.entries[j]
            if not (theirs.value == mine.value):
                return False
            i += 1
        return True

    def __ne__(self, other: Self) -> Bool where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Equatable):
        return not (self == other)

    # Order-independent (Python's frozenset mixing, as upstream): each entry
    # hashes key then value into a hasher its own builder makes, the results
    # are diffused and
    # XORed, and the combination enters the caller's hasher as one leaf.
    def __hash__[H2: Hasher](self, mut hasher: H2) where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Hashable):
        var combined = UInt64(0)
        var i = 0
        while i < len(self.entries):
            ref entry = self.entries[i]
            var entry_hasher = self._hash_builder.build_hasher()
            entry.key.__hash__(entry_hasher)
            entry.value.__hash__(entry_hasher)
            var h = entry_hasher.finish()
            h = ((h ^ 89869747) ^ (h << 16)) * 3644798167
            combined ^= h
            i += 1
        hasher._update_with_simd(combined)

    # Merge: `other`'s entries overwrite shared keys in the copied result.
    def __or__(self, other: Self) -> Self where conforms_to(
        Self.K, Deinitable
    ) and conforms_to(Self.V, Deinitable) and conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.V, Copyable) and conforms_to(Self.S, Copyable):
        var result = self.copy()
        result.update(other)
        return result^

    @inline(.never)
    def write_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.K, Writable) and conforms_to(Self.V, Writable):
        writer.write("{")
        var i = 0
        while i < len(self.entries):
            if i > 0:
                writer.write(", ")
            ref entry = self.entries[i]
            writer.write(entry.key, ": ", entry.value)
            i += 1
        writer.write("}")

    # Upstream's text: `Dict[String, SIMD[DType.int, 1]]({'a': Int(1)})`.
    @inline(.never)
    def write_repr_to(self, mut writer: Some[Writer]) where conforms_to(
        Self.K, Copyable
    ) and conforms_to(Self.K, Writable) and conforms_to(Self.V, Writable):
        writer.write(
            "Dict[",
            _unqualified_type_name[Self.K](),
            ", ",
            _unqualified_type_name[Self.V](),
            "]({",
        )
        var i = 0
        while i < len(self.entries):
            if i > 0:
                writer.write(", ")
            ref entry = self.entries[i]
            writer.write(repr(entry.key), ": ", repr(entry.value))
            i += 1
        writer.write("})")

    # Append an entry known not to be present, growing the index at load
    # factor one.
    # The probe for a key whose hash is already computed: every insert hashes
    # the key exactly once (upstream's `_insert`) and stores that hash in the
    # entry, so a reporting hasher sees one leaf per insert and one per lookup.
    def _find_index(self, key_hash: UInt64, key: Self.K) -> Int:
        var bucket = Int(key_hash) & (self.nbuckets - 1)
        for entry_index in self.index._get_copy(bucket):
            ref entry = self.entries[entry_index]
            if entry.key == key:
                return entry_index
        return -1

    def _append_new(mut self, var entry: DictEntry[Self.K, Self.V]):
        var entry_index = len(self.entries)
        var bucket = Int(entry._hash) & (self.nbuckets - 1)
        self.entries.append(entry^)
        var bucket_entries = self.index._get_copy(bucket)
        bucket_entries.append(entry_index)
        self.index[bucket] = bucket_entries^
        if len(self.entries) == self.nbuckets:
            self._rehash(self.nbuckets * 2)

    # Rebuild the bucket index from the dense entries at the given width.
    def _rehash(mut self, new_bucket_count: Int):
        var new_index = List[List[Int]]()
        var i = 0
        while i < new_bucket_count:
            new_index.append(List[Int]())
            i += 1
        i = 0
        while i < len(self.entries):
            ref entry = self.entries[i]
            var bucket = Int(entry._hash) & (new_bucket_count - 1)
            var bucket_entries = new_index._get_copy(bucket)
            bucket_entries.append(i)
            new_index[bucket] = bucket_entries^
            i += 1
        self.index = new_index^
        self.nbuckets = new_bucket_count

    # Rebuild the bucket index after a positional removal shifted entries.
    def _reindex(mut self):
        self._rehash(self.nbuckets)

    # Restore the empty eight-bucket index after a drain.
    def _reset_index(mut self):
        self.index = List[List[Int]]()
        self.nbuckets = 8
        var i = 0
        while i < self.nbuckets:
            self.index.append(List[Int]())
            i += 1
