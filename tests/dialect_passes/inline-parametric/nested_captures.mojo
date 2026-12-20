def captured(x: Int) -> Int:
    var base = x

    @always_inline("nodebug")
    def plus(y: Int) {base} -> Int:
        return base + y

    return plus(3)


def counted() -> Int:
    var count = 0

    @always_inline("nodebug")
    def bump() {mut count}:
        count = count + 1

    bump()
    return count


def main():
    print(captured(4), counted())
