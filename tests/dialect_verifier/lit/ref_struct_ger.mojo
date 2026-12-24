# The steps of a `lit.ref_struct_ger`: a field, a tuple's and an array's
# element, and a field at a parameter index. No source spells the last
# three: `ref_struct_ger.mlir` is this program with `Tup` spelled
# `!kgen.struct<(Reg, Other)>`, `Arr` spelled `!pop.array<2, Reg>`, and the
# steps written by hand. The `ref_struct_ger_*` error cases are that module
# with one step's type or index edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Other(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Tup(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Arr(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Box[T: TrivialRegisterPassable]:
    var value: Self.T
    var other: Other

    def __init__(out self, value: Self.T, other: Other):
        self.value = value
        self.other = other


def field(box: Box[Reg]) -> Reg:
    return box.value


def elements(tuple: Tup, array: Arr, reg: Reg) -> Reg:
    return reg


def at_a_parameter[n: Int](box: Box[Reg], reg: Reg) -> Reg:
    return reg


def main():
    var box = Box(Reg(), Other())
    _ = field(box)
    _ = elements(Tup(), Arr(), Reg())
    _ = at_a_parameter[0](box, Reg())
    print("ok")
