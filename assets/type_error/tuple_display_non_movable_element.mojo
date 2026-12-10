# expect: does not conform to trait 'Movable'
# A tuple display is `Tuple(a, b)`, whose collector requires `Movable`
# elements: a `not Movable` element selects no initializer, as at the pin.


struct P(Writable, not Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def main():
    var t = (P(1), 2)
    print(t[1])
