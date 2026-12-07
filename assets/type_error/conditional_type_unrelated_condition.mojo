# expect: type 'Foo if c else Bar' has no method 'foo'
# A `comptime if d` decides nothing about `c`, so a value of `Foo if c else
# Bar` keeps its conditional type.


@fieldwise_init
struct Foo(Movable):
    def foo(self):
        print("foo")


@fieldwise_init
struct Bar(Movable):
    def bar(self):
        print("bar")


def unrelated_condition[c: Bool, d: Bool](arg: Foo if c else Bar):
    comptime if d:
        arg.foo()


def main():
    unrelated_condition[True, True](Foo())
