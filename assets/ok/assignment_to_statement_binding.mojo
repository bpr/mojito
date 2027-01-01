# An assignment writes the variable a statement other than a `var` declares:
# a loop's target, a destructured name, a handler's error, a pattern's
# binding, and a closure's own loop target.
def loop_target():
    for var i in range(2):
        i = i + 10
        print(i)


def borrowed_target():
    var values = [1, 2]
    for ref value in values:
        value = value * 10
    print(values[0], values[1])


def destructured(pair: Tuple[Int, Int]):
    var a, b = pair
    a = a + b
    print(a)


def handled():
    try:
        raise Error("one")
    except e:
        e = Error("two")
        print(e)


def matched():
    match 3:
        case var n:
            n = n + 1
            print(n)


def in_closure():
    var x = 1

    def inner() {mut x}:
        x = 2
        for var j in range(1):
            j = 7
            print(j)

    inner()
    print(x)


def main():
    loop_target()
    borrowed_target()
    destructured((1, 2))
    handled()
    matched()
    in_closure()
