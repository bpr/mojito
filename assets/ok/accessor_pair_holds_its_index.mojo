# An accessor pair holds its index as it was written: a place is read again at
# each accessor's call, and copied for a setter that owns it, and a conversion
# is each accessor's own.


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


struct Counts(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, key: Int) -> Int:
        print("get", key)
        return self.total

    def __setitem__(mut self, key: Int, value: Int):
        print("set", key, value)
        self.total = value


struct Converted(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, key: Key) -> Int:
        print("get", key.id)
        return self.total

    def __setitem__(mut self, key: Key, value: Int):
        print("set", key.id, value)
        self.total = value


struct Owning(Movable):
    var total: Int

    def __init__(out self):
        self.total = 0

    def __getitem__(self, key: Key) -> Int:
        print("get", key.id)
        return self.total

    def __setitem__(mut self, var key: Key, value: Int):
        print("set", key.id, value)
        self.total = value


def advance(mut i: Int) -> Int:
    i += 1
    return i * 10


def grow(mut x: Int, by: Int):
    x += by


def rename(mut key: Key) -> Int:
    key.id += 1
    return 1


def main():
    var counts = Counts()
    var i = 0
    counts[i] += advance(i)
    counts[i] = advance(i)
    grow(counts[i], advance(i))
    i, counts[i] = (7, 8)
    counts[i + 1] += advance(i)

    var converted = Converted()
    converted[2] += 1
    converted[i] += advance(i)
    print("-- key")
    var key = Key(5)
    converted[key] += rename(key)

    var owning = Owning()
    owning[key] += 1
    owning[key] += rename(key)
    print("end", key.id)
