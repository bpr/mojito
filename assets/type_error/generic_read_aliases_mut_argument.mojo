# expect: aliasing values passed mutably to 'a' argument and passed immutably to 'b' argument in 'bump' call
# How a `read` parameter borrows is its declared type's: a type parameter
# bounded by `RegisterPassable` proves no trivial destructor, so its argument
# is borrowed in storage though the type it binds would go in a register.
struct P(ImplicitlyCopyable, RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def bump[
    T: ImplicitlyCopyable & RegisterPassable & Deinitable
](mut a: P, b: T):
    a.v += 1


def main():
    var x = P(3)
    bump(x, x)
    print(x.v)
