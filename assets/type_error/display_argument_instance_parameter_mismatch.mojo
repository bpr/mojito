# expect: no constructor overload matches
# A display argument at a `Self.T` slot is typed by the parameter the
# contextual instance binds: a string literal does not convert to the bound
# `List[Int]`, so no initializer of the origin-carrying struct matches.
struct OBag[T: Copyable, o: ImmOrigin](Movable):
    var n: Int

    def __init__(
        out self, var *elems: Self.T, __list_literal__: NoneType = None
    ):
        self.n = len(elems)


def main():
    var x = 1
    var bag: OBag[List[Int], origin_of(x)] = [[1, 2], "a"]
    print(bag.n)
