# A `ref self` method declares an infer-only `self_is_mut` binder, so the
# method read through its type leaves it unbound, as the pin names it.
# expect: cannot use parametric function as a runtime closure: parameter 'self_is_mut' of type '__mlir_type.`!kgen.scalar<bool>`' is not bound
struct S:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def get(ref self) -> Int:
        return self.x


def main():
    var f = S.get
    var s = S(1)
    print(f(s))
