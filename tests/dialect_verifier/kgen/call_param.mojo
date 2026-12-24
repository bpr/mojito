# A `kgen.call_param` of a trait's requirement: with a receiver, of an
# initializer, and of a `__next__` whose witness returns a reference. The
# `call_param_*` error cases are this module with one operand, type, or
# attribute edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


trait Shape(Deinitable):
    def __init__(out self):
        ...

    def join(mut self, other: Self) -> Reg:
        ...

    def touch(self):
        ...


struct Square(Shape):
    var reg: Reg

    def __init__(out self):
        self.reg = Reg()

    def join(mut self, other: Self) -> Reg:
        return other.reg

    def touch(self):
        pass


def joins[S: Shape](mut s: S, t: S) -> Reg:
    return s.join(t)


def joins_each[*Ts: Shape](*args: *Ts):
    comptime for i in range(args.__len__()):
        args[i].touch()


def builds[S: Shape](out s: S):
    s = S()


def copies[T: Copyable](t: T) -> T:
    return t.copy()


def steps[I: Iterator](mut it: I) raises StopIteration -> I.Element:
    return it.__next__()


def main():
    var s = Square()
    _ = joins(s, Square())
    joins_each(s)
    _ = builds[Square]()
    _ = copies(1)
    var l = [1, 2]
    var it = l.__iter__()
    try:
        _ = steps(it)
    except:
        pass
