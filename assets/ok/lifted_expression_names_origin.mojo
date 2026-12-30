# A compile-time expression, and an evaluated default, may name an origin
# parameter of the declaration around it, or of its struct.


def width[T: AnyType]() -> Int:
    return 7


struct Buf[n: Int](TrivialRegisterPassable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x * Self.n


def in_body[o: Origin](x: Span[Int, o]) -> Int:
    comptime w = width[Span[Int, o]]()
    comptime sizes = [w, w + 1, 9]
    var s = 0
    comptime for i in range(3):
        comptime e = sizes[i]
        s += e
    comptime if width[Pointer[Int, o]]() == 7:
        s += 100
    comptime assert w == 7, String("w is ") + String(w)
    return s + len(x)


def in_closure[o: Origin, k: Int](x: Span[Int, o]) -> Int:
    def inner() -> Int:
        comptime if width[Span[Int, o]]() + k > 8:
            return 5
        return 6

    return inner()


def over_value[c: Span[Int, _]]() -> Int:
    def inner() -> Int:
        var s = 0
        comptime for i in range(len(c)):
            s += c[i]
        return s

    comptime if len(c) > 2:
        return inner()
    return -inner()


def in_default[
    o: Origin
](x: Span[Int, o], y: Int = width[Span[Int, o]]() + 1) -> Int:
    return len(x) + y


def in_result[o: Origin](x: Span[Int, o]) -> Buf[width[Span[Int, o]]() + 1]:
    return Buf[width[Span[Int, o]]() + 1](len(x))


struct View[mut: Bool, //, o: Origin[mut=mut], n: Int](TrivialRegisterPassable):
    var x: Int

    def __init__(out self):
        self.x = Self.n

    def grow(self, by: Int = width[Self]() + Self.n) -> Int:
        return self.x + by

    def is_mut(self, m: Bool = Self.mut) -> Bool:
        return m


trait Wide:
    def wide[
        o: Origin
    ](self, x: Span[Int, o], k: Int = width[Span[Int, o]]() + 1) -> Int:
        ...


@fieldwise_init
struct Scaled(TrivialRegisterPassable, Wide):
    var v: Int

    def wide[
        o: Origin
    ](self, x: Span[Int, o], k: Int = width[Span[Int, o]]() + 2) -> Int:
        return self.v * k


def through_bound[T: Wide, o: Origin](t: T, x: Span[Int, o]) -> Int:
    return t.wide(x)


def main():
    var a = [1, 2, 3]
    print(in_body(Span(a)))
    print(in_closure[k=2](Span(a)), in_closure[k=1](Span(a)))
    print(over_value[[1, 2, 3]](), over_value[[4, 5]]())
    print(in_default(Span(a)), in_default(Span(a), 2))
    print(in_result(Span(a)).x)
    var v = View[origin_of(a), 3]()
    print(v.grow(), v.grow(4), v.is_mut())
    print(Scaled(2).wide(Span(a)), through_bound(Scaled(2), Span(a)))
