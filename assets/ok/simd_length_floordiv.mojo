# `SIMDLength.__floordiv__` is builtin over `index.floordivs`, so a quotient of
# lengths folds where it is written, rounds toward negative infinity, and by one
# is its dividend.
def tag[n: Int]():
    print("tag", n)


def quotients[w: SIMDLength, n: Int]():
    comptime a = SIMDLength(8) // w
    comptime b = w // n
    comptime c = (w - 9) // 2
    tag[Int(a)]()
    tag[Int(b)]()
    tag[Int(c)]()
    tag[w // 3]()


def upper[
    w: SIMDLength
](v: SIMD[DType.int32, w]) -> SIMD[DType.int32, w // 2]:
    return v.slice[w // 2, offset=w // 2]()


def same[
    w: SIMDLength
](v: SIMD[DType.int32, w // 1]) -> SIMD[DType.int32, w]:
    return v


def main():
    quotients[4, 3]()
    quotients[7, -2]()
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    print(upper(v), same[4](v))
    var x = SIMDLength(-7)
    print(Int(x // 2), Int(x // SIMDLength(-2)), Int(SIMDLength(7) // 2))
