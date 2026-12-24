# The copy, the move, and the death of a value whose struct has each member,
# a death through a reference, and a take through a pointer. In `ends` the
# copy is the emitter's. The move, the death of a register, and the death of
# a slot are written by hand, since `check-lifetimes` makes each a call of
# its member. The error cases of `mojito.value_copy`,
# `mojito.value_move`, `mojito.drop_reg`, `mojito.destroy`,
# `mojito.pointer_destroy`, and `mojito.pointer_take` are this module with
# one type, member, or operand edited.


struct Reg(ImplicitlyCopyable, RegisterPassable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x

    def __deinit__(deinit self):
        pass


struct Mem(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x

    def __init__(out self, *, deinit move: Self):
        self.x = move.x

    def __deinit__(deinit self):
        pass


def make() -> Reg:
    return Reg(1)


def ends(p: Pointer[Mem, MutUntrackedOrigin], i: Int):
    var m = p[]
    _ = make()


def writes_element(mut xs: List[Mem], i: Int, m: Mem):
    ref x = xs[i]
    x = m


def takes(p: Pointer[Mem, MutUntrackedOrigin]) -> Mem:
    return __get_address_as_owned_value(p._get_kgen_pointer())


def main():
    var xs: List[Mem] = [Mem(1)]
    writes_element(xs, 0, Mem(2))
    print(xs[0].x)
