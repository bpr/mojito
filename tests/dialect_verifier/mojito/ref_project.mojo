# The steps of a `mojito.ref_project`: a subscript, an alternative's
# payload, and a rebind. Only the bundled library's bodies hold one:
# `ref_project.mlir` is this program with `Alt` spelled
# `!kgen.variant<Reg, Other>` and the steps written by hand. The
# `ref_project_*` error cases, and `ref_make_through_a_read_only_pointer`,
# are that module with one operand, type, or index edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Other(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Alt(TrivialRegisterPassable):
    def __init__(out self):
        pass


def subscript(p: Pointer[Reg, MutUntrackedOrigin], i: Int) -> Reg:
    return Reg()


def payload(alt: Alt, reg: Reg) -> Reg:
    return reg


def rebinds(reg: Reg) -> Reg:
    return reg


def main():
    var regs: List[Reg] = [Reg()]
    _ = subscript(regs.unsafe_ptr().unsafe_origin_cast[MutUntrackedOrigin](), 0)
    _ = payload(Alt(), Reg())
    _ = rebinds(Reg())
    print("ok")
