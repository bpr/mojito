# expect: value 'pair.first' cannot be consumed, because 'pair' is used later
# The path into the loop that never ends does not assign the field again, so
# the rest of `pair` would have to be destroyed there without it.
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
        while True:
            pass
    pair.first = Item(3)
    print(pair.first.id, pair.second.id)


def main():
    f(Pair(Item(1), Item(2)), False)
