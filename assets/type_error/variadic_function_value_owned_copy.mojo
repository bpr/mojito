# A `var *xs` collector takes each argument over, through a function value
# as through the function's name.
# expect: cannot copy non-Copyable type 'M' (variadic argument to 'f')


struct M(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n


def own(var *xs: M) -> Int:
    return len(xs)


def main():
    var f = own
    var a = M(1)
    print(f(a))
