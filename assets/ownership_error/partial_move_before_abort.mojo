# expect: value 'pair.first' cannot be consumed, because 'pair' is used later
# A path that ends in a call that never returns is reached, so it needs the
# field as any other path does.
from std.os import abort


@fieldwise_init
struct Item(Movable):
    var id: Int

    def __deinit__(deinit self):
        print("del", self.id)


@fieldwise_init
struct Pair(Movable):
    var first: Item
    var second: Item


def take(var item: Item):
    print("take", item.id)


def f(var pair: Pair, c: Bool):
    take(pair.first^)
    if c:
        abort("stop")
    pair.first = Item(3)
    print(pair.first.id, pair.second.id)


def main():
    f(Pair(Item(1), Item(2)), False)
