# Hashing with customizable algorithms: the `Hasher` protocol hash
# algorithms implement, the `Hashable` protocol hashable types conform to,
# `hash()` and `hash_bytes()`, the `HasherBuilder` protocol hash
# collections build hashers through, and the default hashers
# (`DefaultHasher` for runtime hashing, `DefaultComptimeHasher` for
# compile-time hashing). The old snake_case aliases stay in `hasher.mojo`
# only, as at the pin.

from .hash import Hashable, hash, hash_bytes
from .hasher import (
    Hasher,
    HasherBuilder,
    DefaultHashBuilder,
    DefaultComptimeHasher,
    DefaultHasher,
)
