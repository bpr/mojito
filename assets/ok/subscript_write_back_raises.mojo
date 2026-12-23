# A written-back subscript whose accessors raise: a raising getter leaves
# no temporary to store or destroy, a raising setter destroys the element
# it was given, and an accessor's own error type converts to the enclosing
# function's. An operator's `mut self` operand is written back as a
# method's receiver is.


struct P(Copyable, Movable):
    var x: Int
    var q: List[Int]

    def __init__(out self, x: Int):
        self.x = x
        self.q = List[Int]()
        self.q.append(x)

    def __init__(out self, *, copy: Self):
        self.x = copy.x
        self.q = copy.q.copy()

    def __deinit__(deinit self):
        print("del", self.x)

    def __neg__(mut self) -> Int:
        self.x += 1
        return -self.x

    def bump(mut self, n: Int):
        self.x += n


struct Raising(Movable):
    var a: P

    def __init__(out self):
        self.a = P(1)

    def __getitem__(self, k: Int) raises -> P:
        print("get", k)
        if k == 9:
            raise Error("nine")
        return self.a.copy()

    def __setitem__(mut self, k: Int, v: P) raises:
        print("set", k)
        if k == 1:
            raise Error("one")
        self.a = v.copy()


@fieldwise_init
struct KeyError(Copyable, Movable, Writable):
    var key: Int

    def write_to(self, mut writer: Some[Writer]):
        writer.write("KeyError ", self.key)


struct Typed(Movable):
    var a: P

    def __init__(out self):
        self.a = P(20)

    def __getitem__(self, k: Int) raises KeyError -> P:
        if k == 9:
            raise KeyError(9)
        return self.a.copy()

    def __setitem__(mut self, k: Int, v: P) raises KeyError:
        if k == 1:
            raise KeyError(1)
        self.a = v.copy()


struct Plain(Movable):
    var a: P

    def __init__(out self):
        self.a = P(40)

    def __getitem__(self, k: Int) -> P:
        return self.a.copy()

    def __setitem__(mut self, k: Int, v: P):
        self.a = v.copy()


def bump(mut p: P, n: Int):
    p.x += n


def receiver(mut c: Raising, k: Int) raises:
    c[k].bump(1)


def argument(mut c: Raising, k: Int) raises:
    bump(c[k], 10)


def field(mut c: Raising, k: Int) raises:
    c[k].x = 5


def converted(mut c: Typed, k: Int) raises:
    c[k].bump(1)


def typed(mut c: Typed, k: Int) raises KeyError:
    c[k].x = 30


def negated(mut c: Plain) -> Int:
    return -c[0]


def main() raises:
    var c = Raising()
    receiver(c, 0)
    argument(c, 0)
    print(c.a.x)
    for k in [1, 9]:
        try:
            field(c, k)
        except e:
            print("caught", e)
        try:
            argument(c, k)
        except e:
            print("caught", e)
    print(c.a.x)

    var t = Typed()
    typed(t, 0)
    converted(t, 0)
    for k in [1, 9]:
        try:
            typed(t, k)
        except e:
            print("typed", e.key)
        try:
            converted(t, k)
        except e:
            print("converted", e)
    print(t.a.x)

    var p = Plain()
    print(negated(p), -p[0] + 1)
    print(p.a.x)
