# An `except` clause no raise of its `try` body reaches warns `unreachable
# 'except' clause` at its `except`, as upstream's `parseTryStmt` does when
# the clause is typed or the `try` has several: here a typed clause the
# body's `NoW` error skips, and both clauses of a `try` whose body raises
# nothing. The unreachable handlers do not read their bindings, so the
# program runs; `tests/compiler_test.rs` pins the warnings. The pin prints
# the same lines.
@fieldwise_init
struct AErr(Writable):
    pass


struct NoW(Movable):
    def __init__(out self):
        pass


def fn1() raises NoW:
    raise NoW()


def skipped():
    try:
        fn1()
    except AErr as _a:
        print("A")
    except:
        print("rest")


def nothing_raises():
    try:
        print("nothing raises")
    except AErr as _a:
        print("A")
    except as _e:
        print("rest")


def main():
    skipped()
    nothing_raises()
