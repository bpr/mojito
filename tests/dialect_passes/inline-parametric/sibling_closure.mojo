def outer(k: Int) -> Int:
    @always_inline("nodebug")
    def get() {k} -> Int:
        return k

    @always_inline("nodebug")
    def twice() {get} -> Int:
        return get() + get()

    return twice()


def main():
    print(outer(4))
