# A contiguous `List` slice is a `Span` over the list's owned elements; the
# call reading it returns the list's replacement.
def rebuild(v: Span[Int, _]) -> List[Int]:
    return [v[0], v[0]]

def main():
    var xs: List[Int] = [1, 2]
    xs = rebuild(xs[0:1])
    print(xs[1])
