# With `pair.first` moved out, a store into `pair.second` ends the value it
# held and leaves the hole alone, and each part dies once at the end.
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


def f(var pair: Pair, var a: Item, var b: Item):
    take(pair.first^)
    pair.second = a^
    pair.first = b^


def main():
    f(Pair(), Item(3), Item(4))
