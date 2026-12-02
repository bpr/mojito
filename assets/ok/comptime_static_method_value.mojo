# A static of a non-parametric struct read as a compile-time value, bare or
# through a bracket over its parameters, is the symbol of its
# specialization: a module or local `comptime` binds it, a call through the
# binding, run-time or compile-time, calls the static, an origin the bracket
# leaves open is inferred at each call, and a callable parameter takes the
# binding.


struct S:
    @staticmethod
    def inc(x: Int) -> Int:
        return x + 1

    @staticmethod
    def twice[n: Int](x: Int) -> Int:
        return x * n

    @staticmethod
    def get[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:
        return p[] + n


def apply[F: def(Int) thin -> Int](x: Int) -> Int:
    return F(x)


comptime a = S.inc
comptime g = S.twice[5]
comptime h = S.get[_, 5]


def main():
    var y = 2
    print(a(1))
    print(g(2))
    print(h(Pointer(to=y)))
    print(apply[g](3))
    print(apply[a](3))
    comptime r = g(4)
    print(r)
    comptime l = S.twice[3]
    print(l(2))
    comptime m = S.get[_, 1]
    print(m(Pointer(to=y)))
