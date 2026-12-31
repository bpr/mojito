# A function bound to a compile-time parameter is a value of its own function
# type. A parameter's bracket binds a generic one, a struct's arguments solve a
# callable parameter from it, and one over an open parameter is a constant too.


def inc(x: Int) -> Int:
    return x + 1


def dec(x: Int) -> Int:
    return x - 1


def add[n: Int](x: Int) -> Int:
    return x + n


def same[T: Copyable & Deinitable](x: T) -> T:
    return x.copy()


def show[T: Writable](x: T):
    print("show", x)


def call[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


def infer[T: AnyType, //, f: def(Int) thin -> T](x: Int) -> T:
    return f(x)


def bind_generic[f: def[T: Writable](T) thin -> None]():
    var g = f[Int]
    g(1)
    comptime h = f[Bool]
    h(True)


struct Applied[
    T: Copyable & Deinitable & Writable, f: def(T) thin -> T = same[T]
](Copyable):
    var v: Self.T

    def __init__(out self, v: Self.T):
        self.v = v.copy()

    def go(self) -> Self.T:
        return Self.f(self.v)


def solve[
    T: Copyable & Deinitable & Writable, //, f: def(T) thin -> T
](s: Applied[T, f]):
    print(s.go())


struct Shifted[n: Int, f: def(Int) thin -> Int = add[n]](Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def go(self) -> Int:
        return Self.f(self.v)


def scaled[n: Int, //, f: def(Int) thin -> Int](s: Shifted[n, f]) -> Int:
    return s.go() * n


def over_a_parameter[k: Int]() -> Int:
    return scaled(Shifted[k + 1](10)) + scaled(Shifted[k, add[k + 2]](20))


def local_constants[k: Int]() -> Int:
    comptime closed = add[4]
    comptime open = add[k + 1]
    comptime alias_of_open = open
    var held = open
    return (
        call[closed](0)
        + call[open](0) * 10
        + alias_of_open(0) * 100
        + held(0) * 1000
    )


def conditional[up: Bool, k: Int]() -> Int:
    comptime chosen = inc if up else add[k]
    return infer[chosen](10) + call[inc if up else dec](100)


def main():
    bind_generic[show]()
    solve(Applied[Int, dec](4))
    solve(Applied[Int](7))
    print(scaled(Shifted[2](5)), scaled(Shifted[2, inc](5)))
    print(over_a_parameter[3]())
    print(local_constants[1](), local_constants[2]())
    print(conditional[True, 5](), conditional[False, 5]())
