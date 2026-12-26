# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# An index parameter may be the closed index beside it. The scope must state
# that they are unequal: `i > 0` implies it, but proves only itself, as at
# the pin.
def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def gen[i: Int](mut t: Tuple[Int, Int]) where i > 0:
    swap_add(t[i], t[0])


def main():
    var t = (1, 2)
    gen[1](t)
