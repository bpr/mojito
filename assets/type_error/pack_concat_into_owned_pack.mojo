# expect: cannot concatenate an unpacked pack into an owned variadic pack
# An unpacked pack among other operands concatenates into the callee's
# pack, which an owned (`var *pack`) collector cannot take.
def take_owned[*Ts: Movable](var *pack: *Ts):
    pass


def relay[*Ts: Movable](*pack: *Ts):
    take_owned(1, *pack)


def main():
    relay(1, 2)
