# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# A `comptime for` body is checked once over its symbolic index, which may be
# the closed one beside it whatever the range holds, as at the pin.
def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def main():
    var t = (1, 2, 3)
    comptime for k in range(2):
        swap_add(t[k], t[2])
