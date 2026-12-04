# expect: invalidated interior reference
# A `def`'s view result over a parameter's owned interior borrows its
# argument's interior, so the argument's structural mutation stales it, as
# at the pin; a `mut` parameter's result behaves the same.


def first(mut l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def main():
    var l: List[Int] = [1]
    var s = first(l)
    l.append(2)
    print(s[0])
