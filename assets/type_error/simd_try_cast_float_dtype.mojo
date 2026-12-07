# `SIMD.try_cast` takes integral dtypes only: its `where` clause rejects a
# floating-point source, as at the pin.
# expect: invalid call to 'try_cast': violated constraint
def main() raises:
    print(Float32(1.5).try_cast[.int32]())
