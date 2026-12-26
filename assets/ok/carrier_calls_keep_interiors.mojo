# A call mutates the origins its arguments' types name mutably, and ends only
# the interior references below them.
#
# The references here stay live: the origin is named immutably, the callee
# declares it does not reach it, the origin is the reference's own rather than
# one above it, or the call that ends the generation is the one reading it.


@fieldwise_init
struct P[m: Bool, //, o: Origin[mut=m]](Copyable):
    var src: Pointer[List[Int], Self.o]

    def get(self) -> Int:
        return self.src[][0]

    def beside(self, xs: List[Int]) -> Int:
        return self.src[][0] + len(xs)


@fieldwise_init
struct Buf(Copyable):
    var value: Int

    def view(ref self) -> Pointer[Int, origin_of(self)._subtree]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree
        ]()


@fieldwise_init
struct Holder[T: Copyable & Deinitable](Copyable):
    var item: Self.T

    def __getitem__(self, i: Int) -> Int:
        return i

    def __setitem__(mut self, i: Int, v: Int):
        print("set", i, v)

    def __iadd__(mut self, i: Int):
        print("add", i)


def named_immutably():
    var xs: List[Int] = [1, 2]
    var a = P(Pointer(to=xs).as_imm())
    ref r = xs[1]
    print(a.get(), a.beside(xs), r)


def declared_unreached():
    var xs: List[Int] = [1, 2]
    var p = Pointer(to=xs)
    ref r = xs[1]
    print(p[][0], len(p[]), p == p, r)


def at_the_origin():
    var xs: List[Int] = [1, 2]
    var s = Span(xs)
    ref r = xs[1]
    print(len(s), s.__len__(), r)


def iterated_temporary():
    var rows: List[List[Int]] = [[1, 2], [3]]
    ref r = rows[0][1]
    for row in Span(rows).__iter__():
        print(len(row), r)


# Each call takes a holder of a live subtree pointer by address, and ends the
# pointer's subtree once it has read it.
def ended_by_the_call_itself():
    var a = Buf(3)
    var read = Holder(a.view())
    print(read[1])
    var written = Holder(a.view())
    written[1] = 2
    var added = Holder(a.view())
    added += 1


def main():
    named_immutably()
    declared_unreached()
    at_the_origin()
    iterated_temporary()
    ended_by_the_call_itself()
