# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sinkb(~mk(x))` over a `@no_inline`
# `mk` costs 3 beside its 28 `sink(x)` at the pin's first
# `InlineParametric`: the splice of `Bool.__invert__` leaves its
# `pop.simd.xor` and `true` and costs nothing beyond them, and `H` returns
# a value, one less. So `H` is inlined into `M`, which then keeps its call
# from `gen`: the failed constraint names `M`'s own instance. One `sink(x)`
# more keeps `H` (`always_inline_bool_operator_splice_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@no_inline
def sinkb(a: Bool):
    print(a)


@no_inline
def mk(a: Float64) -> Bool:
    return a == a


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
    sinkb(~mk(x))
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
