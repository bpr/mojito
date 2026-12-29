# A `ref[a, b]` result borrows whichever argument the call returns: a `mut` and
# a `ref` one, a field of the receiver and an argument, a static's. A write
# through it reaches that argument.
def last(mut a: List[Int], ref b: List[Int]) -> ref[a, b] List[Int]:
    if len(a) > len(b):
        return a
    return b

@fieldwise_init
struct H(Copyable):
    var n: List[Int]
    var m: List[Int]
    def pick(self, mut a: List[Int], ref b: List[Int]) -> ref[a, b] List[Int]:
        if len(a) > len(b):
            return a
        return b
    def field(self) -> ref[self.n] List[Int]:
        return self.n
    def mixed(self, ref b: List[Int]) -> ref[self.m, b] List[Int]:
        if len(b) > 1:
            return b
        return self.m
    @staticmethod
    def st(mut a: List[Int], ref b: List[Int]) -> ref[a, b] List[Int]:
        return b

def main():
    var x: List[Int] = [1, 2]
    var y: List[Int] = [3]
    print(len(last(x, y)))
    last(x, y).append(5)
    print(len(x), len(y))
    var h = H([1], [2, 3])
    print(len(h.pick(x, y)), len(h.field()), len(h.mixed(y)))
    h.pick(x, y).append(9)
    H.st(x, y).append(7)
    print(len(x), len(y))
