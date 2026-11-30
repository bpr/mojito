# A method call and a subscript in a compile-time position apply the
# contract their call check bound: a defaulted and a keyword argument, a
# method's own compile-time parameter, a positional collector, a
# `__getitem__` and a `__getitem_param__` subscript, each as at the pin.

@fieldwise_init
struct L(Copyable, ImplicitlyCopyable):
    var v: Int

    def add(self, x: Int, y: Int = 10) -> Int:
        return self.v + x + y

    def scaled[k: Int](self) -> Int:
        return self.v * k

    def total(self, *xs: Int) -> Int:
        var t = self.v
        for x in xs:
            t += x
        return t

    def __getitem__(self, i: Int) -> Int:
        return self.v + i


struct P:
    def __getitem_param__[i: Int](self) -> Int:
        return i * 100

    def __init__(out self):
        pass


def g[n: Int]():
    print(n)


def main():
    comptime l = L(3)
    g[l.add(1)]()
    g[l.add(y=2, x=1)]()
    g[l.scaled[4]()]()
    g[l.total(1, 2, 3)]()
    g[l[5]]()
    comptime p = P()
    g[p[7]]()
    comptime a = L(2).add(3, 4)
    print(a)
