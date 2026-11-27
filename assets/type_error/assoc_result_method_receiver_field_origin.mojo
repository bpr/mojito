# A method's result that is an associated member of an abstract base over a
# receiver field's origin. The pin binds it; Mojito rejects the shape
# (docs/non-goals.md) and names the free function over the receiver, which
# runs.
# expect: a method result type that is an associated member over a receiver field's origin
@fieldwise_init
struct Holder[C: Iterable & Copyable & Deinitable](Copyable):
    var items: Self.C

    def view(ref self) -> Self.C.IteratorType[origin_of(self.items)]:
        return self.items.__iter__()


def main():
    var h = Holder[List[Int]]([5, 6])
    for x in h.view():
        print(x)
