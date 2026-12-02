# expect: type mismatch for return
# Inside a `ref[origin] self` body the receiver's origin is `origin`, but a
# field's is not: upstream's `origin_of(self.x)` is the field projection
# `origin.x`, so a pointer to the field is no `Pointer[Int, origin]`.


struct H:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def field[origin: Origin, //](ref[origin] self) -> Pointer[Int, origin]:
        return Pointer(to=self.x)


def main():
    var h = H(1)
    print(h.field()[])
