# Arguments passed by address, each typed over an implicit origin of its own
# function: `held` over a mutable one, and `seen`, a memory-only `read`, over
# an immutable one, while `n` is typed by its value. Each
# `extern_generator_implicit_origin_*` case, and the two
# `extern_generator_*_argument_by_value`, is this module with the signature of
# `reads` edited.


struct Mem(Movable):
    def __init__(out self):
        pass


def reads(mut held: Mem, seen: Mem, n: Int):
    pass


def calls():
    var a = Mem()
    var b = Mem()
    reads(a, b, 1)


def main():
    calls()
