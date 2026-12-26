# A `@fieldwise_init` construction converts each argument to its field's
# view type as the synthesized initializer's parameter does: the
# conversion's result solves the struct's origin binder and its `mut=`
# binder, and the owned parameter consumes the view the conversion
# builds, not a copy of the borrowed place. A declared initializer and a
# free function taking the view by `var` convert the same way.


@fieldwise_init
struct F[m: Bool, //, o: Origin[mut=m]]:
    var s: Span[Byte, Self.o]

    def mutable(self) -> Bool:
        return Self.m


@fieldwise_init
struct G[o: ImmOrigin]:
    var s: Span[Byte, Self.o]


@fieldwise_init
struct P[o: ImmOrigin]:
    var tag: Int
    var s: StringSpan[Self.o]


@fieldwise_init
struct W[o: MutOrigin]:
    var s: Span[Byte, Self.o]


struct K[m: Bool, //, o: Origin[mut=m]]:
    var s: Span[Byte, Self.o]

    def __init__(out self, var s: Span[Byte, Self.o]):
        self.s = s

    def mutable(self) -> Bool:
        return Self.m


def owned_view[m: Bool, //, o: Origin[mut=m]](var s: Span[Byte, o]) -> Bool:
    return m


def read_only(bs: List[Byte]) -> Bool:
    return F(bs).mutable()


def main():
    var bs: List[Byte] = [1, 2, 3]
    print(F(bs).mutable())
    print(F(s=bs).mutable())
    print(read_only(bs))
    print(len(G(bs).s))
    print(len(F[origin_of(bs)._get_owned_interior["element"]](bs).s))
    var text = String("hello")
    var p = P(7, text)
    print(p.tag, p.s)
    var q = P(tag=1, s="lit")
    print(q.tag, q.s)
    var w = W(bs)
    w.s[0] = 9
    print(bs[0])
    print(K(bs).mutable())
    print(owned_view(bs))
