# Inside a body, a `ref[o]` parameter's origin is the binder `o` its
# clause names, for the receiver as for any other parameter: a pointer to
# it is a `Pointer[T, o]`, `origin_of(x)` is `o`, a `ref` rebinding keeps
# `o`, and an argument passed on binds the callee's binder to `o`. A call
# result whose origin a `ref[o]` argument binds keeps that argument alive.


struct It[o: ImmOrigin]:
    var i: Int
    var p: Pointer[Holder, Self.o]

    def __init__(out self, i: Int, ref[Self.o] src: Holder):
        self.i = i
        self.p = Pointer(to=src)


struct Holder:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def it[o: ImmOrigin](ref[o] self) -> It[o]:
        return It[o](7, self)

    def whole[origin: Origin, //](ref[origin] self) -> Pointer[Self, origin]:
        return self.forward()

    def forward[origin: Origin, //](ref[origin] self) -> Pointer[Self, origin]:
        ref source = self
        return Pointer(to=source)


def get[o: MutOrigin](ref[o] x: Int) -> Pointer[Int, o]:
    return Pointer(to=x)


def get_imm[o: MutOrigin](ref[o] x: Int) -> Pointer[Int, ImmOrigin(o)]:
    return Pointer(to=x)


def view[o: MutOrigin](ref[o] x: Int) -> Pointer[Int, o]:
    return (
        Pointer(to=x)
        .unsafe_origin_cast[MutUntrackedOrigin]()
        .unsafe_origin_cast[origin_of(x)]()
    )


@fieldwise_init
struct P[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[List[Int], Self.o]
    var i: Int


def show_ref[m2: Bool, //, o2: Origin[mut=m2]](ref[o2] xs: List[Int]):
    var p: Pointer[List[Int], o2] = Pointer(to=xs)
    print(p[][0])
    var q = P(Pointer(to=xs), 1)
    print(q.src[][q.i])


def main():
    var h = Holder(3)
    var it = h.it()
    print(it.i, it.p[].x)
    print(h.whole()[].x)
    var a = 5
    print(get(a)[])
    print(get_imm(a)[])
    print(view(a)[])
    var xs: List[Int] = [1, 2, 3]
    show_ref(xs)
