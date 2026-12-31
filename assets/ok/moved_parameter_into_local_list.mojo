# A generic method moves its `var` parameter, of the struct's parameter type,
# into a local list and returns the list, whose type names no place of the
# method.
struct Shelf[T: Copyable & Deinitable]:
    var n: Int

    def __init__(out self):
        self.n = 0

    def filled(self, var value: Self.T) -> List[Self.T]:
        var result = List[Self.T]()
        result.append(value^)
        return result^


def main():
    var s = Shelf[String]()
    print(len(s.filled("a")))
