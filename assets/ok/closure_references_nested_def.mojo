# A `def` that captures nothing, nested in a closure and passed as a
# compile-time argument, is bound to the parameters of the closure it names,
# beside one the closure does not name.


def apply[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


def run[n: Int, unused: Int]():
    var k = 3

    def outer(x: Int) {imm k}:
        def helper(y: Int) -> Int:
            return y * n

        def offset[m: Int](y: Int) -> Int:
            return y * n + m

        print(apply[helper](x) + k, apply[offset[5]](x))
        print(apply[lambda (y: Int) -> Int: y - n](x))

    outer(4)


struct Scaled[unused: Int, n: Int]:
    def __init__(out self):
        pass

    def go(self):
        var k = 3

        def outer[a: Int, b: Int](x: Int) {imm k}:
            def middle(z: Int) {imm k}:
                def helper[q: Int](y: Int) -> Int:
                    return y * Self.n + b + q

                print(apply[helper[10]](z) + k)

            middle(x)

        outer[7, 100](4)


def in_a_loop[unused: Int, n: Int]():
    var k = 3
    comptime for i in range(2):

        def outer(x: Int) {imm k}:
            def helper(y: Int) -> Int:
                return y * n + i

            print(apply[helper](x) + k)

        outer(4)


def main():
    run[2, 9]()
    run[3, 9]()
    Scaled[9, 2]().go()
    in_a_loop[9, 2]()
