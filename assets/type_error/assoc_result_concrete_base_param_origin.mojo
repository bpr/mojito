# A result that is a concrete base's associated member over a parameter's
# origin resolves at the declaration, before a call could bind the origin.
# The pin binds it; Mojito rejects the shape (docs/non-goals.md) and names
# the free function generic over the base, which runs.
# expect: a result type that is a concrete base's associated member over a parameter's origin
def f(ref xs: List[Int]) -> List[Int].IteratorType[origin_of(xs)]:
    return xs.__iter__()


def main():
    var ys: List[Int] = [3, 4]
    for y in f(ys):
        print(y)
