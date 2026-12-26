# A `^` argument reaches the storage it moves out of mutably, and the result
# would be constructed there while the callee still owns it.
# expect: aliasing values passed mutably to 'b' argument and constructed as a result in 'eat' call
struct Buf(Movable where False):
    var n: Int
    var t: String

    def __init__(out self, n: Int):
        self.n = n
        self.t = String("t")

    def __init__(out self, *, v: StringSpan):
        self.n = v.byte_length()
        self.t = String(v)


def eat(var b: Buf, out r: Buf):
    r = Buf(b.n + 1)


def main():
    var b = Buf(1)
    b = eat(b^)
    print(b.n)
