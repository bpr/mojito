# Values dying at one point die in the reverse of the order they are tracked
# in, arguments ahead of locals, the closure's captures among them.


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


def show(a: Item, b: Item, c: Item, d: Item):
    print("show", a.id, b.id, c.id, d.id)


def owned(var a: Item, var b: Item):
    var c = Item(3)
    var d = Item(4)
    show(a, b, c, d)
    print("owned")


def captured(var a: Item, var b: Item):
    var c = Item(7)
    var d = Item(8)

    def print_all() {imm}:
        print("captured", c.id, a.id, d.id, b.id)

    print_all()
    print("done")


def early(var a: Item, var b: Item, leave: Bool):
    var c = Item(11)
    if leave:
        print("leave")
        return
    show(a, b, c, c)


def main():
    owned(Item(1), Item(2))
    captured(Item(5), Item(6))
    early(Item(9), Item(10), True)
    early(Item(12), Item(13), False)
