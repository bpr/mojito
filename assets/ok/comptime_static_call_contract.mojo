# A static method call through a type in a compile-time position applies
# the contract its call check bound: a static over its struct's parameter,
# a defaulted and a keyword argument, the static's own callable
# compile-time parameter, and a positional collector, each as at the pin.


def inc(x: Int) -> Int:
    return x + 1


struct P[k: Int]:
    @staticmethod
    def twice(x: Int) -> Int:
        return x * Self.k

    @staticmethod
    def add(x: Int, y: Int = 10) -> Int:
        return x + y + Self.k


struct S:
    @staticmethod
    def app[f: def(Int) thin -> Int](x: Int) -> Int:
        return f(x)

    @staticmethod
    def total(*xs: Int) -> Int:
        var t = 0
        for x in xs:
            t += x
        return t


def g[n: Int]():
    print(n)


def main():
    g[P[3].twice(5)]()
    g[P[1].add(2)]()
    g[P[1].add(y=3, x=4)]()
    g[S.app[inc](7)]()
    g[S.total(1, 2, 3)]()
    comptime t = P[2].twice(4)
    print(t)
