# A store through an overloaded `__setitem__` whose value precedes a
# keyword-only index passes the value by the first setter's last
# parameter name, so it binds that parameter's slot in the selected
# overload, before the keyword index, as an ordinary call binds it: for a
# plain value, an owned `String` with a defaulted keyword index, a
# parametric setter, an index the setter ignores, and in-place updates.


@fieldwise_init
struct Key(Copyable, Movable):
    var k: Int


@fieldwise_init
struct Off(Copyable, Movable):
    var k: Int


struct C:
    var x: List[Int]

    def __init__(out self):
        self.x = [1, 2, 3, 4]

    def __getitem__(self, k: Key) -> Int:
        return self.x[k.k]

    def __getitem__(self, i: Int, *, off: Key) -> Int:
        return self.x[i + off.k]

    def __getitem__(self, i: Int, *, flag: Bool) -> Int:
        return self.x[i]

    def __setitem__(mut self, k: Key, v: Int):
        self.x[k.k] = v

    def __setitem__(mut self, i: Int, v: Int, *, off: Key):
        self.x[i + off.k] = v

    def __setitem__(mut self, i: Int, v: Int, *, flag: Bool):
        self.x[i] = i * 10

struct S:
    var x: List[String]

    def __init__(out self):
        self.x = ["a", "b", "c", "d"]

    def __getitem__(self, i: Int) -> String:
        return self.x[i]

    def __getitem__(self, i: Int, *, off: Off, extra: Int = 0) -> String:
        return self.x[i + off.k + extra]

    def __setitem__(mut self, i: Int, var v: String):
        self.x[i] = v^

    def __setitem__(mut self, i: Int, var v: String, *, off: Off, extra: Int = 0):
        self.x[i + off.k + extra] = v + "@"


struct G[n: Int]:
    var x: List[Int]

    def __init__(out self):
        self.x = [1, 2, 3, 4]

    def __getitem__(self, i: Int) -> Int:
        return self.x[i]

    def __getitem__(self, i: Int, *, scale: Int) -> Int:
        return self.x[i] * scale

    def __setitem__(mut self, i: Int, v: Int):
        self.x[i] = v

    def __setitem__(mut self, i: Int, v: Int, *, scale: Int):
        self.x[i] = v * scale + Self.n


def main():
    var c = C()
    c[1, off=Key(1)] = 9
    print(c[Key(2)])
    c[1, off=Key(1)] *= 3
    print(c[Key(2)])
    c[3, flag=True] = 5
    print(c[Key(3)])

    var s = S()
    s[1] = "z"
    s[1, off=Off(1)] = String("y")
    var w = String("w")
    s[0, off=Off(1), extra=2] = w
    print(s[0], s[1], s[2], s[3], w)
    s[0, off=Off(1)] += "!"
    print(s[1])

    var g = G[100]()
    g[2, scale=2] = 5
    print(g[2])
    g[2, scale=1] += 1
    print(g[2])
