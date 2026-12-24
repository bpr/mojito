# Loans of a field and of a list's element, whose interior generation the
# loan names, and the invalidations a write ends them by. `loans.mlir` has
# one edit by hand: the element's loans are held at an interior of their
# reference, as a loop's are. The `loans_establish_*` and
# `interiors_invalidate_*` error cases are that module with one operand or
# attribute edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Box:
    var value: Reg

    def __init__(out self, value: Reg):
        self.value = value


def lends_field(mut box: Box, reg: Reg):
    ref value = box.value
    value = reg


def lends_element(mut xs: List[Reg], i: Int, reg: Reg):
    ref x = xs[i]
    x = reg


def main():
    var box = Box(Reg())
    lends_field(box, Reg())
    var xs: List[Reg] = [Reg()]
    lends_element(xs, 0, Reg())
    print("ok")
