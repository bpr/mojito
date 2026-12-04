# A `ref[o, a] self` receiver's clause names the address space its pointer
# lives in, and a result type naming that space only through a `Pointer`
# keeps the binder.


struct W:
    var x: Int

    def __init__(out self):
        self.x = 4

    def to_self[
        o: Origin, a: AddressSpace, //
    ](ref[o, a] self) -> Pointer[W, o, address_space=a]:
        return Pointer(to=self)

    def to_field[
        o: Origin, a: AddressSpace, //
    ](ref[o, a] self) -> Pointer[Int, o, address_space=a]:
        return Pointer(to=self.x).unsafe_origin_cast[o]()


def any_space[a: AddressSpace]() -> Pointer[Int, MutAnyOrigin, address_space=a]:
    var x = 4
    return rebind[Pointer[Int, MutAnyOrigin, address_space=a]](
        Pointer(to=x).unsafe_origin_cast[MutAnyOrigin]()
    )


def read(p: Pointer[W, _, address_space=AddressSpace.GENERIC]) -> Int:
    return p[].x


def main():
    var w = W()
    print(w.to_self()[].x)
    print(w.to_field()[])
    var p = w.to_self()
    p[].x = 9
    print(read(p), w.x)
    var q = any_space[AddressSpace.GENERIC]()
    print(q == q)
