# A bare `ref` argument declares an infer-only `x_is_mut` binder, so the
# function read as a value leaves it unbound, as the pin names it.
# expect: cannot use parametric function as a runtime closure: parameter 'x_is_mut' of type '__mlir_type.`!kgen.scalar<bool>`' is not bound
def r(ref x: Int):
    print(x)


def main():
    var f = r
    var y = 1
    f(y)
