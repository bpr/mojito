# A set display is its type's `__set_literal__` constructor call, which binds
# each element by that constructor's convention. Std `Set`'s read collector
# borrows the elements: a temporary element dies once the set is built, a local
# that is not `ImplicitlyCopyable` stays usable, with or without a contextual
# type. A brace display at any struct declaring a `__set_literal__`
# initializer, `{}` included, selects it over a plain variadic one.
from std.collections import Set
from std.hash import Hasher


struct Token(Copyable, Equatable, Hashable, Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __init__(out self, *, copy: Self):
        self.id = copy.id
        print("copy", copy.id)

    def __deinit__(deinit self):
        print("del", self.id)

    def __hash__(self, mut hasher: Some[Hasher]):
        self.id.__hash__(hasher)

    def __eq__(self, other: Self) -> Bool:
        return self.id == other.id


struct V(Movable):
    var n: Int

    def __init__(out self, *xs: Int, __set_literal__: NoneType):
        self.n = len(xs)
        print("set literal", self.n)

    def __init__(out self, *xs: Int):
        self.n = len(xs)
        print("plain", self.n)


def size(s: Set[Token]) -> Int:
    return len(s)


def main():
    var s: Set[Token] = {Token(5), Token(5)}
    print("built", len(s))
    var x = Token(1)
    var y = Token(1)
    var t: Set[Token] = {x, y}
    print("borrowed", len(t), x.id, y.id)
    var u = {x, y}
    print("uncontextualized", len(u), x.id, y.id)
    print("argument", size({x, Token(2)}))
    var v: V = {1, 2, 3}
    var w: V = {}
    print(v.n, w.n)
