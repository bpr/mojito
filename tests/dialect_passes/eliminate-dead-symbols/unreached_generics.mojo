struct Gone[n: Int]:
    def __init__(out self):
        pass

    def get(self) -> Int:
        return Self.n


struct Held[n: Int]:
    def __init__(out self):
        pass

    def get(self) -> Int:
        return Self.n


def callee[n: Int]() -> Int:
    return n


def used[n: Int]() -> Int:
    return callee[n]()


def unused[n: Int]() -> Int:
    return Gone[n]().get()


def lonely() -> Int:
    return unused[2]()


def main():
    var h = Held[1]()
    _ = h.get()
    _ = used[4]()
