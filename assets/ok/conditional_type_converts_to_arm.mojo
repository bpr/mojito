# Under `comptime if c`, a value of the selected arm converts to the
# conditional type `A if c else B` and back, as upstream's
# `canZeroCostConvertImpl` refines both sides: a return, an argument, a
# field or `var` assignment, a constructor argument, and a literal that
# materializes to the arm first, each a rebind to the conditional type.


@fieldwise_init
struct Foo(Movable):
    def foo(self):
        print("foo")


@fieldwise_init
struct Bar(Movable):
    def bar(self):
        print("bar")


def take[c: Bool](var arg: Foo if c else Bar):
    comptime if c:
        arg.foo()
    else:
        arg.bar()


def introduce_by_argument[c: Bool]():
    comptime if c:
        take[c](Foo())
    else:
        take[c](Bar())


def introduce_by_return[c: Bool]() -> Foo if c else Bar:
    comptime if c:
        return Foo()
    else:
        return Bar()


def local[c: Bool]():
    comptime if c:
        var x: Foo if c else Bar = Foo()
        x.foo()
    else:
        var y: Foo if c else Bar = Bar()
        y.bar()


def use_result[c: Bool]():
    comptime if c:
        introduce_by_return[c]().foo()
    else:
        introduce_by_return[c]().bar()


def take_foo(var arg: Foo):
    arg.foo()


def eliminate_by_argument[c: Bool](var arg: Foo if c else Bar):
    comptime if c:
        take_foo(arg^)


def literal[present: Bool]() -> Int if present else NoneType:
    comptime if present:
        return 42
    else:
        return None


def selects_legacy[target: Int]() -> Bool:
    return target == 0


struct Dispatch[target: Int](Movable):
    comptime _use_legacy = selects_legacy[Self.target]()
    comptime _Impl = Foo if Self._use_legacy else Bar

    var _impl: Self._Impl

    def call(self):
        comptime if Self._use_legacy:
            self._impl.foo()
        else:
            self._impl.bar()

    def call_after_assert(self):
        comptime assert Self._use_legacy
        self._impl.foo()

    def __init__(out self):
        comptime if Self._use_legacy:
            self._impl = Foo()
        else:
            self._impl = Bar()

    def __init__(out self, *, var impl: Self._Impl):
        self._impl = impl^

    def reset(mut self):
        comptime if Self._use_legacy:
            self._impl = Foo()
        else:
            self._impl = Bar()

    def make(self) -> Self:
        comptime if Self._use_legacy:
            return Self(impl=Foo())
        else:
            return Self(impl=Bar())


struct Handle[t: Int]:
    comptime _use = selects_legacy[Self.t]()
    comptime _Impl = Int if Self._use else String
    var _impl: Self._Impl

    def __init__(out self, var impl: Self._Impl):
        self._impl = impl^

    @staticmethod
    def new() -> Self:
        comptime if Self._use:
            return Self(7)
        else:
            return Self(String("seven"))

    def show(self) -> String:
        comptime if Self._use:
            return String(self._impl + 1)
        else:
            return self._impl + "!"


def main():
    introduce_by_argument[True]()
    introduce_by_argument[False]()
    var f = introduce_by_return[True]()
    f.foo()
    var b = introduce_by_return[False]()
    b.bar()
    local[True]()
    local[False]()
    use_result[True]()
    use_result[False]()
    eliminate_by_argument[True](Foo())
    eliminate_by_argument[False](Bar())
    print(literal[True]())
    var d = Dispatch[0]()
    d.call()
    d.call_after_assert()
    d.reset()
    d.make().call()
    var e = Dispatch[1]()
    e.call()
    e.make().call()
    print(Handle[0].new().show())
    print(Handle[1].new().show())
