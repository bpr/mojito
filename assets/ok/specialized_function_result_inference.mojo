# A specialized function is a value of its instance's function type, so it
# solves the result type of the callable parameter it binds, whether the
# bracket spells it or a `comptime` names it.


def scaled[n: Int](x: Int) -> Int:
    return x * n


comptime by_four = scaled[4]


def applied[R: Writable & Deinitable, //, f: def(Int) thin -> R](x: Int):
    print(f(x))


def main():
    applied[scaled[4]](3)
    applied[by_four](5)
