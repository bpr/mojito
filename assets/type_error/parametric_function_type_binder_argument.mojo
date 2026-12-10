# expect: cannot use parametric function as a runtime closure: parameter 'T' of type 'AnyType' is not bound
# A generic function whose own parameters are unbound is no run-time value,
# so it cannot be the argument a type parameter is deduced from.


def id[T: AnyType](x: Int) -> Int:
    return x


def h[T: AnyType](x: T):
    print(1)


def main():
    h(id)
