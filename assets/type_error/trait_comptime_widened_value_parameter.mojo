# A trait constant has its declared type, which may be wider than its own
# trait's, and a message names it by that type.
# expect: expected Int, found AnyTrait[Movable]
comptime Q: type_of(Movable) = Copyable


def n[x: Int]():
    pass


def main():
    n[Q]()
