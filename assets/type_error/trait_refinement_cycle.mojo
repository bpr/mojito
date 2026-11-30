# Two traits refining each other: registering `A` demands `B`, whose
# refinement reaches `A` while its registration is under way.
# expect: attempt to resolve a recursive reference to declaration 'A'
trait A(B):
    pass


trait B(A):
    pass


def main():
    print(1)
