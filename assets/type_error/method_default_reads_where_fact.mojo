# expect: does not conform to trait 'Writable'
# A default is checked with its method's signature, where the method's own
# `where` clause proves nothing, as at the pin: only its body assumes it.


struct Box[T: Copyable & Deinitable]:
    var v: Int

    def __init__(out self, v: Int = 4):
        self.v = v

    def show(self, x: Int = helper[Self.T]()) -> Int where conforms_to(
        Self.T, Writable
    ):
        return x + self.v


def helper[T: Writable]() -> Int:
    return 9


def main():
    print(Box[Int]().show())
