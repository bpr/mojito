# The path into `stop`, which never returns, needs `pair` without the part
# moved out of it. The case holds the module `mojito import-mojo` prints, which
# `check-lifetimes` refuses.
struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        pass


struct Pair(Movable):
    var first: Item
    var second: Item

    def __init__(out self):
        self.first = Item(1)
        self.second = Item(2)


def take(var item: Item):
    pass


def stop() -> Never:
    while True:
        pass


def f(var pair: Pair, c: Bool):
    take(pair.first^)
    if c:
        stop()
    pair.first = Item(3)


def main():
    f(Pair(), False)
