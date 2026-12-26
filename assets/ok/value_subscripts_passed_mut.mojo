# A subscript whose getter returns a value is a temporary, written back
# through the setter once the call returns, so two of one object, or one
# beside the object itself, alias nothing.
def swap_add(mut a: Int, mut b: Int):
    a += b
    b += a


def add_left(mut a: Int, cells: Cells):
    a += cells.left


@fieldwise_init
struct Cells(Movable):
    var left: Int
    var right: Int

    def __getitem__(self, i: Int) -> Int:
        return self.left if i == 0 else self.right

    def __setitem__(mut self, i: Int, value: Int):
        if i == 0:
            self.left = value
        else:
            self.right = value


def main():
    var cells = Cells(1, 2)
    swap_add(cells[0], cells[1])
    print(cells.left, cells.right)
    swap_add(cells[0], cells[0])
    print(cells.left, cells.right)
    add_left(cells[0], cells)
    print(cells.left, cells.right)
