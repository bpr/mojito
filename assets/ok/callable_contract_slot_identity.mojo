# A function type names its own parameters by position, as upstream's
# signature does, so two spelled alike are one type wherever each is written.
from std.collections import OptionalReg

comptime Lane = def[d: DType, w: SIMDLength, //](SIMD[d, w]) thin -> SIMD[d, w]
comptime Again = def[d: DType, w: SIMDLength, //](SIMD[d, w]) thin -> SIMD[d, w]
comptime Deep = def[g: def[w: Int]() thin -> Int]() thin -> Int


def negate[d: DType, w: SIMDLength, //](x: SIMD[d, w]) -> SIMD[d, w]:
    return -x


def once[f: Lane]():
    print(f(SIMD[DType.int32, 2](1, 2)), f(3.5))


def forward[f: Again]():
    once[f]()


struct Tag[T: AnyType]:
    def __init__(out self):
        pass


def show(tag: Tag[def[n: Int](Array[Int, n]) thin -> None]):
    print("inline")


def show_deep(tag: Tag[Deep]):
    print("deep")


def main():
    var first = OptionalReg[Lane](None)
    var second: OptionalReg[Again] = first
    print(second.__bool__())
    forward[negate]()
    show(Tag[def[n: Int](Array[Int, n]) thin -> None]())
    show_deep(Tag[def[g: def[w: Int]() thin -> Int]() thin -> Int]())
