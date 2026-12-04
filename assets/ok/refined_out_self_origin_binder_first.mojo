# An initializer's refined `out self` binds every value argument it defines
# when an origin binder of its struct precedes it: the refinement is read
# position by position against the struct's argument binders, so `n` takes
# the refinement's value whichever side of the origin it is declared on.
# A declared result naming the argument's origin (`-> S[v.o, v.n + 1]`)
# binds that origin too, and an initializer's own origin binder solves from
# the struct's brackets or its own explicit list.
from std.origin import _lit_origin_type_of_mut


struct R3[o: ImmOrigin, n: Int]:
    var v: Int

    def __init__(v: Int, out self: R3[ImmStaticOrigin, n=5]):
        self.v = v


comptime A = R3[ImmStaticOrigin, 5]


struct R4[o: ImmOrigin, n: Int]:
    var v: Int

    def __init__[q: ImmOrigin](v: Int, out self: R4[q, n=5]):
        self.v = v


struct R[o: ImmOrigin, n: Int]:
    def __init__(out self):
        pass

    def __init__[q: ImmOrigin, k: Int](v: R[q, k], out self: R[q, n=k + 1]):
        pass


struct P[mut: Bool, _mlir_origin: _lit_origin_type_of_mut[mut], //, n: Int]:
    def __init__(out self):
        pass

    def __init__(
        v: Int,
        out self: P[mut=False, _mlir_origin=ImmStaticOrigin._mlir_origin, n=5],
    ):
        pass

    def __init__(
        v: P[_], out self: P[mut=False, _mlir_origin=v._mlir_origin, n=v.n + 1]
    ):
        pass


struct S[o: Origin, n: Int]:
    def __init__(out self):
        pass

    def __init__(v: S) -> S[v.o, v.n + 1]:
        return {}

    def m(self) -> Bool:
        return Self.o.mut


struct PM[mut: Bool, _mlir_origin: _lit_origin_type_of_mut[mut], //, n: Int]:
    def __init__(out self):
        pass

    def __init__(
        v: PM,
    ) -> PM[mut=v.mut, _mlir_origin=v._mlir_origin, n=v.n + 1]:
        return {}


def main():
    var r = R3(1)
    print(r.n, r.v)
    var s = R3[ImmStaticOrigin, 5](2)
    print(s.n, s.v)
    var a = A(3)
    print(a.n, a.v)
    var x = 1
    var t = R(R[origin_of(x), 3]())
    print(t.n)
    var p = P[mut=True, _mlir_origin=origin_of(x)._mlir_origin, n=1]()
    var d = P(p)
    print(d.n, d.mut)
    var e = P(1)
    print(e.n, e.mut)
    var f = S(S[origin_of(x), 2]())
    print(f.n, f.m())
    var g = S(S[ImmStaticOrigin, 2]())
    print(g.n, g.m())
    var h = PM(PM[mut=True, _mlir_origin=MutUntrackedOrigin._mlir_origin, n=2]())
    print(h.n, h.mut)
    var u: R4[origin_of(x), 5] = R4[origin_of(x), 5](4)
    print(u.n, u.v)
    var w: R4[origin_of(x), 5] = R4.__init__[origin_of(x)](5)
    print(w.n, w.v)
