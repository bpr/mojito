# A static method called on a struct's bare name returns the struct over its
# argument's origin, which another variable's is not.
# expect: cannot implicitly convert 'View[origin_of(y)]' value to 'View[origin_of(z)]'
struct View[o: Origin[mut=True]]:
    var r: Pointer[Int, Self.o]

    def __init__(out self, ref[Self.o] x: Int):
        self.r = Pointer(to=x)

    @staticmethod
    def make(ref[Self.o] x: Int) -> View[Self.o]:
        return View[Self.o](x)


def main():
    var z = 1
    var y = 2
    var u = View.make(z)
    u = View.make(y)
