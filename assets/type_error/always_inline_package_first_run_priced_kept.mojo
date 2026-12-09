# expect: function instantiation of `M` failed: constraint failed:
# A plain `@always_inline` `H` holding `sinkb(x != x)` beside its 11
# `sink(x)` splices `SIMD.__ne__` at the first `InlineParametric` as the
# package's own first run left that body, its `Bool` construction still
# the `out` allocation of the spliced `Bool.__init__`, as the pin's pass
# manager runs each pass over every generator before the next. `H` costs
# 20 at the pin and 19 here, under the size bound either way, so `H` is
# inlined into `M`, which then keeps its call from `gen`: the failed
# constraint names `M`'s own instance. Two `sink(x)` more keep `H`
# (`always_inline_package_first_run_priced_inlined`); the twins are two
# apart, not one, for the price between (R3015).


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
    sinkb(x != x)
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
