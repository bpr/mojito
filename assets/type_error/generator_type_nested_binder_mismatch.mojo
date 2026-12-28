# The inner generator type names the outer one's parameter in one and its own in
# the other, so the two are two types, as at the pin.
# expect: type mismatch
comptime NamesOuter = __generator_type[n: Int] __generator_type[m: Int] Array[Int, n]
comptime NamesInner = __generator_type[n: Int] __generator_type[m: Int] Array[Int, m]


struct Tag[T: AnyType]:
    def __init__(out self):
        pass


def show(tag: Tag[NamesInner]):
    print("unreachable")


def main():
    show(Tag[NamesOuter]())
