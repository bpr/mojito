# expect: doesn't have a memory origin in 'ref' binding
# An element a getter returns by value is an rvalue, which a 'ref' binding
# cannot name when it is register-passable.
struct Trio(Sized, ImplicitlyCopyable):
    var base: Int

    def __init__(out self, base: Int):
        self.base = base

    def __len__(self) -> Int:
        return 3

    def __getitem__(self, i: Int) -> Int:
        return self.base + i


def main():
    var t = Trio(10)
    match t:
        case [ref y, _, _]:
            print(y)
        case _:
            print("other")
