# A body's `comptime` binding is found in its own scope alone: a module constant
# or a parametric alias of its name reads as declared in every other body.
comptime N = 5
comptime M: Int = 6
comptime Twice[k: Int] = k * 2


struct Buf[n: Int]:
    @staticmethod
    def size() -> Int:
        return Self.n


struct Has[k: Int]:
    @staticmethod
    def get() -> Int:
        comptime N = Self.k + 1
        comptime M = 40
        return N + M + Buf[M].size()


def first() -> Int:
    comptime N = 3
    return N + Buf[N + 1].size()


def generic[T: AnyType, k: Int]() -> Int:
    comptime N: Int = 7
    comptime M = N + 1
    comptime if M == 8:
        comptime N = 100
        return N + M + k + Buf[N].size()
    return N


def block(flag: Bool) -> Int:
    var total = 0
    if flag:
        comptime N = 11
        total += N + Buf[N].size()
    return total + N + Buf[N].size()


def converted() -> UInt8:
    comptime N: UInt8 = 200
    comptime M = 2
    return N + M


def alias_name() -> Int:
    comptime Twice = 3
    return Twice


def nested() -> Int:
    def inner() {} -> Int:
        comptime M = 10
        return M + Buf[M].size()

    return inner() + M


def defaults(x: Int = N, y: Int = M) -> Int:
    return x * 10 + y


def main():
    print(first(), Has[1].get(), generic[Int, 1](), block(True), block(False))
    print(converted(), alias_name(), nested(), defaults())
    print(N, M, Buf[N].size(), Buf[M + 1].size(), Twice[4])
    var lanes = SIMD[DType.int32, N - 1](1)
    print(lanes.reduce_add())
