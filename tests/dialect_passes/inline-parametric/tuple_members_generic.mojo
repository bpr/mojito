def tuple_members_generic[
    A: ImplicitlyCopyable, B: ImplicitlyCopyable
](t: Tuple[A, B]) -> A:
    _ = len(t)
    return t[0]


def main():
    print(tuple_members_generic((4, True)))
