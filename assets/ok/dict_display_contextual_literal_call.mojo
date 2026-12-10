# A dictionary display is its contextual type's `__dict_literal__`
# constructor over a key list and a value list, as the pinned Mojo emits
# it: at a `Dict` with holes the call solves them (`V` from the first
# value), each list converts its elements to the bound key and value
# types, and a user struct declaring that initializer is built by it. An
# empty `{}` whose literal initializer's `where` clause fails (a
# `Movable`-only value) is the initializer list `Dict()`.
struct Pairs(Movable):
    var n: Int

    def __init__(
        out self,
        var keys: List[Int],
        var values: List[String],
        __dict_literal__: NoneType,
    ):
        self.n = len(keys) * 10 + len(values)


struct M(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def total(d: Dict[String, Int]) -> Int:
    var t = 0
    for v in d.values():
        t += v
    return t


def count[K: Hashable & Equatable & Copyable, V: Copyable](d: Dict[K, V]) -> Int:
    return len(d)


def main() raises:
    var a: Dict[_, Int] = {"a": 1, "b": 2}
    var b: Dict[String, _] = {"a": 1.5, "b": 2}
    print(len(a), len(b))
    for e in b.items():
        print(e.key, e.value)
    var c: Dict[Int8, Float64] = {1: 2, 3: 4}
    for e in c.items():
        print(e.key, e.value)
    print(total({"a": 1, "b": 2}))
    print(count({1: "x", 2: "y", 3: "z"}))
    var n: Dict[String, Dict[String, Int]] = {"o": {"i": 3}}
    print(n["o"]["i"])
    var p: Pairs = {1: "a", 2: "b"}
    print(p.n)
    var e: Dict[Int, M] = {}
    print(len(e))
