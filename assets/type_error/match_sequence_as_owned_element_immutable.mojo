# expect: expression must be mutable for in-place operator destination
# An 'as' over an element a getter returns by value binds it immutably.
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
        case [10 as y, _, _]:
            y += 1
            print(y)
        case _:
            print("other")
