# The iterator a parameterized member names keeps the origin of the struct it is
# read from.
# expect: cannot implicitly convert 'Twice[origin_of(z)]' value to 'Twice[origin_of(x)]'
struct Twice[o: ImmOrigin](ImplicitlyCopyable, Iterable, Iterator):
    comptime Element = Int
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ]: Iterator = Self
    var p: Pointer[Int, Self.o]
    var left: Int

    def __init__(out self, ref[Self.o] x: Int):
        self.p = Pointer(to=x)
        self.left = 2

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self

    def __next__(mut self) raises StopIteration -> Int:
        if self.left == 0:
            raise StopIteration()
        self.left -= 1
        return self.p[]


def main():
    var x = 3
    var t = iter(Twice(x))
    var z = 9
    t = Twice(z)
