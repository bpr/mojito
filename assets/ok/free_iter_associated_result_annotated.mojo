# A free call's associated result over a `ref` parameter's origin binds that
# origin at the call, and the member's own `mut=` binder follows it: the pin
# types `iter(xs)` as `List[Int].IteratorType[origin_of(xs)]`, so a binding
# annotated with that type accepts it. A user function generic over the
# iterable, and one naming a field of its parameter, bind the same way.
def it_of[C: Iterable](ref items: C) -> C.IteratorType[origin_of(items)]:
    return items.__iter__()


@fieldwise_init
struct Wrap[C: Iterable & Copyable & Deinitable](Copyable):
    var items: Self.C


def inner[
    C: Iterable & Copyable & Deinitable
](ref w: Wrap[C]) -> C.IteratorType[origin_of(w.items)]:
    return w.items.__iter__()


def main():
    var xs: List[Int] = [1, 2]
    var it: List[Int].IteratorType[origin_of(xs)] = iter(xs)
    for x in it:
        print(x)
    var jt: List[Int].IteratorType[origin_of(xs)] = it_of(xs)
    for x in jt:
        print(x)
    var w = Wrap[List[Int]]([3, 4])
    var kt: List[Int].IteratorType[origin_of(w.items)] = inner(w)
    for x in kt:
        print(x)
