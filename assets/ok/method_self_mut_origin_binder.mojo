# A method's origin binder typed `Origin[mut=Self.mut]` takes the receiver's
# `mut`: a mutable receiver takes a mutable origin, an immutable one takes
# either (a mutable origin converts to its immutable form), and inside the
# struct `Self.o` has the binder's own mutability. Through a receiver whose
# `mut` is a binder `m`, it takes an origin of that same `mut`, and an
# immutable receiver takes an origin whose `mut` is a parameter.
struct S[mut: Bool, //, o: Origin[mut=mut]]:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def g[t: Origin[mut=Self.mut]](self):
        print(self.x)

    def h(self):
        self.g[Self.o]()

def k[m: Bool, //, o: Origin[mut=m]](s: S[o]):
    s.g[o]()

def j[o: Origin](ref[o] z: Int, r: S[ImmStaticOrigin]):
    r.g[o]()

def main():
    var y = 1
    var s = S[origin_of(y)](3)
    s.g[origin_of(y)]()
    s.h()
    var r = S[ImmOrigin(origin_of(y))](4)
    r.g[origin_of(y)]()
    r.g[ImmOrigin(origin_of(y))]()
    r.h()
    k(s)
    j(y, S[ImmStaticOrigin](5))
