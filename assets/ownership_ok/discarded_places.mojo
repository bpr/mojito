# A discard stores nothing, so `_ = x^` and the statement `x^` use their place
# and take nothing out of it: it dies whole after its last use, and may be used
# again.


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


def take(var item: Item):
    print("take", item.id)


@fieldwise_init
struct Pair(Movable):
    var first: Item
    var second: Item


def whole():
    var item = Item(1)
    _ = item^
    print("used", item.id)
    item^
    print("whole")


def fields():
    var pair = Pair(Item(2), Item(3))
    _ = pair.first^
    print("fields")
    var kept = Pair(Item(4), Item(5))
    _ = kept.first
    take(kept.first^)
    _ = kept.second^
    kept.first = Item(6)
    _ = kept^.second
    print("kept", kept.first.id)


def parameters(mut item: Item, var owned: Item):
    _ = item^
    _ = owned^
    print("item", item.id)

    def bump() {mut item}:
        _ = item^
        item.id += 1

    bump()


def main():
    whole()
    fields()
    var item = Item(7)
    parameters(item, Item(8))
    print("end", item.id)
