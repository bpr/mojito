# A run-time `if`, `while`, conditional expression, or `and`/`or` whose
# condition the parser folds has a dead arm: a value only that arm reads dies
# at its last live use. A condition no one folds keeps both arms.


struct Item(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del", self.n)


def yes() -> Bool:
    return True


def main():
    comptime c = 3
    var a = Item(1)
    var b = Item(2)
    print("if")
    if c > 5:
        print(a.n)
    else:
        print(b.n)
    var d = Item(3)
    var e = Item(4)
    print("conditional")
    print(String(d.n) if Bool(c) else String(e.n))
    var f = Item(5)
    print("and")
    print(c - 3 and f.n, c + 1 or f.n)
    var g = Item(6)
    var h = Item(7)
    print("run time")
    if yes():
        print(g.n)
    else:
        print(h.n)
    print("end")
