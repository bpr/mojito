# expect: function instantiation of `gen` failed: constraint failed:
# The twin of `always_inline_forwarding_splice_priced_kept` with one
# `sink(x)` more in `H`: 10 and 22, 32 in all, at the pin's size bound, so
# the first `InlineParametric` keeps `H`'s call in `M`, which is inlined
# into `gen`, whose instance the failed constraint names. Charged one per
# splice after the first, `H` would cost 11 and be kept one `sink(x)`
# sooner.


@no_inline
def sink(a: Float64):
    print(a)


@__transparent_wrapper
struct W(TrivialRegisterPassable):
    var v: Float64

    @always_inline("builtin")
    def __init__(out self, v: Float64):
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
    sink(W(x).v)
    sink(x * x)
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
