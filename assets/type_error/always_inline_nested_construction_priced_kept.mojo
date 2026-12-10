# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sink(bw2(x))` over a `builtin`
# `bw2(a) -> Float64: return W(W(a).v).v` costs 1 beside its 30 `sink(x)`
# at the pin's first `InlineParametric`: the splice of `bw2` counts one,
# and its own two splices of `W.__init__` count nothing more there, as
# the pin's count of a callee's own splices is that of their cleaned
# code. So `H` is inlined into `M`, which then keeps its call from `gen`:
# the failed constraint names `M`'s own instance. One `sink(x)` more keeps
# `H` (`always_inline_nested_construction_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@__transparent_wrapper
struct W(TrivialRegisterPassable):
    var v: Float64

    @always_inline("builtin")
    def __init__(out self, v: Float64):
        self.v = v


@always_inline("builtin")
def bw2(a: Float64) -> Float64:
    return W(W(a).v).v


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
    sink(bw2(x))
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
