# A type's member (`T.K`) names the trait that declares it, so `Buf[T.K]` is
# one type through two bounds when both read one declaration. Of every trait a
# bound composes or refines, the member is the last declaration by the trait's
# module and name, whatever the order of the bound.
struct Buf[n: Int]:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


trait A:
    comptime K: Int
    comptime at[i: Int]: Int


trait C:
    comptime K: Int
    comptime at[i: Int]: Int


trait P:
    comptime K: Int


# Declares no `K` of its own, so a read through it names `P`'s.
trait Inherits(P):
    pass


# Declares `K` again. `P` sorts after it, so a read still names `P`'s.
trait B(P):
    comptime K: Int


struct S(A, B, C, Inherits):
    comptime K: Int = 4
    comptime at[i: Int]: Int = i * 2


def through_c[T: C](x: Buf[T.K]):
    print("C", x.v)


def through_p[T: P](x: Buf[T.K]):
    print("P", x.v)


def sum_c[T: C](x: Buf[T.K + 1]):
    print("C + 1", x.v)


def applied_c[T: C](x: Buf[T.at[3]]):
    print("C.at", x.v)


def make_c[T: C]() -> Buf[T.K]:
    return Buf[T.K](T.K)


def composed[T: A & C](x: Buf[T.K]):
    through_c[T](x)


def reversed[T: C & A](x: Buf[T.K]):
    through_c[T](x)


def inherited[T: Inherits](x: Buf[T.K]):
    through_p[T](x)


def declared_again[T: B](x: Buf[T.K]):
    through_p[T](x)


def composed_sum[T: A & C](x: Buf[T.K + 1]):
    sum_c[T](x)


def composed_applied[T: A & C](x: Buf[T.at[3]]):
    applied_c[T](x)


# A `where` clause refines the bound in the body, so its `T.K` names `C`'s.
def refined[T: A]() where conforms_to(T, C):
    var x: Buf[T.K] = make_c[T]()
    print("refined", x.v)


def through_a[T: A](x: Buf[T.K]):
    print("A", x.v)


def main():
    composed[S](Buf[4](1))
    reversed[S](Buf[4](2))
    inherited[S](Buf[4](3))
    declared_again[S](Buf[4](4))
    composed_sum[S](Buf[5](5))
    composed_applied[S](Buf[6](6))
    refined[S]()
    # A struct has one member of the name, whichever trait reads it.
    through_a[S](Buf[4](7))
    through_c[S](Buf[4](8))
