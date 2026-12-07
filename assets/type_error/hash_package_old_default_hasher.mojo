# expect: no declaration named 'default_hasher'
# The pin's `std.hash` exports `DefaultHasher`; the deprecated
# `default_hasher` alias lives in `std.hash.hasher` alone.
from std.hash import default_hasher


def main():
    var h = default_hasher()
    h.update(1)
    print(h^.finish())
