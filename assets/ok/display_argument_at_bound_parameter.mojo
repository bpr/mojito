# A display, initializer list, or leading-dot argument at a constructor
# parameter whose type the call's brackets bind whole (`Self.T` of
# `List[List[String]]`) is typed against that bound type, as upstream types
# an argument at its parameter: an empty `[]` or `{}` element builds the
# bound collection rather than failing to infer one of its own.
from std.collections import Set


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


def main():
    var lists = List[List[String]](["p"], [], __list_literal__=None)
    print(len(lists), len(lists[0]), len(lists[1]))
    var sets = List[Set[Int]]({1, 2}, {}, __list_literal__=None)
    print(len(sets), len(sets[0]), len(sets[1]))
    var colors = List[Color](.red(), .of(3), __list_literal__=None)
    print(len(colors), colors[0].value, colors[1].value)
    var pairs = List[Pair]({a=1, b=2}, {3, 4}, __list_literal__=None)
    print(len(pairs), pairs[0].b, pairs[1].a)
