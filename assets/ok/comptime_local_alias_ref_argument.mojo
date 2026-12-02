# A read of a local `comptime` binding is a parameter constant with no
# storage of its own: a `ref` parameter borrows the slot each read
# materializes, converted to the parameter's type, and the borrow is
# immutable.


def g(ref x: Int):
    print(x)


def f[m: Bool, //, o: Origin[mut=m]](ref[o] x: Int) -> Bool:
    return m


struct V:
    var v: Int

    def __init__(out self, ref x: Int):
        self.v = x


struct W:
    var b: Bool

    @implicit
    def __init__[m: Bool, //, o: Origin[mut=m]](out self, ref[o] x: Int):
        self.b = m


def take(w: W):
    print(w.b)


def main():
    comptime c = 5
    comptime d: Int = 7
    g(c)
    print(f(c))
    print(V(c).v)
    take(c)
    print(Pointer(to=c)[])
    g(d)
    print(f(d))
    take(d)
    print(Pointer(to=d)[])
