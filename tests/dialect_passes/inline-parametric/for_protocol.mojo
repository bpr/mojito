from std.iter import Iterator, StopIteration


struct It(Copyable, Iterable, Iterator):
    comptime Element = Int
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self
    var i: Int
    var n: Int

    def __init__(out self, n: Int):
        self.i = 0
        self.n = n

    @always_inline
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @always_inline
    def __next__(mut self) raises StopIteration -> Int:
        self.i += 1
        return self.n + self.i


struct Bounded(Copyable, Iterable, Iterator):
    comptime Element = Int
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ] = Self
    var left: Int

    def __init__(out self, n: Int):
        self.left = n

    @always_inline
    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self.copy()

    @always_inline
    def __next__(mut self) raises StopIteration -> Int:
        if self.left == 0:
            raise StopIteration()
        self.left -= 1
        return self.left


@always_inline
def first(x: Int) -> Int:
    var s = x
    for i in It(x):
        s += i
        break
    return s


@always_inline
def walked(x: Int) -> Int:
    var s = 0
    for i in Bounded(x):
        s += i
    return s


def main():
    print(first(3), walked(4))
