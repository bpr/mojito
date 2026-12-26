# expect: use of invalidated interior reference 'h.xs["element"]'
# A view a method returns at a field's interior origin borrows that field's
# elements, not the whole receiver.
struct Holder:
    var xs: List[Int]

    def __init__(out self):
        self.xs = [1, 2, 3]

    def view(ref self) -> Span[Int, origin_of(self.xs)._get_owned_interior["element"]]:
        return Span(self.xs)


def main():
    var h = Holder()
    var v = h.view()
    h.xs.append(4)
    print(len(v))
