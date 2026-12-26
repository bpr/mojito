# With one field moved out, the others can still be read, called, moved, and
# stored to before it is assigned again, whoever holds the value: a `var` or
# `mut` parameter, a local, or an initializer's `self`.
struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)

    def bump(mut self):
        self.id += 100


struct Pair(Movable):
    var first: Item
    var second: Item
    var count: Int

    def __init__(out self, base: Int):
        self.first = Item(base + 1)
        self.second = Item(base + 2)
        self.count = base


struct Nested(Movable):
    var left: Pair
    var right: Pair

    def __init__(out self):
        self.left = Pair(10)
        self.right = Pair(20)
        take(self.right.first^)
        print("beside", self.left.first.id, self.right.second.id)
        self.right.first = Item(23)


def take(var item: Item):
    print("take", item.id)


def owned(var pair: Pair):
    take(pair.first^)
    pair.second.bump()
    pair.count += 1
    print(pair.second.id, pair.count)
    pair.second = Item(4)
    print("stored")
    pair.first = Item(3)
    print("refilled")


def borrowed(mut pair: Pair):
    var first = pair.first^
    print(pair.second.id)
    pair.first = pair.second^
    pair.second = first^


def nested(var both: Nested):
    take(both.left.first^)
    print(both.left.second.id, both.right.first.id)
    both.right = Pair(40)
    both.left.second = Item(14)
    both.left.first = Item(13)
    print("refilled")


def branches(var pair: Pair, c: Bool):
    take(pair.first^)
    if c:
        print(pair.second.id)
    else:
        pair.second = Item(5)
    pair.first = Item(6)
    print("joined")


def in_loop():
    var pair = Pair(50)
    for i in range(2):
        take(pair.first^)
        print(pair.second.id)
        pair.second = Item(60 + i)
        pair.first = Item(70 + i)
    print("looped")


def main():
    owned(Pair(0))
    var pair = Pair(0)
    borrowed(pair)
    print(pair.first.id, pair.second.id)
    nested(Nested())
    branches(Pair(0), True)
    branches(Pair(0), False)
    in_loop()
