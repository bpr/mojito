# A nested `def` with no capture list is a function, which no closure captures.
# expect: 'inner' does not name a capturable value
def outer(n: Int) -> Int:
    def inner(y: Int) -> Int:
        return y + 7

    def sibling(y: Int) {imm inner} -> Int:
        return inner(y)

    return sibling(1)


def main():
    print(outer(2))
