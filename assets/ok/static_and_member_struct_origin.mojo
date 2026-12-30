# A struct's origin parameter reaches a result typed by the struct: a static
# method called on the bare name takes it from its argument, and a generic call
# returning the iterator a member names keeps the iterator's own.
struct View[o: Origin[mut=True]]:
    var r: Pointer[Int, Self.o]

    def __init__(out self, ref[Self.o] x: Int):
        self.r = Pointer(to=x)

    @staticmethod
    def make(ref[Self.o] x: Int) -> View[Self.o]:
        return View[Self.o](x)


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


def static_call() -> Int:
    var z = 1
    var u = View.make(z)
    var w = View[origin_of(z)].make(z)
    u = w^
    z = 5
    return u.r[]


def member() -> Int:
    var x = 3
    var t = iter(Twice(x))
    t = Twice(x)
    var total = 0
    for c in t:
        total += c
    return total


def main():
    print(static_call())
    print(member())
