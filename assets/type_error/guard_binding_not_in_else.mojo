# A `guard`'s `else` block runs when the pattern fails, so its bindings do
# not exist there.
# expect: Undefined variable 'x'
def f(p: Tuple[Int, Int]) -> Int:
    guard case (0, x) = p else:
        print(x)
        return -1
    return x


def main():
    print(f((0, 1)))
