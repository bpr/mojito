# Upstream's `std/hash/hasher.mojo`: the `Hasher` and `HasherBuilder` traits,
# `DefaultHashBuilder`, and the default hasher aliases. The prelude does not
# export `Hasher`, as upstream's does not.
#
# `Hasher`'s requirement set is Mojito's (R25, R1125): `__init__`,
# `_update_with_bytes`, and `update` over a `Hashable` value stand where
# upstream requires `update(mut self, value: ImmSpan[Byte, _])` and a
# `Defaultable` bound.
# `_update_with_simd` infers its vector's dtype and width per call, as
# upstream's `SIMD[_, _]` does: one template serves every hashed scalar and
# vector type. `SIMD.__hash__` (`std.simd`) calls it with `-0.0` folded,
# `Bool.__hash__` (`std.builtin.bool`) with `Scalar[DType.bool]`, and a
# `DType` leaf reaches it as `UInt8`.

from ._ahash import AHasher
from ._fnv1a import Fnv1a
from .hash import Hashable

comptime DefaultHasher = AHasher[SIMD[DType.uint64, 4](0)]
comptime DefaultComptimeHasher = Fnv1a


# The `HasherBuilder` that default-constructs its hasher: the default
# `S` of `Dict` and `Set`.
struct DefaultHashBuilder[H: Hasher & Defaultable & Deinitable](
    Defaultable, HasherBuilder, ImplicitlyCopyable
):
    comptime Hasher = Self.H

    # Written out until `Defaultable` supplies it (R1119).
    def __init__(out self):
        pass

    def build_hasher(self) -> Self.Hasher:
        return Self.H()


# A value that builds a fresh hasher per hashed value, holding whatever
# state (a seed) the hasher starts from. `Dict` and `Set` hash through one.
trait HasherBuilder:
    comptime Hasher: Hasher & Deinitable

    def build_hasher(self) -> Self.Hasher:
        ...

    def hash[T: Hashable](self, hashable: T) -> UInt64:
        var hasher = self.build_hasher()
        hashable.__hash__(hasher)
        return hasher.finish()


# Upstream's deprecated aliases, without their `@deprecated(use=...)`
# (R1925); the package does not re-export them.
comptime default_hasher = DefaultHasher
comptime default_comp_time_hasher = DefaultComptimeHasher


trait Hasher:
    def __init__(out self):
        ...

    def _update_with_bytes(mut self, data: Span[Byte, _]):
        ...

    def _update_with_simd(mut self, value: SIMD[_, _]):
        ...

    def update(mut self, value: Some[Hashable]):
        ...

    def finish(self) -> UInt64:
        ...
