# expect: a pattern reaching two parts of a register-passable tuple
# A register-passable tuple a sequence element's getter returns by value is
# consumed by the first element the pattern reaches, as at the pin, so a
# pattern reaching a second element is rejected.
struct Pairs(Sized, Copyable):
    def __init__(out self):
        pass

    def __len__(self) -> Int:
        return 1

    def __getitem__(self, i: Int) -> Tuple[Int, Int]:
        print("get", i)
        return (i, i + 10)


def main():
    var p = Pairs()
    match p:
        case [(0, a)]:
            print(a)
        case _:
            print("other")
