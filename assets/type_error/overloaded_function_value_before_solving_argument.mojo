# A generic call reads its arguments in order: the function's name comes before
# the argument that solves its type, so nothing selects one of the set.
# expect: cannot form a reference to overloaded declaration of 'f'
def f(x: Int) -> Int:
    return x


def f(x: Bool) -> Bool:
    return x


def call[T: ImplicitlyCopyable & Deinitable](h: def(T) thin -> T, x: T) -> T:
    return h(x)


def main():
    print(call(f, 1))
