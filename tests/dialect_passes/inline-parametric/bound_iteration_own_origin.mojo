from std.iter import StopIteration


trait Stepper(Movable):
    comptime Element: Movable & Deinitable

    def __next__(mut self) raises StopIteration -> Self.Element:
        ...


trait Walkable:
    comptime Iter: Stepper & Deinitable

    def __iter__(ref self) -> Self.Iter:
        ...


struct BagIter[m: Bool, //, o: Origin[mut=m]](Copyable, Deinitable, Stepper):
    comptime Element = Int
    var left: Int

    def __init__(out self, left: Int):
        self.left = left

    def __next__(mut self) raises StopIteration -> Int:
        if self.left <= 0:
            raise StopIteration()
        self.left -= 1
        return self.left


struct Bag[m: Bool, //, o: Origin[mut=m]](Copyable, Walkable):
    comptime Iter = BagIter[Self.o]
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __iter__(ref self) -> Self.Iter:
        return BagIter[Self.o](self.n)


struct Walk[m: Bool, //, o: Origin[mut=m]](
    Copyable, Deinitable, Stepper, Walkable
):
    comptime Element = Int
    comptime Iter = Self
    var left: Int

    def __init__(out self, left: Int):
        self.left = left

    def __iter__(ref self) -> Self.Iter:
        return self.copy()

    def __next__(mut self) raises StopIteration -> Int:
        if self.left <= 0:
            raise StopIteration()
        self.left -= 1
        return self.left


@always_inline("nodebug")
def count[T: Walkable](a: T) -> Int:
    var it = a.__iter__()
    var total = 0
    while True:
        try:
            _ = it.__next__()
        except:
            return total
        total += 1


def bag_count(x: Int) -> Int:
    var src = x
    var b = Bag[origin_of(src)](x)
    return count(b)


def walk_count(x: Int) -> Int:
    var src = x
    var w = Walk[origin_of(src)](x)
    return count(w)


def main():
    print(bag_count(3), walk_count(4))
