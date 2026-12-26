# An initializer's `self` is tracked field by field until every field is set: a
# field no return reads dies at its own store, a path that raises destroys the
# fields it holds, and a field moved out ahead of a raising call and set again
# after it is not destroyed where the call raises.


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


def take(var item: Item):
    print("take", item.id)


def risky(fail: Bool) raises:
    if fail:
        raise Error("risky")


struct Branch(Movable):
    var a: Item
    var b: Item

    def __init__(out self, both: Bool, fail: Bool) raises:
        if both:
            self.a = Item(1)
        else:
            self.a = Item(2)
        self.b = Item(3)
        print("stored")
        risky(fail)


struct Unread(Movable):
    var a: Item
    var b: Item

    def __init__(out self, first: Bool) raises:
        if first:
            self.a = Item(4)
        self.b = Item(5)
        print("raising")
        raise Error("unread")


struct Overwritten(Movable):
    var item: Item

    def __init__(out self):
        self.item = Item(6)
        print("first")
        self.item = Item(7)


struct Refilled(Movable):
    var a: Item
    var b: Item

    def __init__(out self, fail: Bool) raises:
        self.a = Item(8)
        self.b = Item(9)
        take(self.a^)
        risky(fail)
        self.a = Item(10)


struct Replaced(Movable):
    var a: Item
    var b: Item

    def __init__(out self, a: Int, b: Int):
        self.a = Item(a)
        self.b = Item(b)

    def __init__(out self, a: Int):
        self.a = Item(a)
        self.b = Item(0)
        self = Self(11, 12)


struct Forever(Movable):
    var a: Item
    var b: Item

    def __init__(out self, fail: Bool) raises:
        self.a = Item(13)
        while True:
            risky(fail)


def main():
    for fail in [False, True]:
        try:
            var branch = Branch(not fail, fail)
            print("built", branch.a.id, branch.b.id)
        except e:
            print("caught", e)
        try:
            var unread = Unread(fail)
            print("built", unread.a.id)
        except e:
            print("caught", e)
        try:
            var refilled = Refilled(fail)
            print("built", refilled.a.id, refilled.b.id)
        except e:
            print("caught", e)
    var overwritten = Overwritten()
    print("built", overwritten.item.id)
    var replaced = Replaced(1)
    print("built", replaced.a.id, replaced.b.id)
    try:
        var forever = Forever(True)
        print("built", forever.a.id)
    except e:
        print("caught", e)
