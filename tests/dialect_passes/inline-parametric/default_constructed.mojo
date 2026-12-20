struct Wrap(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("drop", self.v)


@always_inline("nodebug")
def peek(w: Wrap = Wrap(3)) -> Int:
    return w.v


def constructed_default() -> Int:
    return peek()


def main():
    print(constructed_default())
