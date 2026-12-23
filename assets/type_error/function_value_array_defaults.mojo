# A function type's defaults are part of its identity: an array of one
# function's type is no array of another's.
# expect: type mismatch for assignment to 'a'


def use(x: Int = 3) -> Int:
    return x


def use2(x: Int = 4) -> Int:
    return x + 100


def main():
    var a = [use]
    var b = [use2]
    a = b^
    print(a[0]())
