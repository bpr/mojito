# An unguarded case whose bindings are all `var` takes an owned rvalue tuple
# subject apart once it has matched, as on the pin: each bound element is
# taken out of the subject rather than copied, so a type that is not
# `Copyable` binds, an unbound element is destroyed before the body, and a
# binding under an element copies out of it. A guarded case copies, so a
# failed guard leaves the subject to the next case.
struct Pin:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


struct Token(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("del", self.v)


struct Loud(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        print("copy", copy.v)
        self.v = copy.v

    def __deinit__(deinit self):
        print("del loud", self.v)


@fieldwise_init
struct W(ImplicitlyCopyable):
    var k: Int
    var t: Loud


def pins() -> Tuple[Pin, Pin]:
    return (Pin(1), Pin(2))


def tokens() -> Tuple[Token, Token]:
    return (Token(3), Token(4))


def tagged(n: Int) -> Tuple[Token, Int]:
    return (Token(n), n)


def louds() -> Tuple[Loud, Loud]:
    return (Loud(5), Loud(6))


def nested() -> Tuple[Tuple[Loud, Loud], Loud]:
    return ((Loud(7), Loud(8)), Loud(9))


def wrapped() -> Tuple[W, Token]:
    return (W(3, Loud(10)), Token(11))


def main():
    match pins():
        case (var x, var y):
            print("pins", x.v, y.v)
    print("discard")
    match tokens():
        case (var x, _):
            print("body", x.v)
    print("clusters")
    match tagged(12):
        case (var x, 2):
            print("two", x.v)
        case (var x, 12):
            print("twelve", x.v)
        case _:
            print("other")
    print("or without bindings")
    match tagged(13):
        case (var x, 1 | 13):
            print("body", x.v)
        case _:
            print("other")
    print("no copies")
    match louds():
        case (var x, var y):
            print("body", x.v, y.v)
    print("guarded")
    match louds():
        case (var x, var y) if x.v == 5:
            print("body", x.v, y.v)
        case _:
            print("other")
    print("nested")
    match nested():
        case ((var a, var b), var c):
            print("body", a.v, b.v, c.v)
    print("field")
    match wrapped():
        case (W(k=3, t=var a), var c):
            print("body", a.v, c.v)
        case _:
            print("other")
    print("if case")
    if case (var x, var y) = tokens():
        print("body", x.v, y.v)
    print("while case")
    var n = 14
    while case (var x, 14) = tagged(n):
        print("loop", x.v)
        n += 1
    print("transfer")
    var t = (Token(15), Token(16))
    match t^:
        case (var x, var y):
            print("body", x.v, y.v)
    print("end")
