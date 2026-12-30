# A bound's member with parameters (`T.get`) is the conformer's generator, over
# the struct's own parameters: read unapplied, bound to a value or a type, and
# bound to another of its values.
def twice(n: Int) -> Int:
    return n * 2


trait Get:
    comptime get[i: Int]: Int


struct Buf[n: Int]:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


@fieldwise_init
struct S[a: Int](Get):
    comptime get[i: Int]: Int = Self.a * i + twice(i)


@fieldwise_init
struct R(Get):
    comptime get[i: Int]: Int = i


def read[T: Get, k: Int](x: Buf[T.get[k]]):
    comptime g = T.get
    comptime h = g[k + 1]
    print(x.v, T.get[3], g[4], h, T.get[T.get[k]])
    comptime for j in range(T.get[2]):
        print(j, end=" ")
    print()
    comptime if T.get[1] == 1:
        print("one")


def outer[T: Get]():
    read[T, 5](Buf[T.get[5]](9))


trait Measured:
    comptime size[U: AnyType, i: Int = 2]: Int


struct Sizes[a: Int](Measured):
    comptime size[U: AnyType, i: Int]: Int = Self.a + i


def by_type[T: Measured, k: Int]():
    print(T.size[Int, k], T.size[Int])


def main():
    outer[S[1]]()
    outer[R]()
    by_type[Sizes[1], 5]()
