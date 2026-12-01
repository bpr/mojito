# A trait's signature reads its conformer's member `A.K`, which `A` takes
# as the trait's default: finding the default registers the trait, which
# is under way, so the read is a recursive reference, as at the pin (which
# names `A.K`, the member it re-enters).
# expect: attempt to resolve a recursive reference to declaration 'HasK'

trait HasK:
    comptime K: Int = 3

    def get(self, tag: Tag[A.K]) -> Int:
        ...


struct Tag[k: Int]:
    def __init__(out self):
        pass


struct A(HasK):
    def __init__(out self):
        pass

    def get(self, tag: Tag[A.K]) -> Int:
        return A.K


def main():
    print(A().get(Tag[3]()))
