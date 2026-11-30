# expect: cannot call raising function in type parameter
# A callee with a function-typed parameter is applied at compile time only
# when it does not raise, as the pin's `emitCallInParamContext` rejects a
# raising callee.
def inc(x: Int) -> Int:
    return x + 1


def ap(f: def(Int) thin -> Int, x: Int) raises -> Int:
    return f(x)


def show[n: Int]():
    print(n)


def main():
    show[ap(inc, 4)]()
