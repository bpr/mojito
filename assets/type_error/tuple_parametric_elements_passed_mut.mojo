# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# Two different index parameters may select one element, so the generic body
# aliases where nothing proves them unequal, as at the pin.
def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def gen[i: Int, j: Int](mut t: Tuple[Int, Int]):
    swap_add(t[i], t[j])


def main():
    var t = (1, 2)
    gen[0, 1](t)
