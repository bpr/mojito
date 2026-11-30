# Two structs whose `comptime` members read each other: registering `A`'s
# members demands `B`'s, whose member reaches `A` while its registration is
# under way. The pin names the member, `A.x`; Mojito registers a struct's
# members together, so it names the struct.
# expect: attempt to resolve a recursive reference to declaration 'A'

struct A:
    comptime x = B.y


struct B:
    comptime y = A.x


def main():
    print(A.x)
