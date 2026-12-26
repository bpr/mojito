# expect: lacking evidence to prove correctness
# A view converted from a String temporary borrows the temporary's bytes, not
# the receiver's, so it cannot be returned.
struct Box(Movable):
    var s: String

    def __init__(out self, var s: String):
        self.s = s^

    def view(ref self) -> StringSpan[ImmOrigin(origin_of(self)._get_owned_interior["bytes"])]:
        return String("temp")

def main():
    var b = Box(String("x"))
    print(b.view())
