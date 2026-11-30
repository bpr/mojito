# A module constant, a parameter default, and another struct's member read
# a `comptime` member and a static method of a struct declared below them,
# and a function reads its field layout: upstream emits the struct's members
# when a use first needs them, whatever the source order.

comptime WIDTH = Later.X * 2


def scaled[n: Int = Later.X + 1]() -> Int:
    return n * 10


struct Early:
    comptime Y = Later.X + Later.make().v


def total(l: Later) -> Int:
    return l.v + Later.X


@fieldwise_init
struct Later(ImplicitlyCopyable):
    comptime X = 4
    var v: Int

    @staticmethod
    def make() -> Self:
        return Self(3)


def main():
    print(WIDTH)
    print(scaled())
    print(Early.Y)
    print(total(Later(5)))
