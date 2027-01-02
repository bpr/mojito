# The index of a `__getitem_param__` is never built at run time: one with a destructor runs none,
# one over a lambda declares it, and one over an enclosing parameter is an expression of it,
# wherever the subscript stands.


@fieldwise_init
struct Key(ImplicitlyCopyable, Movable):
    var v: Int

    def __deinit__(deinit self):
        print("del Key")


@fieldwise_init
struct Keyed(Copyable):
    var v: Int

    def __getitem_param__[k: Key](self) -> Int:
        return self.v * 100 + k.v


@fieldwise_init
struct Applying(Copyable):
    var v: Int

    def __getitem_param__[f: def(Int) thin -> Int](self) -> Int:
        return f(self.v)


@fieldwise_init
struct Grid(Copyable):
    var v: Int

    def __getitem_param__[i: Int](self) -> Int:
        return self.v * 100 + i


@fieldwise_init
struct Cells(Copyable):
    var cells: Array[Int, 4]

    def __getitem_param__[i: Int](ref self) -> ref[self.cells] Int:
        return self.cells[i]


def apply[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


def bump(mut x: Int):
    x += 100


def owned_key[n: Int](g: Keyed) -> Int:
    return g[Key(n)]


def over_a_lambda[n: Int](g: Grid) -> Int:
    return g[apply[lambda (x: Int) -> Int: x * 2](n) + 1]


def in_closures[n: Int](g: Grid) -> Int:
    def inner() {imm} -> Int:
        return g[n + 1]

    return inner() + Grid(3)[n * 2]


def as_places[n: Int](mut c: Cells):
    c[n + 1] = 5
    c[n + 1] += 2
    bump(c[n - 1])
    ref held = c[n * 2]
    held += 1
    var x = 0
    bump(x)
    c[n + 2], x = 9, 3
    print(x, c[n - 1], c[n], c[n + 1], c[n + 2])
    comptime for k in range(n, 4):
        c[k] += k


def main():
    print(Keyed(1)[Key(3)], owned_key[4](Keyed(2)))
    print(Applying(3)[lambda (x: Int) -> Int: x + 1])
    print(over_a_lambda[4](Grid(2)))
    print(in_closures[4](Grid(2)))
    var c = Cells(Array[Int, 4](fill=1))
    as_places[1](c)
    print(c[0], c[1], c[2], c[3])
