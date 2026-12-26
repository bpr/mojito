# expect: '__accesses' clause was already specified
def f(mut x: Int) __accesses(imm x) __accesses(imm x):
    pass


def main():
    pass
