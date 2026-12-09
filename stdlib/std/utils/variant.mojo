# Self-hosted `Variant`: current Mojo's tagged union, written over the
# compiler-private `__VariantStorage[*Self.Ts]` storage — the intrinsic tag+payload
# union the register VM executes and the native layout engine lays out
# (upstream keeps its storage in an MLIR `!kgen.variant`). The public API and
# the pack-driven protocol bodies follow upstream's `utils/variant.mojo`.
#
# The template serves every instance. Each storage operation selects the
# alternative `_get_type_index[T, *Self.Ts]()` names, which the elaborator
# closes per instance; a `T` the pack lacks fails the instantiation with
# upstream's "Type does not exist in Variant.", as `Self._check[T]()` does
# for each public operation.
from std.reflection.type_info import _unqualified_type_name
from std.range import range
from std.hash.hasher import Hasher
from std.os import abort
from std.format.repr import repr

comptime _InvalidTypeIndex: Int = -1


@inline(.always)
def _get_type_index[T: AnyType, *Ts: AnyType]() -> Int:
    comptime for i in range(Ts.length):
        comptime if Ts[i] == T:
            return i
    return _InvalidTypeIndex


struct Variant[*Ts: AnyType](
    Copyable where Ts.all_conforms_to[Copyable](),
    Deinitable where Ts.all_conforms_to[Deinitable](),
    Equatable where Ts.all_conforms_to[Equatable](),
    Hashable where Ts.all_conforms_to[Hashable](),
    ImplicitlyCopyable where Ts.all_conforms_to[ImplicitlyCopyable](),
    Movable where Ts.all_conforms_to[Movable](),
    Writable where Ts.all_conforms_to[Writable](),
):
    comptime _InteriorOrigin[origin: Origin] = origin._get_owned_interior[
        "value"
    ]

    var _storage: __VariantStorage[*Self.Ts]

    @staticmethod
    def _check[T: AnyType]():
        comptime idx = _get_type_index[T, *Self.Ts]()
        comptime assert (
            idx != _InvalidTypeIndex
        ), "Type does not exist in Variant."

    @implicit
    def __init__[T: Movable](out self, var value: T):
        Self._check[T]()
        self._storage = __VariantStorage[*Self.Ts](value^)

    def __init__[T: AnyType, //, F: def() -> T](out self, *, init_with: F):
        Self._check[T]()
        self._storage = __VariantStorage[*Self.Ts](init_with=init_with)

    @inline(.always)
    def __getitem_param__[
        T: AnyType
    ](ref self) -> ref[Self._InteriorOrigin[origin_of(self)]] T:
        Self._check[T]()
        if not self._storage.isa[T]():
            abort("get: wrong variant type")
        return self._storage[T]

    @inline(.always)
    def __eq__(self, other: Self) -> Bool where Self.Ts.all_conforms_to[Equatable]():
        comptime for i in range(Self.Ts.length):
            comptime T = Self.Ts[i]
            if self._storage.isa[T]():
                if not other._storage.isa[T]():
                    return False
                return self._storage.unsafe_get[T]() == other._storage.unsafe_get[T]()
        return False

    @inline(.always)
    def __ne__(self, other: Self) -> Bool where Self.Ts.all_conforms_to[Equatable]():
        return not (self == other)

    def __hash__[H: Hasher](self, mut hasher: H) where Self.Ts.all_conforms_to[Hashable]():
        comptime for i in range(Self.Ts.length):
            comptime T = Self.Ts[i]
            if self._storage.isa[T]():
                hasher.update(UInt8(i))
                hasher.update(self._storage.unsafe_get[T]())
                return

    @inline(.never)
    def write_to(self, mut writer: Some[Writer]) where Self.Ts.all_conforms_to[Writable]():
        comptime for i in range(Self.Ts.length):
            comptime T = Self.Ts[i]
            if self._storage.isa[T]():
                writer.write(self._storage.unsafe_get[T]())
                return

    @inline(.never)
    def write_repr_to(self, mut writer: Some[Writer]) where Self.Ts.all_conforms_to[Writable]():
        writer.write("Variant[")
        comptime for i in range(Self.Ts.length):
            comptime T = Self.Ts[i]
            comptime if i > 0:
                writer.write(", ")
            writer.write(_unqualified_type_name[T]())
        writer.write("](")
        comptime for i in range(Self.Ts.length):
            comptime T = Self.Ts[i]
            if self._storage.isa[T]():
                writer.write(repr(self._storage.unsafe_get[T]()))
        writer.write(")")

    @inline(.always)
    def unwrap[T: Movable](deinit self) -> T:
        Self._check[T]()
        if not self.isa[T]():
            abort("taking the wrong type!")
        return self._storage.unwrap[T]()

    @inline(.always)
    def unsafe_unwrap[T: Movable](deinit self) -> T:
        Self._check[T]()
        return self._storage.unwrap[T]()

    @inline(.always)
    def replace[Tin: Movable & Deinitable, Tout: Movable](mut self, var value: Tin) -> Tout:
        Self._check[Tin]()
        if not self.isa[Tout]():
            abort("taking out the wrong type!")
        return self.unsafe_replace[Tin, Tout](value^)

    @inline(.always)
    def unsafe_replace[Tin: Movable, Tout: Movable](mut self, var value: Tin) -> Tout:
        Self._check[Tin]()
        var x = self^.unsafe_unwrap[Tout]()
        self = Self(value^)
        return x^

    def set[T: Movable](mut self, var value: T) where Self.Ts.all_conforms_to[Deinitable]():
        Self._check[T]()
        self = Self(value^)

    def set[T: AnyType, //, F: def() -> T](
        mut self, *, init_with: F
    ) where Self.Ts.all_conforms_to[Deinitable]():
        Self._check[T]()
        self = Self(init_with=init_with)

    def isa[T: AnyType](self) -> Bool:
        Self._check[T]()
        return self._storage.isa[T]()

    def unsafe_get[
        T: AnyType
    ](ref self) -> ref[Self._InteriorOrigin[origin_of(self)]] T:
        Self._check[T]()
        return self._storage[T]

    @staticmethod
    def is_type_supported[T: Movable]() -> Bool:
        return Self.Ts.contains[T]()

    def deinit_with[T: AnyType, F: def(var T)](deinit self, deinit_func: F, /):
        Self._check[T]()
        if not self._storage.isa[T]():
            abort("Variant.deinit_with: wrong variant type")
        deinit_func(self._storage.unwrap[T]())
