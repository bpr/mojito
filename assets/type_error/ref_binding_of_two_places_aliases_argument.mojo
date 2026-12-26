# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# A `ref` binding to one of two places may be either, so it conflicts with
# both.
def swap_add(mut a: Int, mut b: Int):
    a += b
    b += a


def main():
    var x = 1
    var y = 2
    ref either = x if y > 1 else y
    swap_add(either, x)
