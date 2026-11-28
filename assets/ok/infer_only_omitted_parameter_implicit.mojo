# An infer-only parameter an argument's type omits, and no later parameter
# names, is the declaration's own implicit parameter, as upstream's
# automatic parameterization makes it: `VariadicPack`'s `origin` (with its
# `elt_is_mutable`) per forwarded pack, a bare `VariadicPack`, and a
# program struct's infer-only origin, value, or origin over a `mut=`
# sibling.


def count[*Ts: Writable](p: VariadicPack[element_trait=Writable, False, *Ts]):
    print(p.elt_is_mutable, len(p))


def bare(p: VariadicPack):
    print("bare", len(p))


def forward[*Ts: Writable](*args: *Ts):
    count(args)
    bare(args)


struct H[o: ImmOrigin, //, T: AnyType]:
    var n: Int

    def __init__(out self):
        self.n = 1


struct K[n: Int, //, T: AnyType]:
    var v: Int

    def __init__(out self):
        self.v = Self.n


struct V[m: Bool, o: Origin[mut=m], //, T: AnyType]:
    var v: Int

    def __init__(out self):
        self.v = 7


def h(x: H[Int]):
    print("h", x.n)


def k(x: K[Int]):
    print("k", x.v, x.n)


def v(x: V[Int]):
    print("v", x.v, x.m)


def main():
    forward(1, "a", 2.5)
    forward(True)
    var x = 5
    h(H[o=origin_of(x), Int]())
    k(K[n=3, Int]())
    v(V[o=origin_of(x), Int]())
