def note(k: Int, v: Int):
    var total = k + v
    print("note", total)


struct D[k: Int](Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    @always_inline("nodebug")
    def __deinit__(deinit self):
        note(Self.k, self.v)


struct S[k: Int](Movable):
    var d: D[Self.k]
    var n: Int

    def __init__(out self, v: Int):
        self.d = D[Self.k](v)
        self.n = v

    @always_inline("nodebug")
    def __deinit__(deinit self):
        pass


def field_drop(x: Int) -> Int:
    var s = S[3](x)
    return s.n


def overwrite(x: Int) -> Int:
    var s = S[2](x)
    s.d = D[2](x + 1)
    return s.n


def main():
    print(field_drop(1), overwrite(5))
