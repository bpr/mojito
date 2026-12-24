# A function taking `*args` is a value like any other: a call through a
# local, or through an element of a list of functions, gathers the arguments
# its type's collector takes, owned for a `var *xs`.


@fieldwise_init
struct Loud(Copyable):
    var n: Int

    def __deinit__(deinit self):
        print("del", self.n)


struct Base(Copyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def add(self, *xs: Int) -> Int:
        return self.n + len(xs)

    @staticmethod
    def count(*xs: Int) -> Int:
        return len(xs)


def total(*xs: Int) -> Int:
    var t = 0
    for x in xs:
        t += x
    return t


def count(*xs: Int) -> Int:
    return len(xs)


def joined(*xs: String) -> Int:
    var n = 0
    for x in xs:
        n += x.byte_length()
    return n


def own(var *xs: Loud) -> Int:
    var t = 0
    for x in xs:
        t += x.n
    return t


def scale(a: Int, *xs: Int, by: Int) -> Int:
    var t = a
    for x in xs:
        t += x * by
    return t


def spread(a: Int, *xs: Int, by: Int) -> Int:
    return a * 100 + len(xs) * 10 + by


def use(x: Int = 3, *rest: Int, k: Int = 7) -> Int:
    return x * 100 + len(rest) * 10 + k


def both(*xs: String, var **kw: Int) raises -> Int:
    if len(xs) == 0:
        raise Error("none")
    return len(xs) * 10 + len(kw)


def of[T: Copyable](*xs: T) -> Int:
    return len(xs)


def held() -> Int:
    var f = total
    return f(1, 2, 3)


def assigned() -> Int:
    var f = total
    f = count
    return f(4, 5)


def borrowed():
    var f = joined
    var a = String("abc")
    print(f(a, String("de")), f(), f("literal"), a)


def owned():
    var f = own
    var a = Loud(1)
    print(f(a^, Loud(2)))


def keywords():
    var f = scale
    print(f(1, 2, 3, by=4), f(5, by=6), f(by=2, a=1))


def defaults():
    var f = use
    print(f(), f(1), f(1, 2, 3), f(k=1), f(2, 4, k=9))


def caught():
    var f = both
    try:
        print(f("a", "b", p=1), f("a"))
        print(f(q=2))
    except e:
        print("caught", e)


def members():
    var f = Base.count
    var g = Base.add
    print(f(1, 2), g(Base(10), 1, 2, 3))


def generic():
    var f = of[String]
    print(f("a", "b"))


def chosen():
    var fs = [total, count]
    var gs = [scale, spread]
    for i in range(2):
        print(fs[i](5, 6), fs[i](), gs[i](1, 2, 3, by=4))


def closures():
    var k = 10

    def add(var *xs: String) {var k} -> Int:
        var t = k
        for x in xs:
            t += x.byte_length()
        return t

    var s = String("abcd")
    print(add(s, "x"), add(), add(s^))


def main():
    print(held(), assigned())
    borrowed()
    owned()
    keywords()
    defaults()
    caught()
    members()
    generic()
    chosen()
    closures()
