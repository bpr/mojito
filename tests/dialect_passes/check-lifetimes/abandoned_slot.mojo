# Each function abandons a value no context proves a destructor for:
# `slot` in its slot, `register` (`abandoned_register`) in a register,
# `dead_arm` (`abandoned_past_a_dead_arm`) past the arm that would close it, and
# `unproven` (`abandoned_by_a_conditional_destructor`) by a type whose own
# conformance its parameter leaves open.
@explicit_destroy("close it")
struct L(Deinitable where False, Movable):
    var n: Int

    def __init__(out self):
        self.n = 1

    def close(deinit self):
        pass


@explicit_destroy("free it")
struct Reg(Deinitable where False, RegisterPassable):
    var n: Int

    def __init__(out self):
        self.n = 1


struct Box[T: Movable](Deinitable where conforms_to(T, Deinitable), Movable):
    var v: Self.T

    def __init__(out self, var v: Self.T):
        self.v = v^


def slot(var l: L):
    pass


def make() -> Reg:
    return Reg()


def borrow(r: Reg):
    pass


def register():
    borrow(make())


def dead_arm(var l: L):
    comptime if False:
        l^.close()


def unproven[T: Movable](var b: Box[T]):
    pass
