# An `OriginSet` argument converts to any other set, as at the pin: a
# declaration, a transfer, and a call's inference of one binder from two
# arguments holding different sets all accept, while an `Origin` slot beside
# it stays part of the type's identity.
struct C[os: OriginSet](Movable):
    def __init__(out self):
        pass


struct W[os: OriginSet, o: Origin](Movable):
    def __init__(out self):
        pass


def both[os: OriginSet](c: C[os], d: C[os]):
    print("both")


def retag[os: OriginSet](var c: C[os]):
    var z = 3
    var d: C[origin_of(z)._mlir_origin] = c^
    _ = d^
    print("retag", z)


def main():
    var x = 1
    var y = 2
    var c: C[origin_of(x)._mlir_origin] = C[origin_of(y)._mlir_origin]()
    var subset: C[origin_of(x)._mlir_origin] = C[origin_of(x, y)._mlir_origin]()
    var w: W[origin_of(x)._mlir_origin, origin_of(x)] = W[
        origin_of(y)._mlir_origin, origin_of(x)
    ]()
    both(C[origin_of(x)._mlir_origin](), C[origin_of(y)._mlir_origin]())
    var cx = C[origin_of(x)._mlir_origin]()
    var cy = C[origin_of(y)._mlir_origin]()
    both(cx, cy)
    retag(c^)
    _ = subset^
    _ = w^
    print(x, y)
