@always_inline("nodebug")
def show[*Ts: Movable](*args: *Ts) -> Int:
    return len(args)


def outer[*Ts: Movable](*args: *Ts) -> Int:
    return show(*args)


def main():
    print(outer(1, "a", 2.5))
