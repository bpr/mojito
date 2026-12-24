# The binder of a `comptime for` is declared inside the loop, and the slot of
# a variable the loop declares, which is at the function's head, may name it.
#
# `loop_binder_after_loop` repeats the call of `Box` after the loop.
struct Box[n: Int]:
    def __init__(out self):
        pass


def loop[n: Int]():
    comptime for i in range(n):
        var b = Box[i]()


def main():
    loop[3]()
