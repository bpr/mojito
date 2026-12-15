# A bare place in a `ref [...]` clause is judged as `origin_of` is: a read
# generic argument might expand to a register-passable type.
# expect: cannot return 'x's origin, because it might expand to a RegisterPassable type
def pick[T: Copyable](x: T) -> ref [x] T:
    return x


def main():
    var s = String("a")
    print(pick(s))
