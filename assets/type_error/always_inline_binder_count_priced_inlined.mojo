# expect: function instantiation of `gen` failed: constraint failed:
# The twin of `always_inline_binder_count_priced_kept` with one `sink(x)` more in `H`: 6 and
# 26, 32 in all, at the pin's size bound, so the first `InlineParametric`
# keeps `H`'s call in `M`, which is inlined into `gen`, whose instance the
# failed constraint names.


@no_inline
def sink(a: Float64):
    print(a)


@always_inline("nodebug")
def chk3[k: Int, j: Int, l: Int](a: Float64):
    comptime assert k > 0, "k"
    comptime assert j > 0, "j"
    comptime assert l > 0, "l"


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
    chk3[1, 1, 1](x)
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
