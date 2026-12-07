# A bracket binding an origin binder binds its implicit `_mlir_origin`
# binder too, as the pin infers `o._mlir_origin` from `o`: the value is
# concrete, so each call through it binds nothing more.
def borrow[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:
    return value


def generic[
    T: Copyable & Deinitable,
    origin: Origin[mut=True],
](ref[origin] value: T) -> ref[origin] T:
    return value


def main():
    var value = 39

    var top = borrow[origin_of(value)]
    ref a = top(value)
    a += 1

    def inner[origin: Origin[mut=True]](
        ref[origin] item: Int
    ) -> ref[origin] Int:
        return item

    var nested = inner[origin_of(value)]
    ref b = nested(value)
    b += 1

    var typed = generic[Int, origin_of(value)]
    ref c = typed(value)
    c += 1
    print(value)
