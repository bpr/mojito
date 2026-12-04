# expect: invalidated interior reference
# A `def`'s view result over a parameter's owned interior borrows its
# argument's interior, so reassigning the argument stales it, as at the pin.


def first(ref l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def main():
    var l: List[Int] = [1]
    var s = first(l)
    l = [5]
    print(s[0])
