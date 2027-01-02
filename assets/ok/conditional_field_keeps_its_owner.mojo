# A field of a conditional expression over two places is a field of the place
# it selects, which still owns its storage afterwards.
struct S(Movable):
    var cells: List[Int]

    def __init__(out self, v: Int):
        self.cells = [v, v + 1]


def read_field():
    var x = S(1)
    var y = S(5)
    var c = len(x.cells) > 1
    print(len((x if c else y).cells), x.cells[1])
    print((x if c else y).cells[0], x.cells[1])


def bind_field():
    var x = S(1)
    var y = S(5)
    var c = len(x.cells) > 1
    ref r = (x if c else y).cells
    print(r[0], x.cells[1])


def write_field():
    var x = S(1)
    var y = S(5)
    var c = len(x.cells) > 1
    (x if c else y).cells.append(4)
    (x if c else y).cells[0] = 9
    print(len(x.cells), x.cells[0], y.cells[1])


def main():
    read_field()
    bind_field()
    write_field()
