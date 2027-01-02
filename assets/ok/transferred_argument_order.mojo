# What `^` gives a call ends at the call, after the other arguments are copied and
# read, and over a temporary it gives the temporary itself.
struct D(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy", self.v)

    def __deinit__(deinit self):
        print("end", self.v)


def owned_keywords(var x: D, var y: D):
    print("owned", x.v, y.v)


def read(x: D):
    print("read", x.v)


def many(var *xs: D, n: Int):
    print("many", len(xs), n)


def kw(var **kw: String) -> Int:
    return len(kw)


def main():
    var a = D(2)
    var b = D(3)
    owned_keywords(y=a, x=b)
    read(D(4)^)
    many(a^, b, n=a.v)
    print(b.v)
    var t: String = "t"
    print(kw(p=t, s=t^))
