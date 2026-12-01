# A struct's shell registers when a declaration first reads it, whatever
# the source order: an alias over a later struct, a shell typed by a later
# struct, and a shell default calling a later function.
comptime First = Later[4]


struct Holder[L: AnyType, k: Int = seven()]:
    @staticmethod
    def get() -> Int:
        return Self.k


struct Later[n: Int]:
    @staticmethod
    def twice() -> Int:
        return Self.n * 2


struct Wrap[t: Tag[5]]:
    @staticmethod
    def value() -> Int:
        return 3


struct Tag[m: Int]:
    def __init__(out self):
        pass


def seven() -> Int:
    return 7


def main():
    print(First.twice())
    print(Holder[First].get())
    print(Wrap[Tag[5]()].value())
