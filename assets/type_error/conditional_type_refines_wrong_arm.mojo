# expect: type 'Foo' has no method 'bar'
# Under `comptime if c`, a value of `Foo if c else Bar` is a `Foo`, so a
# method only the other arm has is undefined.


@fieldwise_init
struct Foo(Movable):
    def foo(self):
        print("foo")


@fieldwise_init
struct Bar(Movable):
    def bar(self):
        print("bar")


def wrong_arm[c: Bool](arg: Foo if c else Bar):
    comptime if c:
        arg.bar()
    else:
        arg.foo()


def main():
    wrong_arm[True](Foo())
