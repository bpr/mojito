# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `n2c(x)`, a `nodebug` body
# returning `None` that calls a `nodebug` `pass` body `c11` twice, beside
# its 29 `sink(x)` costs 2 at the pin's first `InlineParametric`: each
# splice of a `None`-returning callee into a callee returning `None`
# counts one, as a further top-level splice does.
# 31 in all is under the size bound, so `H` is inlined into `M`, which
# then keeps its call from `gen`: the failed constraint names `M`'s own
# instance. One `sink(x)` more keeps `H`
# (`always_inline_nested_none_splice_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@always_inline("nodebug")
def c11(a: Float64):
    pass


@always_inline("nodebug")
def n2c(a: Float64):
    c11(a)
    c11(a)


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
    n2c(x)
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
