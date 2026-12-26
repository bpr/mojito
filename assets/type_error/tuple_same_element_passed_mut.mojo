# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'swap_add' call
# The same tuple element passed to two `mut` parameters aliases, as at the
# pin; distinct elements do not (`assets/ok/tuple_elements_passed_mut.mojo`).
def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def main():
    var t = (1, 2)
    swap_add(t[0], t[0])
