# A struct's `comptime` member typed while the struct types resolve reads
# initializers and module functions that have not registered yet: each is
# registered on demand, as upstream emits a signature at its first use, and
# the member applies the overload its call check resolves.


struct V(ImplicitlyCopyable):
    var x: Int
    comptime MAX = Self(7)

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, x: Bool):
        self.x = -1


struct Box(ImplicitlyCopyable):
    var x: Int
    comptime DEFAULT = seed()

    def __init__(out self, x: Int):
        self.x = x


struct A:
    comptime B_ONE = B(3)


struct B(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n * 2

    def __init__(out self, s: String):
        self.n = 0


def seed() -> Box:
    return Box(41)


def main():
    print(V.MAX.x)
    print(Box.DEFAULT.x)
    print(A.B_ONE.n)
