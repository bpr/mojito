# expect: cannot be parametric when used
# A call whose result projects an interior at a tag the caller leaves
# parametric (`element_of[name, ...]` inside a generic body) is rejected,
# as at the pin: the tag must be a string literal where it is used.
from std.os import abort


def element_of[
    name: StringLiteral, o: Origin
](p: Pointer[Int, _]) -> ref[o._get_owned_interior[name]] Int:
    abort("unreachable")


def forward[name: StringLiteral](mut l: List[Int]):
    ref r = element_of[name, origin_of(l)](l.unsafe_ptr())
    print(r)


def main():
    var l = List[Int]()
    l.append(1)
    forward["element"](l)
