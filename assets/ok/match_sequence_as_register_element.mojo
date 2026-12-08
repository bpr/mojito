# An `as` over an element a getter returns by value binds it immutably, as
# the pin's subject-valued `as` does, with or without a `|` under it; over a
# `List` element, a reference, it names the element, so writes reach it.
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
        case [10 as y, z as w, _]:
            print(y, z, w)
        case _:
            print("other")
    match t:
        case [(10 | 11) as y, _, _]:
            print(y)
        case _:
            print("other")
    var xs: List[Int] = [1, 2]
    match xs:
        case [_ as b, _]:
            b += 5
        case _:
            pass
    print(xs[0])
