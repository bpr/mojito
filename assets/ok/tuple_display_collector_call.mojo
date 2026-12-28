# A tuple display is the call of `Tuple`'s collector, `Tuple(a, b)`. In a
# storage context of matching arity each element first converts to its
# element type; anywhere else the display deduces `Ts` from its elements.

from std.collections import Set


@fieldwise_init
struct Color(ImplicitlyCopyable, Writable):
    var v: Int
    comptime red = Color(1)
    comptime blue = Color(2)


struct Holder:
    var t: Tuple[Int8, Float64]

    def __init__(out self):
        self.t = (1, 2)


def narrowed() -> Tuple[Int8, Float64]:
    return (3, 4)


def main():
    var t: Tuple[Int8, Float64] = (1, 2)
    print(t[0], t[1])
    t = (5, 6)
    print(t[0], t[1])
    var nest: Tuple[Tuple[Int8, Int8], Int] = ((1, 2), 3)
    print(nest[0][0], nest[0][1], nest[1])
    var lists: Tuple[Int, List[Int]] = (3, [1, 2])
    print(lists[0], len(lists[1]))
    var empty: Tuple[List[Int], Int] = ([], 4)
    print(len(empty[0]), empty[1])
    var sets: Tuple[Set[Int], Int] = ({1, 2}, 5)
    print(len(sets[0]), sets[1])
    var dicts: Tuple[Dict[String, Int], Int] = ({}, 6)
    print(len(dicts[0]), dicts[1])
    var colors: Tuple[Color, Int] = (.blue, 7)
    print(colors[0].v, colors[1])
    var h = Holder()
    print(h.t[0], h.t[1])
    var r = narrowed()
    print(r[0], r[1])
    var s = String("moved")
    var owned = (s^, 1)
    print(owned[0], owned[1])
    var c = String("c")
    var copies = (c, c)
    print(copies[0], copies[1], c)
    var natural = ([1, 2, 3], 8)
    print(len(natural[0]), natural[1])
    # Each display takes the element at its own position as its context.
    var last: Tuple[Int, List[Int]] = (9, [])
    print(last[0], len(last[1]))
    var mixed: Tuple[Int, Dict[String, Int], List[Float64]] = (1, {}, [2])
    print(mixed[0], len(mixed[1]), mixed[2][0])
    var tail: Tuple[List[Int], Color] = ([], .blue)
    print(len(tail[0]), tail[1].v)
