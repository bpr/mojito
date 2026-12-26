# expect: field 'self.first' destroyed out of the middle of a value
# Assigning `self` destroys the value it replaces, which misses the field moved
# out of it.


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


def take(var item: Item):
    print("take", item.id)


struct Pair(Movable):
    var first: Item
    var second: Item

    def __init__(out self):
        self.first = Item(1)
        self.second = Item(2)

    def __init__(out self, id: Int):
        self.first = Item(id)
        self.second = Item(id)
        take(self.first^)
        self = Self()


def main():
    print(Pair(3).first.id)
