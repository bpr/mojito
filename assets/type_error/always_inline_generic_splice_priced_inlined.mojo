# expect: function instantiation of `gen` failed: constraint failed:
# A plain `@always_inline` `f` splicing `nodebug` callees generic over a
# `DType`, `bump(v, w)` through a `mut` parameter and `square(v)` as a
# result, costs 3 beside its 28 `s += x`, 31 in all, below the pin's size
# bound: once cleaned, each costs what its concrete twin over `Float64`
# does, at the pin and in `inline_cost` alike. So `inline-parametric`
# inlines it into `gen`, as the pin's `InlineParametric` does: the failed
# constraint names `gen`'s instance. One `s += x` more keeps it
# (`always_inline_generic_splice_priced_kept`).


@no_inline
def sink(a: Float64):
    print(a)


@always_inline("nodebug")
def square[dt: DType](a: Scalar[dt]) -> Scalar[dt]:
    return a * a


@always_inline("nodebug")
def bump[dt: DType](mut a: Scalar[dt], b: Scalar[dt]):
    a = a + b


@always_inline
def f[k: Int](x: Int, w: Float64) -> Int:
    comptime assert k < 3
    var s = x
    var v = w
    bump(v, w)
    sink(square(v))
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    return s


def gen[n: Int](x: Int) -> Int:
    return f[n](x, Float64(x))


def main():
    print(gen[5](1))
