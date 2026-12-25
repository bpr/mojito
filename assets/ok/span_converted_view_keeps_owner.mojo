# A call's result whose type names an origin keeps that origin's storage
# live, whatever its type: `first(m)` converts the mutable span `m` to an
# immutable view, and `xs`, which both name, outlives the call that reads
# the view, as at the pin.
def first[o: ImmOrigin](s: Span[Int, o]) -> Int:
    return s[0]


def main():
    var xs: List[Int] = [1, 2, 3]
    var m = Span(xs)
    print(first(m))
