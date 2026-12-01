# Each `comptime` member registers alone when a use first needs it, as
# upstream emits it: `A.x` reads `B.y`, which reads `A.w` while `A.x` is
# under way, and a member constructing `Self(n)` through the fieldwise
# initializer registers the struct's fields first.


struct A:
    comptime x = B.y + 1
    comptime w = 5


struct B:
    comptime y = A.w * 2


@fieldwise_init
struct Flag(ImplicitlyCopyable, RegisterPassable):
    var _value: UInt8
    comptime ONE = Self(1)
    comptime TWO = Self(Self.ONE._value + 1)


def main():
    print(A.x)
    print(B.y)
    print(Flag.ONE._value, Flag.TWO._value)
