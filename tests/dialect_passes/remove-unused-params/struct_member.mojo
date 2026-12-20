struct NBox[n: Int](Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("del", Self.n, self.v)

    def get(self) -> Int:
        return self.v


def fn_[n: Int](var b: NBox[n]) -> Int:
    return b.v


def fg[n: Int](b: NBox[n]) -> Int:
    return b.get()


def main():
    print(fn_(NBox[1](2)))
    var b = NBox[3](4)
    print(fg(b))
