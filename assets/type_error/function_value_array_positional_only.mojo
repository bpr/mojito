# Whether an argument is positional-only is part of a function type's identity:
# an array of one function's type is no array of another's.
# expect: type mismatch for assignment to 'a'


def use(x: Int) -> Int:
    return x


def use2(x: Int, /) -> Int:
    return x + 100


def main():
    var a = [use]
    var b = [use2]
    a = b^
    print(a[0](1))
