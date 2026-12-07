# `Array(fill_with=)` and `List(length=, fill_with=)` as at the pin: the
# array's batched stores over `align_down` (a 200-element `Int` array runs
# three 32-element batches and an 8-element remainder), and the raising
# overloads, which destroy the elements already written before they
# propagate the callable's error, typed or bare.
@fieldwise_init
struct FillError(Movable, Writable):
    def write_to(self, mut writer: Some[Writer]):
        writer.write("FillError")


@fieldwise_init
struct Loud(Movable, Writable):
    var v: Int

    def __deinit__(deinit self):
        print("drop", self.v)

    def write_to(self, mut writer: Some[Writer]):
        writer.write(self.v)


def square(i: Int) -> Int:
    return i * i


def loud_until_two(i: Int) raises FillError -> Loud:
    if i == 2:
        raise FillError()
    return Loud(i)


def offset_until_three(i: Int) raises -> Int:
    if i == 3:
        raise "offset failure"
    return i + 100


def main():
    print(Array[Int, 5](fill_with=square))
    var big = Array[Int, 200](fill_with=square)
    print(big[0], big[63], big[64], big[199], len(big))
    var wide = Array[SIMD[DType.float64, 8], 70](
        fill_with=lambda (i: Int) -> SIMD[DType.float64, 8]: SIMD[
            DType.float64, 8
        ](Float64(i))
    )
    print(wide[69][7], wide[33][0])

    try:
        print(Array[Int, 3](fill_with=offset_until_three))
        print(Array[Int, 5](fill_with=offset_until_three))
    except e:
        print("caught", e)
    try:
        var loud = Array[Loud, 4](fill_with=loud_until_two)
        print(loud)
    except e:
        print("caught", e)

    var squares = List(length=5, fill_with=lambda (i: Int) -> Int: i * i)
    print(squares)
    try:
        var loud = List(length=4, fill_with=loud_until_two)
        print(len(loud))
    except e:
        print("caught", e)
    try:
        print(List(length=3, fill_with=offset_until_three))
        print(List(length=4, fill_with=offset_until_three))
    except e:
        print("caught", e)
