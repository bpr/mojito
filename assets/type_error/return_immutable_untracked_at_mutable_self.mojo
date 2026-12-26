# expect: cannot return reference with incompatible origin
# Untracked storage returns at any origin no more mutable than it is: a
# read-only pointer's pointee is no `ref[self]` of a `mut self`.
struct View:
    var p: Pointer[Int, ImmUntrackedOrigin]

    def __init__(out self, p: Pointer[Int, ImmUntrackedOrigin]):
        self.p = p

    def shared(self) -> ref[self] Int:
        return self.p[]

    def at(mut self) -> ref[self] Int:
        return self.p[]


def main():
    pass
