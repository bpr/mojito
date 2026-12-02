# expect: immutable reference returned by '__getitem__'
# A read receiver lends `origin_of(self)` immutably, so a write through
# `Pointer(to=self)` in its body is rejected.
struct Cell(Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def overwrite(self):
        Pointer(to=self)[].x = 1


def main():
    var c = Cell(7)
    c.overwrite()
    print(c.x)
