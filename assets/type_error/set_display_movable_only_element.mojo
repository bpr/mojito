# expect: violated constraint
# A set display is `Set`'s `__set_literal__` constructor call, which borrows
# its elements and copies each into the set, so its `where` clause requires a
# `Copyable` element: a display of a `Movable`-only element is rejected at the
# display, as the pin finds no viable constructor.
from std.collections import Set
from std.hash import Hasher


@fieldwise_init
struct M(Equatable, Hashable, Movable):
    var v: Int

    def __hash__(self, mut hasher: Some[Hasher]):
        self.v.__hash__(hasher)

    def __eq__(self, other: Self) -> Bool:
        return self.v == other.v


def main():
    var s: Set[M] = {M(1), M(2)}
    print(len(s))
