# A construction at a contextual type is that type's `__init__` with every
# struct parameter bound before an argument is checked, so a display argument
# at a `Self.T` slot is built at the bound type rather than its default. Set
# displays, and displays and initializer lists at a struct with an origin
# argument, construct through the contextual instance.
from std.collections import Set


struct OBag[T: Copyable, o: ImmOrigin](Movable):
    var n: Int

    def __init__(
        out self, var *elems: Self.T, __list_literal__: NoneType = None
    ):
        self.n = len(elems)


@fieldwise_init
struct P[T: Copyable & Deinitable, o: ImmOrigin](Movable):
    var a: Self.T
    var b: Int


def main():
    var s: Set[List[Int]] = {[1, 2], [3]}
    print(len(s))
    var t: Set[Set[Int]] = {{1, 2}, {3}}
    print(len(t))
    var x = 1
    var bag: OBag[List[Int], origin_of(x)] = [[1, 2], [3]]
    print(bag.n)
    var p: P[List[Int], origin_of(x)] = {[1, 2], 5}
    print(len(p.a), p.b)
    var q: P[List[Int], origin_of(x)] = {a=[1, 2, 3], b=6}
    print(len(q.a), q.b)
