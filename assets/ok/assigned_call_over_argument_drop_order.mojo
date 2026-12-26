# A call assigned over the place one of its arguments reaches builds its
# result in a temporary: the target's old value is destroyed once the call
# returns and before the result is stored, and it stays when the call raises.
struct T(Movable):
    var id: Int
    var s: String

    def __init__(out self, id: Int):
        self.id = id
        self.s = String("s")

    def __deinit__(deinit self):
        print("del", self.id)


def takes(v: StringSpan, id: Int) -> T:
    print("call", v)
    return T(id)


def again(t: T) -> T:
    print("again", t.id)
    return T(t.id + 10)


def bump(mut t: T) -> T:
    t.id += 100
    return T(t.id + 1)


def elem(mut x: Int, id: Int) -> T:
    x += 1
    return T(id + x)


def fails(v: StringSpan) raises -> T:
    raise Error("no")


def reset(mut t: T):
    t = takes(t.s.rstrip(), 7)
    print("in reset", t.id)


def main():
    var t = T(1)
    t = takes(t.s.rstrip(), 2)
    print("after", t.id)
    var r = t.s.rstrip()
    t = takes(r, 3)
    print("named", t.id)
    t = again(t)
    print("whole", t.id)
    t = bump(t)
    print("mut", t.id)
    t = elem(t.id, 5)
    print("elem", t.id)
    reset(t)
    print("reset", t.id)
    try:
        t = fails(t.s.rstrip())
    except e:
        print("caught", t.id)
    print("end")
