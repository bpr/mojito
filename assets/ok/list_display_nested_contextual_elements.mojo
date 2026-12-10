# A list display at a `List` type is its literal constructor's call,
# `List[T](a, b, __list_literal__=None)`, so each element is typed at the
# bound `T` as any argument at that parameter: an empty `[]` or `{}`, a
# nested display, an initializer list, or a leading-dot member builds the
# element type rather than inferring one of its own.
from std.collections import Dict, Set


@fieldwise_init
struct Color(Copyable, Movable):
    var value: Int

    @staticmethod
    def red() -> Color:
        return Color(1)

    @staticmethod
    def of(v: Int) -> Color:
        return Color(v)


@fieldwise_init
struct Pair(Copyable, Movable):
    var a: Int
    var b: Int


def total(xs: List[List[Int]]) -> Int:
    var n = 0
    for x in xs:
        n += len(x)
    return n


def span_length[c: Span[Int, _]]() -> Int:
    return len(c) * 10 + c[1]


def main() raises:
    var lists: List[List[String]] = [["p"], []]
    print(len(lists), lists[0][0], len(lists[1]))
    var sets: List[Set[Int]] = [{1, 2}, {}]
    print(len(sets), len(sets[0]), len(sets[1]))
    var dicts: List[Dict[String, Int]] = [{"a": 1}, {}]
    print(len(dicts), dicts[0]["a"], len(dicts[1]))
    var lanes: List[SIMD[DType.int32, 2]] = [[1, 2], [3, 4]]
    print(lanes[1])
    var pairs: List[Pair] = [{a=1, b=2}, {3, 4}]
    print(pairs[0].b, pairs[1].a)
    var colors: List[Color] = [.red(), .of(3)]
    print(colors[0].value, colors[1].value)
    print(total([[1, 2], [], [3]]))
    print(span_length[Span([4, 5, 6])]())
