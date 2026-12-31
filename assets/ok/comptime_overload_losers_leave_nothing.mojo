# Only the overload a compile-time call selects takes part in it: a losing
# candidate whose parameter a list argument would build with a raising
# constructor makes the call no raising one, so a `comptime` binding, a type
# argument, a `comptime assert`, and a `comptime for` range all take it. The
# rule holds for a function, a method, a static, and an initializer.


struct Sum(Copyable):
    var x: Int

    def __init__(out self, x: Int, y: Int):
        self.x = x + y


struct Gap(Copyable):
    var x: Int

    def __init__(out self, x: Int, y: Int) raises:
        self.x = x - y


def total(a: Sum) -> Int:
    return a.x


def total(a: Gap, *rest: Int) -> Int:
    return a.x


struct Meter(Copyable):
    var v: Int

    def __init__(out self, a: Sum):
        self.v = a.x

    def __init__(out self, a: Gap, *rest: Int):
        self.v = a.x

    def read(self, a: Sum) -> Int:
        return a.x + self.v

    def read(self, a: Gap, *rest: Int) -> Int:
        return a.x

    @staticmethod
    def of(a: Sum) -> Int:
        return a.x

    @staticmethod
    def of(a: Gap, *rest: Int) -> Int:
        return a.x


def width[n: Int]() -> Int:
    return n


def main():
    comptime L = [3, 4]
    comptime F = total({1, 2}) + L[0]
    comptime N = Meter({1, 2}).v + L[0]
    comptime K = Meter({1, 2}).read({3, 4})
    comptime J = Meter.of({5, 6}) + L[1]
    print(F, N, K, J)
    print(width[Meter.of({1, 2}) + L[0]](), width[Meter({4, 5}).v]())
    comptime if total({1, 2}) + 0 > 2:
        print("over two")
    comptime assert Meter.of({1, 2}) + 0 == 3, "three"
    comptime for i in range(Meter.of({1, 1})):
        print(i)
