# A module display constant is its literal constructor's application, an
# `Array` of its elements, so a parameter slot converts it as it converts the
# display itself: an `Array` slot takes it whole, a `Span` slot converts it,
# and `Span(L)` selects `Span`'s `Array` constructor. A tuple constant binds a
# `Tuple` slot whole.
comptime L = [1, 2, 3]
comptime M = [4, 5, 6]
comptime T = (7, "t")


def show[xs: Array[Int, 3]]():
    comptime first = xs[0]
    comptime n = len(xs)
    print(first, n)
    comptime for x in xs:
        print(x)


def view[c: Span[Int, _]]():
    comptime n = len(c)
    print(n)


def pair[t: Tuple[Int, String]]():
    print(t[0], t[1])


def main():
    show[L]()
    view[M]()
    view[Span(L)]()
    pair[T]()
