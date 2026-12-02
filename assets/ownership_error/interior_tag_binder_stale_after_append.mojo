# expect: invalidated interior reference
# An interior origin whose tag is a `StringLiteral` parameter
# (`o._get_owned_interior[name]`) takes the tag the call binds: the
# reference into `l["element"]` stales when `append` starts a new
# generation, as at the pin.
from std.os import abort


def element_of[
    name: StringLiteral, o: Origin
](p: Pointer[Int, _]) -> ref[o._get_owned_interior[name]] Int:
    abort("unreachable")


def main():
    var l = List[Int]()
    l.append(1)
    ref r = element_of["element", origin_of(l)](l.unsafe_ptr())
    l.append(2)
    print(r)
