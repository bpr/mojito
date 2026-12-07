# expect: cannot unpack a variadic pack into a call that requires a different ownership. Expected 'False', got 'True'
# An owned pack concatenates into a read collector no more than it forwards
# into one alone.
def count[*Ts: AnyType](*pack: *Ts) -> Int:
    return len(pack)


def relay[*Ts: Movable](var *pack: *Ts):
    print(count(1, *pack))


def main():
    relay(1, 2)
