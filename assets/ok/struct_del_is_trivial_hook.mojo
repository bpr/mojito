# A struct decides its own destructor's triviality through a declared
# `comptime __unsafe_is_trivially_deinitable` member, as upstream's
# `VariadicList` does over its `is_owned` parameter:
# `IsTriviallyDeinitable[Holder[False]]` holds though `Holder` declares a
# `__deinit__`, and `Holder[True]`'s does not. The copy hook works the same
# way, and a member spelled with the pre-2026-11-29 name
# `__copy_ctor_is_trivial` is an ordinary member, as at the pin.
from std.traits import IsTriviallyCopyable, IsTriviallyDeinitable


struct Holder[flag: Bool](Movable):
    var x: Int
    comptime __unsafe_is_trivially_deinitable: Bool = not Self.flag

    def __init__(out self, x: Int):
        self.x = x

    def __deinit__(deinit self):
        comptime if Self.flag:
            print("deinit", self.x)


@fieldwise_init
struct OptedOut(Copyable):
    var x: Int
    comptime __unsafe_is_trivially_copyable = False


@fieldwise_init
struct OldName(Copyable):
    var x: Int
    comptime __copy_ctor_is_trivial = False


def show[T: AnyType]():
    comptime if IsTriviallyDeinitable[T]:
        print("trivial")
    else:
        print("not trivial")


def show_copy[T: AnyType]():
    comptime if IsTriviallyCopyable[T]:
        print("copies trivially")
    else:
        print("copies through its initializer")


def main():
    var owned = Holder[True](1)
    var plain = Holder[False](2)
    print(owned.x + plain.x)
    show[Holder[True]]()
    show[Holder[False]]()
    comptime if Holder[False].__unsafe_is_trivially_deinitable:
        print("hook true")
    show_copy[OptedOut]()
    show_copy[OldName]()
