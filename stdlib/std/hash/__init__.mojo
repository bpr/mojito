# Hashing with customizable algorithms: the `Hasher` protocol hash
# algorithms implement, the `Hashable` protocol hashable types conform to,
# `hash()` and `hash_bytes()`, the `HasherBuilder` protocol hash
# collections build hashers through, and the default hashers
# (`DefaultHasher` for runtime hashing, `DefaultComptimeHasher` for
# compile-time hashing, each also under its old snake_case name).

from .hash import Hashable, hash, hash_bytes
from .hasher import (
    Hasher,
    HasherBuilder,
    DefaultHashBuilder,
    DefaultComptimeHasher,
    DefaultHasher,
    default_comp_time_hasher,
    default_hasher,
)
