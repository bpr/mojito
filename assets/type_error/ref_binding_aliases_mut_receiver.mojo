# expect: aliasing values passed mutably to 'self' argument and passed mutably to 'n' argument in 'grow' call
# A `ref` binding over a receiver's field is that field, which the `mut`
# receiver of the same call already reaches.
@fieldwise_init
struct Shelf(Movable):
    var count: Int

    def grow(mut self, mut n: Int):
        self.count += n


def main():
    var shelf = Shelf(1)
    ref count = shelf.count
    shelf.grow(count)
