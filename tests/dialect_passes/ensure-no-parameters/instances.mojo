# Functions the elaborator leaves with no parameter: one loading through a
# pointer to a struct, one returning a constant, and one calling another
# through its value. The error cases are this module with a parameter put
# back: `signature_unbound` in the type `apply` returns, `parameter_declared`
# in `two`'s declaration, `constant_unbound` in the constant it returns,
# `type_unbound` in the type of a `probe` slot added to it,
# `function_value_unbound` in the function `held` names, and
# `struct_parameter_declared` and `field_unbound` in `Pair`. The slot of
# `type_of_a_trait` and of `type_of_a_list` has a type only a parameter has.
@fieldwise_init
struct Pair:
    var a: Int
    var b: Int


@no_inline
def first(p: Pointer[Pair, MutUntrackedOrigin]) -> Int:
    return p[].a


@no_inline
def two() -> Int:
    return 2


@no_inline
def apply(f: def() thin -> Int) -> Int:
    return f()


@no_inline
def held() -> Int:
    return apply(two)


def main():
    var p = Pair(1, 2)
    print(first(Pointer(to=p).unsafe_origin_cast[MutUntrackedOrigin]()), held(), p.a)
