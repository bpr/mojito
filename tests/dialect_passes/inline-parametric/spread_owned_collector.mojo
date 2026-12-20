@always_inline("nodebug")
def take[*Ts: Movable & Deinitable](var *args: *Ts) -> Int:
    return len(args)


def outer[*Ts: Movable & Deinitable](var *args: *Ts) -> Int:
    return take(*args^)


def main():
    print(outer(1, "a", 2.5))
