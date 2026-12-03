# A struct whose origin binder is spelled with its raw `_mlir_origin`
# sibling (`o: Origin[mut=m, _mlir_origin=r]`) declares the raw binder
# ahead of its origin, and both name `m`. A parameter leaving the origin
# unbound (`MySpan[Int, _]`, or a compile-time parameter of that type)
# binds `m`, then the raw binder, then the origin, and `m` is the one the
# origin decides, never the raw binder's.
from std.origin import _lit_origin_type_of_mut


struct MySpan[
    m: Bool,
    r: _lit_origin_type_of_mut[m],
    //,
    T: AnyType,
    o: Origin[mut=m, _mlir_origin=r],
](ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def is_mut(self) -> Bool:
        return Self.m

    def origin_is_mut(self) -> Bool:
        return Self.o.mut


def by_hole(s: MySpan[Int, _]) -> Bool:
    return s.is_mut()


def by_hole_origin(s: MySpan[Int, _]) -> Bool:
    return s.origin_is_mut()


def evaluate[
    dtype: DType, //, coefficients: MySpan[Scalar[dtype], _]
](x: Scalar[dtype]) -> Int:
    return coefficients.n


def main():
    var x = 1
    var s = MySpan[Int, origin_of(x)](3)
    print(by_hole(s), by_hole_origin(s))
    var t = MySpan[Int, ImmOrigin(origin_of(x))](4)
    print(by_hole(t), by_hole_origin(t))
    comptime c = MySpan[Float32, ImmutAnyOrigin](5)
    print(evaluate[c](Float32(1)), c.is_mut())
