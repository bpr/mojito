# expect: aliasing values passed mutably to 'a' argument and passed immutably to 'b' argument in 'take' call
# A tuple element passed `mut` aliases the whole tuple passed beside it,
# since an element is part of its tuple's value. The `String` keeps the tuple
# out of a register, where it would alias nothing.
def take(mut a: Int, b: Tuple[Int, String]):
    a += b[0]


def main():
    var t = (1, String("b"))
    take(t[0], t)
