# A `var self` call takes its temporary receiver, also one that carries a
# loan: the value is destroyed once, by the method that owns it.


struct View[o: ImmOrigin](Movable):
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p

    def __init__(out self, *, deinit move: Self):
        self.p = move.p

    def __deinit__(deinit self):
        print("del", self.p[])

    def keep(var self) -> Int:
        return self.p[]

    def itself(var self) -> Self:
        return self^


def make[o: ImmOrigin](p: Pointer[Int, o]) -> View[o]:
    return View(p)


def written(n: Int):
    var m = n
    print(View(Pointer(to=m)).keep())


def returned(n: Int):
    var m = n
    print(make(Pointer(to=m)).keep())


def chained(n: Int):
    var m = n
    print(make(Pointer(to=m)).itself().keep())


def main():
    written(1)
    returned(2)
    chained(3)
