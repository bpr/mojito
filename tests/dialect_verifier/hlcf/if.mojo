# An `hlcf.if` on a `Bool`. `if_condition_type` is this module with the `Reg`
# as the condition.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


def look(x: Reg):
    pass


def chooses(c: Bool, x: Reg):
    look(x)
    if c:
        pass


def main():
    chooses(True, Reg())
