# `Pointer._get_ref_with_unsafe_interior_origin[name, base_origin]` vends
# the pointee as a reference at `base_origin._get_owned_interior[name]`:
# a write through it reaches the list's element, and reading the list
# beside it leaves it valid, as at the pin.


def main():
    var l: List[Int] = [1]
    var p = l.unsafe_ptr()
    ref r = p._get_ref_with_unsafe_interior_origin["element", origin_of(l)]()
    print(r)
    r = 10
    r += 5
    print(r)
    print(l[0])
    print(l[0], r)
