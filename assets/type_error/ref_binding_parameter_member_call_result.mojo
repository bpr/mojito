# expect: doesn't have a memory origin
# A `ref` binding needs a memory origin: a struct parameter read through a
# call result is a register value, which no memory holds.
struct D[n: Int]:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


def make_d() -> D[5]:
    return D[5](1)


def main():
    ref r = make_d().n
    print(r)
