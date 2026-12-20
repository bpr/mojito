struct Meter(Copyable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    @always_inline("nodebug")
    def scaled[k: Int](self) -> Int:
        return self.value * k


def generic_method(m: Meter) -> Int:
    return m.scaled[3]()


def main():
    print(generic_method(Meter(5)))
