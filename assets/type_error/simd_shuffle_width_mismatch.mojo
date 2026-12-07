# expect: constraint failed: size of the mask must match the output SIMD size
# A shuffle mask has one index per receiver lane, since `shuffle` returns
# `Self`: `_shuffle_variadic` asserts the count before it builds the mask's
# `Array` at the receiver's width, as at the pin. Widening is `join`.
def main():
    var v = SIMD[DType.int32, 2](10, 20)
    print(v.shuffle[0, 1, 1, 0]())
