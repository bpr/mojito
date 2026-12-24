# A function value of a nested function, and one with compile-time
# arguments. The emitter captures nothing in one, since a capturing closure is
# a struct, so the capture of `captures` is written by hand. The
# `closure_make_*` error cases are this module with one operand, type, or
# argument edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


def closes():
    def nested(x: Reg, y: Reg) -> Reg:
        return y

    var f = nested


def applies():
    def nested[T: AnyType](x: Reg) -> Reg:
        return x

    var f = nested[Int]


def captures(x: Reg):
    def nested(y: Reg, z: Reg) -> Reg:
        return z

    var f = nested


def main():
    closes()
    captures(Reg())
    applies()
    print("ok")
