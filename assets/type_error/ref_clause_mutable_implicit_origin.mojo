# expect: operand mutability 'False' doesn't match expected mutability 'True'
# A `ref` clause naming a `mut` argument takes a mutable reference, so an
# immutable operand of any origin is refused.
def f(mut a: List[Int], ref [a] b: Int) -> Int:
    return b


def g(xs: List[Int], y: Int) -> Int:
    var held = xs.copy()
    return f(held, xs[0])


def main():
    print(g([1], 2))
