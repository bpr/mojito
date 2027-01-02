# A getter that collects its index converts it where the pair is formed, before
# the right-hand side, and the setter takes that one temporary, which a getter
# that owns what it collects copies out of a name.


struct Key(Copyable, ImplicitlyCopyable, Movable):
    var id: Int

    @implicit
    def __init__(out self, id: Int):
        self.id = id
        print("key", id)

    def __init__(out self, *, copy: Self):
        self.id = copy.id
        print("copy", self.id)

    def __deinit__(deinit self):
        print("del", self.id)


struct Table(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, *keys: Key) -> Int:
        print("get", keys[0].id, len(keys))
        return self.total

    def __setitem__(mut self, *keys: Key, value: Int):
        print("set", keys[0].id, value)
        self.total = value


struct Mixed(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, *keys: Key) -> Int:
        print("get", keys[0].id)
        return self.total

    def __setitem__(mut self, var key: Key, value: Int):
        print("set", key.id, value)
        self.total = value


def one(i: Int) -> Int:
    print("one", i)
    return i


def main():
    var table = Table()
    table[2, one(3)] += one(1)
    print("-- name")
    var key = Key(5)
    table[key] += one(1)
    print("-- mixed")
    var mixed = Mixed()
    mixed[4] += one(1)
    mixed[key] += one(1)
    print("end", key.id)
