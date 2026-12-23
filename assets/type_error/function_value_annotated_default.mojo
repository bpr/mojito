# A variable annotated with a function type takes a function with a default,
# but its own type declares none, so a call leaving the argument out rejects.
# expect: missing required argument 'arg0'


def use(x: Int = 3) -> Int:
    return x


def main():
    var g: def(Int) thin -> Int = use
    print(g(1))
    print(g())
