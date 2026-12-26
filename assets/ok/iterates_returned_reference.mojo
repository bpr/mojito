# A loop or comprehension over a reference a call returns borrows the
# referent where it lies, keeping every place its origin names alive, and
# never copies it.


struct Shelf(Movable):
    var items: List[Int]
    var spare: List[Int]

    def __init__(out self):
        self.items = [1, 2]
        self.spare = [5]

    def __deinit__(deinit self):
        print("del shelf")

    def all(ref self) -> ref[self.items] List[Int]:
        return self.items

    def one(ref self, c: Bool) -> ref[self] List[Int]:
        if c:
            return self.items
        return self.spare


def pick[T: AnyType](ref a: T, ref b: T, c: Bool) -> ref[a, b] T:
    if c:
        return a
    return b


def main():
    var s = Shelf()
    for ref x in s.all():
        x += 1
    for x in s.one(True):
        print(x)
    var doubled = [x * 2 for x in s.one(False)]
    print(doubled[0])
    var other: List[Int] = [8, 9]
    for x in pick(s.items, other, False):
        print(x)
    print("end")
