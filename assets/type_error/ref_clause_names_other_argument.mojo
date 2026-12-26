# expect: value passed to 'b' cannot be converted from 'List[Int]' to ref 'List[Int]'
# A `ref` parameter declared at another argument's origin takes only a place
# within that argument.
def total(ref a: List[Int], ref[origin_of(a)] b: List[Int]) -> Int:
    return len(a) + len(b)


def main():
    var xs: List[Int] = [1, 2]
    var ys: List[Int] = [3]
    print(total(xs, ys))
