# expect: use of uninitialized value 'item'
# A discard uses its place, which a move before it leaves without a value.


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


def take(var item: Item):
    print("take", item.id)


def main():
    var item = Item(1)
    take(item^)
    _ = item^
