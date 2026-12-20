struct Meter(Copyable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    @always_inline("nodebug")
    def reading(self) -> Int:
        return self.value * 10


def method_read_self(m: Meter) -> Int:
    return Meter.reading(m)


def main():
    print(method_read_self(Meter(5)))
