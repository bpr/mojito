# A one-lane `bool` vector is a value of its own type, not a `Bool`: it is
# named, compared, and combined as a mask.

from std.reflection import reflect


struct Mask[m: SIMD[DType.bool, 1]]:
    @staticmethod
    def show():
        print(Self.m)


struct Flag[b: Bool]:
    @staticmethod
    def show():
        print(Self.b)


def bits[dtype: DType](x: Scalar[dtype]):
    comptime zero = Scalar[dtype](-0.0).to_bits()
    comptime if zero != 0:
        print("signed")
    else:
        print("unsigned")


def main():
    Mask[True].show()
    Mask[SIMD[DType.bool, 1](False)].show()
    print(reflect[Mask[True]].name())
    print(reflect[Flag[True]].name())
    comptime k = SIMD[DType.bool, 1](True)
    comptime j = SIMD[DType.bool, 1](False)
    print(k & j, k | j, ~k, k ^ j)
    print(k.eq(j), k.ne(j), k == j, k != j)
    Flag[k & j == False].show()
    bits(Float32(1))
    bits(Float64(1))
