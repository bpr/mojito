# expect: operands are not converted when a pack is unpacked
# A bracket that binds the pack a concatenation fills keeps its own list,
# which the unpacked pack's open list never matches.
def count[*Ts: AnyType](*args: *Ts) -> Int:
    return len(args)


def relay[*Ts: Writable](*args: *Ts):
    print(count[Int, Int, String, Float64](0, *args))


def main():
    relay(1, "a", 2.5)
