# expect: use of invalidated interior reference 'l["other"]'
# A `ref` binding over a call result is at the origin the callee's
# signature names, `l["other"]`, not at the pointer argument's
# `l["element"]`: `append` stales it, and the diagnostic names the
# result's interior, as at the pin.
from std.os import abort


def other_of[
    name: StringLiteral, o: Origin
](p: Pointer[Int, _]) -> ref[o._get_owned_interior[name]] Int:
    abort("unreachable")


def main():
    var l = List[Int]()
    l.append(1)
    ref r = other_of["other", origin_of(l)](l.unsafe_ptr())
    l.append(2)
    print(r)
