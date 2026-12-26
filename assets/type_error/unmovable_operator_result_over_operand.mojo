# An operator is its dunder's call: its right operand reads the target the
# result is constructed in.
# expect: aliasing values passed immutably to 'o' argument and constructed as a result in '__add__' call
struct Count(Movable where False):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __add__(self, o: Self, out r: Self):
        r = Self(self.n + o.n)


def main():
    var b = Count(1)
    var c = Count(2)
    b = c + b
    print(b.n)
