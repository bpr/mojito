# expect: aliasing values passed mutably to 'x' argument and passed mutably to 'y' argument in 'swap_add' call
# `p[].a` is `s.a`, through a `ref` binding too.
@fieldwise_init
struct S(Copyable):
    var a: Int


def swap_add(mut x: Int, mut y: Int):
    x += y


def main():
    var s = S(1)
    var p = Pointer(to=s)
    ref r = p[].a
    swap_add(r, s.a)
