# A `Box[T]` dies where `T` is proven `Deinitable`: by the function's clause, by
# the `comptime if` arm around the death, and by an assert ahead of the value.
struct Box[T: Movable](Deinitable where conforms_to(T, Deinitable), Movable):
    var v: Self.T

    def __init__(out self, var v: Self.T):
        self.v = v^


def by_clause[T: Movable](var b: Box[T]) where conforms_to(T, Deinitable):
    pass


def make[T: Movable]() -> Box[T]:
    return make[T]()


def by_arm[T: Movable]():
    comptime if conforms_to(T, Deinitable):
        _ = make[T]()


def by_assert[T: Movable]():
    comptime assert conforms_to(T, Deinitable)
    var b = make[T]()
