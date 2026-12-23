# Two functions with different defaults have two types, each converting to
# the other, so a conditional over them merges at neither.
# expect: ambiguous merge: left value has type 'def(Int) thin -> Int'


def use(x: Int = 3) -> Int:
    return x


def use2(x: Int = 4) -> Int:
    return x + 100


def main():
    var c = True
    var r = use if c else use2
    print(r())
