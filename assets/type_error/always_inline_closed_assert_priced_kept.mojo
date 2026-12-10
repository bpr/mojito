# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sink(min(x, x))` over `Float64`
# beside its 21 `sink(x)` costs 10 at the pin's first `InlineParametric`:
# `min`'s splice holds its `comptime assert x.dtype == DType.bool or
# x.dtype.is_numeric()`, closed by the splice and folded by the pin's
# simplifier, until the round's canonicalizer erases it. Mojito's splice
# leaves that condition an unfolded `DType.__eq__` application, which
# still costs one, being closed.
# 31 in all is under the size bound, so `H` is inlined into `M`, which
# then keeps its call from `gen`: the failed constraint names `M`'s own
# instance. One `sink(x)` more keeps `H`
# (`always_inline_closed_assert_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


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
    sink(min(x, x))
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
