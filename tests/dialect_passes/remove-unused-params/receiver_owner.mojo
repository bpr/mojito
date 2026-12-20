struct Box[n: Int](ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def get(self) -> Int:
        return self.v

    def take(var self) -> Int:
        return self.v

    def bump(mut self):
        self.v = self.v + 1

    def reads(self) -> Int:
        return self.v + Self.n

    def twice(self) -> Int:
        return self.get() + self.get()


struct Arr[n: Int](Copyable):
    var v: SIMD[DType.int64, Self.n]

    def __init__(out self):
        self.v = SIMD[DType.int64, Self.n](7)

    def first(self) -> Int:
        return Int(self.v[0])


struct DBox[n: Int](Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        pass


struct Wrap[n: Int](Movable):
    var d: DBox[Self.n]

    def __init__(out self, var d: DBox[Self.n]):
        self.d = d^

    def get(self) -> Int:
        return self.d.v

    def take(var self) -> Int:
        return self.d.v


def main():
    var b = Box[2](3)
    b.bump()
    print(b.get(), b.reads(), b.twice(), b.copy().take())
    var a = Arr[2]()
    print(a.first(), a.copy().first())
    var w = Wrap[2](DBox[2](5))
    print(w.get(), w^.take())
