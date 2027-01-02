# expect: expression must be mutable in assignment
# An accessor pair's getter returns a value here. `s[0].t[0]` is the element of a
# tuple in that value, which nothing stores back, so it is no target.
struct Q(ImplicitlyCopyable, Movable):
    var t: Tuple[Int, Int]

    def __init__(out self):
        self.t = (1, 2)


struct S(Movable):
    var q: Q

    def __init__(out self):
        self.q = Q()

    def __getitem__(self, i: Int) -> Q:
        return self.q

    def __setitem__(mut self, i: Int, q: Q):
        self.q = q


def main():
    var s = S()
    var a = 0
    s[0].t[0], a = (3, 4)
    print(a)
