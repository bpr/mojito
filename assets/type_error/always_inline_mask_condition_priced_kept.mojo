# expect: function instantiation of `f` failed: constraint failed:
# A plain `@always_inline` `f` testing the mask `w.gt(0)` of an `Int64`
# in an `if` that calls `sink(x)` costs 6 beside its 26 `s += x`, 32 in
# all, at the pin's size bound, so `inline-parametric` keeps its call, as
# the pin's `InlineParametric` does: the failed constraint names `f`'s own
# instance. One `s += x` fewer inlines it
# (`always_inline_mask_condition_priced_inlined`).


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
    s += x
    return s


def gen[n: Int](x: Int, w: Int64) -> Int:
    return f[n](x, w)


def main():
    print(gen[5](1, Int64(3)))
