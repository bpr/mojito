# A call that passes both a positional and a keyword collector, to a free
# function and to a method with a `mut` receiver.
struct Tally:
    var base: Int

    def __init__(out self, base: Int):
        self.base = base

    def add(mut self, first: Int, *rest: Int, var **named: Int) -> Int:
        self.base += first + len(rest) + len(named)
        return self.base


def count(first: Int, *rest: Int, var **named: Int) -> Int:
    var total = first
    for value in rest:
        total += value
    return total * 10 + len(named)


def main():
    print(count(1, 2, 3, x=4, y=5))
    var tally = Tally(100)
    print(tally.add(1, 2, 3, z=4))
    print(tally.base)
