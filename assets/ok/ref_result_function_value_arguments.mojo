# A function value's call puts its operands' origins in the implicit ones its
# type names: a `mut` argument's, a union of two, a receiver's field.
def pick(mut a: List[Int], c: List[Int]) -> ref[a] List[Int]:
    return a
def both(mut a: List[Int], mut c: List[Int]) -> ref[a, c] List[Int]:
    if len(a) > 1:
        return a
    return c
@fieldwise_init
struct H(Copyable):
    var n: List[Int]
    def field(self, k: Int) -> ref[self.n] List[Int]:
        return self.n
def main():
    var x: List[Int] = [1, 2]
    var y: List[Int] = [3]
    var g = pick
    g(x, y).append(4)
    var h = both
    h(x, y).append(4)
    h(y, x).append(9)
    print(len(x), len(y))
    var s = H([1, 2, 3])
    var m = H.field
    ref r = m(s, 1)
    print(len(r), len(s.field(2)))
