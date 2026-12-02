# A `ref[o]` receiver or parameter over `o: Origin[mut=m]` is a handle as
# mutable as `o`: a reference reached through it, cast back to `o` and
# returned, writes through to the caller's `var`.
@fieldwise_init
struct W:
    var x: Int

    def get(ref self) -> ref[self.x] Int:
        return self.x

    def whole[m: Bool, //, o: Origin[mut=m]](ref[o] self) -> ref[self] Int:
        return Pointer(to=self.get()).unsafe_origin_cast[origin_of(self)]()[]


def field[m: Bool, //, o: Origin[mut=m]](ref[o] w: W) -> ref[o] Int:
    return Pointer(to=w.get()).unsafe_origin_cast[o]()[]


def main():
    var w = W(1)
    ref r = w.whole()
    r = 9
    print(w.x)
    field(w) = 4
    print(w.x)
    let_read(w)


def let_read(w: W):
    print(w.whole(), field(w))
