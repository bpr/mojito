# expect: aliasing values passed mutably to 'c' argument and passed mutably to 'd' argument
# Each argument filling an `OriginSet` slot carries the set its own type
# holds, whatever set the binder infers: two values holding the set of one
# mutable `x` alias, as at the pin.
struct C[os: OriginSet]:
    def __init__(out self):
        pass


def both[os: OriginSet](c: C[os], d: C[os]):
    print("both")


def main():
    var x = 1
    var cx = C[origin_of(x)._mlir_origin]()
    both(cx, cx)
