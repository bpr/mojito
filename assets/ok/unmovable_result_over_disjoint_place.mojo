# A result that cannot be moved is constructed in the assignment's target,
# which its arguments may not reach: a sibling field, another variable, and an
# `Int` passed by value do not.
struct Buf(Movable where False):
    var n: Int
    var t: String

    def __init__(out self, n: Int):
        self.n = n
        self.t = String("t")

    def __init__(out self, *, v: StringSpan):
        self.n = v.byte_length()
        self.t = String(v)

    def __deinit__(deinit self):
        print("del", self.n, self.t)


struct Pair(Movable where False):
    var a: Buf
    var b: Buf

    def __init__(out self):
        self.a = Buf(1)
        self.b = Buf(5)


def rebuild(b: Buf, out r: Buf):
    r = Buf(b.n + 1)


def number(n: Int, out r: Buf):
    r = Buf(n + 10)


def main():
    var p = Pair()
    p.a = rebuild(p.b)
    print(p.a.n)
    var q = Pointer(to=p)
    q[].b = rebuild(q[].a)
    print(p.b.n)
    var b = Buf(2)
    b = number(b.n)
    print(b.n)
    b = Buf(v=String(b.t.rstrip()))
    print(b.n)
