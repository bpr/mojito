# Expression statements whose value nothing takes. A bare name, or a field of
# one, is a place nothing reads, so it is no use of the variable. A literal, an
# operator, a comparison chain, and a display evaluate, and a temporary dies
# before the next statement.


struct Noisy(Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __deinit__(deinit self):
        print("del", self.x)


@fieldwise_init
struct Cell(Copyable):
    var text: String


def places(a: Bool, s: String, mut m: Int):
    a
    s
    m
    var dead = Noisy(1)
    print("made 1")
    dead
    dead.x
    print("named 1")
    var text = String("moved")
    var taken = text^
    text
    print(taken)


def values(n: Int):
    3
    True
    "abc"
    None
    [1, 2]
    (n, n + 1)
    -n
    n < 4 < 5
    var items = [n]
    items[0]
    ref first = items[0]
    first
    Noisy(2)
    print("discarded 2")
    Noisy(3).x
    print("discarded 3", len(items))
    var cells = [Cell("a"), Cell("b")]
    cells[n - 6].text
    Cell("c").text
    print("discarded 4", len(cells))


def main():
    var m = 7
    places(True, "x", m)
    values(m)
    # A chain and a literal's field are values no slot holds.
    var chained = 0 < m < 8 < 9
    var raw = Bool(False._mlir_value)
    print(chained, raw)
