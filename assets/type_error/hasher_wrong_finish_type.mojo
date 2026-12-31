# expect: method 'finish' does not match the signature required by trait 'Hasher'
# `Hasher.finish` reads the hasher and returns `UInt64`; a word-sized
# `UInt` result does not satisfy the protocol.
from std.hash import Hasher

struct NarrowHasher(Defaultable, Hasher):
    var state: UInt64

    def __init__(out self):
        self.state = UInt64(0)

    def _update_with_bytes(mut self, data: Span[Byte, _]):
        pass

    def _update_with_simd(mut self, value: SIMD[_, _]):
        pass

    def update(mut self, value: Some[Hashable]):
        value.__hash__(self)

    def finish(self) -> UInt:
        return UInt(0)

def main():
    print(hash[NarrowHasher](Int(1)))
