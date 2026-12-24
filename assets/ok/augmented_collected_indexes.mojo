# A compound store through a variadic getter: each index is evaluated once,
# and the setter reads the storage the getter's collector addressed, for a
# local, a field, a `read` parameter, and a temporary that owns memory,
# whether the setter collects its indexes or takes one.


struct G(Movable):
    var d: Int

    def __init__(out self):
        self.d = 1

    def __getitem__(self, *idx: Int) -> Int:
        print("get", idx[0], idx[1])
        return self.d

    def __setitem__(mut self, *idx: Int, val: Int):
        print("set", idx[0], idx[1])
        self.d = val


struct N(Movable):
    var d: String

    def __init__(out self):
        self.d = String("a")

    def __getitem__(self, *idx: String) -> String:
        print("get", len(idx), idx[0])
        return self.d

    def __setitem__(mut self, *idx: String, val: String):
        print("set", len(idx), idx[len(idx) - 1])
        self.d = val


struct M(Movable):
    var d: String

    def __init__(out self):
        self.d = String("m")

    def __getitem__(self, *idx: String) -> String:
        return self.d

    def __setitem__(mut self, k: String, val: String):
        print("set", k)
        self.d = val


struct H(Movable):
    var n: Int

    def __init__(out self):
        self.n = 4


def reads(k: String, mut n: N):
    n[k] += "z"
    n[k, k + "x"] += "z"
    print(n.d)


def main():
    var g = G()
    var b = 0
    g[b, 1] += 3
    var h = H()
    g[h.n, h.n + 1] += 3
    print(g.d, b, h.n)
    var n = N()
    reads("key", n)
    var s = String("own")
    n[s] += "!"
    n[s + "t", s] += "!"
    print(n.d, s)
    var m = M()
    m[s] += "?"
    m[s + "u"] += "?"
    print(m.d, s)
