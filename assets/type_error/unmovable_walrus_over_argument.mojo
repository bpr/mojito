# A walrus constructs its call's result in the variable, as an assignment does.
# expect: aliasing values passed immutably to 'b' argument and constructed as a result in 'rebuild' call
struct Buf(Movable where False):
    var n: Int
    var t: String

    def __init__(out self, n: Int):
        self.n = n
        self.t = String("t")

    def __init__(out self, *, v: StringSpan):
        self.n = v.byte_length()
        self.t = String(v)


def rebuild(b: Buf, out r: Buf):
    r = Buf(b.n + 1)


def main():
    var b = Buf(1)
    if (b := rebuild(b)).n == 2:
        print("two")
