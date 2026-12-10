# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sink(W(x).v)` then `sink(x * x)`
# over a `@__transparent_wrapper` `W` costs 10 beside its 21 `sink(x)` at
# the pin's first `InlineParametric`: `W`'s initializer only forwards the
# value it is handed, which costs nothing beside `__mul__`'s splice, whose
# rebinding costs, and `H` returns a value, one less. So `H` is inlined
# into `M`, which then keeps its call from `gen`: the failed constraint
# names `M`'s own instance. One `sink(x)` more keeps `H`
# (`always_inline_forwarding_splice_priced_inlined`).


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
