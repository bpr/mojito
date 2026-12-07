# A construction's argument converts to the parameter type the supplied
# origin fixes when its origin is within that origin: a pointer to the
# receiver's field converts to `origin_of(self)`, as the pin's
# `OriginType::covers` walks field and element projections.
struct S[mut: Bool, //, o: Origin[mut=mut]]:
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p


struct Holder:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def make(ref self) -> Int:
        var s = S[origin_of(self)](Pointer(to=self.x))
        return s.p[]


def main():
    var h = Holder(1)
    print(h.make())
