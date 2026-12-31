# A store through a reference destroys the value it replaces. The type of that
# value is the reference's at the store, so a `where` clause, the condition of a
# `comptime if`, or a `comptime assert` ahead of the store proves its destructor,
# even one after the reference was made.
struct Loud(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        print("end", self.v)


def same[T: AnyType](ref a: T) -> ref[a] T:
    return a


def by_clause[
    T: Movable
](mut x: T, var v: T) where conforms_to(T, Deinitable):
    ref r = x
    r = v^


def by_arm[T: Copyable](mut x: T, v: T):
    comptime if conforms_to(T, Deinitable):
        same(x) = v.copy()


def by_assert[T: Movable](mut x: T, var v: T):
    comptime assert conforms_to(T, Deinitable)
    same(x) = v^


def by_assert_after_binding[T: Movable](mut x: T, var v: T):
    ref r = x
    comptime assert conforms_to(T, Deinitable)
    r = v^


def by_assert_after_pointer[T: Movable](mut x: T, var v: T):
    var p = Pointer(to=x)
    comptime assert conforms_to(T, Deinitable)
    p[] = v^


def main():
    var a = Loud(1)
    by_clause(a, Loud(2))
    var b = Loud(3)
    by_arm(a, b)
    by_assert(a, Loud(4))
    by_assert_after_binding(a, Loud(5))
    by_assert_after_pointer(a, Loud(6))
    print("last", a.v, b.v)
