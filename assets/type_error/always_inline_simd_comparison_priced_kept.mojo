# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sinkb(x < x)` over `Float64`
# beside its 11 `sink(x)` costs 20 at the pin's first `InlineParametric`,
# which splices `SIMD.__lt__` as the package's own first run left it:
# that run spliced its sibling `lt`, `lt`'s `Self._Mask(mlir_value=..)`,
# and `__bool__` on the mask, so `H` holds one splice, each paying for
# the parameters an operation of it reads. 31 in all is under the size
# bound, so `H` is inlined into `M`, which then keeps its call from
# `gen`: the failed constraint names `M`'s own instance. One `sink(x)`
# more keeps `H` (`always_inline_simd_comparison_priced_inlined`).


@no_inline
def sink(a: Float64):
    print(a)


@no_inline
def sinkb(a: Bool):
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
    sinkb(x < x)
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
