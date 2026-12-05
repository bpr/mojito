# expect: read of uninitialized memory
# The pin's default `-D ASSERT` mode skips the element list's arity assert, so
# too few elements read past `elems`, into the frame's next slot, which holds
# no value yet.
def main():
    var v = SIMD[DType.int32, 4](1, 2)
    print(v)
