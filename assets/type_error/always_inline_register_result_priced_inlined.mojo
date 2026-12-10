# expect: function instantiation of `gen` failed: constraint failed:
# The twin of `always_inline_register_result_priced_kept` with one
# `sink(x)` more in `H`: 2 and 30, 32 in all, at the pin's size bound, so
# the first `InlineParametric` keeps `H`'s call in `M`, which is inlined
# into `gen`, whose instance the failed constraint names. Priced with the
# result slot Mojito's splice keeps, `H` would cost 6 more per `W`.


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
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(x)
    sink(W(W(x).v).v)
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
