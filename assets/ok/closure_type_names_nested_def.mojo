# A type naming a capture-free `def` nested in a closure, where another closure
# of it is declared at the type: a captured value's, a converting default's, and
# a parameter's of one never called.


def apply[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


struct Holder[f: def(Int) thin -> Int](Copyable, Movable):
    var v: Int

    @implicit
    def __init__(out self, v: Int):
        self.v = v

    def go(self) -> Int:
        return Self.f(self.v)


def captured[unused: Int, n: Int]():
    var k = 3

    def outer(x: Int) {imm k}:
        def helper(y: Int) -> Int:
            return y * n

        var h = Holder[helper](x)

        def inner(z: Int) {imm h, imm k} -> Int:
            return h.go() + z + k + apply[helper](1)

        print(inner(100))

    outer(4)


def defaulted():
    var k = 3

    def outer(x: Int) {imm k}:
        def helper(y: Int) -> Int:
            return y * 2

        def inner(z: Int, h: Holder[helper] = 4) {imm k} -> Int:
            return h.go() + k + z

        print(inner(x), inner(x, Holder[helper](1)))

    outer(4)


def uncalled[unused: Int, n: Int]():
    var k = 3

    def outer(x: Int) {imm k}:
        def helper(y: Int) -> Int:
            return y * n

        def inner(h: Holder[helper]) {imm k} -> Int:
            return k

        print(helper(x))

    outer(4)


def main():
    captured[9, 2]()
    captured[8, 3]()
    defaulted()
    uncalled[9, 2]()
