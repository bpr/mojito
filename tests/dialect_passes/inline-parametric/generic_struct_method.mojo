struct Box[k: Int](Copyable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    @always_inline("nodebug")
    def get(self) -> Int:
        return self.value + Self.k

    @always_inline("nodebug")
    def scaled[j: Int](self) -> Int:
        return self.value * j


def struct_method(b: Box[3]) -> Int:
    return b.get() + b.scaled[2]()


def main():
    print(struct_method(Box[3](5)))
