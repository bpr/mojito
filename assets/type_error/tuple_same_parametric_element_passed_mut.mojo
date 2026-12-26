# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# Element indices compare structurally: the same binder twice is the same
# element, so the call aliases in the generic body, as at the pin.
def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def gen[i: Int](mut t: Tuple[Int, Int]):
    swap_add(t[i], t[i])


def main():
    var t = (1, 2)
    gen[0](t)
