def outer(k: Int) -> Int:
    @always_inline("nodebug")
    def get() {k} -> Int:
        return k

    @always_inline("nodebug")
    def twice[F: def() -> Int](f: F) -> Int:
        return f() + f()

    return twice(get)


def main():
    print(outer(4))
