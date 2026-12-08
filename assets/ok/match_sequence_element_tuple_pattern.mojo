# A tuple pattern inside a sequence element matches the element's tuple:
# literal tests and bindings inside it, `(_, _)` reads no element, a failed
# case destroys the element it read, an owned element's parts are copied or
# borrowed as its bindings say, and a `ref` inside a `List` element writes
# through.
struct Tracked(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, copy: Self):
        self.n = copy.n
        print("copy", self.n)

    def __deinit__(deinit self):
        print("del", self.n)


struct Rows(Sized, Copyable):
    def __init__(out self):
        pass

    def __len__(self) -> Int:
        print("len")
        return 2

    def __getitem__(self, i: Int) -> Tuple[Tracked, Int]:
        print("get", i)
        return (Tracked(i), i * 10)


struct Maker(Sized, Copyable):
    def __init__(out self):
        pass

    def __len__(self) -> Int:
        return 1

    def __getitem__(self, i: Int) -> Tuple[Tracked, Tracked]:
        print("get", i)
        return (Tracked(i), Tracked(i + 1))


def main():
    var xs: List[Tuple[Int, Int]] = [(1, 2), (3, 4)]
    match xs:
        case [(u, v), _]:
            print(u, v)
        case _:
            print("other")
    match xs:
        case [(5, _), _]:
            print("no")
        case [(1, a), (b, 4)]:
            print("yes", a, b)
        case _:
            print("other")
    var r = Rows()
    match r:
        case [(_, _), (_, _)]:
            print("wild")
        case _:
            print("other")
    match r:
        case [(a, 5), _]:
            print("no", a.n)
        case [(a, 0), (b, 10)]:
            print("yes", a.n, b.n)
        case _:
            print("other")
    print("--")
    var m = Maker()
    match m:
        case [(var a, _)]:
            print("body", a.n)
        case _:
            pass
    print("--")
    match m:
        case [(a, b)]:
            print("body", a.n, b.n)
        case _:
            pass
    print("--")
    match xs:
        case [(ref a, _), _]:
            a += 100
        case _:
            pass
    print(xs[0][0])
