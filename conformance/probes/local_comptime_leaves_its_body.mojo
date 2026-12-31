# Does a body's `comptime` integer replace a module constant of its name in the
# bodies below it?
# The pin prints `3 5 5`: a name is found in the innermost scope that declares
# it. Mojito prints `3 3 3`, since the body's constant stays in the module's
# table. `docs/roadmap.md` R3838.
#
# Observed 2026-12-30 against `Mojo 1.4.0.dev2026122505 (4a28708a)`.
comptime N = 5


def first() -> Int:
    comptime N = 3
    return N


def second() -> Int:
    return N


struct Buf[n: Int]:
    @staticmethod
    def size() -> Int:
        return Self.n


def main():
    print(first(), second(), Buf[N].size())
