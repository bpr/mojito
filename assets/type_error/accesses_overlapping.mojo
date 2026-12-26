# expect: overlapping origin access specifications
# Two specifiers of one clause may not cover the same storage.
def f(mut p: Tuple[Int, Int]) __accesses(imm p, mut p[0]):
    pass


def main():
    pass
