# Only the arm a conditional parameter takes is evaluated: the other may read
# past the end of a pack, or call a function that never returns.
struct Tag[n: Int](Copyable, Movable):
    def __init__(out self):
        pass

    def get(self) -> Int:
        return Self.n


struct Flag[b: Bool](Copyable, Movable):
    def __init__(out self):
        pass

    def get(self) -> Bool:
        return Self.b


def tagged[
    *Ts: AnyType, n: Int
]() -> Tag[1 if n >= 2 else (2 if conforms_to(Ts[n], Copyable) else 3)]:
    return {}


def flagged[
    *Ts: AnyType, n: Int
]() -> Flag[n < 2 and conforms_to(Ts[n], Copyable)]:
    return {}


def negative(n: Int) -> Bool:
    var held = List[Int]()
    held.append(n)
    return held[0] < 0


# Never returns for a negative `n`.
def countdown(n: Int) -> Int:
    var i = n
    while i != 0:
        i -= 1
    return 100


def reaches_zero(n: Int) -> Bool:
    var i = n
    while i != 0:
        i -= 1
    return True


def picked[n: Int]() -> Int:
    comptime r = 7 if negative(n) else countdown(n)
    return r


def either[n: Int]() -> Bool:
    comptime r = negative(n) or reaches_zero(n)
    return r


def main():
    print(tagged[Int, String, n=1]().get())
    print(tagged[Int, String, n=5]().get())
    print(flagged[Int, String, n=1]().get())
    print(flagged[Int, String, n=5]().get())
    print(picked[-3]())
    print(picked[5]())
    print(either[-3]())
    print(either[5]())
