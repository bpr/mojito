# A `ref [o]` argument to a function applied at `origin_of(h)` may be a
# field of `h`: `h.x` is within `h`'s origin, as the pin's
# `OriginType::covers` walks field and element projections.
struct Holder:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


def read[o: Origin](ref [o] v: Int) -> Int:
    return v


def main():
    var h = Holder(1)
    print(read[origin_of(h)](h.x))
