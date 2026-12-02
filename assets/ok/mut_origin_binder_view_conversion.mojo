# A `MutOrigin` binder a view parameter names solves through the
# argument's implicit conversion only where the place lends a mutable
# reference: a `mut` parameter's or a `var`'s `List` converts to
# `Span[Byte, o]`, and the span writes through to the list. An `ImmOrigin`
# binder takes either place.
def zero_first[o: MutOrigin](s: Span[Byte, o]):
    s[0] = 0


def total[o: ImmOrigin](s: Span[Byte, o]) -> Int:
    var n = 0
    for b in s:
        n += Int(b)
    return n


def through_parameter(mut bs: List[Byte]):
    zero_first(bs)
    print(total(bs))


def read_only(bs: List[Byte]):
    print(total(bs))


def main():
    var l: List[Byte] = [1, 2, 3]
    read_only(l)
    through_parameter(l)
    l[0] = 5
    zero_first(l)
    print(total(l), l[0])
