# expect: __len__
# A method called through a type takes a receiver of that type, its origin
# included: a `Span(xs)` carries the list's interior origin, not the list's.
def main():
    var xs: List[Int] = [1, 2, 3]
    var s = Span(xs)
    print(Span[Int, origin_of(xs)].__len__(s))
