# Arguments passed by address, each typed over an implicit origin of its own
# function: `held` and `kept`, a memory-only `var`, over mutable ones, and
# `seen`, a memory-only `read`, over an immutable one, while `n` is typed by
# its value. Each `extern_generator_implicit_origin_*` case, and the three
# `extern_generator_*_argument_by_value`, is this module with the signature of
# `reads` edited.


struct Mem(Movable):
    def __init__(out self):
        pass


def reads(mut held: Mem, seen: Mem, var kept: Mem, n: Int):
    pass


def calls():
    var a = Mem()
    var b = Mem()
    reads(a, b, Mem(), 1)


def main():
    calls()
