struct Counter(Copyable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __init__(out self, *, copy: Self):
        self.n = copy.n + 100


@always_inline("nodebug")
def dup[T: Copyable](x: T) -> T:
    return x.copy()


def main():
    var i = 7
    var j = dup(i)
    var c = Counter()
    var d = dup(c)
    print(j, d.n)
