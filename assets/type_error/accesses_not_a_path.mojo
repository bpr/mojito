# expect: access origin must be a name, field, or element path
# A specifier names storage, never a computed value.
def f(mut x: Int) __accesses(imm String(x)):
    pass


def main():
    pass
