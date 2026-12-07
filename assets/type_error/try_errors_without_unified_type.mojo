# expect: cannot find a unified error type for the try body: NoW1, NoW2
# The two raised types have no common type, and neither converts to
# `Error` (neither is `Writable`), so upstream's `finalizeErrorSlots`
# rejects the `try`.
struct NoW1(Movable):
    def __init__(out self):
        pass


struct NoW2(Movable):
    def __init__(out self):
        pass


def fn1() raises NoW1:
    raise NoW1()


def fn2() raises NoW2:
    raise NoW2()


def main():
    try:
        fn1()
        fn2()
    except:
        print("caught")
