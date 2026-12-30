# A union of a mutable and an immutable origin casts each to immutable, so a
# pointer read-only over the mutable one converts to one over the union.
struct Box[o: ImmOrigin](Copyable):
    var p: Pointer[List[Int], Self.o]

    def __init__(out self, p: Pointer[List[Int], Self.o]):
        self.p = p


def show(imm y: List[Int]):
    var x: List[Int] = [1]
    var i: Pointer[List[Int], ImmOrigin(origin_of(x))] = Pointer(to=x)
    var p: Pointer[List[Int], origin_of(x, y)] = i
    print(p[][0], p.mut)
    p = Pointer(to=y)
    print(p[][0])
    var b: Box[origin_of(x, y)] = Box(i)
    print(b.p[][0])
    b = Box(Pointer(to=y))
    print(b.p[][0])


def main():
    show([4])
