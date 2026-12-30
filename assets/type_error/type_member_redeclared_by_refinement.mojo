# `R` refines `P` and declares `K` again, so a read through `R` names `R`'s, the
# last by name, and its `Buf[T.K]` is not the one `f` takes through `P`.
# expect: type mismatch for argument to 'f': expected Buf[T.K], found Buf[T.K]
struct Buf[n: Int]:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


trait P:
    comptime K: Int


trait R(P):
    comptime K: Int


def f[T: P](x: Buf[T.K]):
    pass


def g[T: R](x: Buf[T.K]):
    f[T](x)


def main():
    pass
