# expect: function instantiation of `gen` failed: constraint failed:
# A plain `@always_inline` `f` whose `if x > 0: s = x` selects between two
# reads of `x` costs nothing beside its 31 padding `s += x`, 31 in all,
# under the pin's size bound, as `canonicalize` makes every read of an
# `Int`'s field one value, so the `select` over equal cases folds and the
# comparison goes, as upstream's `LowerLIT` and folds leave it. So
# `inline-parametric` inlines it into `gen` as the pin's
# `InlineParametric` does: the failed constraint names `gen`'s instance.
# One `s += x` more keeps it (`always_inline_equal_cases_priced_kept`).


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
    return s


def gen[n: Int](x: Int) -> Int:
    return f[n](x)


def main():
    print(gen[5](1))
