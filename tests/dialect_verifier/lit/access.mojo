# Every access of a slot, of a place, and through a reference: a field's
# and a whole slot's, a `ref` binding's and a pointer's, and a captured
# reference's out of the field that stores it. The error cases of `lit`'s
# access ops, and those of `mojito.ref_make` and of a generator's slots, are
# this module with one type, slot, or attribute edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Other(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Box[T: TrivialRegisterPassable]:
    var value: Self.T
    var other: Other

    def __init__(out self, value: Self.T, other: Other):
        self.value = value
        self.other = other


struct Mem(Movable):
    var reg: Reg

    def __init__(out self):
        self.reg = Reg()


struct Held(Movable):
    var mem: Mem

    def __init__(out self):
        self.mem = Mem()

    def take(deinit self) -> Mem:
        return self.mem^


def make() -> Mem:
    return Mem()


def reads(box: Box[Reg]) -> Reg:
    return box.value


def writes(mut box: Box[Reg], reg: Reg):
    box.value = reg


def binds(mut box: Box[Reg], reg: Reg) -> Reg:
    ref value = box.value
    value = reg
    return value


def declares(i: Int) -> Int:
    var x: Int = i
    return x


def writes_element(mut xs: List[Reg], i: Int, reg: Reg):
    ref x = xs[i]
    x = reg


def in_place() -> Mem:
    var mem = make()
    return mem^


def fills(mut p: Pointer[Reg, MutUntrackedOrigin]):
    pass


def lends(mut p: Pointer[Reg, MutUntrackedOrigin]):
    var q = p
    fills(p)
    fills(q)


def calls[F: def() -> Reg](f: F) -> Reg:
    return f()


def captures() -> Reg:
    var reg = Reg()

    def nested() {mut reg} -> Reg:
        reg = Reg()
        return reg

    return calls(nested)


def reads_through[o: ImmOrigin](p: Pointer[Reg, o]) -> Reg:
    ref r = p[]
    return r


def main():
    var box = Box(Reg(), Other())
    writes(box, reads(box))
    _ = binds(box, Reg())
    _ = Held().take()
    _ = in_place()
    var reg = Reg()
    _ = reads_through(Pointer(to=reg))
    _ = captures()
    _ = declares(1)
    var xs: List[Reg] = [Reg()]
    writes_element(xs, 0, Reg())
    print("ok")
