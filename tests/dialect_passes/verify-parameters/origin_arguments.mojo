# Each origin argument of a call and of a function's constant has the type its
# parameter is declared with, once the call's mutability is in it. The origin
# `over` takes is as mutable as `View`'s own `mut`, which no argument of the
# call beside it binds.
#
# The origin argument of `marked` is typed mutable, where its parameter is as
# mutable as `mut`, in two:
# - `callee_origin_type_mismatch`: the callee of the call in `over`.
# - `constant_origin_type_mismatch`: the constant `over` passes to `ran`.
#
# No struct of the module keeps a conformance or a member.
def marked[m: Bool, //, o: Origin[mut=m]]():
    pass


def ran[f: def() thin]():
    pass


struct View[mut: Bool, //, o: Origin[mut=mut]]:
    def __init__(out self):
        pass

    def over[p: Origin[mut=Self.mut]](self):
        marked[p]()
        ran[marked[p]]()


def viewed[m: Bool, //, o: Origin[mut=m]](x: View[o]):
    x.over[o]()


def main():
    var a = 1
    viewed(View[origin_of(a)]())
