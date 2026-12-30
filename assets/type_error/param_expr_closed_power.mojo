# expect: expected Buf[9], found Buf[(3 ** 2)]
# A power of an `Int` is a call of `SIMD.__pow__`, which is not
# `@always_inline("builtin")`, so a type argument holds the call over closed
# operands too: the pinned Mojo does not fold it to 9.
struct Buf[n: Int](Copyable, Movable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value


def main():
    var a: Buf[9] = Buf[Int(3) ** 2](1)
    print(a.value)
