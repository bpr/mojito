# A module constant whose value is a struct value the compile-time builder
# builds (`Mode.SAFE`), and an alias of it, bind when they settle: the value
# is the constant's parameter expression, so a struct parameter's default
# naming either reads it. The pin prints 2, 1, and 2.
@fieldwise_init
struct Mode(Equatable, ImplicitlyCopyable):
    var value: Int
    comptime FAST = Self(1)
    comptime SAFE = Self(2)

    def __eq__(self, other: Self) -> Bool:
        return self.value == other.value

comptime DEFAULT_MODE = Mode.SAFE
comptime OTHER_MODE = DEFAULT_MODE

struct Runner[mode: Mode = OTHER_MODE]:
    @staticmethod
    def code() -> Int:
        return Self.mode.value

struct Direct[mode: Mode = DEFAULT_MODE]:
    @staticmethod
    def code() -> Int:
        return Self.mode.value

def main():
    print(Runner[].code())
    print(Runner[Mode.FAST].code())
    print(Direct[].code())
