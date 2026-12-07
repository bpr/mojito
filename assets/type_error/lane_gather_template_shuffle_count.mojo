# expect: constraint failed: size of the mask must match the output SIMD size
# A template-served shuffle's mask has one index per lane of the instance's
# receiver; the instance whose width the mask misses fails, as at the pin,
# on `_shuffle_variadic`'s count assertion, before its mask `Array` reads
# past the lanes given.
def swap[dt: DType, w: Int](v: SIMD[dt, w]) -> SIMD[dt, w]:
    return v.shuffle[1, 0]()


def main():
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    print(swap[DType.int32, 4](v))
