# A compile-time parameter's type reads its own list's sibling binders:
# `c: Span[Scalar[dtype], o]` beside `o: Origin[mut=m]` is `Span[m, …, o]`
# in the body, as a run-time parameter's is, and a forwarding call
# (`last[c](x)`) passes `m` on. A bare `o: Origin`'s `mut` is its own
# inferred parameter, bound with `o` from the argument. A list display at
# `Span[Scalar[dtype], _]` from a generic body, and a `Span` over a
# display, bind the parameter's `mut=` from the value they build, and a
# compile-time `len(c)` in a body that reads `m` elaborates.
def last[
    dtype: DType,
    m: Bool,
    o: Origin[mut=m],
    //,
    c: Span[Scalar[dtype], o],
](x: Scalar[dtype]) -> Scalar[dtype]:
    comptime n = len(c)
    return x + c[n - 1]


def forwarded[
    dtype: DType,
    m: Bool,
    o: Origin[mut=m],
    //,
    c: Span[Scalar[dtype], o],
](x: Scalar[dtype]) -> Scalar[dtype]:
    return last[c](x)


def poly[dtype: DType, //, coefficients: Span[Scalar[dtype], _]](x: Scalar[dtype]) -> Scalar[dtype]:
    comptime n = len(coefficients)
    return x * coefficients[n - 1]


def caller[dtype: DType, //](x: Scalar[dtype]) -> Scalar[dtype]:
    return poly[[Scalar[dtype](3.0), -2.0]](x)


def inferred[c: Span[Int, _]](x: Int) -> Int:
    return x + len(c)


def mutable[c: Span[Int, _]]() -> Bool:
    return c.mut


def bare[o: Origin](s: Span[Int, o]) -> Int:
    return len(s) + s[0]


comptime floats: List[Float64] = [1.0, 2.0, 3.0]
comptime more: List[Float64] = [4.0, 5.0]
comptime ints: List[Int] = [1, 2, 3]


def main():
    print(last[Span(floats)](Float64(1)), forwarded[Span(more)](Float64(2)))
    print(caller(Float64(2)), caller(Float32(1)))
    print(inferred[Span(ints)](1), inferred[[1, 2, 3, 4]](1))
    print(mutable[Span([4, 5, 6])](), mutable[Span(ints)]())
    var xs: List[Int] = [7, 8]
    print(bare(Span(xs)))
