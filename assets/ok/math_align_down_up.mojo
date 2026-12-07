# `std.math`'s `align_down` and `align_up`, elementwise over integral
# lanes, at run time and compile time.
from std.math import align_down, align_up


def main():
    print(align_down(17, 8), align_up(17, 8), align_down(16, 8), align_up(16, 8))
    comptime aligned = align_down(100, 32)
    print(aligned)
    print(
        align_down(SIMD[DType.int32, 4](1, 9, 17, 33), SIMD[DType.int32, 4](8))
    )
    print(align_up(UInt8(5), UInt8(4)))
