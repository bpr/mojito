# Two structs whose `comptime` members read each other: registering `A.x`
# demands `B.y`, which reaches `A.x` while its registration is under way.
# Each member registers alone, so the error names the member, as the pin's
# does.
# expect: attempt to resolve a recursive reference to declaration 'A.x'

struct A:
    comptime x = B.y


struct B:
    comptime y = A.x


def main():
    print(A.x)
