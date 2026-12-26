# A generic `def` whose loan-carrying type argument reaches only its result
# (`unsafe_alloc[Span[Int, origin_of(xs["element"])]](n)`, a user `make[T](n)
# -> Pointer[T, MutUntrackedOrigin]`) is cloned: each origin slot of the
# argument becomes an explicit origin binder of the clone, which the call
# supplies from its own application. An explicit origin argument binds the
# origin slots of the callee's result type too (`slots[o](n)`).
# The list is a read parameter, so its origin is immutable and a pointer and
# the span written through it do not alias.
from std.memory.alloc import unsafe_alloc


def make[T: AnyType](n: Int) -> Pointer[T, MutUntrackedOrigin]:
    return unsafe_alloc[T](n)


def slots[o: ImmOrigin](n: Int) -> Pointer[Span[Int, o], MutUntrackedOrigin]:
    return unsafe_alloc[Span[Int, o]](n)


def run(xs: List[Int]):
    var p = unsafe_alloc[Span[Int, origin_of(xs)._get_owned_interior["element"]]](2)
    p.unsafe_offset(0).unsafe_write(Span(xs))
    p.unsafe_offset(1).unsafe_write(Span(xs))
    print(len(p[]), p.unsafe_offset(1)[][2])
    p.unsafe_free()

    var q = make[Span[Int, origin_of(xs)._get_owned_interior["element"]]](1)
    q.unsafe_write(Span(xs))
    print(q[][1])
    q.unsafe_free()

    var r = slots[origin_of(xs)._get_owned_interior["element"]](1)
    r.unsafe_write(Span(xs))
    print(r[][0])
    r.unsafe_free()
    print(xs[2])


def main():
    run([4, 5, 6])
