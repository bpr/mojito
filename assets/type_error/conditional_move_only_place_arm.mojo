# expect: value of type 'Item' cannot be implicitly copied
# A conditional's owned result copies the place it selects, which a move-only
# type does not allow.


struct Item(Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __deinit__(deinit self):
        print("del", self.id)


def main():
    var item = Item(1)
    var other = item if item.id == 1 else Item(2)
    print(other.id)
