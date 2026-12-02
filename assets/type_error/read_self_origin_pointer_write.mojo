# A read `self` fixes `origin_of(self)` immutable, so a pointer a read-self
# method returns over it is read-only even on a mutable receiver.
# expect: expression must be mutable in assignment ('immutable reference returned by '__getitem__'')
struct Plain:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def iptr(self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()


def main():
    var h = Plain(1)
    var q = h.iptr()
    q[] = 9
    print(h.x)
