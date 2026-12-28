# A parameter of a function type is named inside the type, by its binder.
#
# Each case beside it adds a slot of this function type to `table`, whose
# argument names the parameter by index: `index_in_signature` as the type
# declares it, `index_too_deep` at a depth no signature is at,
# `index_out_of_bounds` past its one parameter, and `index_type_mismatch` as
# a `Bool`. `function_type_binder_unbound` names `Box`'s own binder there, and
# `function_type_default_unbound` names it as what the function declaring an
# argument's default is applied to.
struct Box[n: Int]:
    def __init__(out self):
        pass


def take[i: Int](b: Box[i]):
    pass


def table[f: def[i: Int](Box[i]) thin -> None]():
    f[4](Box[4]())


def main():
    table[take]()
