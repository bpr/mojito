# `MaybeUninit.write` (upstream 2026-08): the safe counterpart of
# `unsafe_write` for trivially-deinitable payloads — overwriting a live value
# cannot leak because the deinitializer is a no-op. `unsafe_write(init_with=)`
# constructs the payload in place, so a non-`Movable` one is written too.
from std.memory import MaybeUninit

@fieldwise_init
struct Pinned(not Movable):
    var value: Int

def main():
    var slot = MaybeUninit[Int]()
    slot.write(1)
    slot.write(2)
    print(slot.unsafe_assume_init())

    var pinned = MaybeUninit[Pinned]()
    pinned.unsafe_write(init_with=lambda () -> Pinned: Pinned(7))
    print(pinned.unsafe_assume_init().value)
    var base = 5
    var computed = MaybeUninit[Int]()
    computed.unsafe_write(init_with=lambda () -> Int: base + 1)
    print(computed.unsafe_assume_init())
