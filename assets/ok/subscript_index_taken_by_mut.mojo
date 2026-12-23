# A subscript index an accessor takes by `mut` is evaluated once and passed
# as its place: the getter's write is seen by the setter, each accessor taking
# the place by a reference of its own, or converting or copying what it reads
# there. The index is a local, a field, a `mut` parameter, a `ref` binding of
# a list's element, or a subscript returning a reference; the operation is an
# augmented store or a write-back.
struct Key(Copyable, Movable):
    var x: Int
    var s: String

    @implicit
    def __init__(out self, x: Int):
        self.x = x
        self.s = "k"


struct Both(Movable):
    var a: Int

    def __init__(out self):
        self.a = 1

    def __getitem__(self, mut k: Int) -> Int:
        k += 1
        print("get", k)
        return self.a

    def __setitem__(mut self, mut k: Int, v: Int):
        k += 1
        print("set", k, v)
        self.a = v


struct Getter(Movable):
    var a: Int

    def __init__(out self):
        self.a = 1

    def __getitem__(self, mut k: Key) -> Int:
        k.x += 1
        print("get", k.x)
        return self.a

    def __setitem__(mut self, k: Key, v: Int):
        print("set", k.x, v)
        self.a = v


struct Setter(Movable):
    var a: Int

    def __init__(out self):
        self.a = 1

    def __getitem__(self, k: Int) -> Int:
        print("get", k)
        return self.a

    def __setitem__(mut self, mut k: Int, v: Int):
        k += 1
        print("set", k, v)
        self.a = v


struct Converting(Movable):
    var a: Int

    def __init__(out self):
        self.a = 1

    def __getitem__(self, k: Key) -> Int:
        print("get", k.x)
        return self.a

    def __setitem__(mut self, mut k: Int, v: Int):
        k += 1
        print("set", k, v)
        self.a = v


struct Slot(TrivialRegisterPassable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __getitem__(mut self, i: Int) -> Int:
        self.n += 1
        print("get", i, self.n)
        return self.n

    def __setitem__(self, i: Int, v: Int):
        print("set", i, self.n, v)


def bump(mut x: Int):
    x += 10


def places(mut m: Int) -> Int:
    var both = Both()
    var t = (3, 4)
    both[m] += 5
    bump(both[m])
    both[t[0]] += 5
    bump(both[t[1]])
    return both.a + t[0] + t[1]


def elements() -> Int:
    var both = Both()
    var setter = Setter()
    var xs = [3, 4]
    ref r = xs[0]
    both[r] += 5
    bump(both[r])
    setter[r] += 5
    bump(setter[r])
    both[xs[1]] += 5
    bump(both[xs[1]])
    return both.a + setter.a + xs[0] + xs[1]


def keys() -> Int:
    var getter = Getter()
    var key = Key(1)
    ref r = key
    getter[key] += 5
    bump(getter[r])
    var ks = [Key(5)]
    getter[ks[0]] += 5
    bump(getter[ks[0]])
    return getter.a + key.x + ks[0].x


def converted() -> Int:
    var c = Converting()
    var i = 3
    c[i] += 5
    bump(c[i])
    return c.a + i


# A `ref` binding's receiver the getter writes is read again for the setter.
def receiver() -> Int:
    var slots = [Slot(3)]
    ref r = slots[0]
    r[1] += 5
    bump(r[2])
    return slots[0].n


def main():
    var m = 1
    print(places(m), m)
    print(elements())
    print(keys())
    print(converted())
    print(receiver())
