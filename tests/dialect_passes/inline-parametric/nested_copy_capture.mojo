def outer(x: Int) -> Int:
    @always_inline("nodebug")
    def inc() {var x} -> Int:
        return x + 1

    return inc()


def main():
    print(outer(4))
