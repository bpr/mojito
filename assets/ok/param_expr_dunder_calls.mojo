# A `//`, `%`, or `**` of an `Int` is a call of `SIMD`'s dunder, which a type
# argument keeps over closed operands too, so `Buf[8 // Int(2)]` is the type of
# `Buf[n // 2]` at `n = 8`. A `SIMDLength` beside an `Int` is converted first.
struct Buf[n: Int](Copyable, Movable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value


comptime HALF = Int(8) // 2


def remainder[n: Int](x: Buf[n % 2 + 0]) -> Buf[n % 2]:
    return x.copy()


def of_literal[
    n: Int
](x: Buf[2**n], y: Buf[7 // n], z: Buf[7 % n]) -> Buf[2**n]:
    print(y.value, z.value)
    return x.copy()


def of_length[
    w: SIMDLength
](x: Buf[8 // Int(w)], y: Buf[8 % Int(w)]) -> Buf[8 // w]:
    print(y.value)
    return x.copy()


def lengths[w: SIMDLength, n: Int]() -> Int:
    comptime a = n // w
    comptime b = w % n
    comptime c = n % w
    comptime d = n ** Int(w)
    return a + 10 * b + 100 * c + 1000 * d


def main():
    print(remainder[3](Buf[Int(3) % 2](4)).value)
    print(
        of_literal[3](
            Buf[2 ** Int(3)](1), Buf[7 // Int(3)](2), Buf[7 % Int(3)](3)
        ).value
    )
    print(
        of_length[2](
            Buf[8 // Int(SIMDLength(2))](1), Buf[8 % Int(SIMDLength(2))](2)
        ).value
    )
    print(lengths[4, 9](), lengths[7, 3]())
    var x: Buf[HALF] = Buf[Int(8) // 2](5)
    print(x.value, SIMD[DType.int32, HALF](1))
