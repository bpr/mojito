# expect: no constructor overload matches
# An initializer's `Span[Byte, Self.o]` parameter over `o: MutOrigin`
# takes no read parameter's `List`: its conversion is immutable.
struct K[o: MutOrigin]:
    var s: Span[Byte, Self.o]

    def __init__(out self, s: Span[Byte, Self.o]):
        self.s = s


def g(bs: List[Byte]):
    var k = K(bs)
    print(len(k.s))


def main():
    var l: List[Byte] = [1, 2, 3]
    g(l)
