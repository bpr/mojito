# Upstream's raw-bytes hashing entry points: `hash_bytes` over an
# `ImmSpan[Byte, _]` agrees with hashing the String those bytes spell, and
# `hash_seeded_bytes` with `hash_seeded`.
from std.hash._ahash import U256, hash_seeded, hash_seeded_bytes

def main():
    var s = String("hello")
    print(hash_bytes(s.as_bytes()))
    print(hash_bytes(s.as_bytes()) == hash(s))
    print(hash_seeded_bytes(s.as_bytes(), U256(1, 2, 3, 4)))
    print(hash_seeded_bytes(s.as_bytes(), U256(1, 2, 3, 4)) == hash_seeded(s, U256(1, 2, 3, 4)))
