# expect: type mismatch for field 1 of 'W'
# A `@fieldwise_init` field `Span[Byte, Self.o]` over `o: MutOrigin` takes
# no read parameter's `List`: its conversion is immutable.
@fieldwise_init
struct W[o: MutOrigin]:
    var s: Span[Byte, Self.o]


def g(bs: List[Byte]):
    var w = W(bs)
    print(len(w.s))


def main():
    var l: List[Byte] = [1, 2, 3]
    g(l)
