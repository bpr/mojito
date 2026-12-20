struct Res(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("del", self.v)

    @always_inline("nodebug")
    def get(self) -> Int:
        return self.v


@no_inline
def pick(ref r: Res) -> ref[r] Res:
    return r


def caller() -> Int:
    var r = Res(3)
    return pick(r).get()


def main():
    print(caller())
