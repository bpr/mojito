# expect: does not conform to trait 'Movable'
# A tuple display in a storage context is still the collector's call, so a
# `not Movable` element is rejected at a `Tuple[P, Int]` annotation too.


struct P(Writable, not Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def main():
    var t: Tuple[P, Int] = (P(1), 2)
    print(t[1])
