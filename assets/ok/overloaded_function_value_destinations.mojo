# An overloaded function's name has no type of its own: the type of the
# destination selects one function of the set, whatever the destination is. It
# is an argument by position, by keyword, or in a collector, of a function, a
# method, a static method, or a constructor; a default; an arm of a
# conditional; a walrus; or a callable parameter. With no destination, the
# brackets select one. A generic call reads its arguments in order, so an
# earlier argument may solve the type a later one is selected at.


def f(x: Int) -> Int:
    return x + 1


def f(x: Bool) -> Bool:
    return not x


def scaled[n: Int](x: Int) -> Int:
    return n * x


def scaled[n: Int, m: Int](x: Int, y: Int) -> Int:
    return n * x + m * y


def beside(x: Int) -> Int:
    return x * 7


def beside[T: Writable](x: T) -> Int:
    return 0


def other(x: Int) -> Int:
    return x - 1


def use(h: def(Int) thin -> Int, at: Int = 1) -> Int:
    return h(at)


def use_all(*hs: def(Int) thin -> Int) -> Int:
    var total = 0
    for i in range(len(hs)):
        total += hs[i](10)
    return total


def defaulted(h: def(Int) thin -> Int = f) -> Int:
    return h(20)


def by_parameter[h: def(Int) thin -> Int]() -> Int:
    return h(30)


def solved[T: ImplicitlyCopyable & Deinitable](x: T, h: def(T) thin -> T) -> T:
    return h(x)


struct Holder:
    var got: Int

    def __init__(out self, h: def(Int) thin -> Int):
        self.got = h(40)

    def __init__(out self, h: def(Int) thin -> Int, at: Int):
        self.got = h(at)

    def run(self, h: def(Int) thin -> Int) -> Int:
        return h(self.got)

    def pick(self, h: def(Int) thin -> Int) -> Int:
        return h(1)

    def pick(self, h: def(String) thin -> Int) -> Int:
        return 0

    def default(self, h: def(Int) thin -> Int = f) -> Int:
        return h(self.got)

    def solved[T: ImplicitlyCopyable & Deinitable](
        self, x: T, h: def(T) thin -> T
    ) -> T:
        return h(x)

    @staticmethod
    def apply(h: def(Int) thin -> Int) -> Int:
        return h(50)

    @staticmethod
    def times[n: Int](x: Int) -> Int:
        return n * x

    @staticmethod
    def times[n: Int, m: Int](x: Int, y: Int) -> Int:
        return n * m


struct Kept[T: ImplicitlyCopyable & Deinitable]:
    var got: Self.T

    def __init__(out self, x: Self.T, h: def(Self.T) thin -> Self.T):
        self.got = h(x)


def main():
    # Arguments, and a default.
    print(use(f), use(h=f, at=5), use_all(f, other, f), defaulted())
    print(use(beside))

    # A method, an overloaded one, a static one, and constructors.
    var holder = Holder(f)
    print(holder.got, Holder(f, 6).got, Holder(h=f, at=7).got)
    print(holder.run(f), holder.pick(f), holder.default(), Holder.apply(f))

    # One arm of a conditional and both, and a walrus.
    var yes = holder.got > 0
    var one: def(Int) thin -> Int = f if yes else other
    var both: def(Int) thin -> Int = f if yes else f
    print(one(1), both(2))
    var held: def(Int) thin -> Int = other
    print(use((held := f)), held(8))

    # A callable parameter.
    print(by_parameter[f](), by_parameter[h=f]())

    # The brackets alone.
    var four = scaled[4]
    var five = scaled[5, 6]
    var eight = Holder.times[8]
    print(four(2), five(1, 1), eight(2))

    # An earlier argument solves the type the function is selected at.
    print(solved(3, f), solved(True, f), holder.solved(4, f))
    print(Kept(5, f).got, Kept(True, f).got)
