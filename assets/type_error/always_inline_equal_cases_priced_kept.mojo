# expect: function instantiation of `f` failed: constraint failed:
# A plain `@always_inline` `f` whose `if x > 0: s = x` selects between two
# reads of `x` costs nothing beside its 32 padding `s += x`, 32 in all, at
# the pin's size bound, as `canonicalize` makes every read of an `Int`'s
# field one value, so the `select` over equal cases folds and the
# comparison goes, as upstream's `LowerLIT` and folds leave it. So
# `inline-parametric` keeps its call, as the pin's `InlineParametric`
# does: the failed constraint names `f`'s own instance. One `s += x` fewer
# inlines it (`always_inline_equal_cases_priced_inlined`).


@always_inline
def f[k: Int](x: Int) -> Int:
    comptime assert k < 3
    var s = x
    if x > 0:
        s = x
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
    s += x
    s += x
    s += x
    s += x
    return s


def gen[n: Int](x: Int) -> Int:
    return f[n](x)


def main():
    print(gen[5](1))
