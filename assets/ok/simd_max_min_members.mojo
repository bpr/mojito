# `SIMD`'s `MAX`, `MIN`, `MAX_FINITE`, and `MIN_FINITE` are upstream's
# `comptime` members over `std.utils.numerics`: read on a `SIMD`
# application, a sized alias, `Int`/`UInt`, a `comptime` alias, `type_of`,
# and `Scalar[dt]` in a generic, in a `comptime` binding, a `comptime if`,
# and a parameter argument, and the numerics functions called directly.
# Float32's finite limits are compared rather than printed, since float
# text differs from the pin's (R159).
from std.utils.numerics import (
    inf,
    max_finite,
    max_or_inf,
    min_finite,
    min_or_neg_inf,
    neg_inf,
)


@fieldwise_init
struct Tag[v: Int8]:
    pass


def top[dt: DType]() -> Scalar[dt]:
    return Scalar[dt].max


def lo[dt: DType, n: SIMDLength](x: SIMD[dt, n]) -> SIMD[dt, n]:
    return type_of(x).min


def main():
    print(SIMD[DType.int32, 1].max)
    print(
        Float32.max,
        Float32.min,
        Float32.max_finite == Float32(3.4028235e38),
        Float32.min_finite == -Float32(3.4028235e38),
    )
    print(Int.max, Int.min, UInt8.max, UInt8.min, Int8.min_finite)
    print(SIMD[DType.int16, 4].max)
    print(Float16.max_finite, Scalar[DType.bool].max, Scalar[DType.bool].min)
    print(UInt.max, Int64.max, Int32.min, UInt64.max)
    comptime T = Int
    print(T.max)
    var v = Float32(1)
    print(type_of(v).max, v)
    print(SIMD[DType.float32, 2].min)
    comptime m = UInt16.max
    print(m)
    print(top[DType.uint16](), top[DType.float32]())
    print(lo(SIMD[DType.int8, 2](1)))
    comptime if Int8.max == 127:
        print("yes")
    var t = Tag[Int8.max]()
    _ = t^
    print(Int.max - 1, UInt8.max // 2)
    var x = Int32(5)
    print(min(x, Int32.max))
    print(
        max_finite[DType.uint64](),
        min_finite[DType.int64](),
        max_or_inf[DType.uint8](),
        min_or_neg_inf[DType.float64](),
    )
    print(inf[DType.float64](), neg_inf[DType.float16]())
    print(max_finite[DType.bool](), min_finite[DType.float16]())
