# expect: does not match the signature required by trait
# A witness returning a reference of its second origin binder does not answer
# a requirement returning one of its first, on a struct of its own parameters.
trait Pick:
    def pick[
        o: ImmOrigin, e: ImmOrigin
    ](self, ref[o] x: Int, ref[e] y: Int) -> ref[o] Int:
        ...


@fieldwise_init
struct Held[T: AnyType](Pick):
    var n: Int

    def pick[
        o: ImmOrigin, e: ImmOrigin
    ](self, ref[o] x: Int, ref[e] y: Int) -> ref[e] Int:
        return y


def main():
    print(Held[Int](1).n)
