struct IBox[n: Int](ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v


struct MBox[n: Int](Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, deinit move: Self):
        self.v = move.v


struct KBox[n: Int](Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print(Self.n)


def fi[n: Int](b: IBox[n]) -> Int:
    var c = b
    return c.v


def fm[n: Int](var b: MBox[n]) -> Int:
    var c = b^
    return c.v


def fk[n: Int](var b: KBox[n]):
    pass


def main():
    print(fi(IBox[1](2)), fm(MBox[3](4)))
    fk(KBox[5](6))
