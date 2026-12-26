# A method called at explicit compile-time parameters is a method call like
# any other. A view or reference it returns keeps its receiver alive, and a
# static method called through a value does not read the value, which is
# destroyed at its own last use.
struct Box(Movable):
    var items: List[String]
    var name: String
    var other: String

    def __init__(out self, name: String):
        self.items = [String("a"), String("b")]
        self.name = name + ", a name long enough for the heap"
        self.other = "other"

    def __deinit__(deinit self):
        print("destroyed", self.name)

    def view[n: Int](self) -> Span[String, origin_of(self.items)._get_owned_interior["element"]]:
        return Span(self.items)

    def named[n: Int](self) -> ref[self.name] String:
        return self.name

    @staticmethod
    def added[k: Int](x: Int) -> Int:
        print("added")
        return x + k

    @staticmethod
    def same(x: Int) -> Int:
        print("same")
        return x


def pick[k: Int](b: Box) -> Int:
    return len(b.view[k]()) + k


def viewed() -> Int:
    var b = Box("viewed")
    var v = b.view[1]()
    print("viewing")
    return len(v)


def referred():
    var b = Box("referred")
    ref r = b.named[1]()
    b.other = "changed"
    print(r, b.other)


def reached_through_a_value() -> Int:
    var b = Box("unread")
    return b.added[2](1) + b.same(3)


def eat(var b: Box):
    print("eaten")


def reached_after_a_move() -> Int:
    var b = Box("moved")
    eat(b^)
    return b.same(4)


def reached_through_a_temporary() -> Int:
    return Box("temporary").added[5](1)


def main():
    print(viewed())
    referred()
    print(reached_through_a_value())
    print(reached_after_a_move())
    print(reached_through_a_temporary())
    print(pick[3](Box("picked")))
