# expect: lacking evidence to prove correctness
# A `Span` of a list carries the list's interior origin, so an annotation
# naming the list's own origin does not take it.
def main():
    var xs: List[Int] = [1, 2, 3]
    var s: Span[Int, origin_of(xs)] = xs
    print(len(s))
