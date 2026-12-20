struct Res(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("del", self.v)


@always_inline("nodebug")
def value(r: Res) -> Int:
    return r.v


@no_inline
def make() -> Res:
    return Res(4)


def caller() -> Int:
    return value(make())


def main():
    print(caller())
