# expect: use of uninitialized value '(expression temporary)'
# An owning getter collector takes the index an augmented assignment built, so
# the setter has none left to read.


struct Key(Copyable, ImplicitlyCopyable, Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def __init__(out self, *, copy: Self):
        self.id = copy.id

    def __deinit__(deinit self):
        print("del", self.id)


struct Table(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, var *keys: Key) -> Int:
        return self.total + keys[0].id

    def __setitem__(mut self, *keys: Key, value: Int):
        self.total = value + keys[0].id


def main():
    var table = Table()
    table[Key(5)] += 1
    print(table.total)
