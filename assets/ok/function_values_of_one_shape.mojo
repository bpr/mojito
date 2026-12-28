# Function types that differ in their arguments' names, passing kinds, or
# defaults alone are distinct, and share the code of one instance.


def use(x: Int = 3, y: Int = 5) -> Int:
    return x * 10 + y


def times(x: Int = 4, y: Int = 6) -> Int:
    return x * y


def required(x: Int, y: Int) -> Int:
    return x - y


def renamed(a: Int, b: Int) -> Int:
    return a + b


def positional(x: Int, y: Int, /) -> Int:
    return x * 100 + y


def keyword(*, x: Int, y: Int) -> Int:
    return x * 1000 + y


def pick[N: Int](x: Int = N) -> Int:
    return x


def doubled[M: Int]() -> Int:
    var f = [pick[M * 2]]
    return f[0]()


def inc(v: Int) -> Int:
    return v + 1


def is_trivial[T: AnyType](v: T) -> Bool:
    comptime if conforms_to(T, TrivialRegisterPassable):
        return True
    else:
        return False


def check(f: def(Int) thin -> Int) -> Bool:
    return is_trivial(f)


def main():
    var a = [use]
    var b = [times]
    print(a[0](), b[0](), a[0](1), b[0](y=2))

    var c = [required]
    var d = [renamed]
    print(c[0](7, 2), d[0](7, 2))

    var e = [positional]
    var f = [keyword]
    print(e[0](1, 2), f[0](y=1, x=2))

    var g: def(Int, Int) thin -> Int = use
    var h = [g]
    print(h[0](1, 2))

    print(doubled[3](), doubled[4]())

    var i = inc
    print(check(inc), is_trivial(i))
