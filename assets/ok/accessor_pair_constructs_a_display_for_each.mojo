# An accessor pair evaluates the elements of a display index once, and each
# accessor constructs the display at its own parameter. One the getter borrows
# as a `Span` is constructed once, and the setter borrows that.


struct Key(Copyable, ImplicitlyCopyable, Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __init__(out self, *, copy: Self):
        self.id = copy.id
        print("copy", self.id)

    def __deinit__(deinit self):
        print("del", self.id)


struct Grid(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, k: List[Int]) -> Int:
        return self.n + len(k)

    def __setitem__(mut self, k: Span[Int, _], v: Int):
        self.n = v * 2 + len(k)


struct Keyed(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, k: List[Key]) -> Int:
        print("get", k[0].id)
        return self.n

    def __setitem__(mut self, k: Span[Key, _], v: Int):
        print("set", k[0].id, v)
        self.n = v


struct Viewed(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, k: Span[Key, _]) -> Int:
        print("get", k[0].id)
        return self.n

    def __setitem__(mut self, k: Span[Key, _], v: Int):
        print("set", k[0].id, v)
        self.n = v


def grow(mut x: Int):
    x += 100


def one(i: Int) -> Int:
    print("one", i)
    return i


def main():
    var g = Grid()
    g[[1, 2, 3]] += 1
    print(g.n)
    grow(g[[1, 2, 3]])
    print(g.n)
    g[[one(1), one(2)]] += one(3)
    print(g.n)

    var a = Key(1)
    var b = Key(2)
    print("-- each")
    var keyed = Keyed()
    keyed[[a, b]] += one(4)
    print("-- once")
    var viewed = Viewed()
    viewed[[Key(3)]] += one(5)
    print("end", a.id, b.id)
