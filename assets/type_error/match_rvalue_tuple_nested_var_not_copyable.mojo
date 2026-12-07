# expect: cannot copy non-Copyable type 'Token' (variable 'a')
# A case over an owned rvalue tuple takes each bound element out of the
# subject, but a binding under an element copies out of it, as on the pin,
# so an element that is not `Copyable` cannot be bound there by `var`.
struct Token(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def nested() -> Tuple[Tuple[Token, Int], Token]:
    return ((Token(1), 5), Token(2))


def main():
    match nested():
        case ((var a, 5), var c):
            print(a.v, c.v)
        case _:
            print("other")
