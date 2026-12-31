# A call that leaves out a read parameter whose default builds a value of a
# type parameter not bound by `Deinitable` abandons that default temporary.
# expect: '(expression temporary)' abandoned without being explicitly destroyed: unhandled explicitly destroyed type 'Scaler'
trait Scaler(Defaultable, Movable):
    def plus(self, other: Self = Self()) -> Int:
        ...


struct A(Scaler):
    var v: Int

    def __init__(out self):
        self.v = 9

    def plus(self, other: Self = Self()) -> Int:
        return self.v + other.v


def add[T: Scaler](x: T) -> Int:
    return x.plus()


def main():
    print(add(A()))
