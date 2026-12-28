# A generator type names its own parameters by position, as upstream's does, and
# one inside another names the outer one's a signature further out.
comptime Outer = __generator_type[n: Int] __generator_type[m: Int] Array[Int, n]
comptime Again = __generator_type[n: Int] __generator_type[m: Int] Array[Int, n]
comptime Rows[a: Int, b: Int] = Array[Int, a](fill=b)
comptime Row[a: Int] = Rows[a, _]


struct Tag[T: AnyType]:
    def __init__(out self):
        pass


struct Held[n: Int, G: __generator_type[b: Int] Array[Int, n]]:
    def __init__(out self):
        pass


struct Filled[n: Int, a: Array[Int, n]]:
    def __init__(out self):
        pass


# What `G` yields names the `n` around it, whether `G` is applied whole or `Row`
# leaves a parameter open.
comptime Whole = def[n: Int, G: __generator_type[m: Int] Array[Int, n]](
    x: Filled[n, G[3]]
) thin -> Int
comptime Partial = def[n: Int](x: Held[n, Row[n]]) thin -> Int


def show(tag: Tag[Outer]):
    print("nested")


def show_whole(tag: Tag[Whole]):
    print("whole")


def show_partial(tag: Tag[Partial]):
    print("partial")


def main():
    show(Tag[Again]())
    show_whole(Tag[Whole]())
    show_partial(Tag[Partial]())
