# expect: 'out' arguments cannot have refined access specifications
# An `out` argument is the callee's to initialize.
def f(out x: Int) __accesses(imm x):
    x = 1


def main():
    pass
