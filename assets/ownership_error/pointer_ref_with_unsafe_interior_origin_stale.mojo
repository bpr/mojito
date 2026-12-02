# expect: invalidated interior reference
# A reference `Pointer._get_ref_with_unsafe_interior_origin` vends at
# `origin_of(l)._get_owned_interior["element"]` stales when `append`
# starts a new generation of the list's elements, as at the pin.


def main():
    var l: List[Int] = [1]
    var p = l.unsafe_ptr()
    ref r = p._get_ref_with_unsafe_interior_origin["element", origin_of(l)]()
    l.append(2)
    print(r)
