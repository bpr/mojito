# expect: value 'pair.first' cannot be consumed, because 'pair' is used later
# Upstream's `field_move_before_nested_infinite_loop` (`ownership_cldiags.mojo`).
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
    for _ in range(2):
        while True:
            pass
    pair.first = Item(3)
    print(pair.first.id, pair.second.id)


def main():
    f(Pair(Item(1), Item(2)))
