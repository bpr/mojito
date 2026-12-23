# A temporary a call passes a homogeneous `*xs: T` is the caller's: each is
# destroyed once the call returns, last to first, where a register-passable
# one lies in a slot the call makes for it.
struct D(Copyable, RegisterPassable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del", self.n)


def show(*xs: D):
    for x in xs:
        print(x.n)


def make(n: Int) -> D:
    return D(n)


def main():
    show(D(1), make(2))
    print("after")
    var d = D(3)
    show(d, make(4))
    print("end")
