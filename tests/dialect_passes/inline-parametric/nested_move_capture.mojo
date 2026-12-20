def outer(var x: Int) -> Int:
    @always_inline("nodebug")
    def take() {var x^} -> Int:
        return x * 2

    return take()


def main():
    print(outer(4))
