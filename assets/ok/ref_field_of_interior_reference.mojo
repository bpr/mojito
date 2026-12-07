# A `ref` binding to a field of an interior reference (`ref t = xs[0]`, then
# `ref a = t.start`) borrows the container's interior through `t`, in a
# function over a borrowed list and over a local `Optional`. The pin prints
# `1` and `4`.
@fieldwise_init
struct SourceRange(Copyable):
    var start: Int
    var end: Int


def show(xs: List[SourceRange]):
    ref t = xs[0]
    ref a = t.start
    print(a)


def main():
    var xs: List[SourceRange] = [SourceRange(1, 2)]
    show(xs)
    var o = Optional(SourceRange(3, 4))
    ref p = o.value()
    ref b = p.end
    print(b)
