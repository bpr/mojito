# The six comparisons of literals are six predicates: `a > b` does not prove
# `b < a`.


def need[a: IntLiteral[_], b: IntLiteral[_]]() where b < a:
    print("bad")


def f[a: IntLiteral[_], b: IntLiteral[_]]() where a > b:
    need[a, b]()


def main():
    f[3, 2]()
