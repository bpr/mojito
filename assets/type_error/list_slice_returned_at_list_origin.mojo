# expect: cannot implicitly convert
# A contiguous slice of a list is a `Span` at the list's interior origin,
# which does not convert to one at the list's own origin.
def mid(ref xs: List[Int]) -> Span[Int, origin_of(xs)]:
    return xs[1:3]


def main():
    var xs: List[Int] = [0, 1, 2, 3]
    print(mid(xs))
