# Only the overload a call selects takes part in it: a losing candidate whose
# parameter a list argument would build with a raising constructor adds no
# error to the enclosing `try`, so `e` stays the one error its body raises.
# The rule holds for a method, a call through a trait bound, a static, a
# subscript, and an initializer.


@fieldwise_init
struct Bad(Copyable, Writable):
    var code: Int


@fieldwise_init
struct Other(Copyable, Writable):
    var name: Int


struct Sum(Copyable):
    var x: Int

    def __init__(out self, x: Int, y: Int):
        self.x = x + y


struct Gap(Copyable):
    var x: Int

    def __init__(out self, x: Int, y: Int) raises Bad:
        self.x = x - y


trait Reads:
    def read(self, a: Sum) -> Int:
        ...

    def read(self, a: Gap, *rest: Int) -> Int:
        ...


struct Meter(Copyable, Reads):
    var base: Int

    def __init__(out self, a: Sum):
        self.base = a.x

    def __init__(out self, a: Gap, *rest: Int):
        self.base = a.x

    def read(self, a: Sum) -> Int:
        return self.base + a.x

    def read(self, a: Gap, *rest: Int) -> Int:
        return self.base - a.x

    def __getitem__(self, a: Sum) -> Int:
        return self.base * a.x

    def __getitem__(self, a: Gap, *rest: Int) -> Int:
        return a.x


struct Cell[T: Copyable & Deinitable](Copyable):
    var item: Self.T
    var x: Int

    def __init__(out self, item: Self.T, a: Sum):
        self.item = item.copy()
        self.x = a.x

    def __init__(out self, item: Self.T, a: Gap, *rest: Int):
        self.item = item.copy()
        self.x = a.x

    @staticmethod
    def of(item: Self.T, a: Sum) -> Int:
        return a.x

    @staticmethod
    def of(item: Self.T, a: Gap, *rest: Int) -> Int:
        return -a.x


def check(x: Int) raises Other -> Int:
    if x > 2:
        raise Other(x)
    return x


def through_bound[R: Reads](reader: R):
    try:
        print(reader.read({4, 5}), check(6))
    except e:
        print("bound", e.name)


def main():
    var meter = Meter({1, 2})
    try:
        print(meter.read({1, 2}), check(1))
        print(check(3))
    except e:
        print("method", e.name)
    through_bound(meter)
    try:
        print(meter[{2, 3}], check(4))
    except e:
        print("subscript", e.name)
    try:
        print(Meter({3, 4}).base, check(5))
    except e:
        print("initializer", e.name)
    try:
        print(Cell("a", {3, 4}).x, check(2))
        print(Cell[Int].of(1, {3, 4}), check(7))
    except e:
        print("parametric", e.name)
