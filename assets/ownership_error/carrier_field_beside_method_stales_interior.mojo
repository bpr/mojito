# expect: invalidated interior reference
# The carrier's own field and its method name one origin: `v.first()` mutates
# it, and the element reference `v.src[][0]` is stale when the sum reads it.
struct View[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[List[Int], Self.o]

    def __init__(out self, ref[Self.o] xs: List[Int]):
        self.src = Pointer(to=xs)

    def first(self) -> Int:
        return self.src[][0]


def main():
    var data: List[Int] = [9, 5]
    var v = View(data)
    print(v.src[][0] + v.first())
