# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# A `comptime` alias index folds to its constant before elements compare,
# so `t[I]` with `I = 0` is `t[0]` and the call aliases, as at the pin.
def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def main():
    var t = (1, 2)
    comptime I = 0
    swap_add(t[I], t[0])
