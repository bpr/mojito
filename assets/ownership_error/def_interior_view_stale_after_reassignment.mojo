# expect: invalidated interior reference
# A `def`'s view result over a parameter's owned interior keeps the
# generation its variable formed at its declaration: reassigning the variable
# from a fresh call after the list grows does not refresh it, as at the pin.


def first(ref l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def main():
    var l: List[Int] = [1]
    var s = first(l)
    l.append(2)
    s = first(l)
    print(s[0])
