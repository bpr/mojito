# A transfer of a `var *values: Self.T` collector iterates it through
# `VariadicList`'s borrowed `__iter__`, as the pin's does, so the `var`
# target copies each element, which a generic `T` that is not
# `ImplicitlyCopyable` cannot be.
# expect: 'T' for parameter 'loop item' does not conform to trait 'ImplicitlyCopyable'
struct Bag[T: Movable & Deinitable](Movable):
    var items: List[Self.T]

    def __init__(out self, var *values: Self.T):
        self.items = List[Self.T]()
        for var value in values^:
            self.items.append(value^)


def main():
    var b = Bag(String("x"), String("y"))
    print(len(b.items))
