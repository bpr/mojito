# The conversions `lower-lit` leaves: a slot's storage to the reference a
# `read` argument takes, and a `Pointer` to the reference a move reads
# through. The `pointer_convert_*` error cases are this module with the
# result's element or address space edited.


struct Mem(Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, deinit move: Self):
        self.x = move.x


def reads(m: Mem):
    pass


def lends():
    var m = Mem(1)
    reads(m)


def takes(p: Pointer[Mem, MutUntrackedOrigin]) -> Mem:
    return __get_address_as_owned_value(p._get_kgen_pointer())


def main():
    lends()
    print("ok")
