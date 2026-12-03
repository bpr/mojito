# Every binder typed by an `Origin` that leaves its `_mlir_origin` unbound
# declares upstream's implicit `_mlir_origin` binder just ahead of it, and a
# bare `Origin` its implicit `mut` too: `ImmOrigin`, `Origin`, and
# `Origin[mut=m]` binders, a parameter's hole over an alias-typed binder,
# and a parameter leaving a struct's own raw binder unbound.
from std.origin import _lit_origin_type_of_mut
from std.reflection import reflect

comptime O = Origin


struct S[o: ImmOrigin]:
    def __init__(out self):
        pass


struct U[o: ImmOrigin, T: AnyType]:
    def __init__(out self):
        pass


struct W[o: Origin]:
    def __init__(out self):
        pass


struct M[m: Bool, //, o: Origin[mut=m]]:
    def __init__(out self):
        pass


struct B[T: AnyType, o: O]:
    def __init__(out self):
        pass

    def m(self) -> Bool:
        return Self.o.mut


def hole(b: B[Int, _]) -> Bool:
    return b.m()


struct P[mut: Bool, _mlir_origin: _lit_origin_type_of_mut[mut], //, n: Int]:
    def __init__(out self):
        pass

    def __init__(
        v: P[_], out self: P[mut=False, _mlir_origin=v._mlir_origin, n=v.n + 1]
    ):
        pass


def main():
    var x = 1
    print(reflect[type_of(S[origin_of(x)]())].name())
    print(reflect[type_of(U[origin_of(x), Int]())].name())
    print(reflect[type_of(W[origin_of(x)]())].name())
    print(reflect[type_of(M[origin_of(x)]())].name())
    print(hole(B[Int, origin_of(x)]()))
    var p = P[mut=True, _mlir_origin=origin_of(x)._mlir_origin, n=1]()
    var d = P(p)
    print(d.mut)
