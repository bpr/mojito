# expect: function instantiation of `gen` failed: constraint failed:
# A plain `@always_inline` `f` whose `if x > 0: s += x` reads `x` in its
# arm costs 4 beside its 27 padding `s += x`, 31 in all, under the pin's
# size bound, as `canonicalize` makes every read of an `Int`'s field one
# value and selects the arm's one `add`, as upstream's `LowerLIT` and
# `IfToSelect` do. So `inline-parametric` inlines it into `gen` as the
# pin's `InlineParametric` does: the failed constraint names `gen`'s
# instance. One `s += x` more keeps it
# (`always_inline_arm_field_read_priced_kept`).


@always_inline
def f[k: Int](x: Int) -> Int:
    comptime assert k < 3
    var s = x
    if x > 0:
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
    s += x
    s += x
    return s


def gen[n: Int](x: Int) -> Int:
    return f[n](x)


def main():
    print(gen[5](1))
