# A self-hosted, generic `Optional[T]` over any element (`T: AnyType`),
# matching current Mojo's owning-container model: lifecycle capabilities are
# conditional on the element's, construction offers `init_with=` placement
# (no `Movable` requirement — the factory result lands directly in storage),
# and teardown offers `deinit_with` (handler-consumed payload) plus
# `deinit_assert_empty` (the linear-Optional named destructor). The payload
# lives in one owned heap slot; `data` is initialized exactly when
# `_size == 1`, and `unsafe_take_pointee`/`unsafe_deinit_pointee` are the raw
# vocabulary over that storage, as in List and Array.

from std.reflection.type_info import _unqualified_type_name
from std.iter import Iterable, IterableOwned, Iterator, StopIteration

from std.memory.alloc import unsafe_alloc
from std.builtin.enum_like import UnionLike
from std.builtin.variadics import ParameterList, TypeList, _MLIR
from std.hash.hasher import Hasher
from std.format.repr import repr

@fieldwise_init
struct EmptyOptionalError[T: AnyType](ImplicitlyCopyable, Movable, Writable):
    def write_to(self, mut writer: Some[Writer]):
        writer.write("EmptyOptionalError[", _unqualified_type_name[Self.T](), "]()")

    def write_repr_to(self, mut writer: Some[Writer]):
        self.write_to(writer)

@fieldwise_init
struct _OptionalIter[
    iterable_mut: Bool, //, T: AnyType, iterable_origin: Origin[mut=iterable_mut]
](Iterator where conforms_to(T, Copyable)):
    comptime Element = Self.T

    var src: Pointer[Optional[Self.T], Self.iterable_origin]
    var index: Int

    def __len__(self) -> Int:
        return self.src[]._size - self.index

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var n = self.__len__()
        return (n, {n})

    # Yields owned copies: chaining the named `value()` interior reference
    # through the iterator is not supported, so Optional `for ref` iteration
    # stays a recorded subset gap while plain borrowed iteration copies.
    def __next__(mut self) raises StopIteration -> Self.T where conforms_to(
        Self.T, Copyable
    ):
        if self.index >= self.src[]._size:
            raise StopIteration()
        self.index += 1
        return self.src[].data[0].copy()

struct _OptionalOwnedIter[T: AnyType](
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
        var i = self.index
        while i < self.size:
            self.data.unsafe_offset(i).unsafe_deinit_pointee()
            i += 1
        self.data.unsafe_free()

struct Optional[T: AnyType](
    Boolable,
    Copyable where conforms_to(T, Copyable),
    Defaultable,
    Deinitable where conforms_to(T, Deinitable),
    UnionLike,
    Equatable where conforms_to(T, Equatable),
    Hashable where conforms_to(T, Hashable),
    ImplicitlyCopyable where conforms_to(T, ImplicitlyCopyable),
    Iterable where conforms_to(T, Copyable),
    IterableOwned where conforms_to(T, Movable) and conforms_to(T, Deinitable),
    Movable where conforms_to(T, Movable),
    RegisterPassable where conforms_to(T, RegisterPassable),
    Writable where conforms_to(T, Writable),
):
    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = _OptionalIter[Self.T, iterable_origin]
    comptime IteratorOwnedType = _OptionalOwnedIter[Self.T]

    var data: Pointer[Self.T, MutUntrackedOrigin]
    var _size: Int
    # The `None` case's empty-tuple payload, which
    # `_unsafe_get_union_payload[0]` refers to.
    var _none: Tuple[]

    def __init__(out self):
        self._size = 0
        self.data = unsafe_alloc[Self.T](1)
        self._none = ()

    # `None` implicitly converts to the empty Optional (upstream's convention):
    # this constructor is what makes `var x: Optional[T] = None`, `f(arg=None)`,
    # and `arg: Optional[T] = None` defaults coerce. Body mirrors the nullary
    # constructor (Mojito builds `self` by field assignment, not `self = Self()`).
    @implicit
    def __init__(out self, value: NoneType):
        self._size = 0
        self.data = unsafe_alloc[Self.T](1)
        self._none = ()

    # Upstream's second `None` initializer, from the raw `!kgen.none`: a
    # `None` argument converts in one step rather than through `NoneType`.
    # It spells `!kgen.none` where upstream writes `NoneType._mlir_type`
    # (R2007).
    @doc_hidden
    @implicit
    def __init__(out self, value: __mlir_type.`!kgen.none`):
        self._size = 0
        self.data = unsafe_alloc[Self.T](1)
        self._none = ()

    # Upstream's `@implicit` value constructor: `var x: Optional[Int] = 5` and
    # `f(5)` for an `Optional[Int]` parameter both convert.
    @implicit
    def __init__(out self, var value: Self.T) where conforms_to(Self.T, Movable):
        self._size = 1
        self.data = unsafe_alloc[Self.T](1)
        self._none = ()
        self.data.unsafe_write(value^)

    def __init__[F: def() -> Self.T](out self, *, init_with: F):
        self._size = 1
        self.data = unsafe_alloc[Self.T](1)
        self._none = ()
        self.data.unsafe_write(init_with=init_with)

    def __init__(out self, *, copy: Self) where conforms_to(Self.T, Copyable):
        self._size = copy._size
        self.data = unsafe_alloc[Self.T](1)
        self._none = ()
        if copy._size == 1:
            self.data.unsafe_write(copy=copy.data[0])

    def copy(self) -> Self where conforms_to(Self.T, Copyable):
        return Optional(copy: self)

    def __init__(out self, *, deinit move: Self):
        self._size = move._size
        self.data = move.data^
        self._none = ()

    def __deinit__(deinit self) where conforms_to(Self.T, Deinitable):
        if self._size == 1:
            self.data.unsafe_deinit_pointee()
        self.data.unsafe_free()

    @inline(.always)
    def __bool__(self) -> Bool:
        return self._size == 1

    @inline(.always)
    def __getitem__(
        ref self
    ) raises EmptyOptionalError[Self.T] -> ref[
        origin_of(self)._get_owned_interior["element"]
    ] Self.T:
        if self._size == 0:
            raise EmptyOptionalError[Self.T]()
        return self.data[0]

    # `~opt` is the negated truth value (upstream's `__invert__`).
    @inline(.always)
    def __invert__(self) -> Bool:
        return self._size == 0

    # `opt is None` / `opt is not None` (upstream's identity dunders).
    def __is__(self, other: NoneType) -> Bool:
        return self._size == 0

    def __isnot__(self, other: NoneType) -> Bool:
        return self._size == 1

    def __eq__(self, rhs: Self) -> Bool where conforms_to(Self.T, Equatable):
        if self._size == 1:
            if rhs._size == 1:
                return self.data[0] == rhs.data[0]
            return False
        return rhs._size == 0

    def __ne__(self, rhs: Self) -> Bool where conforms_to(Self.T, Equatable):
        return not (self == rhs)

    # Upstream feeds a `UInt8` presence tag before the payload.
    def __hash__[H: Hasher](self, mut hasher: H) where conforms_to(Self.T, Hashable):
        if self._size == 1:
            hasher.update(UInt8(1))
            hasher.update(self.data[0])
        else:
            hasher.update(UInt8(0))

    # Writes the payload's text or `None` (upstream's `_write_to`).
    def write_to(self, mut writer: Some[Writer]) where conforms_to(Self.T, Writable):
        if self._size == 1:
            writer.write(self.data[0])
        else:
            writer.write("None")

    # Upstream's text: `Optional[SIMD[DType.int, 1]](Int(5))` / `(None)`.
    def write_repr_to(self, mut writer: Some[Writer]) where conforms_to(Self.T, Writable):
        writer.write("Optional[", _unqualified_type_name[Self.T](), "](")
        if self._size == 1:
            writer.write(repr(self.data[0]))
        else:
            writer.write("None")
        writer.write(")")

    # Consuming, like upstream: the payload (or `default`) moves out and the
    # slot is released either way.
    def or_else(deinit self, var default: Self.T) -> Self.T where conforms_to(
        Self.T, Movable
    ) and conforms_to(Self.T, Deinitable):
        if self._size == 1:
            var result = self.data.unsafe_take_pointee()
            self.data.unsafe_free()
            return result^
        self.data.unsafe_free()
        return default^

    @inline(.always)
    def value(ref self) -> ref[origin_of(self)._get_owned_interior["element"]] Self.T:
        if self._size == 0:
            _mojito_abort("Optional.value on an empty Optional")
        return self.data[0]

    # Unchecked read: an empty Optional is a deterministic abort on the VM
    # rather than upstream's undefined behavior.
    @inline(.always)
    def unsafe_value(ref self) -> ref[origin_of(self)._get_owned_interior["element"]] Self.T:
        return self._unsafe_unchecked_value()

    @inline(.always)
    def _unsafe_unchecked_value(
        ref self,
    ) -> ref[origin_of(self)._get_owned_interior["element"]] Self.T:
        return self.data[0]

    # ===-------------------------------------------------------------------===#
    # UnionLike
    # ===-------------------------------------------------------------------===#

    comptime _sum_case_names = ParameterList.of[
        "None".value, "Some".value
    ].values
    comptime _union_case_types: _MLIR.KGENParamListType[AnyType] = TypeList.of[
        Trait=AnyType, Tuple[], Self.T
    ].values

    @inline(.always)
    def _get_sum_discriminant(self) -> Int:
        """Return 0 for `None` and 1 for `Some`."""
        return 1 if self else 0

    @inline(.always)
    def _unsafe_get_union_payload[
        id: Int
    ](ref self) -> ref[self] TypeList[Trait=AnyType, Self._union_case_types]()[
        id
    ]:
        """Return a reference to the active case's payload: the empty tuple
        for `None` and the value for `Some`.

        Only valid when the discriminant is `id`.
        """
        comptime if id == 0:
            return rebind[TypeList[Trait=AnyType, Self._union_case_types]()[id]](
                self._none
            )
        else:
            return rebind[TypeList[Trait=AnyType, Self._union_case_types]()[id]](
                Pointer(to=self._unsafe_unchecked_value()).unsafe_origin_cast[
                    origin_of(self)
                ]()[]
            )

    def take(mut self) -> Self.T where conforms_to(Self.T, Movable):
        if self._size == 0:
            _mojito_abort("Optional.take on an empty Optional")
        self._size = 0
        return self.data.unsafe_take_pointee()

    def unsafe_take(mut self) -> Self.T where conforms_to(Self.T, Movable):
        self._size = 0
        return self.data.unsafe_take_pointee()

    # Iterator-bounds protocol: exactly `_size` elements.
    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        return (self._size, Optional[Int](self._size))

    def deinit_assert_empty(deinit self):
        if self._size == 1:
            _mojito_abort("Optional.deinit_assert_empty on a non-empty Optional")
        self.data.unsafe_free()

    def deinit_with[F: def(var Self.T)](deinit self, deinit_func: F, /):
        if self._size == 1:
            self.data.unsafe_deinit_pointee_with(deinit_func)
        self.data.unsafe_free()

    def map[
        To: Movable,
        //,
        Mapper: def(var Self.T) -> To,
    ](deinit self, mapper: Mapper) -> Optional[To] where conforms_to(
        Self.T, Movable
    ):
        if self._size == 1:
            var result = Optional[To](mapper(self.data.unsafe_take_pointee()))
            self.data.unsafe_free()
            return result^
        self.data.unsafe_free()
        return Optional[To]()

    def and_then[
        To: Movable,
        //,
        Mapper: def(var Self.T) -> Optional[To],
    ](deinit self, mapper: Mapper) -> Optional[To] where conforms_to(
        Self.T, Movable
    ):
        if self._size == 1:
            var result = mapper(self.data.unsafe_take_pointee())
            self.data.unsafe_free()
            return result^
        self.data.unsafe_free()
        return Optional[To]()

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.T, Copyable
    ):
        # The cast keeps `self`'s mutability until R1300 lands.
        return _OptionalIter(Pointer(to=self).unsafe_origin_cast[origin_of(self)](), 0)

    def __iter__(var self) -> _OptionalOwnedIter[Self.T] where conforms_to(
        Self.T, Movable
    ) and conforms_to(Self.T, Deinitable):
        var result = _OptionalOwnedIter[Self.T](self.data, self._size)
        self.data = unsafe_alloc[Self.T](0)
        self._size = 0
        return result^


# Upstream's register-passable optional in subset shape: `Boolable`,
# `Defaultable`, `TrivialRegisterPassable` (no `DevicePassable` /
# `_to_device_type`/`get_type_name`); the payload lives in an `Optional` rather than an
# MLIR register variant, so the register-passing guarantee is nominal.
struct OptionalReg[T: TrivialRegisterPassable](
    Boolable, Defaultable, UnionLike, TrivialRegisterPassable
):
    var _value: Optional[Self.T]

    @inline(.always)
    def __init__(out self):
        self._value = Optional[Self.T]()

    @inline(.always)
    @implicit
    def __init__(out self, value: Self.T):
        self._value = Optional[Self.T](value)

    @inline(.always)
    @implicit
    def __init__(out self, value: NoneType):
        self._value = Optional[Self.T]()

    @doc_hidden
    @inline(.always)
    @implicit
    def __init__(out self, value: __mlir_type.`!kgen.none`):
        self._value = Optional[Self.T]()

    def __is__(self, other: NoneType) -> Bool:
        return not self._value

    def __isnot__(self, other: NoneType) -> Bool:
        return Bool(self._value)

    @inline(.always)
    def __bool__(self) -> Bool:
        return Bool(self._value)

    @inline(.always)
    def value(self) -> Self.T:
        return self._value.value()

    @inline(.always)
    def unsafe_value(self) -> Self.T:
        return self._value.unsafe_value()

    # ===-------------------------------------------------------------------===#
    # UnionLike
    # ===-------------------------------------------------------------------===#

    comptime _sum_case_names = ParameterList.of[
        "None".value, "Some".value
    ].values
    comptime _union_case_types: _MLIR.KGENParamListType[AnyType] = TypeList.of[
        Trait=AnyType, Tuple[], Self.T
    ].values

    @inline(.always)
    def _get_sum_discriminant(self) -> Int:
        """Return 0 for `None` and 1 for `Some`."""
        return 1 if self else 0

    @inline(.always)
    def _unsafe_get_union_payload[
        id: Int
    ](ref self) -> ref[self] TypeList[Trait=AnyType, Self._union_case_types]()[
        id
    ]:
        """Return a reference to the active case's payload: the empty tuple
        for `None` and the value for `Some`.

        Only valid when the discriminant is `id`.
        """
        # The payloads sit in the wrapped `Optional`, not upstream's
        # `Variant` storage, so the reference is to its payload.
        comptime if id == 0:
            return rebind[TypeList[Trait=AnyType, Self._union_case_types]()[id]](
                Pointer(to=self._value._none).unsafe_origin_cast[
                    origin_of(self)
                ]()[]
            )
        else:
            return rebind[TypeList[Trait=AnyType, Self._union_case_types]()[id]](
                Pointer(
                    to=self._value._unsafe_unchecked_value()
                ).unsafe_origin_cast[origin_of(self)]()[]
            )

    def or_else(var self, var default: Self.T) -> Self.T:
        if self._value:
            return self._value.value()
        return default
