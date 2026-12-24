# A union's construction from a payload whose struct has a move initializer,
# and from one that moves without any. The `variant_create_*` error cases are
# this module with one member edited. `mojito/variant_copy` is `Held.mem`
# with a copy of the variant written by hand after its construction. The pin
# spells `union` as `__union`.


struct Mem(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x

    def __init__(out self, *, deinit move: Self):
        self.x = move.x


union Held:
    case number(Int)
    case mem(Mem)


def holds(var m: Mem) -> Held:
    return .mem(m^)


def numbers(i: Int) -> Held:
    return .number(i)


def main():
    _ = holds(Mem(1))
    _ = numbers(2)
    print("ok")
