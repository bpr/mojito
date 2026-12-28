# A function type's parameters are matched by position but their names are part
# of the type, as at the pin: `def[e: DType, …]` is not `def[d: DType, …]`.
# expect: type mismatch
from std.collections import OptionalReg

comptime Lane = def[d: DType, w: SIMDLength, //](SIMD[d, w]) thin -> SIMD[d, w]
comptime Other = def[e: DType, v: SIMDLength, //](SIMD[e, v]) thin -> SIMD[e, v]


def main():
    var first = OptionalReg[Lane](None)
    var second: OptionalReg[Other] = first
    print(second.__bool__())
