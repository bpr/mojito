@always_inline("nodebug")
def arity[*Ts: Copyable](t: Tuple[*Ts], x: Int) -> Int:
    return x + len(Ts)


def generic_pack(t: Tuple[Int, Int], x: Int) -> Int:
    return arity(t, x)


def generic_pack_forwarded[*Us: Copyable](t: Tuple[*Us]) -> Int:
    return arity(t, 1)


def main():
    print(generic_pack((1, 2), 3), generic_pack_forwarded((1, True, 2)))
