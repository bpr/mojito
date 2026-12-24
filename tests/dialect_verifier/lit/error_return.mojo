# A `lit.error_return` in a function that raises.
# `error_return_in_a_function_that_does_not_raise` is this module whose
# signature does not throw, and `try_yield_outside_a_try` ends the
# function with a `lit.try_yield`.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


def raises_reg() raises Reg:
    raise Reg()


def main():
    try:
        raises_reg()
    except:
        pass
