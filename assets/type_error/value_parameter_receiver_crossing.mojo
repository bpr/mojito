# expect: cannot materialize comptime value of type 'Tuple[Int, Tag]'
# A value parameter read whole at run time materializes its implicit copy,
# so a subscript of a `Tuple[Int, Tag]` parameter, whose `Tag` is not
# `ImplicitlyCopyable`, is rejected as at the pin.
@fieldwise_init
struct Tag(Copyable):
    var n: Int
    var s: String


def tup[p: Tuple[Int, Tag]]():
    print(p[0])


def main():
    tup[Tuple(1, Tag(8, "x"))]()
