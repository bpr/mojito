# expect: SIMD vector length must be a power of two between 1 and 2^15, found '!kgen.simd<3, si32>'
# A generic width binds per call. `_simd_construction_checks` folds away, but
# the instance's three-lane splat survives, whose vector length the
# `KGENVerifier` pass refuses, as at the pin.
def splat[w: SIMDLength](value: Int) -> SIMD[DType.int32, w]:
    return SIMD[DType.int32, w](value)

def main():
    var bad = splat[3](7)
    print(bad)
