# expect: field 'pair.first' destroyed out of the middle of a value
# Nothing leaves the loop, so the only path destroys `pair` ahead of it.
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


def f(var pair: Pair):
    take(pair.first^)
    while True:
        pass


def main():
    f(Pair(Item(1), Item(2)))
