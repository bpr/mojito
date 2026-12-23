# A tuple a reference reaches, or a field of a temporary, is unpacked where it
# lies; a leaf naming a `mut` parameter or a `ref` binding is written through,
# destroying what it replaces; and a setter reading its value by address takes a
# destructured element.


struct Loud(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, copy: Self):
        self.n = copy.n

    def __deinit__(deinit self):
        print("del", self.n)


struct Holder(Copyable):
    var p: Tuple[Int, String]
    var l: List[Tuple[Int, String]]

    def __init__(out self):
        self.p = (1, "a")
        self.l = [(2, "b")]


struct Named(Movable):
    var s: String

    def __init__(out self):
        self.s = ""

    def __getitem__(self, i: Int) -> String:
        return self.s

    def __setitem__(mut self, i: Int, v: String):
        self.s = v


def louds(a: Int, b: Int) -> Tuple[Loud, Loud]:
    return (Loud(a), Loud(b))


def labeled() -> Tuple[String, Int]:
    return ("made", 8)


def through_getter(h: Holder):
    var a, b = h.l[0]
    print(a, b)


def through_field(l: List[Holder]):
    var a, b = l[0].p
    print(a, b)


def through_temporary():
    var a, b = Holder().p
    (ref c, _) = Holder().p
    print(a, b, c)


def through_pointer(mut h: Holder):
    var p = Pointer(to=h.p)
    var a, b = p[]
    print(a, b)


def bind_elements(mut l: List[Tuple[Int, String]]):
    (ref a, ref b) = l[0]
    print(a, b)


def into_parameters(mut a: Loud, mut b: Loud):
    a, b = louds(3, 4)
    print("wrote", a.n, b.n)


def into_reference() -> Int:
    var x = Loud(5)
    var y = Loud(6)
    ref r = x
    r, y = louds(7, 8)
    print("wrote", r.n, y.n)
    return x.n


def into_setter(mut named: Named, t: Tuple[String, Int]):
    var n = 0
    named[0], n = labeled()
    print(named.s, n)
    named[0], n = t
    print(named.s, n)


def main():
    var h = Holder()
    through_getter(h)
    through_pointer(h)
    through_temporary()
    bind_elements(h.l)
    var holders = List[Holder]()
    holders.append(h^)
    through_field(holders)
    var a = Loud(1)
    var b = Loud(2)
    into_parameters(a, b)
    print(a.n, b.n)
    print(into_reference())
    var named = Named()
    into_setter(named, ("lent", 9))
