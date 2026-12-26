# expect: aliasing values passed immutably to 'a' argument and passed mutably to 'b' argument in 'f' call
# `@__unsafe_nested_origins_read_none` drops only the origins an argument's
# type carries (`assets/ok/nested_origins_read_none_decorator.mojo`): a
# `ref` argument's own place still aliases a `mut` one, as at the pin.
@__unsafe_nested_origins_read_none
def f(ref a: Int, mut b: Int):
    b += 1


def main():
    var x = 3
    f(x, x)
    print(x)
