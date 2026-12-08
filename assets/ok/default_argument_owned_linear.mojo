# A defaulted `var` parameter owns the default the call evaluates, so a
# default of a type that is not `Deinitable` is the callee's to destroy, at
# a concrete struct and at a type parameter's bound.
# Expected output: 3, then 7
struct Res(Deinitable where False, Movable):
    var id: Int

    def __init__(out self):
        self.id = 3

    def close(deinit self):
        pass


def take(var r: Res = Res()) -> Int:
    var id = r.id
    r^.close()
    return id


trait Maker(Defaultable, Movable):
    def id(self) -> Int:
        ...

    def finish(deinit self):
        ...


struct Seven(Maker):
    def __init__(out self):
        pass

    def id(self) -> Int:
        return 7

    def finish(deinit self):
        pass


def use[T: Maker](var t: T = T()) -> Int:
    var id = t.id()
    t^.finish()
    return id


def make[T: Maker]() -> Int:
    return use[T]()


def main():
    print(take())
    print(make[Seven]())
