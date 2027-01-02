# A nested `def` with no capture list, or an empty one, is a function: a sibling
# calls it by name and reads it as a value, and never captures it. One with a
# default convention is a closure even when it captures nothing. A closure keeps
# the enclosing parameters a sibling it names reads, and each instance its own.


struct Scale(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def run(self, m: Int) -> Int:
        def shifted(y: Int) -> Int:
            return y + 7

        def scaled(y: Int) {imm} -> Int:
            return shifted(y) + m + self.n

        return scaled(1)


def applied[F: def(Int) -> Int](f: F) -> Int:
    return f(3)


def listed(n: Int) -> Int:
    def inner(y: Int) -> Int:
        return y + 7

    def sibling(y: Int) {imm n} -> Int:
        return inner(y) + n

    return sibling(1)


def in_memory(s: String) -> Int:
    def inner(y: Int) -> Int:
        return y + 7

    def sibling(y: Int) {imm} -> Int:
        return inner(y) + s.byte_length()

    return sibling(1)


def generic[T: Writable](n: Int, v: T):
    def show(y: Int):
        print("show", y)

    def each(y: Int) {imm}:
        show(y)
        print("each", v)

    each(n)


def in_loop(n: Int) -> Int:
    var total = 0
    for i in range(2):

        def inner(y: Int) -> Int:
            return y + 1

        def sibling(y: Int) {imm} -> Int:
            return inner(y) + i

        total += sibling(n)
    return total


def as_value(n: Int) -> Int:
    def inner(y: Int) -> Int:
        return y + 7

    def capturing(y: Int) {imm} -> Int:
        var g = inner
        return g(y) + n

    def empty(y: Int) {} -> Int:
        var g = inner
        return g(y)

    def unlisted(y: Int) -> Int:
        var g = inner
        return g(y) + inner(y)

    return capturing(1) + empty(n) + unlisted(n)


def bracketed(n: Int) -> Int:
    def inner[m: Int](y: Int) -> Int:
        return y + m

    def capturing(y: Int) {imm} -> Int:
        var g = inner[7]
        return g(y) + inner[2](y) + n

    def unlisted(y: Int) -> Int:
        var g = inner[7]
        return g(y)

    return capturing(1) + unlisted(n)


def in_a_closure(n: Int, s: String) -> Int:
    def around(y: Int) {imm} -> Int:
        def plain(z: Int) -> Int:
            return z * 3

        def generic[m: Int](z: Int) -> Int:
            return z + m

        def capturing(z: Int) {imm} -> Int:
            var f = generic[5]
            var h = plain
            return plain(z) + n + f(z) + h(z) + generic[2](z)

        var k = generic[1]
        return capturing(y) + k(y) + s.byte_length()

    return around(1)


def captures_nothing(n: Int) -> Int:
    def double(y: Int) {imm} -> Int:
        return y * 2

    def over(y: Int) {imm} -> Int:
        return double(y) + n

    def named(y: Int) {imm double} -> Int:
        return double(y)

    var thrice = lambda (y: Int) {imm} -> Int: y * 3

    def over_lambda(y: Int) {imm} -> Int:
        return thrice(y) + n

    return over(1) + applied(double) + named(5) + over_lambda(1)


def in_loop_index[n: Int](s: Int) -> Int:
    var total = 0
    comptime for i in range(n):

        def inner(y: Int) -> Int:
            return y * 2

        def sibling(y: Int) {imm} -> Int:
            return inner(y) + s + i

        total += sibling(1)
    return total


def keyed[k: Int](n: Int) -> Int:
    def inner(y: Int) -> Int:
        return y + k

    def through(y: Int) -> Int:
        return inner(y) * 2

    def sibling(y: Int) {imm n} -> Int:
        return inner(y) + n

    def by_value(y: Int) {imm n} -> Int:
        var g = inner
        return g(y) + n

    def around(y: Int) {imm n} -> Int:
        def deep(z: Int) {imm y} -> Int:
            return through(z) + y

        return deep(y) + n

    return sibling(1) + by_value(2) * 100 + around(3) * 10000


def keyed_twice[k: Int](n: Int) -> Int:
    def middle[j: Int](m: Int) -> Int:
        def inner(y: Int) -> Int:
            return y + k * 10 + j * 100

        def sibling(y: Int) {imm m} -> Int:
            return inner(y) + m

        return sibling(1)

    return middle[3](n) + middle[4](n)


def keyed_by_type[T: Writable, U: Copyable & Writable](t: T, u: U, n: Int):
    def inner(x: T, y: U):
        print("inner", x, y)

    def sibling(x: T) {imm u, imm n}:
        inner(x, u)
        print(n)

    sibling(t)


def keyed_by_index[c: Int](n: Int) -> Int:
    var total = 0
    comptime for i in range(c):

        def inner(y: Int) -> Int:
            return y * i

        def sibling(y: Int) {imm n} -> Int:
            return inner(y) + n

        total += sibling(5)
    return total


def main():
    print(Scale(3).run(2))
    print(listed(2))
    print(in_memory("ab"))
    generic(2, "a")
    print(in_loop(2))
    print(as_value(2))
    print(bracketed(2))
    print(in_a_closure(2, "abc"))
    print(captures_nothing(2))
    print(in_loop_index[3](4))
    print(keyed[7](2), keyed[1](2))
    print(keyed_twice[2](5))
    keyed_by_type("a", 2, 3)
    keyed_by_type(1.5, "b", 4)
    print(keyed_by_index[3](1))
