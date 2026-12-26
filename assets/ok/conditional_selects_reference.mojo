# A conditional over two places of one type yields a reference to the one it
# selects, as upstream's `handleTwoMValues` does: a move-only value is
# borrowed, a mutable one written through, and only a consumer that owns its
# value copies, both owners staying alive through the borrow. An arm its own
# branch builds, or a second type, makes the conditional an owned value.


struct Item(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del item", self.n)

    def bump(mut self):
        self.n += 10


struct Value(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, copy: Self):
        self.n = copy.n
        print("copy", self.n)

    def __deinit__(deinit self):
        print("del", self.n)


struct Holder:
    var first: Item
    var second: Item

    def __init__(out self):
        self.first = Item(1)
        self.second = Item(2)

    def grow(mut self, c: Bool):
        (self.first if c else self.second).bump()
        (self.first if c else self.second).n += 1


def yes() -> Bool:
    return True


def show(item: Item):
    print("show", item.n)


def own(var value: Value):
    print("own", value.n)


def either(ref a: Item, ref b: Item, c: Bool) -> ref[a, b] Item:
    return a if c else b


def two(mut a: List[Int], b: List[Int]):
    a.append(b[0])


def main():
    var h = Holder()
    h.grow(True)
    h.grow(False)
    show(h.first if yes() else h.second)
    var a = Item(3)
    var b = Item(4)
    show(a if yes() else b)
    (a if yes() else b).n = 7
    ref r = a if not yes() else b
    r.bump()
    print(a.n, b.n)
    either(a, b, False).n = 5
    print(b.n)

    var x = Value(1)
    var y = Value(2)
    print("borrowed", (x if yes() else y).n)
    var c = x if yes() else y
    print("copied", c.n)
    own(c if yes() else Value(3))
    x = y if yes() else x
    own(x if yes() else y)

    var l: List[Int] = [1, 2]
    var m: List[Int] = [3]
    var out: List[Int] = []
    two(out, l if yes() else m)
    for ref e in l if yes() else m:
        e += 1
    print(l[0], l[1], m[0], len(out), len(m if yes() else l))
    print("end")
