# expect: '_subtree' is a terminal origin projection
# Nothing projects below the conservative subtree form in Mojito: it
# already designates the base and every descendant. The pin accepts and
# runs the projection (docs/non-goals.md).
@fieldwise_init
struct Buf:
    var value: Int

    def view(
        ref self,
    ) -> Pointer[Int, origin_of(self)._subtree._get_owned_interior["x"]]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree._get_owned_interior["x"]
        ]()

def main():
    var b = Buf(3)
    print(b.view()[])
