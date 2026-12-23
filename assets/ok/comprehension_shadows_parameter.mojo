# A comprehension clause's target that shadows a parameter, a local, or an
# earlier clause's is a binding of its own, seen by the later clauses and the
# element and not by the clause's own iterable.


struct Box:
    var items: List[Int]

    def __init__(out self):
        self.items = []

    def fill(mut self, r: Int, l: List[Int]):
        self.items = [r * 2 for r in l if r > 1]
        self.items[1] = [r + 1 for r in l][0]
        self.items[0] += [r + 5 for r in l][0]
        self.items.append(r)


def element(r: Int, l: List[Int]) -> Int:
    var x = [r + 1 for r in l]
    return x[0] + r


def destructured(a: Int, l: List[Tuple[Int, Int]]):
    var r = [a + b for a, b in l]
    print(r[0], a)


def later_clause(a: Int, b: Int, l: List[Tuple[Int, Int]]) -> Int:
    var r = [a * b + c for a, b in l for c in range(b) if c != a]
    return len(r) * 100 + r[0] + a + b


def nested_target(a: Int, c: Int, l: List[Tuple[Int, Tuple[Int, Int]]]) -> Int:
    var r = [a + b + c for a, (b, c) in l]
    return r[0] * 100 + a + c


def own_iterable(l: List[Int]) -> Int:
    var x = [l + 1 for l in l]
    return x[1] + len(l)


def earlier_clause(r: Int, rows: List[List[Int]]) -> Int:
    var x = [r for r in rows for r in r]
    return len(x) * 100 + x[2] + r


def inner(r: Int, l: List[Int]) -> Int:
    var x = [len([r + k for r in l]) + r for k in l]
    return x[0]


def conditions(r: Int, l: List[Int]) -> Int:
    var total = 0
    for v in [r + 1 for r in l]:
        total += v
    if [r for r in l][0] == 1:
        total += r
    return total + [r * 10 for r in l][1]


def dictionary(k: Int, l: List[Int]) raises -> Int:
    var d = {k: k * k for k in l if k > 1}
    return d[2] + k


def owned(var s: String, l: List[String]) -> String:
    var x = [s + "?" for s in l]
    s += x[1]
    return s


def mutable(mut r: Int, l: List[Int]):
    var x = [r + 1 for r in l]
    r += x[0]


def local(l: List[Int]) -> Int:
    var v = 7
    var x = [v + 1 for v in l]
    var y = [v + 2 for v in x]
    return v * 100 + y[0]


def captured(r: Int, l: List[Int]) -> Int:
    var x = [(lambda {imm} -> Int: r + 1)() for r in l]
    return x[1] * 10 + r


def main() raises:
    print(element(10, [1, 2]))
    var pairs: List[Tuple[Int, Int]] = [(5, 2)]
    destructured(1, pairs)
    print(later_clause(1, 3, pairs))
    print(nested_target(4, 5, [(1, (2, 3))]))
    var b = Box()
    b.fill(9, [1, 2, 3])
    print(b.items[0], b.items[1], b.items[2])
    print(own_iterable([1, 2, 3]))
    print(earlier_clause(5, [[1, 2], [3]]))
    print(inner(50, [1, 2]))
    print(conditions(1000, [1, 2]))
    print(dictionary(30, [1, 2]))
    print(owned("o", ["a", "b"]))
    var m = 3
    mutable(m, [4])
    print(m)
    print(local([1]))
    print(captured(5, [1, 2]))
