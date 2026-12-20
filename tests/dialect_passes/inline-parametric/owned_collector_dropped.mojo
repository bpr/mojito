struct Token(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("drop", self.id)


@always_inline("nodebug")
def owned(var *xs: Token) -> Int:
    return len(xs)


def two(a: Int, b: Int) -> Int:
    return owned(Token(a), Token(b))


def main():
    print(two(1, 2))
