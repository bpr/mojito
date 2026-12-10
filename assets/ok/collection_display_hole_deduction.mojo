# A hole in a list or set display's contextual type (`List[_]`, a bare
# `List`, `Set[_]`, a partially bound `Set[_, H]`) is solved by the
# display's literal constructor call: the first element deduces `T` and
# the rest convert to it, and a bound hasher is kept.
from std.collections import Set
from std.hash.hasher import DefaultHashBuilder
from std.hash._fnv1a import Fnv1a


def main():
    var f: List[_] = [4, 5]
    var g: List = [6, 7, 8]
    var h: List = ["a", "b"]
    print(f[1], len(g), h[0])
    var a: List[_] = [1.5, 2]
    print(a[1])
    var k: List = [3.5, 1]
    print(k[1])
    var i: List = [Int8(1), 2]
    print(i[0] + i[1])
    var o: List = [Optional[Int](None), 1]
    print(len(o), o[1].value())
    var n: List = [[1, 2], [3, 4]]
    print(n[1][0])
    var s = String("x")
    var t: List = [s, "y"]
    print(t[0], t[1])
    var u: Set[_] = {1.5, 2}
    print(len(u))
    var v: Set[_, DefaultHashBuilder[Fnv1a]] = {1, 2, 2}
    var w: Set[Int, DefaultHashBuilder[Fnv1a]] = v^
    print(len(w))
