# A function value's type says nothing of what its body stores: the
# destination's type names the borrowed origin, so a store through the value
# keeps its source alive to the destination's last use, as a direct call does.
struct Noisy(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


struct Bag[o: Origin[mut=False]](Movable):
    var held: Pointer[Noisy, Self.o]

    def __init__(out self, p: Pointer[Noisy, Self.o]):
        self.held = p


def put[o: Origin[mut=False]](mut bag: Bag[o], p: Pointer[Noisy, o]):
    bag.held = p


def refill(source: Noisy) -> Bag[origin_of(source)]:
    var bag = Bag(Pointer(to=source))
    var f = put
    f(bag, Pointer(to=source))
    return bag^


def refill_bound(source: Noisy) -> Bag[origin_of(source)]:
    var bag = Bag(Pointer(to=source))
    var f = put[origin_of(source)]
    f(bag, Pointer(to=source))
    return bag^


def main():
    var a = Noisy(1)
    var b = Noisy(2)
    var first = refill(a)
    var second = refill_bound(b)
    print("held", second.held[].id)
    print("held", first.held[].id)
    print("done")
