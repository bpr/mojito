# An `@implicit` initializer whose `ref[o]` parameter names its own origin
# binder is the initializer's call on the source expression: `o` binds to
# the source's place and `m` to the capability it lends.


struct W:
    var b: Bool

    @implicit
    def __init__[m: Bool, //, o: Origin[mut=m]](out self, ref[o] x: Int):
        self.b = m


struct M:
    var v: Int

    @implicit
    def __init__[o: MutOrigin](out self, ref[o] x: Int):
        x += 1
        self.v = x


struct I:
    var v: Int

    @implicit
    def __init__[o: ImmOrigin](out self, ref[o] x: Int):
        self.v = x


@fieldwise_init
struct H:
    def show(self, w: W):
        print(w.b)


def take(w: W):
    print(w.b)


def read_only(a: Int):
    take(a)


def bump(m: M):
    print(m.v)


def view(i: I):
    print(i.v)


def main():
    var a = 1
    take(a)
    read_only(a)
    take(W(a))
    var w: W = a
    print(w.b)
    H().show(a)
    bump(a)
    print(a)
    view(a)
    view(7)
