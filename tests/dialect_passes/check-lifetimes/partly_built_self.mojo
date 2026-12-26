# An initializer's `out self` destroyed field by field until it is built: a
# field nothing reads dies at its store, and the fields a raise holds die
# there, `self` itself never.
struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        pass


def risky(fail: Bool) raises:
    pass


struct Pair(Movable):
    var first: Item
    var second: Item

    def __init__(out self, both: Bool) raises:
        self.first = Item(1)
        if both:
            self.second = Item(2)
        else:
            raise Error()
        risky(both)

    def __deinit__(deinit self):
        pass
