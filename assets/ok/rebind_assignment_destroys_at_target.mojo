# Assigning through a whole `rebind` whose operand's type is bound by
# `Copyable` alone: the assignment goes through the reference the library's
# `ref` overload returns, typed `S`, so the old value is destroyed as an `S`,
# which is `Deinitable`. The pin prints `9`.
@fieldwise_init
struct S(Copyable):
    var f: Int


def write[T: Copyable](mut x: T):
    rebind[S](x) = S(9)


def main():
    var s = S(4)
    write(s)
    print(s.f)
