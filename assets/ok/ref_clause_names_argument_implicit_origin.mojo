# A `ref` clause may name an argument that is no `ref` itself, a `read`, `mut`,
# or receiver one: it names that argument's implicit origin, and the reference
# is as mutable as the argument. Only the call binds that origin, so an operand
# of an untracked one converts to it. A body returns such a reference at the
# origin its clause names.
def total(a: List[Int], ref [a] b: Int) -> Int:
    return b + a[0]


def store(mut a: List[Int], ref [a] b: Int):
    b = len(a)


def either(a: String, mut c: List[Int], ref [a, c] b: Int) -> Int:
    return b + a.byte_length() + len(c)


def pick(mut a: List[Int], ref [a] b: Int) -> ref [a] Int:
    return b


def inner(ref a: Holder, ref [a.items] b: List[Int]) -> ref [a] List[Int]:
    return b


def same[T: Copyable](a: List[T], ref [a] b: T) -> T:
    return b.copy()


trait Reads:
    def read(self, ref [self] b: Int) -> Int:
        ...


struct Holder(Reads):
    var items: List[Int]
    var count: Int

    def __init__(out self):
        self.items = [4, 5]
        self.count = 0

    def read(self, ref [self] b: Int) -> Int:
        return b + self.items[0]

    def write(mut self, ref [self.count] b: Int):
        b = 7
        self.count += 1


def through[T: Reads](value: T, x: Int) -> Int:
    var y = x
    var p = Pointer(to=y).unsafe_origin_cast[MutUntrackedOrigin]()
    var read = value.read(p[])
    return read + y - x


def main():
    var xs: List[Int] = [1, 2, 3]
    var y = 5
    var p = Pointer(to=y).unsafe_origin_cast[MutUntrackedOrigin]()
    print(total(xs, p[]), y)
    store(xs, p[])
    print(y)
    print(either("ab", xs, p[]), y)
    pick(xs, p[]) = 11
    print(y)
    print(same(xs, p[]), y)
    var h = Holder()
    print(h.read(p[]), y)
    h.write(p[])
    print(y, h.count)
    print(through(h, 9))
    inner(h, h.items).append(6)
    print(len(h.items))
    var value = total
    print(value(xs, p[]), y)

    def nested(a: String, ref [a] b: Int) -> Int:
        return a.byte_length() + b

    print(nested("abc", p[]), y)
