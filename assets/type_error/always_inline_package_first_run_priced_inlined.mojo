# expect: function instantiation of `gen` failed: constraint failed:
# The twin of `always_inline_package_first_run_priced_kept` with two
# `sink(x)` more in `H`, which reaches the pin's size bound at its first
# `InlineParametric`, so that run keeps `H`'s call in `M`, which is inlined
# into `gen`, whose instance the failed constraint names. Read as the
# finished package body, cleaned of its own splices, `SIMD.__ne__` would
# leave `H` 6 cheaper and inlined.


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
