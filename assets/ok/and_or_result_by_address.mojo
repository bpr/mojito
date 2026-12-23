# A memory-only `and`/`or` or conditional expression is the result slot its
# arms move into, as upstream's `emitAndOr` moves the chosen operand into its
# destination: a receiver, a `read` argument, an operator operand, and a
# truthiness test take that slot's address, a `var` parameter takes the
# value out of it, and a reference into it keeps it alive. A `^` left operand
# moves only in the arm that yields it. A register-passable result is given
# storage where a generic callee takes it by address.
struct Tracked(Boolable, Copyable, Writable):
    var v: Int
    var name: String

    def __init__(out self, v: Int, name: String):
        self.v = v
        self.name = name

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        self.name = copy.name + "'"
        print("copy", self.name)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        self.name = move.name^
        print("move", self.name)

    def __deinit__(deinit self):
        print("del", self.name)

    def __bool__(self) -> Bool:
        return self.v != 0

    def __add__(self, other: Self) -> Int:
        return self.v + other.v

    def __getitem__(self, i: Int) -> Int:
        return self.v + i

    def __contains__(self, i: Int) -> Bool:
        return self.v == i

    def read(self) -> Int:
        return self.v

    def eat(var self) -> Int:
        return self.v

    def end(deinit self) -> Int:
        return self.v

    def lend(ref self) -> ref[self.name] String:
        return self.name

    def write_to(self, mut writer: Some[Writer]):
        writer.write(self.name)


def make(v: Int, name: String) -> Tracked:
    return Tracked(v, name)


def value(x: Tracked) -> Int:
    return x.v


def named(*, x: Tracked) -> Int:
    return x.v


def taken(var x: Tracked) -> Int:
    return x.v


def truth[T: Boolable](x: T) -> Bool:
    return Bool(x)


def shown[T: Writable](x: T) -> String:
    return String(x)


def byte_length(a: String, b: String) -> Int:
    return (a or b).byte_length()


def both(a: String, b: String) -> Int:
    if a and b:
        return 1
    return 0


def receivers():
    print((make(0, "a") or make(1, "b")).read())
    print((make(1, "c") and make(2, "d")).read())
    print((make(0, "e") or make(0, "f") or make(3, "g")).read())
    print((make(0, "h") or make(4, "i")).eat())
    print((make(0, "j") or make(5, "k"))^.eat())
    print((make(0, "l") or make(6, "m")).end())
    print((make(0, "n") or make(7, "op")).lend().byte_length())


def arguments():
    print(value(make(0, "a") or make(1, "b")))
    print(named(x=make(1, "c") and make(2, "d")))
    print(taken(make(3, "e") or make(0, "f")))
    print(truth(make(0, "g") and make(4, "h")))
    print((make(0, "i") or make(5, "j")) + (make(6, "k") or make(0, "l")))
    print((make(0, "m") or make(7, "n"))[3])
    print(8 in (make(0, "o") or make(8, "p")))


def tests(c: Bool) -> Int:
    var n = 0
    if make(0, "a") or make(1, "b"):
        n += 1
    if not (make(1, "c") and make(0, "d")):
        n += 2
    if make(0, "e") if c else make(2, "f"):
        n += 4
    make(0, "g") or make(1, "h")
    return n


def transferred() -> Int:
    var a = make(0, "a")
    var b = make(1, "b")
    var x = a^ or b^
    var c = make(2, "c")
    var y = c^ or make(3, "d")
    return x.v + y.v


def borrowed(c: Bool) -> Int:
    var some = Optional(String("xyz"))
    var none = Optional[String]()
    return (none or some).value().byte_length() + (
        some if c else none
    ).value().byte_length()


def views(a: String, l: List[Int]) -> Int:
    var n = 1 if StringSlice(a) or StringSlice(a) else 0
    return (StringSlice(a) or StringSlice(a)).byte_length() + n + len(
        Span(l) or Span(l)
    )


def registers(n: Int) -> String:
    return shown(n or 2) + shown(3 if n == 0 else 4)


def main():
    print(byte_length("a", "b"), byte_length("", "bcd"))
    print(both("a", ""), both("a", "b"))
    receivers()
    arguments()
    print(tests(True), tests(False))
    print(transferred())
    print(borrowed(True))
    print(views("abc", [1, 2]))
    print(registers(0), registers(7))
