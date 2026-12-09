# expect: function instantiation of `gen` failed: constraint failed:
# A plain `@always_inline` `f` testing the mask `w.gt(0)` of an `Int64`
# in an `if` that calls `sink(x)` costs 6 beside its 25 `s += x`, 31 in
# all, under the pin's size bound, so `inline-parametric` inlines it into
# `gen` as the pin's `InlineParametric` does: the failed constraint names
# `gen`'s instance. One `s += x` more keeps it
# (`always_inline_mask_condition_priced_kept`).


@no_inline
def sink(a: Int):
    print(a)


@always_inline
def f[k: Int](x: Int, w: Int64) -> Int:
    comptime assert k < 3
    var s = x
    if w.gt(0):
        sink(x)
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    return s


def gen[n: Int](x: Int, w: Int64) -> Int:
    return f[n](x, w)


def main():
    print(gen[5](1, Int64(3)))
