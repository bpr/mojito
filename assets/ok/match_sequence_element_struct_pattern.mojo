# Struct and field patterns inside a sequence element match the element's
# fields, over a `List` element and over a value a getter returns.
@fieldwise_init
struct P(Copyable, ImplicitlyCopyable):
    var x: Int
    var y: Int


struct Ps(Sized, Copyable):
    def __init__(out self):
        pass

    def __len__(self) -> Int:
        return 1

    def __getitem__(self, i: Int) -> P:
        print("get", i)
        return P(i, i + 10)


def main():
    var xs: List[P] = [P(1, 2), P(3, 4)]
    match xs:
        case [P(x=q), _]:
            print(q)
        case _:
            print("other")
    match xs:
        case [P(x=1, y=q), P(x=r)]:
            print(q, r)
        case _:
            print("other")
    match xs:
        case [{x=a}, {y=b}]:
            print(a, b)
        case _:
            print("other")
    match xs:
        case [P(x=9), _]:
            print("no")
        case [_, P(y=4)]:
            print("yes")
        case _:
            print("other")
    var p = Ps()
    match p:
        case [P(x=a, y=b)]:
            print(a, b)
        case _:
            print("other")
    match p:
        case [{x=a, y=b}]:
            print(a, b)
        case _:
            print("other")
    match p:
        case [P(x=0, y=a)]:
            print(a)
        case _:
            print("other")
