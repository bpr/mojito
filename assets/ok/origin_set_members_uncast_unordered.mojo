# A set holds each origin without its cast and in no order, as at the pin: a
# set over `ImmOrigin(origin_of(x))` is the set over `origin_of(x)`, and
# `origin_of(x, y)` names the set `origin_of(y, x)` does.
struct C[os: OriginSet](Movable):
    def __init__(out self):
        pass


def main():
    var x = 1
    var y = 2
    var a = C[ImmOrigin(origin_of(x))._mlir_origin]()
    var b: C[origin_of(x)._mlir_origin] = a^
    var c = C[origin_of(x, y)._mlir_origin]()
    var d: C[origin_of(y, x)._mlir_origin] = c^
    _ = b
    _ = d
    print(x, y)
