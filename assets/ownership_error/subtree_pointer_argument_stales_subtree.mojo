# expect: invalidated interior reference
# Passing a mutable subtree pointer writes its subtree, so the pointer itself
# is stale after the call that took it.
@fieldwise_init
struct Buf(Copyable):
    var value: Int

    def view(ref self) -> Pointer[Int, origin_of(self)._subtree]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree
        ]()


def peek(p: Pointer[Int, _]) -> Int:
    return p[]


def main():
    var a = Buf(3)
    var p = a.view()
    print(peek(p))
    print(p[])
