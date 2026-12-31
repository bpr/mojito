# An element of a temporary container is lent to a `read` parameter, and the
# temporary is destroyed after the call.
struct Dup(Copyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del", self.n)


def g(d: Dup):
    print("g", d.n)


def make() -> List[Dup]:
    var r = List[Dup]()
    r.append(Dup(40))
    return r^


def main():
    g(make()[0])
    print("end")
