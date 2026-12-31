# A local `comptime` of a function is an argument of its own function type.
# expect: type mismatch for callable-value parameter 'f'


def two(x: Int, y: Int) -> Int:
    return x + y


def app[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


def main():
    comptime g = two
    print(app[g](1))
