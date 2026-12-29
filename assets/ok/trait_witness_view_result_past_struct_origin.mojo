# A witness on a struct of its own parameters returns the pointer its own
# origin binder types, as the requirement's binder types its result.
trait Pick:
    def at[o: ImmOrigin](self, p: Pointer[Int, o]) -> Pointer[Int, o]:
        ...

    def pick[m: Bool, //, o: Origin[mut=m]](self, ref[o] x: Int) -> ref[o] Int:
        ...


@fieldwise_init
struct Held[q: ImmOrigin, T: AnyType](Pick):
    var p: Pointer[Int, Self.q]

    def at[r: ImmOrigin](self, p: Pointer[Int, r]) -> Pointer[Int, r]:
        return p

    def pick[n: Bool, //, r: Origin[mut=n]](self, ref[r] x: Int) -> ref[r] Int:
        return x


def through[P: Pick](held: P, x: Int) -> Int:
    return held.at(Pointer(to=x))[] + held.pick(x)


def main():
    var a = 1
    var b = 2
    var held = Held[_, Int](Pointer(to=a))
    held.pick(b) = 5
    print(b, held.at(Pointer(to=b))[], held.p[])
    print(through(held, 7))
