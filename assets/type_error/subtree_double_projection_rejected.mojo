# expect: '_subtree' is a terminal origin projection
# Mojito rejects a second `._subtree` below the first, which the pin
# accepts and runs (docs/non-goals.md); `origin_of(self)._subtree` alone
# designates the same places.
@fieldwise_init
struct Buf:
    var value: Int

    def view(ref self) -> Pointer[Int, origin_of(self)._subtree._subtree]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree._subtree
        ]()

def main():
    var b = Buf(3)
    print(b.view()[])
