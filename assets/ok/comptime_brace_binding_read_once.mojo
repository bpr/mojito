# A local `comptime` binding an initializer list constructs holds a value the
# check could not fold, so each `w[i]` reads it through its `__getitem__`. Each
# read materializes the value once, and destroys it once.
#
# Expected output:
#   del 2
#   del 2
#   6


struct W(ImplicitlyCopyable, Movable):
    var a: Int
    var b: Int

    def __init__(out self, a: Int, b: Int):
        self.a = a
        self.b = b

    def __init__(out self, *, copy: Self):
        self.a = copy.a
        self.b = copy.b

    def __deinit__(deinit self):
        print("del", self.a)

    def __getitem__(ref self, i: Int) -> ref[self.a, self.b] Int:
        if i == 0:
            return self.a
        return self.b


def total[n: Int]() -> Int:
    comptime w: W = {n, n * 2}
    return w[0] + w[1]


def main():
    print(total[2]())
