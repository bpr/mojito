struct Meter(Copyable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    @always_inline("nodebug")
    def scale[k: Int](mut self):
        self.value *= k


def generic_method(mut m: Meter) -> Int:
    m.scale[3]()
    return m.value


def main():
    var m = Meter(5)
    print(generic_method(m))
