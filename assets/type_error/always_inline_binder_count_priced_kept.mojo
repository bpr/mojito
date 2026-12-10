# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `chk3[1, 1, 1](x)`, a `nodebug`
# body over `[k: Int, j: Int, l: Int]` asserting on each binder, beside
# its 25 `sink(x)` costs 6 at the pin's first `InlineParametric`: the
# three asserts the splice closed, and one for rebinding each of the
# three binders the asserts read.
# 31 in all is under the size bound, so `H` is inlined into `M`, which
# then keeps its call from `gen`: the failed constraint names `M`'s own
# instance. One `sink(x)` more keeps `H`
# (`always_inline_binder_count_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@always_inline("nodebug")
def chk3[k: Int, j: Int, l: Int](a: Float64):
    comptime assert k > 0, "k"
    comptime assert j > 0, "j"
    comptime assert l > 0, "l"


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
    chk3[1, 1, 1](x)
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
