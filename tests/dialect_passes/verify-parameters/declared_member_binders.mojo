# A declaration names its own parameters, and a member or a requirement its
# own beside them.
#
# The cases beside it name another declaration's: `field_binder_unbound`,
# `member_binder_unbound`, `member_parameter_unbound`, and
# `requirement_binder_unbound`. `member_index_without_signature` is a member
# that names a parameter by index inside no signature.
struct Box[n: Int]:
    pass


trait Shape:
    def at[k: Int](self, b: Box[k]):
        ...


struct Row[n: Int]:
    comptime Next = Box[Self.n]
    comptime At[k: Int] = Box[k]
    var next: Self.Next


def main():
    pass
