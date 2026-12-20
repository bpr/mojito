def outer() -> Int:
    var s = 0
    comptime for i in range(3):

        @always_inline("nodebug")
        def add() {mut s}:
            s = s + i

        add()
    return s


def main():
    print(outer())
