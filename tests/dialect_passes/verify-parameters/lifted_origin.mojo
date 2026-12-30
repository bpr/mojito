# A function lifted from an evaluated default declares the origin parameter its
# expression names, beside the mutability and the raw origin it is made of. In
# `lifted_origin_undeclared`, the function's body names an origin by a number it
# does not declare. No struct of the module keeps a conformance or a member.
struct Mark(TrivialRegisterPassable):
    def __init__(out self):
        pass


def mark[T: AnyType]() -> Mark:
    return Mark()


struct View[mut: Bool, //, o: Origin[mut=mut]]:
    def __init__(out self):
        pass


def sized[
    m: Bool, //, o: Origin[mut=m]
](x: View[o], k: Mark = mark[View[o]]()):
    pass


def main():
    var a = Mark()
    sized(View[origin_of(a)]())
