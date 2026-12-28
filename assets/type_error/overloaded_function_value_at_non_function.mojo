# An overloaded function's name converts to no type but a function's.
# expect: cannot convert function to non-function type 'Int'
def f(x: Int) -> Int:
    return x


def f(x: Bool) -> Bool:
    return x


def main():
    var x: Int = f
    print(x)
