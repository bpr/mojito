# A call through a function value places its keyword arguments and builds
# the `**kwargs` collector by the value's function type: a function
# parameter, a compile-time one, a `def(...)` bound, generic or not, a
# callable struct, and a closure, each forwarding a collector as it is.
def count(var **options: Int) -> Int:
    return len(options)


def lead(a: Int, var **options: Int) raises -> Int:
    if a == 0:
        raise Error("zero")
    return a * 10 + len(options)


def sub(a: Int, b: Int) -> Int:
    return a - b


def tally[T: Copyable & Deinitable](a: T, var **kw: T) -> Int:
    return len(kw)


def held() -> Int:
    var callback: def(var **options: Int) thin -> Int = count
    return callback(first=1, second=2) * 10 + callback()


def passed(
    f: def(a: Int, var **options: Int) raises thin -> Int
) raises -> Int:
    return f(1, x=2) + f(y=3, a=4) + f(5)


def named(f: def(a: Int, b: Int) thin -> Int) -> Int:
    return f(1, b=2) + f(b=3, a=10)


def relayed(f: def(var **options: Int) thin -> Int, var **kw: Int) -> Int:
    return f(**kw^)


def compile_time[f: def(var **options: Int) thin -> Int]() -> Int:
    return f(p=1)


def bound[F: def(var **options: Int) -> Int](f: F) -> Int:
    return f(p=1, q=2, r=3) * 10 + f()


def bound_named[F: def(a: Int, b: Int) -> Int](f: F) -> Int:
    return f(1, b=2) + f(b=3, a=10)


def bound_generic[
    F: def[T: Copyable & Deinitable](a: T, var **kw: T) -> Int
](f: F) -> Int:
    return f(a=1, b=2) + f(String("y"), s=String("x"), t="z") + f(2.5)


struct Scaled(Movable, def(k: Int, var **kw: Int) -> Int):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __call__(self, k: Int, var **kw: Int) -> Int:
        return self.n * k + len(kw)


def scaled[F: def(k: Int, var **kw: Int) -> Int](f: F) -> Int:
    return f(k=2, z=1) + f(1)


def main() raises:
    print(held(), passed(lead), named(sub), relayed(count, a=1))
    print(compile_time[count](), bound(count), bound_named(sub))
    print(bound_generic(tally), scaled(Scaled(7)))
    try:
        print(passed(lead) + lead(0, z=1))
    except e:
        print(e)
    var base = 5

    def shifted(a: Int, b: Int) {var base} -> Int:
        return a - b + base

    def based(var **kw: Int) {var base} -> Int:
        return base + len(kw)

    print(bound_named(shifted), bound(based), based(z=1))
