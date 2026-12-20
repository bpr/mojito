# Resolved method calls a splice of an always-inline generic function
# leaves: a `__next__` whose reference result is read and copied, a
# `ref self` method lent an immutable receiver, and methods taking
# compile-time arguments, each called as its member after the splice.


@fieldwise_init
struct Ones(Iterator):
    comptime Element = Int
    var v: Int

    def __next__(mut self) -> ref[self.v] Int:
        return self.v


trait Viewed:
    def view(ref self) -> Int:
        ...


@fieldwise_init
struct Cell(Viewed):
    var v: Int

    def view(ref self) -> Int:
        return self.v


@fieldwise_init
struct P(Writable):
    var x: Int

    def write_to(self, mut writer: Some[Writer]):
        writer.write("P(", self.x, ")")


@always_inline
def take[I: Iterator](mut it: I) raises StopIteration -> I.Element:
    return it.__next__()


@always_inline
def look[T: Viewed](ref x: T) -> Int:
    return x.view()


@always_inline
def items_of[C: Iterable](ref items: C) -> C.IteratorType[origin_of(items)]:
    return items.__iter__()


@always_inline
def show[T: Writable](x: T) -> String:
    var s = String()
    x.write_to(s)
    return s


def main() raises:
    var o = Ones(7)
    var c = Cell(5)
    print(take(o) + look(c))
    var xs: List[Int] = [1, 2, 3]
    var it = items_of(xs)
    print(take(it), take(it))
    var names: List[String] = ["x", "y"]
    var ni = iter(names)
    print(take(ni), next(ni))
    var d: Dict[String, Int] = {"a": 1}
    var dk = iter(d)
    print(next(dk))
    print(show(P(3)), show(42))
