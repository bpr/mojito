# Upstream's `std/hash/hash.mojo`: the `Hashable` trait, `hash()`, and
# `hash_bytes()`. The prelude exports all three, as upstream's does.
#
# A conformer that omits `__hash__` receives the reflective default: every
# field is fed to `hasher.update` in declaration order, and every field must
# be Hashable. The compiler synthesizes that body until the trait's own,
# which reads each field through `field_ref`, replaces it (R1481).

from .hasher import Hasher, default_hasher
from std.span import ImmSpan


trait Hashable:
    def __hash__(self, mut hasher: Some[Hasher]):
        ...


def hash[T: Hashable, //, HasherType: Hasher & Defaultable & Deinitable = default_hasher](
    hashable: T
) -> UInt64:
    var hasher = HasherType()
    hasher.update(hashable)
    return hasher.finish()


# Hashes `bytes` as a flat byte sequence, distinct from `hash()` over a
# `Span`, which hashes it element by element. Upstream's body calls
# `update(bytes)`, Mojito's `Hasher` the byte requirement (R25).
def hash_bytes[HasherType: Hasher & Defaultable & Deinitable = default_hasher](
    bytes: ImmSpan[Byte, _]
) -> UInt64:
    var hasher = HasherType()
    hasher._update_with_bytes(bytes)
    return hasher.finish()
