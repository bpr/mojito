# expect: function instantiation of `gen` failed: constraint failed:
# A plain `@always_inline` `f` whose condition is `x == 0` over an `Int`
# costs 5 beside its 26 `s += x`, 31 in all, under the pin's size bound,
# so `inline-parametric` inlines it into `gen` as the pin's
# `InlineParametric` does: the failed constraint names `gen`'s instance.
# One `s += x` more keeps it (`always_inline_eq_condition_priced_kept`).


@always_inline
def f[k: Int](x: Int) -> Int:
    comptime assert k < 3
    var s = x
    if x == 0:
        return x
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
