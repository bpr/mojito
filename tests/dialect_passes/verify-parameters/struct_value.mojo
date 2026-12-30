# A struct value and a read of a field, each a use of the struct's
# declaration.
#
# The clean case's `Buf` is keyed by the folded value `lit.struct` of its
# construction, written by hand: `Width`'s initializer writes memory, so the
# front end keeps the call. The cases beside it break one part of a use:
# `struct_value_field_missing`, `struct_value_field_misnamed`, and
# `struct_value_field_type` the value's fields, `struct_field_undeclared` and
# `struct_field_type` the read.
@fieldwise_init
struct Width(ImplicitlyCopyable):
    var v: Int
    var checked: Bool


struct Buf[w: Width]:
    pass


struct Row[n: Int]:
    pass


def made[n: Int, w: Width](b: Buf[Width(n, True)], r: Row[w.v]):
    pass


def main():
    pass
