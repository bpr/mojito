# expect: it depends on an unresolved parameter
# A read parameter's `List` converts to a `Span` at `mut=False`, which
# cannot bind a `MutOrigin` binder: the conversion's type never meets
# `Span[Byte, o]`, so `o` stays unresolved.
def h[o: MutOrigin](s: Span[Byte, o]):
    print(len(s))


def g(bs: List[Byte]):
    h(bs)


def main():
    var l: List[Byte] = [1, 2, 3]
    g(l)
