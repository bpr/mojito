struct Box[k: Int]:
    var value: Int

    @always_inline("nodebug")
    def __init__(out self, value: Int):
        self.value = value * Self.k


def constructor(x: Int) -> Int:
    var b = Box[4](value=x)
    return b.value


def main():
    print(constructor(5))
