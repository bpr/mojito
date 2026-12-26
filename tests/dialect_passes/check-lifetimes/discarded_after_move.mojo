# A discard is a use of its place, which the move ahead of it leaves without a
# value.
struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        pass


def take(var item: Item):
    pass


def discard(var item: Item):
    take(item^)
    _ = item^
