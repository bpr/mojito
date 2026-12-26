# expect: invalidated interior reference
# A generic struct's parameter-typed field holding a mutable subtree pointer
# (`origin_of(self)._subtree`) names that subtree through its type argument,
# so `h.get()` writes it, and `first(h)` then passes a stale holder.
struct Holder[T: Copyable & Deinitable](Copyable):
    var item: Self.T

    def __init__(out self, item: Self.T):
        self.item = item.copy()

    def get(self) -> Self.T:
        return self.item.copy()


def first[T: Copyable & Deinitable](h: Holder[T]) -> T:
    return h.get()


@fieldwise_init
struct Buf(Copyable):
    var value: Int

    def view(ref self) -> Pointer[Int, origin_of(self)._subtree]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree
        ]()


def main():
    var a = Buf(3)
    var h = Holder(a.view())
    print(h.get()[])
    print(first(h)[])
    var r = first(h)
    print(r[], h.item[])
