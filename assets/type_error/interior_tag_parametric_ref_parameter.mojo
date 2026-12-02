# expect: cannot be parametric when used
# A `ref` parameter declared at an interior origin whose tag is a
# parameter is rejected at its declaration, as at the pin.
from std.os import abort


def first[
    name: StringLiteral, o: Origin
](ref[o._get_owned_interior[name]] x: Int) -> Int:
    abort("unreachable")


def main():
    print(1)
