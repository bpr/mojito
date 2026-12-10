# A list display at an `Array` type, or one with no context, is the call of
# `Array`'s literal constructor, `Array[T, n](a, b, __list_literal__=None)`:
# an uncontextualized display merges its elements' types first, the
# instance the context spells binds `T` before the elements do, and the
# call's positional count binds the constructor's own `__literal_size__`.
struct M(Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


struct S[n: Int](Movable):
    var x: Int

    def __init__[
        *, __literal_size__: Int
    ](
        out self: S[__literal_size__],
        var *elems: Int,
        __list_literal__: NoneType,
    ):
        self.x = __literal_size__ * 100 + elems[0]


def take(var a: Array[Int, 3]) -> Int:
    return a[0] + a[2]


def pick(a: Array[Int, 2]) -> Int:
    return 2


def pick(a: Array[Int, 3]) -> Int:
    return 3


def total(a: Array[Float64, 2]) -> Float64:
    return a[0] + a[1]


def main():
    var a = [1, 2, 3]
    print(len(a), a[0], a[2])
    var b: Array[Float64, 2] = [1, 2.5]
    print(b[0], b[1])
    print(take([4, 5, 6]))
    var s = String("x")
    var c = [s, String("y")]
    print(c[0], c[1], s)
    var d = [M(1), M(2)]
    print(d[1].x)
    var e = [[1, 2], [3, 4]]
    print(e[1][0])
    var g: Array[List[Int], 2] = [[1], []]
    print(len(g[0]), len(g[1]))

    var m = [Int8(1), 2]
    var n = [2, Int8(1)]
    print(m[1], n[1])

    var t = Array[Int8, 2](2, 3, __list_literal__=None)
    print(t[0])
    var u = Array[Float64, 2](1, 2.5, __list_literal__=None)
    print(u[0], u[1])

    var v = S(7, 8, __list_literal__=None)
    print(v.x, v.n)
    var w: S[3] = [4, 5, 6]
    print(w.x, w.n)

    print(pick([1, 2, 3]), pick([1, 2]), total([1, 2]))
