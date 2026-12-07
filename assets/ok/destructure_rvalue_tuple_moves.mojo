# An owned rvalue tuple gives its elements up to a destructuring target, as
# on the pin: no element is copied, a `Movable` type that is not `Copyable`
# destructures, a discarded element is destroyed at the statement, and a
# nested level binding a `ref` keeps its tuple alive and copies the rest.
struct Token(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("del", self.v)


struct Loud(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        print("copy", copy.v)
        self.v = copy.v

    def __deinit__(deinit self):
        print("del loud", self.v)


def swap_pair[T: Movable](var a: T, var b: T) -> Tuple[T, T]:
    var (x, y) = (a^, b^)
    return (y^, x^)


def make() -> Tuple[Token, Tuple[Token, Token]]:
    return (Token(3), (Token(4), Token(5)))


def main():
    var a = Token(1)
    var b = Token(2)
    var (x, y) = (a^, b^)
    print(x.v, y.v)
    var (p, q) = swap_pair(Token(10), Token(20))
    print(p.v, q.v)
    var (r, (s, _)) = make()
    print(r.v, s.v)
    var t = Token(0)
    _, t = (Token(6), Token(7))
    print(t.v)
    var c = Loud(8)
    var d = Loud(9)
    var (e, f) = (c^, d^)
    print(e.v, f.v)
    (var g, (ref h, var i)) = (Loud(11), (Loud(12), Loud(13)))
    print(g.v, h.v)
    print(i.v)
    print("end")
