# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sink(gneg(x))` over a `builtin`
# `gneg[dt: DType]` negating one `Scalar[dt]` beside its 24 `sink(x)`
# costs 7 at the pin's first `InlineParametric`: the `sink`, the
# `pop.neg`, the `Scalar[dt]` initializer `gneg` spliced (two), and
# rebinding `dt` (three): one for reading a value it types, one for the
# one parameter an operation reads, and one for the result `gneg`
# computes. `pop.mul` of two parameters costs one more. 31 in all is
# under the size bound, so `H` is inlined into `M`, which then keeps its
# call from `gen`: the failed constraint names `M`'s own instance. One
# `sink(x)` more keeps `H`
# (`always_inline_parameter_rebinding_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@no_inline
def sinkb(a: Bool):
    print(a)


@always_inline("builtin")
def gneg[dt: DType](a: Scalar[dt]) -> Scalar[dt]:
    return Scalar[dt](mlir_value=__mlir_op.`pop.neg`(a._mlir_value))


@always_inline
def H(x: Float64) -> Float64:
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(gneg(x))
    return x


@always_inline
def M[k: Int](x: Float64) -> Float64:
    comptime assert k < 3
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    return H(x)


def gen[n: Int](x: Float64) -> Float64:
    return M[n](x)


def main():
    print(gen[5](1.0))
