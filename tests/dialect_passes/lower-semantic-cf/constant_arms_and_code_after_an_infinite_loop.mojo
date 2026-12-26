# A constant condition's dead arm becomes one `hlcf.unreachable`, so a `while
# True` nothing breaks from is never left, and what follows it is erased. A
# loop a `break` or a condition leaves keeps the code after it.
def g():
    pass


def never_left(c: Bool):
    if c:
        while True:
            g()
        g()
    g()


def left_by_break(c: Bool):
    while True:
        if c:
            break
    g()


def left_by_condition(c: Bool):
    while c:
        g()
    g()


def main():
    never_left(False)
    left_by_break(True)
    left_by_condition(False)
