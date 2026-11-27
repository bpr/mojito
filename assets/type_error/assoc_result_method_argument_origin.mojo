# A method's result that is an associated member over a non-receiver
# argument's origin. The pin binds it; Mojito rejects the shape
# (docs/non-goals.md) and names the free function generic over the base,
# which runs.
# expect: a method result type that is an associated member over an argument's origin
@fieldwise_init
struct Box(Copyable):
    var items: List[Int]

    def view[C: Iterable](self, ref other: C) -> C.IteratorType[origin_of(other)]:
        return other.__iter__()


def main():
    var b = Box([1])
    var xs: List[Int] = [7, 8]
    for x in b.view(xs):
        print(x)
