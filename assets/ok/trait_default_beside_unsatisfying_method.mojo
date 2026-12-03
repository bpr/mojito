# Only a member that satisfies a trait default suppresses it, as at the
# pin: one of the default's parameter shape that returns, raises, or takes
# its receiver otherwise stays beside the default's wrapper, which a call
# through the bound reaches. One renaming a parameter still satisfies it.
trait Scored:
    def score(self) -> Int:
        return 1

    def risky(self) -> Int:
        return 2

    def bump(self) -> Int:
        return 3

    def shift(self, by: Int) -> Int:
        return by + 100


struct Plain(Movable, Scored):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def score(self) -> String:
        return "own"

    def risky(self) raises -> Int:
        return 20

    def bump(mut self) -> Int:
        self.x += 1
        return self.x

    def shift(self, amount: Int) -> Int:
        return amount + self.x


struct Holder[T: Copyable & Deinitable](Movable, Scored):
    var v: Self.T

    def __init__(out self, v: Self.T):
        self.v = v.copy()

    def score(self) -> Bool:
        return True


def total[S: Scored](s: S) -> Int:
    return s.score() + s.risky() + s.bump() + s.shift(4)


def main() raises:
    var p = Plain(10)
    print(total(p))
    print(p.risky())
    print(p.shift(5))
    print(total(Holder[Int](0)))
