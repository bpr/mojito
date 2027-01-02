# A field of an element is held through the reference `l[0]` returns, which the
# value of the assignment ends.
struct P(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


def grown(mut l: List[P]) -> Int:
    l.append(P(3))
    return 7


def main():
    var l: List[P] = [P(1), P(2)]
    l[0].x = grown(l)
    print(l[0].x)
