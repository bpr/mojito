# A `rebind` nothing reads is erased before any instance judges it, as the
# pin's cleanup erases `kgen.rebind`, which has no memory effect: `g[2]`
# rebinds a two-lane vector to four lanes and still runs.
def g[n: Int](x: SIMD[DType.int32, n]):
    _ = rebind[SIMD[DType.int32, 4]](x)
    print("ran")


def main():
    g[2](SIMD[DType.int32, 2](1))
