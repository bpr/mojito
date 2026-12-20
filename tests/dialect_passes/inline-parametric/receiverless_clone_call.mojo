# The case holds this program after `remove-unused-params`, which gives
# `tag` a clone without its unread receiver (`--pass remove-unused-params`).
struct Holder[n: Int](Copyable):
    def __init__(out self):
        pass

    @always_inline
    def tag(self) -> Int:
        return Self.n


def use_tag() -> Int:
    return Holder[3]().tag()


def main():
    print(use_tag())
