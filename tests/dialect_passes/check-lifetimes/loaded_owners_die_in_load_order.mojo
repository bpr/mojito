# Two owners last read by the operands of one call die after their loads, in
# the order of the loads, where their fields are loaded before the call.
struct Item(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        pass


def add(a: Int, b: Int) -> Int:
    return a + b


def sum() -> Int:
    var a = Item(1)
    var b = Item(2)
    return add(b.n, a.n)


def main():
    print(sum())
