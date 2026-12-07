# A `._subtree` origin projection in a Pointer origin argument and an
# `unsafe_origin_cast` target: the first write through the pointer is legal,
# and the owner reads its updated storage afterwards.
@fieldwise_init
struct Buf:
    var value: Int

    def view(ref self) -> Pointer[Int, origin_of(self)._subtree]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree
        ]()

def main():
    var b = Buf(3)
    var p = b.view()
    p[] = 4
    print(b.value)
