# expect: function instantiation of `f` failed: constraint failed:
# A plain `@always_inline` `f` whose condition is `x == 0` over an `Int`
# costs 5 beside its 27 `s += x`, 32 in all, at the pin's size bound, so
# `inline-parametric` keeps its call, as the pin's `InlineParametric`
# does: the failed constraint names `f`'s own instance. One `s += x` fewer
# inlines it (`always_inline_eq_condition_priced_inlined`).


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
    s += x
    return s


def gen[n: Int](x: Int) -> Int:
    return f[n](x)


def main():
    print(gen[5](1))
