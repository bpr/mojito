# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# A `ref` binding passed to a call is the place it borrows, so it conflicts
# with that place passed beside it, whatever name each is spelled through.
def swap_add(mut a: Int, mut b: Int):
    a += b
    b += a


def main():
    var t = (1, 2)
    ref first = t[0]
    swap_add(first, t[0])
