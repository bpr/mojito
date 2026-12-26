# expect: value of type 'Item' cannot be implicitly copied
# `or`'s owned result copies the operand it selects, which a move-only type
# does not allow.


struct Item(Movable, Boolable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __bool__(self) -> Bool:
        return self.id > 1

    def __deinit__(deinit self):
        print("del", self.id)


def main():
    var item = Item(1)
    var other = item or Item(2)
    print(other.id)
