# A parameter default is checked where its signature registers, after every
# declaration it names, wherever declared: a function's, an initializer's, a
# method's, a requirement's, and a trait default's each call `g` or construct
# a struct declared below them. A default may call an overload set that a
# later default completes, and construct a conformer of its own trait.


def main():
    print(f(), S().m(), S(2).v)
    print(pick(), pick("a"))
    print(A().f(), through(A()), A().h())


def f(x: Int = g() + 1) -> Int:
    return x


struct S:
    var v: Int

    def __init__(out self, v: Int = g()):
        self.v = v

    def m(self, k: Int = g() * 2) -> Int:
        return k + self.v


def pick(x: Int = over("q")) -> Int:
    return x


def pick(s: String, k: Int = over(1)) -> Int:
    return k


trait T:
    def f(self, n: A = A(4)) -> Int:
        ...

    def g(self, n: B = B()) -> Int:
        return n.v

    def h(self, k: Int = g() * 3) -> Int:
        return k


struct A(Copyable, Movable, T):
    var v: Int

    def __init__(out self, v: Int = base()):
        self.v = v

    def f(self, n: A = A(5)) -> Int:
        return n.v


struct B(Copyable, Movable):
    var v: Int

    def __init__(out self, a: A = A(9)):
        self.v = a.v


def through[X: T](x: X) -> Int:
    return x.f() * 100 + x.g()


def g() -> Int:
    return 7


def over(x: Int) -> Int:
    return x


def over(x: String) -> Int:
    return 40


def base() -> Int:
    return 1
