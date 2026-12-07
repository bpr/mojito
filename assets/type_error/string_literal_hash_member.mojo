# expect: has no method '__hash__'
# Upstream's `StringLiteral` is not `Hashable` and declares no `__hash__`:
# `hash("abc")` hashes the `String` the literal materializes to, but the
# literal itself has no member to call.
from std.hash.hasher import DefaultHasher


def main():
    var h = DefaultHasher()
    "abc".__hash__(h)
    print(h^.finish())
