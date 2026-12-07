# expect: aliasing values passed immutably to 'self' argument and passed mutably to 'hits' argument in 'bump' call
# A receiver read beside one of its elements passed `mut` reaches that
# element through both arguments, as `f(items, items[0])` does through two
# fixed ones: the pin rejects the method call in the same words.
struct Shelf:
    var sizes: List[Int]

    def __init__(out self):
        self.sizes = List[Int]()
        self.sizes.append(0)

    def bump(self, mut hits: Int):
        hits += len(self.sizes)

    def kept(mut self):
        self.bump(self.sizes[0])


def main():
    var shelf = Shelf()
    shelf.kept()
    print(shelf.sizes[0])
