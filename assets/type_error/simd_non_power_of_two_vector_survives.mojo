# expect: SIMD vector length must be a power of two between 1 and 2^15, found '!kgen.simd<3, si32>'
# `SIMD[DType.int32, 3]` may be named and constructed, but a three-lane value
# that survives to the elaborated program is refused by the `KGENVerifier`
# pass, as at the pin.
def main():
    var w = SIMD[DType.int32, 3](1, 2, 3)
    print(w + w)
