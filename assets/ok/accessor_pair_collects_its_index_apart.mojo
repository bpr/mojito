# An augmented assignment through an accessor pair evaluates its index once,
# and hands it to each accessor as that one declares it: where it lies for a
# collector, and as a value for a parameter that takes one. An owning
# collector takes a copy of an index its caller keeps.


struct Key(Copyable, ImplicitlyCopyable, Movable):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id
        print("key", id)

    def __init__(out self, *, copy: Self):
        self.id = copy.id
        print("copy", self.id)

    def __deinit__(deinit self):
        print("del", self.id)


struct GetterCollects(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, *keys: Key) -> Int:
        print("get", keys[0].id)
        return self.total

    def __setitem__(mut self, key: Key, value: Int):
        print("set", key.id, value)
        self.total = value


struct SetterCollects(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, key: Key) -> Int:
        print("get", key.id)
        return self.total

    def __setitem__(mut self, *keys: Key, value: Int):
        print("set", keys[0].id, value)
        self.total = value


struct SetterOwns(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, *keys: Key) -> Int:
        print("get", keys[0].id)
        return self.total

    def __setitem__(mut self, var *keys: Key, value: Int):
        print("set", keys[0].id, value)
        self.total = value


def bump(mut key: Key) -> Int:
    key.id += 1
    return key.id


def main():
    var key = Key(1)
    var a = GetterCollects()
    a[key] += bump(key)
    a[Key(10)] += 1
    var b = SetterCollects()
    b[key] += bump(key)
    b[Key(20)] += 1
    b[key] = 4
    var c = SetterOwns()
    c[key] += 1
    c[Key(30)] += 1
    print("end", key.id, a.total, b.total, c.total)
