# `SIMD.is_power_of_two` is its declared member, whose `where
# Self.dtype.is_integral()` clause rejects a floating-point call, as at the
# pin.
# expect: invalid call to 'is_power_of_two': violated constraint
def main():
    var f = SIMD[DType.float32, 2](1.0, 2.0)
    print(f.is_power_of_two())
