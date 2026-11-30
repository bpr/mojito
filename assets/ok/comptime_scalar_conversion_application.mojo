# A scalar conversion of a compile-time operand of another type is the
# application of the initializer the conversion resolves, as at the pin:
# `Int.__init__` over a `Float64` call or a `UInt` binder, `Bool.__init__`
# over a `Float64` binder, and the cast of a closed vector.
def half(x: Int) -> Float64:
    return Float64(x) / 2.0


def gen[n: Int]() -> SIMD[DType.int32, Int(half(n))]:
    return SIMD[DType.int32, Int(half(n))](1)


def from_uint[u: UInt]() -> SIMD[DType.int32, Int(u)]:
    return SIMD[DType.int32, Int(u)](1)


def truth[F: Float64, G: Bool = Bool(F)]():
    print(G)


def main():
    print(len(gen[4]()))
    print(len(from_uint[8]()))
    truth[0.0]()
    truth[2.0]()
    var v = SIMD[DType.int32, Int(UInt(3)) + 1](1)
    print(len(v))
    var w = SIMD[DType.int32, Int(Int32(2))](1)
    print(len(w))
