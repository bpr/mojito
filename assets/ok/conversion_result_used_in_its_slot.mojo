# The result of an implicit conversion that borrows its source is used where
# the conversion built it: a `read` parameter takes its address and a `var`
# parameter the value itself, so neither the type's copy nor its move
# initializer runs. A field of a temporary is lent the same way, to a call or
# to a conversion that reads it.


struct View[o: Origin](Copyable, Movable):
    var at: Pointer[String, Self.o]
    var tag: String

    @implicit
    def __init__(out self, ref[Self.o] src: String):
        self.at = Pointer(to=src)
        self.tag = "v"

    def __init__(out self, *, copy: Self):
        print("copy view")
        self.at = copy.at
        self.tag = copy.tag

    def __init__(out self, *, deinit move: Self):
        print("move view")
        self.at = move.at
        self.tag = move.tag^

    def __deinit__(deinit self):
        print("drop view", self.at[])


@fieldwise_init
struct Loud(Copyable, Movable):
    var v: String

    def __init__(out self, *, copy: Self):
        print("copy loud", copy.v)
        self.v = copy.v

    def __deinit__(deinit self):
        print("drop loud", self.v)


@fieldwise_init
struct Box(Movable):
    var a: Loud
    var b: Loud


struct Named(Copyable, Movable):
    var v: String

    @implicit
    def __init__(out self, l: Loud):
        self.v = l.v


def make(s: String) -> String:
    return s + "!"


def box() -> Box:
    return Box(Loud("a"), Loud("b"))


def view(v: View[_]):
    print("view", v.at[], v.tag)


def owned(var v: View[_]):
    print("owned", v.at[], v.tag)


def loud(l: Loud):
    print("loud", l.v)


def named(n: Named):
    print("named", n.v)


def named_source(s: String):
    view(s)
    owned(s)


def temporary_source():
    view(make("x"))
    owned(make("y"))


def fields():
    loud(box().a)
    named(box().b)


def main():
    named_source("n")
    temporary_source()
    fields()
