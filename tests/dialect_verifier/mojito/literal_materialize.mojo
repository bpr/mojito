# A literal converted to a lane that holds it: a float literal to a float
# lane, to a vector's, and to one only an instance knows, and an integer
# literal to an integer lane, a float lane, and a `bool` vector's. The
# emitter calls `SIMD.__init__` for a float literal, so the conversions in
# `floats`, `vectors`, and `symbolic` are written by hand, as the `bool` one
# in `widens` is. The `literal_materialize_*` error cases are this module
# with one type edited.


def floats() -> Float32:
    var f: Float32 = 0.5
    return f


def vectors() -> SIMD[DType.float32, 4]:
    var f: SIMD[DType.float32, 4] = 0.5
    return f


def symbolic[dtype: DType]() -> Scalar[dtype]:
    return Scalar[dtype](0.5)


def ints() -> Int:
    var i: Int = 3
    return i


def widens() -> Float32:
    var f: Float32 = 3
    return f


def main():
    print(floats(), vectors(), symbolic[DType.float32](), ints(), widens())
