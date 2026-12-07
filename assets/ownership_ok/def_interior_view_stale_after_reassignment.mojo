# A `def`'s view result over a parameter's owned interior goes stale when
# the list grows, but reassigning the variable from a fresh call replaces
# the stale view before any use, so the pin prints `1`.


def first(ref l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior["element"]]:
    return l[0 : len(l)]


def main():
    var l: List[Int] = [1]
    var s = first(l)
    l.append(2)
    s = first(l)
    print(s[0])
