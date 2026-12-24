# An `hlcf.return` of a value, of a reference, and of nothing. The
# `return_*` error cases are this module with the operand, its type, or the
# function's result edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Mem:
    var reg: Reg

    def __init__(out self):
        self.reg = Reg()


def value(x: Reg) -> Reg:
    return x


def reference(ref m: Mem) -> ref[m.reg] Reg:
    return m.reg


def nothing(x: Reg):
    return


def main():
    var m = Mem()
    nothing(value(reference(m)))
