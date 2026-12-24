# A `kgen.generator` whose entry block takes what its signature declares. The
# `generator_argument_*` error cases are this module with one argument of the
# entry block added or retyped.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


def takes(x: Reg):
    pass


def takes_none():
    pass


def main():
    takes(Reg())
    takes_none()
