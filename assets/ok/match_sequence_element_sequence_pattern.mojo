# A sequence pattern inside a sequence element matches the element's own
# length and elements, with its own star, and a getter's elements are read
# in pattern order.
struct Grid(Sized, Copyable):
    def __init__(out self):
        pass

    def __len__(self) -> Int:
        print("glen")
        return 2

    def __getitem__(self, i: Int) -> List[Int]:
        print("gget", i)
        return [i, i + 1]


def main():
    var ys: List[List[Int]] = [[1]]
    match ys:
        case [[u]]:
            print(u)
        case _:
            print("other")
    var xs: List[List[Int]] = [[1, 2, 3], [4]]
    match xs:
        case [[a, *r], [b]]:
            print(a, len(r), b)
        case _:
            print("other")
    match xs:
        case [[1, x, _], [y]]:
            print(x, y)
        case _:
            print("other")
    match xs:
        case [[_, _], _]:
            print("no")
        case [[*_, z], _]:
            print("z", z)
        case _:
            print("other")
    var g = Grid()
    match g:
        case [[0, x], [y, _]]:
            print(x, y)
        case _:
            print("other")
    print("end")
