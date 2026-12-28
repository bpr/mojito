# A generator type over a `def` type: what it yields is a function, so it is
# not the type of a generic function.
comptime Spelled = __generator_type[k: Int] def(x: Int) thin -> Int
comptime Over[T: AnyType] = __generator_type[k: Int] T
comptime Unary = def(x: Int) thin -> Int
comptime Inner = def[n: Int](
    g: Tag[__generator_type[k: Int] def(x: Array[Int, n]) thin -> Int]
) thin -> Int
comptime InnerOver = def[n: Int](
    g: Tag[Over[def(x: Array[Int, n]) thin -> Int]]
) thin -> Int


struct Tag[T: AnyType]:
    def __init__(out self):
        pass


def inc(x: Int) -> Int:
    return x + 1


comptime Always[k: Int] = inc


def take[G: __generator_type[k: Int] def(Int) thin -> Int]():
    print("took")


def take_yielding[T: AnyType, G: __generator_type[k: Int] T]():
    print("took over a parameter")


def show(tag: Tag[Spelled]):
    print("one type")


def show_inner(tag: Tag[Inner]):
    print("one inner type")


def main():
    var unread: Spelled
    take[Always]()
    take_yielding[def(x: Int) thin -> Int, Always]()
    show(Tag[__generator_type[k: Int] def(x: Int) thin -> Int]())
    show(Tag[Over[Unary]]())
    show_inner(Tag[InnerOver]())
