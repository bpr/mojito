# A type's member names a declared trait, the one that declares the member.
#
# `type_member_trait_undeclared` beside it names a trait nothing declares. The
# module is cut to `take` and what it names, and the members and conformances of
# the library's structs are deleted.
struct Buf[n: Int]:
    def __init__(out self):
        pass


trait Keyed:
    comptime K: Int


struct Key(Keyed):
    comptime K = 3


def take[T: Keyed](x: Buf[T.K]):
    pass


def main():
    take[Key](Buf[3]())
