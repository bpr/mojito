# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `var s = x; s += x` over `Float64`
# costs 22 beside its 9 `sink(x)` at the pin's first `InlineParametric`,
# which prices `H` right after its own splices, uncleaned: the splice of
# `__iadd__`, with `__add__` and the `SIMD` construction already spliced
# into it, two `comptime assert`s the splice closed, the rebinding of the
# members' parameters and their reads of `SIMD` storage over them, and the
# sum it stores through `mut self`, where its cleaned body costs 14. So `H` is inlined into `M`, which then keeps its call from `gen`:
# the failed constraint names `M`'s own instance. One `sink(x)` more keeps
# `H` (`always_inline_fresh_splice_priced_inlined`).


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
    var s = x
    s += x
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
