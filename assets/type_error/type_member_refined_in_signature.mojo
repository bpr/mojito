# A `where` clause refines a bound in the body alone: the signature's `T.K` names
# `A`'s, though the clause proves `C`, which declares a later `K`.
# expect: type mismatch for argument to 'f': expected Buf[T.K], found Buf[T.K]
struct Buf[n: Int]:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


trait A:
    comptime K: Int


trait C:
    comptime K: Int


def f[T: C](x: Buf[T.K]):
    pass


def g[T: A](x: Buf[T.K]) where conforms_to(T, C):
    f[T](x)


def main():
    pass
