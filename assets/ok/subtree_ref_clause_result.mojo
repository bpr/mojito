# A `ref` result may name a subtree origin (`origin_of(self)._subtree`):
# a field of the receiver lies within it. The pin prints `3`.
@fieldwise_init
struct Buf:
    var value: Int

    def peek(ref self) -> ref[origin_of(self)._subtree] Int:
        return self.value


def main():
    var b = Buf(3)
    print(b.peek())
