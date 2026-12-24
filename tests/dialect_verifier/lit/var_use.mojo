# A copy and a move of a slot whose struct has the member each runs, and a
# copy of one whose struct has none. The `*_member_*` error cases of
# `lit.ref_load` and `lit.load_consume` are this module with a use's mode or
# member, or the member's declaration, edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Mem(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x

    def __init__(out self, *, deinit move: Self):
        self.x = move.x


def copies(m: Mem) -> Mem:
    var n = m
    return n


def moves(var m: Mem) -> Mem:
    var n = m^
    return n^


def copies_register(r: Reg) -> Reg:
    return r


def main():
    print(copies(Mem(1)).x, moves(Mem(2)).x)
    _ = copies_register(Reg())
