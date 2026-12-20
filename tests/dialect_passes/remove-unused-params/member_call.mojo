@fieldwise_init
struct NBox[n: Int](ImplicitlyCopyable):
    var v: Int

    def get(self) -> Int:
        return self.v

    def __add__(self, o: Self) -> Int:
        return self.v + o.v

    def __neg__(self) -> Int:
        return Self.n - self.v


def fg[n: Int](b: NBox[n]) -> Int:
    return b.get()


def fop[n: Int](b: NBox[n]) -> Int:
    return b + b


def fneg[n: Int](b: NBox[n]) -> Int:
    return -b


def main():
    var b = NBox[5](2)
    print(fg(b), fop(b), fneg(b))
