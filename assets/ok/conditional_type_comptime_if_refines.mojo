# A value of a conditional type `A if c else B` is its selected arm under
# `comptime if c`, its `else`, `comptime assert c`, `comptime guard c`, a
# parameter-valued ternary, and through nested conditionals, aliases, and
# subscripts, as upstream's `selectCondTypeArm` refines it; the arm is a
# rebind of the use.


@fieldwise_init
struct Foo(Movable):
    def foo(self):
        print("foo")


@fieldwise_init
struct Bar(Movable):
    def bar(self):
        print("bar")


@fieldwise_init
struct Baz(Movable):
    def baz(self):
        print("baz")


comptime Alias[c: Bool] = Foo if c else Bar


def then_and_else[c: Bool](arg: Foo if c else Bar):
    comptime if c:
        arg.foo()
    else:
        arg.bar()


def through_alias[c: Bool](arg: Alias[c]):
    comptime if c:
        arg.foo()
    else:
        arg.bar()


def negated[c: Bool](arg: Foo if c else Bar):
    comptime if not c:
        arg.bar()
    else:
        arg.foo()


def nested[a: Bool, b: Bool](arg: Foo if a else (Bar if b else Baz)):
    comptime if a:
        arg.foo()
    elif b:
        arg.bar()
    else:
        arg.baz()


def asserted[c: Bool](arg: Foo if c else Bar):
    comptime assert c
    arg.foo()


def guarded[present: Bool](value: Int if present else NoneType):
    comptime guard present else:
        print("absent")
        return
    print(value + 1)


def ternary[present: Bool](value: Int if present else String) -> String:
    return String(value + 1) if present else value + "!"


def compared[n: Int](value: Int if n == 0 else String):
    comptime if n == 0:
        print(value + 1)
    else:
        print(value + "!")


def subscripted[c: Bool](var tup: Tuple[Int if c else String, Int]):
    comptime if c:
        print(tup[0] + 1)
    else:
        print(tup[0] + "!")


def selects_legacy[target: Int]() -> Bool:
    return target == 0


@fieldwise_init
struct TrivFoo(ImplicitlyCopyable, TrivialRegisterPassable):
    var x: Int

    def foo(self):
        print("trivfoo", self.x)


@fieldwise_init
struct TrivBar(ImplicitlyCopyable, TrivialRegisterPassable):
    var x: Int

    def bar(self):
        print("trivbar", self.x)


struct TrivialDispatch[target: Int](
    ImplicitlyCopyable, TrivialRegisterPassable
):
    comptime _use_legacy = selects_legacy[Self.target]()
    comptime _Impl = TrivFoo if Self._use_legacy else TrivBar
    var _impl: Self._Impl

    def __init__(out self, impl: Self._Impl):
        self._impl = impl

    def call(self):
        comptime if Self._use_legacy:
            self._impl.foo()
            print(self._impl.x)
        else:
            self._impl.bar()


def main():
    then_and_else[True](Foo())
    then_and_else[False](Bar())
    through_alias[True](Foo())
    through_alias[False](Bar())
    negated[True](Foo())
    negated[False](Bar())
    nested[True, False](Foo())
    nested[False, True](Bar())
    nested[False, False](Baz())
    asserted[True](Foo())
    guarded[True](41)
    guarded[False](None)
    print(ternary[True](41))
    print(ternary[False]("hi"))
    compared[0](41)
    compared[1]("hi")
    subscripted[True]((1, 2))
    subscripted[False](("a", 2))
    TrivialDispatch[0](rebind[TrivialDispatch[0]._Impl](TrivFoo(3))).call()
    TrivialDispatch[1](rebind[TrivialDispatch[1]._Impl](TrivBar(4))).call()
