# A `guard`'s `else` block must not fall through, as the pin's
# `hlcf.unreachable` marker requires of it.
# expect: guard 'else' block must not fall through
def f(x: Int):
    guard case 0 = x else:
        pass
    _ = x


def main():
    f(0)
