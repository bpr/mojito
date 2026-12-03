# A struct's origin binder typed by an alias of the unapplied `Origin`
# (`[o: O]`), or spelled with its raw sibling (`o: Origin[mut=m,
# _mlir_origin=r]`), declares the implicit `mut` and `_mlir_origin` binders
# just ahead of it, which every instance binds from its origin argument.
from std.origin import _lit_origin_type_of_mut
from std.reflection import reflect

comptime O = Origin


struct V[n: Int, //, o: O, k: Int]:
    var p: Int

    def __init__(out self):
        self.p = Self.k

    def m(self) -> Bool:
        return Self.o.mut


struct B[o: O]:
    var p: Int

    def __init__(out self):
        self.p = 7


struct S[
    m: Bool, r: _lit_origin_type_of_mut[m], //, o: Origin[mut=m, _mlir_origin=r]
]:
    var p: Int

    def __init__(out self):
        self.p = 4

    def mm(self) -> Bool:
        return Self.m


def take(x: B) -> Int:
    return x.p


def takem[o: O](x: B[o]) -> Bool:
    return o.mut


def main():
    var x = 1
    var v = V[n=2, origin_of(x), 3]()
    print(reflect[type_of(v)].name())
    print(v.p, v.m())
    var b = B[origin_of(x)]()
    print(take(b), takem(b))
    print(reflect[type_of(B[ImmOrigin(origin_of(x))]())].name())
    var s = S[origin_of(x)]()
    print(reflect[type_of(s)].name())
    print(s.p, s.mm())
