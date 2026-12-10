# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sink(W(W(x).v).v)` over a
# `@__transparent_wrapper` `W` with a `builtin` initializer costs 2 beside
# its 29 `sink(x)` at the pin's first `InlineParametric`, one for each
# splice of `W.__init__`: upstream builds a register-passable
# initializer's `out self` as the value it returns, so the uncleaned
# splice holds no storage for it, nor a load or store of it. So `H` is
# inlined into `M`, which then keeps its call from `gen`: the failed
# constraint names `M`'s own instance. One `sink(x)` more keeps `H`
# (`always_inline_register_result_priced_inlined`).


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
