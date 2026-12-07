# A pointer at a list's element interior (`xs["element"]`) does not bind an
# explicit application at the list's own origin: the interior is an origin
# distinct from its owner's, so `Span[Int, origin_of(xs)]` takes no
# `xs.unsafe_ptr()`.
# expect: whose origin is the supplied 'origin' argument
def main():
    var xs: List[Int] = [1, 2]
    var s = Span[Int, origin_of(xs)](unsafe_ptr=xs.unsafe_ptr(), length=2)
    print(s[1])
