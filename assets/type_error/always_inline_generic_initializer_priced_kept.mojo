# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sink(GW[DType.float64](x).v)`
# over a `@__transparent_wrapper` `GW[dt: DType]` with a `builtin`
# initializer storing a `Scalar[dt]` costs 2 beside its 29 `sink(x)` at
# the pin's first `InlineParametric`: one for the splice, and one for
# rebinding `dt`, which the stored value's type names, though the
# initializer is `builtin`. So `H` is inlined into `M`, which then keeps
# its call from `gen`: the failed constraint names `M`'s own instance. One
# `sink(x)` more keeps `H`
# (`always_inline_generic_initializer_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@__transparent_wrapper
struct GW[dt: DType](TrivialRegisterPassable):
    var v: Scalar[Self.dt]

    @always_inline("builtin")
    def __init__(out self, v: Scalar[Self.dt]):
        self.v = v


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
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(GW[DType.float64](x).v)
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
