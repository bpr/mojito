# expect: aliasing values passed mutably to 'self' argument and passed immutably to 'rhs' argument in '__imul__' call
# A `RegisterPassable` value whose destructor is not trivial is borrowed in
# its storage, so its read argument overlaps a `mut` borrow of the same value.
struct P(ImplicitlyCopyable, RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        pass

    def __imul__(mut self, rhs: Self):
        self.v = self.v * rhs.v


def main():
    var x = P(3)
    x *= x
    print(x.v)
