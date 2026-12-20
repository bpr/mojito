struct Res(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("del", self.v)

    @always_inline("nodebug")
    def add(self, k: Int) -> Int:
        return self.v + k


@no_inline
def make() -> Res:
    return Res(4)


def caller(c: Bool) -> Int:
    return make().add(1 if c else 2)


def main():
    print(caller(True))
