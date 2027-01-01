# A comprehension's `for` clause takes any target a `for` statement does: a
# place each element is stored into, and a sequence target, here over array
# elements, whose length the compiler knows. A clause's temporary iterable
# keeps the collection it views alive through the loop.
struct Point:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


def main() raises:
    var q: List[Int] = [0]
    var seen = [q[0] for q[0] in [7, 8]]
    print(len(seen), seen[0], seen[1], q[0])
    var p = Point(0)
    var odd = [p.x * 10 for p.x in range(4) if p.x % 2 == 1]
    print(len(odd), odd[0], odd[1], p.x)
    var mixed = [q[0] * 10 + v for (q[0], v) in [(1, 2), (3, 4)]]
    print(mixed[0], mixed[1], q[0])
    var grid = [q[0] + y for q[0] in range(2) for y in range(q[0] + 1)]
    print(len(grid), grid[0], grid[1], grid[2])
    var sums = [a + b for [a, b] in [[1, 2], [3, 4]]]
    print(sums[0], sums[1])
    var d: Dict[Int, Int] = {1: 2, 3: 4}
    var keys = [k + 1 for k in d.keys()]
    print(len(keys), keys[0], keys[1])
    var s: List[String] = ["a", "b"]
    var copied = [x for x in iter(s)]
    print(len(copied), copied[1])
    var t: List[String] = ["c", "d"]
    var backward = [x for x in reversed(t)]
    print(len(backward), backward[0])
    var u: List[String] = ["e", "f"]
    var spanned = [x for x in Span(u)]
    print(len(spanned), spanned[1])
