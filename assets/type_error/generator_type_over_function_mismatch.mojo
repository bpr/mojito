# A generator that yields a function is no generic function, though a function
# type took the place of its parameter `T`.
# expect: type mismatch
comptime Over[T: AnyType] = __generator_type[n: Int] T
comptime Unary = def(x: Int) thin -> Int
comptime Generic = def[n: Int](x: Int) thin -> Int


struct Tag[T: AnyType]:
    def __init__(out self):
        pass


def show(tag: Tag[Generic]):
    print("unreachable")


def main():
    show(Tag[Over[Unary]]())
