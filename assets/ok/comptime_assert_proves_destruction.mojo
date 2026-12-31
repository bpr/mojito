# A `comptime assert conforms_to(T, Deinitable)` licenses the destruction of a
# `T` made after it, and so does the arm of a `comptime if`. A value the taken
# arm consumes is owed nothing, whatever the dead arm leaves.


def make[T: Defaultable & Movable]() -> T:
    return T()


def moved[T: Movable](var x: T):
    comptime assert conforms_to(T, Deinitable)
    var y = x^
    print("moved")


def made[T: Defaultable & Movable]():
    comptime assert conforms_to(T, Deinitable)
    _ = T()
    var y = make[T]()
    print("made")


# A variable declared ahead of the assert has the type its first store gives it.
def stored_after[T: Defaultable & Movable]():
    var x: T
    var y: T
    comptime assert conforms_to(T, Deinitable)
    x = make[T]()
    if True:
        y = make[T]()
    else:
        y = make[T]()
    print("stored after")


def in_arm[T: Defaultable & Movable]():
    comptime if conforms_to(T, Deinitable):
        var y = T()
        print("in arm")


@explicit_destroy("close it")
struct R(not Deinitable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def close(deinit self):
        print("close", self.n)


def taken():
    var r = R(3)
    comptime if True:
        r^.close()
    else:
        print("dead")
        r^.close()


def main():
    moved(1)
    made[Int]()
    made[String]()
    stored_after[String]()
    in_arm[String]()
    taken()
