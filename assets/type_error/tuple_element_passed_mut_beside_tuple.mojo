# expect: 't' is borrowed mutably and also used at the same call
# A tuple element passed `mut` aliases the whole tuple passed beside it,
# since an element is part of its tuple's value, as at the pin.
def take(mut a: Int, b: Tuple[Int, Int]):
    a += b[1]


def main():
    var t = (1, 2)
    take(t[0], t)
