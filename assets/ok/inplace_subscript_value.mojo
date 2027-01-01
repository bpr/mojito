# A value-returning subscript getter dispatches the element's in-place dunder:
# `r[i] += v` materializes the element, applies `__iadd__`, and writes the result
# back through `__setitem__` (Mojo does not use `__add__`).
@fieldwise_init
struct Counter(ImplicitlyCopyable, Movable):
    var value: Int

    def __iadd__(mut self, amount: Int):
        self.value += amount

@fieldwise_init
struct Row:
    var a: Counter
    var b: Counter

    def __getitem__(self, i: Int) -> Counter:
        return self.a if i == 0 else self.b

    def __setitem__(mut self, i: Int, v: Counter):
        if i == 0:
            self.a = v
        else:
            self.b = v

# The setter alone has a compile-time parameter.
struct Indexed:
    var v: List[Int]

    def __init__(out self):
        self.v = [1, 2, 3]

    def __getitem__(self, i: Int) -> Int:
        return self.v[i]

    def __setitem__[K: Indexer](mut self, i: K, v: Int):
        self.v[index(i)] = v

def grow(mut n: Int):
    n += 10

struct Log(Copyable, Movable):
    var seen: List[Int]
    var last: Int

    def __init__(out self, n: Int):
        self.seen = [n, n + 1]
        self.last = n

    def __iadd__(mut self, other: Self):
        self.seen.append(other.last)
        self.last += other.last

# Both accessors take `mut self`, so the getter ends what the setter ends.
struct Logs:
    var log: Log

    def __init__(out self):
        self.log = Log(1)

    def __getitem__(mut self, i: Int) -> Log:
        return self.log.copy()

    def __setitem__(mut self, i: Int, log: Log):
        self.log = log.copy()

# Each accessor builds a display index at its own parameter.
struct Keyed:
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, k: List[Int]) -> Int:
        return self.n + len(k)

    def __setitem__(mut self, k: List[Int], v: Int):
        self.n = v * 2 + len(k)

    def __getitem__(self, k: List[Float64], i: Int) -> Int:
        return self.n + len(k) * i

    def __setitem__(mut self, k: List[Float64], i: Int, v: Int):
        self.n = v + len(k) * i

def main():
    var r = Row(Counter(1), Counter(2))
    r[0] += 40
    r[1] += 5
    print(r[0].value, r[1].value)
    var indexed = Indexed()
    indexed[1] += 4
    grow(indexed[2])
    print(indexed.v[1], indexed.v[2])
    var logs = Logs()
    logs[0] += Log(7)
    print(logs.log.last, len(logs.log.seen))
    var keyed = Keyed()
    keyed[[1, 2, 3]] = 5
    print(keyed.n)
    keyed[[1, 2, 3]] += 1
    print(keyed.n)
    grow(keyed[[1, 2, 3]])
    print(keyed.n, keyed[[]])
    keyed[[1, 2.5], 3] = 4
    keyed[[1, 2.5], 3] += 1
    grow(keyed[[1, 2.5], 3])
    print(keyed.n, keyed[[1, 2.5], 3])
