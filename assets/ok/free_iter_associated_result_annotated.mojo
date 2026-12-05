# A free call's associated result over a `ref` parameter's origin binds that
# origin at the call, and the member's own `mut=` binder follows it: the pin
# types `iter(xs)` as `List[Int].IteratorType[origin_of(xs)]`, so a binding
# annotated with that type accepts it. A user function generic over the
# iterable, and one naming a field of its `ref`, `mut`, or read parameter,
# bind the same way: the field's origin decides the member's `mut=` as its
# parameter's convention does, and a read parameter's field, immutable
# already, binds as itself rather than as its `ImmOrigin` cast. The
# iterator's infer-only `mut` reads as a member, as the pin names it.
def it_of[C: Iterable](ref items: C) -> C.IteratorType[origin_of(items)]:
    return items.__iter__()


@fieldwise_init
struct Wrap[C: Iterable & Copyable & Deinitable](Copyable):
    var items: Self.C


def inner[
    C: Iterable & Copyable & Deinitable
](ref w: Wrap[C]) -> C.IteratorType[origin_of(w.items)]:
    return w.items.__iter__()


def inner_mut[
    C: Iterable & Copyable & Deinitable
](mut w: Wrap[C]) -> C.IteratorType[origin_of(w.items)]:
    return w.items.__iter__()


def inner_read[
    C: Iterable & Copyable & Deinitable
](w: Wrap[C]) -> C.IteratorType[origin_of(w.items)]:
    return w.items.__iter__()


def main():
    var xs: List[Int] = [1, 2]
    var it: List[Int].IteratorType[origin_of(xs)] = iter(xs)
    print(it.mut)
    for x in it:
        print(x)
    var jt: List[Int].IteratorType[origin_of(xs)] = it_of(xs)
    for x in jt:
        print(x)
    var w = Wrap[List[Int]]([3, 4])
    var kt: List[Int].IteratorType[origin_of(w.items)] = inner(w)
    for x in kt:
        print(x)
    var mt: List[Int].IteratorType[origin_of(w.items)] = inner_mut(w)
    for x in mt:
        print(x)
    for x in inner_read(w):
        print(x)
    print(inner_read(w).mut)
