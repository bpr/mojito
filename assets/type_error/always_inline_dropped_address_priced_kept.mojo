# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` passing `var s = x` to a `nodebug`
# `nop(mut a: Float64)` that is `pass`, then `s = s + x`, costs 10 beside
# its 21 `sink(x)` at the pin's first `InlineParametric`: the splice of
# `nop` drops the address `s` escaped through, and the pin's uncleaned
# body holds neither `s` nor its loads and stores, only one more operation
# for the splice after the body's first. So `H` is inlined into `M`, which
# keeps its call from `gen`: the failed constraint names `M`'s own
# instance. One `sink(x)` more keeps `H`
# (`always_inline_dropped_address_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@always_inline("nodebug")
def nop(mut a: Float64):
    pass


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
    var s = x
    nop(s)
    s = s + x
    return s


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
