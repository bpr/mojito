# `A` and `C` both declare `K`, and a read through `A & C` names `C`'s, the last
# by name, so its `Buf[T.K]` is not the one `f` takes through `A`.
# expect: type mismatch for argument to 'f': expected Buf[T.K], found Buf[T.K]
struct Buf[n: Int]:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


trait A:
    comptime K: Int


trait C:
    comptime K: Int


def f[T: A](x: Buf[T.K]):
    pass


def g[T: A & C](x: Buf[T.K]):
    f[T](x)


def main():
    pass
