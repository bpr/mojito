# A method names an element of its struct's pack by its own parameter.
struct Bag[*Ts: AnyType]:
    def __init__(out self):
        pass

    def first[i: Int](self, x: Self.Ts[i]):
        pass


def main():
    Bag[Int, Bool]().first[0](1)
