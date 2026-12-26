# expect: use of uninitialized value 'b'
# A view a method called at explicit compile-time parameters returns borrows
# its receiver, as one a plain method call returns does, so the receiver
# cannot be moved while the view is live.
struct Box(Movable):
    var items: List[String]

    def __init__(out self):
        self.items = [String("a"), String("b")]

    def view[n: Int](self) -> Span[String, origin_of(self.items)._get_owned_interior["element"]]:
        return Span(self.items)


def main():
    var b = Box()
    var v = b.view[1]()
    var c = b^
    print(len(v), len(c.items))
