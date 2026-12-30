# An operator over a parameter that is a literal of any value is the literal
# operator over its type's `value`: a declared type that spells it is the one a
# call gives once the literal is known.


struct Box[v: IntLiteral[_]]:
    def __init__(out self):
        pass

    def show(self):
        print(Self.v)


struct Scale[v: FloatLiteral[_]]:
    def __init__(out self):
        pass

    def show(self):
        print(Self.v)


def grown[v: IntLiteral[_]](b: Box[v]) -> Box[v * 2 + 1]:
    return Box[v * 2 + 1]()


def negated[v: IntLiteral[_]](b: Box[v]) -> Box[-v]:
    return Box[-v]()


def inverted[v: IntLiteral[_]](b: Box[v]) -> Box[~v]:
    return Box[~v]()


def halved[v: FloatLiteral[_]](s: Scale[v]) -> Scale[-v / 2.0]:
    return Scale[-v / 2.0]()


def above[a: IntLiteral[_], b: IntLiteral[_]]() -> Bool where a > b:
    return a != b


def ordered[a: UInt, b: UInt]() -> UInt:
    comptime distance = a - b
    return distance + b


def main():
    var b = Box[4]()
    var c: Box[9] = grown(b)
    var d: Box[-4] = negated(b)
    var e: Box[-5] = inverted(b)
    c.show()
    d.show()
    e.show()
    var s: Scale[-1.25] = halved(Scale[2.5]())
    s.show()
    print(above[3, 2]())
    print(ordered[7, 9]())
    # The pin gives `0` to each of these.
    comptime left = 1 << -1
    comptime right = 8 >> -2
    comptime quotient = 7 // 0
    comptime remainder = 7 % 0
    print(left, right, quotient, remainder)
