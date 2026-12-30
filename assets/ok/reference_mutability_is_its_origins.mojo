# A reference is as mutable as its origin: a cast of the place, and a union's
# the `and` of its members'.
def show[o: Origin](p: Pointer[Int, o]):
    print(o.mut, p[])


def either(ref a: Int, ref b: Int, first: Bool) -> ref[a, b] Int:
    var p = Pointer(to=a if first else b)
    print(p.mut, p[])
    ref r = a if first else b
    print(r)
    return p[]


def one_is_read(ref a: Int, y: List[Int], first: Bool):
    var p = Pointer(to=a if first else y[0])
    print(p.mut, p[])


def bump(var *xs: Int) -> Int:
    var total = 0
    for ref x in xs:
        x += 1
        total += x
    return total


def main():
    var x = 3
    var y = 4
    show(Pointer(to=x))
    show(Pointer[Int, ImmOrigin(origin_of(x))](to=x))
    show(Pointer[Int, ImmOrigin(origin_of(x, y))](to=x))
    show(Pointer[Int, origin_of(x, y)](to=y))
    either(x, y, False) = 5
    print(x, y)
    one_is_read(x, [7], False)
    print(bump(1, 2))
