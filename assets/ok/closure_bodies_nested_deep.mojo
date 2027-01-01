# Closures nested four deep, each of whose bodies is emitted a statement at a
# time: a capture the list does not name, first named after another statement, a
# capture-free `def` in the third one, and the closures of an arm never taken.


def late() -> Int:
    var a = 1
    var b = 2
    var c = 3

    def one(x: Int) {imm} -> Int:
        var t = x
        if x > 1:
            t += c

        def two(y: Int) {imm} -> Int:
            return y + a

        t += two(1)
        t += b
        return t

    return one(1) * 100 + one(2)


def deep():
    var a = 1
    var b = 2

    def one(x: Int) {mut a, var b} -> Int:
        def two(y: Int) {mut a, var b} -> Int:
            def helper(z: Int) -> Int:
                return z * 2

            def three(z: Int) {mut a} -> Int:
                a += helper(z)
                return a

            return three(y) + b

        if x > 1:
            return two(x) + two(1)
        return two(x)

    print(one(1), one(2), a)


def untaken[n: Int](k: Int) -> Int:
    comptime if n > 100:
        comptime for i in range(3):

            def more(x: Int) {var k} -> Int:
                def deeper(y: Int) {var k} -> Int:
                    return y + k + i

                return deeper(x) + n

            print(more(1))
    return k + n


def main():
    print(late())  # 509
    deep()  # 5 20 9
    print(untaken[2](3))  # 5
