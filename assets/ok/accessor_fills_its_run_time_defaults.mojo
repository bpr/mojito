# An accessor takes an index as an operand only where the subscript writes one it takes at run
# time. The index of a `__getitem_param__` is its compile-time argument and `p[]` has none, so a
# run-time parameter of either takes its default, and a collector collects nothing.


@fieldwise_init
struct Defaulted(Copyable):
    var v: Int

    def __getitem_param__[i: Int](self, j: Int = 7) -> Int:
        return self.v + i * 10 + j


@fieldwise_init
struct Collecting(Copyable):
    var v: Int

    def __getitem_param__[i: Int](self, *j: Int) -> Int:
        return self.v + i * 10 + len(j)


@fieldwise_init
struct Place(Copyable):
    var v: Int

    def __getitem_param__[i: Int](ref self, j: Int = 7) -> ref[self.v] Int:
        print("at", i, j)
        return self.v


@fieldwise_init
struct Typed(Copyable):
    var v: Int

    def __getitem_param__[T: Writable](self, j: Int = 7) -> Int:
        return self.v + j


def open_index[n: Int](g: Defaulted) -> Int:
    return g[n + 1]


@fieldwise_init
struct Positional(Copyable):
    var v: Int

    def __getitem__(self, i: Int = 3) -> Int:
        return self.v + i


@fieldwise_init
struct Keyword(Copyable):
    var v: Int

    def __getitem__(self, *, k: Int = 2) -> Int:
        return self.v + k


@fieldwise_init
struct Variadic(Copyable):
    var v: Int

    def __getitem__(self, *i: Int) -> Int:
        return self.v + len(i)


@fieldwise_init
struct Reference(Copyable):
    var v: Int

    def __getitem__(ref self, i: Int = 2) -> ref[self.v] Int:
        print("i", i)
        return self.v


def main():
    print(Defaulted(1)[3], open_index[4](Defaulted(2)))
    print(Collecting(1)[3])
    var place = Place(1)
    place[3] = 4
    place[2] += 5
    print(place.v, place[1])
    print(Typed(1)[Int])

    print(Positional(1)[], Keyword(1)[], Variadic(1)[])
    var reference = Reference(1)
    reference[] = 4
    reference[] += 2
    print(reference.v, reference[])
