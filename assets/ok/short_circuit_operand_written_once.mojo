# `and` and `or` evaluate their left operand once, test it where it lies, and
# copy or move it only in the arm that yields it.
struct A(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("A", v)

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy A", self.v)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        print("move A", self.v)

    def __deinit__(deinit self):
        print("end A", self.v)

    def rd(self, k: Int) -> Int:
        print("rd", self.v, k)
        return self.v

    def ow(var self, k: Int) -> Int:
        print("ow", self.v, k)
        return self.v

    def __bool__(self) -> Bool:
        print("bool", self.v)
        return self.v != 0


def n(v: Int) -> Int:
    print("n", v)
    return v


def a(v: Int) -> A:
    return A(v)


def lit() -> List[Int]:
    print("lit")
    return [1]


def y_(k: Int) -> Bool:
    print("y", k)
    return True


def owned_operands():
    var x = A(1)
    var y = A(2)
    var o = A(0)
    print("-- and places")
    print((x and y).v)
    print("-- or places")
    print((x or y).v)
    print("-- or right")
    print((o or y).v)
    print("-- and left")
    print((o and y).v)
    print("-- temps")
    print((a(1) and a(2)).v)
    print("-- or temps")
    print((a(1) or a(2)).v)
    print("-- bind")
    var z = x or y
    print("-- bind and")
    var w = x and y
    print("-- if")
    if x and y:
        print("both")
    print("-- recv")
    _ = (x or y).rd(n(1))
    print("-- recv var")
    _ = (x or y).ow(n(1))
    print("-- hat")
    var q = x^ or y
    print("-- end", z.v, w.v, q.v, y.v, o.v)


def mixed_operands() raises:
    var i = 3
    var z = 0
    var s: String = "a"
    var e: String = ""
    var l: List[Int] = [1, 2]
    print("-- int or")
    print(z or i)
    print("-- int and")
    print(i and z)
    print("-- int lit")
    print(z or 5)
    print("-- str or")
    print(e or s)
    print("-- str lit")
    print(e or "dflt")
    print("-- str and")
    print(s and "yes")
    print("-- list or")
    print(len(lit() or lit()))
    print("-- mixed")
    print(Bool(i and s))
    print("-- mixed2")
    print(Bool(lit() and i))
    print("-- chain")
    print((z or e.byte_length() or i))
    print("-- not")
    print(not (z or i), not e, not l)
    var x = A(0)
    var y = A(2)
    ref r = x
    print("-- ref or")
    print((r or y).v)
    print("-- ref or ref")
    print((y or r).v)
    print("-- field")
    var t = (A(0), A(3))
    print((t[0] or t[1]).v)
    print("-- item")
    var al = [A(0), A(4)]
    print((al[0] or al[1]).v)
    print("-- temp place")
    print((a(0) or y).v)
    print("-- place temp")
    print((x or a(5)).v)
    print("-- hat hat")
    print((x^ or y^).v)
    print("-- while")
    var k = 2
    while k and y_(k):
        k -= 1
    print("-- bool and")
    print(k == 0 and n(1) > 0)


def main() raises:
    owned_operands()
    mixed_operands()
