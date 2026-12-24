# A parameter's default converts its literal through an `@implicit`
# initializer, which the declaration's default names. The error case
# `default_names_a_struct` names the struct in its place.


struct Reg(TrivialRegisterPassable):
    @implicit
    def __init__(out self, v: IntLiteral[_]):
        pass


def peek(w: Reg = 3):
    pass


def main():
    peek()
