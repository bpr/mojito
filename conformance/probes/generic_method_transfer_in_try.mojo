# Does a generic method move its `var` parameter into a field's `append`
# inside `try`/`finally` (and so inside any `with` statement)?
# Both print `finally` then `2` (observed 2026-12-30 against
# `Mojo 1.4.0.dev2026122505 (4a28708a)`).
struct Bag[T: ImplicitlyCopyable & Deinitable](Movable):
    var items: List[Self.T]

    def __init__(out self, var items: List[Self.T]):
        self.items = items^

    def both(mut self, var value: Self.T) -> Int:
        try:
            self.items.append(value^)
            return len(self.items)
        finally:
            print("finally")


def main():
    var strings: List[String] = [String("x")]
    var b = Bag[String](strings^)
    print(b.both(String("y")))
