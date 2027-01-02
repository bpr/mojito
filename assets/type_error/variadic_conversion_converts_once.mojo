# expect: type mismatch for argument 'outer' to 'take': expected Outer, found Int
# A converting constructor that collects its argument takes one the
# collector's element type accepts as it is, never one that must convert
# first.


struct Inner(Copyable, Movable):
    var id: Int

    @implicit
    def __init__(out self, id: Int):
        self.id = id


struct Outer(Movable):
    var id: Int

    @implicit
    def __init__(out self, *inner: Inner):
        self.id = inner[0].id


def take(outer: Outer):
    print(outer.id)


def main():
    var id = 3
    take(id)
