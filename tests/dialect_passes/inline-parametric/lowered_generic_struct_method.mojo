struct Box[k: Int](Copyable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    @always_inline("nodebug")
    def bump(mut self):
        self.value += Self.k

    @always_inline("nodebug")
    def scaled[j: Int](self) -> Int:
        return self.value * j


def struct_method(var b: Box[3]) -> Int:
    b.bump()
    return b.scaled[2]()


def main():
    print(struct_method(Box[3](5)))
