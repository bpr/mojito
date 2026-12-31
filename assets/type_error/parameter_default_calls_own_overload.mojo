# expect: attempt to resolve a recursive reference to declaration 'f'
# A function's overloads register together, so a default calling an earlier
# overload of its own function reads a declaration still registering, as at
# the pin.


def f(x: Int) -> Int:
    return x


def f(x: Int, y: Int, z: Int = f(3)) -> Int:
    return x + y + z


def main():
    print(f(1, 2))
