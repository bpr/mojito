# expect: type mismatch for argument to 'take'
# Outside a `comptime if c`, a `Foo` does not convert to `Foo if c else Bar`:
# no assumption selects the arm.


@fieldwise_init
struct Foo(Movable):
    pass


@fieldwise_init
struct Bar(Movable):
    pass


def take[c: Bool](var arg: Foo if c else Bar):
    pass


def introduce_unguarded[c: Bool]():
    take[c](Foo())


def main():
    introduce_unguarded[True]()
