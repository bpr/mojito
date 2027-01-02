# An operator reads a place operand once every operand is evaluated, whatever
# names the place: a local, a field, a `ref` binding, a reference result, or a
# `mut` parameter.
struct A(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("A", v)

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy A", self.v)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        print("move A", self.v)

    def __deinit__(deinit self):
        print("end A", self.v)


def n(v: Int) -> Int:
    print("n", v)
    return v


def inc(mut x: Int) -> Int:
    x += 1
    print("inc", x)
    return 10


def set(mut x: A) -> Int:
    x.v += 100
    print("set", x.v)
    return 3


def pick(ref x: Int) -> ref[x] Int:
    print("pick", x)
    return x


def mp(mut p: Int):
    print(p + inc(p))


struct G(Movable):
    var v: Int

    def __init__(out self):
        self.v = 5

    def get(ref self) -> ref[self.v] Int:
        print("get")
        return self.v


def f2(mut p: Float64) -> Float64:
    p += 1
    return 10


def sb(mut s: SIMD[DType.int64, 4]) -> SIMD[DType.int64, 4]:
    s += 1
    return s


def places():
    var v = 1
    print("-- local")
    print(v + inc(v))
    print("-- local right")
    print(inc(v) + v)
    ref r = v
    print("-- ref")
    print(r + inc(v))
    print("-- pick")
    print(pick(v) + inc(v))
    print("-- pick right")
    print(inc(v) + pick(v))
    print("-- paren")
    print((v) * inc(v))
    print("-- cmp")
    print(v < inc(v))
    var x = A(1)
    print("-- field")
    print(x.v + inc(x.v))
    print("-- field set")
    print(x.v + set(x))
    print("-- neg")
    print(-v + inc(v))
    print("-- nest")
    print(v + v * inc(v))
    print("-- walrus")
    print((v := 5) + inc(v))
    print("-- method")
    print(v.__add__(inc(v)))
    print("-- param"); mp(v)


def references():
    var v = 1
    var g = G()
    ref r = v
    print(r + inc(v), r < inc(v), r == inc(v), -r + inc(v), r ** inc(v) > 0)
    print(g.get() + inc(g.v), g.get() < inc(g.v))
    print(inc(v) + r, 0 < r < inc(v), r < r < inc(v))
    print((r if n(1) > 0 else g.v) + inc(v))
    print((r or 3) + inc(v), (r and v) + inc(v))
    var f = Float64(1)
    ref rf = f
    print(rf + f2(f), rf * f2(f))
    var l = [1, 2, 3]
    ref e = l[1]
    print(e + inc(l[1]))
    for ref k in l:
        print(k + inc(k))
    print([k + inc(v) for k in l])
    var t = (1, 2)
    ref a_ = t[0]
    ref b = t[1]
    print(a_ + inc(a_), a_ * b)
    var c = r
    print(c + inc(c), r + inc(c))
    var s = SIMD[DType.int64, 4](1)
    ref rs = s
    print(rs + sb(s), rs[n(1)] + Int64(inc(v)))


def main():
    places()
    references()
