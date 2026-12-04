# expect: invalidated interior reference
# A view over an `Origin`-valued alias application borrows the interior it
# projects, so the argument's structural mutation stales it, as at the pin.

comptime Elem[origin: Origin] = origin._get_owned_interior["element"]


def first(l: List[Int]) -> Span[Int, Elem[origin_of(l)]]:
    return l[0 : len(l)]


def main():
    var l: List[Int] = [1]
    var s = first(l)
    l.append(2)
    print(s[0])
