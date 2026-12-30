# A difference of a dtype that is not signed is no sum, so `a - b + b` is not
# `a`, as it is over `Int`.


struct Box[v: UInt]:
    def __init__(out self):
        pass


def f[a: UInt, b: UInt](var x: Box[a - b + b]) -> Box[a]:
    return x^


def main():
    var y = f[5, 2](Box[5]())
    print("bad")
