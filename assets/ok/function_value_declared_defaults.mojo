# A function value's type holds the defaults of the function it was declared
# from: a call through the variable that leaves an argument out takes them,
# and names its keywords by them, whatever function was assigned later.


struct Owner(Copyable, Movable, Writable):
    var s: String

    def __init__(out self, s: String):
        self.s = s

    def write_to(self, mut w: Some[Writer]):
        w.write(self.s)


struct Box[T: Copyable & Defaultable & Writable & Deinitable](Copyable):
    var v: Self.T

    def __init__(out self, var v: Self.T):
        self.v = v^

    @staticmethod
    def mk(var x: Self.T = Self.T()) -> Self:
        return Self(x^)

    def show(self, var d: Self.T = Self.T(), tag: String = "a") -> String:
        return String(self.v) + "/" + String(d) + tag

    def other(self, var d: Self.T, tag: String = "b") -> String:
        return String(d) + "-" + String(self.v) + tag

    def via(self) -> String:
        var f = Self.show
        f = Self.other
        return f(self) + f(self, tag="c")


def first(r: Owner = Owner(String("first"))) -> String:
    return String(r)


def second(r: Owner = Owner(String("second"))) -> String:
    return String("2:") + String(r)


def use(x: Int = 3, y: Int = 5) -> Int:
    return x * 10 + y


def sub(a: Int, b: Int = 2) -> Int:
    return a - b


def plain(x: Int, y: Int) -> Int:
    return x + y


def times(x: Int = 3, y: Int = 5) -> Int:
    return x * y


def pick[N: Int](x: Int = N) -> Int:
    return x


def generic[M: Int]() -> Int:
    var f = pick[M]
    f = pick[M + 1]
    return f()


def nested[N: Int]() -> Int:
    def a(x: Int = N) -> Int:
        return x + 1

    def b(x: Int = N * 2) -> Int:
        return x + 100

    var f = a
    f = b
    var g = b
    g = a
    return f() * 1000 + g()


def conditional(c: Bool) -> Int:
    # Two functions of equal defaults have one type.
    var r = use if c else times
    return r() + r(y=0)


def looped(n: Int) raises -> Int:
    var r = use
    for i in range(n):
        try:
            r = sub
            if i == 1:
                raise Error("x")
        except:
            r = plain
    return r()


def annotated(f: def(Int, Int) thin -> Int) -> Int:
    var g = f
    g = use
    return g(1, 2)


def main() raises:
    var g = first
    print(g())
    g = second
    print(g(), g(Owner(String("third"))))
    var r = use
    print(r(), r(1), r(y=7), r(y=1, x=2))
    r = sub
    print(r(), r(1), r(y=7), r(y=1, x=2))
    r = plain
    print(r(), r(x=1))
    print(conditional(True), conditional(False))
    print(looped(0), looped(1), looped(2))
    print(annotated(use), annotated(plain))
    print(generic[7](), nested[3](), nested[5]())
    print(Box[Int].mk().v)
    var mk = Box[Int].mk
    print(mk().v)
    var s = Box[String].show
    var b = Box(String("q"))
    print(s(b), s(b, String("w")), s(b, tag="z"))
    s = Box[String].other
    print(s(b), s(b, String("w")), s(b, tag="z"))
    print(b.via())
    var fs = [use]
    fs[0] = sub
    print(fs[0](), fs[0](9))
    var l = lambda (x: Int = 6) -> Int: x + 1
    print(l())
