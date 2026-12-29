# expect: value of type 'Int' doesn't have a memory origin in origin specifier
# A `read` argument of a register-passable type is passed in a register, so a
# `ref` clause has no origin of it to name.
def f(a: Int, ref [a] b: Int) -> Int:
    return b


def main():
    pass
