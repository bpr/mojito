# expect: expected a type, found a value
# A module constant whose value is a struct value (`Mode.SAFE`), read through
# an alias of it, is bound as that value when it settles: a type parameter's
# default naming it is a value where a type is expected, as at the pin.
@fieldwise_init
struct Mode(ImplicitlyCopyable):
    var value: Int
    comptime SAFE = Self(2)

comptime DEFAULT_MODE = Mode.SAFE
comptime OTHER_MODE = DEFAULT_MODE

struct Holder[T: AnyType = OTHER_MODE]:
    @staticmethod
    def name() -> Int:
        return 1

def main():
    print(Holder[].name())
