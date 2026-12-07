# Inside a `ref[origin] self` body the receiver's origin is `origin`, and a
# field's is the projection `origin.x` within it, so a pointer to the field
# converts to `Pointer[Int, origin]`, as the pin's `OriginType::covers`
# walks field and element projections.
struct H:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def field[origin: Origin, //](ref[origin] self) -> Pointer[Int, origin]:
        return Pointer(to=self.x)


def main():
    var h = H(1)
    print(h.field()[])
