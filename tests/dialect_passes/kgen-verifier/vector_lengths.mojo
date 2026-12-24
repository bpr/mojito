# A function taking a vector, one taking a struct holding a vector, and one
# taking a struct whose type argument is a vector no field holds, which the
# pin runs whatever its length. The error cases are the first two with the
# length edited: `length_not_a_power_of_two`, `length_zero`,
# `length_negative`, and `length_too_large` in the argument, and
# `length_in_a_field` in the struct's field.
@fieldwise_init
struct Holder:
    var v: SIMD[DType.float32, 4]
    var n: Int


@fieldwise_init
struct Phantom[T: AnyType]:
    var n: Int


@no_inline
def four(v: SIMD[DType.float32, 4], n: Int) -> Int:
    return n


@no_inline
def held(h: Holder) -> Int:
    return h.n


@no_inline
def phantom(p: Phantom[SIMD[DType.float32, 3]]) -> Int:
    return p.n


def main():
    print(four(SIMD[DType.float32, 4](1.0), 2))
    print(held(Holder(SIMD[DType.float32, 4](1.0), 3)))
    print(phantom(Phantom[SIMD[DType.float32, 3]](4)))
