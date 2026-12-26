# The spellings of the interior origin a view of a list or a string carries:
# the interior of the owner's origin, that interior made immutable, and the
# interior of the owner's immutable origin.
def main():
    var l: List[Int] = [1, 2, 3]
    var a: Span[Int, origin_of(l)._get_owned_interior["element"]] = l
    a[0] = 5
    print(a[0], len(a))
    var b: Span[Int, ImmOrigin(origin_of(l)._get_owned_interior["element"])] = l
    print(b[0], b[2])
    var c: Span[Int, ImmOrigin(origin_of(l))._get_owned_interior["element"]] = l
    print(c[0], c[1])
    var d = Span[Int, ImmOrigin(origin_of(l)._get_owned_interior["element"])](l)
    print(d[0], len(d))
    var s = String("abc")
    var e: StringSpan[ImmOrigin(origin_of(s)._get_owned_interior["bytes"])] = s
    print(e, StringSpan(s).byte_length())
    for x in reversed(l):
        print(x)
    var it = l.__iter__()
    print(it.bounds()[0])
    for x in it:
        print(x)
