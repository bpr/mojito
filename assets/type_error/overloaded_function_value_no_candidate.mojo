# No function of the set has the type its destination expects.
# expect: no 'f' candidates have type 'def(String) thin -> Int'
def f(x: Int) -> Int:
    return x


def f(x: Bool) -> Bool:
    return x


def main():
    var g: def(String) thin -> Int = f
    print(g("a"))
