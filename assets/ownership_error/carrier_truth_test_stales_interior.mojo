# expect: invalidated interior reference
# A truth test calls `__bool__` on the carrier, which mutates the origin its
# type names as any call does.
@fieldwise_init
struct P[m: Bool, //, o: Origin[mut=m]](Boolable):
    var src: Pointer[List[Int], Self.o]

    def __bool__(self) -> Bool:
        return len(self.src[]) > 0


def main():
    var xs: List[Int] = [1, 2]
    var a = P(Pointer(to=xs))
    ref r = xs[1]
    if a:
        print("some")
    print(r)
