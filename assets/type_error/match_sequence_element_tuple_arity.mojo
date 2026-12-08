# expect: cannot match value of 'Tuple[Int, Int]' of 2 elements against a pattern with 3 elements
# A tuple pattern inside a sequence element must have the element tuple's
# arity.
def main():
    var xs: List[Tuple[Int, Int]] = [(1, 2)]
    match xs:
        case [(a, b, c)]:
            print(a)
        case _:
            pass
