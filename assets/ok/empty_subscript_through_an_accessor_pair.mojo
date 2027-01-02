# `p[]` is an lvalue of its getter and setter as `p[i]` is, each called with no index: a store
# passes the setter its value alone, and an augmented one calls the getter, then the setter. It
# reads through a trait bound too.


@fieldwise_init
struct Cell(Copyable):
    var v: Int

    def __getitem__(self) -> Int:
        print("get")
        return self.v

    def __setitem__(mut self, w: Int):
        print("set", w)
        self.v = w


@fieldwise_init
struct Defaulted(Copyable):
    var v: Int

    def __getitem__(self, i: Int = 3) -> Int:
        print("get", i)
        return self.v

    def __setitem__(mut self, i: Int = 4, *, w: Int):
        print("set", i, w)
        self.v = w


@fieldwise_init
struct Collecting(Copyable):
    var v: Int

    def __getitem__(self, *i: Int) -> Int:
        return self.v + len(i)

    def __setitem__(mut self, *i: Int, w: Int):
        self.v = w + 10 * len(i)


@fieldwise_init
struct Raising(Copyable):
    var v: Int

    def __getitem__(self) raises -> Int:
        if self.v > 5:
            raise Error("get")
        return self.v

    def __setitem__(mut self, w: Int) raises:
        if w == 3:
            raise Error("set")
        self.v = w


trait Readable:
    def __getitem__(self, i: Int = 5) -> Int:
        ...


@fieldwise_init
struct Offset(Copyable, Readable):
    var v: Int

    def __getitem__(self, i: Int = 5) -> Int:
        return self.v + i


def through_a_bound[T: Readable](t: T) -> Int:
    return t[] + t[1]


def bump(mut x: Int):
    x += 100


def main():
    var cell = Cell(3)
    cell[] = 6
    cell[] += 1
    bump(cell[])
    var x = 0
    bump(x)
    cell[], x = 7, 8
    print(cell[], cell.v, x)

    var defaulted = Defaulted(3)
    defaulted[] = 6
    defaulted[] += 1
    defaulted[1] = 9
    print(defaulted[], defaulted.v)

    var collecting = Collecting(1)
    collecting[] = 3
    collecting[] += 3
    collecting[1, 2] = collecting[]
    print(collecting.v)

    var raising = Raising(2)
    try:
        raising[] += 1
    except e:
        print(e, raising.v)
    try:
        raising[] = 7
        raising[] += 1
    except e:
        print(e, raising.v)

    print(through_a_bound(Offset(10)))
