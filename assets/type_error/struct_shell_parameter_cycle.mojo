# Two struct shells whose parameter defaults read each other: registering
# `A`'s shell demands `B`'s, whose default reaches `A` while its
# registration is under way.
# expect: attempt to resolve a recursive reference to declaration 'A'

struct A[T: AnyType, U: AnyType = B[T]]:
    pass


struct B[T: AnyType, U: AnyType = A[T]]:
    pass


def main():
    print(1)
