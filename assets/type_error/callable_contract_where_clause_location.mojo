# A `where` clause carries where it is written, and a function type's equality
# reads it, as at the pin: two spellings of one constrained function type are
# two types.
# expect: type mismatch
comptime First = def[w: Int](Int) thin -> None where w > 0
comptime Second = def[w: Int](Int) thin -> None where w > 0


struct Tag[T: AnyType]:
    def __init__(out self):
        pass


def show(tag: Tag[First]):
    print("one type")


def main():
    show(Tag[Second]())
