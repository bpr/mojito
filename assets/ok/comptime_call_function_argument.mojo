# A compile-time call of a callee with a callable compile-time parameter, or
# with a function-typed run-time parameter, is the callee's application to
# the function's symbol, as at the pin: in a parameter argument, a parameter
# default, and a type argument.
@fieldwise_init
struct W(Copyable, ImplicitlyCopyable):
    var v: Int


def inc(x: Int) -> Int:
    return x + 1


def dbl(x: Int) -> Int:
    return x * 2


def mk[f: def(Int) thin -> Int](x: Int) -> W:
    return W(f(x))


def twice[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(f(x))


def ap(f: def(Int) thin -> Int, x: Int) -> W:
    return W(f(x))


def chain(f: def(Int) thin -> Int, g: def(Int) thin -> Int, x: Int) -> Int:
    return g(f(x))


def ap_or_inc(x: Int, f: def(Int) thin -> Int = inc) -> Int:
    return f(x)


struct S:
    @staticmethod
    def app[f: def(Int) thin -> Int](x: Int) -> Int:
        return f(x)


def show[w: W]():
    print(w.v)


def show_int[n: Int]():
    print(n)


def defaulted[n: Int = mk[inc](4).v]():
    print(n)


def lanes[n: Int]() -> SIMD[DType.int32, chain(inc, inc, n)]:
    return SIMD[DType.int32, chain(inc, inc, n)](1)


def main():
    show[mk[inc](4)]()
    show[ap(dbl, 4)]()
    comptime k = twice[inc](3)
    show_int[k]()
    show_int[twice[dbl](10)]()
    show_int[chain(inc, dbl, 4)]()
    show_int[chain(dbl, inc, 4)]()
    show_int[ap_or_inc(4)]()
    show_int[S.app[dbl](7)]()
    defaulted()
    print(len(lanes[2]()))
