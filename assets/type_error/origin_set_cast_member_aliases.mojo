# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'same' call
# A set holds the storage below an immutable cast, as at the pin, so two values
# over the same cast origin alias as mutably as two over the origin itself.
struct C[os: OriginSet](Movable):
    def __init__(out self):
        pass


def same[os: OriginSet](a: C[os], b: C[os]):
    print("same")


def main():
    var x = 1
    var a = C[ImmOrigin(origin_of(x))._mlir_origin]()
    var b = C[ImmOrigin(origin_of(x))._mlir_origin]()
    same(a, b)
    print(x)
