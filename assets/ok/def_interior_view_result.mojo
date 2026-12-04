# A `def`'s view result over a parameter's owned interior (`-> Span[Int,
# origin_of(l)._get_owned_interior["element"]]`) borrows that interior of
# its argument, at the parameter's own mutability, as at the pin: an
# element store coexists with the view, and a `read` or `mut` parameter's
# projection types the result as its base would.


def view_ref(ref l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def view_mut(mut l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def view_read(l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def main():
    var l: List[Int] = [1, 2]
    var s = view_ref(l)
    l[0] = 7
    print(s[0], len(l))
    var m = view_mut(l)
    m[1] = 9
    print(l[1])
    var r = view_read(l)
    print(r[0] + r[1])
