# A named result of a type parameter is the caller's once initialized, so a `T`
# not bounded `Deinitable` is not abandoned in the callee.
def make[T: Defaultable & Movable](out result: T):
    result = T()


def early[T: Defaultable & Movable](c: Bool, out result: T):
    if c:
        result = T()
        return
    result = T()


struct Maker[T: Defaultable & Movable]:
    def __init__(out self):
        pass

    def make(self, out result: Self.T):
        result = Self.T()


def main():
    print(make[Int]())
    print(early[Int](True), early[Int](False))
    print(Maker[Int]().make())
