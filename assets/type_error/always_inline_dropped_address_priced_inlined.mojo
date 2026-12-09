# expect: function instantiation of `gen` failed: constraint failed:
# The twin of `always_inline_dropped_address_priced_kept` with one
# `sink(x)` more in `H`: 10 and 22, 32 in all, at the pin's size bound, so
# the first `InlineParametric` keeps `H`'s call in `M`, which costs 31 and
# is inlined into `gen`, whose instance the failed constraint names.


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
