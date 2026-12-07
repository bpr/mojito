# expect: use of invalidated interior reference 'origin_of(b).subtree'
# A `ref[origin_of(self)._subtree]` result is invalidated by any mutation at
# or below the receiver, a sibling field's store included, as at the pin.
@fieldwise_init
struct Buf:
    var value: String
    var other: Int

    def peek(ref self) -> ref[origin_of(self)._subtree] String:
        return self.value


def main():
    var b = Buf(String("x"), 1)
    ref r = b.peek()
    b.other = 2
    print(r)
