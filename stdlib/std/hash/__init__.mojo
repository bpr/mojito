# Hashing with customizable algorithms: the `Hasher` protocol hash
# algorithms implement, the `Hashable` protocol hashable types conform to,
# `hash()`, the `HasherBuilder` protocol hash collections build hashers
# through, and the default hashers (`DefaultHasher` for runtime hashing,
# `DefaultComptimeHasher` for compile-time hashing, each also under its old
# snake_case name).

from .hash import Hashable, hash
from .hasher import (
    Hasher,
    HasherBuilder,
    DefaultHashBuilder,
    DefaultComptimeHasher,
    DefaultHasher,
    default_comp_time_hasher,
    default_hasher,
)
