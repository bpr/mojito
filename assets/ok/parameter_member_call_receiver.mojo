# A struct parameter or `comptime` member read through a call result still
# runs the call, once and in order, wherever the read stands: alone, under
# an operator, as an argument, and under a builtin conversion that folds a
# compile-time operand (`Int(make_vector().length)`). A call whose result
# is the conversion's operand runs at run time, never at compile time.
struct D[n: Int]:
    comptime K = 7
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __deinit__(deinit self):
        print("del", self.x)


def make_d(x: Int) -> D[5]:
    print("make_d", x)
    return D[5](x)


def make_vector() -> SIMD[DType.int8, 4]:
    print("make_vector")
    return SIMD[DType.int8, 4](1)


def make_length() -> SIMDLength:
    print("make_length")
    return 4


def take(x: Int) -> Int:
    return x + 1


def main():
    print(make_d(1).n)
    print(make_d(2).K)
    print(make_d(3).n + 1)
    print(take(make_d(4).n))
    print(Int(make_d(5).n) * 2)
    print(Float64(make_d(6).n))
    print(SIMD[DType.int32, 1](make_d(7).n))
    print("lengths")
    print(Int(make_vector().length))
    print(UInt(make_vector().length))
    print(Int(make_vector().length) + 1)
    print(make_vector().length == 4)
    print("conversion")
    print(Int(make_length()))
