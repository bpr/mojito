# An initializer whose own storage an argument views, over a struct that
# cannot be moved. The movable form is
# `assets/ok/assign_interior_view_user_initializer_over_source.mojo`.
# expect: aliasing values passed immutably to 'v' argument and constructed as a result in 'Buf' initializer call
struct Buf(Movable where False):
    var n: Int
    var t: String

    def __init__(out self, n: Int):
        self.n = n
        self.t = String("t")

    def __init__(out self, *, v: StringSpan):
        self.n = v.byte_length()
        self.t = String(v)


def main():
    var b = Buf(1)
    b = Buf(v=b.t.rstrip())
    print(b.n)
