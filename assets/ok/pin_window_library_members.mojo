# Members the `ef5ce7a4dd` pin added to the bundled `utils`, `span`,
# `origin`, and `pathlib` modules: `StaticTuple`'s `Writable` text,
# `Span`'s same-origin `==` and `unsafe_origin_cast`,
# `ImmAnyOrigin`, and `Path.devnull()`.

from std.pathlib import Path
from std.utils import StaticTuple, Variant


def main() raises:
    var t = StaticTuple[Int, 3](1, 2, 3)
    print(t)
    print(repr(t))
    var e = StaticTuple[Int, 0]()
    print(e)
    print(repr(e))
    var f = StaticTuple[Float64, 2](1.5, 2.0)
    print(repr(f))
    var l = [1, 2, 3]
    var s = Span(l)
    var s2 = s.unsafe_origin_cast[origin_of(l)]()
    print(s2)
    print(s == s2)
    var p: Pointer[Int, ImmAnyOrigin] = (
        Pointer(to=l[0]).as_imm().unsafe_origin_cast[ImmAnyOrigin]()
    )
    print(p[])
    var v = Variant[Int, String](3)
    print(v[Int])
    print(Path.devnull())
