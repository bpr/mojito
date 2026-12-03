# A slice literal is the construction of its parameter's type, an index
# like any other: a sliced value `__getitem__` result used as a mutable
# place is loaded, modified, and stored back through `__setitem__`, and an
# augmented store passes one memory-only index, a slice's construction or
# a named key, by address to both its getter and its setter.
@fieldwise_init
struct W(Copyable, Movable):
    var x: Int

    def bump(mut self):
        self.x += 1


struct Shelf:
    var w: W

    def __init__(out self):
        self.w = W(0)

    def __getitem__(self, sl: Slice) -> W:
        print("get", sl.start.or_else(-1))
        return self.w.copy()

    def __setitem__(mut self, sl: Slice, value: W):
        print("set", sl.start.or_else(-1))
        self.w = value.copy()

    def __getitem__(self, i: Int, sl: Slice) -> W:
        print("get", i)
        return self.w.copy()

    def __setitem__(mut self, i: Int, sl: Slice, value: W):
        print("set", i)
        self.w = value.copy()


def bump(mut w: W):
    w.x += 10


struct Key(Copyable, Movable):
    var n: Int
    var tag: String

    def __init__(out self, n: Int):
        self.n = n
        self.tag = "k"


struct Cells:
    var x: List[Int]

    def __init__(out self):
        self.x = [1, 2, 3, 4]

    def __getitem__(self, span: Slice) -> Int:
        return self.x[span.start.value()]

    def __setitem__(mut self, span: Slice, value: Int):
        self.x[span.start.value()] = value

    def __getitem__(self, *, kw: Slice) -> Int:
        return self.x[kw.start.value()]

    def __setitem__(mut self, *, kw: Slice, value: Int):
        self.x[kw.start.value()] = value

    def __getitem__(self, i: Int, s: Slice) -> Int:
        return self.x[i]

    def __setitem__(mut self, i: Int, s: Slice, value: Int):
        self.x[i] = value

    def __getitem__(self, k: Key) -> Int:
        return self.x[k.n]

    def __setitem__(mut self, k: Key, value: Int):
        self.x[k.n] = value


def main():
    var s = Shelf()
    s[0:2].bump()
    print(s.w.x)
    bump(s[1:])
    print(s.w.x)
    s[3, 1:].x = 5
    print(s.w.x)

    var c = Cells()
    c[1:3:1] += 10
    c[kw=2:3:1] += 20
    c[3, 1:2:1] += 30
    var k = Key(0)
    c[k] += 40
    print(c.x[0], c.x[1], c.x[2], c.x[3])
