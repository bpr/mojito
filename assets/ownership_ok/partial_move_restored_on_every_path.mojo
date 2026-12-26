# A field moved out may meet a path that never returns when it is assigned
# again first, and a path into an infinite loop destroys the whole value. A
# loop that ends only by `break` or `return` is no infinite one.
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


def before_abort(var pair: Pair, c: Bool):
    take(pair.first^)
    if c:
        pair.first = Item(3)
        abort("stop")
    pair.first = Item(4)
    print(pair.first.id, pair.second.id)


def inside_infinite_loop(var pair: Pair, c: Bool):
    if c:
        while True:
            take(pair.first^)
            pair.first = Item(5)
    print(pair.first.id, pair.second.id)


def left_by_break(var pair: Pair, c: Bool):
    while True:
        take(pair.first^)
        if c:
            break
        pair.first = Item(6)
        print("again")
        break
    pair.first = Item(7)
    print(pair.first.id, pair.second.id)


def left_by_return(var pair: Pair, c: Bool):
    while True:
        take(pair.first^)
        pair.first = Item(8)
        if not c:
            print(pair.first.id, pair.second.id)
            return


def main():
    before_abort(Pair(Item(1), Item(2)), False)
    inside_infinite_loop(Pair(Item(1), Item(2)), False)
    left_by_break(Pair(Item(1), Item(2)), True)
    left_by_return(Pair(Item(1), Item(2)), False)
