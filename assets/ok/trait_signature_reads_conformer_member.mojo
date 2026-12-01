# A trait's requirement reads a `comptime` member of its own conformer
# (`Tag[Kind.B]`): the member registers when the trait's signature first
# needs it, without the traits `Kind` conforms to, as upstream emits a
# member the struct declares on demand.


trait Show:
    def show(self, tag: Tag[Kind.B]) -> Int:
        ...


@fieldwise_init
struct Kind(Show, ImplicitlyCopyable):
    var v: Int
    comptime A = Kind(1)
    comptime B = Kind(2)

    def show(self, tag: Tag[Kind.B]) -> Int:
        return self.v


struct Tag[k: Kind]:
    def __init__(out self):
        pass


def main():
    print(Kind.B.show(Tag[Kind.B]()), Kind.A.v)
